use std::net::Ipv4Addr;
use std::ops::Range;

use linkify::{LinkFinder, LinkKind};
use worker::Url;

const FILE_EXTENSIONS: [&str; 7] = ["md", "py", "rs", "sh", "pl", "zip", "mov"];

pub struct Link {
    pub url: Url,
    pub suspicious: bool,
    /// A suspicious link that can still open a site and carry data to it, such as
    /// `evil.sh/?code=4521`. A plain file name, such as `notes.md`, does not.
    pub carries_data: bool,
    span: Range<usize>,
}

impl Link {
    pub fn split(text: &str) -> (String, Vec<String>) {
        let mut rest = String::new();
        let mut urls = Vec::new();
        let mut cursor = 0;
        for link in Self::find_all(text) {
            if link.suspicious {
                continue;
            }
            rest.push_str(&text[cursor..link.span.start]);
            cursor = link.span.end;
            urls.push(link.url.to_string());
        }
        rest.push_str(&text[cursor..]);
        (rest.trim().to_owned(), urls)
    }

    /// `text` without the links to `urls`.
    pub fn remove(text: &str, urls: &[String]) -> String {
        let mut rest = String::new();
        let mut cursor = 0;
        for link in Self::find_all(text) {
            if urls.contains(&link.url.to_string()) {
                rest.push_str(&text[cursor..link.span.start]);
                cursor = link.span.end;
            }
        }
        rest.push_str(&text[cursor..]);
        rest.trim().to_owned()
    }

    pub fn find_all(text: &str) -> Vec<Self> {
        let mut finder = LinkFinder::new();
        finder.kinds(&[LinkKind::Url]).url_must_have_scheme(false);
        let is_trimmed = |c: char| !c.is_ascii() && !c.is_alphanumeric();
        finder
            .links(text)
            .filter_map(|found| {
                let raw = found.as_str();
                let typed = raw.trim_matches(is_trimmed);
                let start = found.start() + raw.len() - raw.trim_start_matches(is_trimmed).len();
                let typed_url = Url::parse(typed).ok().filter(Url::has_host);
                let bare = typed_url.is_none();
                let url = typed_url.or_else(|| Url::parse(&format!("https://{typed}")).ok())?;
                let host = url.host_str().unwrap_or_default();
                let suffix = psl::suffix(host.as_bytes()).filter(|suffix| suffix.is_known());
                let file_suffix =
                    suffix.is_some_and(|suffix| FILE_EXTENSIONS.iter().any(|ext| suffix == *ext));
                let suspicious = bare && (suffix.is_none() || file_suffix);
                // `4.5/5` parses as an IP address too, but it is not written as one.
                let typed_ip = host.parse::<Ipv4Addr>().is_ok() && typed.starts_with(host);
                let has_more = url.path() != "/" || url.query().or(url.fragment()).is_some();
                let has_subdomain = file_suffix && host.matches('.').count() > 1;
                let carries_data =
                    suspicious && (file_suffix || typed_ip) && (has_more || has_subdomain);
                Some(Self {
                    url,
                    suspicious,
                    carries_data,
                    span: start..start + typed.len(),
                })
            })
            .collect()
    }
}
