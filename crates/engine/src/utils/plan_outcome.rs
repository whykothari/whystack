use super::*;

pub struct Plan {
    pub out: Vec<Line>,
    pub changes: Vec<staged_files::Change>,
    pub kept: Vec<staged_files::Change>,
    pub acts: Vec<Act>,
    pub sum: String,
    pub approvals: Vec<String>,
    pub trust: Option<PathBuf>,
    pub project: String,
    pub error: Option<String>,
    pub ok: bool,
}

pub struct Outcome {
    pub out: Vec<Line>,
    pub ok: bool,
    pub stale: bool,
}

pub fn sum_of(ctx: &Ctx, changes: &[staged_files::Change]) -> String {
    let mut all = String::new();
    for c in changes {
        all.push_str(&format!("{}\0{}\0", c.real.display(), c.new.as_deref().unwrap_or("\u{1}gone")));
    }
    for a in &ctx.acts {
        all.push_str(&a.to_json().to_string());
    }
    if let Some(t) = &ctx.trust {
        all.push_str(&format!("trust {}", t.dir.display()));
        for (p, s) in &t.files {
            all.push_str(&format!("{}={}", p.display(), s.as_deref().unwrap_or("")));
        }
    }
    whystack_base::file_hash::sha256(all.as_bytes())
}

pub fn report(plan: &Plan) -> Vec<String> {
    let claude = Env::load().map(|e| e.claude_json()).ok();
    plan.changes
        .iter()
        .map(|c| {
            let text = match (&c.new, Some(&c.real) == claude.as_ref()) {
                (Some(t), true) => serde_json::from_str::<Value>(t)
                    .map(|v| json!({ "projects": { &plan.project: v["projects"][&plan.project] } }).to_string())
                    .unwrap_or_else(|_| t.clone()),
                (t, _) => t.clone().unwrap_or_default(),
            };
            let text = if c.new.is_none() { Value::Null } else { json!(text) };
            json!({ "path": c.real.display().to_string(), "text": text }).to_string()
        })
        .collect()
}

pub fn lines(out: &[Line]) -> String {
    out.iter()
        .map(|l| match l {
            Line::Say(t) => format!("whystack: {t}"),
            Line::Raw(t) => t.clone(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn summary(plan: &Plan) -> Vec<String> {
    let place = if plan.project.is_empty() { "this computer".to_string() } else { short(Path::new(&plan.project)) };
    let mut out = vec![format!("plan for {place}:")];
    out.extend(plan.approvals.iter().map(|f| format!("  approve  {f}")));
    for c in &plan.changes {
        let verb = match (&c.orig, &c.new) {
            (None, _) => "make",
            (_, None) => "delete",
            _ => "write",
        };
        out.push(format!("  {verb:<7}  {}", short(&c.real)));
    }
    out.extend(plan.acts.iter().map(|a| format!("  {}", a.shown())));
    if let Some(dir) = &plan.trust {
        out.push(format!("  trust    {} in Codex", short(dir)));
    }
    out.push(format!("  sum      {}", &plan.sum[..12.min(plan.sum.len())]));
    out
}
