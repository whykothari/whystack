use crate::text_checks::simple_name;
use serde_json::{Map, Value, json};

#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub name: String,
    pub url: String,
    pub git_ref: Option<String>,
    pub marketplace: bool,
}

pub fn registry_name_ok(name: &str) -> bool {
    name.len() <= 64 && !name.starts_with(['.', '-']) && simple_name(name, "._-")
}

fn path_ok(path: &str) -> bool {
    !path.is_empty() && path.chars().all(|c| c.is_ascii_alphanumeric() || "._-/~".contains(c)) && !path.contains("..")
}

fn github(path: &str) -> Option<String> {
    let path = path.trim_end_matches('/').trim_end_matches(".git");
    let (owner, repo) = path.split_once('/')?;
    (registry_name_ok(owner) && registry_name_ok(repo)).then(|| format!("https://github.com/{owner}/{repo}"))
}

pub fn git_address(text: &str) -> Result<(String, Option<String>), String> {
    let text = text.trim();
    let bad = || format!("{text} is not owner/repo or a git URL. A folder on this computer cannot be a registry");
    if let Some(rest) = text.strip_prefix("https://") {
        let (host, path) = rest.split_once('/').ok_or_else(bad)?;
        if host.contains('@') {
            return Err("take the sign-in out of the URL. git asks the Keychain for it".to_string());
        }
        if !path_ok(path) || !crate::text_checks::is_host(host) {
            return Err(bad());
        }
        return match host {
            "github.com" => github(path).map(|url| (url, None)).ok_or_else(bad),
            _ => Ok((text.to_string(), None)),
        };
    }
    let ssh = text.strip_prefix("ssh://git@").map(|r| r.split_once('/'));
    if let Some(Some((host, path))) = ssh.or_else(|| text.strip_prefix("git@").map(|r| r.split_once(':'))) {
        let host_ok = simple_name(host, ".-:") && !host.starts_with('-');
        return if host_ok && path_ok(path) { Ok((text.to_string(), None)) } else { Err(bad()) };
    }
    let (path, at) = text.split_once('@').map_or((text, None), |(p, r)| (p, Some(r.to_string())));
    if at.as_deref().is_some_and(|r| !ref_ok(r)) {
        return Err(bad());
    }
    github(path).map(|url| (url, at)).ok_or_else(bad)
}

pub fn ref_ok(name: &str) -> bool {
    path_ok(name) && !name.starts_with('-')
}

fn one(name: &str, row: &Value) -> Result<Added, String> {
    if !registry_name_ok(name) {
        return Err(format!("[registries.{name}] is not a valid name"));
    }
    let url = row["url"].as_str().ok_or(format!("[registries.{name}] has no url"))?;
    let (url, _) = git_address(url).map_err(|e| format!("[registries.{name}] {e}"))?;
    let git_ref = row["ref"].as_str().map(str::to_string);
    if git_ref.as_deref().is_some_and(|r| !ref_ok(r)) {
        return Err(format!("[registries.{name}] has a ref that is not a branch, tag, or commit"));
    }
    Ok(Added { name: name.to_string(), url, git_ref, marketplace: row["marketplace"] == json!(true) })
}

pub fn added_registries(settings: &Value) -> Vec<Result<Added, String>> {
    settings["registries"].as_object().into_iter().flatten().map(|(name, row)| one(name, row)).collect()
}

pub fn known_marketplaces(settings: &Value) -> Value {
    let mut out = Map::new();
    for row in added_registries(settings).into_iter().flatten().filter(|r| r.marketplace) {
        let mut source = match row.url.strip_prefix("https://github.com/") {
            Some(repo) => json!({ "source": "github", "repo": repo }),
            None => json!({ "source": "git", "url": row.url }),
        };
        if let Some(git_ref) = row.git_ref {
            source["ref"] = json!(git_ref);
        }
        out.insert(row.name, json!({ "source": source }));
    }
    if out.is_empty() { Value::Null } else { Value::Object(out) }
}

pub fn with_registry(text: &str, row: &Added) -> String {
    let mut out = text.trim_end().to_string();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    let key = whystack_base::toml_text::key_text(&row.name);
    out.push_str(&format!("[registries.{key}]\nurl = {}\n", whystack_base::toml_text::quote(&row.url)));
    if let Some(git_ref) = &row.git_ref {
        out.push_str(&format!("ref = {}\n", whystack_base::toml_text::quote(git_ref)));
    }
    if row.marketplace {
        out.push_str("marketplace = true\n");
    }
    out
}

pub fn without_registry(text: &str, name: &str) -> String {
    let key = whystack_base::toml_text::key_text(name);
    let heads = [format!("[registries.{key}]"), format!("[registries.\"{name}\"]")];
    let mut out = String::new();
    let mut inside = false;
    for line in text.split_inclusive('\n') {
        let start = line.trim_start();
        if start.starts_with('[') {
            inside = heads.iter().any(|h| start.starts_with(h.as_str()));
        }
        if !inside {
            out.push_str(line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_git_addresses_only() {
        let url = |t: &str| git_address(t).map(|(u, _)| u);
        assert_eq!(url("a/b").unwrap(), "https://github.com/a/b");
        assert_eq!(url("https://github.com/a/b.git").unwrap(), "https://github.com/a/b");
        assert_eq!(git_address("a/b@v1").unwrap().1.as_deref(), Some("v1"));
        assert_eq!(url("git@github.com:a/b.git").unwrap(), "git@github.com:a/b.git");
        assert_eq!(url("https://git.example.com/x/y.git").unwrap(), "https://git.example.com/x/y.git");
        for bad in [
            "~/stack",
            "/tmp/x",
            "./x",
            "a",
            "--upload-pack=x",
            "https://u:p@github.com/a/b",
            "file:///x/y",
            "git@-x:a/b",
            "a/b@--x",
        ] {
            assert!(git_address(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn adds_and_removes_one_table() {
        let row = Added { name: "x".into(), url: "https://github.com/a/b".into(), git_ref: None, marketplace: true };
        let text = "[ui]\ntheme = \"auto\"\n";
        let with = with_registry(text, &row);
        let value = serde_json::to_value(toml::from_str::<toml::Table>(&with).unwrap()).unwrap();
        assert_eq!(added_registries(&value), [Ok(row)]);
        assert_eq!(known_marketplaces(&value), json!({ "x": { "source": { "source": "github", "repo": "a/b" } } }));
        assert_eq!(without_registry(&with, "x").trim_end(), text.trim_end());
        let after = format!("{with}\n[zed]\na = 1\n");
        assert!(without_registry(&after, "x").contains("[zed]"));
    }
}
