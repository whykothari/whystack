use super::*;
use crate::stack::rules::{strings, toml_json};

fn merge(a: &Value, b: &Value) -> Value {
    jsonpath::merge(a, b)
}

fn plugin_map(pick: &Value, on: Value, off: Value) -> Option<Value> {
    let mut map = serde_json::Map::new();
    for p in strings(&pick["plugins"]) {
        map.insert(p, on.clone());
    }
    for p in strings(&pick["offPlugins"]) {
        map.insert(p, off.clone());
    }
    (!map.is_empty()).then_some(Value::Object(map))
}

pub fn domains(ctx: &Ctx, name: &str, cfg: &Value, settings_from: Option<&Path>) -> Vec<String> {
    let stack = &ctx.env.stack;
    let own = settings_from
        .filter(|f| f.is_file())
        .and_then(|f| toml_json(f).ok())
        .unwrap_or(json!({}));
    let role = cfg["role"].as_str().unwrap_or_default().to_string();
    let base = toml_json(&stack.stack_file()).unwrap_or(json!({}));
    let mut all: Vec<String> = strings(&base["network"]["allow"]);
    all.extend(strings(&own["network"]["allow"]));
    for n in ["core", role.as_str(), name] {
        if let Some(file) = stack.config_of(n)
            && let Ok(v) = toml_json(&file)
        {
            all.extend(strings(&v["network"]["allow"]));
        }
    }
    all.sort();
    all.dedup();
    all
}

pub fn mode_values(
    ctx: &Ctx,
    name: &str,
    cfg: &Value,
    pick: &Value,
    settings_from: Option<&Path>,
) -> Result<Value, String> {
    let found = domains(ctx, name, cfg, settings_from);
    let mut keys = cfg.get("claude").cloned().unwrap_or(json!({}));
    if !found.is_empty() {
        keys = merge(
            &keys,
            &json!({ "sandbox": { "network": { "allowedDomains": found } } }),
        );
    }
    if let Some(map) = plugin_map(pick, json!(true), json!(false)) {
        keys = merge(&keys, &json!({ "enabledPlugins": map }));
    }
    let mut codex = cfg.get("codex").cloned().unwrap_or(json!({}));
    let mcp = pick["mcp"].as_object().cloned().unwrap_or_default();
    if !mcp.is_empty() {
        let servers: serde_json::Map<String, Value> = mcp
            .into_iter()
            .map(|(k, mut v)| {
                if let Value::Object(m) = &mut v {
                    m.remove("type");
                    if let Some(h) = m.remove("headers") {
                        m.insert("http_headers".into(), h);
                    }
                    if k == "whystack" && !m.contains_key("default_tools_approval_mode") {
                        m.insert("default_tools_approval_mode".into(), json!("writes"));
                    }
                }
                (k, v)
            })
            .collect();
        if let Value::Object(m) = &mut codex {
            m.insert("mcp_servers".into(), Value::Object(servers));
        }
    }
    if !found.is_empty() {
        let mut proxy = ctx
            .env
            .stack
            .stack_prefs("codex")
            .ok()
            .and_then(|p| p["features"]["network_proxy"].as_object().cloned())
            .unwrap_or_default();
        proxy.insert("enabled".into(), json!(true));
        let allow: serde_json::Map<String, Value> =
            found.iter().map(|d| (d.clone(), json!("allow"))).collect();
        proxy.insert("domains".into(), Value::Object(allow));
        codex = merge(
            &codex,
            &json!({ "features": { "network_proxy": Value::Object(proxy) } }),
        );
    }
    if let Some(map) = plugin_map(pick, json!({ "enabled": true }), json!({ "enabled": false })) {
        codex = merge(&codex, &json!({ "plugins": map }));
    }
    Ok(json!({ "claude": keys, "codex": codex }))
}

pub fn main_default(ctx: &Ctx, main: &Path, kind: &str) -> Result<Value, String> {
    let (file, what) = if kind == "claude" {
        (main.join(".claude/settings.local.json"), "JSON")
    } else {
        (main.join(".codex/config.toml"), "TOML")
    };
    let text = if file.is_file() {
        let raw = fs::read_to_string(&file).unwrap_or_default();
        let parsed = if kind == "claude" {
            serde_json::from_str(&raw).map_err(|e| e.to_string())
        } else {
            crate::tomlout::parse(&raw)
        };
        parsed.map_err(|_| {
            format!(
                "{} is not valid {what}, so whystack cannot read the default of the project. Nothing changed",
                short(&file)
            )
        })?
    } else {
        json!({})
    };
    let state = ctx.owned(main)?;
    let old = state.as_ref().filter(|s| s.has_mode() && s.dir == main).and_then(|s| {
        if kind == "claude" {
            s.claude_old.clone()
        } else {
            s.codex_old.clone()
        }
    });
    Ok(match old {
        Some(old) => jsonpath::put_back(&text, &old),
        None => text,
    })
}

pub fn keys_of(value: &Value) -> Vec<jsonpath::Path> {
    jsonpath::leaf_paths(value)
}
