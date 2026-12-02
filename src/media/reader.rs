use super::File;
use crate::agent::Agent;
use html_escape::decode_html_entities;
use lol_html::html_content::TextChunk;
use lol_html::{element, rewrite_str, text, HandlerResult, Settings};
use mime_guess::mime::{Mime, APPLICATION_OCTET_STREAM};
use serde_json::Value;
use std::cell::{OnceCell, RefCell};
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
/// The registry's Instagram endpoint needs a Facebook app token. This one does not, and it also
/// answers for reels.
const INSTAGRAM_OEMBED: &str = "https://www.instagram.com/api/v1/oembed/";
const JSON_LD: &str = "script[type='application/ld+json']";
/// A Durable Object has 128 MB, and bytes are copied a few times on the way to the model.
const MAX_BYTES: usize = 10_000_000;
const TIMEOUT_MS: u32 = 10_000;
/// A Durable Object's SQLite holds at most 2 MB in one value.
const MAX_IMAGE_BYTES: usize = 1_000_000;

#[derive(Default)]
pub struct Read {
    pub text: String,
    /// The item's name on the page: a page's title, a contact's name, or what a voice memo says.
    pub title: Option<String>,
    /// A `(mime, bytes)` image or video to embed with the text.
    pub media: Option<(String, Vec<u8>)>,
    /// A JPEG preview for the page, and its width over its height.
    pub image: Option<(Vec<u8>, f64)>,
}

pub struct Reader {
    images: Images,
    providers: OnceCell<Vec<(String, Vec<WildMatch>)>>,
    cdn: Option<String>,
}

impl Reader {
    /// `LINQ_CDN` overrides the Linq file host. The end-to-end tests point it at a fake Linq.
    pub fn from_env(env: &Env) -> Result<Self> {
        let images = Reflect::get(env, &"IMAGES".into())?;
        if images.is_undefined() {
            return Err("the IMAGES binding is missing".into());
        }
        Ok(Self {
            images: images.unchecked_into(),
            providers: OnceCell::new(),
            cdn: env.var("LINQ_CDN").ok().map(|cdn| cdn.to_string()),
        })
    }

