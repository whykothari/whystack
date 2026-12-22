use super::*;
use whystack_stack::plugins::{CLAUDE_MARKETPLACE, CODEX_MARKETPLACE, PLUGIN_SCHEMA};

struct Declaration {
    path: PathBuf,
    origin: String,
    entry: Entry,
}

#[derive(Default)]
struct Plugin {
    stack: Option<PathBuf>,
    installed: BTreeMap<&'static str, PathBuf>,
}

fn leaf(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

impl Errors {
    fn dirs(&mut self, dir: &Path) -> Vec<PathBuf> {
        let list = match fs::read_dir(dir) {
            Ok(list) => list,
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    self.0.push(format!("{}: {e}", dir.display()));
                }
                return vec![];
            }
        };
        let mut dirs = Vec::new();
        for entry in list {
            match entry {
                Ok(e) if e.path().is_dir() => dirs.push(e.path()),
                Err(e) => self.0.push(format!("{}: {e}", dir.display())),
                _ => (),
            }
        }
        dirs.sort();
        dirs
    }

    fn declarations(&mut self, root: &Path, agent: &str) -> (Vec<Declaration>, bool) {
        let mut entries = Vec::new();
        let root_file = root.join("plugin.json");
        let doc = self.read(&root_file);
        let mut hook = doc["extensions"]["com.whykothari.whystack"]["plugin-type"] == "hook";
        let mut files = vec![root.join("hooks/hooks.json")];
        let mut manifests = Vec::new();
        if agent == "claude" {
            manifests.push((root_file, doc["hooks"].clone()));
        } else if doc["$schema"] == PLUGIN_SCHEMA {
            files.clear();
            manifests.push((root_file, doc["extensions"]["com.openai"]["hooks"].clone()));
        }
        if manifests.is_empty() || agent == "claude" {
            let names: &[&str] =
                if agent == "claude" { &[".claude-plugin"] } else { &[".codex-plugin", ".claude-plugin"] };
            if let Some(file) = names.iter().map(|n| root.join(n).join("plugin.json")).find(|f| f.is_file()) {
                let doc = self.read(&file);
                hook |= doc["extensions"]["com.whykothari.whystack"]["plugin-type"] == "hook";
                if agent == "codex" && !doc["hooks"].is_null() {
                    files.clear();
                }
                manifests.push((file, doc["hooks"].clone()));
            }
        }
        for (file, declared) in manifests {
            let specs = declared.as_array().map(Vec::as_slice).unwrap_or_else(|| std::slice::from_ref(&declared));
            for (i, spec) in specs.iter().enumerate() {
                if let Some(s) = spec.as_str() {
                    let relative = Path::new(s);
                    if relative
                        .components()
                        .all(|c| matches!(c, std::path::Component::CurDir | std::path::Component::Normal(_)))
                        && s.ends_with(".json")
                    {
                        let path = root.join(relative);
                        if !files.contains(&path) {
                            files.push(path);
                        }
                    } else {
                        self.0.push(format!("{}: invalid hooks path", file.display()));
                    }
                } else if spec.is_object() {
                    let found = self.entries(&file, spec.get("hooks").unwrap_or(spec));
                    let origin = format!("plugin.json#hooks[{i}]");
                    entries.extend(found.into_iter().map(|entry| Declaration {
                        path: file.clone(),
                        origin: origin.clone(),
                        entry,
                    }));
                }
            }
        }
        for file in files {
            let doc = self.read(&file);
            let found = self.entries(&file, doc.get("hooks").unwrap_or(&doc));
            let origin =
                file.strip_prefix(root).unwrap_or(&file).components().collect::<PathBuf>().display().to_string();
            entries.extend(found.into_iter().map(|entry| Declaration {
                path: file.clone(),
                origin: origin.clone(),
                entry,
            }));
        }
        (entries, hook)
    }
}

