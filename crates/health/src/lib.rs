pub mod cleanup;
pub mod doctor;
pub mod init;
pub mod migrate;
pub mod purge;
pub mod self_update;
pub mod version;

use whystack_engine::Line;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    Ok,
    Warn,
    Fail,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub level: Level,
    pub name: &'static str,
    pub detail: String,
}

impl Check {
    pub fn ok(name: &'static str, detail: impl Into<String>) -> Check {
        Check { level: Level::Ok, name, detail: detail.into() }
    }

    pub fn warn(name: &'static str, detail: impl Into<String>) -> Check {
        Check { level: Level::Warn, name, detail: detail.into() }
    }

    pub fn fail(name: &'static str, detail: impl Into<String>) -> Check {
        Check { level: Level::Fail, name, detail: detail.into() }
    }

    pub fn line(&self) -> String {
        let mark = match self.level {
            Level::Ok => "ok  ",
            Level::Warn => "warn",
            Level::Fail => "FAIL",
        };
        format!("{mark} {}: {}", self.name, self.detail)
    }
}

pub fn texts(out: &[Line]) -> Vec<String> {
    out.iter()
        .map(|line| match line {
            Line::Say(text) | Line::Raw(text) => text.clone(),
        })
        .collect()
}
