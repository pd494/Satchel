mod agent;
mod durobj;
mod linq;
mod media;
mod oauth;
mod tools;
mod usernames;

use durobj::Satchel;
use futures_util::StreamExt;
use linq::{LinqRequestOutcome, LinqWebhook};
use serde::Deserialize;
use subtle::ConstantTimeEq;
use usernames::{Usernames, RESERVED_SUBDOMAINS};
use worker::{
    event, Context, Env, Error, Headers, Method, Request, RequestInit, Response, Result, Url,
};

const PAGE_SUFFIX: &str = ".textsatchel.com";
const EVENT_ID_HEADER: &str = "x-event-id";
const SPACE_ID_HEADER: &str = "x-space-id";
const SWIPED_ON_HEADER: &str = "x-swiped-on";
const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self'; \
    style-src 'self' 'unsafe-inline' https://api.fontshare.com; font-src https://cdn.fontshare.com; \
    img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; \
    form-action 'self'";
const MAX_BODY_BYTES: usize = 8_192;
const MAX_MCP_BYTES: usize = 65_536;
/// The headers that repeat the version, method, and tool name of an MCP request.
const MCP_HEADERS: [&str; 3] = ["mcp-protocol-version", "mcp-method", "mcp-name"];

struct Api;

#[derive(Deserialize)]
struct StagingLink {
    key: String,
    name: String,
}

/// What follows the username in a page's host. Staging sets its own.
fn page_suffix(env: &Env) -> String {
    let suffix = env.var("PAGE_SUFFIX").map(|suffix| suffix.to_string());
    suffix.unwrap_or(PAGE_SUFFIX.to_string())
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let url = req.url()?;
    let host = url.host_str().unwrap_or_default();
    let name = host
        .strip_suffix(&page_suffix(&env))
        .or_else(|| host.strip_suffix(".localhost"))
        .filter(|name| !RESERVED_SUBDOMAINS.contains(name));
    if let Some(name) = name {
        let path = req.path();
        return match path.as_str() {
            _ if path.starts_with("/.well-known/") => Api::well_known(req, &env, name).await,
            "/mcp" | "/oauth/register" | "/oauth/token" => Api::satchel_api(req, &env, name).await,
            _ if path.starts_with("/api/") => Api::satchel_api(req, &env, name).await,
            _ => Api::page_files(req, &env).await,
        };
    }

    match (req.method(), req.path().as_str()) {
        (Method::Get, "/") => Response::ok("hello world"),
        (Method::Post, "/webhook") => Api::webhook(req, &env).await,
        (Method::Get, "/staging/sign-in") => Api::staging_sign_in(req, &env).await,
        _ => Response::error("not found", 404),
    }
}

impl Api {
    async fn webhook(req: Request, env: &Env) -> Result<Response> {
        let message = match LinqWebhook::receive(req, env).await? {
            LinqRequestOutcome::Text(message) => message,
            LinqRequestOutcome::Unsupported => return Response::ok("ok"),
            LinqRequestOutcome::BadSignature => return Response::error("bad signature", 401),
            LinqRequestOutcome::TooLarge => return Response::error("payload too large", 413),
        };
        let stub = env
            .durable_object(Satchel::BINDING)?
            .get_by_name(&message.sender_id)?;

        let headers = Headers::new();
        headers.set(EVENT_ID_HEADER, &message.event_id)?;
        headers.set(SPACE_ID_HEADER, &message.space_id)?;
        if let Some(swiped_on) = &message.swiped_on {
            headers.set(SWIPED_ON_HEADER, swiped_on)?;
        }
        let request = Request::new_with_init(
            "https://do/",
            RequestInit::new()
                .with_method(Method::Post)
                .with_body(Some(message.text.as_str().into()))
                .with_headers(headers),
        )?;
        let mut response = stub.fetch_with_request(request).await?;
        match response.status_code() {
            200..=299 => Response::ok("ok"),
            status => {
                let detail = response.text().await.unwrap_or_default();
                Err(Error::RustError(format!(
                    "Satchel DO returned {status} {detail}"
                )))
            }
        }
    }

    async fn page_files(req: Request, env: &Env) -> Result<Response> {
        if req.method() != Method::Get {
            return Response::error("not found", 404);
        }
        let file = env.assets("ASSETS")?.fetch_request(req).await?;
        let headers = Headers::new();
        for (key, value) in file.headers().entries() {
            headers.set(&key, &value)?;
        }
        headers.set("content-security-policy", CONTENT_SECURITY_POLICY)?;
        headers.set("referrer-policy", "no-referrer")?;
        headers.set("x-content-type-options", "nosniff")?;
        headers.set("strict-transport-security", "max-age=31536000")?;
        Ok(file.with_headers(headers))
    }

