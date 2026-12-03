use super::plugins::run_text;
use super::*;

pub const MARKET: &str = "whystack-plugins";
pub const ID: &str = "whystack@whystack-plugins";
pub const MOD: &str = "whystack-mod@whystack-plugins";

fn top(ctx: &Ctx) -> Option<String> {
    let app = ctx.env.bin.as_deref()?.parent()?.parent()?;
    [Some(app), app.parent()]
        .into_iter()
        .flatten()
        .find_map(|dir| {
            let file = dir.join(".claude-plugin/marketplace.json");
            let name = crate::stack::rules::read_json(&file).ok()?["name"].clone();
            (name == MARKET).then(|| dir.display().to_string())
        })
}

fn try_run(ctx: &mut Ctx, program: &str, args: &[&str]) {
    ctx.act(Act::Try {
        program: program.into(),
        args: args.iter().map(|a| a.to_string()).collect(),
    });
}

pub fn install(ctx: &mut Ctx) -> Result<(), String> {
    let Some(top) = top(ctx) else {
        ctx.say("cannot find the whystack plugin next to the whystack command, so link skips it");
        return Ok(());
    };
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
            try_run(ctx, "claude", &["plugin", "marketplace", "add", &top]);
        }
        let have: Value = serde_json::from_str(&run_text("claude", &["plugin", "list", "--json"]))
            .unwrap_or(json!([]));
        for id in [ID, MOD] {
            if !have.as_array().into_iter().flatten().any(|p| p["id"] == id) {
                try_run(ctx, "claude", &["plugin", "install", id, "--scope", "user"]);
            }
        }
    }
    if runner::find("codex").is_some() {
        let listed = run_text("codex", &["plugin", "marketplace", "list"]);
        if !listed
            .lines()
            .any(|l| l.split_whitespace().next() == Some(MARKET))
        {
            try_run(ctx, "codex", &["plugin", "marketplace", "add", &top]);
        }
        let file = ctx.env.codex_home();
        if ctx.read_json(&file)?.unwrap_or(json!({}))["plugins"][ID].is_null() {
            try_run(ctx, "codex", &["plugin", "add", ID]);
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
