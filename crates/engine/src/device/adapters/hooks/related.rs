use super::*;

const MANIFESTS: [&str; 5] =
    ["plugin.json", ".claude-plugin/plugin.json", ".codex-plugin/plugin.json", "hooks.json", "hooks/hooks.json"];

fn text_of(file: &Path) -> Option<String> {
    let small = file.metadata().is_ok_and(|m| m.len() <= checks::MAX_SCRIPT);
    small.then(|| fs::read_to_string(file).ok().filter(|text| !text.contains('\0'))).flatten()
}

fn toml_lines(text: &str, wanted: &[String]) -> String {
    let mut out = String::new();
    let (mut title, mut whole, mut titled) = ("", false, false);
    let found = |line: &str| wanted.iter().any(|key| line.contains(key.as_str()));
    for line in text.lines() {
        let head = line.starts_with('[');
        if head {
            (title, whole, titled) = (line, found(line), false);
        }
        if !(whole && !line.trim().is_empty() || !head && found(line)) {
            continue;
        }
        if !titled {
            out.push_str(&format!("\n{title}\n"));
            titled = true;
        }
        if !head {
            out.push_str(&format!("{line}\n"));
        }
    }
    out.trim_start().to_owned()
}

#[derive(Default)]
struct List(Vec<Value>);
impl List {
    fn add(&mut self, place: &str, name: &str, file: &Path, text: Option<String>, more: Value) {
        let path = format!("{place}/{name}");
        if self.0.iter().any(|f| f["path"] == path) {
            return;
        }
        let mut row = json!({"path":path,"full":file,"where":find_stack::short(file),"text":text});
        row.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
        self.0.push(row);
    }

    fn part(&mut self, place: &str, name: &str, file: &Path, text: String) {
        if !text.is_empty() {
            self.add(place, name, file, Some(text), json!({"part":true}));
        }
    }

    fn folder(&mut self, place: &str, item: &Value, root: &Path, stack: Option<&Path>, copy: bool) {
        let commands = item["entries"].as_array().into_iter().flatten().filter_map(|e| e["command"].as_str());
        let scripts = commands.flat_map(checks::plugin_files);
        for name in MANIFESTS.into_iter().map(str::to_owned).chain(scripts) {
            let file = root.join(&name);
            if file.is_file() {
                let own = stack.and_then(|s| file.strip_prefix(s).ok());
                let label = format!("{}/{name}", item["name"].as_str().unwrap_or_default());
                self.add(place, &label, &file, text_of(&file), json!({"own":own,"copy":copy}));
            }
        }
    }
}

impl Page<'_> {
    pub(super) fn related(&mut self, item: &Value) -> Value {
        let mut list = List::default();
        let config = Codex.settings(self.home);
        let config_text = fs::read_to_string(&config).unwrap_or_default();
        if let Some(id) = item["plugin"].as_str() {
            self.plugin_files(&mut list, item, id, &config, &config_text);
        } else {
            self.entry_files(&mut list, item, &config, &config_text);
        }
        json!(list.0)
    }

    fn entry_files(&self, list: &mut List, item: &Value, config: &Path, config_text: &str) {
        let project = item["project"].as_str().map(Path::new);
        let folder = project.and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
        for source in item["_sources"].as_array().into_iter().flatten() {
            let file = Path::new(source["file"].as_str().unwrap_or_default());
            let codex = source["agent"] == "codex";
            let place = folder.as_deref().unwrap_or(if item["kind"] == "block" {
                "whystack"
            } else if codex {
                "Codex"
            } else {
                "Claude Code"
            });
            let name = project.and_then(|dir| file.strip_prefix(dir).ok()).map_or_else(
                || file.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                |rest| rest.display().to_string(),
            );
            list.add(place, &name, file, None, json!({"main":true}));
            if codex && project.is_none() {
                list.part(place, "config.toml", config, toml_lines(config_text, &[format!("\"{}:", file.display())]));
            }
        }
        let place = list.0.first().and_then(|f| f["path"].as_str()?.split('/').next()).unwrap_or("Scripts").to_owned();
        for script in item["scripts"].as_array().into_iter().flatten().filter(|s| s["exists"] == true) {
            let file = Path::new(script["path"].as_str().unwrap_or_default());
            let base = project.unwrap_or(self.home);
            let name = file.strip_prefix(base).unwrap_or(file).display().to_string();
            let name = name.trim_start_matches('/').trim_start_matches(".claude/").trim_start_matches(".codex/");
            let text = script["text"].as_str().map(str::to_owned);
            list.add(&place, name, file, text, json!({"script":true}));
        }
    }

    fn plugin_files(&mut self, list: &mut List, item: &Value, id: &str, config: &Path, config_text: &str) {
        let wanted = [format!("\"{id}\""), format!("\"{id}:")];
        let root = |agent: &str| item["_roots"][agent].as_str().map(PathBuf::from);
        let stack = root("stack");
        if let (Some(dir), Some(top)) = (&stack, self.stack) {
            list.folder("whystack", item, dir, self.stack, false);
            let file = top.join("agents/stack.toml");
            let text = fs::read_to_string(&file).unwrap_or_default();
            list.part("whystack", "stack.toml", &file, toml_lines(&text, &wanted));
        }
        let settings = Claude.settings(self.home);
        let mut excerpt = |page: &mut Self, label: &str, file: &Path| {
            let on = page.errors.read(file)["enabledPlugins"][id].clone();
            if !on.is_null() {
                let text = whystack_base::json_paths::pretty(&json!({"enabledPlugins":{id:on}}));
                list.part("Claude Code", label, file, text);
            }
        };
        excerpt(self, "settings.json", &settings);
        let installed = self.errors.read(&settings.with_file_name("plugins").join("installed_plugins.json"));
        for dir in installed["plugins"][id].as_array().into_iter().flatten().filter_map(|r| r["projectPath"].as_str()) {
            let dir = Path::new(dir);
            let folder = dir.file_name().unwrap_or_default().to_string_lossy();
            for file in [Claude.settings(dir), Claude.settings(dir).with_file_name("settings.local.json")] {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                excerpt(self, &format!("{folder}/{name}"), &file);
            }
        }
        for (agent, place) in [("claude", "Claude Code"), ("codex", "Codex")] {
            if let Some(dir) = root(agent) {
                list.folder(place, item, &dir, None, stack.is_some());
            }
        }
        list.part("Codex", "config.toml", config, toml_lines(config_text, &wanted));
        let main = item["file"].as_str().unwrap_or_default();
        if let Some(row) = list.0.iter_mut().find(|f| f["full"] == main) {
            row["main"] = json!(true);
        }
    }
}
