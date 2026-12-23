use super::*;
use crate::mcp::{McpMethod, McpRequest};
use crate::oauth::{AccessRequest, App, Metadata};

impl Satchel {
    // --- MCP -------------------------------------------------------------------------------------

    /// Answers one MCP request from an app the user allowed.
    pub(super) async fn mcp(&self, mut req: Request) -> Result<Response> {
        if !self.app_is_allowed(&req)? {
            return Response::error("connect this app first", 401);
        }
        let body = req.text().await?;
        let request = match McpRequest::parse(req.headers(), &body)? {
            Ok(request) => request,
            Err(refusal) => return refusal.response(),
        };
        let result = match &request.method {
            McpMethod::Answer(result) => result.clone(),
            McpMethod::CallTool(call) => McpRequest::tool_result(self.run_app_tool(call).await),
        };
        request.respond(result)
    }

    async fn run_app_tool(&self, call: &std::result::Result<ToolCall, String>) -> ToolResult {
        let result = match call {
            Ok(ToolCall::Search(search)) => self.search(search, None).await,
            Ok(ToolCall::Save { urls, note }) => {
                self.save(APP_SAVE_ID, urls, note.as_deref()).await
            }
            Ok(_) => Err("an app can only search and save".into()),
            Err(error) => return ToolResult::Error(error.clone()),
        };
        result.unwrap_or_else(|error| {
            console_error!("app tool failed: {error}");
            ToolResult::Error("Satchel could not do that. Try again.".to_string())
        })
    }

    fn app_is_allowed(&self, req: &Request) -> Result<bool> {
        let authorization = req.headers().get("authorization")?.unwrap_or_default();
        let Some((scheme, token)) = authorization.split_once(' ') else {
            return Ok(false);
        };
        if !scheme.eq_ignore_ascii_case("bearer") {
            return Ok(false);
        }
        let select_query =
            "SELECT id FROM apps WHERE access_hash = ? AND refreshed_at > unixepoch() - ?";
        let found: Vec<Value> = self
            .sql
            .exec(
                select_query,
                Some(vec![
                    Self::hash(token.trim()).into(),
                    APP_ACCESS_SECONDS.into(),
                ]),
            )?
            .to_array()?;
        Ok(!found.is_empty())
    }

    // --- Connecting ------------------------------------------------------------------------------

    /// What the Allow screen shows, and the URL that says no.
    pub(super) async fn show_access_request(&self, mut req: Request) -> Result<Response> {
        let (_, app) = match Self::access_request(&mut req).await? {
            Ok(parsed) => parsed,
            Err(error) => return Self::error(400, &error),
        };
        let deny_url = app.answer("error", "access_denied");
        Self::json(json!({ "name": app.name, "place": app.place, "deny_url": deny_url }))
    }

    /// The user tapped Allow. Returns the URL that takes a one-time code to the app.
    pub(super) async fn allow_app(&self, mut req: Request) -> Result<Response> {
        let (request, app) = match Self::access_request(&mut req).await? {
            Ok(parsed) => parsed,
            Err(error) => return Self::error(400, &error),
        };
        self.sql.exec(
            "DELETE FROM app_codes WHERE expires_at <= unixepoch()",
            None,
        )?;
        let code = Self::random_token(TOKEN_BYTES)?;
        let insert_query = "INSERT INTO app_codes \
            (code_hash, client_id, redirect_uri, challenge, expires_at) \
            VALUES (?, ?, ?, ?, unixepoch() + ?)";
        self.sql.exec(
            insert_query,
            Some(vec![
                Self::hash(&code).into(),
                request.client_id.as_str().into(),
                request.redirect_uri.as_str().into(),
                request.code_challenge.as_str().into(),
                APP_CODE_SECONDS.into(),
            ]),
        )?;
        Self::json(json!({ "url": app.answer("code", &code) }))
    }

    async fn access_request(
        req: &mut Request,
    ) -> Result<std::result::Result<(AccessRequest, App), String>> {
        let origin = req.url()?.origin().ascii_serialization();
        let Ok(request) = req.json::<AccessRequest>().await else {
            return Ok(Err("the link is missing a part".to_string()));
        };
        Ok(request.app(&origin).map(|app| (request, app)))
    }

    // --- Tokens ----------------------------------------------------------------------------------

