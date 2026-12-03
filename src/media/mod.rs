mod file;
mod link;
mod note;
mod reader;

pub use file::{File, Kind};
pub use link::Link;
pub use note::Note;
pub use reader::{Read, Reader};
use serde_json::{json, Value};

pub trait Media {
    fn get_type(&self) -> &'static str;

    fn content(&self) -> String;

    fn data(&self) -> Value {
        json!({})
    }
}
