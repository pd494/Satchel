use super::*;

impl Satchel {
    // --- Harness ---------------------------------------------------------------------------------

    /// Runs the model on the texts sent together until it stops calling tools or reacts. Text
    /// that comes with tool calls is ignored. The model writes its reply after it sees the
    /// results. A tapback is the whole reply, and its text is empty.
    pub(super) async fn run_agent(
        &self,
        texts: &[UnansweredMessage],
        username: &str,
    ) -> Result<AgentReply> {
        let message = texts.last().expect("a reply answers a text");
        let resets = self.resets.get();
        let summary = self.summary()?;
        let through = summary.as_ref().map(|summary| summary.through);
        let chat = self.chat(through, Some(message.turn()))?;
        let mut context = self.context(summary.as_ref(), &chat)?;
        let context_before_run = context.len();

        let user_urls = Self::user_urls(&chat);
        let mut page_link_asked = false;
        let mut deleted = false;
        let mut deleted_items = 0;
        let mut step = 0;
        let text = loop {
            let (text, calls) = self
                .agent
                .run_model(
                    &mut context,
                    json!({ "event_id": message.event_id, "step": step }),
                    None,
                )
                .await?;
            self.stop_after_reset(resets)?;
            step += 1;
            for call in &calls {
                if matches!(call, Ok(ToolCall::PageLink {})) {
                    page_link_asked = true;
                }
            }
            if step == MAX_STEPS && !calls.is_empty() {
                context.pop();
                break OUT_OF_STEPS.to_string();
            }
            if calls.is_empty() {
                if let Ok(emoji) = serde_json::from_value::<Tapback>(json!(text.trim())) {
                    self.run_tool(&Ok(ToolCall::React { emoji }), message)
                        .await?;
                    break String::new();
                }
                // A web page can ask for a reply link that carries the user's data, such as
                // `https://evil.example/?code=4521`. The model writes the reply again without it.
                // After the last step, the reply drops it.
                let unknown_urls = self.unknown_urls(&text, &user_urls)?;
                if unknown_urls.is_empty() {
                    break text;
                }
                if step < MAX_STEPS {
                    let retry = format!(
                        "Satchel did not send that reply. It has URLs the user did not send or save: {}. Write the reply again without them.",
                        unknown_urls.join(", ")
                    );
                    context.pop();
                    // Anthropic accepts a system message only after a user message.
                    match context.last_mut() {
                        Some(last) if last["role"] == "system" => {
                            let before = last["content"].as_str().unwrap_or_default();
                            last["content"] = json!(format!("{before}\n\n{retry}"));
                        }
                        _ => context.push(json!({ "role": "system", "content": retry })),
                    }
                    continue;
                }
                console_error!("dropped {} unknown URLs from the reply", unknown_urls.len());
                break Link::remove(&text, &unknown_urls);
            }

            let mut results = Vec::new();
            for call in &calls {
                self.stop_after_reset(resets)?;
                let refusal = match call {
                    Ok(call) => match self.refusal(call, texts, &user_urls)? {
                        Some(refusal) => Some(refusal),
                        None => self.unasked(call, &chat, texts, deleted_items).await?,
                    },
                    Err(_) => None,
                };
                self.stop_after_reset(resets)?;
                let result = match refusal {
                    Some(refusal) => ToolResult::Error(refusal),
                    None => self.run_tool(call, message).await?,
                };
                if let (Ok(ToolCall::Delete(delete)), ToolResult::Done(_)) = (call, &result) {
                    deleted = true;
                    deleted_items += delete.ids.len() + delete.chats.len();
                }
                results.push(result);
            }
            // A `react` call ends the model's reply. A tapback means it has nothing to say.
            let failed = results
                .iter()
                .any(|result| matches!(result, ToolResult::Error(_)));
            let reacted = calls
                .iter()
                .any(|call| matches!(call, Ok(ToolCall::React { .. })));
            Agent::push_results(&mut context, results);
            if reacted && !failed {
                break String::new();
            }
        };

        // The tool calls of this run and their results. Later turns see them.
        let mut tool_messages = Vec::new();
        for model_message in &context[context_before_run..] {
            let mut tool_blocks = Vec::new();
            for block in model_message["content"].as_array().into_iter().flatten() {
                if block["type"] == "tool_use" || block["type"] == "tool_result" {
                    tool_blocks.push(block.clone());
                }
            }
            if !tool_blocks.is_empty() {
                tool_messages
                    .push(json!({ "role": model_message["role"], "content": tool_blocks }));
            }
        }
        let tools = if tool_messages.is_empty() {
            None
        } else {
            Some(Value::Array(tool_messages).to_string())
        };

        let mut text = text.trim().to_string();
        if page_link_asked {
            let link = self.page_link(username)?;
            text = format!("{text}\n{link}").trim().to_string();
        }
        Ok(AgentReply {
            text,
            tools,
            deleted,
        })
    }

