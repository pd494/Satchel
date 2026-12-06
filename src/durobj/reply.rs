use super::*;

impl Satchel {
    /// Replies to every unanswered message.
    /// Returns how long until the next reminder or waiting burst, or `None` if none is pending.
    pub(super) async fn inbox(&self, space_id: &str) -> Result<Option<Duration>> {
        // Show the user that Satchel read the chat. A failure here does not stop the replies.
        if let Err(error) = self.linq.mark_read(space_id).await {
            console_error!("mark read failed: {error}");
        }

        // Each due reminder becomes a user message that the model answers.
        let zone = self.time_zone()?.unwrap_or(TimeZone::UTC);
        let now = Timestamp::now().as_second();
        let due_query = format!("{SELECT_REMINDERS} AND r.due_at <= ? ORDER BY r.due_at");
        let due: Vec<Reminder> = self
            .sql
            .exec(&due_query, Some(vec![now.into()]))?
            .to_array()?;
        for reminder in due {
            let event_id = format!(
                "{REMINDER_EVENT_PREFIX}{}:{}",
                reminder.id, reminder.schedule.due_at
            );
            let mut content = format!("{REMINDER_DUE}{}", reminder.content);
            if let Some(urls) = &reminder.urls {
                content.push('\n');
                content.push_str(urls);
            }

            self.save_user_message(&event_id, &content)?;
            let next = reminder.next_fire(&zone)?;
            self.set_reminder(reminder.id, next.as_ref())?;
        }

        let mut burst_due_at = self.reply_all(space_id).await?;
        if burst_due_at.is_none() {
            if let Err(error) = self.compact().await {
                console_error!("compaction failed: {error}");
            }
            burst_due_at = self.reply_all(space_id).await?;
        }

        // A text that came in while this ran set its own alarm, and the alarm this returns
        // replaces it. It waits out its debounce, not the next reminder. A text Satchel kept
        // after a failed send is tried again now.
        if burst_due_at.is_none() {
            let waiting = Self::next_turn(self.unanswered()?);
            burst_due_at = waiting.last().map(|message| message.created_at + DEBOUNCE);
        }

        // Wake for the next reminder or the waiting burst, whichever comes first.
        let wake_at = match (self.next_due()?, burst_due_at) {
            (Some(reminder), Some(burst)) => reminder.min(burst),
            (Some(reminder), None) => reminder,
            (None, Some(burst)) => burst,
            (None, None) => return Ok(None),
        };
        Ok(Some(Self::until(wake_at)))
    }

    pub(super) fn until(at: i64) -> Duration {
        Duration::from_secs(at.saturating_sub(Timestamp::now().as_second()).max(0) as u64)
    }

    /// Replies to every burst it can. Stops at a burst whose newest text is under `DEBOUNCE`
    /// seconds old, and returns the time that burst can be answered. Returns `None` when every
    /// text has its reply.
    pub(super) async fn reply_all(&self, space_id: &str) -> Result<Option<i64>> {
        let mut burst_due_at = None;
        loop {
            let burst = Self::next_turn(self.unanswered()?);
            let Some(message) = burst.last() else {
                break;
            };
            // A text that arrived while this alarm ran waits out its own debounce.
            let debounced = message.created_at + DEBOUNCE;
            if !message.alone() && debounced > Timestamp::now().as_second() {
                burst_due_at = Some(debounced);
                break;
            }

            // Count this attempt before the run, on every text of the burst. A crash mid-run
            // still counts toward `MAX_ATTEMPTS`, and a new text does not restart the count.
            let last_try = burst.iter().any(|sent| sent.attempts >= MAX_ATTEMPTS);
            let attempt_query = "UPDATE messages SET attempts = attempts + 1 WHERE event_id = ?";
            for sent in &burst {
                self.sql
                    .exec(attempt_query, Some(vec![sent.event_id.as_str().into()]))?;
            }

            // Get the reply: the stored one, `SORRY`, or a new one from the model.
            let typing = message.response.is_none() && !last_try;
            if typing {
                self.show_typing(space_id, true).await;
            }
            let reply = self.response_for(&burst, last_try).await;
            if typing && !matches!(&reply, Ok(text) if !text.is_empty()) {
                self.show_typing(space_id, false).await;
            }
            let text = reply?;

            // Send it. Mark it sent if the send worked, or if this was the last try.
            // An unsent reply is sent again on the next `inbox`.
            let sent = self.send_text(space_id, &message.event_id, &text).await;
            if sent.is_ok() || last_try {
                self.mark_sent(&message.event_id)?;
            }
            sent?;
        }
        Ok(burst_due_at)
    }

