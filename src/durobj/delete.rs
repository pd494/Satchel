use super::*;

#[derive(Default)]
pub(super) struct Selection {
    pub items: Vec<Saved>,
    reminders_off: Vec<i64>,
    notes_off: Vec<i64>,
    turns: Vec<Row>,
    settings: Vec<Setting>,
    whole_chat: bool,
}

impl Satchel {
    pub(super) async fn delete(&self, delete: &Delete, before_turn: Turn) -> Result<ToolResult> {
        let zone = self.time_zone()?.unwrap_or(TimeZone::UTC);
        let (after, before) = match delete.dates.bounds(&zone) {
            Ok(bounds) => bounds,
            Err(error) => return Ok(ToolResult::Error(error)),
        };
        if delete.all.is_empty() && (after.is_some() || before.is_some()) {
            return Ok(ToolResult::Error(
                "nothing was deleted. Dates need `all`.".to_string(),
            ));
        }
        let selection = self.select(delete, after, before, before_turn)?;
        let counts = selection.counts();
        if counts.is_empty() {
            return Ok(ToolResult::Error(
                "nothing was deleted, because nothing matches. Search to check.".to_string(),
            ));
        }
        let resets = self.resets.get();
        if let Err(error) = self.delete_selection(&selection).await {
            self.stop_after_reset(resets)?;
            console_error!("delete failed: {error}");
            return Ok(ToolResult::Error(
                "nothing was deleted, because of a failure. Try the same call once more. If it fails again, tell the user that nothing was deleted."
                    .to_string(),
            ));
        }
        Ok(ToolResult::Done(format!(
            "ok, deleted for good: {}. Tell the user what you deleted.",
            counts.join(", ")
        )))
    }

    pub(super) fn select(
        &self,
        delete: &Delete,
        after: Option<i64>,
        before: Option<i64>,
        before_turn: Turn,
    ) -> Result<Selection> {
        let mut selection = Selection::default();
        let select_query = format!(
            "SELECT id, message_id, media, content, title, context, \
            substr(description, 1, {PAGE_DESCRIPTION_CHARS}) AS description, created_at, due_at, \
            NULL AS image_ratio, substr(vector, 1, 1) AS vector FROM saved \
            WHERE id IN (SELECT value FROM json_each(?1)) \
            OR (?2 AND (?3 IS NULL OR created_at >= ?3) AND (?4 IS NULL OR created_at < ?4))"
        );
        let values = vec![
            json!(delete.ids).to_string().into(),
            i64::from(!delete.all.is_empty()).into(),
            after.into(),
            before.into(),
        ];
        let rows: Vec<Saved> = self.sql.exec(&select_query, Some(values))?.to_array()?;
        for row in rows {
            let (reminder, saved) = if delete.ids.contains(&row.id) {
                (
                    !matches!(delete.only, Some(Only::Note)),
                    !matches!(delete.only, Some(Only::Reminder)),
                )
            } else {
                (
                    delete.all.contains(&Section::Reminders),
                    delete.all.contains(&Section::of_media(&row.media)),
                )
            };
            match (row.due_at.is_some(), row.vector.is_some()) {
                (true, true) if reminder && !saved => selection.reminders_off.push(row.id),
                (true, true) if saved && !reminder => selection.notes_off.push(row.id),
                (true, false) if !reminder => {}
                (false, true) if !saved => {}
                _ if reminder || saved => selection.items.push(row),
                _ => {}
            }
        }

        let all_chat = delete.all.contains(&Section::Chat);
        selection.whole_chat = all_chat && after.is_none() && before.is_none();
        let turns_query = "SELECT id AS turn FROM messages WHERE role = 'user' AND sent = 1 \
            AND id < ?1 AND (id IN (SELECT value FROM json_each(?2)) \
            OR (?3 AND (?4 IS NULL OR created_at >= ?4) AND (?5 IS NULL OR created_at < ?5)))";
        let values = vec![
            before_turn.0.into(),
            json!(delete.chats).to_string().into(),
            i64::from(all_chat).into(),
            after.into(),
            before.into(),
        ];
        let turns: Vec<TurnId> = self.sql.exec(turns_query, Some(values))?.to_array()?;
        let turns: Vec<i64> = turns.into_iter().map(|row| row.turn).collect();
        selection.turns = self.turns(&turns)?;

        if delete.all.contains(&Section::Settings) {
            selection.settings = self.settings()?;
            selection.settings.retain(|setting| {
                after.is_none_or(|after| setting.said_at >= after)
                    && before.is_none_or(|before| setting.said_at < before)
            });
        }
        Ok(selection)
    }

    pub(super) fn turns(&self, turns: &[i64]) -> Result<Vec<Row>> {
        let select_query =
            "SELECT * FROM chat WHERE turn IN (SELECT value FROM json_each(?)) ORDER BY turn, id";
        self.sql
            .exec(select_query, Some(vec![json!(turns).to_string().into()]))?
            .to_array()
    }