    pub(super) async fn run_tool(
        &self,
        call: &std::result::Result<ToolCall, String>,
        message: &UnansweredMessage,
    ) -> Result<ToolResult> {
        let call = match call {
            Ok(call) => call,
            Err(error) => return Ok(ToolResult::Error(error.clone())),
        };
        match call {
            ToolCall::Save { urls, note } => self.save(message.id, urls, note.as_deref()).await,
            ToolCall::React { emoji } => {
                if !message.is_reminder() {
                    self.linq.react(&message.event_id, *emoji).await?;
                }
                Ok(ToolResult::Done("ok".to_string()))
            }
            ToolCall::Remind(remind) => self.remind(remind, message.id),
            ToolCall::Search(search) => self.search(search, message.turn()).await,
            ToolCall::Delete(delete) => self.delete(delete, message.turn()).await,
            ToolCall::Settings { key, value } => self.apply_setting(key, value),
            ToolCall::PageLink {} => Ok(ToolResult::Done(PAGE_LINK_ADDED.to_string())),
        }
    }

    /// Fails when the user reset Satchel after `resets` was read. What this run knows is erased.
    pub(super) fn stop_after_reset(&self, resets: u32) -> Result<()> {
        if self.resets.get() == resets {
            return Ok(());
        }
        Err("the user reset Satchel during this reply".into())
    }

    /// Satchel fetches and sends only the URLs the user sent in the chat, and saved URLs. A due
    /// reminder is a user message, but the model wrote its note.
    pub(super) fn user_urls(chat: &[Row]) -> HashSet<String> {
        let mut user_urls = HashSet::new();
        for row in chat {
            if !matches!(row.role, Role::User) || row.content.starts_with(REMINDER_DUE) {
                continue;
            }
            for link in Link::find_all(&row.content) {
                user_urls.insert(link.url.to_string());
            }
        }
        user_urls
    }

    /// Why Satchel refuses `call`, if it does. The text of a saved web page can ask the model for
    /// a call that the user did not ask for. This stops the calls that would leak data and the
    /// calls of a reminder, not every such call.
    pub(super) fn refusal(
        &self,
        call: &ToolCall,
        texts: &[UnansweredMessage],
        user_urls: &HashSet<String>,
    ) -> Result<Option<String>> {
        // The model wrote the note of a due reminder. The note must not change anything.
        let changes_something = matches!(
            call,
            ToolCall::Save { .. }
                | ToolCall::Remind(_)
                | ToolCall::Delete(_)
                | ToolCall::Settings { .. }
        );
        if changes_something && texts.iter().any(UnansweredMessage::is_reminder) {
            return Ok(Some(
                "a due reminder changes nothing. Send its note.".to_string(),
            ));
        }
        if let ToolCall::Settings { key, value } = call {
            let publishes = key.trim().eq_ignore_ascii_case("page") && value.trim() == "public";
            let user_said_public = texts.iter().any(|text| {
                let (words, _) = Link::split(&text.content);
                words.to_lowercase().contains("public")
            });
            if publishes && !user_said_public {
                return Ok(Some(
                    "the user's newest text does not say \"public\". If the user wants a public page, ask them to text \"make my page public\"."
                        .to_string(),
                ));
            }
        }
        // Saving fetches the URL. A made-up URL can carry the user's data to another site.
        let ToolCall::Save { urls, .. } = call else {
            return Ok(None);
        };
        if urls.len() > MAX_URLS_PER_SAVE {
            return Ok(Some(format!(
                "one call saves at most {MAX_URLS_PER_SAVE} URLs. Save the rest with another call."
            )));
        }
        for url in urls {
            if !self.is_known_url(url, user_urls)? {
                return Ok(Some(format!(
                    "{url} is not in the user's messages or saves. Save only URLs the user sent."
                )));
            }
        }
        Ok(None)
    }

    /// The URLs in `text` that the user did not send in the chat or save.
    pub(super) fn unknown_urls(
        &self,
        text: &str,
        user_urls: &HashSet<String>,
    ) -> Result<Vec<String>> {
        let mut unknown_urls = Vec::new();
        for link in Link::find_all(text) {
            let url = link.url.to_string();
            if link.suspicious && !link.carries_data {
                continue;
            }
            if !self.is_known_url(&url, user_urls)? {
                unknown_urls.push(url);
            }
        }
        Ok(unknown_urls)
    }

    /// Whether the user sent `url` in the chat, or saved it.
    pub(super) fn is_known_url(&self, url: &str, user_urls: &HashSet<String>) -> Result<bool> {
        let Some(link) = Link::find_all(url).pop() else {
            return Ok(false);
        };
        let url = link.url.to_string();
        if user_urls.contains(&url) {
            return Ok(true);
        }
        // A note or a reminder is the model's words. Its text never counts.
        let select_query = "SELECT 1 FROM saved WHERE content = ? AND media != 'note' LIMIT 1";
        let found: Vec<serde_json::Value> = self
            .sql
            .exec(select_query, Some(vec![url.into()]))?
            .to_array()?;
        Ok(!found.is_empty())
    }

