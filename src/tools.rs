use crate::durobj::schema::Schedule;
use jiff::{civil::DateTime, tz::TimeZone, SignedDuration, Span, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Copy, Deserialize)]
pub enum Tapback {
    #[serde(rename = "👍")]
    Like,
    #[serde(rename = "❤️")]
    Love,
    #[serde(rename = "👎")]
    Dislike,
    #[serde(rename = "😂")]
    Laugh,
    #[serde(rename = "‼️")]
    Emphasize,
    #[serde(rename = "❓")]
    Question,
}

pub enum ToolResult {
    Done(String),
    Error(String),
}

impl ToolResult {
    pub fn into_text(self) -> String {
        match self {
            Self::Done(text) => text,
            Self::Error(text) => format!("error: {text}"),
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Section {
    Links,
    Files,
    Notes,
    Reminders,
    Chat,
    Settings,
}

impl Section {
    pub fn of_media(media: &str) -> Self {
        match media {
            "link" => Self::Links,
            "note" => Self::Notes,
            _ => Self::Files,
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Only {
    Reminder,
    Note,
}

#[derive(Deserialize)]
#[serde(tag = "name", content = "input", rename_all = "lowercase")]
pub enum ToolCall {
    React {
        emoji: Tapback,
    },
    Save {
        urls: Vec<String>,
        note: Option<String>,
    },
    Remind(Remind),
    Search(Search),
    Delete(Delete),
    Settings {
        key: String,
        value: String,
    },
    #[serde(rename = "page_link")]
    PageLink {},
}

#[derive(Deserialize)]
pub struct Search {
    pub query: Option<String>,
    pub kind: Option<Section>,
    pub older_than: Option<i64>,
    #[serde(flatten)]
    pub dates: Dates,
}

#[derive(Default, Deserialize)]
pub struct Delete {
    #[serde(default)]
    pub ids: Vec<i64>,
    pub only: Option<Only>,
    #[serde(default)]
    pub chats: Vec<i64>,
    #[serde(default)]
    pub all: Vec<Section>,
    #[serde(flatten)]
    pub dates: Dates,
}

#[derive(Default, Deserialize)]
pub struct Dates {
    after: Option<String>,
    before: Option<String>,
}

impl Dates {
    pub fn bounds(&self, zone: &TimeZone) -> Result<(Option<i64>, Option<i64>), String> {
        let to_second = |at: DateTime| -> Result<i64, String> {
            let timestamp = zone.to_timestamp(at).map_err(|error| error.to_string())?;
            Ok(timestamp.as_second())
        };
        let parse = |at: &str| at.parse::<DateTime>().map_err(|error| error.to_string());
        let after = match self.after.as_deref() {
            Some(at) => {
                let start = parse(at)?;
                let is_day = !at.contains(['T', 't', ' ']);
                let start = if is_day { start.tomorrow() } else { Ok(start) };
                Some(to_second(start.map_err(|error| error.to_string())?)?)
            }
            None => None,
        };
        let before = match self.before.as_deref() {
            Some(at) => Some(to_second(parse(at)?)?),
            None => None,
        };
        Ok((after, before))
    }
}

const MIN_REPEAT: SignedDuration = SignedDuration::from_mins(5);

#[derive(Deserialize)]
struct RawRemind {
    id: Option<i64>,
    note: String,
    at: Option<DateTime>,
    after: Option<Span>,
    repeat: Option<Span>,
    until: Option<DateTime>,
    time_zone: Option<String>,
}

#[derive(Deserialize)]
#[serde(try_from = "RawRemind")]
pub struct Remind {
    /// The pending reminder to move. `None` sets a new one.
    pub id: Option<i64>,
    pub note: String,
    /// The zone of a clock-time reminder (`at`). `None` for a duration (`after`).
    pub at_zone: Option<TimeZone>,
    pub schedule: Schedule,
}

impl TryFrom<RawRemind> for Remind {
    type Error = String;

    fn try_from(raw: RawRemind) -> Result<Self, Self::Error> {
        let time_zone = match raw.time_zone.as_deref() {
            Some(name) => Some(TimeZone::get(name).map_err(|error| error.to_string())?),
            None => None,
        };

        if raw.until.is_some() && time_zone.is_none() {
            return Err("time_zone is required with until".to_string());
        }

        let due = match (raw.at, raw.after, time_zone.clone()) {
            (Some(at), None, Some(zone)) => at.to_zoned_datetime(zone),
            (Some(_), None, None) => return Err("time_zone is required with at".to_string()),
            (None, Some(after), zone) => Timestamp::now()
                .to_zoned_datetime(zone.unwrap_or(TimeZone::UTC))
                .checked_add(after),
            _ => return Err("send exactly one of at or after".to_string()),
        }
        .map_err(|error| error.to_string())?;

        let until_at = match raw.until {
            Some(until) => {
                let until = until
                    .to_zoned_datetime(due.time_zone().clone())
                    .map_err(|error| error.to_string())?;
                Some(until.timestamp().as_second())
            }
            None => None,
        };

        if let Some(repeat) = raw.repeat {
            let next = due.checked_add(repeat).map_err(|error| error.to_string())?;
            if due.duration_until(&next) < MIN_REPEAT {
                return Err(format!(
                    "a reminder can repeat at most every {MIN_REPEAT:#}"
                ));
            }
        }

        Ok(Self {
            id: raw.id,
            note: raw.note,
            at_zone: raw.at.and(time_zone),
            schedule: Schedule {
                due_at: due.timestamp().as_second(),
                repeat: raw.repeat,
                until_at,
            },
        })
    }
}

impl ToolCall {
    pub fn definitions() -> Value {
        json!([
            {
                "name": "react",
                "description": "Send a tapback on the user's newest message. A tapback is your whole reply. Satchel sends no text after it.",
                "input_schema": { "type": "object", "required": ["emoji"], "properties": {
                    "emoji": { "type": "string", "enum": ["👍", "❤️", "👎", "😂", "‼️", "❓"], "description": "👍 confirms saved links and files. Otherwise, the tapback that fits the user's message." },
                }},
            },
            {
                "name": "save",
                "description": "Save links and files from the newest messages, or a note: something the user told you.",
                "input_schema": { "type": "object", "required": ["urls"], "properties": {
                    "urls": { "type": "array", "items": { "type": "string" }, "description": "URLs exactly as they appear in the newest messages. Use a URL from an earlier message only when the user is now telling you what it is. Send [] for a note." },
                    "note": { "type": "string", "description": "The user's words, as they wrote them. With urls, they are saved with those links or files. Without urls, they are saved as a note." },
                }},
            },
            {
                "name": "search",
                "description": "Find or list saved links, files, and notes, and past chat messages. With `query`: the 10 saved items that fit best, and up to 20 past chats. Without `query`: every saved item, newest first, 100 at a time. Filter with `kind`, `after`, and `before`. Each saved item has its id, and each past chat has its chat id.",
                "input_schema": { "type": "object", "properties": {
                    "query": { "type": "string", "description": "What the user is looking for, in a few words, such as \"hip exercise video\" or \"tokyo trip\". Omit it to list everything that fits the other filters, such as when the user asks for all of something or for what is not about a topic." },
                    "kind": { "type": "string", "enum": ["links", "files", "notes"], "description": "Only saved items of this kind, and no chat." },
                    "after": { "type": "string", "description": "The day the user says, such as 2026-11-16 for \"after nov 16\". That day is not included. For \"since nov 16\" or \"on nov 16\", send its start time: 2026-11-16T00:00:00. Work out the day from the \"Now:\" line. Omit it unless the user names a time." },
                    "before": { "type": "string", "description": "The day the user says, such as 2026-11-23 for \"before nov 23\". That day is not included. For \"through nov 23\" or \"on nov 23\", send the next day. Omit it unless the user names a time." },
                    "older_than": { "type": "integer", "description": "To read the next 100 of a list: the id that the last result gave. Send the other filters again." },
                }},
            },
            {
                "name": "remind",
                "description": "Set a reminder, or move a pending one.",
                "input_schema": { "type": "object", "required": ["note"], "properties": {
                    "id": { "type": "integer", "description": "To move a pending reminder: its id from the \"Pending reminders\" list. Send its `repeat` and `until` again, unless the user changes them. Its note stays the same. To change the note, delete the reminder and set a new one. Omit it to set a new reminder." },
                    "note": { "type": "string", "description": "What to remind the user about, in their words." },
                    "at": { "type": "string", "description": "For a clock time or date (\"at 3\", \"friday 9 am\"): the local date and time to fire, no offset, such as 2026-11-24T09:00:00. Send exactly one of `at` or `after`." },
                    "after": { "type": "string", "description": "For an amount of time from now (\"in 1 minute\", \"in 3 months\"): an ISO 8601 duration. PT30S = 30 seconds, PT1M = 1 minute, PT2H = 2 hours, P3D = 3 days, P3M = 3 months. Send exactly one of `at` or `after`." },
                    "time_zone": { "type": "string", "description": "The IANA time zone that `at` and `until` are in, such as America/Los_Angeles: the zone the user names for this reminder, or else the user's zone. Required with `at` or `until`; omit for `after` if unknown." },
                    "repeat": { "type": "string", "description": "ISO 8601 duration between repeats, counted from each due time. P1D = daily, P1W = weekly, P2W = every 2 weeks, P1M = monthly, P1Y = yearly. The shortest repeat is PT5M. Omit for a one-time reminder." },
                    "until": { "type": "string", "description": "For a repeating reminder: the last local date and time it can fire, in `time_zone`, such as 2026-12-31T23:59:00. For \"5 times\", use the time of the fifth fire. Omit to repeat forever." },
                }},
            },
            {
                "name": "delete",
                "description": "Delete things for good: saved items and reminders by id, past chats by chat id, or everything of a kind, with optional dates. Deleting a saved item also deletes every chat message that names it. Put everything in one call.",
                "input_schema": { "type": "object", "properties": {
                    "ids": { "type": "array", "items": { "type": "integer" }, "description": "Ids of saved items and reminders, from a `search` result or the \"Pending reminders\" list." },
                    "only": { "type": "string", "enum": ["reminder", "note"], "description": "With `ids`, when a reminder is on a saved note and the user names only one of them: the one to delete. The other stays. Omit it to delete both." },
                    "chats": { "type": "array", "items": { "type": "integer" }, "description": "Chat ids from a `search` result. Each one is a text from the user and your reply." },
                    "all": { "type": "array", "items": { "type": "string", "enum": ["links", "files", "notes", "reminders", "chat", "settings"] }, "description": "Delete everything of these kinds, or everything of them between `after` and `before`. No search is needed. \"chat\" is the past chat and your memory of it. \"settings\" is what you know about the user." },
                    "after": { "type": "string", "description": "With `all`, by the time it was saved or sent. The day the user says, such as 2026-11-16 for \"after nov 16\". That day is not included. For \"since nov 16\" or \"on nov 16\", send its start time: 2026-11-16T00:00:00. Work out the day from the \"Now:\" line. Omit it unless the user names a time." },
                    "before": { "type": "string", "description": "With `all`, by the time it was saved or sent. The day the user says, such as 2026-11-23 for \"before nov 23\". That day is not included. For \"through nov 23\" or \"on nov 23\", send the next day. Omit it unless the user names a time." },
                }},
            },
            {
                "name": "page_link",
                "description": "Send the user a link to their page. The link also signs them in. Satchel adds it to the end of your reply.",
                "input_schema": { "type": "object", "properties": {} },
            },
            {
                "name": "settings",
                "description": "Set, change, or remove a lasting fact about the user, a preference, or a rule for how you reply. Every setting is in the \"User settings\" list in each prompt.",
                "input_schema": { "type": "object", "required": ["key", "value"], "properties": {
                    "key": { "type": "string", "description": "A short snake_case name, such as diet, partner_name, or reply_style. Use a key from the \"User settings\" list to change it. `time_zone` is the user's time zone: change it when they say where they live or that they moved, with no reminder. It returns the new \"Now:\" line. `page` is who can open the user's page: public or private." },
                    "value": { "type": "string", "description": "The value, in a few words, such as \"vegetarian\" or \"one word only\". For `time_zone`, an IANA time zone, such as America/New_York. An empty value removes the key." },
                }},
            },
        ])
    }
}