    pub(super) async fn delete_selection(&self, selection: &Selection) -> Result<()> {
        let summary = self.summary_without(selection).await?;
        let turns: HashSet<i64> = selection.turns.iter().map(|row| row.turn.0).collect();
        match summary {
            Some(summary) if summary.text.is_empty() => {
                self.sql.exec("DELETE FROM summary", None)?;
            }
            Some(summary) => {
                self.sql.exec(
                    "UPDATE summary SET text = ? WHERE through = ?",
                    Some(vec![summary.text.into(), summary.through.0.into()]),
                )?;
            }
            None => {}
        }

        let mut message_ids: Vec<i64> = turns.into_iter().collect();
        let mut names = Vec::new();
        for item in &selection.items {
            message_ids.extend(item.message_id);
            if item.content.trim().chars().count() >= MIN_MATCHED_CHARS {
                let in_json = serde_json::to_string(&item.content)?;
                let in_json = &in_json[1..in_json.len() - 1];
                names.push(json!({ "text": item.content, "in_json": in_json }));
            }
        }
        let delete_chat_query = "WITH names AS MATERIALIZED (\
                SELECT lower(value ->> 'text') AS name, lower(value ->> 'in_json') AS in_json \
                FROM json_each(?2)), \
            lowered AS MATERIALIZED (\
                SELECT turn, lower(content) AS content, lower(coalesce(thread, '')) AS thread, \
                lower(coalesce(tools, '')) AS tools FROM chat) \
            DELETE FROM messages WHERE sent = 1 AND (id IN (SELECT value FROM json_each(?1)) \
            OR id IN (SELECT turn FROM lowered WHERE EXISTS (SELECT 1 FROM names \
                WHERE instr(content, name) OR instr(thread, name) OR instr(tools, in_json))))";
        self.sql.exec(
            delete_chat_query,
            Some(vec![
                json!(message_ids).to_string().into(),
                Value::Array(names).to_string().into(),
            ]),
        )?;

        let ids: Vec<i64> = selection.items.iter().map(|item| item.id).collect();
        self.sql.exec(
            "DELETE FROM saved WHERE id IN (SELECT value FROM json_each(?))",
            Some(vec![json!(ids).to_string().into()]),
        )?;
        for id in ids {
            self.send_to_connections(PageUpdate::Removed(id));
        }
        for id in &selection.reminders_off {
            self.set_reminder(*id, None)?;
        }
        for id in &selection.notes_off {
            let update_query =
                "UPDATE saved SET vector = NULL, context = NULL WHERE id = ? RETURNING *";
            let row: Saved = self
                .sql
                .exec(update_query, Some(vec![(*id).into()]))?
                .one()?;
            self.send_to_connections(PageUpdate::for_row(row));
        }
        let now = Timestamp::now().as_second();
        for setting in &selection.settings {
            let key = setting.key.clone();
            self.change_setting(&SettingChange::Remove { key }, now)?;
        }
        Ok(())
    }

    async fn summary_without(&self, selection: &Selection) -> Result<Option<Summary>> {
        let Some(mut summary) = self.summary()? else {
            return Ok(None);
        };
        if selection.whole_chat {
            summary.text.clear();
            return Ok(Some(summary));
        }

        let mut deleted = Vec::new();
        for item in &selection.items {
            let item = json!({ "content": item.content, "title": item.title, "description": item.description });
            deleted.push(item.to_string());
        }
        for row in &selection.turns {
            if row.turn <= summary.through {
                let text: String = row.content.chars().take(PAGE_DESCRIPTION_CHARS).collect();
                deleted.push(json!({ "message": text }).to_string());
            }
        }
        let mut batches: Vec<String> = Vec::new();
        for line in deleted {
            match batches.last_mut() {
                Some(batch) if batch.len() + line.len() < DELETED_TEXT_CHARS => {
                    batch.push('\n');
                    batch.push_str(&line);
                }
                _ => batches.push(line),
            }
        }
        if batches.is_empty() {
            return Ok(None);
        }

        let response_schema = json!({
            "type": "object",
            "required": ["summary"],
            "additionalProperties": false,
            "properties": { "summary": { "type": "string" } },
        });
        let resets = self.resets.get();
        for batch in batches {
            let mut context = vec![
                json!({ "role": "system", "content": DELETE_PROMPT }),
                json!({ "role": "user", "content": format!("Deleted:\n{batch}\n\nSummary:\n{}", summary.text) }),
            ];
            let (text, _) = self
                .agent
                .run_model(
                    &mut context,
                    json!({ "step": "delete" }),
                    Some(&response_schema),
                )
                .await?;
            self.stop_after_reset(resets)?;
            let rewrite: SummaryRewrite = serde_json::from_str(&text)?;
            if rewrite.summary.trim().chars().count() > summary.text.chars().count() + 100 {
                return Err("the summary without the deleted things is longer".into());
            }
            summary.text = rewrite
                .summary
                .trim()
                .chars()
                .take(SUMMARY_MAX_CHARS)
                .collect();
            if summary.text.is_empty() {
                summary.text = "Nothing else yet.".to_string();
                break;
            }
        }
        Ok(Some(summary))
    }
}

impl Selection {
    fn counts(&self) -> Vec<String> {
        let of_section = |section: Section| {
            let in_section = |item: &&Saved| {
                let is_reminder = item.due_at.is_some() && item.vector.is_none();
                let item_section = if is_reminder {
                    Section::Reminders
                } else {
                    Section::of_media(&item.media)
                };
                item_section == section
            };
            self.items.iter().filter(in_section).count()
        };
        let turns: HashSet<i64> = self.turns.iter().map(|row| row.turn.0).collect();
        let mut counts = Vec::new();
        for (count, name) in [
            (of_section(Section::Links), "link"),
            (of_section(Section::Files), "file"),
            (of_section(Section::Notes), "note"),
            (of_section(Section::Reminders), "reminder"),
            (self.reminders_off.len(), "reminder on a note that stays"),
            (self.notes_off.len(), "note whose reminder stays"),
            (turns.len(), "past chat"),
            (self.settings.len(), "setting"),
        ] {
            match count {
                0 => {}
                1 => counts.push(format!("1 {name}")),
                _ => counts.push(format!("{count} x {name}")),
            }
        }
        counts
    }
}

#[derive(Deserialize)]
struct TurnId {
    turn: i64,
}
