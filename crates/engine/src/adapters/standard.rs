use crate::port::ModeWriter;

pub struct Standard;

impl ModeWriter for Standard {
    fn id(&self) -> &'static str {
        "standard"
    }
}
