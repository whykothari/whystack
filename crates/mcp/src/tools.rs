use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use whystack_engine::mode::{ModeAsk, modes};
use whystack_engine::device::Link;
use whystack_engine::mode::Allow;
use whystack_engine::{self as engine, Outcome, Plan};
use whystack_stack::Stack;
use whystack_stack::text_checks::is_domain;

#[derive(Clone, Copy, PartialEq)]
enum Tier {
    Read,
    Write,
    Risky,
}

struct Tool {
    name: &'static str,
    title: &'static str,
    tier: Tier,
    text: &'static str,
    args: &'static [(&'static str, &'static str, bool)],
}

const FOLDER: (&str, &str, bool) = ("folder", "Absolute path of the project folder", true);
const MODE: (&str, &str, bool) = (
    "mode",
    "A role or sub-role, such as engineering, or none",
    true,
);
const DOMAIN: (&str, &str, bool) = ("domain", "A domain, such as pypi.org", true);
const SUM: (&str, &str, bool) = ("sum", "The sum that plan returned for this change", true);
const TRUST: (&str, &str, bool) = (
    "trust_codex",
    "false: do not trust the project in Codex. Default: true",
    false,
);

const TOOLS: [Tool; 5] = [
    Tool {
        name: "mode_show",
        title: "Show the mode",
        tier: Tier::Read,
        text: "Show the mode applied to a project, and the modes that the stack has. Changes nothing.",
        args: &[FOLDER],
    },
    Tool {
        name: "plan",
        title: "Plan a change",
        tier: Tier::Read,
        text: "Plan a change and return each file it writes, each file the user must approve, and its sum. Changes nothing. Show the plan to the user before an apply tool. action: mode (needs folder and mode), allow (needs folder and domain), or link.",
        args: &[
            ("action", "mode, allow, or link", true),
            (
                "folder",
                "Absolute path of the project folder, for mode and allow",
                false,
            ),
            ("mode", "The mode, for action mode", false),
            ("domain", "The domain, for action allow", false),
            TRUST,
        ],
    },
    Tool {
        name: "mode_apply",
        title: "Apply a mode",
        tier: Tier::Write,
        text: "Apply the mode plan that the user agreed to. It writes only if the files still match the sum.",
        args: &[FOLDER, MODE, SUM, TRUST],
    },
    Tool {
        name: "allow_apply",
        title: "Allow a domain",
        tier: Tier::Write,
        text: "Add a domain to the project and apply its mode again, as the plan that the user agreed to.",
        args: &[FOLDER, DOMAIN, SUM],
    },
    Tool {
        name: "link_apply",
        title: "Link the stack to this computer",
        tier: Tier::Risky,
        text: "Write the core of the stack into the agent folders of this computer, as the plan that the user agreed to.",
        args: &[SUM],
    },
];

pub fn list(write: bool) -> Vec<Value> {
    TOOLS
        .iter()
        .filter(|t| write || t.tier == Tier::Read)
        .map(describe)
        .collect()
}

fn describe(t: &Tool) -> Value {
    let props: serde_json::Map<String, Value> = t
        .args
        .iter()
        .map(|(n, d, _)| {
            let kind = if *n == "trust_codex" {
                "boolean"
            } else {
                "string"
            };
            (n.to_string(), json!({ "type": kind, "description": d }))
        })
        .collect();
    let needed: Vec<&str> = t.args.iter().filter(|a| a.2).map(|a| a.0).collect();
    let mut tool = json!({
        "name": t.name,
        "title": t.title,
        "description": t.text,
        "inputSchema": { "type": "object", "properties": props, "required": needed },
        "annotations": {
            "title": t.title,
            "readOnlyHint": t.tier == Tier::Read,
            "destructiveHint": t.tier == Tier::Risky,
            "idempotentHint": true,
            "openWorldHint": false,
        },
    });
    if t.tier != Tier::Read {
        tool["_meta"] = json!({ "anthropic/requiresUserInteraction": true });
    }
    tool
}

