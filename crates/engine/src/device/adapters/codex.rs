use super::super::own_plugin::{ID, MARKET, try_run, version};
use super::*;
use crate::utils::run_acts::run_text;

const CLAUDE_OFFICIAL: (&str, &str) = ("claude-plugins-official", "anthropics/claude-plugins-official");

pub struct Codex;

impl DeviceAdapter for Codex {
    fn id(&self) -> &'static str {
        "codex"
    }

    fn settings(&self, home: &Path) -> PathBuf {
        whystack_providers::agents::adapters::codex::codex_config(home)
    }

    fn own_plugin(&self) -> (&'static str, &'static str) {
        (
            "~/.codex/plugins",
            "whystack@whystack-plugins\nthe marketplace claude-plugins-official\nin config.toml, whystack.default_tools_approval_mode = \"writes\"\n",
        )
    }

    fn install_plugin(&self, ctx: &mut Ctx, bin: &str, top: &str) -> Result<(), String> {
        let listed = run_text(bin, &["plugin", "marketplace", "list"]);
        let has = |name: &str| listed.lines().any(|l| l.split_whitespace().next() == Some(name));
        if !has(MARKET) {
            try_run(ctx, bin, &["plugin", "marketplace", "add", top]);
        }
        if !has(CLAUDE_OFFICIAL.0) {
            try_run(ctx, bin, &["plugin", "marketplace", "add", CLAUDE_OFFICIAL.1]);
        }
        let file = self.settings(&ctx.env.home);
        let cache = ctx.env.home.join(".codex/plugins/cache").join(MARKET).join("whystack");
        let stale = version(top, "plugins/whystack/plugin.json").is_some_and(|v| !cache.join(v).is_dir());
        if ctx.read_json(&file)?.unwrap_or(json!({}))["plugins"][ID].is_null() || stale {
            try_run(ctx, bin, &["plugin", "add", ID]);
        }
        let mut cfg = ctx.read_json(&file)?.unwrap_or(json!({}));
        let key: Vec<String> =
            ["plugins", ID, "mcp_servers", "whystack", "default_tools_approval_mode"].map(String::from).to_vec();
        json_paths::set(&mut cfg, &key, json!("writes"));
        ctx.view.keep(&file, key);
        ctx.write_json(&file, &cfg)?;
        Ok(())
    }
}