    /// Reads `url` and joins the user's words, extracted text, and URL or filename words.
    pub async fn read(&self, url: &Url, context: Option<String>, agent: &Agent) -> Read {
        let is_file = File::parse(url.as_str()).is_some();
        let read = match self.try_read(url, is_file, agent).await {
            Ok(read) => read,
            Err(error) => {
                console_error!("read {url} failed: {error}");
                // A site that blocks Satchel, such as Instagram with a 429, can still answer oEmbed.
                if is_file {
                    Read::default()
                } else {
                    self.page(url, url, &[]).await.unwrap_or_default()
                }
            }
        };
        let name = url.as_str().rsplit('/').next().unwrap_or_default();
        let raw = if is_file { name } else { url.as_str() };
        let source = decode_uri_component(raw)
            .map(String::from)
            .unwrap_or_else(|_| raw.into());
        let mut words: Vec<&str> = context.as_deref().into_iter().collect();
        words.push(read.text.trim());
        words.extend(source.split(|c: char| !c.is_alphanumeric()));
        words.retain(|word| !word.is_empty());
        let image = match &read.media {
            Some((mime, jpeg)) if mime == "image/jpeg" && jpeg.len() <= MAX_IMAGE_BYTES => {
                match imagesize::blob_size(jpeg) {
                    Ok(size) if size.height > 0 => {
                        Some((jpeg.clone(), size.width as f64 / size.height as f64))
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        Read {
            text: words.join(" "),
            image,
            ..read
        }
    }

    async fn try_read(&self, url: &Url, is_file: bool, agent: &Agent) -> Result<Read> {
        let fetch_url = match (&self.cdn, is_file) {
            (Some(cdn), true) => url.as_str().replacen("https://cdn.linqapp.com", cdn, 1),
            _ => url.to_string(),
        };
        let (final_url, mime, bytes) = Self::get(&fetch_url).await?;
        let final_url = Url::parse(&final_url).unwrap_or_else(|_| url.clone());
        let name = final_url.path().rsplit('/').next().unwrap_or_default();
        // A Linq file's name tells its type.
        let mime = match mime.parse::<Mime>() {
            Ok(mime) if !is_file && mime != APPLICATION_OCTET_STREAM => mime,
            _ => mime_guess::from_path(name).first_or_octet_stream(),
        };
        let essence = mime.essence_str();
        let (text, media) = match (mime.type_().as_str(), mime.subtype().as_str()) {
            ("text", "html") => return self.page(url, &final_url, &bytes).await,
            ("text", sub) if sub.contains("vcard") => {
                let card = Self::vcard(&bytes);
                let mut name = None;
                for line in card.lines() {
                    let Some((key, value)) = line.split_once(':') else {
                        continue;
                    };
                    let property = key.split(';').next().unwrap_or_default();
                    if property.eq_ignore_ascii_case("FN") && !value.trim().is_empty() {
                        name = Some(value.trim().to_string());
                        break;
                    }
                }
                return Ok(Read {
                    text: card,
                    title: name,
                    ..Read::default()
                });
            }
            ("text", _) => (String::from_utf8_lossy(&bytes).into(), None),
            ("image", _) => {
                // A failed reading keeps the image, which is still embedded and found by meaning.
                let jpeg = self.jpeg(bytes).await?;
                let seen = match agent.read_media(&jpeg).await {
                    Ok(seen) => seen,
                    Err(error) => {
                        console_error!("read the image {url} failed: {error}");
                        String::new()
                    }
                };
                (seen, Some(jpeg))
            }
            ("video", "mp4" | "quicktime") => {
                // A video's text is what it shows plus what is said. A part that fails, such as a
                // video with no speech, is left out.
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
                (video_text.join("\n"), Some(video))
            }
            ("audio", _) => {
                let speech = agent.transcribe(&bytes).await?;
                return Ok(Read {
                    title: Some(speech.clone()),
                    text: speech,
                    ..Read::default()
                });
            }
            _ => (agent.read_document(name, essence, &bytes).await?, None),
        };
        Ok(Read {
            text,
            media,
            ..Read::default()
        })
    }

    /// Reads a page's meta tags, JSON-LD, oEmbed, and preview image.
    async fn page(&self, url: &Url, base: &Url, html: &[u8]) -> Result<Read> {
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
        // A page that fails to parse partway still keeps what was read before.
        if let Err(error) = rewrite_str(&String::from_utf8_lossy(html), settings) {
            console_error!("parse {url} failed: {error}");
        }

        let meta = meta.into_inner();
        let pick = |k: &str| meta.get(k).map(String::as_str);
        let oembed = self.oembed(base).await.unwrap_or_default();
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
            self.jpeg(Self::get(src.as_str()).await?.2).await
        };
        Ok(Read {
            text: Self::decode(&text),
            title: Some(page_title).filter(|title| !title.is_empty()),
            media: image.await.ok(),
            image: None,
        })
    }

    async fn oembed(&self, url: &Url) -> Result<Value> {
        if self.providers.get().is_none() {
            let raw: Vec<Value> = serde_json::from_slice(&Self::get(OEMBED_REGISTRY).await?.2)?;
            let instagram = (
                INSTAGRAM_OEMBED.to_string(),
                vec![
                    WildMatch::new("https://www.instagram.com/*"),
                    WildMatch::new("https://instagram.com/*"),
                ],
            );
            let registry = raw
                .iter()
                .flat_map(|p| p["endpoints"].as_array().into_iter().flatten())
                .filter_map(|e| {
                    let api = e["url"].as_str()?.replace("{format}", "json");
                    let schemes = e["schemes"].as_array()?.iter().filter_map(Value::as_str);
                    Some((api, schemes.map(WildMatch::new).collect()))
                });
            let endpoints = std::iter::once(instagram).chain(registry).collect();
            let _ = self.providers.set(endpoints);
        }
        let mut endpoints = self.providers.get().into_iter().flatten();
        let (api, _) = endpoints
            .find(|(_, schemes)| schemes.iter().any(|s| s.matches(url.as_str())))
            .ok_or("no oEmbed provider")?;
        let api = Url::parse_with_params(api, [("format", "json"), ("url", url.as_str())])?;
        Ok(serde_json::from_slice(&Self::get(api.as_str()).await?.2)?)
    }

    /// Converts an image to a JPEG at most 1024px wide, which the embedding model reads.
    async fn jpeg(&self, mut image: Vec<u8>) -> Result<(String, Vec<u8>)> {
        let image = Response::new_with_opt_u8_array(Some(&mut image))?.body();
        let width = JSON::parse(r#"{"width":1024}"#)?;
        let format = JSON::parse(r#"{"format":"image/jpeg"}"#)?;
        let input = self.images.input(&image.ok_or("the image is empty")?)?;
        let output = input.transform(&width).output(&format)?;
        let output: Output = JsFuture::from(output).await?.unchecked_into();
        let jpeg = JsFuture::from(output.response().array_buffer()?).await?;
        Ok(("image/jpeg".into(), Uint8Array::new(&jpeg).to_vec()))
    }

    /// Fetches `url` as SatchelBot. Returns the final URL, content type, and body.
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

    /// Appends a chunk to `buffer`, ending each text node with `\0`.
    fn collect(buffer: &RefCell<String>, chunk: &TextChunk) -> HandlerResult {
        let end = if chunk.last_in_text_node() { "\0" } else { "" };
        buffer.borrow_mut().extend([chunk.as_str(), end]);
        Ok(())
    }

    /// Appends every non-URL string in a JSON-LD block to `text`.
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

    /// Unfolds a vCard's continuation lines and drops its `PHOTO`.
    fn vcard(bytes: &[u8]) -> String {
        let text = String::from_utf8_lossy(bytes)
            .replace("\r\n", "\n")
            .replace("\n ", "");
        text.lines()
            .filter(|l| !l.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("PHOTO")))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Decodes HTML entities twice. Some sites encode them twice.
    fn decode(text: &str) -> String {
        let once = decode_html_entities(text);
        let decoded = decode_html_entities(&once);
        decoded.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}
