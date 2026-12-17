use crate::terminal::{columns, confirm, fail, say};
use std::process::ExitCode;
use whystack_engine::registries::{self, Removed};

const USAGE: &str = "use: whystack registry list | add <owner/repo or git URL> [--ref <ref>] [--name <name>] | remove <name> [--yes] | update [name]";

fn list() -> Result<(), String> {
    let value: serde_json::Value = serde_json::from_str(&registries::list_json()?).map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    for r in value["registries"].as_array().into_iter().flatten() {
        let count = |kind: &str| {
            let own = |e: &&serde_json::Value| e["kind"] == kind && e["from"].is_null();
            r["entries"].as_array().map_or(0, |all| all.iter().filter(own).count())
        };
        let name = r["name"].as_str().unwrap_or_default();
        let held = if r["commit"].is_string() {
            format!("{} plugins, {} skills, {} MCP servers", count("plugin"), count("skill"), count("mcp"))
        } else {
            "no copy yet, run whystack registry update".to_string()
        };
        rows.push(vec![name.to_string(), held, r["source"].as_str().unwrap_or_default().to_string()]);
        if let Some(e) = r["error"].as_str() {
            errors.push(format!("warning: the last update of {name} failed: {e}"));
        }
    }
    print!("{}", columns(&rows));
    errors.iter().for_each(|e| say(e));
    Ok(())
}

fn add(args: &[String]) -> Result<(), String> {
    let (mut place, mut git_ref, mut name) = (None, None, None);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--ref" => git_ref = Some(rest.next().ok_or(USAGE)?.as_str()),
            "--name" => name = Some(rest.next().ok_or(USAGE)?.as_str()),
            other if other.starts_with('-') || place.is_some() => return Err(USAGE.to_string()),
            other => place = Some(other),
        }
    }
    let row = registries::add(place.ok_or(USAGE)?, git_ref, name)?;
    say(&format!("added the registry {}", row.name));
    if row.marketplace {
        say("run whystack link, so Claude can install its plugins");
    }
    Ok(())
}

fn remove(args: &[String]) -> Result<(), String> {
    let yes = args.iter().any(|a| a == "--yes");
    let name = args.iter().find(|a| !a.starts_with('-')).ok_or(USAGE)?;
    if let Removed::InUse(used) = registries::remove(name, yes)? {
        used.iter().for_each(|u| say(u));
        if !confirm(&format!("Remove {name}? These modes then name a plugin with no registry.")) {
            return Err("kept the registry. Use --yes to remove it".to_string());
        }
        registries::remove(name, true)?;
    }
    say(&format!("removed the registry {name}. What you copied from it stays in the stack"));
    Ok(())
}

fn update(args: &[String]) -> Result<(), String> {
    let names = match args {
        [] => registries::all()?.into_iter().map(|r| r.name).collect(),
        [name] => vec![name.clone()],
        _ => return Err(USAGE.to_string()),
    };
    let mut failed = Vec::new();
    for name in names {
        match registries::update(&name) {
            Ok(_) => say(&format!("updated {name}")),
            Err(e) => failed.push(format!("cannot update {name}, so its old copy stays: {e}")),
        }
    }
    if failed.is_empty() { Ok(()) } else { Err(failed.join("\n")) }
}

pub fn run(args: &[String]) -> ExitCode {
    let rest = args.get(1..).unwrap_or_default();
    let done = match args.first().map(String::as_str) {
        None | Some("list") => list(),
        Some("add") => add(rest),
        Some("remove") => remove(rest),
        Some("update") => update(rest),
        _ => return fail(USAGE, 2),
    };
    done.map_or_else(|e| fail(&e, 1), |()| ExitCode::SUCCESS)
}