    /// Typing dots are a nicety. A failure does not stop the reply.
    pub(super) async fn show_typing(&self, space_id: &str, on: bool) {
        if let Err(error) = self.linq.typing(space_id, on).await {
            console_error!("typing failed: {error}");
        }
    }

    /// The messages one reply answers, oldest first: the texts sent together. A due reminder,
    /// or a stored reply that failed to send, is a turn of its own.
    pub(super) fn next_turn(mut unanswered: Vec<UnansweredMessage>) -> Vec<UnansweredMessage> {
        let end = unanswered
            .iter()
            .position(UnansweredMessage::alone)
            .unwrap_or(usize::MAX);
        unanswered.truncate(end.max(1));
        unanswered
    }

    /// Returns the stored unsent reply, or makes and stores a new one. The reply belongs to the
    /// last text of the burst and is empty if the model only reacted. The other texts are marked
    /// answered.
    pub(super) async fn response_for(
        &self,
        burst: &[UnansweredMessage],
        last_try: bool,
    ) -> Result<String> {
        let (message, earlier) = burst.split_last().expect("a burst has a text");
        if let Some(text) = &message.response {
            return Ok(text.clone());
        }

        let username = Usernames::username(&self.env, &self.user_do_id(), None).await?;
        let text = match (last_try, username) {
            (false, Some(username)) => self.run_agent(burst, message, &username).await?,
            (false, None) => self.onboard(burst, message).await?,
            (true, _) if message.is_reminder() => message.content.clone(),
            (true, _) => SORRY.to_string(),
        };

        for earlier in earlier {
            self.mark_sent(&earlier.event_id)?;
        }
        let insert_query =
            "INSERT INTO messages (role, reply_to, content) VALUES ('assistant', ?, ?)";
        self.sql.exec(
            insert_query,
            Some(vec![message.event_id.as_str().into(), text.as_str().into()]),
        )?;
        Ok(text)
    }

    pub(super) async fn onboard(
        &self,
        burst: &[UnansweredMessage],
        message: &UnansweredMessage,
    ) -> Result<String> {
        let chat = self.chat(None, Some(message.turn()))?;
        if chat.len() == burst.len() {
            return Ok(INTRO.to_string());
        }
        let Some(name) = Usernames::parse(&message.content) else {
            return Ok(BAD_NAME.to_string());
        };
        let confirm = format!("Type {name} again to confirm. A username can never change.");
        let last_reply = chat
            .iter()
            .rev()
            .find(|row| matches!(row.role, Role::Assistant));
        if last_reply.map(|row| &row.content) != Some(&confirm) {
            return Ok(confirm);
        }
        if Usernames::username(&self.env, &self.user_do_id(), Some(&name)).await?
            != Some(name.clone())
        {
            return Ok(format!("{name} is taken. Pick another one."));
        }
        let link = self.page_link(&name)?;
        let minutes = Token::SignIn.lifetime_seconds() / 60;
        Ok(format!(
            "Done! Here's your page. The link signs you in, once, in the next {minutes} minutes. Later, text me \"send me my page\" for a new one.\n{link}"
        ))
    }

    pub(super) fn page_link(&self, username: &str) -> Result<String> {
        let token = self.new_token(Token::SignIn)?;
        Ok(format!("https://{username}.{PAGE_DOMAIN}/?token={token}"))
    }

    /// Sends each part of `text` as its own message. Linq requires a link or media part to be
    /// the only part.
    pub(super) async fn send_text(&self, space_id: &str, event_id: &str, text: &str) -> Result<()> {
        let (rest, mut urls) = Link::split(text);
        let mut seen = HashSet::new();
        urls.retain(|url| seen.insert(url.clone()));
        let mut parts = Vec::new();
        if !rest.is_empty() {
            parts.push(Part::Text(rest));
        }

        for url in urls {
            let linq_id = url.rsplit('/').nth(1).unwrap_or_default().to_owned();
            let part = match Kind::from_url(&url) {
                Kind::Link | Kind::Note => Part::Link(url),
                Kind::Voice => Part::Voice(linq_id),
                _ => Part::Media(linq_id),
            };
            parts.push(part);
        }

        for (i, part) in parts.into_iter().enumerate() {
            self.linq
                .send(space_id, &format!("{event_id}:{i}"), part)
                .await?;
        }
        Ok(())
    }
}
