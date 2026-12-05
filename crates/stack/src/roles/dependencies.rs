use crate::Stack;
use crate::stack_files::read_json;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

pub const MARKET: &str = ".claude-plugin/marketplace.json";

pub fn with_deps(market: &Value, want: &Value) -> Result<Value, String> {
    let names: BTreeSet<&str> = market["plugins"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["name"].as_str())
        .collect();
    let unknown: BTreeSet<&str> = want
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(Value::as_str)
        .filter(|n| !names.contains(n))
        .collect();
    if !unknown.is_empty() {
        return Err(unknown.into_iter().collect::<Vec<_>>().join(" "));
    }
    let mut out = market.clone();
    for plugin in out["plugins"].as_array_mut().into_iter().flatten() {
        let Some(name) = plugin["name"].as_str().map(str::to_string) else {
            continue;
        };
        let Some(deps) = want.get(&name) else {
            continue;
        };
        let Some(map) = plugin.as_object_mut() else {
            continue;
        };
        if deps.as_array().is_some_and(Vec::is_empty) {
            map.shift_remove("dependencies");
        } else {
            map.insert("dependencies".to_string(), deps.clone());
        }
    }
    Ok(out)
}

pub fn write_deps(root: &Path) -> Result<String, String> {
    let stack = Stack::load(root)?;
    let want = stack.want_deps()?;
    let file = root.join(MARKET);
    let shown = stack.short(&file);
    let market = read_json(&file)?;
    let new = with_deps(&market, &want)
        .map_err(|names| format!("inherit names that are no plugin in {shown}: {names}"))?;
    let text = serde_json::to_string_pretty(&new).map_err(|e| e.to_string())? + "\n";
    let left = file.with_extension("json.new");
    if std::fs::symlink_metadata(&left).is_ok() && std::fs::remove_file(&left).is_err() {
        return Err(format!("cannot remove {}", stack.short(&left)));
    }
    whystack_base::safe_write::write(&file, text, None)
        .map_err(|_| format!("cannot write {shown}, so the dependencies did not change"))?;
    Ok(format!(
        "wrote the dependencies of each role in {shown} from its inherit list"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sets_and_drops_dependencies_in_place() {
        let market = json!({ "name": "m", "plugins": [
            { "name": "eng", "source": "./roles/eng", "dependencies": ["old"], "strict": false },
            { "name": "des", "source": "./roles/des" },
            { "name": "t", "source": "./tools/t" },
        ]});
        let want = json!({ "eng": [], "des": ["t"] });
        let out = with_deps(&market, &want).unwrap();
        let text = serde_json::to_string(&out).unwrap();
        assert_eq!(
            text,
            r#"{"name":"m","plugins":[{"name":"eng","source":"./roles/eng","strict":false},{"name":"des","source":"./roles/des","dependencies":["t"]},{"name":"t","source":"./tools/t"}]}"#
        );
        assert_eq!(with_deps(&market, &json!({ "des": ["x", "t"] })).unwrap_err(), "x");
    }
}
