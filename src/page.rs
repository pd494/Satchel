use crate::user::{Usernames, RESERVED_SUBDOMAINS};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use worker::{Env, Error, Headers, Method, Request, RequestInit, Response, Result, Url};

pub const PAGE_DOMAIN: &str = "textsatchel.com";
const MAX_BODY_BYTES: usize = 1_024;

pub struct Page;

impl Page {
    pub fn name(host: &str) -> Option<&str> {
        let subdomain = match host.strip_suffix(PAGE_DOMAIN) {
            Some(subdomain) => subdomain,
            None => host.strip_suffix("localhost")?,
        };
        let name = subdomain.strip_suffix('.')?;
        if RESERVED_SUBDOMAINS.contains(&name) {
            return None;
        }
        Some(name)
    }

    pub fn random_token(bytes: usize) -> Result<String> {
        let mut random = vec![0u8; bytes];
        getrandom::getrandom(&mut random).map_err(|error| Error::RustError(error.to_string()))?;
        Ok(URL_SAFE_NO_PAD.encode(random))
    }

    // An `/api/` request goes to the user's Durable Object as a new request with only the cookie
    // and the body. No browser request can reach the text door, `POST /`.
    pub async fn respond(mut req: Request, env: &Env, name: &str) -> Result<Response> {
        let url = req.url()?;
        let path = url.path().to_string();
        if !path.starts_with("/api/") {
            return Response::error("not found", 404);
        }

        let usernames = env.d1("USERNAMES")?;
        let Some(user_do_id) = Usernames::user_do_id(&usernames, name).await? else {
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
            .durable_object("USER")?
            .id_from_string(&user_do_id)?
            .get_stub()?;
        let request = Request::new_with_init(&format!("https://do{path}"), &init)?;
        stub.fetch_with_request(request).await
    }
}
