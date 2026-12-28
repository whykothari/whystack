use super::*;
use serde_json::Map;
use whystack_stack::{stack_files::read_json, text_checks::simple_name};

#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    Shared,
    VsCode,
    Cursor,
    Grok,
    OpenCode,
    Antigravity,
    Pi,
}
use Format::*;

pub fn selected(stack: &Stack, pick: &Value, off: &[String]) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    let suffix = format!("@{}", stack.market["name"].as_str().unwrap_or("null"));
    for plugin in strings(&pick["plugins"]) {
        let Some(tool) = plugin.strip_suffix(&suffix).filter(|s| simple_name(s, "_-")) else { continue };
        let file = stack.root.join(whystack_stack::registry::PLUGINS).join(tool).join("mcp.json");
        if !whystack_stack::repo::is_plain_file(&stack.root, &file) {
            continue;
        }
        let data = read_json(&file)?;
        let servers = data["mcpServers"].as_object().ok_or_else(|| format!("{} needs mcpServers", short(&file)))?;
        for (name, server) in servers {
            if off.contains(name) && out.contains_key(name) {
                continue;
            }
            if out.insert(name.clone(), server.clone()).is_some_and(|prior| prior != *server) {
                return Err(format!("two plugins define different MCP servers named {name}"));
            }
        }
    }
    Ok(out)
}

fn grok_transport(job: &ModeJob, name: &str) -> Option<(&'static str, Value)> {
    let raw = job.servers.get(name)?;
    let (server, _) = references::prepare(Grok, false, name, raw.clone()).ok()?;
    let key = if server["command"].is_string() { "command" } else { "url" };
    Some((key, server.get(key)?.clone()))
}

impl Format {
    fn switches(self, ctx: &mut Ctx, job: &ModeJob, row: &mut ProjectMode) -> Result<bool, String> {
        if job.mcp_off.is_empty() || self == Shared && !job.agents.on("copilot") {
            return Ok(false);
        }
        if matches!(self, Cursor | VsCode) {
            let agent = whystack_providers::agents::connected_agents::name_of(self.id());
            let note = format!("{agent} has no project setting to turn off MCP servers");
            ctx.say(format!("warning: {note}"));
            row.set(self.id(), "note", note);
            return Ok(false);
        }
        row.set(self.id(), "off", job.mcp_off.to_vec());
        if self == Shared {
            let id = "copilot.off";
            let names = job.mcp_off.iter().map(|n| json!(n)).collect();
            project_lists::append(ctx, row, id, &project_lists::extra(id), "disabledMcpServers", names)?;
            return Ok(false);
        }
        Ok(true)
    }

    fn root(self) -> &'static [&'static str] {
        match self {
            VsCode => &["servers"],
            Grok => &["mcp_servers"],
            OpenCode => &["mcp", "servers"],
            _ => &["mcpServers"],
        }
    }

    fn shape(self, mut server: Value) -> Value {
        let local = server["command"].is_string();
        let map = server.as_object_mut().unwrap();
        map.shift_remove("type");
        match self {
            Shared if !local => server["type"] = json!("http"),
            VsCode => server["type"] = json!(if local { "stdio" } else { "http" }),
            OpenCode if local => {
                let mut cmd = vec![map.shift_remove("command").unwrap()];
                cmd.extend(map.shift_remove("args").and_then(|a| a.as_array().cloned()).unwrap_or_default());
                let env = map.shift_remove("env").unwrap_or(json!({}));
                server = json!({"type":"local","command":cmd,"environment":env});
            }
            OpenCode => server["type"] = json!("remote"),
            Antigravity if !local => server["serverUrl"] = map.shift_remove("url").unwrap(),
            _ => {}
        }
        server
    }
}

