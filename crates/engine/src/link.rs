use super::*;

fn owned_keys(harness: &str) -> Vec<Vec<String>> {
    let list: &[&[&str]] = match harness {
        "claude" => &[&["skillOverrides"]],
        _ => &[
            &["features", "network_proxy", "domains"],
            &["desktop", "open-in-target-preferences"],
        ],
    };
    list.iter()
        .map(|p| p.iter().map(|s| s.to_string()).collect())
        .collect()
}

fn union_keys(harness: &str, prefs: &Value) -> Vec<Vec<String>> {
    let mut list = Vec::new();
    if harness == "claude" {
        list.push(vec!["autoMode".to_string(), "soft_deny".to_string()]);
    }
    for k in prefs["hooks"].as_object().into_iter().flatten().map(|(k, _)| k) {
        list.push(vec!["hooks".to_string(), k.clone()]);
    }
    list
}

fn union(a: &Value, b: &Value) -> Value {
    let mut out: Vec<Value> = Vec::new();
    for x in a.as_array().into_iter().flatten().chain(b.as_array().into_iter().flatten()) {
        if !out.contains(x) {
            out.push(x.clone());
        }
    }
    Value::Array(out)
}

pub fn merged(have: &Value, prefs: &Value, harness: &str) -> Value {
    let mut out = json_paths::merge(have, prefs);
    for k in owned_keys(harness) {
        if let Some(v) = json_paths::get(prefs, &k).filter(|v| !v.is_null()) {
            json_paths::set(&mut out, &k, v.clone());
        }
    }
    for k in union_keys(harness, prefs) {
        if let Some(v) = json_paths::get(prefs, &k).filter(|v| !v.is_null()) {
            let old = json_paths::get(have, &k).cloned().unwrap_or(json!([]));
            json_paths::set(&mut out, &k, union(&old, v));
        }
    }
    out
}

fn pick(value: &Value, by: &Value) -> Value {
    match (by, value) {
        (Value::Object(p), Value::Object(d)) => Value::Object(
            p.iter()
                .map(|(k, sub)| (k.clone(), d.get(k).map_or(Value::Null, |v| pick(v, sub))))
                .collect(),
        ),
        (Value::Object(p), _) => Value::Object(p.keys().map(|k| (k.clone(), Value::Null)).collect()),
        _ => value.clone(),
    }
}

fn view_of(src: &Value, prefs: &Value, harness: &str) -> Value {
    let mut out = pick(src, prefs);
    for k in owned_keys(harness) {
        if json_paths::get(prefs, &k).is_some_and(|v| !v.is_null()) {
            json_paths::set(&mut out, &k, json_paths::get(src, &k).cloned().unwrap_or(Value::Null));
        }
    }
    out
}

pub fn unpack(ctx: &mut Ctx, harness: &str, device: &Path, write: bool) -> Result<(), String> {
    let prefs = ctx.env.stack.stack_prefs(harness)?;
    let have = ctx.read_json(device)?.unwrap_or(json!({}));
    let want = merged(&have, &prefs, harness);
    if have == want {
        return Ok(());
    }
    ctx.raw("");
    ctx.say(format!("{} differs from agents/stack.toml:", short(device)));
    let seen = modediff::Seen {
        old_name: String::new(),
        new_name: String::new(),
        path: String::new(),
        text: None,
        context: 3,
    };
    let a = pretty(&view_of(&have, &prefs, harness));
    let b = pretty(&view_of(&want, &prefs, harness));
    let (diff, _, _) = modediff::unified(&seen, Some(&a), Some(&b));
    for line in diff.lines().skip(2) {
        ctx.raw(line);
    }
    if !write {
        return Ok(());
    }
    ctx.write_json(device, &want)?;
    ctx.log_change(device, "repo->device", "unpacked agents/stack.toml");
    Ok(())
}

fn place(ctx: &mut Ctx, want: &mut Vec<PathBuf>, src: PathBuf, dst: PathBuf) {
    if !src.exists() {
        return;
    }
    want.push(dst.clone());
    if fs::read_link(&dst).is_ok_and(|t| t == src) {
        return;
    }
    ctx.act(Act::Link { src, dst });
}

fn link_roots(ctx: &Ctx) -> Vec<String> {
    let repo = ctx.env.repo().display().to_string();
    let mut roots = vec![format!("{repo}/")];
    let saved = fs::read_to_string(ctx.env.home.join(".config/whystack/repo"))
        .ok()
        .and_then(|t| t.lines().next().map(str::to_string))
        .unwrap_or_default();
    let clone = ctx
        .env
        .bin
        .as_ref()
        .and_then(|b| b.parent())
        .and_then(project::git_top)
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let home_dir = whystack_stack::find_stack::whystack_home().map(|p| p.display().to_string()).unwrap_or_default();
    for root in [saved, clone, home_dir] {
        let root = match root.strip_prefix('~') {
            Some(rest) => format!("{}{rest}", ctx.env.home.display()),
            None => root,
        };
        if root.is_empty() || !Path::new(&root).is_dir() {
            continue;
        }
        roots.push(format!("{root}/"));
        if let Some(real) = project::canon(Path::new(&root)) {
            roots.push(format!("{}/", real.display()));
        }
    }
    roots
}

