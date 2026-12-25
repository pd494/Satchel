use base64::{engine::general_purpose::URL_SAFE_NO_PAD as BASE64, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use worker::{Response, Url};

const SCOPE: &str = "satchel";
/// An app sends its client id, a redirect URI, and its `state` back in one request of at most
/// `MAX_BODY_BYTES`.
const MAX_CLAIM_BYTES: usize = 2_048;
const MAX_REDIRECT_URIS: usize = 10;
const MAX_NAME_CHARS: usize = 40;
/// Desktop apps that take the user back with their own URL scheme. A reverse-domain scheme, such
/// as `com.example.app`, also works. Never allow `javascript` or `data`: the page opens this URL.
const APP_SCHEMES: [&str; 4] = ["cursor", "vscode", "vscode-insiders", "windsurf"];

/// The documents that tell an app how to ask the user for access. RFC 9728 says which server
/// issues tokens for `/mcp`. RFC 8414 says where an app registers, asks the user, and gets tokens.
pub fn metadata(path: &str, origin: &str) -> Option<Value> {
    match path.strip_prefix("/.well-known/oauth-")? {
        "protected-resource" | "protected-resource/mcp" => Some(json!({
            "resource": format!("{origin}/mcp"),
            "resource_name": "Satchel",
            "authorization_servers": [origin],
            "scopes_supported": [SCOPE],
            "bearer_methods_supported": ["header"],
        })),
        "authorization-server" => Some(json!({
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
        })),
        _ => None,
    }
}

/// The 401 that tells an app where to start.
pub fn ask_to_connect(origin: &str) -> worker::Result<Response> {
    let metadata = format!("{origin}/.well-known/oauth-protected-resource/mcp");
    let challenge = format!("Bearer resource_metadata=\"{metadata}\", scope=\"{SCOPE}\"");
    Response::builder()
        .with_header("www-authenticate", &challenge)?
        .error("connect this app first", 401)
}

/// Whether the `resource` an app names, if it names one, is this satchel.
pub fn is_for_mcp(resource: Option<&String>, origin: &str) -> bool {
    let resource = resource.map(|resource| resource.trim_end_matches('/'));
    resource.is_none_or(|resource| resource == origin || resource == format!("{origin}/mcp"))
}

/// An app's own claim of its name and of the URLs it takes the user back to. The client id is this
/// claim as base64url JSON, so registering an app stores nothing.
#[derive(Deserialize, Serialize)]
struct Client {
    #[serde(rename = "client_name", default)]
    name: String,
    redirect_uris: Vec<String>,
}

/// Answers an app that registers itself.
pub fn register(body: &str) -> worker::Result<Response> {
    let registered = read_claim(body.as_bytes()).and_then(|client| {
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
    });
    let (status, answer) = match registered {
        Ok(client) => (201, client),
        Err(why) => (
            400,
            json!({ "error": "invalid_client_metadata", "error_description": why }),
        ),
    };
    Ok(Response::from_json(&answer)?.with_status(status))
}

/// Nothing signs a client id, so a claim read back from one gets the checks of a new claim.
fn read_claim(claim: &[u8]) -> Result<Client, String> {
    let mut client: Client = serde_json::from_slice(claim).map_err(|error| error.to_string())?;
    let allowed = |c: &char| c.is_alphanumeric() || " .-_()&+'".contains(*c);
    let name = std::mem::take(&mut client.name);
    client.name = name.chars().filter(allowed).take(MAX_NAME_CHARS).collect();
    if client.redirect_uris.is_empty() || client.redirect_uris.len() > MAX_REDIRECT_URIS {
        return Err(format!("send 1 to {MAX_REDIRECT_URIS} redirect_uris"));
    }
    let mut uris = client.redirect_uris.iter();
    if let Some(uri) = uris.find(|uri| redirect(uri).is_none()) {
        return Err(format!("{uri} is not an allowed redirect URI"));
    }
    Ok(client)
}

/// A URL an app may take the user back to: `https`, this computer, or a desktop app's own scheme.
fn redirect(uri: &str) -> Option<Url> {
    let url = Url::parse(uri).ok()?;
    let scheme = url.scheme();
    let allowed = scheme == "https" || scheme.contains('.') || APP_SCHEMES.contains(&scheme);
    let plain = url.fragment().is_none() && url.username().is_empty() && url.password().is_none();
    (plain && (allowed || on_this_computer(&url))).then_some(url)
}

fn on_this_computer(url: &Url) -> bool {
    url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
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

/// An app that is safe to show and to answer.
pub struct App {
    pub name: String,
    /// Where the user's saves would go, in words for the Allow screen.
    pub place: String,
    redirect: Url,
}

impl App {
    pub fn parse(client_id: &str, redirect_uri: &str) -> Result<Self, String> {
        let claim = BASE64.decode(client_id).ok();
        let client = claim.and_then(|claim| read_claim(&claim).ok());
        let client = client.ok_or("the client_id is unknown")?;
        let unregistered = "the app did not register this redirect_uri";
        let url = redirect(redirect_uri).ok_or(unregistered)?;
        let local = on_this_computer(&url);
        let mut registered = client.redirect_uris.iter().filter_map(|uri| redirect(uri));
        let registered = registered.any(|mut registered| {
            // An app on this computer picks a new port each time.
            if local && on_this_computer(&registered) {
                let _ = registered.set_port(url.port());
            }
            registered == url
        });
        if !registered {
            return Err(unregistered.to_string());
        }
        let place = match url.host_str() {
            _ if local => "an app on this computer".to_string(),
            Some(host) if url.scheme() == "https" => host.to_string(),
            _ => format!("the {} app on this computer", url.scheme()),
        };
        let name = client.name.trim();
        Ok(Self {
            name: if name.is_empty() { &place } else { name }.to_string(),
            place,
            redirect: url,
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
        if !is_for_mcp(self.resource.as_ref(), origin) {
            return Err("the resource is not this satchel".to_string());
        }
        // Every answer names this server and repeats the app's `state`.
        app.redirect.query_pairs_mut().append_pair("iss", origin);
        if let Some(state) = &self.state {
            app.redirect.query_pairs_mut().append_pair("state", state);
        }
        Ok(app)
    }
}
