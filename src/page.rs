use crate::db::Saved;
use crate::durobj::{Usernames, RESERVED_SUBDOMAINS};
use serde_json::json;
use worker::{
    Env, Headers, Method, Request, RequestInit, Response, Result, State, Url, WebSocketPair,
};

pub const PAGE_DOMAIN: &str = "textsatchel.com";
const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self'; \
    style-src 'self' 'unsafe-inline' https://api.fontshare.com; font-src https://cdn.fontshare.com; \
    img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; \
    form-action 'self'";
const MAX_BODY_BYTES: usize = 1_024;

pub struct Page;

/// The open sockets of a user's page, in the browser and the desktop app.
pub struct Connections {
    state: State,
}

impl Connections {
    pub fn new(state: State) -> Self {
        Self { state }
    }

    pub fn accept(&self, items: &[Saved]) -> Result<Response> {
        let pair = WebSocketPair::new()?;
        self.state.accept_web_socket(&pair.server);
        pair.server.send(&json!({ "items": items }))?;
        Response::from_websocket(pair.client)
    }

    /// Sends `row` to every open page. A row the page no longer shows is removed there.
    pub fn send(&self, row: &Saved) {
        let message = if row.on_page() {
            json!({ "item": row })
        } else {
            json!({ "removed": row.id })
        };
        for socket in self.state.get_websockets() {
            let _ = socket.send(&message);
        }
    }

    /// Closes every open page's socket. Each page asks again whether it may show the items.
    pub fn close_all(&self) {
        for socket in self.state.get_websockets() {
            let _ = socket.close(Some(1000), Some("access changed"));
        }
    }
}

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

    // The page's files are the same for every user. An `/api/` request goes to the user's
    // Durable Object as a new request with only the cookie, the upgrade, and the body. No browser
    // request can reach the text door, `POST /`.
    pub async fn respond(mut req: Request, env: &Env, name: &str) -> Result<Response> {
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

        if req.method() == Method::Post || path == "/api/items" {
            let ip = req.headers().get("cf-connecting-ip")?.unwrap_or_default();
            let limit = env
                .rate_limiter("PAGE_LIMIT")?
                .limit(format!("{ip} {name}"))
                .await?;
            if !limit.success {
                return Response::error("too many requests", 429);
            }
        }

        let usernames = env.d1("USERNAMES")?;
        let Some(user_do_id) = Usernames::user_do_id(&usernames, name).await? else {
            return Response::error("No satchel here.", 404);
        };

        let origin = req.headers().get("origin")?;
        let origin_url = origin.and_then(|origin| Url::parse(&origin).ok());
        let from_page = match origin_url {
            Some(origin_url) => origin_url.host_str() == url.host_str(),
            None => false,
        };
        if (req.method() == Method::Post || path == "/api/items") && !from_page {
            return Response::error("forbidden", 403);
        }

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
            .durable_object("USER")?
            .id_from_string(&user_do_id)?
            .get_stub()?;
        let request = Request::new_with_init(&format!("https://do{path}"), &init)?;
        stub.fetch_with_request(request).await
    }
}
