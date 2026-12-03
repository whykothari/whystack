use super::plugins::{act, run_text};
use super::*;

pub const MARKET: &str = "whystack-plugins";
pub const ID: &str = "whystack@whystack-plugins";
pub const MOD: &str = "whystack-mod@whystack-plugins";
const REPO: &str = "whykothari/whystack";

fn clone_top(ctx: &Ctx) -> Option<String> {
    let top = ctx.env.repo().parent()?;
    let file = top.join(".claude-plugin/marketplace.json");
    let name = crate::stack::rules::read_json(&file).ok()?["name"].clone();
    (name == MARKET).then(|| top.display().to_string())
}

fn source<'a>(local: &'a Option<String>, sparse: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["plugin", "marketplace", "add"];
    match local {
        Some(top) => args.push(top),
        None => args.extend([REPO].iter().chain(sparse)),
    }
    args
}

pub fn install(ctx: &mut Ctx) -> Result<(), String> {
    let local = clone_top(ctx);
    if runner::find("claude").is_some() {
        let markets: Value = serde_json::from_str(&run_text(
            "claude",
            &["plugin", "marketplace", "list", "--json"],
        ))
        .unwrap_or(json!([]));
        if !markets
            .as_array()
            .into_iter()
            .flatten()
            .any(|m| m["name"] == MARKET)
        {
            act(
                ctx,
                "claude",
                &source(&local, &["--sparse", ".claude-plugin", "app/plugin"]),
            );
        }
        let have: Value = serde_json::from_str(&run_text("claude", &["plugin", "list", "--json"]))
            .unwrap_or(json!([]));
        for id in [ID, MOD] {
            if !have.as_array().into_iter().flatten().any(|p| p["id"] == id) {
                act(ctx, "claude", &["plugin", "install", id, "--scope", "user"]);
            }
        }
    }
    if runner::find("codex").is_some() {
        let listed = run_text("codex", &["plugin", "marketplace", "list"]);
        if !listed
            .lines()
            .any(|l| l.split_whitespace().next() == Some(MARKET))
        {
            act(
                ctx,
                "codex",
                &source(&local, &["--sparse", ".agents", "--sparse", "app/plugin"]),
            );
        }
        let file = ctx.env.codex_home();
        if ctx.read_json(&file)?.unwrap_or(json!({}))["plugins"][ID].is_null() {
            act(ctx, "codex", &["plugin", "add", ID]);
        }
        let mut cfg = ctx.read_json(&file)?.unwrap_or(json!({}));
        let key: Vec<String> = [
            "plugins",
            ID,
            "mcp_servers",
            "whystack",
            "default_tools_approval_mode",
        ]
        .map(String::from)
        .to_vec();
        jsonpath::set(&mut cfg, &key, json!("writes"));
        ctx.view.keep(&file, key);
        ctx.write_json(&file, &cfg)?;
    }
    Ok(())
}
