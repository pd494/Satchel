use crate::agent::Agent;
use crate::linq::{InboundMessage, LinqClient};
use crate::media::Media;
use crate::usernames::Usernames;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use jiff::{tz::TimeZone, Span, Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use worker::{
    durable_object, DurableObject, Env, Error, Headers, Method, Request, RequestInit, Response,
    Result, SqlStorage, SqlStorageValue, State,
};

mod harness;

use harness::Harness;

const EVENT_ID_HEADER: &str = "x-event-id";
const SPACE_ID_HEADER: &str = "x-space-id";
/// Storage key for the space the alarm replies into.
const SPACE_ID_KEY: &str = "space_id";
const SESSION_COOKIE: &str = "__Host-session";

/// ```text
/// +----+-----------+------------------+----------+----------+----------+------+------------+
/// | id | role      | content          | event_id | reply_to | attempts | sent | created_at |
/// +----+-----------+------------------+----------+----------+----------+------+------------+
/// | 1  | user      | "what was that…" | evt_1    | NULL     | 1        | 0    | 1761600000 |
/// +----+-----------+------------------+----------+----------+----------+------+------------+
/// | 2  | assistant | "Sunset Lofts…"  | NULL     | evt_1    | 0        | 1    | 1761600002 |
/// +----+-----------+------------------+----------+----------+----------+------+------------+
/// ```
/// `sent` on a user message means it was answered, by its own reply or a later one.
const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS messages (
    id         INTEGER PRIMARY KEY,
    role       TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
    content    TEXT NOT NULL,
    event_id   TEXT UNIQUE,
    reply_to   TEXT UNIQUE REFERENCES messages(event_id),
    attempts   INTEGER NOT NULL DEFAULT 0,
    sent       INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    CHECK ((role = 'user') = (event_id IS NOT NULL)),
    CHECK ((role = 'assistant') = (reply_to IS NOT NULL))
) STRICT;

CREATE VIEW IF NOT EXISTS chat AS
    SELECT m.id, COALESCE(u.id, m.id) AS turn, m.role, m.content, m.created_at
    FROM messages AS m LEFT JOIN messages AS u ON u.event_id = m.reply_to;

CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
    content, content = 'messages', content_rowid = 'id', tokenize = 'porter unicode61'
);

CREATE TRIGGER IF NOT EXISTS messages_fts_insert AFTER INSERT ON messages BEGIN
    INSERT INTO messages_fts (rowid, content) VALUES (new.id, new.content);
END;

CREATE TABLE IF NOT EXISTS saved (
    id          INTEGER PRIMARY KEY,
    message_id  INTEGER NOT NULL REFERENCES messages(id),
    media       TEXT NOT NULL CHECK (media IN ('link', 'note', 'image', 'video', 'voice', 'contact', 'location', 'file')),
    content     TEXT NOT NULL,
    title       TEXT,
    description TEXT,
    context     TEXT,
    vector      BLOB,
    image       BLOB,
    created_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    due_at      INTEGER,
    repeat      TEXT,
    until_at    INTEGER,
    UNIQUE (content)
) STRICT;

CREATE INDEX IF NOT EXISTS saved_due ON saved (due_at) WHERE due_at IS NOT NULL;