    /// The documents that tell an app how to ask the user for access. Any other path is a 404,
    /// not the page: apps look for several documents here and stop at one that is not JSON.
    async fn well_known(req: Request, env: &Env, name: &str) -> Result<Response> {
        let origin = req.url()?.origin().ascii_serialization();
        match oauth::metadata(&req.path(), &origin).filter(|_| req.method() == Method::Get) {
            Some(document) if Usernames::user_do_id(env, name).await?.is_some() => {
                Response::from_json(&document)
            }
            _ => Response::error("not found", 404),
        }
    }

    /// Sends a request from the page, or from an app, to the user's satchel.
    async fn satchel_api(mut req: Request, env: &Env, name: &str) -> Result<Response> {
        let url = req.url()?;
        let path = url.path().to_string();
        let (mcp, from_app) = (path == "/mcp", !path.starts_with("/api/"));
        if path.starts_with("/oauth/") && req.method() != Method::Post {
            return Response::error("method not allowed", 405);
        }

        if req.method() == Method::Post || path == "/api/items" || mcp {
            let ip = req.headers().get("cf-connecting-ip")?.unwrap_or_default();
            let limit = env
                .rate_limiter("PAGE_LIMIT")?
                .limit(format!("{ip} {name}"))
                .await?;
            if !limit.success {
                return Response::error("too many requests", 429);
            }
            let origin = req.headers().get("origin")?;
            let origin_url = origin.and_then(|origin| Url::parse(&origin).ok());
            let from_page = match origin_url {
                Some(origin_url) => origin_url.host_str() == url.host_str(),
                None => false,
            };
            if !from_page && !from_app {
                return Response::error("forbidden", 403);
            }
        }

        let Some(user_do_id) = Usernames::user_do_id(env, name).await? else {
            return Response::error("No satchel here.", 404);
        };

        // An app with no token gets the answer that tells it where to start.
        if mcp && req.headers().get("authorization")?.is_none() {
            return oauth::ask_to_connect(&url.origin().ascii_serialization());
        }

        let headers = Headers::new();
        let other_headers = ["cookie", "upgrade", "authorization"];
        for header in other_headers.iter().chain(&MCP_HEADERS) {
            if let Some(value) = req.headers().get(header)? {
                headers.set(header, &value)?;
            }
        }
        let mut init = RequestInit::new();
        init.with_method(req.method()).with_headers(headers);
        if req.method() == Method::Post {
            // Stops reading the body when it is too large.
            let max = if mcp { MAX_MCP_BYTES } else { MAX_BODY_BYTES };
            let mut body = Vec::new();
            if let Ok(mut stream) = req.stream() {
                while let Some(chunk) = stream.next().await {
                    body.extend(chunk?);
                    if body.len() > max {
                        return Response::error("payload too large", 413);
                    }
                }
            }
            let body = String::from_utf8_lossy(&body);
            // Registering an app stores nothing, so it needs no Durable Object.
            if path == "/oauth/register" {
                return oauth::register(&body);
            }
            init.with_body(Some(body.as_ref().into()));
        }

        let stub = env
            .durable_object(Satchel::BINDING)?
            .id_from_string(&user_do_id)?
            .get_stub()?;
        let request = Request::new_with_init(url.as_str(), &init)?;
        stub.fetch_with_request(request).await
    }

    /// Opens the satchel of the username in the link, and makes it if it is new. Staging has no
    /// phone number to text. Production has no `STAGING_KEY`, so this is a 404 there.
    async fn staging_sign_in(req: Request, env: &Env) -> Result<Response> {
        let Ok(key) = env.secret("STAGING_KEY") else {
            return Response::error("not found", 404);
        };
        let link = req.query::<StagingLink>()?;
        if !bool::from(link.key.as_bytes().ct_eq(key.to_string().as_bytes())) {
            return Response::error("wrong key", 401);
        }
        let Some(name) = Usernames::parse(&link.name) else {
            return Response::error("bad name", 400);
        };
        let namespace = env.durable_object(Satchel::BINDING)?;
        let id = namespace.id_from_name(&format!("staging {name}"))?;
        let claimed = Usernames::username(env, &id.to_string(), Some(&name)).await?;
        if claimed.as_ref() != Some(&name) {
            return Response::error("that username is taken", 409);
        }
        let url = format!("https://do/staging/sign-in?{name}");
        let link = id.get_stub()?.fetch_with_str(&url).await?.text().await?;
        Response::redirect(Url::parse(&link)?)
    }
}
