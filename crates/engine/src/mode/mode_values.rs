use super::*;
use whystack_stack::stack_files::{strings, toml_json};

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
    let ask = adapters::ValueAsk { cfg, pick, domains: &found };
    let agents = ctx.env.agents();
    Ok(Value::Object(
        adapters::all()
            .iter()
            .map(|w| (w.id().to_string(), if agents.on(w.id()) { w.values(ctx, &ask) } else { json!({}) }))
            .collect(),
    ))
}

pub fn keys_of(value: &Value) -> Vec<json_paths::Path> {
    json_paths::leaf_paths(value)
}