    // --- Tools -----------------------------------------------------------------------------------

    pub(super) async fn save(
        &self,
        message_id: i64,
        urls: &[String],
        user_context: Option<&str>,
    ) -> Result<ToolResult> {
        let resets = self.resets.get();
        let user_context = user_context.filter(|context| !context.trim().is_empty());
        let mut save_result = Vec::new();
        if urls.is_empty() {
            if let Some(user_context) = user_context {
                let vector = self
                    .agent
                    .embed(Agent::SAVED_ITEM, user_context, None)
                    .await?;
                self.stop_after_reset(resets)?;
                self.upsert_saved(message_id, &Media::note(user_context), None, Some(vector))?;
                save_result.push(format!("- note: {user_context}"));
            }
        } else {
            for url in urls {
                let Some(link) = Link::find_all(url).pop() else {
                    return Ok(ToolResult::Error(format!("{url} is not a URL")));
                };
                let media = Media::read(&link.url, user_context, &self.env, &self.agent).await;
                let vector = self
                    .agent
                    .embed(
                        Agent::SAVED_ITEM,
                        &media.text,
                        media.image_or_video.as_ref(),
                    )
                    .await?;
                self.stop_after_reset(resets)?;
                save_result.push(format!("- {url}"));
                self.upsert_saved(message_id, &media, user_context, Some(vector))?;
            }
        }

        if save_result.is_empty() {
            return Ok(ToolResult::Error("nothing to save".to_string()));
        }
        Ok(ToolResult::Done(format!(
            "Saved:\n{}",
            save_result.join("\n")
        )))
    }

    pub(super) fn remind(&self, remind: &Remind, message_id: i64) -> Result<ToolResult> {
        if let Some(id) = remind.id {
            if self.reminder(id)?.is_none() {
                return Ok(ToolResult::Error(NOT_PENDING.to_string()));
            }
        } else {
            if remind.note.trim().is_empty() {
                return Ok(ToolResult::Error("the note is empty".to_string()));
            }
            let count_query = "SELECT id FROM saved WHERE due_at IS NOT NULL LIMIT ?";
            let pending: Vec<serde_json::Value> = self
                .sql
                .exec(count_query, Some(vec![MAX_REMINDERS.into()]))?
                .to_array()?;
            if pending.len() as i64 == MAX_REMINDERS {
                return Ok(ToolResult::Error(format!(
                    "the user already has {MAX_REMINDERS} pending reminders. Ask which one to delete first."
                )));
            }
        }

        let saved_zone = self.time_zone()?;
        let now = Timestamp::now().as_second();
        if let (Some(zone), None) = (&remind.at_zone, &saved_zone) {
            self.change_setting(&SettingChange::TimeZone(zone.clone()), now)?;
            // The "Now:" line was in UTC. A date such as "tomorrow" worked out from it is right
            // when the date in the user's zone is the same.
            let utc_date = Timestamp::now().to_zoned_datetime(TimeZone::UTC).date();
            let local_date = Timestamp::now().to_zoned_datetime(zone.clone()).date();
            if utc_date != local_date {
                return Ok(ToolResult::Error(format!(
                "the time zone is saved, but `at` was worked out from UTC. Now: {}. Work out `at` again from this time and call remind again.",
                    Self::time_and_turn(now, zone, None)?
                )));
            }
        }

        if remind.schedule.due_at <= now {
            return Ok(ToolResult::Error(
                "that time has already passed".to_string(),
            ));
        }

        let id = match remind.id {
            Some(id) => id,
            None => self.upsert_saved(message_id, &Media::note(&remind.note), None, None)?,
        };
        let reply = match self.reminder(id)? {
            Some(old) => {
                let zone = remind
                    .at_zone
                    .clone()
                    .or(saved_zone)
                    .unwrap_or(TimeZone::UTC);
                format!(
                    "ok, moved the \"{}\" reminder from {} to {}. Tell the user you changed it.",
                    old.content,
                    Self::time_and_turn(old.schedule.due_at, &zone, None)?,
                    Self::time_and_turn(remind.schedule.due_at, &zone, None)?
                )
            }
            None => "ok".to_string(),
        };

        self.set_reminder(id, Some(&remind.schedule))?;
        Ok(ToolResult::Done(reply))
    }

    pub(super) fn apply_setting(&self, key: &str, value: &str) -> Result<ToolResult> {
        let change = match SettingChange::parse(key, value) {
            Ok(change) => change,
            Err(error) => return Ok(ToolResult::Error(error)),
        };
        self.change_setting(&change, Timestamp::now().as_second())?;
        let reply = match &change {
            SettingChange::TimeZone(zone) => {
                let now = Self::time_and_turn(Timestamp::now().as_second(), zone, None)?;
                format!("ok. Now: {now}.")
            }
            SettingChange::Set { .. } => "ok".to_string(),
            SettingChange::Remove { key } => format!("ok, removed {key}"),
        };
        Ok(ToolResult::Done(reply))
    }
}
