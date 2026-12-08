use super::super::own_plugin::{ID, MARKET, MOD, try_run, version};
use super::*;
use crate::utils::run_acts::run_text;

pub struct Claude;

fn listed(text: String) -> Value {
    serde_json::from_str(&text).unwrap_or(json!([]))
}

impl DeviceAdapter for Claude {
    fn id(&self) -> &'static str {
        "claude"
    }

    fn settings(&self, home: &Path) -> PathBuf {
        whystack_providers::agents::adapters::claude::claude_settings(home)
    }

    fn owned_keys(&self) -> &'static [&'static [&'static str]] {
        &[&["skillOverrides"]]
    }

    fn union_keys(&self) -> &'static [&'static [&'static str]] {
        &[&["autoMode", "soft_deny"]]
    }

    fn install_plugin(&self, ctx: &mut Ctx, top: &str) -> Result<(), String> {
        let markets = listed(run_text("claude", &["plugin", "marketplace", "list", "--json"]));
        if !markets.as_array().into_iter().flatten().any(|m| m["name"] == MARKET) {
            try_run(ctx, "claude", &["plugin", "marketplace", "add", top]);
        }
        let have = listed(run_text("claude", &["plugin", "list", "--json"]));
        for (id, file) in [
            (ID, "plugins/whystack/.claude-plugin/plugin.json"),
            (MOD, "plugins/whystack-mod/.claude-plugin/plugin.json"),
        ] {
            let found = have.as_array().into_iter().flatten().find(|p| p["id"] == id);
            match (found, version(top, file)) {
                (None, _) => try_run(ctx, "claude", &["plugin", "install", id, "--scope", "user"]),
                (Some(p), Some(v)) if p["version"] != v.as_str() => {
                    try_run(ctx, "claude", &["plugin", "update", id, "--scope", "user"])
                }
                _ => {}
            }
        }
        Ok(())
    }
}
