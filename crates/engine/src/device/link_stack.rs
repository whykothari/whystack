use super::adapters::{self, DeviceAdapter, links, skill_lists};
use super::*;

fn keys(list: &[&[&str]]) -> Vec<Vec<String>> {
    list.iter().map(|p| p.iter().map(|s| s.to_string()).collect()).collect()
}

fn hook_keys(prefs: &Value) -> Vec<Vec<String>> {
    prefs["hooks"].as_object().into_iter().flatten().map(|(k, _)| vec!["hooks".to_string(), k.clone()]).collect()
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

pub fn merged(have: &Value, prefs: &Value, agent: &dyn DeviceAdapter) -> Value {
    let mut out = json_paths::merge(have, prefs);
    for k in keys(agent.owned_keys()) {
        if let Some(v) = json_paths::get(prefs, &k).filter(|v| !v.is_null()) {
            json_paths::set(&mut out, &k, v.clone());
        }
    }
    for k in hook_keys(prefs) {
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
            p.iter().map(|(k, sub)| (k.clone(), d.get(k).map_or(Value::Null, |v| pick(v, sub)))).collect(),
        ),
        (Value::Object(p), _) => Value::Object(p.keys().map(|k| (k.clone(), Value::Null)).collect()),
        _ => value.clone(),
    }
}

fn view_of(src: &Value, prefs: &Value, agent: &dyn DeviceAdapter) -> Value {
    let mut out = pick(src, prefs);
    for k in keys(agent.owned_keys()) {
        if json_paths::get(prefs, &k).is_some_and(|v| !v.is_null()) {
            json_paths::set(&mut out, &k, json_paths::get(src, &k).cloned().unwrap_or(Value::Null));
        }
    }
    out
}

