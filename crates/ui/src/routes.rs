use crate::pairing;
use crate::transport::{JSON, TEXT, param};
use crate::web_files::{PAGES, content_type, watch, web_dir};
use std::time::UNIX_EPOCH;
use whystack_engine::{self as engine, mode::mode_diff, new_stack::project_items};
use whystack_projects::{self as projects, files, folder_picker, workspace};
use whystack_providers::{
    agents::{self, acp_registry, connected_agents},
    device, mcp_servers, plugins as agent_plugins, updates,
    usage::{limit_resets, plan_limits, skill_loads, tokens},
};
use whystack_stack::{find_stack, registry, repo, roles, skills, stack_files};

const MAX_BODY: usize = 4 * 1024;

pub fn route(path: &str, query: &str) -> (&'static str, &'static str, String) {
    if let Some((_, file, built_in)) = PAGES.iter().find(|(p, _, _)| *p == path) {
        let body = if watch() { std::fs::read_to_string(web_dir().join(file)) } else { Ok(built_in.to_string()) };
        return match body {
            Ok(body) => ("200 OK", content_type(file), body),
            Err(e) => ("500 Internal Server Error", TEXT, format!("cannot read {file}: {e}\n")),
        };
    }
    if let Err(e) = whystack_base::purge_lock::gate() {
        return closed(&e);
    }
    let get = |key: &str| param(query, key);
    let result = match path {
        "/api/mode" => Ok(mode_json()),
        "/api/files" => repo::files_json(repo::WORKTREE),
        "/api/device" => device::device_json(),
        "/api/device/file" => device::file_json(&get("path").unwrap_or_default()),
        "/api/device/skill" => device::skill_json(&get("path").unwrap_or_default()),
        "/api/projects" => {
            engine::mode::mode_page::forget_gone_worktrees();
            engine::mode::project_list::projects_json()
        }
        "/api/usage" => skill_loads::usage_json(get("fresh").is_some()),
        "/api/tokens" => tokens::tokens_json(get("fresh").is_some()),
        "/api/providers" => agents::providers_json(get("fresh").is_some()),
        "/api/connections" => connected_agents::status_json(get("fresh").is_some()),
        "/api/hooks" => engine::device::adapters::hooks::hooks_json(),
        "/api/stack/refresh" => registry::refresh_status_json(),
        "/api/registries" => engine::registries::page_json(),
        "/api/registries/entry" => engine::registries::entry_json(
            &get("registry").unwrap_or_default(),
            &get("kind").unwrap_or_default(),
            &get("name").unwrap_or_default(),
        ),
        "/api/skills-sh/search" => engine::registries::skills_sh_search_json(&get("q").unwrap_or_default()),
        "/api/skills/sources" => agent_plugins::skill_sources_json(&get("names").unwrap_or_default()),
        "/api/workspaces" => workspace::workspaces_json(),
        "/api/projects/grid" => engine::mode::project_grid::grid_json(),
        "/api/project/open" => agents::adapters::open_in::list_json(&get("dir").unwrap_or_default()),
        "/api/project/setup" => engine::mode::project_grid::setup_json(&get("dir").unwrap_or_default()),
        "/api/project/versions" => engine::versions::project_json(&get("dir").unwrap_or_default()),
        "/api/project/skills" => agent_plugins::project_skills_json(&get("dir").unwrap_or_default()),
        "/api/project/skill" => agent_plugins::project_skill_json(&get("path").unwrap_or_default()),
        "/api/project/facts" => projects::project::folder_facts::facts_json(&get("dir").unwrap_or_default()),
        "/api/project/languages" => projects::project::languages::languages_json(&get("dir").unwrap_or_default()),
        "/api/project/usage" => skill_loads::project_usage_json(&get("dir").unwrap_or_default()),
        "/api/project/tree" => files::tree_json(&get("dir").unwrap_or_default()),
        "/api/project/changes" => mode_diff::changes_json(&get("dir").unwrap_or_default()),
        "/api/use/files" => mode_diff::files_json(&get("dir").unwrap_or_default()),
        "/api/project/file" => files::file_json(&get("dir").unwrap_or_default(), &get("path").unwrap_or_default()),
        "/api/mcp" => mcp_servers::status_json(&get("dir").unwrap_or_default(), get("fresh").is_some()),
        "/api/mcp/jobs" => mcp_servers::jobs_json(&get("dir").unwrap_or_default()),
        "/api/mcp/sizes" => mcp_servers::sizes_json(),
        "/api/mcp/registry" => mcp_servers::public_registry::search_json(
            &get("q").unwrap_or_default(),
            &get("cursor").unwrap_or_default(),
            get("fresh").is_some(),
        ),
        "/api/plugins" => agent_plugins::status_json(&get("dir").unwrap_or_default()),
        "/api/providers/jobs" => agents::login_jobs_json(),
        "/api/acp" => acp_registry::registry_json(get("fresh").is_some()),
        "/api/updates" => updates::updates_json(),
        "/api/limits" => {
            let id = get("id");
            if let Some(id) = id.as_deref() {
                if !plan_limits::LIST.iter().any(|(known, _)| *known == id) {
                    return ("404 Not Found", JSON, error_json("no such provider"));
                }
                if let Err(e) = connected_agents::require(id) {
                    return ("409 Conflict", JSON, error_json(&e));
                }
            }
            plan_limits::limits_json(id.as_deref(), get("fresh").is_some())
        }
        "/api/updates/jobs" => updates::jobs_json(),
        _ => return ("404 Not Found", TEXT, "Not found.\n".to_string()),
    };
    json_result(result)
}

