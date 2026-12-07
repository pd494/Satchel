use super::*;

impl Satchel {
    /// Replies to every unanswered message.
    /// Returns how long until the next reminder or waiting texts, or `None` if none is pending.
    pub(super) async fn inbox(&self, space_id: &str) -> Result<Option<Duration>> {
        // Show the user that Satchel read the chat. A failure here does not stop the replies.
        if let Err(error) = self.linq.mark_read(space_id).await {
            console_error!("mark read failed: {error}");
        }

        // Each due reminder becomes a user message that the model answers.
        let zone = self.time_zone()?.unwrap_or(TimeZone::UTC);
        let due_query = format!("{SELECT_REMINDERS} AND r.due_at <= ? ORDER BY r.due_at");
        let due: Vec<Reminder> = self
            .sql
            .exec(&due_query, Some(vec![Timestamp::now().as_second().into()]))?
            .to_array()?;
        for reminder in due {
            let event_id = format!(
                "{REMINDER_EVENT_PREFIX}{}:{}",
                reminder.id, reminder.schedule.due_at
            );
            let mut content = format!("{REMINDER_DUE}{}", reminder.content);
            if let Some(urls) = &reminder.urls {
                content.push_str(&format!("\n{urls}"));
            }
            self.save_user_message(&event_id, &content)?;
            self.set_reminder(reminder.id, reminder.next_fire(&zone)?.as_ref())?;
        }

        let mut reply_due_at = None;
        loop {
            let messages_to_answer = self.get_messages_to_answer()?;
            let Some(newest_message) = messages_to_answer.last() else {
                break;
            };
            // A text that arrived while this alarm ran waits out its own debounce.
            let reply_due = newest_message.created_at + DEBOUNCE;
            if !newest_message.alone() && reply_due > Timestamp::now().as_second() {
                reply_due_at = Some(reply_due);
                break;
            }

            // Count this attempt before the run, on every text. A crash mid-run
            // still counts toward `MAX_ATTEMPTS`, and a new text does not restart the count.
            let last_try = messages_to_answer
                .iter()
                .any(|sent| sent.attempts >= MAX_ATTEMPTS);
            let attempt_query = "UPDATE messages SET attempts = attempts + 1 \
                WHERE role = 'user' AND sent = 0 AND id <= ?";
            self.sql
                .exec(attempt_query, Some(vec![newest_message.id.into()]))?;

            let text = self
                .write_reply(space_id, &messages_to_answer, last_try)
                .await?;

            // Send it. Mark it sent if the send worked, or if this was the last try.
            // An unsent reply is sent again on the next `inbox`.
            let sent = self
                .send_text(space_id, &newest_message.event_id, &text)
                .await;
            if sent.is_ok() || last_try {
                self.mark_sent(&newest_message.event_id)?;
            }
            sent?;
        }

        // With every text answered, compact. A text that came in during compaction set its own
        // alarm, and the alarm this returns replaces it. It waits out its debounce.
        if reply_due_at.is_none() {
            if let Err(error) = self.compact().await {
                console_error!("compaction failed: {error}");
            }
            reply_due_at = self
                .get_messages_to_answer()?
                .last()
                .map(|message| message.created_at + DEBOUNCE);
        }

        // Wake for the next reminder or the waiting texts, whichever comes first.
        let wake_at = [self.get_next_reminder_at()?, reply_due_at]
            .into_iter()
            .flatten()
            .min();
        Ok(wake_at.map(Self::wait_until))
    }

    /// The reply to `messages_to_answer`: the stored one, a last-try fallback, or a new one from
    /// the model. A new reply is stored before it is sent, and the earlier texts are marked
    /// answered.
    pub(super) async fn write_reply(
        &self,
        space_id: &str,
        messages_to_answer: &[UnansweredMessage],
        last_try: bool,
    ) -> Result<String> {
        let Some(newest_message) = messages_to_answer.last() else {
            return Err("no message to answer".into());
        };
        if let Some(text) = &newest_message.response {
            return Ok(text.clone());
        }

        let text = if last_try && newest_message.is_reminder() {
            newest_message.content.clone()
        } else if last_try {
            SORRY.to_string()
        } else {
            let username = Usernames::username(&self.env, &self.user_do_id(), None).await?;
            self.show_typing(space_id, true).await;
            let reply = match username {
                Some(username) => self.run_agent(messages_to_answer, &username).await,
                None => self.onboard(messages_to_answer, newest_message).await,
            };
            if !matches!(&reply, Ok(text) if !text.is_empty()) {
                self.show_typing(space_id, false).await;
            }
            reply?
        };

        let earlier_query =
            "UPDATE messages SET sent = 1 WHERE role = 'user' AND sent = 0 AND id < ?";
        self.sql
            .exec(earlier_query, Some(vec![newest_message.id.into()]))?;
        let insert_query =
            "INSERT INTO messages (role, reply_to, content) VALUES ('assistant', ?, ?)";
        let values = vec![
            newest_message.event_id.as_str().into(),
            text.as_str().into(),
        ];
        self.sql.exec(insert_query, Some(values))?;
        Ok(text)
    }

    pub(super) fn wait_until(at: i64) -> Duration {
        Duration::from_secs(at.saturating_sub(Timestamp::now().as_second()).max(0) as u64)
    }

    /// Typing dots are a nicety. A failure does not stop the reply.
    pub(super) async fn show_typing(&self, space_id: &str, on: bool) {
        if let Err(error) = self.linq.typing(space_id, on).await {
            console_error!("typing failed: {error}");
        }
    }

    pub(super) async fn onboard(
        &self,
        texts: &[UnansweredMessage],
        message: &UnansweredMessage,
    ) -> Result<String> {
        let chat = self.chat(None, Some(message.turn()))?;
        if chat.len() == texts.len() {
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
