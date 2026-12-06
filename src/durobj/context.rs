use super::*;

impl Satchel {
    // --- Context ---------------------------------------------------------------------------------

    pub(super) fn context(
        settings: &[Setting],
        summary: Option<&Summary>,
        chat: &[Row],
        now: &str,
        zone: &TimeZone,
    ) -> Result<Vec<Value>> {
        let mut about_user = format!(
            "# User settings\n\n{}",
            Self::settings_text(settings, zone)?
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
            let content = if row.content.is_empty() {
                TAPBACK
            } else {
                row.content.as_str()
            };
            context.push(json!({ "role": row.role, "content": content }));
        }
        context.push(json!({ "role": "system", "content": now }));
        Ok(context)
    }

    pub(super) fn prompt_context(&self) -> Result<String> {
        let time_zone = self.time_zone()?;
        let mut text = Self::now_line(time_zone.as_ref())?;
        let reminders_query = format!("{SELECT_REMINDERS} ORDER BY r.due_at");
        let reminders: Vec<Reminder> = self.sql.exec(&reminders_query, None)?.to_array()?;
        if !reminders.is_empty() {
            let zone = time_zone.unwrap_or(TimeZone::UTC);
            text.push_str("\nPending reminders:");
            for reminder in reminders {
                let schedule = &reminder.schedule;
                // The same form as `at`, so a move can copy the date and change the time.
                let mut when = Timestamp::from_second(schedule.due_at)
                    .map_err(|error| error.to_string())?
                    .to_zoned_datetime(zone.clone())
                    .strftime("%a %Y-%m-%dT%H:%M:%S")
                    .to_string();
                if let Some(repeat) = schedule.repeat {
                    when.push_str(&format!(", repeat {repeat}"));
                }
                if let Some(until_at) = schedule.until_at {
                    when.push_str(&format!(", until {}", Self::local_time(until_at, &zone)?));
                }
                text.push_str(&format!(
                    "\n- id {}: \"{}\" ({when})",
                    reminder.id, reminder.content
                ));
            }
        }
        text.push('\n');
        text.push_str(SEARCH_FIRST);
        Ok(text)
    }

    pub(super) fn now_line(time_zone: Option<&TimeZone>) -> Result<String> {
        let now = Timestamp::now().to_zoned_datetime(time_zone.cloned().unwrap_or(TimeZone::UTC));
        let mut line = format!("Now: {}.", now.strftime("%A, %Y-%m-%d %H:%M:%S in %Q"));
        if time_zone.is_none() {
            line.push_str(" The user's time zone is unknown.");
        }
        // Gemma once worked out "friday" as a Monday. It copies the date from this list.
        line.push_str(" The next 7 days:");
        let mut day = now.date();
        for _ in 0..7 {
            day = day.tomorrow().map_err(|error| error.to_string())?;
            line.push_str(&format!(" {}", day.strftime("%a %Y-%m-%d")));
        }
        line.push('.');
        Ok(line)
    }

    pub(super) fn local_time(at: i64, zone: &TimeZone) -> Result<String> {
        Ok(Timestamp::from_second(at)
            .map_err(|error| error.to_string())?
            .to_zoned_datetime(zone.clone())
            .strftime("%a %b %-d %-I:%M %p %Z")
            .to_string())
    }