pub fn call(params: &Value, write: bool) -> Value {
    let name = params["name"].as_str().unwrap_or_default();
    let args = &params["arguments"];
    let result = match TOOLS.iter().find(|t| t.name == name) {
        _ if let Err(e) = whystack_base::purge_lock::gate() => Err(e),
        None => Err(format!("no tool {name}")),
        Some(t) if t.tier != Tier::Read && !write => Err(format!(
            "whystack-mcp runs read-only, so {name} is off. Start it with whystack-mcp --write"
        )),
        Some(t) if t.name == "mode_show" => show(args),
        Some(t) if t.name == "plan" => plan(args),
        Some(t) => apply(t.name, args),
    };
    match result {
        Ok(text) => json!({ "content": [{ "type": "text", "text": text }], "isError": false }),
        Err(text) => json!({ "content": [{ "type": "text", "text": text }], "isError": true }),
    }
}

fn text(args: &Value, key: &str) -> Result<String, String> {
    args[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or(format!("{key} is missing"))
}

fn folder(args: &Value) -> Result<PathBuf, String> {
    let dir = text(args, "folder")?;
    if !Path::new(&dir).is_absolute() {
        return Err(format!("folder must be an absolute path, not {dir}"));
    }
    std::fs::canonicalize(&dir).map_err(|_| format!("{dir} is no folder"))
}

enum Change {
    Mode(ModeAsk),
    Allow(Allow),
    Link(Link),
}

impl Change {
    fn plan(&self) -> Result<Plan, String> {
        match self {
            Change::Mode(job) => engine::plan(job, true),
            Change::Allow(job) => engine::plan(job, true),
            Change::Link(job) => engine::plan(job, true),
        }
    }

    fn apply(&self, sum: &str) -> Outcome {
        match self {
            Change::Mode(job) => engine::apply(job, Some(sum)),
            Change::Allow(job) => engine::apply(job, Some(sum)),
            Change::Link(job) => engine::apply(job, Some(sum)),
        }
    }
}

fn no_gone_worktree(args: &Value) -> Result<(), String> {
    let dir = folder(args)?;
    let gone = whystack_base::database::open().is_ok_and(|db| engine::mode::forget_worktrees::gone_at(&db, &dir));
    if gone {
        return Err("this folder had a worktree with a mode, and whystack keeps the record of that old worktree. Ask the user to run whystack status in a terminal to clear it, then plan again".to_string());
    }
    Ok(())
}

fn job(action: &str, args: &Value) -> Result<Change, String> {
    if action != "link" {
        no_gone_worktree(args)?;
    }
    match action {
        "mode" => Ok(Change::Mode(ModeAsk {
            name: Some(text(args, "mode")?),
            dir: folder(args)?,
            yes: true,
            no_trust: args["trust_codex"] == json!(false),
            ..Default::default()
        })),
        "allow" => {
            let domain = text(args, "domain")?;
            if !is_domain(&domain) {
                return Err(format!("not a domain: {domain}"));
            }
            Ok(Change::Allow(Allow {
                domain,
                dir: folder(args)?,
                yes: true,
            }))
        }
        "link" => Ok(Change::Link(Link { dry: false })),
        other => Err(format!("no action {other}. Use mode, allow, or link")),
    }
}

fn show(args: &Value) -> Result<String, String> {
    let dir = folder(args)?;
    let mode = match whystack_engine::mode::project_modes::applied(&dir) {
        Some((top, name)) => format!("mode {name} at {}", top.display()),
        None => "no mode".to_string(),
    };
    let stack = whystack_stack::find_stack::root().and_then(|r| Stack::load(&r))?;
    Ok(format!("{mode}\nmodes: {}", modes(&stack).join(" ")))
}

fn plan(args: &Value) -> Result<String, String> {
    let action = text(args, "action")?;
    let plan = job(&action, args)?.plan()?;
    if let Some(e) = &plan.error {
        return Err(format!("{}\n{e}", engine::lines(&plan.out)));
    }
    let mut out = engine::summary(&plan);
    out.push(format!("sum: {}", plan.sum));
    out.push(format!(
        "Show this plan to the user. Apply it only after the user agrees, with {action}_apply and this sum."
    ));
    Ok(out.join("\n"))
}

fn apply(name: &str, args: &Value) -> Result<String, String> {
    let sum = text(args, "sum")?;
    let action = name.trim_end_matches("_apply");
    let outcome = job(action, args)?.apply(&sum);
    let said = engine::lines(&outcome.out);
    if outcome.stale {
        return Err(format!(
            "{said}\nthe files changed after the plan, so nothing changed. Plan again"
        )
        .trim()
        .to_string());
    }
    if !outcome.ok {
        return Err(said);
    }
    Ok(
        format!("{said}\nDone. Start a new agent session to use the change.")
            .trim()
            .to_string(),
    )
}
