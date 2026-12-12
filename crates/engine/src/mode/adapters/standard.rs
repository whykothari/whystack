use crate::mode::adapters::ModeAdapter;

pub struct Standard;

impl ModeAdapter for Standard {
    fn id(&self) -> &'static str {
        "standard"
    }
}
