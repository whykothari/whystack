use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Run { program: String, args: Vec<String>, dir: Option<PathBuf>, stdin: Option<String> },
    Link { src: PathBuf, dst: PathBuf },
    Unlink { path: PathBuf },
    Try { program: String, args: Vec<String>, back: Option<Vec<String>> },
    Back { from: PathBuf, to: PathBuf },
}

impl Act {
    pub fn to_json(&self) -> Value {
        match self {
            Act::Run { program, args, dir, .. } => {
                json!({ "run": program, "args": args, "dir": dir.as_ref().map(|d| d.display().to_string()) })
            }
            Act::Link { src, dst } => {
                json!({ "link": dst.display().to_string(), "to": src.display().to_string() })
            }
            Act::Unlink { path } => json!({ "unlink": path.display().to_string() }),
            Act::Try { program, args, back: None } => json!({ "try": program, "args": args }),
            Act::Try { program, args, back } => json!({ "try": program, "args": args, "back": back }),
            Act::Back { from, to } => {
                json!({ "back_from": from.display().to_string(), "to": to.display().to_string() })
            }
        }
    }

    pub fn shown(&self) -> String {
        match self {
            Act::Run { program, args, .. } => format!("run {program} {}", args.join(" ")),
            Act::Link { src, dst } => format!("link {} -> {}", short(dst), short(src)),
            Act::Unlink { path } => format!("remove the link {}", short(path)),
            Act::Try { program, args, .. } => format!("run {program} {}", args.join(" ")),
            Act::Back { from, to } => format!("move {} back to {}", short(from), short(to)),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Undo {
    Act(Act),
    Put { from: PathBuf, to: PathBuf },
    Keep(String),
    AfterFail(Act),
    IfLink { path: PathBuf, now: Option<PathBuf>, then: Box<Undo> },
    IfServer { dir: PathBuf, name: String, sum: String, then: Box<Undo> },
    Plugin { id: String, scope: String, reinstall: bool },
    Hide { path: PathBuf, backup: PathBuf, src: Option<PathBuf> },
}

impl Undo {
    pub fn to_json(&self) -> Value {
        match self {
            Undo::Act(act) => json!({ "act": act.to_json() }),
            Undo::Put { from, to } => json!({ "put": from.display().to_string(), "to": to.display().to_string() }),
            Undo::Keep(why) => json!({ "keep": why }),
            Undo::AfterFail(act) => json!({ "after_fail": act.to_json() }),
            Undo::IfLink { path, now, then } => json!({ "if_link": path.display().to_string(),
                "now": now.as_ref().map(|n| n.display().to_string()), "then": then.to_json() }),
            Undo::IfServer { dir, name, sum, then } => {
                json!({ "if_server": name, "dir": dir.display().to_string(), "sum": sum, "then": then.to_json() })
            }
            Undo::Plugin { id, scope, reinstall } => json!({ "plugin": id, "scope": scope, "reinstall": reinstall }),
            Undo::Hide { path, backup, src } => json!({ "hide": path.display().to_string(),
                "backup": backup.display().to_string(), "src": src.as_ref().map(|s| s.display().to_string()) }),
        }
    }

    pub fn from_json(v: &Value) -> Option<Undo> {
        let path = |k: &str| v[k].as_str().map(PathBuf::from);
        if let Some(why) = v["keep"].as_str() {
            return Some(Undo::Keep(why.to_string()));
        }
        if v["after_fail"].is_object() {
            return Act::from_json(&v["after_fail"]).map(Undo::AfterFail);
        }
        let then = || Undo::from_json(&v["then"]).map(Box::new);
        if let Some(at) = path("if_link") {
            return Some(Undo::IfLink { path: at, now: path("now"), then: then()? });
        }
        if let (Some(name), Some(dir), Some(sum)) = (v["if_server"].as_str(), path("dir"), v["sum"].as_str()) {
            return Some(Undo::IfServer { dir, name: name.to_string(), sum: sum.to_string(), then: then()? });
        }
        if let (Some(id), Some(scope)) = (v["plugin"].as_str(), v["scope"].as_str()) {
            let reinstall = v["reinstall"] == true;
            return Some(Undo::Plugin { id: id.to_string(), scope: scope.to_string(), reinstall });
        }
        if let (Some(at), Some(backup)) = (path("hide"), path("backup")) {
            return Some(Undo::Hide { path: at, backup, src: path("src") });
        }
        if let (Some(from), Some(to)) = (path("put"), path("to")) {
            return Some(Undo::Put { from, to });
        }
        Act::from_json(&v["act"]).map(Undo::Act)
    }

    pub fn shown(&self) -> String {
        match self {
            Undo::Act(act) => act.shown(),
            Undo::Put { from, to } => format!("move {} back to {}", short(from), short(to)),
            Undo::Keep(why) => why.clone(),
            Undo::AfterFail(act) => format!("{} after a failed run", act.shown()),
            Undo::IfLink { then, .. } | Undo::IfServer { then, .. } => then.shown(),
            Undo::Plugin { id, reinstall: false, .. } => {
                format!("remove the plugin {id} after a failed run, else turn it off")
            }
            Undo::Hide { path, src, .. } => match src {
                Some(src) => format!("link {} -> {}", short(path), short(src)),
                None => format!("move {} to the backup", short(path)),
            },
            Undo::Plugin { id, reinstall: true, .. } => format!("turn the plugin {id} off after a failed run"),
        }
    }
}

impl Act {
    pub fn from_json(v: &Value) -> Option<Act> {
        let text = |k: &str| v[k].as_str().map(str::to_string);
        let list = |k: &str| v[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect());
        if let Some(program) = text("run") {
            return Some(Act::Run { program, args: list("args")?, dir: text("dir").map(PathBuf::from), stdin: None });
        }
        if let (Some(dst), Some(src)) = (text("link"), text("to")) {
            return Some(Act::Link { src: PathBuf::from(src), dst: PathBuf::from(dst) });
        }
        if let Some(path) = text("unlink") {
            return Some(Act::Unlink { path: PathBuf::from(path) });
        }
        if let (Some(from), Some(to)) = (text("back_from"), text("to")) {
            return Some(Act::Back { from: PathBuf::from(from), to: PathBuf::from(to) });
        }
        Some(Act::Try { program: text("try")?, args: list("args")?, back: list("back") })
    }
}

fn after_fail(program: &str, args: &[&str]) -> Undo {
    let args = args.iter().map(|a| a.to_string()).collect();
    Undo::AfterFail(Act::Run { program: program.into(), args, dir: None, stdin: None })
}

pub fn undo_of_run(program: &str, args: &[String], dir: &Option<PathBuf>) -> Undo {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match (program, words.as_slice()) {
        ("claude", ["mcp", "add-json", "--scope", scope, name, ..]) => Undo::Act(Act::Run {
            program: "claude".into(),
            args: ["mcp", "remove", "--scope", scope, name].map(str::to_string).to_vec(),
            dir: dir.clone(),
            stdin: None,
        }),
        ("claude", ["plugin", "install", id, "--scope", scope]) => {
            Undo::Plugin { id: id.to_string(), scope: scope.to_string(), reinstall: false }
        }
        ("claude", ["mcp", "remove", ..]) => Undo::Keep("the undo copy of ~/.claude.json puts the server back".into()),
        (_, ["plugin", "add", id]) => after_fail(program, &["plugin", "remove", id]),
        (_, ["plugin", "marketplace", "add", from]) if Path::new(from).is_dir() => {
            match Stack::load(Path::new(from)).ok().and_then(|s| s.market["name"].as_str().map(str::to_string)) {
                Some(name) => after_fail(program, &["plugin", "marketplace", "remove", &name]),
                None => Undo::Keep("the marketplace has no name, so it stays".into()),
            }
        }
        _ => Undo::Keep("plugins and marketplaces serve all projects, so they stay".into()),
    }
}

pub fn undo_after_replace(before: &[Act], act: &Act, undo: Undo) -> Undo {
    let named = |act: &Act, kind: &str, verb: &str| match act {
        Act::Run { program, args, dir, .. }
            if program == "claude"
                && args.len() >= 5
                && args[0] == kind
                && args[1] == verb
                && (args[2] == "--scope" || args[3] == "--scope") =>
        {
            let (name, scope) = if args[2] == "--scope" { (&args[4], &args[3]) } else { (&args[2], &args[4]) };
            Some((scope.clone(), name.clone(), dir.clone()))
        }
        _ => None,
    };
    let replaced = |kind: &str, add: &str, remove: &str| {
        named(act, kind, add).filter(|added| before.iter().any(|a| named(a, kind, remove).as_ref() == Some(added)))
    };
    if let Some((scope, id, _)) = replaced("plugin", "install", "uninstall") {
        return Undo::Plugin { id, scope, reinstall: true };
    }
    if let (Undo::AfterFail(Act::Run { args: back, .. }), Act::Run { program, args, .. }) = (&undo, act)
        && args.get(1).is_some_and(|verb| verb == "add")
        && before.iter().any(|a| matches!(a, Act::Run { program: p, args, .. } if p == program && args == back))
    {
        return Undo::Keep("the plugin was there before this run, so it stays".into());
    }
    match replaced("mcp", "add-json", "remove") {
        Some(_) => Undo::Keep("the undo copy of ~/.claude.json puts the old server back".into()),
        _ => undo,
    }
}

pub fn run_act(act: &Act, state: &Path, out: &mut Vec<Line>) -> Result<Undo, String> {
    match act {
        Act::Run { program, args, dir, stdin } => {
            let mut spec = Spec::new(program);
            spec.args(args).limit(whystack_stack::find_stack::CLI_LIMIT);
            if let Some(d) = dir {
                spec.current_dir(d);
            }
            if let Some(s) = stdin {
                spec.input(s.clone());
            }
            match run_program::run(&spec) {
                Ok(o) if o.ok => Ok(guard_server(undo_of_run(program, args, dir), args, dir)),
                _ => Err(format!("{program} {} failed", args.first().map(String::as_str).unwrap_or(""))),
            }
        }
        Act::Link { src, dst } => {
            let undo = match fs::read_link(dst) {
                Ok(t) if t == *src => Undo::Keep("the link was there already".into()),
                Ok(t) => Undo::Act(Act::Link { src: t, dst: dst.clone() }),
                Err(_) => Undo::Act(Act::Unlink { path: dst.clone() }),
            };
            let undo =
                placed_files::place_now(src, dst, state, out)?.map_or(undo, |from| Undo::Put { from, to: dst.clone() });
            Ok(match undo {
                Undo::Keep(_) => undo,
                undo => Undo::IfLink { path: dst.clone(), now: Some(src.clone()), then: Box::new(undo) },
            })
        }
        Act::Unlink { path } => {
            let Ok(target) = fs::read_link(path) else {
                if fs::symlink_metadata(path).is_ok() {
                    out.push(Line::Say(format!("{} is no link now, so it stays", short(path))));
                }
                return Ok(Undo::Keep("it was no link".into()));
            };
            fs::remove_file(path).map_err(|e| format!("cannot remove {}: {e}", short(path)))?;
            let relink = Undo::Act(Act::Link { src: target, dst: path.clone() });
            Ok(Undo::IfLink { path: path.clone(), now: None, then: Box::new(relink) })
        }
        Act::Back { from, to } => placed_files::put_back(from, to),
        Act::Try { program, args, back } => {
            let mut spec = Spec::new(program);
            spec.args(args).limit(whystack_stack::find_stack::CLI_LIMIT);
            let ok = run_program::run(&spec).is_ok_and(|o| o.ok);
            if let Some(back) = back {
                if !ok {
                    out.push(Line::Say(format!("{program} {} failed, so run it by hand", args.join(" "))));
                }
                let act = Act::Try { program: program.clone(), args: back.clone(), back: Some(args.clone()) };
                return Ok(if ok {
                    Undo::Act(act)
                } else {
                    Undo::Keep("the command failed, so nothing changed".into())
                });
            }
            if !ok {
                out.push(Line::Say(format!(
                    "{program} {} failed, so the whystack plugin is not installed there. Run whystack link again later",
                    args.join(" ")
                )));
            }
            Ok(Undo::Keep("the whystack plugin serves all projects, so it stays".into()))
        }
    }
}

pub fn plugin_run(verb: &str, id: &str, scope: &str) -> Act {
    Act::Run {
        program: "claude".into(),
        args: ["plugin", verb, id, "--scope", scope].map(str::to_string).to_vec(),
        dir: None,
        stdin: None,
    }
}

pub fn run_undo(undo: &Undo, state: &Path, out: &mut Vec<Line>) -> Result<(), String> {
    match undo {
        Undo::Act(act) | Undo::AfterFail(act) => run_act(act, state, out).map(drop),
        Undo::Put { from, to } => placed_files::undo_place(from, to, out),
        Undo::Keep(_) => Ok(()),
        Undo::Hide { path, backup, src } => placed_files::hide(path, backup, src.as_deref()),
        Undo::Plugin { id, scope, reinstall } => {
            let verb = if *reinstall { "disable" } else { "uninstall" };
            run_act(&plugin_run(verb, id, scope), state, out).map(drop)
        }
        Undo::IfLink { path, now, then } => {
            let same = match now {
                Some(now) => fs::read_link(path).is_ok_and(|t| t == *now),
                None => fs::symlink_metadata(path).is_err(),
            };
            if same {
                return run_undo(then, state, out);
            }
            out.push(Line::Say(format!("{} changed after whystack linked it, so it stays", short(path))));
            Ok(())
        }
        Undo::IfServer { dir, name, sum, then } => {
            if server_sum(dir, name).as_deref() == Some(sum.as_str()) {
                return run_undo(then, state, out);
            }
            out.push(Line::Say(format!("the Claude MCP server {name} changed after whystack added it, so it stays")));
            Ok(())
        }
    }
}

fn canonical(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let sorted: std::collections::BTreeMap<&String, Value> = m.iter().map(|(k, v)| (k, canonical(v))).collect();
            json!(sorted)
        }
        Value::Array(a) => Value::Array(a.iter().map(canonical).collect()),
        other => other.clone(),
    }
}

fn server_sum(dir: &Path, name: &str) -> Option<String> {
    let file = whystack_providers::agents::adapters::claude::claude_json(&whystack_stack::find_stack::home()?);
    let value: Value = serde_json::from_str(&fs::read_to_string(file).ok()?).ok()?;
    let def = value["projects"][dir.display().to_string()]["mcpServers"].get(name)?;
    Some(whystack_base::file_hash::sha256(canonical(def).to_string().as_bytes()))
}

fn guard_server(undo: Undo, args: &[String], dir: &Option<PathBuf>) -> Undo {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let (Undo::Act(_), ["mcp", "add-json", "--scope", "local", name, ..], Some(dir)) = (&undo, words.as_slice(), dir)
    else {
        return undo;
    };
    match server_sum(dir, name) {
        Some(sum) => Undo::IfServer { dir: dir.clone(), name: name.to_string(), sum, then: Box::new(undo) },
        None => Undo::Keep("whystack cannot read the server it added, so undo keeps it".into()),
    }
}

pub fn run_text(program: &str, args: &[&str]) -> String {
    run_program::run(Spec::new(program).args(args)).ok().filter(|o| o.ok).map(|o| o.stdout).unwrap_or_default()
}

pub fn agent_list<X: Default>(ctx: &mut Ctx<X>, program: &str, args: &[&str]) -> Option<String> {
    let text = run_program::run(Spec::new(program).args(args)).ok().filter(|o| o.ok).map(|o| o.stdout);
    let text = text.filter(|text| !args.contains(&"--json") || serde_json::from_str::<Value>(text).is_ok());
    if text.is_none() {
        ctx.say(format!(
            "{program} {} failed, so whystack installs no plugins of the marketplace in it. Run whystack link again later",
            args.join(" ")
        ));
    }
    text
}

pub fn listed(text: String) -> Value {
    serde_json::from_str(&text).unwrap_or(json!([]))
}
