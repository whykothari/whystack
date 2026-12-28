use crate::terminal::{confirm, fail, told};
use serde_json::Value;
use std::io::IsTerminal;
use std::process::ExitCode;
use whystack_engine::new_stack::from_mac::{Want, apply, preview};
use whystack_health::home::make_home::Kind;
use whystack_providers::agents::{connected_agents, providers_json};

const THIS_MAC: &str = "--this-mac";

fn agents_here() -> Result<Vec<String>, String> {
    if let Some(state) = connected_agents::load() {
        return Ok(state.connected.iter().filter(|id| state.usable(id)).cloned().collect());
    }
    let read: Value = serde_json::from_str(&providers_json(true)?).map_err(|e| e.to_string())?;
    Ok(connected_agents::found_ids(&read))
}

fn show(plan: &Value) {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let rows = |v: &Value| v.as_array().cloned().unwrap_or_default();
    for (kind, list) in plan["items"].as_object().into_iter().flatten() {
        let names: Vec<String> = rows(list).iter().map(|item| text(&item["name"])).collect();
        if !names.is_empty() {
            println!("{kind}: {}", names.join(", "));
        }
    }
    for file in rows(&plan["files"]) {
        let to = file["to"].as_str().map_or(String::new(), |to| format!(" -> {to}"));
        println!("\n{} {}{to}", text(&file["change"]), text(&file["path"]));
        print!("{}", text(&file["diff"]));
    }
    for item in rows(&plan["left"]) {
        println!("\nstays: {} ({}). {}", text(&item["name"]), text(&item["kind"]), text(&item["why"]));
    }
    let trust: Vec<String> = rows(&plan["trust"]).iter().map(text).collect();
    if !trust.is_empty() {
        println!("\nIn Codex, open /hooks and trust these hooks, or they do not run: {}", trust.join(", "));
    }
}

fn this_mac(yes: bool) -> Result<Vec<String>, String> {
    let want = Want::new(&agents_here()?)?;
    let plan = preview(&want)?;
    show(&plan);
    if !yes && !confirm("Move these into ~/.whystack/stack?") {
        return Err("nothing changed. Add --yes to skip the question".into());
    }
    apply(&want, plan["sum"].as_str())
}

fn parse(args: &[String]) -> Result<Option<Kind>, String> {
    let mut kind = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--default" => kind = Some(Kind::Default),
            "--empty" => kind = Some(Kind::Empty),
            "--from" => {
                i += 1;
                let from = args.get(i).filter(|f| !f.is_empty());
                kind = Some(Kind::From(from.ok_or("--from needs a git URL or a folder")?.clone()));
            }
            other => return Err(format!("unknown option {other}")),
        }
        i += 1;
    }
    Ok(kind)
}

fn skips_question(args: &[String]) -> Result<bool, String> {
    let mut rest: Vec<&str> = args.iter().map(String::as_str).collect();
    rest.sort();
    match rest.as_slice() {
        [THIS_MAC] => Ok(false),
        [THIS_MAC, "--yes"] => Ok(true),
        _ => Err(format!("{THIS_MAC} takes only --yes, and each option once")),
    }
}

pub fn run(args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == THIS_MAC) {
        return match skips_question(args) {
            Ok(yes) => told(this_mac(yes)),
            Err(e) => fail(&e, 2),
        };
    }
    let kind = match parse(args) {
        Ok(Some(kind)) => kind,
        Ok(None) if std::io::stdin().is_terminal() => {
            print!("Install the starter roles in your stack? Choose no for an empty stack. [Y/n] ");
            let _ = std::io::Write::flush(&mut std::io::stdout());
            let mut reply = String::new();
            let _ = std::io::stdin().read_line(&mut reply);
            if reply.trim_start().starts_with(['n', 'N']) { Kind::Empty } else { Kind::Default }
        }
        Ok(None) => return fail("pick a stack: --default, --empty, --this-mac, or --from <git URL or folder>", 2),
        Err(e) => return fail(&e, 2),
    };
    told(whystack_health::home::make_home::init(kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_yes_skips_the_question() {
        let ask = |args: &[&str]| skips_question(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        assert_eq!(ask(&["--this-mac"]), Ok(false));
        assert_eq!(ask(&["--yes", "--this-mac"]), Ok(true));
        assert!(ask(&["--this-mac", "--this-mac"]).is_err());
        assert!(ask(&["--this-mac", "--yes", "--default"]).is_err());
    }
}