impl Page<'_> {
    pub(super) fn plugins(&mut self) {
        let mut plugins = BTreeMap::<String, Plugin>::new();
        if let Some(stack) = self.stack {
            let mut names = BTreeMap::new();
            let mut market = "whystack".to_owned();
            for file in [CODEX_MARKETPLACE, CLAUDE_MARKETPLACE] {
                let doc = self.errors.read(&stack.join(file));
                if let Some(m) = doc["name"].as_str() {
                    market = m.to_owned();
                }
                for p in doc["plugins"].as_array().into_iter().flatten() {
                    if let (Some(name), Some(source)) =
                        (p["name"].as_str(), p["source"].as_str().or_else(|| p["source"]["path"].as_str()))
                    {
                        names.insert(stack.join(source), format!("{name}@{market}"));
                    }
                }
            }
            for folder in ["hooks", "plugins", "mods", "roles"] {
                for dir in self.errors.dirs(&stack.join(folder)) {
                    let roots = if folder == "roles" { self.errors.dirs(&dir) } else { vec![dir] };
                    for root in roots {
                        let id = names.remove(&root).unwrap_or_else(|| {
                            let manifest = self.errors.read(&root.join("plugin.json"));
                            let name = manifest["name"].as_str().map(str::to_owned).unwrap_or_else(|| leaf(&root));
                            format!("{name}@{market}")
                        });
                        plugins.entry(id).or_default().stack = Some(root);
                    }
                }
            }
        }
        for (agent, dir) in [("claude", Claude.settings(self.home)), ("codex", Codex.settings(self.home))] {
            let cache = dir.with_file_name("plugins").join("cache");
            for market in self.errors.dirs(&cache) {
                for plugin in self.errors.dirs(&market) {
                    let id = format!("{}@{}", leaf(&plugin), leaf(&market));
                    let version = self
                        .errors
                        .dirs(&plugin)
                        .into_iter()
                        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok());
                    if let Some(root) = version {
                        plugins.entry(id).or_default().installed.insert(agent, root);
                    }
                }
            }
        }
        let installed =
            self.errors.read(&Claude.settings(self.home).with_file_name("plugins").join("installed_plugins.json"));
        for (id, records) in installed["plugins"].as_object().into_iter().flatten() {
            if let Some(path) = records
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v["installPath"].as_str())
                .map(PathBuf::from)
                .find(|p| p.is_dir())
            {
                plugins.entry(id.clone()).or_default().installed.insert("claude", path);
            }
        }
        let prefs = self
            .stack
            .and_then(|s| whystack_stack::stack_files::toml_json(&s.join("agents/stack.toml")).ok())
            .unwrap_or_default();
        for (id, plugin) in plugins {
            self.plugin(&id, plugin, &prefs);
        }
    }

    fn plugin(&mut self, id: &str, plugin: Plugin, prefs: &Value) {
        let mut item = Value::Null;
        let name = id.split_once('@').map_or(id, |p| p.0);
        let enabled = [
            ("claude", self.settings["enabledPlugins"][id].as_bool()),
            ("codex", self.config["plugins"][id]["enabled"].as_bool().or_else(|| self.config["plugins"][id].as_bool())),
        ];
        let mut stack_hook = false;
        for root in plugin.stack.iter().chain(plugin.installed.values()) {
            let file = root.join("hooks/hooks.json");
            let doc = self.errors.read(&file);
            if doc["modules"].is_array() && doc.get("hooks").is_none() {
                item = new_item(&format!("plugin:{id}"), name, "plugin", &file);
                item["plugin"] = json!(id);
                item["kind"] = json!("mod");
                item["modules"] = doc["modules"].clone();
                for (agent, on) in enabled {
                    if let Some(flag) = on {
                        item["agents"][agent] = json!(if flag { "runs" } else { "off" });
                    }
                }
                self.items.insert(format!("plugin:{id}"), item);
                return;
            }
        }
        for (agent, live) in enabled {
            let installed = plugin.installed.get(agent);
            for root in plugin.stack.iter().chain(installed) {
                let (entries, hook) = self.errors.declarations(root, agent);
                let local = plugin.stack.as_ref() == Some(root);
                stack_hook |= local && (hook || root.parent() == self.stack.map(|s| s.join("hooks")).as_deref());
                let default = root.join("hooks/hooks.json");
                if entries.is_empty() && !stack_hook {
                    continue;
                }
                if item.is_null() {
                    let actual = entries.first().map(|v| &v.path).unwrap_or(&default);
                    item = new_item(&format!("plugin:{id}"), name, if stack_hook { "stack" } else { "plugin" }, actual);
                    item["plugin"] = json!(id);
                    if stack_hook {
                        item["kind"] = json!("plugin");
                        item["files"] = json!({"json":fs::read_to_string(default).ok()});
                    }
                }
                let desired = if agent == "claude" {
                    prefs[agent]["enabledPlugins"][id].as_bool()
                } else {
                    prefs[agent]["plugins"][id]["enabled"].as_bool()
                };
                let active = !local || installed.is_none();
                let on = if !active {
                    None
                } else if stack_hook {
                    if desired == Some(false) || live == Some(false) {
                        Some(false)
                    } else if installed.is_some() {
                        live.or(desired)
                    } else {
                        None
                    }
                } else {
                    live
                };
                if active && entries.is_empty() && on == Some(false) {
                    item["agents"][agent] = json!("off");
                }
                if active && entries.is_empty() && on == Some(true) {
                    item["agents"][agent] = json!("not set");
                }
                let bundle = if agent == "codex"
                    && on == Some(true)
                    && self.config["hooks"]["state"].as_object().is_some_and(|states| {
                        states
                            .iter()
                            .any(|(key, v)| key.starts_with(&format!("{id}:")) && v["trusted_content_hash"].is_string())
                    }) {
                    trust::fingerprint(root).map_err(|e| self.errors.0.push(format!("{}: {e}", root.display()))).ok()
                } else {
                    None
                };
                for Declaration { origin, entry, .. } in entries {
                    let prefix = format!("{id}:{origin}");
                    let state = match on {
                        Some(false) => "off",
                        None => "not set",
                        Some(true) if agent == "codex" => {
                            trust::state(&self.config, &prefix, &entry, bundle.as_deref())
                        }
                        Some(true) => "runs",
                    };
                    if active {
                        checks::record(&mut item, agent, &entry, state);
                    }
                    checks::script(&mut item, &entry, self.home, self.stack, None, Some(root));
                    let list = item["entries"].as_array_mut().unwrap();
                    if !list.contains(&entry.data) {
                        list.push(entry.data);
                    }
                }
            }
        }
        if stack_hook && !item.is_null() && item["files"]["script"].is_null() {
            item["files"]["script"] = item["script"].clone();
        }
        if !item.is_null() {
            self.items.insert(format!("plugin:{id}"), item);
        }
    }
}
