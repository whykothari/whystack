use super::*;

pub fn mode_values(ctx: &Ctx, pick: &Value) -> Value {
    let agents = ctx.env.agents();
    Value::Object(
        adapters::all()
            .iter()
            .map(|w| (w.id().to_string(), if agents.on(w.id()) { w.values(pick) } else { json!({}) }))
            .collect(),
    )
}

pub fn keys_of(value: &Value) -> Vec<json_paths::Path> {
    json_paths::leaf_paths(value)
}
