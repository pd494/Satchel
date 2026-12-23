use super::*;

impl Satchel {
    /// Signs a tester in without a text. Staging has no phone number to text. The Worker sends
    /// this only when it has a `STAGING_KEY`, and production has none.
    pub(super) async fn staging_sign_in(&self, mut req: Request) -> Result<Response> {
        let Some(name) = Usernames::parse(&req.text().await?) else {
            return Response::error(BAD_NAME, 400);
        };
        Usernames::create_table(&self.env).await?;
        let claimed = Usernames::username(&self.env, &self.user_do_id(), Some(&name)).await?;
        if claimed.as_ref() != Some(&name) {
            return Response::error("that username is taken", 409);
        }
        Response::ok(self.page_link(&name)?)
    }
}
