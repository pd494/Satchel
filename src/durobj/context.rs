use super::*;

impl Satchel {
    // --- Context ---------------------------------------------------------------------------------

    pub(super) fn context(&self, summary: Option<&Summary>, chat: &[Row]) -> Result<Vec<Value>> {
        let time_zone = self.time_zone()?;
        let zone = time_zone.clone().unwrap_or(TimeZone::UTC);
        let mut about_user = format!(
            "# User settings\n\n{}",
            Self::settings_text(&self.settings()?, &zone)?
        );
        if let Some(summary) = summary {
            about_user.push_str(&format!("\n\n# Earlier in this chat\n\n{}", summary.text));
        }
        let system_prompt = json!([
            { "type": "text", "text": SYSTEM_PROMPT, "cache_control": { "type": "ephemeral" } },
            { "type": "text", "text": about_user },
        ]);
        let mut context = vec![json!({ "role": "system", "content": system_prompt })];
        for row in chat {
            if let Some(tools) = &row.tools {
                let mut tool_messages: Vec<Value> = serde_json::from_str(tools)?;
                if tool_messages
                    .last()
                    .is_some_and(|last| last["role"] == "assistant")
                {
                    tool_messages.pop();
                }
                context.extend(tool_messages);
            }
            if !row.content.is_empty() {
                let content = match &row.thread {
                    Some(thread) => format!("{thread}\n\n{}", row.content),
                    None => row.content.clone(),
                };
                context.push(json!({ "role": row.role, "content": content }));
            }
        }

        // The time and the pending reminders sit after the newest messages.
        let now_second = Timestamp::now().as_second();
        let mut now = format!("Now: {}.", Self::time_and_turn(now_second, &zone, None)?);
        if time_zone.is_none() {
            now.push_str(" The user's time zone is unknown.");
        }
        let reminders_query = format!("{SELECT_REMINDERS} ORDER BY r.due_at");
        let reminders: Vec<Reminder> = self.sql.exec(&reminders_query, None)?.to_array()?;
        if !reminders.is_empty() {
            now.push_str("\nPending reminders:");
            for reminder in reminders {
                let schedule = &reminder.schedule;
                let mut when = Self::time_and_turn(schedule.due_at, &zone, None)?;
                if let Some(repeat) = schedule.repeat {
                    when.push_str(&format!(", repeat {repeat}"));
                }
                if let Some(until_at) = schedule.until_at {
                    when.push_str(&format!(
                        ", until {}",
                        Self::time_and_turn(until_at, &zone, None)?
                    ));
                }
                // The model wrote the note. It stays on its own line of this system message.
                let note = reminder.content.split_whitespace().collect::<Vec<_>>();
                now.push_str(&format!(
                    "\n- id {}: \"{}\" ({when})",
                    reminder.id,
                    note.join(" ")
                ));
            }
        }
        context.push(json!({ "role": "system", "content": now }));
        Ok(context)
    }

    pub(super) fn time_and_turn(at: i64, zone: &TimeZone, row: Option<&Row>) -> Result<String> {
        let time = Timestamp::from_second(at)
            .map_err(|error| error.to_string())?
            .to_zoned_datetime(zone.clone())
            .strftime("%a %Y-%m-%dT%H:%M:%S %Q")
            .to_string();
        let Some(row) = row else {
            return Ok(time);
        };
        let who = match row.role {
            Role::User => "user",
            Role::Assistant => "Satchel",
        };
        let content = match &row.thread {
            Some(thread) => format!("{} ({thread})", row.content),
            None => row.content.clone(),
        };
        let one_line = content.split_whitespace().collect::<Vec<_>>().join(" ");
        if one_line.is_empty() {
            return Ok(format!("- {time}, {who}: (tapback)"));
        }
        Ok(format!("- {time}, {who}: {one_line}"))
    }

    pub(super) fn settings_text(settings: &[Setting], zone: &TimeZone) -> Result<String> {
        let mut lines = Vec::new();
        for setting in settings {
            let said = Self::time_and_turn(setting.said_at, zone, None)?;
            lines.push(format!(
                "- {}: {} (said {said})",
                setting.key, setting.value
            ));
        }
        if lines.is_empty() {
            return Ok("None yet.".to_string());
        }
        Ok(lines.join("\n"))
    }

