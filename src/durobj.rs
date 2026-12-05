use crate::db::{Db, SettingChange, Token};
use crate::harness::Harness;
use crate::page::Connections;
use serde::Deserialize;
use serde_json::json;
use worker::{
    durable_object, D1Database, DurableObject, Env, Error, Headers, Method, Request, RequestInit,
    Response, Result, State, Storage, WebSocket, WebSocketIncomingMessage,
};

const EVENT_ID_HEADER: &str = "x-event-id";
const SPACE_ID_HEADER: &str = "x-space-id";
/// Storage key for the space the alarm replies into.
const SPACE_ID_KEY: &str = "space_id";
const SESSION_COOKIE: &str = "__Host-session";
pub const RESERVED_SUBDOMAINS: [&str; 9] = [
    "api", "dev", "webhook", "www", "app", "my", "mail", "admin", "help",
];

#[durable_object]
pub struct User {
    storage: Storage,
    harness: Harness,
}

#[derive(Deserialize)]
struct SignIn {
    token: String,
}

#[derive(Deserialize)]
struct Visibility {
    public: bool,
}

pub struct Usernames {
    db: D1Database,
    user_do_id: String,
}

impl Usernames {
    pub fn parse(text: &str) -> Option<String> {
        let name = text.trim().to_lowercase();
        let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        let valid = (3..=30).contains(&name.len())
            && name.chars().all(allowed)
            && !name.starts_with('-')
            && !name.ends_with('-');
        if valid {
            Some(name)
        } else {
            None
        }
    }

    pub async fn username(&self, claim: Option<&str>) -> Result<Option<String>> {
        let not_reserved = claim.filter(|name| !RESERVED_SUBDOMAINS.contains(name));
        if let Some(name) = not_reserved {
            let insert_query = "INSERT INTO usernames (username, user_do_id, claimed_at) \
                VALUES (?, ?, unixepoch()) ON CONFLICT DO NOTHING";
            self.db
                .prepare(insert_query)
                .bind(&[name.into(), self.user_do_id.as_str().into()])?
                .run()
                .await?;
        }
        let select_query = "SELECT username FROM usernames WHERE user_do_id = ?";
        let statement = self
            .db
            .prepare(select_query)
            .bind(&[self.user_do_id.as_str().into()])?;
        statement.first::<String>(Some("username")).await
    }

    pub async fn user_do_id(db: &D1Database, name: &str) -> Result<Option<String>> {
        let select_query = "SELECT user_do_id FROM usernames WHERE username = ?";
        let statement = db.prepare(select_query).bind(&[name.into()])?;
        statement.first::<String>(Some("user_do_id")).await
    }

    pub async fn release(&self) -> Result<()> {
        let delete_query = "DELETE FROM usernames WHERE user_do_id = ?";
        self.db
            .prepare(delete_query)
            .bind(&[self.user_do_id.as_str().into()])?
            .run()
            .await?;
        Ok(())
    }
}

impl User {
    /// Hands one inbound text to the sender's Durable Object, which replies from its alarm.
    pub async fn send(
        env: &Env,
        sender_id: &str,
        text: &str,
        event_id: &str,
        space_id: &str,
    ) -> Result<()> {
        let stub = env.durable_object("USER")?.get_by_name(sender_id)?;

        let headers = Headers::new();
        headers.set(EVENT_ID_HEADER, event_id)?;
        headers.set(SPACE_ID_HEADER, space_id)?;
        let request = Request::new_with_init(
            "https://do/",
            RequestInit::new()
                .with_method(Method::Post)
                .with_body(Some(text.into()))
                .with_headers(headers),
        )?;
        let mut response = stub.fetch_with_request(request).await?;
        match response.status_code() {
            200..=299 => Ok(()),
            status => {
                let detail = response.text().await.unwrap_or_default();
                Err(Error::RustError(format!(
                    "User DO returned {status} {detail}"
                )))
            }
        }
    }

    /// Saves the user's text and sets the alarm that replies to it.
    async fn receive_text(&self, mut req: Request) -> Result<Response> {
        let text = req.text().await?;
        let event_id = req
            .headers()
            .get(EVENT_ID_HEADER)?
            .ok_or_else(|| Error::RustError(format!("missing {EVENT_ID_HEADER}")))?;
        let space_id = req
            .headers()
            .get(SPACE_ID_HEADER)?
            .ok_or_else(|| Error::RustError(format!("missing {SPACE_ID_HEADER}")))?;

        if text.trim().eq_ignore_ascii_case("reset") {
            self.harness.usernames.release().await?;
            self.storage.delete_all().await?;
            Db::open(self.storage.sql())?;
            self.harness.connections.close_all();
        }

        let wait = self.harness.receive(&event_id, &text)?;
        self.storage.put(SPACE_ID_KEY, &space_id).await?;
        self.storage.set_alarm(wait).await?;
        Response::ok("ok")
    }

    fn page(&self, req: &Request) -> Result<Response> {
        let public = self.harness.db.page_is_public()?;
        let signed_in = self.signed_in(req)?;
        Self::json(json!({ "public": public, "signed_in": signed_in }))
    }

