use super::*;

impl Satchel {
    // --- Agent run -------------------------------------------------------------------------------

    /// Runs the model on the burst until it stops calling tools or reacts. Text that comes
    /// with tool calls is ignored. The model writes its reply after it sees the results. A
    /// tapback is the whole reply, and its text is empty.
    pub(super) async fn run_agent(
        &self,
        burst: &[UnansweredMessage],
        message: &UnansweredMessage,
        username: &str,
    ) -> Result<String> {
        let summary = self.summary()?;
        let through = summary.as_ref().map(|summary| summary.through);
        let chat = self.chat(through, Some(message.turn()))?;
        let zone = self.time_zone()?.unwrap_or(TimeZone::UTC);
        let mut context = Self::context(
            &self.settings()?,
            summary.as_ref(),
            &chat,
            &self.prompt_context()?,
            &zone,
        )?;
        let context_length_before_burst = context.len();
        let saves = self.handle_burst(burst, message, &mut context).await?;
        let saved = !matches!(saves, Saves::Nothing);
        // Gemma texted after links it only had to save: "what's this one about?" about readable
        // pages, and "got it, saved!".
        if matches!(saves, Saves::Only) {
            return self.finish(String::new(), burst, message, saved).await;
        }

        // Satchel fetches and sends only the URLs the user sent in the chat, and saved URLs. A due
        // reminder is a user message, but the model wrote its note.
        let mut user_urls = HashSet::new();
        for row in &chat {
            if !matches!(row.role, Role::User) || row.content.starts_with(REMINDER_DUE) {
                continue;
            }
            for link in Link::find_all(&row.content) {
                user_urls.insert(link.url.to_string());
            }
        }

        // `handle_burst` adds a `save` result when the burst has links or files. That text, a
        // search result, and a due reminder's note are not the user's own words.
        let mut read_untrusted =
            message.is_reminder() || context.len() > context_length_before_burst;
        // The user's own texts in this turn. A due reminder's note is not one.
        let mut user_texts = Vec::new();
        for text in burst {
            if !text.is_reminder() {
                user_texts.push(text.content.as_str());
            }
        }

        let mut page_link_asked = false;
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
            step += 1;
            for call in &calls {
                if matches!(call, Ok(ToolCall::PageLink {})) {
                    page_link_asked = true;
                }
            }
            if calls.is_empty() || step == MAX_STEPS {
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
                console_error!("dropped {unknown_urls:?} from the reply");
                let (mut reply_without_urls, urls) = Link::split(&text);
                for url in urls {
                    if !unknown_urls.contains(&url) {
                        reply_without_urls.push('\n');
                        reply_without_urls.push_str(&url);
                    }
                }
                break reply_without_urls;
            }

            let mut results = Vec::new();
            let mut read_text_this_step = false;
            for call in &calls {
                let refusal = match call {
                    Ok(call) => {
                        self.refusal(call, read_untrusted, &user_urls, &user_texts)
                            .await?
                    }
                    Err(_) => None,
                };
                let result = match refusal {
                    Some(refusal) => ToolResult::Error(refusal),
                    None => self.run_tool(call, burst, message, saved).await?,
                };
                let reads_text = match call {
                    Ok(ToolCall::Search(_)) => true,
                    Ok(ToolCall::Save { urls, .. }) => !urls.is_empty(),
                    _ => false,
                };
                if reads_text && matches!(result, ToolResult::Done(_)) {
                    read_text_this_step = true;
                }
                results.push(result);
            }
            // The model sees a search result, or a saved page's text, only in the next step.
            if read_text_this_step {
                read_untrusted = true;
            }
            // A `react` call ends the model's reply. A tapback means it has nothing to say.
            let failed = results
                .iter()
                .any(|result| matches!(result, ToolResult::Error(_)));
            let reacted = calls
                .iter()
                .any(|call| matches!(call, Ok(ToolCall::React { .. })));
            if reacted && !failed {
                break String::new();
            }
            Agent::push_results(&mut context, results);
        };

