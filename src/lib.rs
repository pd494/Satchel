mod agent;
mod durobj;
mod linq;
mod media;
mod tools;
mod usernames;

use durobj::Satchel;
use futures_util::TryStreamExt;
use linq::{LinqRequestOutcome, LinqWebhook};
use usernames::{Usernames, RESERVED_SUBDOMAINS};
use worker::{
    event, ByteStream, Context, Env, Error, Headers, Method, Request, RequestInit, Response,
    Result, Url,
};

const PAGE_DOMAIN: &str = "textsatchel.com";
const EVENT_ID_HEADER: &str = "x-event-id";
const SPACE_ID_HEADER: &str = "x-space-id";
const SWIPED_ON_HEADER: &str = "x-swiped-on";
const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self'; \
    style-src 'self' 'unsafe-inline' https://api.fontshare.com; font-src https://cdn.fontshare.com; \
    img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; \
    form-action 'self'";
const MAX_BODY_BYTES: usize = 1_024;

/// Reads a body of at most `max` bytes. `None` means it is larger. A `content-length` header can
/// be missing or wrong, so this counts the bytes that arrive.
async fn read_up_to(mut body: ByteStream, max: usize) -> Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    while let Some(chunk) = body.try_next().await? {
        if bytes.len() + chunk.len() > max {
            return Ok(None);
        }
        bytes.extend(chunk);
    }
    Ok(Some(bytes))
}

struct Api;

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let url = req.url()?;
    let host = url.host_str().unwrap_or_default();
    let name = host
        .strip_suffix(PAGE_DOMAIN)
        .or_else(|| host.strip_suffix("localhost"))
        .and_then(|subdomain| subdomain.strip_suffix('.'))
        .filter(|name| !RESERVED_SUBDOMAINS.contains(name));
    if let Some(name) = name {
        if req.path().starts_with("/api/") {
            return Api::page_api(req, &env, name).await;
        }
        return Api::page_files(req, &env).await;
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

    async fn page_api(mut req: Request, env: &Env, name: &str) -> Result<Response> {
        let url = req.url()?;
        let path = url.path().to_string();

        let ip = req.headers().get("cf-connecting-ip")?.unwrap_or_default();
        // One page load reads up to 200 images, so reads have their own, higher limit.
        let reads = env
            .rate_limiter("PAGE_READ_LIMIT")?
            .limit(ip.clone())
            .await?;
        if !reads.success {
            return Response::error("too many requests", 429);
        }
        if req.method() == Method::Post || path == "/api/items" {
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
            if !from_page {
                return Response::error("forbidden", 403);
            }
        }

        let Some(user_do_id) = Usernames::user_do_id(env, name).await? else {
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