    // --- Compaction ------------------------------------------------------------------------------

    /// When the summary and the chat after it pass `COMPACT_AT_TOKENS`, moves the oldest turns
    /// into the summary. The newest `KEEP_RECENT` messages stay. Otherwise it does nothing.
    pub(super) async fn compact(&self) -> Result<()> {
        let summary = self.summary()?;
        let chat_after_summary =
            self.chat(summary.as_ref().map(|summary| summary.through), None)?;

        // Size: about 4 characters a token.
        let mut chars = summary
            .as_ref()
            .map_or(0, |summary| summary.text.chars().count());
        for row in &chat_after_summary {
            chars += row.content.chars().count();
            chars += row.tools.as_ref().map_or(0, |tools| tools.chars().count());
        }
        if chars / 4 < COMPACT_AT_TOKENS || chat_after_summary.len() <= KEEP_RECENT {
            return Ok(());
        }

        // The oldest rows, up to the turn of the first kept row. A reply stays with its text.
        let first_kept = chat_after_summary[chat_after_summary.len() - KEEP_RECENT].turn;
        let mut messages_before_compaction = Vec::new();
        for row in chat_after_summary {
            if row.turn >= first_kept {
                break;
            }
            messages_before_compaction.push(row);
        }
        if messages_before_compaction.is_empty() {
            return Ok(());
        }

        // One model call with the compact prompt returns the new summary and the facts.
        let zone = self.time_zone()?.unwrap_or(TimeZone::UTC);
        let mut transcript = Vec::new();
        for row in &messages_before_compaction {
            transcript.push(Self::time_and_turn(row.created_at, &zone, Some(row))?);
        }
        let input = format!(
            "Summary so far:\n{}\n\nUser settings:\n{}\n\nNew messages:\n{}",
            summary
                .as_ref()
                .map_or("(none)", |summary| summary.text.as_str()),
            Self::settings_text(&self.settings()?, &zone)?,
            transcript.join("\n")
        );
        let mut context = vec![
            json!({ "role": "system", "content": COMPACT_PROMPT }),
            json!({ "role": "user", "content": input }),
        ];
        // summary: the new summary of all chat up to the last compacted message.
        // facts: the setting changes in the compacted messages, each a key and a value.
        let response_schema = json!({
            "type": "object",
            "required": ["summary", "facts"],
            "additionalProperties": false,
            "properties": {
                "summary": { "type": "string" },
                "facts": { "type": "array", "items": {
                    "type": "object",
                    "required": ["key", "value"],
                    "additionalProperties": false,
                    "properties": { "key": { "type": "string" }, "value": { "type": "string" } },
                }},
            },
        });
        let (text, _) = self
            .agent
            .run_model(
                &mut context,
                json!({ "step": "compact" }),
                Some(&response_schema),
            )
            .await?;
        let compaction: Compaction = serde_json::from_str(&text)?;

        // An empty summary writes nothing.
        let new_summary: String = compaction
            .summary
            .trim()
            .chars()
            .take(SUMMARY_MAX_CHARS)
            .collect();
        if new_summary.is_empty() {
            return Err("the compaction returned an empty summary".into());
        }

        // The summary call also reads Satchel's replies, which can quote a web page. Only the user's
        // own texts can confirm a fact.
        let mut user_rows = Vec::new();
        for row in &messages_before_compaction {
            if matches!(row.role, Role::User) {
                user_rows.push(Row {
                    thread: None,
                    ..row.clone()
                });
            }
        }
        let mut changes = Vec::new();
        for fact in compaction.facts.into_iter().take(MAX_FACTS) {
            // Only the user, in a text or on the page, changes who can open the page.
            if fact.key.trim().eq_ignore_ascii_case("page") {
                continue;
            }
            match SettingChange::parse(&fact.key, &fact.value) {
                Ok(change) => {
                    let action = Self::setting_action(&fact.key, &fact.value);
                    if self.asked(&action, &user_rows).await {
                        changes.push(change);
                    }
                }
                Err(error) => console_error!("compaction fact {}: {error}", fact.key),
            }
        }

        // A reset during the model call deleted the chat. Then nothing is written.
        let first = &messages_before_compaction[0];
        let last = &messages_before_compaction[messages_before_compaction.len() - 1];
        let select_query = "SELECT * FROM chat WHERE id = ? AND created_at = ?";
        let still_there: Vec<Row> = self
            .sql
            .exec(
                select_query,
                Some(vec![last.id.into(), last.created_at.into()]),
            )?
            .to_array()?;
        if still_there.is_empty() {
            console_error!("a reset deleted the chat during compaction");
            return Ok(());
        }

        // The facts get the date of the first compacted message.
        for change in &changes {
            self.change_setting(change, first.created_at)?;
        }
        let upsert_query = "INSERT INTO summary (id, through, text) VALUES (1, ?, ?) \
            ON CONFLICT (id) DO UPDATE SET through = excluded.through, text = excluded.text";
        self.sql.exec(
            upsert_query,
            Some(vec![last.turn.0.into(), new_summary.into()]),
        )?;
        Ok(())
    }

