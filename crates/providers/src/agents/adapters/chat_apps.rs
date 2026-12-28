use crate::agents::app_path;
use serde_json::{Value, json};
use whystack_stack::find_stack::short;

pub struct ChatApp {
    pub id: &'static str,
    pub company: &'static str,
    pub name: &'static str,
    pub file: &'static str,
    pub site: &'static str,
}

pub const CHAT_APPS: [ChatApp; 3] = [
    ChatApp {
        id: "claude-chat",
        company: "Anthropic",
        name: "Claude",
        file: "Claude.app",
        site: "https://claude.com/download",
    },
    ChatApp {
        id: "chatgpt-chat",
        company: "OpenAI",
        name: "ChatGPT",
        file: "ChatGPT.app",
        site: "https://chatgpt.com/download",
    },
    ChatApp {
        id: "gemini-chat",
        company: "Google",
        name: "Gemini",
        file: "Gemini.app",
        site: "https://gemini.google.com",
    },
];

impl ChatApp {
    pub fn row(&self) -> Value {
        let path = app_path(&[self.file]).map(|p| p.canonicalize().unwrap_or(p));
        json!({
            "id": self.id, "company": self.company, "name": self.name, "kind": "app",
            "app": path.as_deref().map(short), "site": self.site,
            "status": if path.is_some() { "ready" } else { "missing" },
            "path": null, "version": null, "auth": null,
        })
    }
}
