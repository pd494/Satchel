mod link;
mod read;

pub use link::Link;
use mime_guess::mime;
use worker::Url;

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

    /// A Linq file URL, `https://cdn.linqapp.com/attachments/partners/<partner>/<id>/<filename>`,
    /// is a file of the kind its filename tells. Any other URL is a link.
    pub fn parse(url: &str) -> Self {
        let path = Url::parse(url)
            .map(|url| url.path().to_owned())
            .unwrap_or_default();
        let filename = path
            .strip_prefix("/attachments/partners/")
            .and_then(|path| path.rsplit_once('/'))
            .map(|(_, filename)| filename.to_ascii_lowercase())
            .unwrap_or_default();
        // iMessage shared pins also arrive as vCards (`CL.loc.vcf`).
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
}
