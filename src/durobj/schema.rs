use super::REMINDER_EVENT_PREFIX;
use jiff::{tz::TimeZone, Span, Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};
use worker::{Result, SqlStorage};

// --- messages ------------------------------------------------------------------------------------

// `messages`: every text the user sent and every reply. `sent` on a user message means it was
// answered, by its own reply or a later one. `thread` on a swipe reply: the iMessage thread it
// replies in. `tools` on a reply: the tool calls that made it and their results.
// +----+-----------+------------------+----------+----------+------+------------+
// | id | role      | content          | event_id | reply_to | sent | created_at |
// +----+-----------+------------------+----------+----------+------+------------+
// | 1  | user      | "what was that…" | evt_1    | NULL     | 1    | 1761600000 |
// +----+-----------+------------------+----------+----------+------+------------+
// | 2  | assistant | "Sunset Lofts…"  | NULL     | evt_1    | 0    | 1761600002 |
// +----+-----------+------------------+----------+----------+------+------------+
pub const CREATE_MESSAGES: &str = r#"
CREATE TABLE IF NOT EXISTS messages (
    id         INTEGER PRIMARY KEY,
    role       TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
    content    TEXT NOT NULL,
    event_id   TEXT UNIQUE,
    reply_to   TEXT UNIQUE REFERENCES messages(event_id) ON DELETE CASCADE,
    thread     TEXT,
    tools      TEXT,
    sent       INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    CHECK ((role = 'user') = (event_id IS NOT NULL)),
    CHECK ((role = 'assistant') = (reply_to IS NOT NULL))
) STRICT;
"#;

#[derive(Deserialize)]
pub struct UnansweredMessage {
    pub id: i64,
    pub event_id: String,
    pub content: String,
    pub thread: Option<String>,
    pub created_at: i64,
}

impl UnansweredMessage {
    pub fn turn(&self) -> Turn {
        Turn(self.id)
    }

    pub fn is_reminder(&self) -> bool {
        self.event_id.starts_with(REMINDER_EVENT_PREFIX)
    }
}

// --- chat ----------------------------------------------------------------------------------------

// `chat`: a view of `messages`. `turn` is the id of the user message a row answers.
// +----+------+-----------+------------------+------------+
// | id | turn | role      | content          | created_at |
// +----+------+-----------+------------------+------------+
// | 1  | 1    | user      | "what was that…" | 1761600000 |
// +----+------+-----------+------------------+------------+
// | 2  | 1    | assistant | "Sunset Lofts…"  | 1761600002 |
// +----+------+-----------+------------------+------------+
pub const CREATE_CHAT: &str = r#"
CREATE VIEW IF NOT EXISTS chat AS
    SELECT m.id, COALESCE(u.id, m.id) AS turn, m.role, m.content, m.thread, m.tools, m.created_at
    FROM messages AS m LEFT JOIN messages AS u ON u.event_id = m.reply_to;
"#;

/// A user text and the reply to it share one turn: the id of the text.
#[derive(Clone, Copy, Deserialize, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct Turn(pub i64);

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
    pub thread: Option<String>,
    pub tools: Option<String>,
    pub created_at: i64,
}

// --- messages_fts --------------------------------------------------------------------------------

// `messages_fts`: the full-text index of `messages.content`, for `chat_matches`.
// +-------+------------------+
// | rowid | content          |
// +-------+------------------+
// | 1     | "what was that…" |
// +-------+------------------+
pub const CREATE_MESSAGES_FTS: &str = r#"
CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
    content, content = 'messages', content_rowid = 'id', tokenize = 'porter unicode61'
);

CREATE TRIGGER IF NOT EXISTS messages_fts_insert AFTER INSERT ON messages BEGIN
    INSERT INTO messages_fts (rowid, content) VALUES (new.id, new.content);
END;

CREATE TRIGGER IF NOT EXISTS messages_fts_delete AFTER DELETE ON messages BEGIN
    INSERT INTO messages_fts (messages_fts, rowid, content) VALUES ('delete', old.id, old.content);
END;
"#;

// --- saved ---------------------------------------------------------------------------------------