    async fn sign_in(&self, mut req: Request) -> Result<Response> {
        let Ok(sign_in) = req.json::<SignIn>().await else {
            return Response::error("bad request", 400);
        };
        if !self.harness.db.take_sign_in_token(&sign_in.token)? {
            let expired = json!({ "error": "This sign-in link expired or was already used." });
            return Ok(Self::json(expired)?.with_status(401));
        }
        let session = self.harness.db.new_token(Token::Session)?;
        let max_age = Token::Session.lifetime_seconds();
        let mut response = Self::json(json!({ "signed_in": true }))?;
        response.headers_mut().set(
            "set-cookie",
            &format!("{SESSION_COOKIE}={session}; Path=/; Max-Age={max_age}; HttpOnly; Secure; SameSite=Lax"),
        )?;
        Ok(response)
    }

    async fn set_visibility(&self, mut req: Request) -> Result<Response> {
        if !self.signed_in(&req)? {
            return Ok(Self::json(json!({ "error": "Sign in first." }))?.with_status(401));
        }
        let Ok(visibility) = req.json::<Visibility>().await else {
            return Response::error("bad request", 400);
        };
        let value = if visibility.public {
            "public"
        } else {
            "private"
        };
        let change = SettingChange::parse("page", value).map_err(Error::RustError)?;
        self.harness.change_setting(&change)?;
        Self::json(json!({ "public": visibility.public }))
    }

    fn items(&self, req: &Request) -> Result<Response> {
        if !self.can_view(req)? {
            return Response::error("This page is private.", 401);
        }
        if req.headers().get("upgrade")?.as_deref() != Some("websocket") {
            return Response::error("expected a WebSocket", 426);
        }
        self.harness
            .connections
            .accept(&self.harness.db.page_items()?)
    }

    fn image(&self, req: &Request, id: &str) -> Result<Response> {
        if !self.can_view(req)? {
            return Response::error("This page is private.", 401);
        }
        let Ok(id) = id.parse::<i64>() else {
            return Response::error("not found", 404);
        };
        let Some(jpeg) = self.harness.db.image(id)? else {
            return Response::error("not found", 404);
        };
        let mut response = Response::from_bytes(jpeg)?;
        response.headers_mut().set("content-type", "image/jpeg")?;
        response.headers_mut().set("cache-control", "no-store")?;
        Ok(response)
    }

    fn can_view(&self, req: &Request) -> Result<bool> {
        Ok(self.harness.db.page_is_public()? || self.signed_in(req)?)
    }

    fn signed_in(&self, req: &Request) -> Result<bool> {
        let Some(cookies) = req.headers().get("cookie")? else {
            return Ok(false);
        };
        for cookie in cookies.split(';') {
            if let Some(session) = cookie.trim().strip_prefix(&format!("{SESSION_COOKIE}=")) {
                return self.harness.db.has_session(session);
            }
        }
        Ok(false)
    }

    fn json(body: serde_json::Value) -> Result<Response> {
        let mut response = Response::from_json(&body)?;
        response.headers_mut().set("cache-control", "no-store")?;
        Ok(response)
    }
}

impl DurableObject for User {
    fn new(state: State, env: Env) -> Self {
        let usernames = Usernames {
            db: env.d1("USERNAMES").expect("USERNAMES binding"),
            user_do_id: state.id().to_string(),
        };
        let storage = state.storage();
        let harness = Harness::new(storage.sql(), &env, usernames, Connections::new(state))
            .expect("harness setup");
        Self { storage, harness }
    }

    async fn fetch(&self, req: Request) -> Result<Response> {
        let path = req.path();
        if let Some(id) = path.strip_prefix("/api/images/") {
            if req.method() == Method::Get {
                return self.image(&req, id);
            }
        }
        match (req.method(), path.as_str()) {
            (Method::Post, "/") => self.receive_text(req).await,
            (Method::Get, "/api/page") => self.page(&req),
            (Method::Get, "/api/items") => self.items(&req),
            (Method::Post, "/api/sign-in") => self.sign_in(req).await,
            (Method::Post, "/api/visibility") => self.set_visibility(req).await,
            _ => Response::error("not found", 404),
        }
    }

    async fn alarm(&self) -> Result<Response> {
        let space_id: String = self
            .storage
            .get(SPACE_ID_KEY)
            .await?
            .ok_or_else(|| Error::RustError(format!("missing {SPACE_ID_KEY}")))?;
        if let Some(wait) = self.harness.inbox(&space_id).await? {
            self.storage.set_alarm(wait).await?;
        }
        Response::ok("ok")
    }

    async fn websocket_message(
        &self,
        _socket: WebSocket,
        _message: WebSocketIncomingMessage,
    ) -> Result<()> {
        Ok(())
    }

    async fn websocket_close(
        &self,
        _socket: WebSocket,
        _code: usize,
        _reason: String,
        _was_clean: bool,
    ) -> Result<()> {
        Ok(())
    }

    async fn websocket_error(&self, _socket: WebSocket, _error: Error) -> Result<()> {
        Ok(())
    }
}
