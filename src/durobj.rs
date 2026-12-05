use crate::agent::Agent;
use crate::db::{Db, SettingChange, Token};
use crate::linq::{InboundMessage, LinqClient};
use crate::usernames::Usernames;
use jiff::Timestamp;
use serde::Deserialize;
use serde_json::json;
use worker::{
    durable_object, DurableObject, Env, Error, Headers, Method, Request, RequestInit, Response,
    Result, State,
};

mod harness;

const EVENT_ID_HEADER: &str = "x-event-id";
const SPACE_ID_HEADER: &str = "x-space-id";
/// Storage key for the space the alarm replies into.
const SPACE_ID_KEY: &str = "space_id";
const SESSION_COOKIE: &str = "__Host-session";

#[durable_object]
pub struct Satchel {
    state: State,
    db: Db,
    agent: Agent,
    linq: LinqClient,
    env: Env,
}

#[derive(Deserialize)]
struct SignIn {
    token: String,
}

#[derive(Deserialize)]
struct Visibility {
    public: bool,
}

impl Satchel {
    pub const BINDING: &str = "SATCHEL";

    /// Hands one inbound text to the sender's Durable Object, which replies from its alarm.
    pub async fn send(env: &Env, message: &InboundMessage) -> Result<()> {
        let stub = env
            .durable_object(Self::BINDING)?
            .get_by_name(&message.sender_id)?;

        let headers = Headers::new();
        headers.set(EVENT_ID_HEADER, &message.event_id)?;
        headers.set(SPACE_ID_HEADER, &message.space_id)?;
        let request = Request::new_with_init(
            "https://do/",
            RequestInit::new()
                .with_method(Method::Post)
                .with_body(Some(message.text.as_str().into()))
                .with_headers(headers),
        )?;
        let mut response = stub.fetch_with_request(request).await?;
        match response.status_code() {
            200..=299 => Ok(()),
            status => {
                let detail = response.text().await.unwrap_or_default();
                Err(Error::RustError(format!(
                    "Satchel DO returned {status} {detail}"
                )))
            }
        }
    }

    fn user_do_id(&self) -> String {
        self.state.id().to_string()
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

        let storage = self.state.storage();
        if text.trim().eq_ignore_ascii_case("reset") {
            Usernames::release(&self.env, &self.user_do_id()).await?;
            storage.delete_all().await?;
            Db::open(storage.sql())?;
        }

        let wait = self.receive(&event_id, &text)?;
        storage.put(SPACE_ID_KEY, &space_id).await?;
        storage.set_alarm(wait).await?;
        Response::ok("ok")
    }

    fn page(&self, req: &Request) -> Result<Response> {
        let public = self.db.page_is_public()?;
        let signed_in = self.signed_in(req)?;
        Self::json(json!({ "public": public, "signed_in": signed_in }))
    }

    async fn sign_in(&self, mut req: Request) -> Result<Response> {
        let Ok(sign_in) = req.json::<SignIn>().await else {
            return Response::error("bad request", 400);
        };
        if !self.db.take_sign_in_token(&sign_in.token)? {
            let expired = json!({ "error": "This sign-in link expired or was already used." });
            return Ok(Self::json(expired)?.with_status(401));
        }
        let session = self.db.new_token(Token::Session)?;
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
        let change = SettingChange::Set {
            key: "page".to_string(),
            value: value.to_string(),
        };
        self.db
            .change_setting(&change, Timestamp::now().as_second())?;
        Self::json(json!({ "public": visibility.public }))
    }

    fn signed_in(&self, req: &Request) -> Result<bool> {
        let Some(cookies) = req.headers().get("cookie")? else {
            return Ok(false);
        };
        for cookie in cookies.split(';') {
            if let Some(session) = cookie.trim().strip_prefix(&format!("{SESSION_COOKIE}=")) {
                return self.db.has_session(session);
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

impl DurableObject for Satchel {
    fn new(state: State, env: Env) -> Self {
        Self {
            db: Db::open(state.storage().sql()).expect("db setup"),
            agent: Agent::from_env(&env).expect("agent setup"),
            linq: LinqClient::from_env(&env).expect("linq setup"),
            state,
            env,
        }
    }

    async fn fetch(&self, req: Request) -> Result<Response> {
        match (req.method(), req.path().as_str()) {
            (Method::Post, "/") => self.receive_text(req).await,
            (Method::Get, "/api/page") => self.page(&req),
            (Method::Post, "/api/sign-in") => self.sign_in(req).await,
            (Method::Post, "/api/visibility") => self.set_visibility(req).await,
            _ => Response::error("not found", 404),
        }
    }

    async fn alarm(&self) -> Result<Response> {
        let storage = self.state.storage();
        let space_id: String = storage
            .get(SPACE_ID_KEY)
            .await?
            .ok_or_else(|| Error::RustError(format!("missing {SPACE_ID_KEY}")))?;
        if let Some(wait) = self.inbox(&space_id).await? {
            storage.set_alarm(wait).await?;
        }
        Response::ok("ok")
    }
}