impl ModeAdapter for Format {
    fn project_ids(&self) -> &'static [&'static str] {
        match self {
            Shared => &["copilot", "muse"],
            VsCode => &["vscode"],
            Cursor => &["cursor"],
            Grok => &["grok"],
            OpenCode => &["opencode"],
            Antigravity => &["antigravity"],
            Pi => &["pi"],
        }
    }
    fn id(&self) -> &'static str {
        self.project_ids()[0]
    }
    fn settings(&self) -> Option<OwnedFile> {
        let rel = whystack_providers::agents::adapters::agent(self.id())?.project_files[usize::from(*self == Pi)];
        Some(OwnedFile { rel, remove_empty: false, prune: usize::from(rel.contains('/')) })
    }
    fn apply(&self, ctx: &mut Ctx, job: &ModeJob, row: &mut ProjectMode) -> Result<(), String> {
        if *self == OpenCode
            && !ctx.view.exists(&job.dir.join("opencode.json"))
            && !absent(&job.dir.join("opencode.jsonc"))
        {
            let reason = "whystack cannot keep comments in opencode.jsonc";
            ctx.say(format!("warning: OpenCode skips this mode because {reason}"));
            row.set(self.id(), "note", reason);
            return Ok(());
        }
        project_skills::apply(ctx, job, row, self.id())?;
        let switches = self.switches(ctx, job, row)?;
        if !switches && job.servers.keys().all(|n| job.mcp_off.contains(n)) {
            return Ok(());
        }
        let file = self.settings().unwrap().checked_path(job.dir)?;
        let made = !ctx.view.exists(&file);
        let have = ctx.read_json(&file)?.unwrap_or(json!({}));
        let mut existing = &have;
        for name in self.root() {
            if !existing.is_object() {
                return Err(format!("invalid MCP settings in {}", short(&file)));
            }
            let Some(next) = existing.get(*name) else { break };
            existing = next;
        }
        let path: Vec<_> = self.root().iter().map(|s| s.to_string()).collect();
        let current = json_paths::get(&have, &path);
        if current.is_some_and(|v| !v.is_object()) {
            return Err(format!("invalid MCP settings in {}", short(&file)));
        }
        let mut add = Map::new();
        let mut list = vec![];
        let mut paths = vec![];
        for (name, raw) in job.servers {
            if job.mcp_off.contains(name) {
                continue;
            }
            let (server, vars) = match references::prepare(*self, job.agents.on("muse"), name, raw.clone()) {
                Ok(found) => found,
                Err(e) => {
                    ctx.say(format!("warning: {e}, so whystack leaves it out of {}", short(&file)));
                    continue;
                }
            };
            let skip = *self == Antigravity && !vars.is_empty();
            let present = current.is_some_and(|v| v.get(name).is_some());
            if skip {
                ctx.say(format!("Antigravity cannot read secrets from the environment, so whystack skips {name}"));
            } else if !present {
                let mut at = path.clone();
                at.push(name.clone());
                paths.push(at);
                let mut entry = self.shape(server);
                if *self == Shared && job.agents.on("copilot") && !job.agents.on("muse") && entry["command"].is_string()
                {
                    entry["type"] = json!("local");
                    entry["tools"] = json!(["*"]);
                }
                add.insert(name.clone(), entry);
            }
            list.push(json!({"name":name,"vars":vars,"skipped":skip,"existing":present}));
        }
        if switches {
            for name in job.mcp_off {
                let existing = current.and_then(|v| v.get(name));
                let mut at = path.clone();
                at.push(name.clone());
                let (field, value) = if matches!(self, Pi | Grok) { ("enabled", false) } else { ("disabled", true) };
                if let Some(server) = existing {
                    if !server.is_object() || server.get(field).is_some_and(|v| !v.is_boolean()) {
                        return Err(format!("invalid MCP settings for {name} in {}", short(&file)));
                    }
                    if server[field] == value {
                        continue;
                    }
                    at.push(field.to_string());
                    add.insert(name.clone(), json!({field:value}));
                } else {
                    let mut entry = json!({field:value});
                    if *self == Grok {
                        let Some((transport, target)) = grok_transport(job, name) else {
                            ctx.say(format!(
                                "warning: Grok Build cannot turn off {name} without a project command or URL"
                            ));
                            row.set(
                                self.id(),
                                "skippedOff",
                                [row.list(self.id(), "skippedOff"), vec![name.clone()]].concat(),
                            );
                            continue;
                        };
                        entry[transport] = target;
                    }
                    add.insert(name.clone(), entry);
                }
                paths.push(at);
            }
        }
        row.set(self.id(), "servers", list);
        if !add.is_empty() {
            let mut keys = json!({});
            json_paths::set(&mut keys, &path, Value::Object(add));
            let mut old = write_paths(ctx, &file, &keys, None, &paths)?;
            for (entry, at) in old.as_array_mut().into_iter().flatten().zip(&paths) {
                for n in 1..at.len() {
                    if json_paths::get(&have, &at[..n]) == Some(&json!({})) {
                        entry["emptyParent"] = json!(at[..n]);
                    }
                }
            }
            project_lists::record(ctx, row, self.id(), &file, made, old);
        }
        Ok(())
    }
}