fn stale_links(ctx: &mut Ctx, want: &[PathBuf]) -> usize {
    let roots = link_roots(ctx);
    let repo = format!("{}/", ctx.env.repo().display());
    let mut removed = 0;
    for dir in [".agents/skills", ".claude/skills", ".claude/output-styles", ".codex/skills"] {
        let Ok(entries) = fs::read_dir(ctx.env.home.join(dir)) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for entry in paths {
            let Ok(target) = fs::read_link(&entry) else {
                continue;
            };
            if want.contains(&entry) {
                continue;
            }
            let t = target.display().to_string();
            let root = ["/stack/", "/roles/", "/tools/"]
                .iter()
                .find_map(|cut| t.find(cut).map(|i| t[..i].to_string()))
                .unwrap_or_default();
            if (!root.is_empty() && roots.contains(&format!("{root}/"))) || t.starts_with(&repo) {
                ctx.act(Act::Unlink { path: entry });
                removed += 1;
            } else if !entry.exists() {
                ctx.act(Act::Unlink { path: entry });
            }
        }
    }
    removed
}

fn places(ctx: &Ctx) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let root = ctx.env.repo().to_path_buf();
    let home = ctx.env.home.clone();
    let a = |p: &str| root.join(p);
    let h = |p: &str| home.join(p);
    let mut out = vec![
        (a("agents/AGENTS.md"), h(".agents/AGENTS.md")),
        (a("agents/AGENTS.md"), h(".codex/AGENTS.md")),
        (a("agents/claude/CLAUDE.md"), h(".claude/CLAUDE.md")),
        (a("agents/styles"), h(".agents/styles")),
    ];
    for style in whystack_stack::stack_files::names_in(&a("agents/styles")).into_iter().filter(|s| s.ends_with(".md")) {
        out.push((a(&format!("agents/styles/{style}")), h(&format!(".claude/output-styles/{style}"))));
    }
    let roles: Vec<String> = if root.join("roles/core").is_dir() { vec!["core".into()] } else { vec![] };
    let mut names = Vec::new();
    for skill in ctx.env.stack.role_skills(&roles) {
        let name = skill.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if names.contains(&name) {
            return Err(format!("two skills are named {name}"));
        }
        names.push(name.clone());
        out.push((skill.clone(), h(&format!(".agents/skills/{name}"))));
        out.push((skill, h(&format!(".claude/skills/{name}"))));
    }
    out.push((a("agents/claude/statusline.sh"), h(".claude/statusline.sh")));
    out.push((a("agents/claude/keybindings.json"), h(".claude/keybindings.json")));
    out.push((a("agents/claude/hooks/privacy-guard.py"), h(".claude/hooks/privacy-guard.py")));
    Ok(out)
}

pub fn run(ctx: &mut Ctx, dry: bool) -> Result<bool, String> {
    let home = ctx.env.home.clone();
    if dry {
        unpack(ctx, "claude", &home.join(".claude/settings.json"), false)?;
        unpack(ctx, "codex", &home.join(".codex/config.toml"), false)?;
        return Ok(true);
    }
    let root = ctx.env.repo().to_path_buf();
    let mut want = Vec::new();
    for (src, dst) in places(ctx)? {
        place(ctx, &mut want, src, dst);
    }
    if let Some(bin) = ctx.env.bin.clone() {
        if let Some(mcp) = whystack_stack::find_stack::clone_mcp(&bin) {
            place(ctx, &mut want, mcp, home.join(".local/bin/whystack-mcp"));
        }
        place(ctx, &mut want, bin, home.join(".local/bin/whystack"));
    }
    unpack(ctx, "claude", &home.join(".claude/settings.json"), true)?;
    unpack(ctx, "codex", &home.join(".codex/config.toml"), true)?;
    let plugins_ok = plugins::register(ctx, None).is_ok();
    own_plugin::install(ctx)?;
    if root.join("agents/claude/hooks/privacy-guard.py").exists() && !home.join(".claude/hooks/private-terms.txt").is_file() {
        ctx.say("add your private terms to ~/.claude/hooks/private-terms.txt, one per line, so the privacy guard can find them");
    }
    let removed = stale_links(ctx, &want);
    if removed > 0 {
        ctx.say(format!("removed {removed} links that whystack no longer wants, such as role skills. This computer holds core only"));
    }
    Ok(plugins_ok)
}

pub fn unlink(ctx: &mut Ctx) -> Result<bool, String> {
    let mut seen = Vec::new();
    for (src, dst) in places(ctx)? {
        if fs::read_link(&dst).is_ok_and(|t| t == src) && !seen.contains(&dst) {
            ctx.act(Act::Unlink { path: dst.clone() });
            seen.push(dst);
        }
    }
    let removed = seen.len() + stale_links(ctx, &seen);
    ctx.say(format!("removed {removed} links from the agent folders to the stack"));
    Ok(true)
}

pub fn place_now(src: &Path, dst: &Path, state: &Path, say: &mut Vec<Line>) -> Result<(), String> {
    if fs::read_link(dst).is_ok_and(|t| t == src) {
        return Ok(());
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let meta = fs::symlink_metadata(dst);
    if meta.as_ref().is_ok_and(|m| m.file_type().is_symlink()) {
        fs::remove_file(dst).map_err(|e| e.to_string())?;
    } else if meta.is_ok() {
        let home = whystack_stack::find_stack::home().unwrap_or_default();
        let rel = dst.strip_prefix(&home).unwrap_or(dst);
        let stamp = run_program::run_ok(Spec::new("date").arg("+%Y%m%d-%H%M%S")).unwrap_or_default();
        let backup = state.join("backup").join(stamp.trim()).join(rel);
        if let Some(parent) = backup.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::rename(dst, &backup).map_err(|e| e.to_string())?;
        say.push(Line::Say(format!("moved {} to {}", dst.display(), backup.display())));
    }
    std::os::unix::fs::symlink(src, dst).map_err(|e| format!("cannot link {}: {e}", dst.display()))
}
