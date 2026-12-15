#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::{Url, WebviewUrl, WebviewWindowBuilder};

const USAGE: &str = "Usage: satchel <username or page link>";
const NOT_A_PAGE: &str = "Give a page link, like https://you.textsatchel.com";

fn main() {
    let page = match std::env::args().nth(1).map(|arg| page_url(&arg)) {
        Some(Ok(page)) => page,
        error => {
            if let Some(Err(error)) = error {
                eprintln!("{error}");
            }
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    let origin = page.origin();
    tauri::Builder::default()
        .setup(move |app| {
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(page))
                .title("Satchel")
                .inner_size(1280., 800.)
                .min_inner_size(700., 480.)
                // The window shows one page. Any other site would get the page's window.
                .on_navigation(move |url| url.origin() == origin)
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("run Satchel");
}

/// A username, or a link to a page: `https://<name>.textsatchel.com`, or
/// `http://<name>.localhost` for `wrangler dev`. A sign-in link keeps its `?token=`.
fn page_url(arg: &str) -> Result<Url, &'static str> {
    let link = match arg.contains("://") {
        true => arg.to_string(),
        false => format!("https://{arg}.textsatchel.com/"),
    };
    let url = Url::parse(&link).map_err(|_| NOT_A_PAGE)?;
    let host = url.host_str().unwrap_or_default();
    let name = match url.scheme() {
        "https" => host.strip_suffix(".textsatchel.com"),
        "http" => host.strip_suffix(".localhost"),
        _ => None,
    };
    match name {
        Some(name) if !name.is_empty() && !name.contains('.') => Ok(url),
        _ => Err(NOT_A_PAGE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_satchel_pages() {
        let page = page_url("alice").unwrap();
        assert_eq!(page.as_str(), "https://alice.textsatchel.com/");
        let link = "https://alice.textsatchel.com/?token=abc";
        assert_eq!(page_url(link).unwrap().as_str(), link);
        assert!(page_url("http://alice.localhost:8787/").is_ok());
        for other in [
            "https://example.com/",
            "https://textsatchel.com/",
            "https://a.b.textsatchel.com/",
            "http://alice.textsatchel.com/",
            "https://alice.localhost/",
            "file:///etc/passwd",
        ] {
            assert_eq!(page_url(other), Err(NOT_A_PAGE), "{other}");
        }
    }
}
