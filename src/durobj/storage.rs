use super::*;

impl Satchel {
    pub(super) fn time_zone(&self) -> Result<Option<TimeZone>> {
        let Some(name) = self.setting("time_zone")? else {
            return Ok(None);
        };
        Ok(Some(
            TimeZone::get(&name).map_err(|error| error.to_string())?,
        ))
    }

    pub(super) fn settings(&self) -> Result<Vec<Setting>> {
        let select_query =
            "SELECT key, value, said_at FROM settings WHERE value IS NOT NULL ORDER BY key";
        self.sql.exec(select_query, None)?.to_array()
    }

    pub(super) fn setting(&self, key: &str) -> Result<Option<String>> {
        for setting in self.settings()? {
            if setting.key == key {
                return Ok(Some(setting.value));
            }
        }
        Ok(None)
    }

    /// A change said before the stored one changes nothing. The same value keeps its first date.
    pub(super) fn change_setting(&self, change: &SettingChange, said_at: i64) -> Result<()> {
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
        if key == "page" {
            self.close_connections();
        }
        Ok(())
    }

    pub(super) fn page_is_public(&self) -> Result<bool> {
        Ok(self.setting("page")?.as_deref() == Some("public"))
    }

    /// Returns the pending reminder `id`, if there is one.
    pub(super) fn reminder(&self, id: i64) -> Result<Option<Reminder>> {
        let select_query = format!("{SELECT_REMINDERS} AND r.id = ?");
        let mut rows: Vec<Reminder> = self
            .sql
            .exec(&select_query, Some(vec![id.into()]))?
            .to_array()?;
        Ok(rows.pop())
    }

    /// Returns when the soonest pending reminder is due.
    pub(super) fn get_next_reminder_at(&self) -> Result<Option<i64>> {
        let select_query = "SELECT min(due_at) AS due_at FROM saved WHERE due_at IS NOT NULL";
        Ok(self.sql.exec(select_query, None)?.one::<NextDue>()?.due_at)
    }

    /// Sets when saved item `id` fires and how it repeats. A `None` schedule ends the reminder.
    pub(super) fn set_reminder(&self, id: i64, schedule: Option<&Schedule>) -> Result<()> {
        let update_query =
            "UPDATE saved SET due_at = ?, repeat = ?, until_at = ? WHERE id = ? RETURNING *";
        let (due_at, repeat, until_at) = schedule.map_or((None, None, None), |schedule| {
            (
                Some(schedule.due_at),
                schedule.repeat.map(|repeat| repeat.to_string()),
                schedule.until_at,
            )
        });
        let row = self
            .sql
            .exec(
                update_query,
                Some(vec![
                    due_at.into(),
                    repeat.into(),
                    until_at.into(),
                    id.into(),
                ]),
            )?
            .one()?;
        self.send_to_connections(PageUpdate::for_row(row));
        Ok(())
    }

    pub(super) fn new_token(&self, kind: Token) -> Result<String> {
        let token = Self::random_token(kind.bytes())?;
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

    pub(super) fn random_token(bytes: usize) -> Result<String> {
        let mut random = vec![0u8; bytes];
        getrandom::getrandom(&mut random).map_err(|error| Error::RustError(error.to_string()))?;
        Ok(URL_SAFE_NO_PAD.encode(random))
    }

    pub(super) fn hash(token: &str) -> String {
        URL_SAFE_NO_PAD.encode(Sha256::digest(token.as_bytes()))
    }

    pub(super) fn has_session(&self, session: &str) -> Result<bool> {
        let select_query =
            "SELECT expires_at FROM sessions WHERE token_hash = ? AND expires_at > unixepoch()";
        let found: Vec<serde_json::Value> = self
            .sql
            .exec(select_query, Some(vec![Self::hash(session).into()]))?
            .to_array()?;
        Ok(!found.is_empty())
    }

    pub(super) fn summary(&self) -> Result<Option<Summary>> {
        let select_query = "SELECT through, text FROM summary";
        let mut rows: Vec<Summary> = self.sql.exec(select_query, None)?.to_array()?;
        Ok(rows.pop())
    }

    pub(super) fn save_user_message(
        &self,
        event_id: &str,
        content: &str,
        thread: Option<&str>,
    ) -> Result<()> {
        let insert_query = "INSERT OR IGNORE INTO messages (role, event_id, content, thread) \
            VALUES ('user', ?, ?, ?)";
        self.sql.exec(
            insert_query,
            Some(vec![event_id.into(), content.into(), thread.into()]),
        )?;
        Ok(())
    }

    /// Returns the messages in the turns after `after`, up to and including `up_to`, oldest
    /// first. `None` leaves that side open.
    pub(super) fn chat(&self, after: Option<Turn>, up_to: Option<Turn>) -> Result<Vec<Row>> {
        let select_query = "SELECT * FROM chat WHERE (?1 IS NULL OR turn > ?1) \
            AND (?2 IS NULL OR turn <= ?2) ORDER BY turn, id";
        let values = vec![
            after.map(|turn| turn.0).into(),
            up_to.map(|turn| turn.0).into(),
        ];
        self.sql.exec(select_query, Some(values))?.to_array()
    }

    /// Past messages in the turns before `before_turn`, between `after` and
    /// `before`. With a `query`, the best word matches come first, each cut to the words around
    /// the match. Without one, the newest.
    pub(super) fn chat_matches(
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
            format!("SELECT * FROM chat WHERE {filter} ORDER BY id DESC LIMIT {limit}")
        } else {
            format!(
                "SELECT chat.id, chat.turn, chat.role, \
                snippet(messages_fts, 0, '', '', '…', {SNIPPET_WORDS}) AS content, \
                chat.thread, chat.tools, chat.created_at \
                FROM chat JOIN messages_fts AS f ON f.rowid = chat.id \
                WHERE {filter} AND messages_fts MATCH ?4 ORDER BY f.rank LIMIT {limit}"
            )
        };
        let mut values = vec![before_turn.0.into(), after.into(), before.into()];
        if !words.is_empty() {
            values.push(words.join(" OR ").into());
        }
        self.sql.exec(&select_query, Some(values))?.to_array()
    }

