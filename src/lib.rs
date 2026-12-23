mod agent;
mod durobj;
mod linq;
mod mcp;
mod media;
mod oauth;
mod tools;
mod usernames;

use durobj::Satchel;
use futures_util::StreamExt;
use linq::{LinqRequestOutcome, LinqWebhook};
use oauth::{Client, Metadata};
use serde::Deserialize;
use serde_json::json;
use subtle::ConstantTimeEq;
use usernames::{Usernames, RESERVED_SUBDOMAINS};
use worker::{
    event, Context, Env, Error, Headers, Method, Request, RequestInit, Response, Result, Stub, Url,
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

struct Api;

#[derive(Deserialize)]
struct StagingLink {
    key: String,
    name: String,
}

/// What follows the username in a page's host. Staging sets its own.
fn page_suffix(env: &Env) -> String {
    match env.var("PAGE_SUFFIX") {
        Ok(suffix) => suffix.to_string(),
        Err(_) => PAGE_SUFFIX.to_string(),
    }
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
            "/mcp" => Api::mcp(req, &env, name).await,
            "/oauth/register" | "/oauth/token" => Api::oauth(req, &env, name).await,
            _ if path.starts_with("/.well-known/") => Api::well_known(req, &env, name).await,
            _ if path.starts_with("/api/") => Api::page_api(req, &env, name).await,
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
        let mut response = Self::post(&stub, "https://do/", headers, message.text).await?;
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

    async fn page_api(mut req: Request, env: &Env, name: &str) -> Result<Response> {
        let url = req.url()?;

        if req.method() == Method::Post || url.path() == "/api/items" {
            if Self::too_many(env, Self::visitor(&req, name)?).await? {
                return Response::error("too many requests", 429);
            }
            let origin = req.headers().get("origin")?;
            let origin_url = origin.and_then(|origin| Url::parse(&origin).ok());
            let from_page = match origin_url {
                Some(origin_url) => origin_url.host_str() == url.host_str(),
                None => false,
            };
            if !from_page {
                return Response::error("forbidden", 403);
            }
        }

        let Some(stub) = Self::satchel(env, name).await? else {
            return Response::error("No satchel here.", 404);
        };

        let headers = Headers::new();
        if let Some(cookie) = req.headers().get("cookie")? {
            headers.set("cookie", &cookie)?;
        }
        if let Some(upgrade) = req.headers().get("upgrade")? {
            headers.set("upgrade", &upgrade)?;
        }
        let mut init = RequestInit::new();
        init.with_method(req.method()).with_headers(headers);
        if req.method() == Method::Post {
            let Some(body) = Self::body(&mut req, MAX_BODY_BYTES).await? else {
                return Response::error("payload too large", 413);
            };
            init.with_body(Some(body.into()));
        }

        let request = Request::new_with_init(url.as_str(), &init)?;
        stub.fetch_with_request(request).await
    }

    // --- Connected apps --------------------------------------------------------------------------

    /// The documents that tell an app how to ask the user for access. Any other path is a 404,
    /// not the page: apps look for several documents here and stop at one that is not JSON.
    async fn well_known(req: Request, env: &Env, name: &str) -> Result<Response> {
        let origin = req.url()?.origin().ascii_serialization();
        let document = match req.path().as_str() {
            "/.well-known/oauth-protected-resource"
            | "/.well-known/oauth-protected-resource/mcp" => Metadata::resource(&origin),
            "/.well-known/oauth-authorization-server" => Metadata::server(&origin),
            _ => return Response::error("not found", 404),
        };
        if req.method() != Method::Get || Usernames::user_do_id(env, name).await?.is_none() {
            return Response::error("not found", 404);
        }
        Response::from_json(&document)
    }

    async fn oauth(mut req: Request, env: &Env, name: &str) -> Result<Response> {
        if req.method() != Method::Post {
            return Response::error("method not allowed", 405);
        }
        if Self::too_many(env, Self::visitor(&req, name)?).await? {
            return Response::error("too many requests", 429);
        }
        let Some(stub) = Self::satchel(env, name).await? else {
            return Response::error("No satchel here.", 404);
        };
        let Some(body) = Self::body(&mut req, MAX_BODY_BYTES).await? else {
            return Response::error("payload too large", 413);
        };
        if req.path() == "/oauth/register" {
            return Ok(match Client::register(&body) {
                Ok(client) => Response::from_json(&client)?.with_status(201),
                Err(error) => {
                    let error =
                        json!({ "error": "invalid_client_metadata", "error_description": error });
                    Response::from_json(&error)?.with_status(400)
                }
            });
        }
        Self::post(&stub, req.url()?.as_str(), Headers::new(), body).await
    }

    async fn mcp(mut req: Request, env: &Env, name: &str) -> Result<Response> {
        // Many users of one app share its IP addresses, so each token has its own limit.
        let authorization = req.headers().get("authorization")?;
        let limit_key = match &authorization {
            Some(token) => format!("app {}", Satchel::hash(token)),
            None => Self::visitor(&req, name)?,
        };
        if Self::too_many(env, limit_key).await? {
            return Response::error("too many requests", 429);
        }
        let Some(stub) = Self::satchel(env, name).await? else {
            return Response::error("No satchel here.", 404);
        };

        let origin = req.url()?.origin().ascii_serialization();
        let Some(authorization) = authorization else {
            return Self::ask_to_connect(&origin);
        };
        if req.method() != Method::Post {
            let mut response = Response::error("method not allowed", 405)?;
            response.headers_mut().set("allow", "POST")?;
            return Ok(response);
        }
        let headers = Headers::new();
        headers.set("authorization", &authorization)?;
        for header in mcp::HEADERS {
            if let Some(value) = req.headers().get(header)? {
                headers.set(header, &value)?;
            }
        }
        let Some(body) = Self::body(&mut req, MAX_MCP_BYTES).await? else {
            return Response::error("payload too large", 413);
        };
        let response = Self::post(&stub, req.url()?.as_str(), headers, body).await?;
        if response.status_code() == 401 {
            return Self::ask_to_connect(&origin);
        }
        Ok(response)
    }

    fn ask_to_connect(origin: &str) -> Result<Response> {
        let mut response = Response::error("connect this app first", 401)?;
        let challenge = Metadata::challenge(origin);
        response.headers_mut().set("www-authenticate", &challenge)?;
        Ok(response)
    }

    // --- Staging ---------------------------------------------------------------------------------

    /// Opens the satchel of the username in the link, and makes it if it is new. Production has no
    /// `STAGING_KEY`, so this is a 404 there.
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
        let stub = env
            .durable_object(Satchel::BINDING)?
            .get_by_name(&format!("staging {name}"))?;
        let url = "https://do/staging/sign-in";
        let mut response = Self::post(&stub, url, Headers::new(), name).await?;
        if response.status_code() != 200 {
            return Ok(response);
        }
        Response::redirect(Url::parse(&response.text().await?)?)
    }

    // --- Requests --------------------------------------------------------------------------------

    /// The Durable Object of the user with this username.
    async fn satchel(env: &Env, name: &str) -> Result<Option<Stub>> {
        let Some(user_do_id) = Usernames::user_do_id(env, name).await? else {
            return Ok(None);
        };
        let namespace = env.durable_object(Satchel::BINDING)?;
        Ok(Some(namespace.id_from_string(&user_do_id)?.get_stub()?))
    }

    async fn post(stub: &Stub, url: &str, headers: Headers, body: String) -> Result<Response> {
        let mut init = RequestInit::new();
        init.with_method(Method::Post)
            .with_headers(headers)
            .with_body(Some(body.into()));
        let request = Request::new_with_init(url, &init)?;
        stub.fetch_with_request(request).await
    }

    fn visitor(req: &Request, name: &str) -> Result<String> {
        let ip = req.headers().get("cf-connecting-ip")?.unwrap_or_default();
        Ok(format!("{ip} {name}"))
    }

    async fn too_many(env: &Env, key: String) -> Result<bool> {
        Ok(!env.rate_limiter("PAGE_LIMIT")?.limit(key).await?.success)
    }

    /// The request body, or `None` when it is over `max` bytes. It stops reading there.
    async fn body(req: &mut Request, max: usize) -> Result<Option<String>> {
        let Ok(mut stream) = req.stream() else {
            return Ok(Some(String::new()));
        };
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.next().await {
            bytes.extend(chunk?);
            if bytes.len() > max {
                return Ok(None);
            }
        }
        Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
    }
}
