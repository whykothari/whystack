use super::super::own_plugin::{ID, MARKET, MOD, try_run, version};
use super::*;
use crate::utils::run_acts::{listed, run_text};

pub struct Claude;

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

    fn own_plugin(&self) -> (&'static str, &'static str) {
        ("~/.claude/plugins", "whystack@whystack-plugins\nwhystack-mod@whystack-plugins\n")
    }

    fn install_plugin(&self, ctx: &mut Ctx, bin: &str, top: &str) -> Result<(), String> {
        let markets = listed(run_text(bin, &["plugin", "marketplace", "list", "--json"]));
        if !markets.as_array().into_iter().flatten().any(|m| m["name"] == MARKET) {
            try_run(ctx, bin, &["plugin", "marketplace", "add", top]);
        }
        let have = listed(run_text(bin, &["plugin", "list", "--json"]));
        for (id, file) in [
            (ID, "plugins/whystack/.claude-plugin/plugin.json"),
            (MOD, "plugins/whystack-mod/.claude-plugin/plugin.json"),
        ] {
            let found = have.as_array().into_iter().flatten().find(|p| p["id"] == id);
            match (found, version(top, file)) {
                (None, _) => try_run(ctx, bin, &["plugin", "install", id, "--scope", "user"]),
                (Some(p), Some(v)) if p["version"] != v.as_str() => {
                    try_run(ctx, bin, &["plugin", "update", id, "--scope", "user"])
                }
                _ => {}
            }
        }
        Ok(())
    }
}
