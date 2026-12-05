mod agent;
mod db;
mod durobj;
mod linq;
mod media;
mod tools;
mod usernames;

use durobj::Satchel;
use linq::{LinqRequestOutcome, LinqWebhook};
use usernames::{Usernames, RESERVED_SUBDOMAINS};
use worker::{event, Context, Env, Headers, Method, Request, RequestInit, Response, Result, Url};

const PAGE_DOMAIN: &str = "textsatchel.com";
const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self'; \
    style-src 'self' 'unsafe-inline' https://api.fontshare.com; font-src https://cdn.fontshare.com; \
    img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; \
    form-action 'self'";
const MAX_BODY_BYTES: usize = 1_024;

struct Api;

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let url = req.url()?;
    let host = url.host_str().unwrap_or_default();
    let subdomain = match host.strip_suffix(PAGE_DOMAIN) {
        Some(subdomain) => Some(subdomain),
        None => host.strip_suffix("localhost"),
    };
    let name = subdomain.and_then(|subdomain| subdomain.strip_suffix('.'));
    if let Some(name) = name {
        if !RESERVED_SUBDOMAINS.contains(&name) {
            return Api::page(req, &env, name).await;
        }
    }

    match (req.method(), req.path().as_str()) {
        (Method::Get, "/") => Response::ok("hello world"),
        (Method::Post, "/webhook") => Api::webhook(req, &env).await,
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
        Satchel::send(env, &message).await?;
        Response::ok("ok")
    }

    // The page's files are the same for every user. An `/api/` request goes to the user's
    // Durable Object as a new request with only the cookie and the body. No browser request can
    // reach the text door, `POST /`.
    async fn page(mut req: Request, env: &Env, name: &str) -> Result<Response> {
        let url = req.url()?;
        let path = url.path().to_string();
        if !path.starts_with("/api/") {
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
            return Ok(file.with_headers(headers));
        }

        let Some(user_do_id) = Usernames::user_do_id(env, name).await? else {
            return Response::error("No satchel here.", 404);
        };

        let headers = Headers::new();
        if let Some(cookie) = req.headers().get("cookie")? {
            headers.set("cookie", &cookie)?;
        }
        let mut init = RequestInit::new();
        init.with_method(req.method()).with_headers(headers);
        if req.method() == Method::Post {
            let origin = req.headers().get("origin")?;
            let origin_url = origin.and_then(|origin| Url::parse(&origin).ok());
            let from_page = match origin_url {
                Some(origin_url) => origin_url.host_str() == url.host_str(),
                None => false,
            };
            if !from_page {
                return Response::error("forbidden", 403);
            }
            let length = req.headers().get("content-length")?;
            let small = match length.and_then(|length| length.parse::<usize>().ok()) {
                Some(length) => length <= MAX_BODY_BYTES,
                None => false,
            };
            if !small {
                return Response::error("payload too large", 413);
            }
            init.with_body(Some(req.text().await?.into()));
        }

        let stub = env
            .durable_object(Satchel::BINDING)?
            .id_from_string(&user_do_id)?
            .get_stub()?;
        let request = Request::new_with_init(&format!("https://do{path}"), &init)?;
        stub.fetch_with_request(request).await
    }
}
