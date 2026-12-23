use crate::agent::Agent;
use crate::linq::{LinqClient, Part};
use crate::media::{Kind, Link, Media};
use crate::tools::{Only, Remind, Search, Tapback, ToolCall, ToolResult};
use crate::usernames::Usernames;
use crate::{page_suffix, EVENT_ID_HEADER, SPACE_ID_HEADER, SWIPED_ON_HEADER};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use jiff::{tz::TimeZone, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use worker::{
    console_error, durable_object, DurableObject, Env, Error, Method, Request, Response, Result,
    SqlStorage, SqlStorageValue, State, Url, WebSocket, WebSocketIncomingMessage, WebSocketPair,
};

mod apps;
mod context;
mod harness;
mod mcp;
mod reply;
pub mod schema;
mod storage;

use schema::*;

// --- Satchel -------------------------------------------------------------------------------------

#[durable_object]
pub struct Satchel {
    state: State,
    sql: SqlStorage,
    agent: Agent,
    linq: LinqClient,
    env: Env,
}

impl DurableObject for Satchel {
    fn new(state: State, env: Env) -> Self {
        let sql = state.storage().sql();
        for create in SCHEMA {
            sql.exec(create, None).expect("schema setup");
        }
        Self {
            sql,
            agent: Agent::from_env(&env).expect("agent setup"),
            linq: LinqClient::from_env(&env).expect("linq setup"),
            state,
            env,
        }
    }

    async fn fetch(&self, req: Request) -> Result<Response> {
        let path = req.path();
        match (req.method(), path.as_str()) {
            (Method::Get, "/api/apps")
            | (
                Method::Post,
                "/api/visibility" | "/api/delete" | "/api/apps/allow" | "/api/apps/disconnect",
            ) if !self.signed_in(&req)? => Self::error(401, "Sign in first."),
            (Method::Get, image) if image.starts_with("/api/images/") => {
                self.image(&req, &image["/api/images/".len()..])
            }
            (Method::Post, "/") => self.receive_text(req).await,
            (Method::Get, "/api/page") => self.page(&req),
            (Method::Get, "/api/items") => self.items(&req),
            (Method::Post, "/api/sign-in") => self.sign_in(req).await,
            (Method::Post, "/api/visibility") => self.set_visibility(req).await,
            (Method::Post, "/api/delete") => self.delete_from_page(req).await,
            (Method::Get, "/api/apps") => self.apps(),
            (Method::Post, "/api/apps/request" | "/api/apps/allow") => self.answer_app(req).await,
            (Method::Post, "/api/apps/disconnect") => self.disconnect_app(req).await,
            (Method::Post, "/oauth/token") => self.issue_tokens(req).await,
            (_, "/mcp") => self.mcp(req).await,
            // Only `Api::staging_sign_in` sends this. The username is the query.
            (Method::Get, "/staging/sign-in") => {
                Response::ok(self.page_link(req.url()?.query().unwrap_or_default())?)
            }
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

    async fn websocket_message(
        &self,
        socket: WebSocket,
        _message: WebSocketIncomingMessage,
    ) -> Result<()> {
        socket.close(Some(1003), Some("the page only listens"))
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

impl Satchel {
    pub const BINDING: &str = "SATCHEL";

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
            for create in SCHEMA {
                storage.sql().exec(create, None)?;
            }
            self.close_connections();
        }

        let thread = match req.headers().get(SWIPED_ON_HEADER)? {
            Some(swiped_on) => Some(self.linq.thread(&swiped_on, &event_id).await?),
            None => None,
        };
        self.save_user_message(&event_id, &text, thread.as_deref())?;
        let debounced = Timestamp::now().as_second() + DEBOUNCE;
        let wake_at = self
            .get_next_reminder_at()?
            .unwrap_or(debounced)
            .min(debounced);
        storage.put(SPACE_ID_KEY, &space_id).await?;
        storage.set_alarm(Self::wait_until(wake_at)).await?;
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
        let delete_query = "DELETE FROM sign_in_tokens \
            WHERE token_hash = ? AND expires_at > unixepoch() RETURNING expires_at";
        let used: Vec<serde_json::Value> = self
            .sql
            .exec(delete_query, Some(vec![Self::hash(&sign_in.token).into()]))?
            .to_array()?;
        if used.is_empty() {
            return Self::error(401, "This sign-in link expired or was already used.");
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

    async fn delete_from_page(&self, mut req: Request) -> Result<Response> {
        let Ok(request) = req.json::<DeleteRequest>().await else {
            return Response::error("bad request", 400);
        };
        let deletion = match self.delete(request.id, None).await? {
            Deletion::Deleted => "deleted",
            Deletion::ReminderOff => "reminder-off",
            Deletion::NoteOff => "note-off",
            Deletion::Missing => "missing",
        };
        Self::json(json!({ "deletion": deletion }))
    }

    fn items(&self, req: &Request) -> Result<Response> {
        if !self.can_view(req)? {
            return Response::error("This page is private.", 401);
        }
        let upgrade = req.headers().get("upgrade")?;
        if !upgrade.is_some_and(|upgrade| upgrade.eq_ignore_ascii_case("websocket")) {
            return Response::error("expected a WebSocket", 426);
        }
        let select_query = format!(
            "SELECT id, media, content, title, context, \
            substr(description, 1, {PAGE_DESCRIPTION_CHARS}) AS description, created_at, due_at, \
            image_ratio, NULL AS vector FROM saved \
            WHERE due_at IS NOT NULL OR vector IS NOT NULL \
            ORDER BY created_at DESC, id DESC LIMIT {PAGE_SIZE}"
        );
        let items: Vec<Saved> = self.sql.exec(&select_query, None)?.to_array()?;
        let pair = WebSocketPair::new()?;
        self.state.accept_web_socket(&pair.server);
        if let Some(session) = Self::session(req)? {
            pair.server.serialize_attachment(session)?;
        }
        pair.server.send(&json!({ "items": items }))?;
        Response::from_websocket(pair.client)
    }

    fn image(&self, req: &Request, id: &str) -> Result<Response> {
        if !self.can_view(req)? {
            return Response::error("This page is private.", 401);
        }
        let Ok(id) = id.parse::<i64>() else {
            return Response::error("not found", 404);
        };
        let select_query = "SELECT image FROM saved WHERE id = ?";
        let mut rows: Vec<Image> = self
            .sql
            .exec(select_query, Some(vec![id.into()]))?
            .to_array()?;
        let Some(jpeg) = rows.pop().and_then(|row| row.image) else {
            return Response::error("not found", 404);
        };
        let mut response = Response::from_bytes(jpeg)?;
        response.headers_mut().set("content-type", "image/jpeg")?;
        response.headers_mut().set("cache-control", "no-store")?;
        Ok(response)
    }

    fn send_to_connections(&self, message: PageUpdate) {
        let public = self.page_is_public().unwrap_or(false);
        for socket in self.state.get_websockets() {
            let session: Option<String> = socket.deserialize_attachment().unwrap_or(None);
            let signed_in = match session {
                Some(session) => self.has_session(&session).unwrap_or(false),
                None => false,
            };
            if public || signed_in {
                let _ = socket.send(&message);
            } else {
                let _ = socket.close(Some(1000), Some("access changed"));
            }
        }
    }

    fn close_connections(&self) {
        for socket in self.state.get_websockets() {
            let _ = socket.close(Some(1000), Some("access changed"));
        }
    }

    fn can_view(&self, req: &Request) -> Result<bool> {
        Ok(self.page_is_public()? || self.signed_in(req)?)
    }

    fn signed_in(&self, req: &Request) -> Result<bool> {
        match Self::session(req)? {
            Some(session) => self.has_session(&session),
            None => Ok(false),
        }
    }

    fn session(req: &Request) -> Result<Option<String>> {
        let Some(cookies) = req.headers().get("cookie")? else {
            return Ok(None);
        };
        for cookie in cookies.split(';') {
            if let Some(session) = cookie.trim().strip_prefix(&format!("{SESSION_COOKIE}=")) {
                return Ok(Some(session.to_string()));
            }
        }
        Ok(None)
    }

    fn error(status: u16, error: &str) -> Result<Response> {
        Ok(Self::json(json!({ "error": error }))?.with_status(status))
    }

    fn json(body: serde_json::Value) -> Result<Response> {
        let mut response = Response::from_json(&body)?;
        response.headers_mut().set("cache-control", "no-store")?;
        Ok(response)
    }
}

// --- Types ---------------------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum PageUpdate {
    Item(Saved),
    Removed(i64),
}

impl PageUpdate {
    fn for_row(mut row: Saved) -> Self {
        if row.due_at.is_none() && row.vector.is_none() {
            return Self::Removed(row.id);
        }
        if let Some(description) = &mut row.description {
            *description = description.chars().take(PAGE_DESCRIPTION_CHARS).collect();
        }
        Self::Item(row)
    }
}

#[derive(Deserialize)]
struct SignIn {
    token: String,
}

#[derive(Deserialize)]
struct Visibility {
    public: bool,
}

#[derive(Deserialize)]
struct DeleteRequest {
    id: i64,
}

/// The model's reply to the texts sent together.
pub(super) struct AgentReply {
    text: String,
    tools: Option<String>,
    deleted_an_item: bool,
}

pub(super) enum Deletion {
    Deleted,
    ReminderOff,
    NoteOff,
    Missing,
}

/// The model's JSON from the delete prompt.
#[derive(Deserialize)]
struct SummaryRewrite {
    summary: String,
}

/// The model's JSON from the compact prompt.
#[derive(Deserialize)]
struct Compaction {
    summary: String,
    facts: Vec<Fact>,
}

#[derive(Deserialize)]
struct Fact {
    key: String,
    value: String,
}

// --- Constants -----------------------------------------------------------------------------------

/// Storage key for the space the alarm replies into.
const SPACE_ID_KEY: &str = "space_id";

const SESSION_COOKIE: &str = "__Host-session";

const PAGE_SIZE: i64 = 200;

/// The `message_id` of what a connected app saves. No text has it, because their ids start at 1.
const APP_SAVE_ID: i64 = 0;
const ALREADY_SAVED: &str = "the user already saved this, so it is unchanged";
const TOKEN_BYTES: usize = 32;
/// An app swaps its one-time code right after the user taps Allow.
const APP_CODE_SECONDS: i64 = 5 * 60;
const APP_ACCESS_SECONDS: i64 = 60 * 60;
/// An app that loses the answer to a refresh, or sends two at once, can repeat it for this long.
const APP_REPEAT_SECONDS: i64 = 60;
/// An app that does not come back for this long must ask again.
const APP_IDLE_SECONDS: i64 = 90 * 24 * 60 * 60;

const MAX_IMAGE_BYTES: usize = 1_000_000;

const PAGE_DESCRIPTION_CHARS: usize = 500;

const SYSTEM_PROMPT: &str = include_str!("../prompts/system_prompt.md");

const COMPACT_PROMPT: &str = include_str!("../prompts/compact.md");

const DELETE_PROMPT: &str = include_str!("../prompts/delete.md");

const COMPACT_AT_TOKENS: usize = 80_000;

const SUMMARY_MAX_CHARS: usize = 2_400;

const KEEP_RECENT: usize = 10;

const SORRY: &str = "I couldn't save that. Send it again if you want it saved.";

const REMINDER_EVENT_PREFIX: &str = "reminder:";

/// Starts the text of a due reminder. Satchel stores it as a user message.
const REMINDER_DUE: &str = "Reminder due: ";

/// Seconds Satchel waits after a text for more texts. Texts sent together then get one reply.
const DEBOUNCE: i64 = 1;

/// The most model calls in one reply. It stops a model that keeps calling tools.
const MAX_STEPS: usize = 6;

const SEARCH_RESULTS: usize = 10;

const RRF_K: f32 = 60.0;

/// Chat search: the word matches read, and the turns returned.
const CHAT_MATCHES: i64 = 60;

const CHAT_HITS: usize = 20;

const SNIPPET_WORDS: i64 = 64;

const LONG_MESSAGE: usize = 500;

/// The characters of a saved item's search text that a search result shows. The embedding reads
/// the same 4,000.
const SAVED_TEXT_SEARCHED: usize = 4_000;

const NOT_PENDING: &str = "that reminder already fired or was deleted.";

const INTRO: &str = "Hey, I'm Satchel! Text me links, photos, notes, and files and I'll save them. Later, ask me for anything you saved, even if you only remember a bit of it. I can also remind you of things.\n\nYou also get your own page with everything you save. Pick a username for it.";

const PAGE_LINK_ADDED: &str = "ok. Satchel adds the link to the end of your reply. Write one short line before it, such as \"here's your page\". Do not write the link or any page URL yourself.";

const BAD_NAME: &str = "Pick a username first. It is 3 to 30 lowercase letters, numbers, or dashes, and can't start or end with a dash.";
