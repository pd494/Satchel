use crate::db::Db;
use crate::harness::Harness;
use worker::{
    durable_object, D1Database, DurableObject, Env, Error, Headers, Method, Request, RequestInit,
    Response, Result, State,
};

const EVENT_ID_HEADER: &str = "x-event-id";
const SPACE_ID_HEADER: &str = "x-space-id";
/// Storage key for the space the alarm replies into.
const SPACE_ID_KEY: &str = "space_id";
const RESERVED_SUBDOMAINS: [&str; 9] = [
    "api", "dev", "webhook", "www", "app", "my", "mail", "admin", "help",
];

#[durable_object]
pub struct User {
    state: State,
    harness: Harness,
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

    /// Saves the user's text and sets the alarm that replies to it.
    async fn fetch(&self, mut req: Request) -> Result<Response> {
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
