use crate::media::{Media, Read};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use jiff::{tz::TimeZone, Span, Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use worker::{Error, Result, SqlStorage, SqlStorageValue};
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
pub const SCHEMA: &str = r#"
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
    image_ratio REAL,
    data        TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(data)),
    attempts    INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    due_at      INTEGER,
    repeat      TEXT,
    until_at    INTEGER,
    UNIQUE (content),
    CHECK ((image IS NULL) = (image_ratio IS NULL))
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

pub struct Db {
    sql: SqlStorage,
}

/// Every pending reminder, with the links and files saved from its message.
const REMINDERS: &str = "SELECT r.id, r.content, r.due_at, r.repeat, r.until_at, \
    (SELECT group_concat(u.content, char(10)) FROM saved AS u \
    WHERE u.message_id = r.message_id AND u.media != 'note') AS urls \
    FROM saved AS r WHERE r.due_at IS NOT NULL";

const SAVED: &str = "id, media, content, title, context, description, created_at, due_at, \
    image_ratio, vector";

const PAGE_SIZE: i64 = 200;
/// A Durable Object's SQLite holds at most 2 MB in one value.
const MAX_IMAGE_BYTES: usize = 1_000_000;
const PAGE_DESCRIPTION_CHARS: i64 = 500;

const ROW: &str = "SELECT chat.id, chat.turn, chat.role, chat.content, chat.created_at FROM chat";

#[derive(Deserialize)]
struct NextDue {
    due_at: Option<i64>,
}

#[derive(Deserialize)]
struct Image {
    #[serde(with = "serde_bytes")]
    image: Option<Vec<u8>>,
}

#[derive(Deserialize, Serialize)]
pub struct Saved {
    pub id: i64,
    pub media: String,
    /// The URL of a link or file, or the text of a note.
    pub content: String,
    pub title: Option<String>,
    /// The user's words about the item.
    pub context: Option<String>,
    /// The search text from reading the item.
    pub description: Option<String>,
    pub created_at: i64,
    pub due_at: Option<i64>,
    /// Width over height of the preview image, if there is one.
    pub image_ratio: Option<f64>,
    /// Little-endian `f32` bytes from `Agent::embed`.
    #[serde(skip_serializing, deserialize_with = "serde_bytes::deserialize")]
    pub vector: Option<Vec<u8>>,
}

impl Saved {
    /// A pending reminder, or an item that was read. A reminder that ended is not shown.
    pub fn on_page(&self) -> bool {
        self.due_at.is_some() || self.description.is_some()
    }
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
    pub fn key(&self) -> &str {
        match self {
            SettingChange::TimeZone(_) => "time_zone",
            SettingChange::Set { key, .. } | SettingChange::Remove { key } => key,
        }
    }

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

impl Db {
    pub fn open(sql: SqlStorage) -> Result<Self> {
        sql.exec(SCHEMA, None)?;
        Ok(Self { sql })
    }

    /// Returns every pending reminder, soonest first.
    pub fn reminders(&self) -> Result<Vec<Reminder>> {
        let select_query = format!("{REMINDERS} ORDER BY r.due_at");
        self.sql.exec(&select_query, None)?.to_array()
    }

    /// Returns the reminders due at or before `now`, soonest first.
    pub fn due_reminders(&self, now: i64) -> Result<Vec<Reminder>> {
        let select_query = format!("{REMINDERS} AND r.due_at <= ? ORDER BY r.due_at");
        self.sql
            .exec(&select_query, Some(vec![now.into()]))?
            .to_array()
    }

    /// Returns the pending reminder `id`, if there is one.
    pub fn reminder(&self, id: i64) -> Result<Option<Reminder>> {
        let select_query = format!("{REMINDERS} AND r.id = ?");
        let mut rows: Vec<Reminder> = self
            .sql
            .exec(&select_query, Some(vec![id.into()]))?
            .to_array()?;
        Ok(rows.pop())
    }

    /// Returns when the soonest pending reminder is due.
    pub fn next_due(&self) -> Result<Option<i64>> {
        let select_query = "SELECT min(due_at) AS due_at FROM saved WHERE due_at IS NOT NULL";
        Ok(self.sql.exec(select_query, None)?.one::<NextDue>()?.due_at)
    }

    /// Sets when saved item `id` fires and how it repeats. A `None` schedule ends the reminder.
    pub fn set_reminder(&self, id: i64, schedule: Option<&Schedule>) -> Result<Saved> {
        let update_query = format!(
            "UPDATE saved SET due_at = ?, repeat = ?, until_at = ? WHERE id = ? RETURNING {SAVED}"
        );
        let (due_at, repeat, until_at) = schedule.map_or((None, None, None), |schedule| {
            (
                Some(schedule.due_at),
                schedule.repeat.map(|repeat| repeat.to_string()),
                schedule.until_at,
            )
        });
        self.sql
            .exec(
                &update_query,
                Some(vec![
                    due_at.into(),
                    repeat.into(),
                    until_at.into(),
                    id.into(),
                ]),
            )?
            .one()
    }