fn closed(e: &str) -> (&'static str, &'static str, String) {
    ("503 Service Unavailable", JSON, error_json(e))
}

pub fn post(path: &str, body: &str) -> (&'static str, &'static str, String) {
    if let Err(e) = whystack_base::purge_lock::gate() {
        return closed(&e);
    }
    json_result(match path {
        "/pair/start" => pairing::start_json(),
        "/pair/status" => pairing::status_json(body),
        "/api/check" => repo::check_json(),
        "/api/use" => engine::mode::mode_page::use_json(body),
        "/api/use/duplicates" => engine::mode::duplicates::duplicates_json(body),
        "/api/use/preview" => engine::mode::mode_page::preview_json(body),
        "/api/run" => engine::mode::mode_page::run_json(body),
        "/api/mcp/login" => mcp_servers::login_json(body),
        "/api/mcp/logout" => mcp_servers::logout_json(body),
        "/api/mcp/toggle" => engine::mcp_servers::switch_servers::toggle_json(body),
        "/api/project/switch" => engine::plugins::switch_plugins::project_switch_json(body),
        "/api/device/plugin" => engine::device::computer_setup::plugin_json(body),
        "/api/device/skill/remove" => engine::device::computer_setup::remove_skill_json(body),
        "/api/device/write" => engine::device::computer_setup::write_file_json(body),
        "/api/plugins/set" => engine::plugins::switch_plugins::set_json(body),
        "/api/connections/set" => connected_agents::set_json(body),
        "/api/connections/dismiss" => connected_agents::dismiss_json(body),
        "/api/connections/setup" => connected_agents::setup_json(body),
        "/api/providers/login" => agents::login_json(body),
        "/api/providers/logout" => agents::logout_json(body),
        "/api/providers/install" => updates::install_json(body),
        "/api/updates/run" => updates::run_json(body),
        "/api/updates/cancel" => updates::cancel_json(body),
        "/api/updates/confirm" => updates::confirm_json(body),
        "/api/limits/reset" => limit_resets::reset_json(body),
        "/api/setup" => engine::new_stack::from_mac::setup_json(body),
        "/api/setup/preview" => engine::new_stack::from_mac::preview_json(body),
        "/api/workspaces/add" => project_items::add_json(body),
        "/api/workspaces/choose" => folder_picker::choose(project_items::add_json),
        "/api/folders/add" => project_items::add_folder_json(body),
        "/api/folders/choose" => folder_picker::choose(project_items::add_folder_json),
        "/api/folders/pick" => folder_picker::choose(workspace::preview_json),
        "/api/folders/preview" => workspace::preview_json(body),
        "/api/workspaces/ready" => folder_picker::ready_json(),
        "/api/projects/remove" => workspace::remove_projects_json(body),
        "/api/project/open" => agents::adapters::open_in::open_json(body),
        "/api/project/refresh" => engine::versions::refresh_json(body),
        "/api/project/write" => engine::mode::project_files::write_json(body),
        "/api/project/instructions/rename" => engine::mode::project_files::rename_json(body),
        "/api/project/skill/add" => engine::mode::project_files::add_skill_json(body),
        "/api/project/skill/delete" => engine::mode::project_files::delete_skill_json(body),
        "/api/project/delete" => engine::mode::project_files::delete_json(body),
        "/api/stack/write" => stack_files::write_json(body),
        "/api/stack/skill" => skills::new_skill_json(body),
        "/api/stack/skill/add" => skills::add_skill_json(body),
        "/api/stack/skill/delete" => skills::delete_skill_json(body),
        path if path.starts_with("/api/hooks/") => engine::device::adapters::hooks::post(path, body),
        "/api/stack/mode" => roles::mode_json(body, &mcp_servers::sync::stack_copy),
        "/api/stack/role/tools" => roles::role_tools_json(body),
        "/api/stack/role/list" => roles::role_list_json(body),
        "/api/stack/role/servers" => roles::role_servers_json(body, &mcp_servers::sync::stack_copy),
        "/api/stack/tool/servers" => roles::tool_servers_json(body, &mcp_servers::sync::stack_copy),
        "/api/stack/plugin" => roles::plugin_json(body, &mcp_servers::sync::stack_copy),
        "/api/stack/refresh" => engine::versions::refresh_modes_json(body),
        "/api/registries/add" => engine::registries::add_json(body),
        "/api/registries/remove" => engine::registries::remove_json(body),
        "/api/registries/update" => engine::registries::update_json(body),
        "/api/registries/item/update" => engine::registries::item_update_json(body),
        "/api/registries/item/undo" => engine::registries::item_undo_json(body),
        "/api/registries/pick" => engine::registries::pick_json(body),
        "/api/skills-sh/review" => engine::registries::skills_sh_review_json(body),
        "/api/skills-sh/source" => engine::registries::skills_sh_source_json(body),
        _ => return ("404 Not Found", TEXT, "Not found.\n".to_string()),
    })
}

pub fn body_limit(path: &str) -> usize {
    let large = path.starts_with("/api/hooks/")
        || path.starts_with("/api/stack/")
        || ["/api/project/write", "/api/projects/remove"].contains(&path);
    if large { stack_files::MAX_FILE } else { MAX_BODY }
}

pub fn json_result(result: Result<String, String>) -> (&'static str, &'static str, String) {
    match result {
        Ok(json) => ("200 OK", JSON, json),
        Err(e) => ("500 Internal Server Error", JSON, error_json(&e)),
    }
}

pub fn mode_json() -> String {
    let mut answer = serde_json::json!({ "mode": "local", "repo": find_stack::root().is_ok() });
    if watch() {
        let stamp = PAGES
            .iter()
            .filter_map(|(_, file, _)| std::fs::metadata(web_dir().join(file)).ok()?.modified().ok())
            .filter_map(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|age| age.as_nanos())
            .max()
            .unwrap_or(0);
        answer["watch"] = stamp.to_string().into();
    }
    answer.to_string()
}

pub fn error_json(message: &str) -> String {
    serde_json::json!({ "error": message }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_of_an_unknown_agent_is_not_found() {
        assert_eq!(route("/api/limits", "id=no-such-agent").0, "404 Not Found");
    }
}