// `saved`: every saved link, file, and note. A row with `due_at` is a pending reminder.
// +----+------------+-------+----------------+----------------+---------------+--------------+--------+--------+-------------+------------+------------+--------+----------+
// | id | message_id | media | content        | title          | description   | context      | vector | image  | image_ratio | created_at | due_at     | repeat | until_at |
// +----+------------+-------+----------------+----------------+---------------+--------------+--------+--------+-------------+------------+------------+--------+----------+
// | 1  | 1          | link  | "https://sun…" | "Sunset Lofts" | "2br lofts…"  | "for austin" | <blob> | <blob> | 1.91        | 1761600000 | NULL       | NULL   | NULL     |
// +----+------------+-------+----------------+----------------+---------------+--------------+--------+--------+-------------+------------+------------+--------+----------+
// | 2  | 3          | note  | "laundry"      | NULL           | "laundry"     | NULL         | NULL   | NULL   | NULL        | 1761600100 | 1761686400 | "P1W"  | NULL     |
// +----+------------+-------+----------------+----------------+---------------+--------------+--------+--------+-------------+------------+------------+--------+----------+
pub const CREATE_SAVED: &str = r#"
CREATE TABLE IF NOT EXISTS saved (
    id          INTEGER PRIMARY KEY,
    message_id  INTEGER NOT NULL,
    media       TEXT NOT NULL CHECK (media IN ('link', 'note', 'image', 'video', 'voice', 'contact', 'location', 'file')),
    content     TEXT NOT NULL,
    title       TEXT,
    description TEXT,
    context     TEXT,
    vector      BLOB,
    image       BLOB,
    image_ratio REAL,
    created_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    due_at      INTEGER,
    repeat      TEXT,
    until_at    INTEGER,
    UNIQUE (content)
) STRICT;

CREATE INDEX IF NOT EXISTS saved_due ON saved (due_at) WHERE due_at IS NOT NULL;
"#;

#[derive(Clone, Deserialize, Serialize)]
pub struct Saved {
    pub id: i64,
    #[serde(skip_serializing)]
    pub message_id: Option<i64>,
    pub media: String,
    /// The URL of a link or file, or the text of a note.
    pub content: String,
    pub title: Option<String>,
    pub context: Option<String>,
    pub description: Option<String>,
    pub created_at: i64,
    pub due_at: Option<i64>,
    pub image_ratio: Option<f64>,
    /// Little-endian `f32` bytes from `Agent::embed`.
    #[serde(skip_serializing, deserialize_with = "serde_bytes::deserialize")]
    pub vector: Option<Vec<u8>>,
}

impl Saved {
    /// The row as someone who is not signed in gets it from a public page: without what the page
    /// does not show, such as the URL of the original file and the phone numbers of a contact.
    pub fn for_visitor(mut self) -> Self {
        if !matches!(self.media.as_str(), "link" | "note") {
            self.content = self.content.rsplit('/').next().unwrap_or_default().into();
        }
        if matches!(
            self.media.as_str(),
            "contact" | "location" | "file" | "video"
        ) {
            self.description = None;
        }
        self
    }
}

#[derive(Deserialize)]
pub struct Image {
    #[serde(with = "serde_bytes")]
    pub image: Option<Vec<u8>>,
}

/// Every pending reminder, with the links and files saved from its message.
pub const SELECT_REMINDERS: &str = "SELECT r.id, r.content, r.due_at, r.repeat, r.until_at, \
    (SELECT group_concat(u.content, char(10)) FROM saved AS u \
    WHERE u.message_id = r.message_id AND u.media != 'note') AS urls \
    FROM saved AS r WHERE r.due_at IS NOT NULL";

