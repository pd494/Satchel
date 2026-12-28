use crate::tools::Tapback;
use base64::{engine::general_purpose::STANDARD_PAD_INDIFFERENT as BASE64, Engine as _};
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha256;
use subtle::ConstantTimeEq;
use worker::{Date, Env, Error, Fetch, Headers, Method, Request, RequestInit, Response, Result};

const API: &str = "https://api.linqapp.com/api/partner/v3";
const MAX_WEBHOOK_BYTES: usize = 1_000_000;
const TIMESTAMP_TOLERANCE_SECS: u64 = 300;

pub enum LinqRequestOutcome {
    Text(InboundMessage),
    Unsupported,
    BadSignature,
    TooLarge,
}

pub struct InboundMessage {
    pub sender_id: String,
    pub space_id: String,
    pub text: String,
    pub event_id: String,
    pub swiped_on: Option<String>,
}

pub struct LinqWebhook;

pub struct LinqClient {
    api: String,
    api_key: String,
}

pub enum Part {
    Text(String),
    Link(String),
    Media(String),
    Voice(String),
}

impl LinqClient {
    pub fn from_env(env: &Env) -> Result<Self> {
        let api = match env.var("LINQ_API") {
            Ok(api) => api.to_string(),
            Err(_) => API.to_string(),
        };
        let api_key = env.secret("LINQ_API_KEY")?.to_string();
        Ok(Self { api, api_key })
    }

    pub async fn send(
        &self,
        space_id: &str,
        idempotency_key: &str,
        part: Part,
        reply_to: Option<&str>,
    ) -> Result<()> {
        let part = match part {
            Part::Text(text) => json!({ "type": "text", "value": text }),
            Part::Link(url) => json!({ "type": "link", "value": url }),
            Part::Media(id) => json!({ "type": "media", "attachment_id": id }),
            Part::Voice(id) => {
                let body = json!({ "attachment_id": id });
                return self
                    .post(&format!("chats/{space_id}/voicememo"), Some(body))
                    .await;
            }
        };
        let mut body =
            json!({ "message": { "parts": [part], "idempotency_key": idempotency_key } });
        if let Some(reply_to) = reply_to {
            body["message"]["reply_to"] = json!({ "message_id": reply_to });
        }
        self.post(&format!("chats/{space_id}/messages"), Some(body))
            .await
    }

    pub async fn thread(&self, swiped_on: &str, event_id: &str) -> Result<String> {
        let path = format!("messages/{swiped_on}/thread");
        let mut response = self.request(Method::Get, &path, None).await?;
        let thread: Value = response.json().await?;
        let mut lines = vec!["This text is a swipe reply in this iMessage thread:".to_string()];
        for message in thread["messages"].as_array().into_iter().flatten() {
            if message["id"] == event_id {
                break;
            }
            let sender = if message["is_from_me"] == true {
                "Satchel"
            } else {
                "user"
            };
            lines.push(format!("{sender}: {}", InboundMessage::text(message)));
        }
        Ok(lines.join("\n"))
    }

    pub async fn react(&self, message_id: &str, tapback: Tapback) -> Result<()> {
        let kind = match tapback {
            Tapback::Like => "like",
            Tapback::Love => "love",
            Tapback::Dislike => "dislike",
            Tapback::Laugh => "laugh",
            Tapback::Emphasize => "emphasize",
            Tapback::Question => "question",
        };
        let body = json!({ "operation": "add", "type": kind });
        self.post(&format!("messages/{message_id}/reactions"), Some(body))
            .await
    }

    pub async fn mark_read(&self, space_id: &str) -> Result<()> {
        self.post(&format!("chats/{space_id}/read"), None).await
    }

    /// Sending a message clears the typing indicator.
    pub async fn typing(&self, space_id: &str, on: bool) -> Result<()> {
        let method = if on { Method::Post } else { Method::Delete };
        self.request(method, &format!("chats/{space_id}/typing"), None)
            .await?;
        Ok(())
    }

    async fn post(&self, path: &str, body: Option<Value>) -> Result<()> {
        self.request(Method::Post, path, body).await?;
        Ok(())
    }

