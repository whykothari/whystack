use super::*;

pub fn allow(ctx: &mut Ctx, domain: &str, dir: &Path, yes: bool) -> Result<Vec<String>, String> {
    if !whystack_stack::text_checks::is_domain(domain) || domain.contains('/') {
        return Err(format!("not a domain: {domain}"));
    }
    let mut lines = Vec::new();
    let found = project::project_top(dir, &ctx.env.workspaces, &ctx.env.added, &mut lines);
    for l in lines {
        ctx.say(l);
    }
    let dir = found?;
    ctx.project = dir.display().to_string();
    project::no_links(&dir)?;
    let file = dir.join(".whystack/config.toml");
    let before = mode_file::file_sum(ctx, &file);
    let added = mode_file::project_allow(ctx, &dir, &[domain.to_string()])?;
    let row = ctx.owned(&dir)?;
    if added && (before.is_none() || row.as_ref().and_then(|r| r.approved.clone()) == before) {
        let mut row = row.clone().unwrap_or_else(|| ProjectMode::new(&dir));
        row.approved = mode_file::file_sum(ctx, &file);
        ctx.set_owned(&dir, Some(row));
    }
    if added {
        ctx.log_change(&file, "none", &format!("allowed {domain}"));
    } else {
        ctx.say(format!("{}/.whystack/config.toml allows {domain} already", short(&dir)));
    }
    let no_trust = row.as_ref().is_some_and(|r| r.flag("codex", "declined"));
    if let Some(name) = row.and_then(|r| r.name) {
        let ask = mode::ModeAsk { name: Some(name), dir: dir.clone(), yes, no_trust, ..Default::default() };
        return mode::run(ctx, &ask, !ctx.dry);
    }
    if added {
        ctx.say(format!("added {domain} to {}/.whystack/config.toml. Run whystack mode <name> there to apply it.", short(&dir)));
    }
    Ok(Vec::new())
}

#[derive(Clone, Debug)]
pub struct Allow {
    pub domain: String,
    pub dir: PathBuf,
    pub yes: bool,
}

impl Job for Allow {
    type State = ModeState;

    fn kind(&self) -> &'static str {
        "allow"
    }

    fn history(&self) -> &'static str {
        HISTORY
    }

    fn run(&self, ctx: &mut Ctx, _applying: bool) -> Result<(bool, Vec<String>), String> {
        allow(ctx, &self.domain, &self.dir, self.yes).map(|asks| (true, asks))
    }
}
