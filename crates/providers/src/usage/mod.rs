pub mod limit_resets;
mod log_cache;
pub mod model_prices;
mod opencode;
pub mod plan_limits;
pub mod skill_loads;
pub mod tokens;

fn enabled(id: &str) -> bool {
    use crate::agents::connected_agents::usable;
    usable(id) || (id == "copilot" && usable("vscode"))
}