    /// The unanswered messages one reply answers, oldest first: the texts sent together. A due
    /// reminder is a turn of its own.
    pub(super) fn get_messages_to_answer(&self) -> Result<Vec<UnansweredMessage>> {
        let select_query = "SELECT id, event_id, content, thread, created_at FROM messages \
            WHERE role = 'user' AND sent = 0 ORDER BY id";
        let unanswered: Vec<UnansweredMessage> = self.sql.exec(select_query, None)?.to_array()?;
        let mut turn = Vec::new();
        for message in unanswered {
            if message.is_reminder() {
                if turn.is_empty() {
                    turn.push(message);
                }
                break;
            }
            turn.push(message);
        }
        Ok(turn)
    }

    /// The `message_id` for what an app saves in one call. No text goes with it, so it is a new
    /// negative number. Saving an item again from an app keeps the text it came from.
    pub(super) fn new_app_save_id(&self) -> Result<i64> {
        let select_query = "SELECT min(0, COALESCE(min(message_id), 0)) - 1 AS id FROM saved";
        Ok(self.sql.exec(select_query, None)?.one::<ItemId>()?.id)
    }

    pub(super) fn upsert_saved(
        &self,
        message_id: i64,
        item: &Media,
        context: Option<&str>,
        vector: Option<Vec<u8>>,
    ) -> Result<i64> {
        let insert_query =
            "INSERT INTO saved (message_id, media, content, title, context, description, vector, \
            image, image_ratio) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
            ON CONFLICT (content) DO UPDATE SET \
            message_id = iif(excluded.message_id > 0, excluded.message_id, message_id), \
            title = COALESCE(excluded.title, title), \
            context = COALESCE(excluded.context, context), \
            description = COALESCE(excluded.description, description), \
            vector = COALESCE(excluded.vector, vector), \
            image = COALESCE(excluded.image, image), \
            image_ratio = COALESCE(excluded.image_ratio, image_ratio) \
            RETURNING *";
        let (image, image_ratio) = match &item.image_or_video {
            Some((mime, jpeg)) if mime == "image/jpeg" && jpeg.len() <= MAX_IMAGE_BYTES => {
                let ratio = match imagesize::blob_size(jpeg) {
                    Ok(size) if size.width > 0 && size.height > 0 => {
                        Some(size.width as f64 / size.height as f64)
                    }
                    _ => None,
                };
                (Some(jpeg.clone()), ratio)
            }
            _ => (None, None),
        };
        let row: Saved = self
            .sql
            .exec(
                insert_query,
                Some(vec![
                    message_id.into(),
                    item.kind.get_type().into(),
                    item.content.as_str().into(),
                    item.title.as_deref().into(),
                    context.into(),
                    item.text.as_str().into(),
                    vector.into(),
                    image.into(),
                    image_ratio.into(),
                ]),
            )?
            .one()?;
        let id = row.id;
        self.send_to_connections(PageUpdate::for_row(row));
        Ok(id)
    }
}
