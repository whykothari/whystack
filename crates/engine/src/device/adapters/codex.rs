use super::super::own_plugin::{ID, MARKET, try_run, version};
use super::*;
use crate::utils::run_acts::run_text;

pub struct Codex;

impl DeviceAdapter for Codex {
    fn id(&self) -> &'static str {
        "codex"
    }

    fn settings(&self, home: &Path) -> PathBuf {
        whystack_providers::agents::adapters::codex::codex_config(home)
    }

    fn owned_keys(&self) -> &'static [&'static [&'static str]] {
        &[&["features", "network_proxy", "domains"], &["desktop", "open-in-target-preferences"]]
    }

    fn install_plugin(&self, ctx: &mut Ctx, top: &str) -> Result<(), String> {
        let listed = run_text("codex", &["plugin", "marketplace", "list"]);
        if !listed.lines().any(|l| l.split_whitespace().next() == Some(MARKET)) {
            try_run(ctx, "codex", &["plugin", "marketplace", "add", top]);
        }
        let file = self.settings(&ctx.env.home);
        let cache = ctx.env.home.join(".codex/plugins/cache").join(MARKET).join("whystack");
        let stale = version(top, "plugins/whystack/plugin.json").is_some_and(|v| !cache.join(v).is_dir());
        if ctx.read_json(&file)?.unwrap_or(json!({}))["plugins"][ID].is_null() || stale {
            try_run(ctx, "codex", &["plugin", "add", ID]);
        }
        let mut cfg = ctx.read_json(&file)?.unwrap_or(json!({}));
        let key: Vec<String> = ["plugins", ID, "mcp_servers", "whystack", "default_tools_approval_mode"]
            .map(String::from)
            .to_vec();
        json_paths::set(&mut cfg, &key, json!("writes"));
        ctx.view.keep(&file, key);
        ctx.write_json(&file, &cfg)?;
        Ok(())
    }
}