    // --- Search ----------------------------------------------------------------------------------

    pub(super) async fn search(&self, search: &Search, before_turn: Turn) -> Result<ToolResult> {
        let zone = self.time_zone()?.unwrap_or(TimeZone::UTC);
        let (after, before) = match search.dates.bounds(&zone) {
            Ok(bounds) => bounds,
            Err(error) => return Ok(ToolResult::Error(error)),
        };
        let query = search.query.as_deref().map(str::trim);
        let query = query.filter(|query| !query.is_empty());

        let mut found = Vec::new();
        let matching_saved = self
            .search_saved(search, query, after, before, &zone)
            .await?;
        if !matching_saved.is_empty() {
            found.push(format!("Saved items:\n{}", matching_saved.join("\n")));
        }
        let matching_chat = if search.kind.is_some() || search.older_than.is_some() {
            Vec::new()
        } else {
            self.search_chat(query, after, before, before_turn, &zone)?
        };
        if !matching_chat.is_empty() {
            found.push(format!("Past chat:\n{}", matching_chat.join("\n")));
        }
        if found.is_empty() {
            return Ok(ToolResult::Done(
                "Nothing matches. Search again with fewer or other words, or without the dates."
                    .to_string(),
            ));
        }
        Ok(ToolResult::Done(found.join("\n\n")))
    }

    /// The past messages that best match `query`, each with the short messages of its turn.
    /// Without a query, the newest in the time window.
    pub(super) fn search_chat(
        &self,
        query: Option<&str>,
        after: Option<i64>,
        before: Option<i64>,
        before_turn: Turn,
        zone: &TimeZone,
    ) -> Result<Vec<String>> {
        let mut shown_turns = Vec::new();
        let mut lines = Vec::new();
        for hit in self.chat_matches(query, after, before, before_turn, CHAT_MATCHES)? {
            if shown_turns.contains(&hit.turn) {
                continue;
            }
            shown_turns.push(hit.turn);
            let turn_query = "SELECT * FROM chat WHERE turn = ? ORDER BY id";
            let whole_turn: Vec<Row> = self
                .sql
                .exec(turn_query, Some(vec![hit.turn.0.into()]))?
                .to_array()?;
            for row in whole_turn {
                let shown = if row.id == hit.id { &hit } else { &row };
                if row.id == hit.id || row.content.len() <= LONG_MESSAGE {
                    let line = Self::time_and_turn(shown.created_at, zone, Some(shown))?;
                    lines.push(format!("- chat id {}: {}", hit.turn.0, &line[2..]));
                }
            }
            if shown_turns.len() == CHAT_HITS {
                break;
            }
        }
        Ok(lines)
    }

