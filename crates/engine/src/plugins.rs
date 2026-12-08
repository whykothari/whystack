use super::*;
use std::os::unix::fs::PermissionsExt;

fn files_in(root: &Path, at: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(at) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if entry.file_name() != "node_modules" {
                files_in(root, &path, out);
            }
        } else if kind.is_file()
            && let Ok(rel) = path.strip_prefix(root)
        {
            out.push(format!("./{}", rel.display()));
        }
    }
}

pub fn plugin_hash(dir: &Path) -> String {
    let mut files = Vec::new();
    files_in(dir, dir, &mut files);
    files.sort();
    let mut all = String::new();
    for f in files {
        let path = dir.join(&f[2..]);
        let exec = fs::metadata(&path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
        let sum = fs::read(&path).map(|b| whystack_base::file_hash::sha1(&b)).unwrap_or_default();
        all.push_str(&format!("{} {sum}  {f}\n", if exec { "x" } else { "-" }));
    }
    whystack_base::file_hash::sha1(all.as_bytes())
}

pub(super) fn run_text(program: &str, args: &[&str]) -> String {
    run_program::run(Spec::new(program).args(args))
        .ok()
        .filter(|o| o.ok)
        .map(|o| o.stdout)
        .unwrap_or_default()
}

pub(super) fn act<X: Default>(ctx: &mut Ctx<X>, program: &str, args: &[&str]) -> bool {
    ctx.act(Act::Run {
        program: program.into(),
        args: args.iter().map(|a| a.to_string()).collect(),
        dir: None,
        stdin: None,
    })
}

fn same_dir(a: &str, b: &Path) -> bool {
    fs::canonicalize(a).is_ok_and(|p| p == b)
}

pub fn register<X: Default>(ctx: &mut Ctx<X>, only: Option<&[String]>) -> Result<(), String> {
    let market = ctx.env.market();
    let repo = ctx.env.repo().to_path_buf();
    let repo_text = repo.display().to_string();
    let core = ctx.env.stack.role_plugin("core").unwrap_or_default();
    let mut list: Vec<(String, String)> = ctx
        .env
        .stack
        .plugins()
        .iter()
        .filter_map(|p| {
            let source = p.get("source")?.as_str()?;
            let name = p.get("name")?.as_str()?;
            ((source.starts_with("./roles/") || source.starts_with("./tools/")) && name != core)
                .then(|| (name.to_string(), source.to_string()))
        })
        .collect();
    if let Some(only) = only {
        list.retain(|(n, _)| only.contains(n));
    }
    let names: Vec<String> = list.iter().map(|(n, _)| n.clone()).collect();
    let hashes = ctx.env.plugin_hashes();
    let mut now = BTreeMap::new();
    let (mut changed_claude, mut changed_codex, mut changed) = (vec![], vec![], vec![]);
    for (name, source) in &list {
        let sum = plugin_hash(&repo.join(source));
        let old = |tool: &str| ctx.state_file(&hashes.join(format!("{tool}.{market}.{name}")));
        let c = old("claude").map(|t| t.trim().to_string()) != Some(sum.clone());
        let x = old("codex").map(|t| t.trim().to_string()) != Some(sum.clone());
        if c {
            changed_claude.push(name.clone());
        }
        if x {
            changed_codex.push(name.clone());
        }
        if c || x {
            changed.push(name.clone());
        }
        now.insert(name.clone(), sum);
    }
    let (mut claude_skip, mut codex_skip, mut ran_claude, mut ran_codex) = (false, false, false, false);
    if run_program::find("claude").is_some() {
        let markets: Value = serde_json::from_str(&run_text("claude", &["plugin", "marketplace", "list", "--json"])).unwrap_or(json!([]));
        let source = markets
            .as_array()
            .into_iter()
            .flatten()
            .find(|m| m["name"] == market.as_str())
            .map(|m| m["path"].as_str().or(m["source"].as_str()).unwrap_or("").to_string())
            .unwrap_or_default();
        if source.is_empty() {
            act(ctx, "claude", &["plugin", "marketplace", "add", &repo_text]);
        } else if !same_dir(&source, &repo) {
            ctx.say(format!("claude has a marketplace named {market} from {source}, not from {repo_text}, so whystack leaves it and installs no plugins in Claude. Remove it with: claude plugin marketplace remove {market}"));
            claude_skip = true;
        } else {
            act(ctx, "claude", &["plugin", "marketplace", "update", &market]);
        }
        let have: Value = serde_json::from_str(&run_text("claude", &["plugin", "list", "--json"])).unwrap_or(json!([]));
        let have: Vec<String> = have.as_array().into_iter().flatten().filter_map(|p| p["id"].as_str().map(str::to_string)).collect();
        ran_claude = !claude_skip;
        for name in names.iter().filter(|_| !claude_skip) {
            let id = format!("{name}@{market}");
            if have.contains(&id) {
                if !changed_claude.contains(name) {
                    continue;
                }
                act(ctx, "claude", &["plugin", "uninstall", &id, "--scope", "user"]);
            }
            act(ctx, "claude", &["plugin", "install", &id, "--scope", "user"]);
        }
        let file = ctx.env.home.join(".claude/settings.json");
        let mut value = ctx.read_json(&file)?.unwrap_or(json!({}));
        if !ctx.view.exists(&file) {
            ctx.view.write_mode(&file, "{}\n", 0o644)?;
        }
        if !claude_skip {
            for name in &names {
                let key = vec!["enabledPlugins".to_string(), format!("{name}@{market}")];
                json_paths::set(&mut value, &key, json!(false));
                ctx.view.keep(&file, key);
            }
            ctx.write_json(&file, &value)?;
        }
    }
    if run_program::find("codex").is_some() {
        let agents = repo.join(".agents/plugins/marketplace.json");
        if agents.is_file() && whystack_stack::stack_files::read_json(&agents).ok().and_then(|v| v["name"].as_str().map(str::to_string)) != Some(market.clone()) {
            ctx.say(format!("the Codex marketplace of the stack has another name than the Claude one, {market}, so whystack installs no plugins in Codex. Give both one name"));
            codex_skip = true;
        }
        let source = run_text("codex", &["plugin", "marketplace", "list"])
            .lines()
            .find_map(|l| {
                let mut parts = l.splitn(2, [' ', '\t']);
                (parts.next() == Some(market.as_str())).then(|| parts.next().unwrap_or("").trim_start().to_string())
            })
            .unwrap_or_default();
        if codex_skip {
        } else if source.is_empty() {
            act(ctx, "codex", &["plugin", "marketplace", "add", &repo_text]);
        } else if !same_dir(&source, &repo) {
            ctx.say(format!("codex has a marketplace named {market} from {source}, not from {repo_text}, so whystack leaves it and installs no plugins in Codex. Remove it with: codex plugin marketplace remove {market}"));
            codex_skip = true;
        }
        let file = whystack_providers::agents::adapters::codex::codex_config(&ctx.env.home);
        let have = ctx.read_json(&file)?.unwrap_or(json!({}));
        ran_codex = !codex_skip;
        for name in names.iter().filter(|_| !codex_skip) {
            let id = format!("{name}@{market}");
            if !have["plugins"][&id].is_null() {
                if !changed_codex.contains(name) {
                    continue;
                }
                act(ctx, "codex", &["plugin", "remove", &id]);
            }
            act(ctx, "codex", &["plugin", "add", &id]);
        }
        if !codex_skip {
            let mut cfg = ctx.read_json(&file)?.unwrap_or(json!({}));
            for name in &names {
                let key = vec!["plugins".to_string(), format!("{name}@{market}")];
                json_paths::set(&mut cfg, &key, json!({ "enabled": false }));
                ctx.view.keep(&file, key);
            }
            ctx.write_json(&file, &cfg)?;
        }
    }
    for name in &names {
        let sum = format!("{}\n", now.get(name).cloned().unwrap_or_default());
        if ran_claude {
            ctx.state_files.insert(hashes.join(format!("claude.{market}.{name}")), Some(sum.clone()));
        }
        if ran_codex {
            ctx.state_files.insert(hashes.join(format!("codex.{market}.{name}")), Some(sum.clone()));
        }
        if !claude_skip && !codex_skip {
            ctx.state_files.insert(hashes.join(format!("{market}.{name}")), Some(sum));
        }
    }
    if !changed.is_empty() {
        let verb = if ctx.dry { "would install" } else { "installed" };
        ctx.say(format!("{verb} the plugins that changed: {}", changed.join(" ")));
    }
    if claude_skip || codex_skip {
        return Err("skipped".into());
    }
    Ok(())
}
