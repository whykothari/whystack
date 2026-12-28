use super::*;

pub fn antigravity() -> Result<Value, String> {
    let bin = find_bin("agy").ok_or("no agy CLI on this computer")?;
    let out = run_program::run(Spec::new(&bin).args(["usage", "--json"]).limit(LIMIT).with_stderr())?;
    if !out.ok {
        let said = out.stderr.lines().chain(out.stdout.lines()).find_map(|l| l.trim().strip_prefix("Error: "));
        return Err(said.unwrap_or("Antigravity did not give its limits").to_string());
    }
    let answer: Value = serde_json::from_str(&out.stdout).map_err(|e| format!("cannot read the agy answer: {e}"))?;
    antigravity_windows(&answer).ok_or("Antigravity gave no limits that whystack can read".to_string())
}

pub fn antigravity_windows(answer: &Value) -> Option<Value> {
    let groups = groups(answer)?;
    let windows: Vec<Value> = groups
        .iter()
        .flat_map(|group| {
            let buckets = group["buckets"].as_array().into_iter().flatten();
            buckets.filter_map(|bucket| window(group["name"].as_str().filter(|_| groups.len() > 1), bucket))
        })
        .collect();
    Some(json!({ "windows": windows }))
}

fn groups(value: &Value) -> Option<&Vec<Value>> {
    match value {
        Value::Object(map) => map.get("groups").and_then(Value::as_array).or_else(|| map.values().find_map(groups)),
        Value::Array(list) => list.iter().find_map(groups),
        _ => None,
    }
}

fn window(group: Option<&str>, bucket: &Value) -> Option<Value> {
    let left = bucket["remaining_fraction"].as_f64()?;
    let name = bucket["name"].as_str()?;
    Some(json!({
        "label": group.map_or(name.to_string(), |g| scoped(g, name)),
        "percent": ((1.0 - left) * 1000.0).round() / 10.0,
        "resetsAt": bucket["reset_time"],
        "active": bucket["disabled"] != true,
    }))
}