    pub(super) fn settings_text(settings: &[Setting], zone: &TimeZone) -> Result<String> {
        let mut lines = Vec::new();
        for setting in settings {
            let said = Timestamp::from_second(setting.said_at)
                .map_err(|error| error.to_string())?
                .to_zoned_datetime(zone.clone())
                .strftime("%Y-%m-%d");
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

    pub(super) fn transcript_line(
        row: &Row,
        zone: &TimeZone,
        max_chars: Option<usize>,
    ) -> Result<String> {
        let sent = Timestamp::from_second(row.created_at)
            .map_err(|error| error.to_string())?
            .to_zoned_datetime(zone.clone())
            .strftime("%a %b %-d %Y %-I:%M %p")
            .to_string();
        let who = match row.role {
            Role::User => "user",
            Role::Assistant => "Satchel",
        };
        let one_line = row.content.split_whitespace().collect::<Vec<_>>().join(" ");
        if one_line.is_empty() {
            return Ok(format!("- {sent}, {who}: (tapback)"));
        }
        let text = match max_chars {
            Some(max_chars) => one_line.chars().take(max_chars).collect(),
            None => one_line,
        };
        Ok(format!("- {sent}, {who}: {text}"))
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
            transcript.push(Self::transcript_line(row, &zone, None)?);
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

        // A fact that fails to parse is logged and skipped. An empty summary writes nothing.
        let new_summary: String = compaction
            .summary
            .trim()
            .chars()
            .take(SUMMARY_MAX_CHARS)
            .collect();
        if new_summary.is_empty() {
            return Err("the compaction returned an empty summary".into());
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
        for fact in compaction.facts {
            match SettingChange::parse(&fact.key, &fact.value) {
                Ok(change) => self.change_setting(&change, first.created_at)?,
                Err(error) => console_error!("compaction fact {}: {error}", fact.key),
            }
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
        let (after, before) = match search.bounds(&zone) {
            Ok(bounds) => bounds,
            Err(error) => return Ok(ToolResult::Error(error)),
        };
        let query = search.query.as_deref().map(str::trim);
        let query = query.filter(|query| !query.is_empty());

        let mut found = Vec::new();
        let matching_saved = self.search_saved(query, after, before, &zone).await?;
        if !matching_saved.is_empty() {
            found.push(format!("Saved items:\n{}", matching_saved.join("\n")));
        }
        let matching_chat = self
            .search_chat(query, after, before, before_turn, &zone)
            .await?;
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

    /// The past messages that best answer `query`, each with the rest of its turn.
    /// Without a query, the newest in the time window.
    pub(super) async fn search_chat(
        &self,
        query: Option<&str>,
        after: Option<i64>,
        before: Option<i64>,
        before_turn: Turn,
        zone: &TimeZone,
    ) -> Result<Vec<String>> {
        let Some(query) = query else {
            let mut lines = Vec::new();
            for row in self.chat_matches(None, after, before, before_turn, CHAT_HITS)? {
                lines.push(Self::transcript_line(&row, zone, Some(SNIPPET))?);
            }
            return Ok(lines);
        };

        // Candidates: the best word matches in the chat. A repeated text adds nothing.
        let mut candidates = Vec::new();
        let mut seen = HashSet::new();
        for row in self.chat_matches(Some(query), after, before, before_turn, CHAT_MATCHES)? {
            let one_line = row.content.split_whitespace().collect::<Vec<_>>().join(" ");
            if !seen.insert(one_line.to_lowercase()) {
                continue;
            }
            candidates.push(row);
            if candidates.len() == CHAT_CANDIDATES {
                break;
            }
        }
        if candidates.is_empty() {
            return Ok(Vec::new());
        }

        // Passages: a long message is split into overlapping parts. The answer is then not lost
        // to the cut at the end of a line.
        let mut passages = Vec::new();
        let mut owners = Vec::new();
        for (owner, row) in candidates.iter().enumerate() {
            let chars: Vec<char> = row.content.chars().collect();
            for passage in Self::split_passages(&chars) {
                passages.push(passage);
                owners.push(owner);
            }
        }

        // Each message keeps its best passage. The best messages come first.
        let scores = self.agent.rerank(query, &passages).await?;
        let mut best: Vec<Option<(f32, usize)>> = vec![None; candidates.len()];
        for (passage, (&owner, &score)) in owners.iter().zip(&scores).enumerate() {
            match best[owner] {
                Some((best_score, _)) if best_score >= score => {}
                _ => best[owner] = Some((score, passage)),
            }
        }
        let mut ranked = Vec::new();
        for (owner, best_passage) in best.into_iter().enumerate() {
            if let Some((score, passage)) = best_passage {
                ranked.push((score, owner, passage));
            }
        }
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));

        // Lookalikes: a passage that shares at least half its words with one already shown adds
        // nothing, such as the same question asked again.
        let mut shown_words: Vec<HashSet<String>> = Vec::new();
        let mut shown_turns: Vec<Turn> = Vec::new();
        let mut lines = Vec::new();
        for (_, owner, passage) in ranked {
            let passage_words: HashSet<String> =
                Self::words(&passages[passage]).into_iter().collect();
            let mut lookalike = false;
            for other in &shown_words {
                let shared = passage_words.intersection(other).count();
                let all = passage_words.union(other).count();
                if all > 0 && shared as f32 / all as f32 >= LOOKALIKE {
                    lookalike = true;
                    break;
                }
            }
            if lookalike {
                continue;
            }
            shown_words.push(passage_words);

            // A match shows its whole turn. "what did you say about the sandwich" then gets
            // Satchel's reply next to the user's text. The match shows its best passage.
            let hit = &candidates[owner];
            if shown_turns.contains(&hit.turn) {
                continue;
            }
            shown_turns.push(hit.turn);
            let turn_query = "SELECT * FROM chat WHERE turn = ? ORDER BY id";
            let whole_turn: Vec<Row> = self
                .sql
                .exec(turn_query, Some(vec![hit.turn.0.into()]))?
                .to_array()?;
            for mut row in whole_turn {
                if row.id == hit.id {
                    row.content = passages[passage].clone();
                    lines.push(Self::transcript_line(&row, zone, None)?);
                } else {
                    lines.push(Self::transcript_line(&row, zone, Some(SNIPPET))?);
                }
            }
            if shown_turns.len() == CHAT_HITS as usize {
                break;
            }
        }
        Ok(lines)
    }

    pub(super) async fn search_saved(
        &self,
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
            ORDER BY created_at DESC, id DESC";
        let mut rows: Vec<Saved> = self
            .sql
            .exec(select_query, Some(vec![after.into(), before.into()]))?
            .to_array()?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }

        // With no query, the newest saves come first.
        if let Some(query) = query {
            let vector = self.agent.embed(Agent::SEARCH, query, None).await?;
            rows = Self::rank(query, &vector, rows);
        }
        rows.truncate(SEARCH_RESULTS);

        // Each result shows its search text, or for a long one, the passage that best answers the
        // query. One reranker call scores every passage. A long note, file, or transcript then
        // shows the lines that match, not only its start.
        let mut snippets = Vec::new();
        let mut passages = Vec::new();
        let mut owners = Vec::new();
        for (owner, row) in rows.iter().enumerate() {
            let text = row.description.as_deref().unwrap_or_default();
            let one_line: Vec<char> = text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .collect();
            snippets.push(one_line.iter().take(SNIPPET).collect::<String>());
            if query.is_some() && one_line.len() > SNIPPET {
                let searched = &one_line[..one_line.len().min(SAVED_TEXT_SEARCHED)];
                for passage in Self::split_passages(searched) {
                    passages.push(passage);
                    owners.push(owner);
                }
            }
        }
        if let Some(query) = query {
            if !passages.is_empty() {
                // A long result shows its two best passages in their order. A filename word at
                // the end can win the top score, and the second passage then still holds the
                // answer.
                let scores = self.agent.rerank(query, &passages).await?;
                let mut scored_passages: Vec<Vec<(f32, usize)>> = vec![Vec::new(); rows.len()];
                for (passage, (&owner, &score)) in owners.iter().zip(&scores).enumerate() {
                    scored_passages[owner].push((score, passage));
                }
                for (owner, scored) in scored_passages.iter_mut().enumerate() {
                    if scored.is_empty() {
                        continue;
                    }
                    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
                    scored.truncate(2);
                    scored.sort_by_key(|&(_, passage)| passage);
                    let mut top_two = Vec::new();
                    for &(_, passage) in scored.iter() {
                        top_two.push(passages[passage].as_str());
                    }
                    snippets[owner] = top_two.join(" … ");
                }
            }
        }

        // One line per result. A link or file starts with its URL. A note shows its text.
        let mut lines = Vec::new();
        for (row, snippet) in rows.iter().zip(&snippets) {
            let saved = Timestamp::from_second(row.created_at)
                .map_err(|error| error.to_string())?
                .to_zoned_datetime(zone.clone())
                .strftime("%a %b %-d %Y")
                .to_string();
            if row.media == "note" {
                lines.push(format!("- note, saved {saved}: {snippet}"));
            } else {
                lines.push(format!(
                    "- {} ({}, saved {saved}): {snippet}",
                    row.content, row.media
                ));
            }
        }
        Ok(lines)
    }

    /// Overlapping passages of `PASSAGE` characters, each `PASSAGE_STEP` after the last. The last
    /// passage ends at the end of the text.
    pub(super) fn split_passages(chars: &[char]) -> Vec<String> {
        let mut passages = Vec::new();
        let mut start = 0;
        loop {
            let end = (start + PASSAGE).min(chars.len());
            passages.push(chars[start..end].iter().collect::<String>());
            if end == chars.len() {
                return passages;
            }
            start += PASSAGE_STEP;
        }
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
