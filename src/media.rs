mod link;

pub use link::Link;

use crate::agent::Agent;
use html_escape::decode_html_entities;
use lol_html::html_content::TextChunk;
use lol_html::{element, rewrite_str, text, HandlerResult, Settings};
use mime_guess::mime::{self, Mime, APPLICATION_OCTET_STREAM};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use wildmatch::WildMatch;
use worker::js_sys::{decode_uri_component, Promise, Reflect, Uint8Array, JSON};
use worker::wasm_bindgen_futures::JsFuture;
use worker::web_sys::{AbortSignal, Headers, ReadableStream, RequestInit, Response};
use worker::{console_error, Env, Result, Url};

#[wasm_bindgen]
extern "C" {
    /// The global `fetch`. A `worker::Response` hides the URL after redirects.
    #[wasm_bindgen(js_name = fetch, catch)]
    fn global_fetch(url: &str, init: &RequestInit) -> std::result::Result<Promise, JsValue>;

    type Images;
    #[wasm_bindgen(method, catch)]
    fn input(this: &Images, image: &ReadableStream) -> std::result::Result<Transform, JsValue>;
    type Transform;
    #[wasm_bindgen(method)]
    fn transform(this: &Transform, options: &JsValue) -> Transform;
    #[wasm_bindgen(method, catch)]
    fn output(this: &Transform, options: &JsValue) -> std::result::Result<Promise, JsValue>;
    type Output;
    #[wasm_bindgen(method)]
    fn response(this: &Output) -> Response;
}

const USER_AGENT: &str = "Mozilla/5.0 (compatible; SatchelBot/0.1; +https://textsatchel.com)";
const OEMBED_REGISTRY: &str = "https://oembed.com/providers.json";
const INSTAGRAM_OEMBED: &str = "https://www.instagram.com/api/v1/oembed/";
const JSON_LD: &str = "script[type='application/ld+json']";
const MAX_BYTES: usize = 10_000_000;
const TIMEOUT_MS: u32 = 10_000;

pub enum Kind {
    Link,
    Note,
    Image,
    Video,
    Voice,
    Contact,
    Location,
    Document,
}

pub struct Media {
    pub kind: Kind,
    pub content: String,
    pub text: String,
    pub title: Option<String>,
    pub image_or_video: Option<(String, Vec<u8>)>,
}

impl Media {
    pub fn note(text: &str) -> Self {
        Self {
            kind: Kind::Note,
            content: text.to_owned(),
            text: text.to_owned(),
            title: None,
            image_or_video: None,
        }
    }

    pub fn parse(url: &str) -> Self {
        let path = Url::parse(url)
            .map(|url| url.path().to_owned())
            .unwrap_or_default();
        let filename = path
            .strip_prefix("/attachments/partners/")
            .and_then(|path| path.rsplit_once('/'))
            .map(|(_, filename)| filename.to_ascii_lowercase())
            .unwrap_or_default();
        let kind = if filename.ends_with(".loc.vcf") {
            Kind::Location
        } else {
            match mime_guess::from_path(&filename).first() {
                Some(file_type) => match file_type.type_() {
                    mime::IMAGE => Kind::Image,
                    mime::VIDEO => Kind::Video,
                    mime::AUDIO => Kind::Voice,
                    mime::TEXT if file_type.subtype().as_str().contains("vcard") => Kind::Contact,
                    mime::APPLICATION | mime::TEXT => Kind::Document,
                    _ => Kind::Link,
                },
                None => Kind::Link,
            }
        };
        Self {
            kind,
            content: url.to_owned(),
            text: String::new(),
            title: None,
            image_or_video: None,
        }
    }

    pub fn is_file(&self) -> bool {
        !matches!(self.kind, Kind::Link | Kind::Note)
    }

