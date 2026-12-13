pub mod doctor;
pub mod home;
pub mod programs;

pub use doctor::{Check, Level};

use whystack_engine::Line;

pub fn texts(out: &[Line]) -> Vec<String> {
    out.iter()
        .map(|line| match line {
            Line::Say(text) | Line::Raw(text) => text.clone(),
        })
        .collect()
}