#[derive(Deserialize)]
pub struct NextDue {
    pub due_at: Option<i64>,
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

// --- settings ------------------------------------------------------------------------------------

// `settings`: facts and preferences the user stated. said_at dates each one.
// +-----------+-----------------------+------------+
// | key       | value                 | said_at    |
// +-----------+-----------------------+------------+
// | time_zone | "America/Los_Angeles" | 1761600000 |
// +-----------+-----------------------+------------+
// | page      | "public"              | 1761600200 |
// +-----------+-----------------------+------------+
pub const CREATE_SETTINGS: &str = r#"
CREATE TABLE IF NOT EXISTS settings (
    key     TEXT PRIMARY KEY,
    value   TEXT,
    said_at INTEGER NOT NULL
) STRICT;
"#;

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

// --- sign_in_tokens and sessions -----------------------------------------------------------------

// `sign_in_tokens`: the hash of each page sign-in link.
// +-------------+------------+
// | token_hash  | expires_at |
// +-------------+------------+
// | "9f86d08…"  | 1761600600 |
// +-------------+------------+
pub const CREATE_SIGN_IN_TOKENS: &str = r#"
CREATE TABLE IF NOT EXISTS sign_in_tokens (
    token_hash TEXT PRIMARY KEY,
    expires_at INTEGER NOT NULL
) STRICT;
"#;

// `sessions`: the hash of each page session cookie.
// +-------------+------------+
// | token_hash  | expires_at |
// +-------------+------------+
// | "9f86d08…"  | 1761600600 |
// +-------------+------------+
pub const CREATE_SESSIONS: &str = r#"
CREATE TABLE IF NOT EXISTS sessions (
    token_hash TEXT PRIMARY KEY,
    expires_at INTEGER NOT NULL
) STRICT;
"#;

pub const SHORTEN_OLD_SESSIONS: &str =
    "UPDATE sessions SET expires_at = unixepoch() + 90 * 24 * 60 * 60 \
    WHERE expires_at > unixepoch() + 90 * 24 * 60 * 60";

pub enum Token {
    SignIn,
    Session,
}

impl Token {
    pub fn lifetime_seconds(&self) -> i64 {
        match self {
            Token::SignIn => 10 * 60,
            Token::Session => 90 * 24 * 60 * 60,
        }
    }

    pub fn bytes(&self) -> usize {
        match self {
            Token::SignIn => 16,
            Token::Session => 32,
        }
    }

    pub fn table(&self) -> &'static str {
        match self {
            Token::SignIn => "sign_in_tokens",
            Token::Session => "sessions",
        }
    }
}

// --- summary -------------------------------------------------------------------------------------

// `summary`: one row, the compaction summary of every turn up to `through`.
// +----+---------+-----------------------------------+
// | id | through | text                              |
// +----+---------+-----------------------------------+
// | 1  | 40      | "The user is moving to Austin…"   |
// +----+---------+-----------------------------------+
pub const CREATE_SUMMARY: &str = r#"
CREATE TABLE IF NOT EXISTS summary (
    id      INTEGER PRIMARY KEY CHECK (id = 1),
    through INTEGER NOT NULL,
    text    TEXT NOT NULL
) STRICT;
"#;

/// The summary of every turn up to and including `through`.
#[derive(Deserialize)]
pub struct Summary {
    pub through: Turn,
    pub text: String,
}

// --- Schema --------------------------------------------------------------------------------------

pub const SCHEMA: [&str; 9] = [
    CREATE_MESSAGES,
    CREATE_CHAT,
    CREATE_MESSAGES_FTS,
    CREATE_SAVED,
    CREATE_SETTINGS,
    CREATE_SIGN_IN_TOKENS,
    CREATE_SESSIONS,
    SHORTEN_OLD_SESSIONS,
    CREATE_SUMMARY,
];

pub fn update_old_tables(sql: &SqlStorage) -> Result<()> {
    let old_query = "SELECT name FROM sqlite_master WHERE type = 'table' AND (\
        (name = 'saved' AND sql LIKE '%REFERENCES messages%') \
        OR (name = 'messages' AND sql NOT LIKE '%ON DELETE CASCADE%'))";
    let old_tables: Vec<serde_json::Value> = sql.exec(old_query, None)?.to_array()?;
    if old_tables.is_empty() {
        return Ok(());
    }
    let new_saved = CREATE_SAVED.replace(" saved (", " new_saved (");
    let new_messages = CREATE_MESSAGES.replace("messages", "new_messages");
    for statement in [
        "DROP TABLE IF EXISTS new_saved",
        "DROP TABLE IF EXISTS new_messages",
        new_saved.as_str(),
        "INSERT INTO new_saved (id, message_id, media, content, title, description, context, \
            vector, image, image_ratio, created_at, due_at, repeat, until_at) \
            SELECT id, message_id, media, content, title, description, context, \
            vector, image, image_ratio, created_at, due_at, repeat, until_at FROM saved",
        "DROP TABLE saved",
        "ALTER TABLE new_saved RENAME TO saved",
        new_messages.as_str(),
        "INSERT INTO new_messages (id, role, content, event_id, reply_to, thread, tools, sent, \
            created_at) SELECT id, role, content, event_id, reply_to, thread, tools, sent, \
            created_at FROM messages ORDER BY id",
        "DROP VIEW IF EXISTS chat",
        "DROP TABLE messages",
        "ALTER TABLE new_messages RENAME TO messages",
    ] {
        sql.exec(statement, None)?;
    }
    Ok(())
}