    /// The OAuth token endpoint: swaps a one-time code, or a refresh token, for new tokens.
    pub(super) async fn issue_tokens(&self, mut req: Request) -> Result<Response> {
        let origin = req.url()?.origin().ascii_serialization();
        // A form body has the same encoding as a URL query.
        let form = Url::parse(&format!("https://do/?{}", req.text().await?))?;
        let form: HashMap<_, _> = form.query_pairs().into_owned().collect();
        let field = |name: &str| form.get(name).map(String::as_str).unwrap_or_default();

        if let Some(resource) = form.get("resource") {
            if !Metadata::is_for_mcp(resource, &origin) {
                return Self::error(400, "invalid_target");
            }
        }
        let tokens = match field("grant_type") {
            "authorization_code" => {
                // Deleting the code first makes it work once, even when the rest is wrong.
                let delete_query = "DELETE FROM app_codes WHERE code_hash = ? \
                    AND expires_at > unixepoch() \
                    RETURNING client_id, redirect_uri, challenge";
                let mut codes: Vec<AppCode> = self
                    .sql
                    .exec(delete_query, Some(vec![Self::hash(field("code")).into()]))?
                    .to_array()?;
                match codes.pop() {
                    // An S256 challenge is the same hash that Satchel stores for its tokens.
                    Some(code)
                        if code.client_id == field("client_id")
                            && code.redirect_uri == field("redirect_uri")
                            && code.challenge == Self::hash(field("code_verifier")) =>
                    {
                        Some(self.connect_app(&code)?)
                    }
                    _ => None,
                }
            }
            "refresh_token" => self.refresh_app(field("client_id"), field("refresh_token"))?,
            _ => return Self::error(400, "unsupported_grant_type"),
        };
        match tokens {
            Some((access, refresh)) => {
                Self::json(Metadata::tokens(&access, APP_ACCESS_SECONDS, &refresh))
            }
            None => Self::error(400, "invalid_grant"),
        }
    }

    /// Returns the app's access token and refresh token.
    fn connect_app(&self, code: &AppCode) -> Result<(String, String)> {
        let app = App::parse(&code.client_id, &code.redirect_uri).map_err(Error::RustError)?;
        let access = Self::random_token(TOKEN_BYTES)?;
        let refresh = Self::random_token(TOKEN_BYTES)?;
        let insert_query = "INSERT INTO apps \
            (client_id, name, place, seed, access_hash, refresh_hash) VALUES (?, ?, ?, ?, ?, ?)";
        self.sql.exec(
            insert_query,
            Some(vec![
                code.client_id.as_str().into(),
                app.name.into(),
                app.place.into(),
                Self::random_token(TOKEN_BYTES)?.into(),
                Self::hash(&access).into(),
                Self::hash(&refresh).into(),
            ]),
        )?;
        Ok((access, refresh))
    }

    /// Replaces both tokens of an app. A refresh token works once, except that a repeat within
    /// `APP_REPEAT_SECONDS` returns the same new tokens.
    fn refresh_app(&self, client_id: &str, used: &str) -> Result<Option<(String, String)>> {
        let used_hash = Self::hash(used);
        let select_query = "SELECT id, seed FROM apps WHERE client_id = ?1 AND ( \
            (refresh_hash = ?2 AND refreshed_at > unixepoch() - ?3) \
            OR (used_hash = ?2 AND refreshed_at > unixepoch() - ?4))";
        let mut found: Vec<Refreshing> = self
            .sql
            .exec(
                select_query,
                Some(vec![
                    client_id.into(),
                    used_hash.as_str().into(),
                    APP_IDLE_SECONDS.into(),
                    APP_REPEAT_SECONDS.into(),
                ]),
            )?
            .to_array()?;
        let Some(app) = found.pop() else {
            return Ok(None);
        };
        let access = Self::hash(&format!("{} access {used}", app.seed));
        let refresh = Self::hash(&format!("{} refresh {used}", app.seed));
        // A repeat matches no `refresh_hash`, so it changes nothing.
        let update_query = "UPDATE apps SET access_hash = ?, refresh_hash = ?, \
            used_hash = refresh_hash, refreshed_at = unixepoch() WHERE id = ? AND refresh_hash = ?";
        self.sql.exec(
            update_query,
            Some(vec![
                Self::hash(&access).into(),
                Self::hash(&refresh).into(),
                app.id.into(),
                used_hash.into(),
            ]),
        )?;
        Ok(Some((access, refresh)))
    }

    // --- The page's list of apps -----------------------------------------------------------------

    pub(super) fn apps(&self) -> Result<Response> {
        self.sql.exec(
            "DELETE FROM apps WHERE refreshed_at <= unixepoch() - ?",
            Some(vec![APP_IDLE_SECONDS.into()]),
        )?;
        let select_query = "SELECT id, name, place, connected_at FROM apps ORDER BY id DESC";
        let apps: Vec<ConnectedApp> = self.sql.exec(select_query, None)?.to_array()?;
        Self::json(json!({ "apps": apps }))
    }

    pub(super) async fn disconnect_app(&self, mut req: Request) -> Result<Response> {
        let Ok(request) = req.json::<ItemId>().await else {
            return Response::error("bad request", 400);
        };
        self.sql.exec(
            "DELETE FROM apps WHERE id = ?",
            Some(vec![request.id.into()]),
        )?;
        Self::json(json!({ "disconnected": true }))
    }
}