CREATE TABLE IF NOT EXISTS settings (
    key     TEXT PRIMARY KEY,
    value   TEXT,
    said_at INTEGER NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS sign_in_tokens (
    token_hash TEXT PRIMARY KEY,
    expires_at INTEGER NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS sessions (
    token_hash TEXT PRIMARY KEY,
    expires_at INTEGER NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS summary (
    id      INTEGER PRIMARY KEY CHECK (id = 1),
    through INTEGER NOT NULL,
    text    TEXT NOT NULL
) STRICT;
"#;

pub enum Token {
    SignIn,
    Session,
}

impl Token {
    pub fn lifetime_seconds(&self) -> i64 {
        match self {
            Token::SignIn => 10 * 60,
            Token::Session => 365 * 24 * 60 * 60,
        }
    }

    fn bytes(&self) -> usize {
        match self {
            Token::SignIn => 16,
            Token::Session => 32,
        }
    }

    fn table(&self) -> &'static str {
        match self {
            Token::SignIn => "sign_in_tokens",
            Token::Session => "sessions",
        }
    }
}

/// Every pending reminder, with the links and files saved from its message.
const REMINDERS: &str = "SELECT r.id, r.content, r.due_at, r.repeat, r.until_at, \
    (SELECT group_concat(u.content, char(10)) FROM saved AS u \
    WHERE u.message_id = r.message_id AND u.media != 'note') AS urls \
    FROM saved AS r WHERE r.due_at IS NOT NULL";

const SAVED: &str = "id, media, content, description, created_at, vector";

const MAX_IMAGE_BYTES: usize = 1_000_000;

const ROW: &str = "SELECT chat.id, chat.turn, chat.role, chat.content, chat.created_at FROM chat";

#[derive(Deserialize)]
struct NextDue {
    due_at: Option<i64>,
}

#[derive(Deserialize)]
pub struct Saved {
    pub id: i64,
    pub media: String,
    /// The URL of a link or file, or the text of a note.
    pub content: String,
    pub description: Option<String>,
    pub created_at: i64,
    /// Little-endian `f32` bytes from `Agent::embed`.
    #[serde(with = "serde_bytes")]
    pub vector: Option<Vec<u8>>,
}

/// A user text and the reply to it share one turn: the id of the text.
#[derive(Clone, Copy, Deserialize, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct Turn(i64);

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Clone, Deserialize)]
pub struct Row {
    pub id: i64,
    pub turn: Turn,
    pub role: Role,
    pub content: String,
    pub created_at: i64,
}

/// The summary of every turn up to and including `through`.
#[derive(Deserialize)]
pub struct Summary {
    pub through: Turn,
    pub text: String,
}

#[derive(Deserialize)]
pub struct UnansweredMessage {
    pub id: i64,
    pub event_id: String,
    pub content: String,
    /// Runs started so far.
    pub attempts: i64,
    pub created_at: i64,
    /// The stored reply that failed to send, if any.
    pub response: Option<String>,
}

#[derive(Deserialize)]
pub struct Setting {
    pub key: String,
    pub value: String,
    pub said_at: i64,
}

pub enum SettingChange {
    TimeZone(TimeZone),
    Set { key: String, value: String },
    Remove { key: String },
}

impl UnansweredMessage {
    pub fn turn(&self) -> Turn {
        Turn(self.id)
    }
}

impl SettingChange {
    /// An empty value removes the key.
    pub fn parse(key: &str, value: &str) -> std::result::Result<Self, String> {
        let key = key.trim().to_lowercase();
        let value = value.trim();
        if key.is_empty() {
            return Err("the key is empty".to_string());
        }
        // Each setting is one line of the prompt. A line break would let one value add more settings.
        let breaks_line = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
        if key.chars().any(breaks_line) || value.chars().any(breaks_line) {
            return Err("the key and the value must each be one line".to_string());
        }
        if key == "page" && !matches!(value, "public" | "private") {
            return Err("page is public or private".to_string());
        }
        if key == "time_zone" {
            if value.is_empty() {
                return Err("time_zone cannot be removed. Send the new zone.".to_string());
            }
            let zone = TimeZone::get(value).map_err(|error| error.to_string())?;
            return Ok(Self::TimeZone(zone));
        }
        if value.is_empty() {
            return Ok(Self::Remove { key });
        }
        Ok(Self::Set {
            key,
            value: value.to_string(),
        })
    }
}

#[derive(Deserialize)]
pub struct Schedule {
    pub due_at: i64,
    pub repeat: Option<Span>,
    pub until_at: Option<i64>,
}

impl Schedule {
    /// When this schedule is due, in `zone`.
    pub fn due(&self, zone: &TimeZone) -> Result<ZonedDateTime> {
        Ok(Timestamp::from_second(self.due_at)
            .map_err(|error| error.to_string())?
            .to_zoned_datetime(zone.clone()))
    }
}

#[derive(Deserialize)]
pub struct Reminder {
    pub id: i64,
    pub content: String,
    #[serde(flatten)]
    pub schedule: Schedule,
    pub urls: Option<String>,
}