    pub fn get_type(&self) -> &'static str {
        match self.kind {
            Kind::Link => "link",
            Kind::Note => "note",
            Kind::Image => "image",
            Kind::Video => "video",
            Kind::Voice => "voice",
            Kind::Contact => "contact",
            Kind::Location => "location",
            Kind::Document => "file",
        }
    }
    pub async fn read(url: &Url, context: Option<&str>, env: &Env, agent: &Agent) -> Self {
        let mut media = Self::parse(url.as_str());
        if let Err(error) = media.fetch(url, env, agent).await {
            console_error!("read {url} failed: {error}");
            if !media.is_file() {
                if let Err(error) = media.page(url, url, &[], env).await {
                    console_error!("read {url} from oEmbed failed: {error}");
                }
            }
        }
        let name = url.as_str().rsplit('/').next().unwrap_or_default();
        let raw = if media.is_file() { name } else { url.as_str() };
        let source = decode_uri_component(raw)
            .map(String::from)
            .unwrap_or_else(|_| raw.into());
        let mut words: Vec<&str> = context.into_iter().collect();
        words.push(media.text.trim());
        words.extend(source.split(|c: char| !c.is_alphanumeric()));
        words.retain(|word| !word.is_empty());
        media.text = words.join(" ");
        media
    }

    async fn fetch(&mut self, url: &Url, env: &Env, agent: &Agent) -> Result<()> {
        let is_file = self.is_file();
        let (final_url, mime, bytes) = Self::get(url.as_str()).await?;
        let final_url = Url::parse(&final_url).unwrap_or_else(|_| url.clone());
        let name = final_url.path().rsplit('/').next().unwrap_or_default();
        let mime = match mime.parse::<Mime>() {
            Ok(mime) if !is_file && mime != APPLICATION_OCTET_STREAM => mime,
            _ => mime_guess::from_path(name).first_or_octet_stream(),
        };
        let essence = mime.essence_str();
        match (mime.type_().as_str(), mime.subtype().as_str()) {
            ("text", "html") => return self.page(url, &final_url, &bytes, env).await,
            ("text", sub) if sub.contains("vcard") => {
                self.text = Self::vcard(&bytes);
                for line in self.text.lines() {
                    let Some((key, value)) = line.split_once(':') else {
                        continue;
                    };
                    let property = key.split(';').next().unwrap_or_default();
                    if property.eq_ignore_ascii_case("FN") && !value.trim().is_empty() {
                        self.title = Some(value.trim().to_string());
                        break;
                    }
                }
            }
            ("text", _) => self.text = String::from_utf8_lossy(&bytes).into(),
            ("image", _) => {
                let jpeg = Self::jpeg(env, bytes).await?;
                match agent.read_media(&jpeg).await {
                    Ok(seen) => self.text = seen,
                    Err(error) => console_error!("read the image {url} failed: {error}"),
                }
                self.image_or_video = Some(jpeg);
            }
            ("video", "mp4" | "quicktime") => {
                let video = (essence.to_string(), bytes);
                let mut video_text = Vec::new();
                match agent.read_media(&video).await {
                    Ok(seen) => video_text.push(seen),
                    Err(error) => console_error!("read the video {url} failed: {error}"),
                }
                match agent.transcribe(&video.1).await {
                    Ok(speech) => video_text.push(speech),
                    Err(error) => console_error!("transcribe {url} failed: {error}"),
                }
                self.text = video_text.join("\n");
                self.image_or_video = Some(video);
            }
            ("audio", _) => {
                let speech = agent.transcribe(&bytes).await?;
                self.title = Some(speech.clone());
                self.text = speech;
            }
            _ => self.text = agent.read_document(name, essence, &bytes).await?,
        }
        Ok(())
    }

    async fn page(&mut self, url: &Url, base: &Url, html: &[u8], env: &Env) -> Result<()> {
        let meta = RefCell::new(HashMap::new());
        let (title, json_ld) = (RefCell::default(), RefCell::default());
        let settings = Settings::new()
            .append_element_content_handler(element!("meta[content]", |el| {
                let key = el.get_attribute("property").or(el.get_attribute("name"));
                let value = el.get_attribute("content").filter(|v| !v.trim().is_empty());
                if let (Some(k), Some(v)) = (key, value) {
                    meta.borrow_mut().entry(k).or_insert(v);
                }
                Ok(())
            }))
            .append_element_content_handler(text!("title", |c| Self::collect(&title, c)))
            .append_element_content_handler(text!(JSON_LD, |c| Self::collect(&json_ld, c)));
        if let Err(error) = rewrite_str(&String::from_utf8_lossy(html), settings) {
            console_error!("parse {url} failed: {error}");
        }

        let meta = meta.into_inner();
        let pick = |k: &str| meta.get(k).map(String::as_str);
        let oembed = Self::oembed(base).await.unwrap_or_default();
        let field = |k: &str| oembed[k].as_str();
        let title = title.into_inner();
        let fallback = title.split('\0').next().unwrap_or_default();
        let page_title = Self::decode(pick("og:title").or(field("title")).unwrap_or(fallback));
        let mut text = vec![page_title.as_str()];
        text.extend(pick("og:description").or(pick("description")));
        text.extend(field("author_name"));
        let html = field("html").unwrap_or_default();
        text.extend(html.split(['<', '>']).step_by(2));
        let mut text = text.join(" ");
        for block in json_ld.into_inner().split('\0') {
            Self::strings(&serde_json::from_str(block).unwrap_or_default(), &mut text);
        }
        let src = pick("og:image").or(field("thumbnail_url"));
        let image = async {
            let src = base.join(&Self::decode(src.ok_or("no image")?))?;
            Self::jpeg(env, Self::get(src.as_str()).await?.2).await
        };
        self.text = Self::decode(&text);
        self.title = Some(page_title).filter(|title| !title.is_empty());
        self.image_or_video = image.await.ok();
        Ok(())
    }

    fn collect(buffer: &RefCell<String>, chunk: &TextChunk) -> HandlerResult {
        let end = if chunk.last_in_text_node() { "\0" } else { "" };
        buffer.borrow_mut().extend([chunk.as_str(), end]);
        Ok(())
    }

    fn strings(json: &Value, text: &mut String) {
        match json {
            Value::String(value) if !value.starts_with("http") && !value.starts_with('/') => {
                text.extend([" ", value]);
            }
            Value::Array(items) => items.iter().for_each(|item| Self::strings(item, text)),
            Value::Object(fields) => fields.values().for_each(|value| Self::strings(value, text)),
            _ => {}
        }
    }

    fn vcard(bytes: &[u8]) -> String {
        let text = String::from_utf8_lossy(bytes)
            .replace("\r\n", "\n")
            .replace("\n ", "");
        text.lines()
            .filter(|l| !l.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("PHOTO")))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn decode(text: &str) -> String {
        let once = decode_html_entities(text);
        let decoded = decode_html_entities(&once);
        decoded.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    async fn oembed(url: &Url) -> Result<Value> {
        let instagram = ["https://www.instagram.com/*", "https://instagram.com/*"];
        let mut api = None;
        if instagram
            .iter()
            .any(|scheme| WildMatch::new(scheme).matches(url.as_str()))
        {
            api = Some(INSTAGRAM_OEMBED.to_string());
        } else {
            let registry: Vec<Value> =
                serde_json::from_slice(&Self::get(OEMBED_REGISTRY).await?.2)?;
            let endpoints = registry
                .iter()
                .flat_map(|provider| provider["endpoints"].as_array().into_iter().flatten());
            for endpoint in endpoints {
                let mut schemes = endpoint["schemes"].as_array().into_iter().flatten();
                if schemes.any(|scheme| {
                    WildMatch::new(scheme.as_str().unwrap_or_default()).matches(url.as_str())
                }) {
                    api = endpoint["url"]
                        .as_str()
                        .map(|api| api.replace("{format}", "json"));
                    break;
                }
            }
        }
        let api = api.ok_or("no oEmbed provider")?;
        let api = Url::parse_with_params(&api, [("format", "json"), ("url", url.as_str())])?;
        Ok(serde_json::from_slice(&Self::get(api.as_str()).await?.2)?)
    }

    async fn jpeg(env: &Env, mut image: Vec<u8>) -> Result<(String, Vec<u8>)> {
        let images: Images = Reflect::get(env, &"IMAGES".into())?.unchecked_into();
        let image = Response::new_with_opt_u8_array(Some(&mut image))?.body();
        let width = JSON::parse(r#"{"width":1024}"#)?;
        let format = JSON::parse(r#"{"format":"image/jpeg"}"#)?;
        let input = images.input(&image.ok_or("the image is empty")?)?;
        let output = input.transform(&width).output(&format)?;
        let output: Output = JsFuture::from(output).await?.unchecked_into();
        let jpeg = JsFuture::from(output.response().array_buffer()?).await?;
        Ok(("image/jpeg".into(), Uint8Array::new(&jpeg).to_vec()))
    }

    async fn get(url: &str) -> Result<(String, String, Vec<u8>)> {
        let headers = Headers::new()?;
        headers.set("User-Agent", USER_AGENT)?;
        let init = RequestInit::new();
        init.set_headers(&headers);
        init.set_signal(Some(&AbortSignal::timeout_with_u32(TIMEOUT_MS)));
        let response: Response = JsFuture::from(global_fetch(url, &init)?)
            .await?
            .unchecked_into();
        let headers = response.headers();
        let length = headers.get("content-length")?;
        let length = length.and_then(|n| n.parse::<usize>().ok());
        if !response.ok() || length > Some(MAX_BYTES) {
            return Err(format!("{url} returned {} ({length:?} bytes)", response.status()).into());
        }
        let mime = headers.get("content-type")?.unwrap_or_default();
        let bytes = Uint8Array::new(&JsFuture::from(response.array_buffer()?).await?);
        if bytes.length() as usize > MAX_BYTES {
            return Err(format!("{url} is over {MAX_BYTES} bytes").into());
        }
        Ok((response.url(), mime, bytes.to_vec()))
    }
}