pub fn unpack(ctx: &mut Ctx, agent: &dyn DeviceAdapter, write: bool) -> Result<(), String> {
    let file = agent.settings(&ctx.env.home);
    let device = file.as_path();
    let prefs = json_paths::merge(&ctx.env.stack.stack_prefs(agent.id())?, &ctx.env.stack.stack_hooks(agent.id())?);
    let have = ctx.read_json(device)?.unwrap_or(json!({}));
    let want = merged(&have, &prefs, agent);
    if have == want {
        return Ok(());
    }
    ctx.raw("");
    ctx.say(format!("{} differs from agents/stack.toml:", short(device)));
    let seen = mode::mode_diff::Seen {
        old_name: String::new(),
        new_name: String::new(),
        path: String::new(),
        text: None,
        context: 3,
    };
    let a = pretty(&view_of(&have, &prefs, agent));
    let b = pretty(&view_of(&want, &prefs, agent));
    let (diff, _, _) = mode::mode_diff::unified(&seen, Some(&a), Some(&b));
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

fn place(ctx: &mut Ctx, want: &mut Vec<PathBuf>, src: PathBuf, dst: PathBuf) -> bool {
    if !src.exists() {
        return false;
    }
    want.push(dst.clone());
    if !fs::read_link(&dst).is_ok_and(|t| t == src) {
        ctx.act(Act::Link { src, dst });
    }
    true
}

fn link_roots(ctx: &Ctx) -> Vec<String> {
    let repo = ctx.env.repo().display().to_string();
    let mut roots = vec![format!("{repo}/")];
    let clone = ctx
        .env
        .bin
        .as_ref()
        .and_then(|b| b.parent())
        .and_then(project::git_top)
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let home_dir = whystack_stack::find_stack::whystack_home().map(|p| p.display().to_string()).unwrap_or_default();
    for root in [clone, home_dir] {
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

fn stale_links(ctx: &mut Ctx, want: &[PathBuf], off: &[PathBuf]) -> Result<usize, String> {
    let roots = link_roots(ctx);
    let repo = format!("{}/", ctx.env.repo().display());
    let kept = |p: &Path| want.iter().any(|w| w == p) || off.iter().any(|o| p.starts_with(o));
    let mut gone: Vec<PathBuf> = device_state::owned_links(&ctx.db)?
        .into_iter()
        .filter(|(path, target)| !kept(path) && fs::read_link(path).is_ok_and(|t| &t == target))
        .map(|(path, _)| path)
        .collect();
    for dir in links::SCAN {
        let Ok(entries) = fs::read_dir(ctx.env.home.join(dir)) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for entry in paths {
            let Ok(target) = fs::read_link(&entry) else {
                continue;
            };
            if kept(&entry) || gone.contains(&entry) {
                continue;
            }
            let t = target.display().to_string();
            let root = ["/stack/", "/roles/", "/plugins/", "/skills/", "/hooks/", "/mods/", "/output-styles/"]
                .iter()
                .find_map(|cut| t.find(cut).map(|i| t[..i].to_string()))
                .unwrap_or_default();
            if (!root.is_empty() && roots.contains(&format!("{root}/"))) || t.starts_with(&repo) {
                gone.push(entry);
            }
        }
    }
    for path in &gone {
        ctx.act(Act::Unlink { path: path.clone() });
    }
    Ok(gone.len())
}

fn places(ctx: &Ctx) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let h = |p: &str| ctx.env.home.join(p);
    let mut out = links::destinations(ctx.env.repo(), &ctx.env.home);
    let roles: Vec<String> = if ctx.env.stack.config_of("core").is_some() { vec!["core".into()] } else { vec![] };
    let mut names = Vec::new();
    for skill in ctx.env.stack.role_skills(&roles) {
        let name = skill.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if names.contains(&name) {
            return Err(format!("two skills are named {name}"));
        }
        names.push(name.clone());
        out.push((skill.clone(), h(&format!(".agents/skills/{name}"))));
        out.push((skill, h(links::EXTRA_SKILLS).join(name)));
    }
    Ok(out)
}

pub fn run(ctx: &mut Ctx, dry: bool) -> Result<bool, String> {
    let home = ctx.env.home.clone();
    let agents = ctx.env.agents();
    let off = links::off(&home, &agents);
    let mut want = Vec::new();
    let mut owned = BTreeMap::new();
    for (src, dst) in places(ctx)?.into_iter().filter(|(_, dst)| !off.iter().any(|o| dst.starts_with(o))) {
        if place(ctx, &mut want, src.clone(), dst.clone()) {
            owned.insert(dst, src);
        }
    }
    if let Some(bin) = ctx.env.bin.clone() {
        if let Some(mcp) = whystack_stack::find_stack::clone_mcp(&bin) {
            place(ctx, &mut want, mcp, home.join(".local/bin/whystack-mcp"));
        }
        place(ctx, &mut want, bin, home.join(".local/bin/whystack"));
    }
    let removed = stale_links(ctx, &want, &off)?;
    for agent in adapters::all().iter().filter(|a| agents.on(a.id())) {
        unpack(ctx, *agent, !dry)?;
    }
    skill_lists::sync(ctx, Some(&agents), dry)?;
    if dry {
        for act in std::mem::take(&mut ctx.acts) {
            ctx.say(format!("would {}", act.shown()));
        }
        return Ok(true);
    }
    let plugins_ok = plugins::register(ctx, None).is_ok();
    if adapters::all().iter().any(|a| agents.on(a.id())) {
        own_plugin::install(ctx)?;
    }
    links::privacy_notice(ctx, &agents);
    if removed > 0 {
        ctx.say(format!(
            "removed {removed} links that whystack no longer wants, such as role skills. This computer holds core only"
        ));
    }
    let kept: Vec<(PathBuf, PathBuf)> = device_state::owned_links(&ctx.db)?
        .into_iter()
        .filter(|(path, target)| {
            off.iter().any(|o| path.starts_with(o)) && fs::read_link(path).is_ok_and(|t| &t == target)
        })
        .collect();
    owned.extend(kept);
    ctx.domain.links = Some(owned);
    Ok(plugins_ok)
}

pub fn unlink(ctx: &mut Ctx) -> Result<bool, String> {
    skill_lists::sync(ctx, None, false)?;
    let mut seen = Vec::new();
    for (src, dst) in places(ctx)? {
        if fs::read_link(&dst).is_ok_and(|t| t == src) && !seen.contains(&dst) {
            ctx.act(Act::Unlink { path: dst.clone() });
            seen.push(dst);
        }
    }
    let removed = seen.len() + stale_links(ctx, &seen, &[])?;
    ctx.say(format!("removed {removed} links from the agent folders to the stack"));
    ctx.domain.links = Some(BTreeMap::new());
    Ok(true)
}

#[derive(Clone, Debug)]
pub struct Link {
    pub dry: bool,
}

impl Job for Link {
    type State = DeviceState;

    fn kind(&self) -> &'static str {
        "link"
    }

    fn history(&self) -> &'static str {
        HISTORY
    }

    fn settles(&self) -> bool {
        !self.dry
    }

    fn run(&self, ctx: &mut Ctx, _applying: bool) -> Result<(bool, Vec<String>), String> {
        versions::say_pending(ctx);
        if !self.dry && whystack_stack::registry::on(&ctx.env.stack.root) {
            whystack_stack::registry::refresh(&ctx.env.stack, &[])?;
        }
        run(ctx, self.dry).map(|ok| (ok, Vec::new()))
    }
}

#[derive(Clone, Debug)]
pub struct Unlink;

impl Job for Unlink {
    type State = DeviceState;

    fn kind(&self) -> &'static str {
        "unlink"
    }

    fn history(&self) -> &'static str {
        HISTORY
    }

    fn run(&self, ctx: &mut Ctx, _applying: bool) -> Result<(bool, Vec<String>), String> {
        unlink(ctx).map(|ok| (ok, Vec::new()))
    }
}
