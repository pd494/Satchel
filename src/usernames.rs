use worker::{Env, Result};

pub const RESERVED_SUBDOMAINS: [&str; 9] = [
    "api", "dev", "webhook", "www", "app", "my", "mail", "admin", "help",
];
/// `*-staging.textsatchel.com` goes to the staging Worker.
const STAGING_SUFFIX: &str = "-staging";
const BINDING: &str = "USERNAMES";

pub struct Usernames;

impl Usernames {
    pub fn parse(text: &str) -> Option<String> {
        let name = text.trim().to_lowercase();
        let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        let valid = (3..=30).contains(&name.len())
            && name.chars().all(allowed)
            && !name.starts_with('-')
            && !name.ends_with('-')
            && !name.ends_with(STAGING_SUFFIX)
            && !RESERVED_SUBDOMAINS.contains(&name.as_str());
        if valid {
            Some(name)
        } else {
            None
        }
    }

    /// Production made this table by hand.
    pub async fn create_table(env: &Env) -> Result<()> {
        let create_query = "CREATE TABLE IF NOT EXISTS usernames (username TEXT PRIMARY KEY, \
            user_do_id TEXT UNIQUE NOT NULL, claimed_at INTEGER NOT NULL) STRICT";
        env.d1(BINDING)?.prepare(create_query).run().await?;
        Ok(())
    }

    pub async fn username(
        env: &Env,
        user_do_id: &str,
        claim: Option<&str>,
    ) -> Result<Option<String>> {
        let db = env.d1(BINDING)?;
        if let Some(name) = claim {
            let insert_query = "INSERT INTO usernames (username, user_do_id, claimed_at) \
                VALUES (?, ?, unixepoch()) ON CONFLICT DO NOTHING";
            db.prepare(insert_query)
                .bind(&[name.into(), user_do_id.into()])?
                .run()
                .await?;
        }
        let select_query = "SELECT username FROM usernames WHERE user_do_id = ?";
        let statement = db.prepare(select_query).bind(&[user_do_id.into()])?;
        statement.first::<String>(Some("username")).await
    }

    pub async fn user_do_id(env: &Env, name: &str) -> Result<Option<String>> {
        let db = env.d1(BINDING)?;
        let select_query = "SELECT user_do_id FROM usernames WHERE username = ?";
        let statement = db.prepare(select_query).bind(&[name.into()])?;
        statement.first::<String>(Some("user_do_id")).await
    }

    pub async fn release(env: &Env, user_do_id: &str) -> Result<()> {
        let db = env.d1(BINDING)?;
        let delete_query = "DELETE FROM usernames WHERE user_do_id = ?";
        db.prepare(delete_query)
            .bind(&[user_do_id.into()])?
            .run()
            .await?;
        Ok(())
    }
}
