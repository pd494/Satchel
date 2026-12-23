use base64::{engine::general_purpose::URL_SAFE_NO_PAD as BASE64, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use worker::Url;

const SCOPE: &str = "satchel";
/// An app sends its client id, a redirect URI, and its `state` back in one request of at most
/// `MAX_BODY_BYTES`.
const MAX_CLAIM_BYTES: usize = 2_048;
const MAX_REDIRECT_URIS: usize = 10;
const MAX_NAME_CHARS: usize = 40;
/// Desktop apps that take the user back with their own URL scheme. A reverse-domain scheme, such
/// as `com.example.app`, also works. Never allow `javascript` or `data`: the page opens this URL.
const APP_SCHEMES: [&str; 4] = ["cursor", "vscode", "vscode-insiders", "windsurf"];

pub struct Metadata;

impl Metadata {
    /// RFC 9728: which server issues tokens for `/mcp`.
    pub fn resource(origin: &str) -> Value {
        json!({
            "resource": Self::mcp_url(origin),
            "resource_name": "Satchel",
            "authorization_servers": [origin],
            "scopes_supported": [SCOPE],
            "bearer_methods_supported": ["header"],
        })
    }

    /// RFC 8414: where an app registers, asks the user, and gets tokens.
    pub fn server(origin: &str) -> Value {
        json!({
            "issuer": origin,
            "authorization_endpoint": format!("{origin}/connect"),
            "token_endpoint": format!("{origin}/oauth/token"),
            "registration_endpoint": format!("{origin}/oauth/register"),
            "scopes_supported": [SCOPE],
            "response_types_supported": ["code"],
            "response_modes_supported": ["query"],
            "grant_types_supported": ["authorization_code", "refresh_token"],
            "token_endpoint_auth_methods_supported": ["none"],
            "code_challenge_methods_supported": ["S256"],
            "authorization_response_iss_parameter_supported": true,
        })
    }

    /// The `WWW-Authenticate` header that tells an app where to start.
    pub fn challenge(origin: &str) -> String {
        format!(
            "Bearer resource_metadata=\"{origin}/.well-known/oauth-protected-resource/mcp\", scope=\"{SCOPE}\""
        )
    }

    pub fn tokens(access: &str, expires_in: i64, refresh: &str) -> Value {
        json!({
            "access_token": access,
            "token_type": "Bearer",
            "expires_in": expires_in,
            "refresh_token": refresh,
            "scope": SCOPE,
        })
    }

    pub fn is_for_mcp(resource: &str, origin: &str) -> bool {
        let resource = resource.trim_end_matches('/');
        resource == origin || resource == Self::mcp_url(origin)
    }

    fn mcp_url(origin: &str) -> String {
        format!("{origin}/mcp")
    }
}

/// An app's own claim of its name and of the URLs it takes the user back to. The client id is this
/// claim as base64url JSON, so registering an app stores nothing.
#[derive(Deserialize, Serialize)]
pub struct Client {
    #[serde(rename = "client_name", default)]
    name: String,
    redirect_uris: Vec<String>,
}

impl Client {
    pub fn register(body: &str) -> Result<Value, String> {
        let client = Self::parse(body.as_bytes())?;
        let claim = serde_json::to_vec(&client).map_err(|error| error.to_string())?;
        if claim.len() > MAX_CLAIM_BYTES {
            return Err("the redirect_uris are too long".to_string());
        }
        Ok(json!({
            "client_id": BASE64.encode(claim),
            "client_name": client.name,
            "redirect_uris": client.redirect_uris,
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": "none",
            "scope": SCOPE,
        }))
    }

    /// Nothing signs a client id, so this checks it as if it were a new claim.
    fn from_id(id: &str) -> Option<Self> {
        Self::parse(&BASE64.decode(id).ok()?).ok()
    }

    fn parse(claim: &[u8]) -> Result<Self, String> {
        let mut client: Self = serde_json::from_slice(claim).map_err(|error| error.to_string())?;
        client.name = client
            .name
            .chars()
            .filter(|c| c.is_alphanumeric() || " .-_()&+'".contains(*c))
            .take(MAX_NAME_CHARS)
            .collect();
        if client.redirect_uris.is_empty() || client.redirect_uris.len() > MAX_REDIRECT_URIS {
            return Err(format!("send 1 to {MAX_REDIRECT_URIS} redirect_uris"));
        }
        for uri in &client.redirect_uris {
            if Redirect::parse(uri).is_none() {
                return Err(format!("{uri} is not an allowed redirect URI"));
            }
        }
        Ok(client)
    }
}

/// A URL an app takes the user back to: `https`, this computer, or a desktop app's own scheme.
struct Redirect {
    url: Url,
    on_this_computer: bool,
}

impl Redirect {
    fn parse(uri: &str) -> Option<Self> {
        let url = Url::parse(uri).ok()?;
        if url.fragment().is_some() || !url.username().is_empty() || url.password().is_some() {
            return None;
        }
        let on_this_computer = url.scheme() == "http"
            && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        let allowed = on_this_computer
            || url.scheme() == "https"
            || url.scheme().contains('.')
            || APP_SCHEMES.contains(&url.scheme());
        allowed.then_some(Self {
            url,
            on_this_computer,
        })
    }

    /// Whether the app registered this URL. An app on this computer picks a new port each time.
    fn is_registered(&self, client: &Client) -> bool {
        client.redirect_uris.iter().any(|registered| {
            let Some(mut registered) = Self::parse(registered) else {
                return false;
            };
            if self.on_this_computer && registered.on_this_computer {
                let _ = registered.url.set_port(self.url.port());
            }
            registered.url == self.url
        })
    }

    /// Where the user's saves would go, in words for the Allow screen.
    fn place(&self) -> String {
        if self.on_this_computer {
            return "an app on this computer".to_string();
        }
        match self.url.host_str() {
            Some(host) if self.url.scheme() == "https" => host.to_string(),
            _ => format!("the {} app on this computer", self.url.scheme()),
        }
    }
}

/// The query of `/connect`, which an app opens to ask for access.
#[derive(Deserialize)]
pub struct AccessRequest {
    pub client_id: String,
    pub redirect_uri: String,
    pub code_challenge: String,
    code_challenge_method: String,
    response_type: String,
    state: Option<String>,
    resource: Option<String>,
}

/// The app behind an `AccessRequest` that is safe to show and to answer.
pub struct App {
    pub name: String,
    pub place: String,
    redirect: Url,
}

impl App {
    pub fn parse(client_id: &str, redirect_uri: &str) -> Result<Self, String> {
        let client = Client::from_id(client_id).ok_or("the client_id is unknown")?;
        let redirect = Redirect::parse(redirect_uri)
            .filter(|redirect| redirect.is_registered(&client))
            .ok_or("the app did not register this redirect_uri")?;
        let place = redirect.place();
        let name = client.name.trim();
        Ok(Self {
            name: if name.is_empty() { &place } else { name }.to_string(),
            place,
            redirect: redirect.url,
        })
    }

    /// The URL that gives the app its answer: a `code`, or an `error`.
    pub fn answer(&self, key: &str, value: &str) -> String {
        let mut url = self.redirect.clone();
        url.query_pairs_mut().append_pair(key, value);
        url.into()
    }
}

impl AccessRequest {
    pub fn app(&self, origin: &str) -> Result<App, String> {
        let mut app = App::parse(&self.client_id, &self.redirect_uri)?;
        if self.response_type != "code" {
            return Err("response_type must be code".to_string());
        }
        // A SHA-256 hash is 43 characters in base64url.
        if self.code_challenge_method != "S256" || self.code_challenge.len() != 43 {
            return Err("an S256 code_challenge is required".to_string());
        }
        if let Some(resource) = &self.resource {
            if !Metadata::is_for_mcp(resource, origin) {
                return Err("the resource is not this satchel".to_string());
            }
        }
        // Every answer names this server and repeats the app's `state`.
        app.redirect.query_pairs_mut().append_pair("iss", origin);
        if let Some(state) = &self.state {
            app.redirect.query_pairs_mut().append_pair("state", state);
        }
        Ok(app)
    }
}
