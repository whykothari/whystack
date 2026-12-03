use crate::{done, fail, folder, forget, print, say};
use serde_json::Value;
use std::io::IsTerminal;
use std::process::ExitCode;
use whystack_core::engine::mode::ModeAsk;
use whystack_core::engine::{self, Job, Plan};
use whystack_core::setup::short;

fn parse(args: &[String]) -> Result<(ModeAsk, bool), (String, u8)> {
    let mut ask = ModeAsk::default();
    let mut dry = false;
    let mut dir: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--yes" => ask.yes = true,
            "--dry-run" => dry = true,
            "--check" => ask.check = true,
            "--only-mode" => ask.only = true,
            "--yes-for" => {
                i += 1;
                let sum = args.get(i).filter(|s| !s.is_empty());
                ask.yes_for = Some(sum.ok_or(("--yes-for takes the sum that --check prints".to_string(), 2))?.clone());
            }
            "--mcp-off" => {
                i += 1;
                let list: Option<Vec<String>> = args
                    .get(i)
                    .and_then(|t| serde_json::from_str::<Value>(t).ok())
                    .and_then(|v| {
                        v.as_array()?
                            .iter()
                            .map(|n| n.as_str().filter(|s| !s.is_empty()).map(str::to_string))
                            .collect()
                    });
                ask.mcp_off = Some(list.ok_or((
                    "--mcp-off takes a JSON list of server names, such as '[\"pencil\"]'".to_string(),
                    2,
                ))?);
            }
            _ if a.starts_with('-') => return Err((format!("unknown option {a}"), 2)),
            _ if ask.name.is_none() => ask.name = Some(a.to_string()),
            _ => dir = Some(a.to_string()),
        }
        i += 1;
    }
    if dir.is_none()
        && let Some(name) = ask.name.clone()
        && std::path::Path::new(&name).is_dir()
        && whystack_core::setup::root()
            .ok()
            .and_then(|r| whystack_core::stack::rules::Stack::load(&r).ok())
            .is_some_and(|s| s.config_of(&name).is_none())
    {
        dir = Some(name);
        ask.name = None;
    }
    ask.dir = folder(dir.as_deref()).map_err(|e| (e, 1))?;
    Ok((ask, dry))
}

fn show_plan(plan: &Plan) {
    say(&format!("plan for {}:", short(std::path::Path::new(&plan.project))));
    for f in &plan.approvals {
        println!("  approve  {f}");
    }
    for c in &plan.changes {
        let verb = match (&c.orig, &c.new) {
            (None, _) => "make",
            (_, None) => "delete",
            _ => "write",
        };
        println!("  {verb:<7}  {}", short(&c.real));
    }
    for a in &plan.acts {
        println!("  run      {}", a.shown());
    }
    if let Some(dir) = &plan.trust {
        println!("  trust    {} in Codex", short(dir));
    }
    println!("  sum      {}", &plan.sum[..12.min(plan.sum.len())]);
}

fn dry_run(ask: ModeAsk) -> ExitCode {
    let plan = match engine::plan(&Job::Mode(ask), false) {
        Ok(p) => p,
        Err(e) => return fail(&e, 1),
    };
    for line in engine::lines(&plan.out).lines() {
        eprintln!("{line}");
    }
    if let Some(e) = &plan.error {
        return fail(e, 1);
    }
    for line in engine::report(&plan) {
        println!("{line}");
    }
    eprintln!("whystack: a dry run: nothing changed");
    ExitCode::SUCCESS
}

fn interactive(mut ask: ModeAsk) -> ExitCode {
    ask.yes = true;
    let plan = match engine::plan(&Job::Mode(ask.clone()), true) {
        Ok(p) => p,
        Err(e) => return fail(&e, 1),
    };
    if let Some(e) = &plan.error {
        print(&plan.out);
        return fail(e, 1);
    }
    show_plan(&plan);
    if !crate::ask("Apply this plan?") {
        say("stopped. Nothing changed");
        return ExitCode::from(1);
    }
    let mut sum = plan.sum.clone();
    if let Some(dir) = &plan.trust
        && !crate::ask(&format!("Trust {} in Codex, so Codex reads its .codex files?", short(dir)))
    {
        ask.no_trust = true;
        match engine::plan(&Job::Mode(ask.clone()), true) {
            Ok(p) if p.error.is_none() => {
                show_plan(&p);
                if !crate::ask("Apply this plan, with no trust in Codex?") {
                    say("stopped. Nothing changed");
                    return ExitCode::from(1);
                }
                sum = p.sum;
            }
            Ok(p) => return fail(p.error.as_deref().unwrap_or("the plan failed"), 1),
            Err(e) => return fail(&e, 1),
        }
    }
    done(engine::apply(&Job::Mode(ask), Some(&sum)))
}

pub fn run(args: &[String]) -> ExitCode {
    let (ask, dry) = match parse(args) {
        Ok(found) => found,
        Err((e, code)) => return fail(&e, code),
    };
    if dry {
        return dry_run(ask);
    }
    if !ask.check {
        forget(false);
    }
    if ask.name.is_none() || ask.check {
        return match engine::plan(&Job::Mode(ask), false) {
            Ok(plan) => {
                print(&plan.out);
                match &plan.error {
                    Some(e) => fail(e, 1),
                    None => ExitCode::SUCCESS,
                }
            }
            Err(e) => fail(&e, 1),
        };
    }
    if std::io::stdin().is_terminal() && !ask.yes {
        return interactive(ask);
    }
    done(engine::apply(&Job::Mode(ask), None))
}