    pub fn settings(&self) -> Result<Vec<Setting>> {
        let select_query =
            "SELECT key, value, said_at FROM settings WHERE value IS NOT NULL ORDER BY key";
        self.sql.exec(select_query, None)?.to_array()
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        for setting in self.settings()? {
            if setting.key == key {
                return Ok(Some(setting.value));
            }
        }
        Ok(None)
    }

    /// A change said before the stored one changes nothing. The same value keeps its first date.
    pub fn change_setting(&self, change: &SettingChange, said_at: i64) -> Result<()> {
        let value = match change {
            SettingChange::TimeZone(zone) => {
                Some(zone.iana_name().ok_or("the time zone has no IANA name")?)
            }
            SettingChange::Set { value, .. } => Some(value.as_str()),
            SettingChange::Remove { .. } => None,
        };
        let upsert_query = "INSERT INTO settings (key, value, said_at) VALUES (?, ?, ?) \
            ON CONFLICT (key) DO UPDATE SET value = excluded.value, said_at = excluded.said_at \
            WHERE excluded.said_at >= settings.said_at AND excluded.value IS NOT settings.value";
        self.sql.exec(
            upsert_query,
            Some(vec![change.key().into(), value.into(), said_at.into()]),
        )?;
        Ok(())
    }

    pub fn page_is_public(&self) -> Result<bool> {
        Ok(self.setting("page")?.as_deref() == Some("public"))
    }

