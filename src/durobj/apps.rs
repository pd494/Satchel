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
            McpMethod::Discover => McpRequest::discover(),
            McpMethod::Initialize { version } => McpRequest::initialize(version),
            McpMethod::Ping => json!({}),
            McpMethod::ListTools => McpRequest::tools(),
            McpMethod::CallTool(call) => McpRequest::tool_result(self.run_app_tool(call).await),
        };
        request.respond(result)
    }

    async fn run_app_tool(&self, call: &std::result::Result<ToolCall, String>) -> ToolResult {
        let result = match call {
            Ok(ToolCall::Search(search)) => self.search(search, None).await,
            Ok(ToolCall::Save { urls, note }) => match self.new_app_save_id() {
                Ok(id) => self.save(id, urls, note.as_deref()).await,
                Err(error) => Err(error),
            },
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
            "SELECT id FROM apps WHERE access_hash = ? AND access_expires_at > unixepoch()";
        let found: Vec<Value> = self
            .sql
            .exec(select_query, Some(vec![Self::hash(token.trim()).into()]))?
            .to_array()?;
        Ok(!found.is_empty())
    }

    // --- Connecting ------------------------------------------------------------------------------

    /// What the Allow screen shows, and the URL that says no.
    pub(super) async fn show_access_request(&self, mut req: Request) -> Result<Response> {
        let (request, app, origin) = match Self::access_request(&mut req).await? {
            Ok(parsed) => parsed,
            Err(error) => return Ok(Self::json(json!({ "error": error }))?.with_status(400)),
        };
        let deny_url = request.answer(&app, &origin, "error", "access_denied");
        Self::json(json!({ "name": app.name, "place": app.place, "deny_url": deny_url }))
    }

    /// The user tapped Allow. Returns the URL that takes a one-time code to the app.
    pub(super) async fn allow_app(&self, mut req: Request) -> Result<Response> {
        if !self.signed_in(&req)? {
            return Ok(Self::json(json!({ "error": "Sign in first." }))?.with_status(401));
        }
        let (request, app, origin) = match Self::access_request(&mut req).await? {
            Ok(parsed) => parsed,
            Err(error) => return Ok(Self::json(json!({ "error": error }))?.with_status(400)),
        };
        self.sql.exec(
            "DELETE FROM app_codes WHERE expires_at <= unixepoch()",
            None,
        )?;
        let code = Self::random_token(TOKEN_BYTES)?;
        let insert_query = "INSERT INTO app_codes \
            (code_hash, client_id, redirect_uri, challenge, name, place, expires_at) \
            VALUES (?, ?, ?, ?, ?, ?, unixepoch() + ?)";
        self.sql.exec(
            insert_query,
            Some(vec![
                Self::hash(&code).into(),
                request.client_id.as_str().into(),
                request.redirect_uri.as_str().into(),
                request.code_challenge.as_str().into(),
                app.name.as_str().into(),
                app.place.as_str().into(),
                APP_CODE_SECONDS.into(),
            ]),
        )?;
        Self::json(json!({ "url": request.answer(&app, &origin, "code", &code) }))
    }

    async fn access_request(
        req: &mut Request,
    ) -> Result<std::result::Result<(AccessRequest, App, String), String>> {
        let origin = req.headers().get(ORIGIN_HEADER)?.unwrap_or_default();
        let Ok(request) = req.json::<AccessRequest>().await else {
            return Ok(Err("the link is missing a part".to_string()));
        };
        Ok(match request.app(&origin) {
            Ok(app) => Ok((request, app, origin)),
            Err(error) => Err(error),
        })
    }

    // --- Tokens ----------------------------------------------------------------------------------

    /// The OAuth token endpoint: swaps a one-time code, or a refresh token, for new tokens.
    pub(super) async fn issue_tokens(&self, mut req: Request) -> Result<Response> {
        let origin = req.headers().get(ORIGIN_HEADER)?.unwrap_or_default();
        // A form body has the same encoding as a URL query.
        let form = Url::parse(&format!("https://do/?{}", req.text().await?))?;
        let form: HashMap<_, _> = form.query_pairs().into_owned().collect();
        let field = |name: &str| form.get(name).map(String::as_str).unwrap_or_default();

        if let Some(resource) = form.get("resource") {
            if !Metadata::is_for_mcp(resource, &origin) {
                return Self::token_error("invalid_target");
            }
        }
        let access = Self::random_token(TOKEN_BYTES)?;
        let refresh = Self::random_token(TOKEN_BYTES)?;
        let connected = match field("grant_type") {
            "authorization_code" => {
                // Deleting the code first makes it work once, even when the rest is wrong.
                let delete_query = "DELETE FROM app_codes WHERE code_hash = ? \
                    AND expires_at > unixepoch() \
                    RETURNING client_id, redirect_uri, challenge, name, place";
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
                        self.connect_app(&code, &access, &refresh)?;
                        true
                    }
                    _ => false,
                }
            }
            "refresh_token" => self.refresh_app(
                field("client_id"),
                field("refresh_token"),
                &access,
                &refresh,
            )?,
            _ => return Self::token_error("unsupported_grant_type"),
        };
        if !connected {
            return Self::token_error("invalid_grant");
        }
        Self::json(Metadata::tokens(&access, APP_ACCESS_SECONDS, &refresh))
    }

    fn token_error(error: &str) -> Result<Response> {
        Ok(Self::json(json!({ "error": error }))?.with_status(400))
    }

    fn connect_app(&self, code: &AppCode, access: &str, refresh: &str) -> Result<()> {
        let insert_query = "INSERT INTO apps \
            (client_id, name, place, access_hash, access_expires_at, refresh_hash) \
            VALUES (?, ?, ?, ?, unixepoch() + ?, ?)";
        self.sql.exec(
            insert_query,
            Some(vec![
                code.client_id.as_str().into(),
                code.name.as_str().into(),
                code.place.as_str().into(),
                Self::hash(access).into(),
                APP_ACCESS_SECONDS.into(),
                Self::hash(refresh).into(),
            ]),
        )?;
        Ok(())
    }

    /// Replaces both tokens of an app. A refresh token works once.
    fn refresh_app(
        &self,
        client_id: &str,
        used: &str,
        access: &str,
        refresh: &str,
    ) -> Result<bool> {
        let update_query = "UPDATE apps SET access_hash = ?, \
            access_expires_at = unixepoch() + ?, refresh_hash = ?, refreshed_at = unixepoch() \
            WHERE refresh_hash = ? AND client_id = ? AND refreshed_at > unixepoch() - ? \
            RETURNING id";
        let refreshed: Vec<Value> = self
            .sql
            .exec(
                update_query,
                Some(vec![
                    Self::hash(access).into(),
                    APP_ACCESS_SECONDS.into(),
                    Self::hash(refresh).into(),
                    Self::hash(used).into(),
                    client_id.into(),
                    APP_IDLE_SECONDS.into(),
                ]),
            )?
            .to_array()?;
        Ok(!refreshed.is_empty())
    }

    // --- The page's list of apps -----------------------------------------------------------------

    pub(super) fn apps(&self, req: &Request) -> Result<Response> {
        if !self.signed_in(req)? {
            return Ok(Self::json(json!({ "error": "Sign in first." }))?.with_status(401));
        }
        self.sql.exec(
            "DELETE FROM apps WHERE refreshed_at <= unixepoch() - ?",
            Some(vec![APP_IDLE_SECONDS.into()]),
        )?;
        let select_query = "SELECT id, name, place, connected_at FROM apps ORDER BY id DESC";
        let apps: Vec<ConnectedApp> = self.sql.exec(select_query, None)?.to_array()?;
        Self::json(json!({ "apps": apps }))
    }

    pub(super) async fn disconnect_app(&self, mut req: Request) -> Result<Response> {
        if !self.signed_in(&req)? {
            return Ok(Self::json(json!({ "error": "Sign in first." }))?.with_status(401));
        }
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