impl Reminder {
    /// Returns the next schedule after this fire, or `None` if the reminder is done.
    pub fn next_fire(&self, zone: &TimeZone) -> Result<Option<Schedule>> {
        let Some(repeat) = self.schedule.repeat else {
            return Ok(None);
        };
        let now = Timestamp::now().as_second();
        let mut next = self.schedule.due(zone)?;

        loop {
            next = next
                .checked_add(repeat)
                .map_err(|error| error.to_string())?;
            let next_at = next.timestamp().as_second();

            if self
                .schedule
                .until_at
                .is_some_and(|until_at| next_at > until_at)
            {
                return Ok(None);
            }
            if next_at > now {
                return Ok(Some(Schedule {
                    due_at: next_at,
                    repeat: self.schedule.repeat,
                    until_at: self.schedule.until_at,
                }));
            }
        }
    }
}

#[durable_object]
pub struct Satchel {
    state: State,
    sql: SqlStorage,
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
            storage.sql().exec(SCHEMA, None)?;
        }

        let wait = Harness { satchel: self }.receive(&event_id, &text)?;
        storage.put(SPACE_ID_KEY, &space_id).await?;
        storage.set_alarm(wait).await?;
        Response::ok("ok")
    }

    fn page(&self, req: &Request) -> Result<Response> {
        let public = self.page_is_public()?;
        let signed_in = self.signed_in(req)?;
        Self::json(json!({ "public": public, "signed_in": signed_in }))
    }

    async fn sign_in(&self, mut req: Request) -> Result<Response> {
        let Ok(sign_in) = req.json::<SignIn>().await else {
            return Response::error("bad request", 400);
        };
        if !self.take_sign_in_token(&sign_in.token)? {
            let expired = json!({ "error": "This sign-in link expired or was already used." });
            return Ok(Self::json(expired)?.with_status(401));
        }
        let session = self.new_token(Token::Session)?;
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
        self.change_setting(&change, Timestamp::now().as_second())?;
        Self::json(json!({ "public": visibility.public }))
    }

    fn signed_in(&self, req: &Request) -> Result<bool> {
        let Some(cookies) = req.headers().get("cookie")? else {
            return Ok(false);
        };
        for cookie in cookies.split(';') {
            if let Some(session) = cookie.trim().strip_prefix(&format!("{SESSION_COOKIE}=")) {
                return self.has_session(session);
            }
        }
        Ok(false)
    }

    fn json(body: serde_json::Value) -> Result<Response> {
        let mut response = Response::from_json(&body)?;
        response.headers_mut().set("cache-control", "no-store")?;
        Ok(response)
    }

    /// Returns every pending reminder, soonest first.
    fn reminders(&self) -> Result<Vec<Reminder>> {
        let select_query = format!("{REMINDERS} ORDER BY r.due_at");
        self.sql.exec(&select_query, None)?.to_array()
    }

    /// Returns the reminders due at or before `now`, soonest first.
    fn due_reminders(&self, now: i64) -> Result<Vec<Reminder>> {
        let select_query = format!("{REMINDERS} AND r.due_at <= ? ORDER BY r.due_at");
        self.sql
            .exec(&select_query, Some(vec![now.into()]))?
            .to_array()
    }

    /// Returns the pending reminder `id`, if there is one.
    fn reminder(&self, id: i64) -> Result<Option<Reminder>> {
        let select_query = format!("{REMINDERS} AND r.id = ?");
        let mut rows: Vec<Reminder> = self
            .sql
            .exec(&select_query, Some(vec![id.into()]))?
            .to_array()?;
        Ok(rows.pop())
    }

    /// Returns when the soonest pending reminder is due.
    fn next_due(&self) -> Result<Option<i64>> {
        let select_query = "SELECT min(due_at) AS due_at FROM saved WHERE due_at IS NOT NULL";
        Ok(self.sql.exec(select_query, None)?.one::<NextDue>()?.due_at)
    }

    /// Sets when saved item `id` fires and how it repeats. A `None` schedule ends the reminder.
    fn set_reminder(&self, id: i64, schedule: Option<&Schedule>) -> Result<()> {
        let update_query = "UPDATE saved SET due_at = ?, repeat = ?, until_at = ? WHERE id = ?";
        let (due_at, repeat, until_at) = schedule.map_or((None, None, None), |schedule| {
            (
                Some(schedule.due_at),
                schedule.repeat.map(|repeat| repeat.to_string()),
                schedule.until_at,
            )
        });
        self.sql.exec(
            update_query,
            Some(vec![
                due_at.into(),
                repeat.into(),
                until_at.into(),
                id.into(),
            ]),
        )?;
        Ok(())
    }

    fn settings(&self) -> Result<Vec<Setting>> {
        let select_query =
            "SELECT key, value, said_at FROM settings WHERE value IS NOT NULL ORDER BY key";
        self.sql.exec(select_query, None)?.to_array()
    }

    fn setting(&self, key: &str) -> Result<Option<String>> {
        for setting in self.settings()? {
            if setting.key == key {
                return Ok(Some(setting.value));
            }
        }
        Ok(None)
    }

    /// A change said before the stored one changes nothing. The same value keeps its first date.
    fn change_setting(&self, change: &SettingChange, said_at: i64) -> Result<()> {
        let (key, value) = match change {
            SettingChange::TimeZone(zone) => {
                let name = zone.iana_name().ok_or("the time zone has no IANA name")?;
                ("time_zone", Some(name))
            }
            SettingChange::Set { key, value } => (key.as_str(), Some(value.as_str())),
            SettingChange::Remove { key } => (key.as_str(), None),
        };
        let upsert_query = "INSERT INTO settings (key, value, said_at) VALUES (?, ?, ?) \
            ON CONFLICT (key) DO UPDATE SET value = excluded.value, said_at = excluded.said_at \
            WHERE excluded.said_at >= settings.said_at AND excluded.value IS NOT settings.value";
        self.sql.exec(
            upsert_query,
            Some(vec![key.into(), value.into(), said_at.into()]),
        )?;
        Ok(())
    }

    fn page_is_public(&self) -> Result<bool> {
        Ok(self.setting("page")?.as_deref() == Some("public"))
    }

    fn new_token(&self, kind: Token) -> Result<String> {
        let mut random = vec![0u8; kind.bytes()];
        getrandom::getrandom(&mut random).map_err(|error| Error::RustError(error.to_string()))?;
        let token = URL_SAFE_NO_PAD.encode(random);
        let table = kind.table();
        let expired_query = format!("DELETE FROM {table} WHERE expires_at <= unixepoch()");
        self.sql.exec(&expired_query, None)?;
        let insert_query =
            format!("INSERT INTO {table} (token_hash, expires_at) VALUES (?, unixepoch() + ?)");
        self.sql.exec(
            &insert_query,
            Some(vec![
                Self::hash(&token).into(),
                kind.lifetime_seconds().into(),
            ]),
        )?;
        Ok(token)
    }

    fn take_sign_in_token(&self, token: &str) -> Result<bool> {
        let delete_query = "DELETE FROM sign_in_tokens \
            WHERE token_hash = ? AND expires_at > unixepoch() RETURNING expires_at";
        let found: Vec<serde_json::Value> = self
            .sql
            .exec(delete_query, Some(vec![Self::hash(token).into()]))?
            .to_array()?;
        Ok(!found.is_empty())
    }

    fn has_session(&self, session: &str) -> Result<bool> {
        let select_query =
            "SELECT expires_at FROM sessions WHERE token_hash = ? AND expires_at > unixepoch()";
        let found: Vec<serde_json::Value> = self
            .sql
            .exec(select_query, Some(vec![Self::hash(session).into()]))?
            .to_array()?;
        Ok(!found.is_empty())
    }

    fn hash(token: &str) -> String {
        URL_SAFE_NO_PAD.encode(Sha256::digest(token.as_bytes()))
    }

    fn summary(&self) -> Result<Option<Summary>> {
        let select_query = "SELECT through, text FROM summary";
        let mut rows: Vec<Summary> = self.sql.exec(select_query, None)?.to_array()?;
        Ok(rows.pop())
    }

    /// Writes nothing if a reset deleted the rows during the model call. Returns whether it
    /// wrote. The facts get the date of the first row.
    fn save_compaction(
        &self,
        rows: &[Row],
        summary: &str,
        facts: &[SettingChange],
    ) -> Result<bool> {
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
            return Ok(false);
        };
        let select_query = format!("{ROW} WHERE id = ? AND created_at = ?");
        let found: Vec<Row> = self
            .sql
            .exec(
                &select_query,
                Some(vec![last.id.into(), last.created_at.into()]),
            )?
            .to_array()?;
        if found.is_empty() {
            return Ok(false);
        }

        for fact in facts {
            self.change_setting(fact, first.created_at)?;
        }
        let upsert_query = "INSERT INTO summary (id, through, text) VALUES (1, ?, ?) \
            ON CONFLICT (id) DO UPDATE SET through = excluded.through, text = excluded.text";
        self.sql
            .exec(upsert_query, Some(vec![last.turn.0.into(), summary.into()]))?;
        Ok(true)
    }

    fn save_user_message(&self, event_id: &str, content: &str) -> Result<()> {
        let insert_query = "INSERT OR IGNORE INTO messages (role, event_id, content) \
            VALUES ('user', ?, ?)";
        self.sql.exec(
            insert_query,
            Some(vec![
                SqlStorageValue::String(event_id.to_string()),
                SqlStorageValue::String(content.to_string()),
            ]),
        )?;
        Ok(())
    }

    /// Inserts the assistant's reply, linked to the user message it answers via `reply_to`.
    /// The reply is unsent until `mark_sent`, and `inbox` sends it again until then.
    fn save_agent_message(&self, reply_to: &str, content: &str) -> Result<()> {
        let insert_query =
            "INSERT INTO messages (role, reply_to, content) VALUES ('assistant', ?, ?)";
        self.sql.exec(
            insert_query,
            Some(vec![
                SqlStorageValue::String(reply_to.to_string()),
                SqlStorageValue::String(content.to_string()),
            ]),
        )?;
        Ok(())
    }

    /// Marks the user message `event_id` and its reply, if any, as sent.
    fn mark_sent(&self, event_id: &str) -> Result<()> {
        let update_query = "UPDATE messages SET sent = 1 WHERE event_id = ?1 OR reply_to = ?1";
        self.sql.exec(update_query, Some(vec![event_id.into()]))?;
        Ok(())
    }

    /// Returns the messages in the turns after `after`, up to and including `up_to`, oldest
    /// first. `None` leaves that side open.
    fn chat(&self, after: Option<Turn>, up_to: Option<Turn>) -> Result<Vec<Row>> {
        let select_query = format!(
            "{ROW} WHERE (?1 IS NULL OR turn > ?1) \
            AND (?2 IS NULL OR turn <= ?2) ORDER BY turn, id"
        );
        let values = vec![
            after.map(|turn| turn.0).into(),
            up_to.map(|turn| turn.0).into(),
        ];
        self.sql.exec(&select_query, Some(values))?.to_array()
    }

    /// The user's texts from `first_id` on, plus the user text just before it.
    fn recent_user_texts(&self, first_id: i64) -> Result<Vec<Row>> {
        let select_query = format!(
            "{ROW} WHERE chat.role = 'user' AND chat.id >= \
            (SELECT COALESCE(MAX(id), 0) FROM messages WHERE role = 'user' AND id < ?1)"
        );
        self.sql
            .exec(&select_query, Some(vec![first_id.into()]))?
            .to_array()
    }

    /// The messages of one turn: a user text and the reply to it, oldest first.
    fn turn_messages(&self, turn: Turn) -> Result<Vec<Row>> {
        let select_query = format!("{ROW} WHERE turn = ? ORDER BY id");
        self.sql
            .exec(&select_query, Some(vec![turn.0.into()]))?
            .to_array()
    }

    /// Past messages from both sides in the turns before `before_turn`, between `after` and
    /// `before`. With a `query`, the best word matches come first. Without one, the newest.
    fn chat_matches(
        &self,
        query: Option<&str>,
        after: Option<i64>,
        before: Option<i64>,
        before_turn: Turn,
        limit: i64,
    ) -> Result<Vec<Row>> {
        // An FTS5 query: each word, quoted, as a prefix, joined by OR.
        let mut words = Vec::new();
        for word in query
            .unwrap_or_default()
            .split(|c: char| !c.is_alphanumeric())
        {
            if !word.is_empty() {
                words.push(format!("\"{word}\"*"));
            }
        }
        if words.is_empty() && after.is_none() && before.is_none() {
            return Ok(Vec::new());
        }

        let filter = "turn < ?1 AND (?2 IS NULL OR created_at >= ?2) \
            AND (?3 IS NULL OR created_at < ?3)";
        let select_query = if words.is_empty() {
            format!("{ROW} WHERE {filter} ORDER BY id DESC LIMIT {limit}")
        } else {
            format!(
                "{ROW} JOIN messages_fts AS f ON f.rowid = chat.id \
                WHERE {filter} AND messages_fts MATCH ?4 ORDER BY f.rank LIMIT {limit}"
            )
        };
        let mut values = vec![before_turn.0.into(), after.into(), before.into()];
        if !words.is_empty() {
            values.push(words.join(" OR ").into());
        }
        self.sql.exec(&select_query, Some(values))?.to_array()
    }

    /// Counts one run for the user message `event_id`, before the run starts.
    fn record_attempt(&self, event_id: &str) -> Result<()> {
        let update_query = "UPDATE messages SET attempts = attempts + 1 WHERE event_id = ?";
        self.sql.exec(update_query, Some(vec![event_id.into()]))?;
        Ok(())
    }

    /// Returns every user message that is not answered yet, oldest first.
    fn unanswered(&self) -> Result<Vec<UnansweredMessage>> {
        let select_query = "SELECT u.id, u.event_id, u.content, u.attempts, u.created_at, \
            a.content AS response \
            FROM messages AS u LEFT JOIN messages AS a ON a.reply_to = u.event_id \
            WHERE u.role = 'user' AND u.sent = 0 ORDER BY u.id";
        self.sql.exec(select_query, None)?.to_array()
    }

    /// Whether a saved link or file has the URL `url`. A note or a reminder is the model's words,
    /// so its text never counts.
    fn is_saved(&self, url: &str) -> Result<bool> {
        let select_query = "SELECT 1 FROM saved WHERE content = ? AND media != 'note' LIMIT 1";
        let found: Vec<serde_json::Value> = self
            .sql
            .exec(select_query, Some(vec![url.into()]))?
            .to_array()?;
        Ok(!found.is_empty())
    }

    fn upsert_saved(
        &self,
        message_id: i64,
        item: &Media,
        context: Option<&str>,
        vector: Option<Vec<u8>>,
    ) -> Result<Saved> {
        let insert_query = format!(
            "INSERT INTO saved (message_id, media, content, title, context, description, vector, \
            image) VALUES (?, ?, ?, ?, ?, ?, ?, ?) \
            ON CONFLICT (content) DO UPDATE SET message_id = excluded.message_id, \
            title = COALESCE(excluded.title, title), \
            context = COALESCE(excluded.context, context), \
            description = COALESCE(excluded.description, description), \
            vector = COALESCE(excluded.vector, vector), \
            image = COALESCE(excluded.image, image) \
            RETURNING {SAVED}"
        );
        let image = match &item.image_or_video {
            Some((mime, jpeg)) if mime == "image/jpeg" && jpeg.len() <= MAX_IMAGE_BYTES => {
                Some(jpeg.clone())
            }
            _ => None,
        };
        self.sql
            .exec(
                &insert_query,
                Some(vec![
                    message_id.into(),
                    item.kind.get_type().into(),
                    item.content.as_str().into(),
                    item.title.as_deref().into(),
                    context.into(),
                    item.text.as_str().into(),
                    vector.into(),
                    image.into(),
                ]),
            )?
            .one()
    }

    /// Returns the items with search text saved at or after `after` and before `before`,
    /// newest first.
    fn searchable(&self, after: Option<i64>, before: Option<i64>) -> Result<Vec<Saved>> {
        let select_query = format!(
            "SELECT {SAVED} FROM saved WHERE vector IS NOT NULL AND description IS NOT NULL \
            AND (?1 IS NULL OR created_at >= ?1) AND (?2 IS NULL OR created_at < ?2) \
            ORDER BY created_at DESC, id DESC"
        );
        self.sql
            .exec(&select_query, Some(vec![after.into(), before.into()]))?
            .to_array()
    }
}

impl DurableObject for Satchel {
    fn new(state: State, env: Env) -> Self {
        let sql = state.storage().sql();
        sql.exec(SCHEMA, None).expect("schema setup");
        Self {
            sql,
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
        let harness = Harness { satchel: self };
        if let Some(wait) = harness.inbox(&space_id).await? {
            storage.set_alarm(wait).await?;
        }
        Response::ok("ok")
    }
}
