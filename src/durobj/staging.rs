use super::*;

impl Satchel {
    /// Signs a tester in without a text, because staging has no phone number. Only
    /// `Api::staging_sign_in` sends this.
    pub(super) async fn staging_sign_in(&self, mut req: Request) -> Result<Response> {
        let name = req.text().await?;
        let claimed = Usernames::username(&self.env, &self.user_do_id(), Some(&name)).await?;
        if claimed.as_ref() != Some(&name) {
            return Response::error("that username is taken", 409);
        }
        Response::ok(self.page_link(&name)?)
    }
}