    pub fn new_token(&self, kind: Token) -> Result<String> {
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

    pub fn take_sign_in_token(&self, token: &str) -> Result<bool> {
        let delete_query = "DELETE FROM sign_in_tokens \
            WHERE token_hash = ? AND expires_at > unixepoch() RETURNING expires_at";
        let found: Vec<serde_json::Value> = self
            .sql
            .exec(delete_query, Some(vec![Self::hash(token).into()]))?
            .to_array()?;
        Ok(!found.is_empty())
    }

    pub fn has_session(&self, session: &str) -> Result<bool> {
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

    pub fn summary(&self) -> Result<Option<Summary>> {
        let select_query = "SELECT through, text FROM summary";
        let mut rows: Vec<Summary> = self.sql.exec(select_query, None)?.to_array()?;
        Ok(rows.pop())
    }

    /// Writes nothing if a reset deleted the rows during the model call. Returns whether it
    /// wrote. The facts get the date of the first row.
    pub fn save_compaction(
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

    /// Inserts the user's message; returns `false` if `event_id` was already saved.
    pub fn save_user_message(&self, event_id: &str, content: &str) -> Result<bool> {
        let insert_query = "INSERT OR IGNORE INTO messages (role, event_id, content) \
            VALUES ('user', ?, ?)";
        let cursor = self.sql.exec(
            insert_query,
            Some(vec![
                SqlStorageValue::String(event_id.to_string()),
                SqlStorageValue::String(content.to_string()),
            ]),
        )?;
        Ok(cursor.rows_written() > 0)
    }

    /// Inserts the assistant's reply, linked to the user message it answers via `reply_to`.
    /// The reply is unsent until `mark_sent`, and `inbox` sends it again until then.
    pub fn save_agent_message(&self, reply_to: &str, content: &str) -> Result<()> {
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
    pub fn mark_sent(&self, event_id: &str) -> Result<()> {
        let update_query = "UPDATE messages SET sent = 1 WHERE event_id = ?1 OR reply_to = ?1";
        self.sql.exec(update_query, Some(vec![event_id.into()]))?;
        Ok(())
    }

    /// Returns the messages in the turns after `after`, up to and including `up_to`, oldest
    /// first. `None` leaves that side open.
    pub fn chat(&self, after: Option<Turn>, up_to: Option<Turn>) -> Result<Vec<Row>> {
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
    pub fn recent_user_texts(&self, first_id: i64) -> Result<Vec<Row>> {
        let select_query = format!(
            "{ROW} WHERE chat.role = 'user' AND chat.id >= \
            (SELECT COALESCE(MAX(id), 0) FROM messages WHERE role = 'user' AND id < ?1)"
        );
        self.sql
            .exec(&select_query, Some(vec![first_id.into()]))?
            .to_array()
    }

    /// The messages of one turn: a user text and the reply to it, oldest first.
    pub fn turn_messages(&self, turn: Turn) -> Result<Vec<Row>> {
        let select_query = format!("{ROW} WHERE turn = ? ORDER BY id");
        self.sql
            .exec(&select_query, Some(vec![turn.0.into()]))?
            .to_array()
    }

    /// Past messages from both sides in the turns before `before_turn`, between `after` and
    /// `before`. With a `query`, the best word matches come first. Without one, the newest.
    pub fn chat_matches(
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
    pub fn record_attempt(&self, event_id: &str) -> Result<()> {
        let update_query = "UPDATE messages SET attempts = attempts + 1 WHERE event_id = ?";
        self.sql.exec(update_query, Some(vec![event_id.into()]))?;
        Ok(())
    }

    /// Returns every user message that is not answered yet, oldest first.
    pub fn unanswered(&self) -> Result<Vec<UnansweredMessage>> {
        let select_query = "SELECT u.id, u.event_id, u.content, u.attempts, u.created_at, \
            a.content AS response \
            FROM messages AS u LEFT JOIN messages AS a ON a.reply_to = u.event_id \
            WHERE u.role = 'user' AND u.sent = 0 ORDER BY u.id";
        self.sql.exec(select_query, None)?.to_array()
    }

    pub fn saved(&self, content: &str) -> Result<Option<Saved>> {
        let select_query = format!("SELECT {SAVED} FROM saved WHERE content = ?");
        let mut rows: Vec<Saved> = self
            .sql
            .exec(&select_query, Some(vec![content.into()]))?
            .to_array()?;
        Ok(rows.pop())
    }

    /// Whether a saved link or file has the URL `url`. A note or a reminder is the model's words,
    /// so its text never counts.
    pub fn is_saved(&self, url: &str) -> Result<bool> {
        let select_query =
            format!("SELECT {SAVED} FROM saved WHERE content = ? AND media != 'note' LIMIT 1");
        let rows: Vec<Saved> = self
            .sql
            .exec(&select_query, Some(vec![url.into()]))?
            .to_array()?;
        Ok(!rows.is_empty())
    }

    /// Saves `item` with the user's words and what reading it found, and returns its row. Saving
    /// the same item again, from any message, keeps the first row and updates it. A reminder has no
    /// reading.
    ///
    /// ```text
    /// +----+-------+------------------------+--------------+---------+------------------+-------------+
    /// | id | media | content                | title        | context | description      | image_ratio |
    /// +----+-------+------------------------+--------------+---------+------------------+-------------+
    /// | 8  | link  | https://zillow.com/123 | Sunset Lofts | for mom | "Sunset Lofts…"  | 1.91        |
    /// +----+-------+------------------------+--------------+---------+------------------+-------------+
    /// | 9  | note  | call mom sunday        | NULL         | NULL    | call mom sunday  | NULL        |
    /// +----+-------+------------------------+--------------+---------+------------------+-------------+
    /// ```
    pub fn insert_saved(
        &self,
        message_id: i64,
        item: &dyn Media,
        context: Option<&str>,
        read: Option<(Read, Vec<u8>)>,
    ) -> Result<Saved> {
        let data = serde_json::to_string(&item.data())?;
        let insert_query = format!(
            "INSERT INTO saved (message_id, media, content, title, context, description, vector, \
            image, image_ratio, data) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
            ON CONFLICT (content) DO UPDATE SET message_id = excluded.message_id, \
            title = COALESCE(excluded.title, title), \
            context = COALESCE(excluded.context, context), \
            description = COALESCE(excluded.description, description), \
            vector = COALESCE(excluded.vector, vector), \
            image = COALESCE(excluded.image, image), \
            image_ratio = COALESCE(excluded.image_ratio, image_ratio) \
            RETURNING {SAVED}"
        );
        let (title, description, vector, media) = match read {
            Some((read, vector)) => (read.title, Some(read.text), Some(vector), read.media),
            None => (None, None, None, None),
        };
        let (image, image_ratio) = match media {
            Some((mime, jpeg)) if mime == "image/jpeg" && jpeg.len() <= MAX_IMAGE_BYTES => {
                match imagesize::blob_size(&jpeg) {
                    Ok(size) if size.height > 0 => {
                        let ratio = size.width as f64 / size.height as f64;
                        (Some(jpeg), Some(ratio))
                    }
                    _ => (None, None),
                }
            }
            _ => (None, None),
        };
        self.sql
            .exec(
                &insert_query,
                Some(vec![
                    message_id.into(),
                    item.get_type().into(),
                    item.content().into(),
                    title.into(),
                    context.into(),
                    description.into(),
                    vector.into(),
                    image.into(),
                    image_ratio.into(),
                    data.into(),
                ]),
            )?
            .one()
    }

    /// Returns the newest items the page shows, newest first, each with the start of its
    /// description. The whole list goes to the page in one WebSocket message.
    pub fn page_items(&self) -> Result<Vec<Saved>> {
        let select_query = format!(
            "SELECT id, media, content, title, context, \
            substr(description, 1, {PAGE_DESCRIPTION_CHARS}) AS description, created_at, due_at, \
            image_ratio, NULL AS vector FROM saved \
            WHERE due_at IS NOT NULL OR description IS NOT NULL \
            ORDER BY created_at DESC, id DESC LIMIT {PAGE_SIZE}"
        );
        self.sql.exec(&select_query, None)?.to_array()
    }

    pub fn image(&self, id: i64) -> Result<Option<Vec<u8>>> {
        let select_query = "SELECT image FROM saved WHERE id = ?";
        let mut rows: Vec<Image> = self
            .sql
            .exec(select_query, Some(vec![id.into()]))?
            .to_array()?;
        Ok(rows.pop().and_then(|row| row.image))
    }

    /// Returns the items with search text saved at or after `after` and before `before`,
    /// newest first.
    pub fn searchable(&self, after: Option<i64>, before: Option<i64>) -> Result<Vec<Saved>> {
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