    pub(super) async fn search_saved(
        &self,
        search: &Search,
        query: Option<&str>,
        after: Option<i64>,
        before: Option<i64>,
        zone: &TimeZone,
    ) -> Result<Vec<String>> {
        let select_query =
            "SELECT id, media, content, title, context, description, created_at, due_at, \
            image_ratio, vector FROM saved \
            WHERE vector IS NOT NULL AND description IS NOT NULL \
            AND (?1 IS NULL OR created_at >= ?1) AND (?2 IS NULL OR created_at < ?2) \
            AND (?3 IS NULL OR id < ?3) ORDER BY id DESC";
        let mut rows: Vec<Saved> = self
            .sql
            .exec(
                select_query,
                Some(vec![after.into(), before.into(), search.older_than.into()]),
            )?
            .to_array()?;
        if let Some(kind) = search.kind {
            rows.retain(|row| Section::of_media(&row.media) == kind);
        }
        if rows.is_empty() {
            return Ok(Vec::new());
        }

        let found = rows.len();
        let (shown, text_chars) = match query {
            Some(query) => {
                let vector = self.agent.embed(Agent::SEARCH, query, None).await?;
                rows = Self::rank(query, &vector, rows);
                (SEARCH_RESULTS, SAVED_TEXT_SEARCHED)
            }
            None => (LISTED_ITEMS, LISTED_TEXT_CHARS),
        };
        rows.truncate(shown);

        // One line per result. A link or file starts with its URL. A note shows its text.
        let mut lines = Vec::new();
        for row in &rows {
            let one_line = row
                .description
                .as_deref()
                .unwrap_or_default()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let snippet: String = one_line.chars().take(text_chars).collect();
            let saved = Self::time_and_turn(row.created_at, zone, None)?;
            if row.media == "note" {
                lines.push(format!("- id {}: note, saved {saved}: {snippet}", row.id));
            } else {
                lines.push(format!(
                    "- id {}: {} ({}, saved {saved}): {snippet}",
                    row.id, row.content, row.media
                ));
            }
        }
        if let (None, Some(last)) = (query, rows.last()) {
            let left = found - rows.len();
            lines.push(if left == 0 {
                format!("That is the whole list: {found} items.")
            } else {
                format!("{left} more. For the next ones, search again with the same filters and `older_than`: {}.", last.id)
            });
        }
        Ok(lines)
    }

    /// A text's words: lowercase, and longer than 2 characters.
    pub(super) fn words(text: &str) -> Vec<String> {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|word| word.chars().count() > 2)
            .map(str::to_lowercase)
            .collect()
    }

    pub(super) fn rank(query: &str, query_vector: &[u8], rows: Vec<Saved>) -> Vec<Saved> {
        // A vector is stored as little-endian `f32` bytes.
        let floats = |bytes: &[u8]| -> Vec<f32> {
            let (chunks, _) = bytes.as_chunks::<4>();
            chunks
                .iter()
                .map(|&chunk| f32::from_le_bytes(chunk))
                .collect()
        };
        let length = |vector: &[f32]| vector.iter().map(|x| x * x).sum::<f32>().sqrt();

        let query_words = Self::words(query);
        let query_vector = floats(query_vector);
        let mut word_hits = Vec::new();
        let mut closeness = Vec::new();
        for row in &rows {
            // Word hits: the query words that start a word in the row's search text.
            let row_words = Self::words(row.description.as_deref().unwrap_or_default());
            let mut hits = 0;
            for word in &query_words {
                if row_words
                    .iter()
                    .any(|row_word| row_word.starts_with(word.as_str()))
                {
                    hits += 1;
                }
            }
            word_hits.push(hits);

            // Closeness: the cosine of the query vector and the row's vector.
            let vector = floats(row.vector.as_deref().unwrap_or_default());
            let dot: f32 = query_vector.iter().zip(&vector).map(|(a, b)| a * b).sum();
            let lengths = (length(&query_vector) * length(&vector)).max(f32::EPSILON);
            closeness.push(dot / lengths);
        }

        // Two ranks of row indexes, best first. A row with no word hit is not in the word rank.
        let mut by_words: Vec<usize> = (0..rows.len()).filter(|&i| word_hits[i] > 0).collect();
        by_words.sort_by(|&a, &b| word_hits[b].cmp(&word_hits[a]));
        let mut by_meaning: Vec<usize> = (0..rows.len()).collect();
        by_meaning.sort_by(|&a, &b| closeness[b].total_cmp(&closeness[a]));

        // Reciprocal rank fusion: each rank gives a row 1 / (RRF_K + its place).
        let mut scores = vec![0.0; rows.len()];
        for ranked in [by_words, by_meaning] {
            for (place, i) in (1..).zip(ranked) {
                scores[i] += 1.0 / (RRF_K + place as f32);
            }
        }

        // Best score first. Ties keep the newer row first.
        let mut scored: Vec<(f32, Saved)> = scores.into_iter().zip(rows).collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        scored.into_iter().map(|(_, row)| row).collect()
    }
}
