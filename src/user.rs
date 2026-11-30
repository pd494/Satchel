use crate::db::{Db, SettingChange};
use crate::harness::Harness;
use crate::page::Page;
use jiff::Timestamp;
use serde::Deserialize;
use serde_json::json;
use worker::{
    durable_object, D1Database, DurableObject, Env, Error, Headers, Method, Request, RequestInit,
    Response, Result, State,
};

const EVENT_ID_HEADER: &str = "x-event-id";
const SPACE_ID_HEADER: &str = "x-space-id";
/// Storage key for the space the alarm replies into.
const SPACE_ID_KEY: &str = "space_id";
const SESSION_COOKIE: &str = "__Host-session";
const SESSION_SECONDS: i64 = 365 * 24 * 60 * 60;
pub const RESERVED_SUBDOMAINS: [&str; 9] = [
    "api", "dev", "webhook", "www", "app", "my", "mail", "admin", "help",
];

#[durable_object]
pub struct User {
    state: State,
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
            self.state.storage().delete_all().await?;
            Db::open(self.state.storage().sql())?;
        }

        let wait = self.harness.receive(&event_id, &text)?;
        self.state.storage().put(SPACE_ID_KEY, &space_id).await?;
        self.state.storage().set_alarm(wait).await?;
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
        let session = Page::random_token(32)?;
        self.harness.db.add_session(&session, SESSION_SECONDS)?;
        let mut response = Self::json(json!({ "signed_in": true }))?;
        response.headers_mut().set(
            "set-cookie",
            &format!("{SESSION_COOKIE}={session}; Path=/; Max-Age={SESSION_SECONDS}; HttpOnly; Secure; SameSite=Lax"),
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
        self.harness
            .db
            .change_setting(&change, Timestamp::now().as_second())?;
        Self::json(json!({ "public": visibility.public }))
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
        let harness = Harness::new(state.storage().sql(), &env, usernames).expect("harness setup");
        Self { state, harness }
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
        let space_id: String = self
            .state
            .storage()
            .get(SPACE_ID_KEY)
            .await?
            .ok_or_else(|| Error::RustError(format!("missing {SPACE_ID_KEY}")))?;
        if let Some(wait) = self.harness.inbox(&space_id).await? {
            self.state.storage().set_alarm(wait).await?;
        }
        Response::ok("ok")
    }
}
