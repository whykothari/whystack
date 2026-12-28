use super::*;
use changes::Changes;
use whystack_stack::stack_files::text_of;

pub(crate) use changes::without_tables;

pub(crate) type Edits = BTreeMap<PathBuf, (Option<String>, String)>;

#[derive(Default)]
pub(crate) struct Moved {
    pub names: Vec<(String, Vec<String>)>,
    pub trust: Vec<String>,
    pub left: Vec<(String, String)>,
    pub edits: Edits,
}

fn hook_files(home: &Path, agents: &[String]) -> Vec<PathBuf> {
    let on = |id: &str| agents.iter().any(|a| agents::canonical(a) == id);
    let mut files = vec![edit::off_file(home, None)];
    if on("claude") {
        files.push(Claude.settings(home));
    }
    if on("codex") {
        let config = Codex.settings(home);
        files.extend([config.with_file_name("hooks.json"), config]);
    }
    for format in agents::ALL.into_iter().filter(|f| on(f.id)) {
        files.extend(format.files(home, false, &mut Errors::default()));
        files.push(home.join(format.home));
    }
    files.sort();
    files.dedup();
    files
}

fn files_of(item: &Value, home: &Path) -> Vec<String> {
    let files = item["_sources"].as_array().into_iter().flatten().filter_map(|s| s["file"].as_str());
    let mut files: Vec<String> = files.map(|f| f.replace(&*home.to_string_lossy(), "~")).collect();
    files.dedup();
    files
}

fn safe_name(name: &str, from: &[String], secret: fn(&str) -> bool) -> String {
    if secret(name) { format!("a hook in {}", from.join(", ")) } else { name.to_owned() }
}

pub(crate) fn move_all(
    home: &Path,
    scratch: &Path,
    stack: &Path,
    agents: &[String],
    secret: fn(&str) -> bool,
) -> Result<Moved, String> {
    let mut out = Moved::default();
    let mut before = BTreeMap::new();
    for file in hook_files(home, agents) {
        let rel = file.strip_prefix(home).map_err(|e| e.to_string())?.to_path_buf();
        let text = fs::read_to_string(&file).ok();
        if let Some(text) = &text {
            let copy = scratch.join(&rel);
            fs::create_dir_all(copy.parent().unwrap_or(scratch)).map_err(|e| e.to_string())?;
            fs::write(&copy, text).map_err(|e| e.to_string())?;
        }
        before.insert(rel, text);
    }
    let mut seen = BTreeSet::new();
    loop {
        let mut page = Page::new(scratch, Some(stack), agents.to_vec(), Errors::default());
        page.scan(&[]);
        let next = page.items.values().find(|item| {
            item["source"] == "outside"
                && !seen.contains(item["id"].as_str().unwrap_or_default())
                && !edit::enabled(item).is_empty()
        });
        let Some(item) = next else { break };
        let (id, name) = (text_of(item, "id")?.to_owned(), text_of(item, "name")?.to_owned());
        seen.insert(id.clone());
        let from = files_of(item, scratch);
        if secret(&item["entries"].to_string()) {
            out.left.push((safe_name(&name, &from, secret), "It holds a secret, so its file keeps it.".into()));
            continue;
        }
        let on = edit::enabled(item);
        let moved = page.plan("/api/hooks/move", &json!({ "id": id })).and_then(|(changes, more, _)| {
            changes.apply(scratch, Some(stack))?;
            Ok(more["name"].as_str().unwrap_or_default().to_owned())
        });
        match moved {
            Ok(new) => {
                if on.contains(&"codex") {
                    out.trust.push(new.clone());
                }
                out.names.push((new, from));
            }
            Err(e) => out.left.push((name, e.replace(&*scratch.to_string_lossy(), "~"))),
        }
    }
    for (rel, old) in before {
        if let Ok(new) = fs::read_to_string(scratch.join(&rel))
            && old.as_ref() != Some(&new)
        {
            out.edits.insert(home.join(rel), (old, new));
        }
    }
    Ok(out)
}

pub(crate) fn set_on(home: &Path, stack: &Path, id: &str, on: &[String]) -> Result<(), String> {
    let mut changes = Changes::default();
    for agent in ["claude", "codex"] {
        save::switch(&mut changes, stack, id, &[agent], on.iter().any(|a| a == agent))?;
    }
    changes.apply(home, Some(stack)).map(drop)
}

pub(crate) fn project_hooks(dir: &Path) -> Vec<(String, String)> {
    let mut page = Page::new(dir, None, vec![], Errors::default());
    for (agent, file) in write::locations(dir) {
        let doc = page.errors.read(&file);
        let hooks = if agent == "codex" { doc.get("hooks").unwrap_or(&doc) } else { &doc["hooks"] };
        page.files(agent, &file, hooks, "project", Some(dir));
    }
    page.native_files(dir, Some(dir));
    let one = |item: &Value| {
        let data = &item["entries"][0];
        let mut group = json!({ "hooks": [data["raw"]] });
        if !data["matcher"].is_null() {
            group["matcher"] = data["matcher"].clone();
        }
        let text = whystack_base::json_paths::pretty(&json!({ "hooks": { data["event"].as_str()?: [group] } }));
        Some((item["name"].as_str()?.to_owned(), text))
    };
    page.items.values().filter_map(one).collect()
}

pub(crate) fn add_off(home: &Path, stack: &Path, name: &str, text: &str) -> Result<(), String> {
    let mut changes = Changes::default();
    save::save(&mut changes, stack, &json!({ "name": name, "agents": [], "json": text }))?;
    changes.apply(home, Some(stack)).map(drop)
}

pub(crate) fn names(home: &Path, agents: &[String], secret: fn(&str) -> bool) -> Vec<String> {
    let mut page = Page::new(home, None, vec![], Errors::default());
    if agents.iter().any(|a| a == "claude") {
        let file = Claude.settings(home);
        let hooks = page.errors.read(&file)["hooks"].clone();
        page.files("claude", &file, &hooks, "outside", None);
    }
    if agents.iter().any(|a| a == "codex") {
        let config = Codex.settings(home);
        let hooks = page.errors.read(&config)["hooks"].clone();
        page.files("codex", &config, &hooks, "outside", None);
        let file = config.with_file_name("hooks.json");
        let doc = page.errors.read(&file);
        page.files("codex", &file, doc.get("hooks").unwrap_or(&doc), "outside", None);
    }
    let one = |item: &Value| Some(safe_name(item["name"].as_str()?, &files_of(item, home), secret));
    page.items.values().filter_map(one).collect()
}