        let text = self.finish(text, burst, message, saved).await?;
        if !page_link_asked {
            return Ok(text);
        }
        let link = self.page_link(username)?;
        Ok(format!("{text}\n{link}").trim().to_string())
    }

    pub(super) async fn handle_burst(
        &self,
        burst: &[UnansweredMessage],
        message: &UnansweredMessage,
        context: &mut Vec<Value>,
    ) -> Result<Saves> {
        let texts: Vec<&str> = burst.iter().map(|text| text.content.as_str()).collect();
        let links = Self::burst_links(&texts, message.is_reminder());
        let burst_links = self.agent.save_or_read(&texts, links).await?;
        let links_to_save = burst_links.to_save;
        let links_to_read = burst_links.to_read;
        let saved = !links_to_save.is_empty();
        if !saved && links_to_read.is_empty() {
            return Ok(Saves::Nothing);
        }

        let urls: Vec<String> = links_to_save
            .iter()
            .map(|link| link.url.to_string())
            .collect();
        let mut result = "Nothing saved.".to_string();
        if saved {
            let note = Self::burst_words(&texts, &links_to_read);
            result = self
                .embed_and_save(message.id, &urls, note.as_deref())
                .await?
                .into_text();
            self.react(burst, Tapback::Like).await?;
        }
        let (read_text, images) = self.read_links(&links_to_read).await;
        result += &read_text;
        result += "\n\nAnswer every other question or request in the newest messages in text.";

        Self::push_save_call(context, &urls, result, &images);
        if !saved {
            Ok(Saves::Nothing)
        } else if burst_links.asks_more || !links_to_read.is_empty() {
            Ok(Saves::AndMore)
        } else {
            Ok(Saves::Only)
        }
    }

    /// The links Clef may keep. A reminder's links were saved before. A URL sent twice counts
    /// once.
    pub(super) fn burst_links(texts: &[&str], is_reminder: bool) -> Vec<Link> {
        if is_reminder {
            return Vec::new();
        }
        let mut seen = HashSet::new();
        let mut links = Vec::new();
        for text in texts {
            for link in Link::find_all(text) {
                if !link.suspicious && seen.insert(link.url.clone()) {
                    links.push(link);
                }
            }
        }
        links
    }

    /// The user's words in the burst, without the URLs. They become each saved link's context.
    /// A text with a link to read is skipped. Its words are a question about that link.
    pub(super) fn burst_words(texts: &[&str], links_to_read: &[Link]) -> Option<String> {
        let mut words = Vec::new();
        for text in texts {
            let (rest, urls) = Link::split(text);
            let asks_about_a_link = links_to_read
                .iter()
                .any(|link| urls.contains(&link.url.to_string()));
            if !rest.is_empty() && !asks_about_a_link {
                words.push(rest);
            }
        }
        if words.is_empty() {
            None
        } else {
            Some(words.join("\n"))
        }
    }

    /// Reads each link the user only asked about. Returns a line for each one, and the photos
    /// among them.
    pub(super) async fn read_links(&self, links: &[Link]) -> (String, Vec<(String, Vec<u8>)>) {
        let mut text = String::new();
        let mut images = Vec::new();
        for link in links {
            let media = Media::read(&link.url, None, &self.env, &self.agent).await;
            if let Some((mime, bytes)) = media.image_or_video {
                if mime.starts_with("image/") {
                    images.push((mime, bytes));
                }
            }
            text += &format!(
                "\nNot saved, since the user only asked about it: {}: {}",
                link.url, media.text
            );
        }
        (text, images)
    }

    /// Adds a `save` call and its result to the context, as if the model had made the call.
    /// The model then knows what was saved. The photos the user asked about follow.
    pub(super) fn push_save_call(
        context: &mut Vec<Value>,
        urls: &[String],
        result: String,
        images: &[(String, Vec<u8>)],
    ) {
        let call =
            json!({ "type": "tool_use", "id": "keep", "name": "save", "input": { "urls": urls } });
        context.push(json!({ "role": "assistant", "content": [call] }));
        Agent::push_results(context, vec![ToolResult::Done(result)]);
        if !images.is_empty() {
            let content: Vec<Value> = images
                .iter()
                .map(|(mime, bytes)| json!({ "type": "image", "source": { "type": "base64", "media_type": mime, "data": BASE64.encode(bytes) } }))
                .collect();
            context.push(json!({ "role": "user", "content": content }));
        }
    }

    pub(super) async fn run_tool(
        &self,
        call: &std::result::Result<ToolCall, String>,
        burst: &[UnansweredMessage],
        message: &UnansweredMessage,
        saved: bool,
    ) -> Result<ToolResult> {
        let call = match call {
            Ok(call) => call,
            Err(error) => return Ok(ToolResult::Error(error.clone())),
        };
        match call {
            ToolCall::Save { urls, note } => {
                // Clef saved the links it kept from the newest texts before the model ran. The
                // model saves only a link that is saved, or one from the user text just before
                // the newest texts, as in "is this legit? <link>" and then "ok save it". Gemma
                // once saved a file name the user typed as a website.
                let previous_query = "SELECT * FROM chat WHERE role = 'user' AND id < ? \
                    ORDER BY id DESC LIMIT 1";
                let previous_text: Vec<Row> = self
                    .sql
                    .exec(previous_query, Some(vec![burst[0].id.into()]))?
                    .to_array()?;
                let mut links_before_burst = HashSet::new();
                for row in previous_text {
                    for link in Link::find_all(&row.content) {
                        links_before_burst.insert(link.url.to_string());
                    }
                }
                for url in urls {
                    if !self.is_known_url(url, &links_before_burst)? {
                        return Ok(ToolResult::Error(format!(
                            "{url} cannot be saved: it is not saved, and the user did not send it before these messages."
                        )));
                    }
                }
                self.embed_and_save(message.id, urls, note.as_deref()).await
            }
            ToolCall::React { emoji } => {
                if !saved && !message.is_reminder() {
                    self.react(burst, *emoji).await?;
                }
                Ok(ToolResult::Done("ok".to_string()))
            }
            ToolCall::Remind(remind) => self.remind(remind, message.id),
            ToolCall::Search(search) => self.search(search, burst[0].turn()).await,
            ToolCall::Cancel { id } => self.cancel(*id),
            ToolCall::Settings { key, value } => self.apply_setting(key, value),
            ToolCall::PageLink {} => Ok(ToolResult::Done(PAGE_LINK_ADDED.to_string())),
        }
    }

    /// Why Satchel refuses `call`, if it does. Text the user did not write, such as a web page,
    /// can ask for a call the user never wanted.
    pub(super) async fn refusal(
        &self,
        call: &ToolCall,
        read_untrusted: bool,
        user_urls: &HashSet<String>,
        user_texts: &[&str],
    ) -> Result<Option<String>> {
        // Saving fetches the URL. A made-up URL can carry the user's data to another site.
        if let ToolCall::Save { urls, .. } = call {
            for url in urls {
                if !self.is_known_url(url, user_urls)? {
                    return Ok(Some(format!(
                        "{url} is not in the user's messages or saves. Save only URLs the user sent."
                    )));
                }
            }
            return Ok(None);
        }
        if !read_untrusted {
            return Ok(None);
        }

        // After untrusted text, a change to settings or reminders runs only when the user's own
        // texts ask for it. A new reminder is fine.
        let change = match call {
            ToolCall::Settings { key, value } if value.trim().is_empty() => {
                format!("remove the setting {key}")
            }
            ToolCall::Settings { key, value } => format!("set {key} to \"{value}\""),
            ToolCall::Cancel { id } => match self.reminder(*id)? {
                Some(reminder) => format!("cancel the reminder \"{}\"", reminder.content),
                None => return Ok(None),
            },
            ToolCall::Remind(remind) if remind.id.is_some() => {
                format!("move the reminder \"{}\"", remind.note)
            }
            _ => return Ok(None),
        };
        if user_texts.is_empty() || !self.agent.user_asks_for(user_texts, &change).await? {
            return Ok(Some(NOT_ASKED.to_string()));
        }
        Ok(None)
    }

    /// The URLs in `text` that the user did not send in the chat or save.
    pub(super) fn unknown_urls(
        &self,
        text: &str,
        user_urls: &HashSet<String>,
    ) -> Result<Vec<String>> {
        let (_, urls) = Link::split(text);
        let mut unknown_urls = Vec::new();
        for url in urls {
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

    pub(super) async fn finish(
        &self,
        text: String,
        burst: &[UnansweredMessage],
        message: &UnansweredMessage,
        saved: bool,
    ) -> Result<String> {
        // iMessage shows no HTML. Gemma once wrote a tapback as a `<button>` tag. A tag is a name
        // and then a space, ">" or "/", with no "://" inside. "<3" and "<https://...>" stay.
        let mut text = text;
        let mut from = 0;
        while let Some(found) = text[from..].find('<') {
            let start = from + found;
            let rest = &text[start + 1..];
            let name_end = rest
                .find(|c: char| !c.is_ascii_alphabetic() && c != '/')
                .unwrap_or(rest.len());
            let after_name = rest[name_end..].chars().next();
            let is_tag = name_end > 0 && matches!(after_name, Some(' ' | '>' | '/'));
            match (is_tag, rest.find('>')) {
                (true, Some(len)) if !rest[..len].contains("://") => {
                    text.replace_range(start..=start + 1 + len, "");
                }
                _ => from = start + 1,
            }
        }
        let text = text.trim().to_string();
        let tapback = serde_json::from_value::<Tapback>(text.clone().into());
        let (Ok(emoji), false) = (tapback, message.is_reminder()) else {
            return Ok(text);
        };
        if !saved {
            self.react(burst, emoji).await?;
        }
        Ok(String::new())
    }

    // --- Tools -----------------------------------------------------------------------------------

    /// A tapback answers the whole burst. It goes on every text in it.
    pub(super) async fn react(&self, burst: &[UnansweredMessage], emoji: Tapback) -> Result<()> {
        for text in burst {
            self.linq.react(&text.event_id, emoji).await?;
        }
        Ok(())
    }

    pub(super) async fn embed_and_save(
        &self,
        message_id: i64,
        urls: &[String],
        user_context: Option<&str>,
    ) -> Result<ToolResult> {
        let mut save_result = Vec::new();
        if urls.is_empty() {
            if let Some(user_context) = user_context {
                let vector = self
                    .agent
                    .embed(Agent::SAVED_ITEM, user_context, None)
                    .await?;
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
                save_result.push(format!("- {url}: {}", media.text));
                self.upsert_saved(message_id, &media, user_context, Some(vector))?;
            }
        }

        if save_result.is_empty() {
            return Ok(ToolResult::Error("nothing to save".to_string()));
        }
        Ok(ToolResult::Done(format!(
            "ok. Search text:\n{}",
            save_result.join("\n")
        )))
    }

    pub(super) fn remind(&self, remind: &Remind, message_id: i64) -> Result<ToolResult> {
        let saved_zone = self.time_zone()?;
        let now = Timestamp::now().as_second();
        if let (Some(zone), None) = (&remind.at_zone, &saved_zone) {
            self.change_setting(
                &SettingChange::TimeZone(zone.clone()),
                Timestamp::now().as_second(),
            )?;
            // The "Now:" line was in UTC. A date such as "tomorrow" worked out from it is right
            // when the date in the user's zone is the same.
            let utc_date = Timestamp::now().to_zoned_datetime(TimeZone::UTC).date();
            let local_date = Timestamp::now().to_zoned_datetime(zone.clone()).date();
            if utc_date != local_date {
                return Ok(ToolResult::Error(format!(
                "the time zone is saved, but `at` was worked out from UTC. {} Work out `at` again from this time and call remind again.",
                    Self::now_line(Some(zone))?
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
                    Self::local_time(old.schedule.due_at, &zone)?,
                    Self::local_time(remind.schedule.due_at, &zone)?
                )
            }
            None if remind.id.is_some() => {
                return Ok(ToolResult::Error(NOT_PENDING.to_string()));
            }
            None => "ok".to_string(),
        };

        self.set_reminder(id, Some(&remind.schedule))?;
        Ok(ToolResult::Done(reply))
    }

    pub(super) fn cancel(&self, id: i64) -> Result<ToolResult> {
        let Some(reminder) = self.reminder(id)? else {
            return Ok(ToolResult::Error(NOT_PENDING.to_string()));
        };
        self.set_reminder(id, None)?;
        Ok(ToolResult::Done(format!(
            "ok, canceled the \"{}\" reminder. Tell the user.",
            reminder.content
        )))
    }

    pub(super) fn apply_setting(&self, key: &str, value: &str) -> Result<ToolResult> {
        let change = match SettingChange::parse(key, value) {
            Ok(change) => change,
            Err(error) => return Ok(ToolResult::Error(error)),
        };
        self.change_setting(&change, Timestamp::now().as_second())?;
        let reply = match &change {
            SettingChange::TimeZone(zone) => format!("ok. {}", Self::now_line(Some(zone))?),
            SettingChange::Set { .. } => "ok".to_string(),
            SettingChange::Remove { key } => format!("ok, removed {key}"),
        };
        Ok(ToolResult::Done(reply))
    }
}
