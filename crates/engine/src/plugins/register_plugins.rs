use super::adapters::{Register, registrars};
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

pub(in crate::plugins) fn act<X: Default>(ctx: &mut Ctx<X>, program: &str, args: &[&str]) -> bool {
    ctx.act(Act::Run {
        program: program.into(),
        args: args.iter().map(|a| a.to_string()).collect(),
        dir: None,
        stdin: None,
    })
}

pub(in crate::plugins) fn same_dir(a: &str, b: &Path) -> bool {
    fs::canonicalize(a).is_ok_and(|p| p == b)
}

pub fn register<X: Default>(ctx: &mut Ctx<X>, only: Option<&[String]>) -> Result<(), String> {
    let market = ctx.env.market();
    let repo = ctx.env.repo().to_path_buf();
    let core = ctx.env.stack.role_plugin("core").unwrap_or_default();
    let mut list: Vec<(String, String)> = ctx
        .env
        .stack
        .plugins()
        .iter()
        .filter_map(|p| {
            let source = p.get("source")?.as_str()?;
            let name = p.get("name")?.as_str()?;
            ((source.starts_with("./roles/") || source.starts_with("./plugin-registry/")) && name != core)
                .then(|| (name.to_string(), source.to_string()))
        })
        .collect();
    if let Some(only) = only {
        list.retain(|(n, _)| only.contains(n));
    }
    let names: Vec<String> = list.iter().map(|(n, _)| n.clone()).collect();
    let hashes = ctx.env.plugin_hashes();
    let on = ctx.env.agents();
    let agents: Vec<_> = registrars::<X>().into_iter().filter(|(id, _)| on.on(id)).collect();
    let mut now = BTreeMap::new();
    let mut changed_in: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut changed = Vec::new();
    for (name, source) in &list {
        let sum = plugin_hash(&repo.join(source));
        let mut any = false;
        for (agent, _) in &agents {
            let old = ctx.state_file(&hashes.join(format!("{agent}.{market}.{name}")));
            if old.map(|t| t.trim().to_string()) != Some(sum.clone()) {
                changed_in.entry(agent).or_default().push(name.clone());
                any = true;
            }
        }
        if any {
            changed.push(name.clone());
        }
        now.insert(name.clone(), sum);
    }
    let (mut ran, mut skipped) = (Vec::new(), false);
    for (agent, register) in agents {
        if run_program::find(agent).is_none() {
            continue;
        }
        let job = Register {
            market: &market,
            repo: &repo,
            names: &names,
            changed: changed_in.get(agent).map_or(&[], Vec::as_slice),
        };
        if register(ctx, &job)? {
            skipped = true;
        } else {
            ran.push(agent);
        }
    }
    for name in &names {
        let sum = format!("{}\n", now.get(name).cloned().unwrap_or_default());
        for agent in &ran {
            ctx.state_files.insert(hashes.join(format!("{agent}.{market}.{name}")), Some(sum.clone()));
        }
        if !skipped {
            ctx.state_files.insert(hashes.join(format!("{market}.{name}")), Some(sum));
        }
    }
    if !changed.is_empty() {
        let verb = if ctx.dry { "would install" } else { "installed" };
        ctx.say(format!("{verb} the plugins that changed: {}", changed.join(" ")));
    }
    if skipped {
        return Err("skipped".into());
    }
    Ok(())
}
