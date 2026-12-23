use super::*;
use crate::oauth::{self, AccessRequest, App};

impl Satchel {
    /// `/api/apps/request` returns what the Allow screen shows, and the URL that says no.
    /// `/api/apps/allow` is the user's tap on Allow. It returns the URL that takes a one-time code
    /// to the app.
    pub(super) async fn answer_app(&self, mut req: Request) -> Result<Response> {
        let origin = req.url()?.origin().ascii_serialization();
        let Ok(request) = req.json::<AccessRequest>().await else {
            return Self::error(400, "the link is missing a part");
        };
        let app = match request.app(&origin) {
            Ok(app) => app,
            Err(error) => return Self::error(400, &error),
        };
        if req.path() == "/api/apps/request" {
            let deny = app.answer("error", "access_denied");
            return Self::json(json!({ "name": app.name, "place": app.place, "deny_url": deny }));
        }
        let expired_query = "DELETE FROM app_codes WHERE expires_at <= unixepoch()";
        self.sql.exec(expired_query, None)?;
        let code = Self::random_token(TOKEN_BYTES)?;
        let insert_query = format!(
            "INSERT INTO app_codes (code_hash, client_id, redirect_uri, challenge, expires_at) \
            VALUES (?, ?, ?, ?, unixepoch() + {APP_CODE_SECONDS})"
        );
        let bindings = vec![
            Self::hash(&code).into(),
            request.client_id.into(),
            request.redirect_uri.into(),
            request.code_challenge.into(),
        ];
        self.rows(&insert_query, bindings)?;
        Self::json(json!({ "url": app.answer("code", &code) }))
    }

    /// The OAuth token endpoint: swaps a one-time code, or a refresh token, for new tokens.
    pub(super) async fn issue_tokens(&self, mut req: Request) -> Result<Response> {
        let origin = req.url()?.origin().ascii_serialization();
        // A form body has the same encoding as a URL query.
        let form = Url::parse(&format!("https://do/?{}", req.text().await?))?;
        let form: HashMap<_, _> = form.query_pairs().into_owned().collect();
        let field = |name: &str| form.get(name).map(String::as_str).unwrap_or_default();
        let client_id = field("client_id");

        if !oauth::is_for_mcp(form.get("resource"), &origin) {
            return Self::error(400, "invalid_target");
        }
        let tokens = match field("grant_type") {
            "authorization_code" => {
                // Deleting the code first makes it work once, even when the rest is wrong.
                let delete_query = "DELETE FROM app_codes WHERE code_hash = ? \
                    AND expires_at > unixepoch() RETURNING client_id, redirect_uri, challenge";
                let codes = self.rows(delete_query, vec![Self::hash(field("code")).into()])?;
                // An S256 challenge is the same hash that Satchel stores for its tokens.
                let (uri, challenge) = (field("redirect_uri"), Self::hash(field("code_verifier")));
                let asked =
                    json!({ "client_id": client_id, "redirect_uri": uri, "challenge": challenge });
                let connect = || self.connect_app(client_id, uri);
                (codes.first() == Some(&asked)).then(connect).transpose()?
            }
            "refresh_token" => self.refresh_app(client_id, field("refresh_token"))?,
            _ => return Self::error(400, "unsupported_grant_type"),
        };
        let Some((access, refresh)) = tokens else {
            return Self::error(400, "invalid_grant");
        };
        Self::json(json!({
            "access_token": access,
            "token_type": "Bearer",
            "expires_in": APP_ACCESS_SECONDS,
            "refresh_token": refresh,
            "scope": "satchel",
        }))
    }

    /// Returns the app's access token and refresh token.
    fn connect_app(&self, client_id: &str, redirect_uri: &str) -> Result<(String, String)> {
        let app = App::parse(client_id, redirect_uri).map_err(Error::RustError)?;
        let access = Self::random_token(TOKEN_BYTES)?;
        let refresh = Self::random_token(TOKEN_BYTES)?;
        let insert_query = "INSERT INTO apps \
            (client_id, name, place, seed, access_hash, refresh_hash) VALUES (?, ?, ?, ?, ?, ?)";
        let bindings = vec![
            client_id.into(),
            app.name.into(),
            app.place.into(),
            Self::random_token(TOKEN_BYTES)?.into(),
            Self::hash(&access).into(),
            Self::hash(&refresh).into(),
        ];
        self.rows(insert_query, bindings)?;
        Ok((access, refresh))
    }

    /// Replaces both tokens of an app. A refresh token works once, except that a repeat within
    /// `APP_REPEAT_SECONDS` returns the same new tokens.
    fn refresh_app(&self, client_id: &str, used: &str) -> Result<Option<(String, String)>> {
        let used_hash = Self::hash(used);
        let select_query = format!(
            "SELECT seed FROM apps WHERE client_id = ?1 AND ( \
            (refresh_hash = ?2 AND refreshed_at > unixepoch() - {APP_IDLE_SECONDS}) \
            OR (used_hash = ?2 AND refreshed_at > unixepoch() - {APP_REPEAT_SECONDS}))"
        );
        let bindings = vec![client_id.into(), used_hash.as_str().into()];
        let Some(app) = self.rows(&select_query, bindings)?.pop() else {
            return Ok(None);
        };
        let seed = app["seed"].as_str().unwrap_or_default();
        let access = Self::hash(&format!("{seed} access {used}"));
        let refresh = Self::hash(&format!("{seed} refresh {used}"));
        // A repeat matches no `refresh_hash`, so it changes nothing.
        let update_query = "UPDATE apps SET access_hash = ?, refresh_hash = ?, \
            used_hash = refresh_hash, refreshed_at = unixepoch() WHERE refresh_hash = ?";
        let hashes = vec![
            Self::hash(&access).into(),
            Self::hash(&refresh).into(),
            used_hash.into(),
        ];
        self.rows(update_query, hashes)?;
        Ok(Some((access, refresh)))
    }

    /// The page's list of apps.
    pub(super) fn apps(&self) -> Result<Response> {
        let idle_query =
            format!("DELETE FROM apps WHERE refreshed_at <= unixepoch() - {APP_IDLE_SECONDS}");
        self.sql.exec(&idle_query, None)?;
        let select_query = "SELECT id, name, place, connected_at FROM apps ORDER BY id DESC";
        Self::json(json!({ "apps": self.rows(select_query, vec![])? }))
    }

    pub(super) async fn disconnect_app(&self, mut req: Request) -> Result<Response> {
        let Ok(request) = req.json::<DeleteRequest>().await else {
            return Response::error("bad request", 400);
        };
        self.rows("DELETE FROM apps WHERE id = ?", vec![request.id.into()])?;
        Self::json(json!({ "disconnected": true }))
    }
}
