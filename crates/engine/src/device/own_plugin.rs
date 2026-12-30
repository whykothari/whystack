use super::adapters;
use super::*;

pub const MARKET: &str = "whystack-plugins";
pub const ID: &str = "whystack@whystack-plugins";
pub const MOD: &str = "whystack-mod@whystack-plugins";

pub fn top(bin: Option<&Path>) -> Option<String> {
    let dir = bin?.parent()?.parent()?;
    let file = dir.join(".claude-plugin/marketplace.json");
    let name = whystack_stack::stack_files::read_json(&file).ok()?["name"].clone();
    (name == MARKET).then(|| dir.display().to_string())
}

pub(super) fn version(top: &str, file: &str) -> Option<String> {
    let path = Path::new(top).join(file);
    whystack_stack::stack_files::read_json(&path).ok()?["version"].as_str().map(String::from)
}

pub(super) fn try_run(ctx: &mut Ctx, program: &str, args: &[&str]) {
    ctx.act(Act::Try { program: program.into(), args: args.iter().map(|a| a.to_string()).collect(), back: None });
}

pub fn install(ctx: &mut Ctx) -> Result<(), String> {
    let Some(top) = top(ctx.env.bin.as_deref()) else {
        ctx.say("cannot find the whystack plugin next to the whystack command, so link skips it");
        return Ok(());
    };
    let agents = ctx.env.agents();
    for agent in adapters::all() {
        if agents.on(agent.id())
            && let Some(bin) = whystack_providers::agents::bin_of(agent.id())
        {
            agent.install_plugin(ctx, &bin.display().to_string(), &top)?;
        }
    }
    Ok(())
}