    async fn request(&self, method: Method, path: &str, body: Option<Value>) -> Result<Response> {
        let headers = Headers::new();
        headers.set("Authorization", &format!("Bearer {}", self.api_key))?;
        headers.set("Content-Type", "application/json")?;
        let mut init = RequestInit::new();
        init.with_method(method)
            .with_headers(headers)
            .with_body(body.map(|body| body.to_string().into()));
        let url = format!("{}/{path}", self.api);
        let mut response = Fetch::Request(Request::new_with_init(&url, &init)?)
            .send()
            .await?;
        let status = response.status_code();
        if (200..300).contains(&status) {
            return Ok(response);
        }
        Err(Error::RustError(format!(
            "Linq {path} failed: http {status} {}",
            response.text().await.unwrap_or_default()
        )))
    }
}

impl LinqWebhook {
    pub async fn receive(mut req: Request, env: &Env) -> Result<LinqRequestOutcome> {
        let id = req.headers().get("webhook-id")?;
        let timestamp = req.headers().get("webhook-timestamp")?;
        let signature = req.headers().get("webhook-signature")?;
        let (Some(id), Some(timestamp), Some(signature)) = (id, timestamp, signature) else {
            return Ok(LinqRequestOutcome::BadSignature);
        };
        let Ok(sent_at) = timestamp.parse::<i64>() else {
            return Ok(LinqRequestOutcome::BadSignature);
        };
        let now = Date::now().as_millis().cast_signed() / 1000;
        if now.abs_diff(sent_at) > TIMESTAMP_TOLERANCE_SECS {
            return Ok(LinqRequestOutcome::BadSignature);
        }
        let Ok(body) = req.stream() else {
            return Ok(LinqRequestOutcome::BadSignature);
        };
        let Some(body) = crate::read_up_to(body, MAX_WEBHOOK_BYTES).await? else {
            return Ok(LinqRequestOutcome::TooLarge);
        };
        let secret = env.secret("LINQ_WEBHOOK_SECRET")?.to_string();
        let key = BASE64
            .decode(secret.trim_start_matches("whsec_"))
            .map_err(|error| Error::RustError(format!("LINQ_WEBHOOK_SECRET: {error}")))?;
        let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(&key) else {
            return Ok(LinqRequestOutcome::BadSignature);
        };
        mac.update(format!("{id}.{timestamp}.").as_bytes());
        mac.update(&body);
        let expected = BASE64.encode(mac.finalize().into_bytes());
        let mut signed = false;
        for sent in signature.split(' ') {
            if let Some(sent) = sent.strip_prefix("v1,") {
                if bool::from(sent.as_bytes().ct_eq(expected.as_bytes())) {
                    signed = true;
                }
            }
        }
        if !signed {
            return Ok(LinqRequestOutcome::BadSignature);
        }

        Ok(match InboundMessage::parse(&body) {
            Some(message) => LinqRequestOutcome::Text(message),
            None => LinqRequestOutcome::Unsupported,
        })
    }
}

impl InboundMessage {
    fn parse(body: &[u8]) -> Option<Self> {
        let payload: Value = serde_json::from_slice(body).ok()?;
        let data = &payload["data"];
        if payload["event_type"] != "message.received" || data["chat"]["is_group"] != false {
            return None;
        }
        let text = Self::text(data);
        if text.is_empty() {
            return None;
        }
        // Anyone can forge the sender of an SMS. A forged text must not erase a user's data.
        if data["service"] == "SMS" && Self::is_reset(&text) {
            return None;
        }
        let field = |path: &str| Some(data.pointer(path)?.as_str()?.to_owned());
        Some(Self {
            sender_id: field("/sender_handle/handle")?,
            space_id: field("/chat/id")?,
            text,
            event_id: field("/id")?,
            swiped_on: field("/reply_to/message_id"),
        })
    }

    pub fn is_reset(text: &str) -> bool {
        text.trim().eq_ignore_ascii_case("reset")
    }

    fn text(message: &Value) -> String {
        let mut texts = Vec::new();
        for part in message["parts"].as_array().into_iter().flatten() {
            let text = match part["type"].as_str() {
                Some("text" | "link") => part["value"].as_str(),
                Some("media") => part["url"].as_str(),
                _ => None,
            };
            if let Some(text) = text {
                texts.push(text);
            }
        }
        texts.join("\n")
    }
}
