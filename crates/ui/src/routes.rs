use super::*;

pub fn route(path: &str, query: &str) -> (&'static str, &'static str, String) {
    if let Some((_, file, built_in)) = PAGES.iter().find(|(p, _, _)| *p == path) {
        let body = if watch() {
            std::fs::read_to_string(web_dir().join(file))
        } else {
            Ok(built_in.to_string())
        };
        return match body {
            Ok(body) => ("200 OK", content_type(file), body),
            Err(e) => (
                "500 Internal Server Error",
                TEXT,
                format!("cannot read {file}: {e}\n"),
            ),
        };
    }
    let get = |key: &str| param(query, key);
    let result = match path {
        "/api/mode" => Ok(mode_json()),
        "/api/files" => repo::files_json(repo::WORKTREE),
        "/api/mac" => projects::this_computer::machine_json(),
        "/api/projects" => {
            engine::mode::mode_page::forget_gone_worktrees();
            engine::mode::project_list::projects_json()
        }
        "/api/usage" => skill_loads::usage_json(get("fresh").is_some()),
        "/api/tokens" => tokens::tokens_json(get("fresh").is_some()),
        "/api/providers" => agents::providers_json(get("fresh").is_some()),
        "/api/connections" => connected_agents::status_json(get("fresh").is_some()),
        "/api/stack/hooks" => hooks::hooks_json(),
        "/api/skills/sources" => agent_plugins::skill_sources_json(&get("names").unwrap_or_default()),
        "/api/workspaces" => workspace::workspaces_json(),
        "/api/project/tree" => files::tree_json(&get("dir").unwrap_or_default()),
        "/api/project/changes" => mode_diff::changes_json(&get("dir").unwrap_or_default()),
        "/api/use/files" => mode_diff::files_json(&get("dir").unwrap_or_default()),
        "/api/project/file" => files::file_json(
            &get("dir").unwrap_or_default(),
            &get("path").unwrap_or_default(),
        ),
        "/api/mcp" => mcp_servers::status_json(&get("dir").unwrap_or_default(), get("fresh").is_some()),
        "/api/mcp/jobs" => mcp_servers::jobs_json(&get("dir").unwrap_or_default()),
        "/api/mcp/sizes" => mcp_servers::sizes_json(),
        "/api/plugins" => agent_plugins::status_json(&get("dir").unwrap_or_default()),
        "/api/providers/jobs" => agents::login_jobs_json(),
        "/api/acp" => acp_registry::registry_json(get("fresh").is_some()),
        "/api/updates" => updates::updates_json(),
        "/api/limits" => plan_limits::limits_json(get("id").as_deref(), get("fresh").is_some()),
        "/api/updates/jobs" => updates::jobs_json(),
        _ => return ("404 Not Found", TEXT, "Not found.\n".to_string()),
    };
    json_result(result)
}

pub fn post(path: &str, body: &str) -> (&'static str, &'static str, String) {
    json_result(match path {
        "/pair/start" => pair::start_json(),
        "/pair/status" => pair::status_json(body),
        "/api/check" => repo::check_json(),
        "/api/use" => engine::mode::mode_page::use_json(body),
        "/api/use/preview" => engine::mode::mode_page::preview_json(body),
        "/api/run" => engine::mode::mode_page::run_json(body),
        "/api/mcp/login" => mcp_servers::login_json(body),
        "/api/mcp/logout" => mcp_servers::logout_json(body),
        "/api/mcp/toggle" => engine::mcp_servers::switch_servers::toggle_json(body),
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
        "/api/setup" => find_stack::setup_json(body),
        "/api/workspaces/add" => workspace::add_json(body),
        "/api/workspaces/choose" => folder_picker::choose_json(),
        "/api/folders/pick" => workspace::pick_json(),
        "/api/folders/preview" => workspace::preview_json(body),
        "/api/workspaces/ready" => folder_picker::ready_json(),
        "/api/workspaces/remove" => workspace::remove_json(body),
        "/api/workspaces/add-project" => workspace::add_project_json(body),
        "/api/workspaces/remove-project" => workspace::remove_project_json(body),
        "/api/project/write" => engine::mode::project_files::write_json(body),
        "/api/project/delete" => engine::mode::project_files::delete_json(body),
        "/api/stack/write" => stack_files::write_json(body),
        "/api/stack/skill" => skills::new_skill_json(body),
        "/api/stack/skill/add" => skills::add_skill_json(body),
        "/api/stack/skill/delete" => skills::delete_skill_json(body),
        "/api/stack/hooks" => hooks::set_hooks_json(body),
        "/api/stack/tool" => plugins::new_tool_json(body),
        "/api/stack/role" => roles::new_role_json(body),
        "/api/stack/profile" => roles::new_profile_json(body),
        "/api/stack/role/tools" => roles::role_tools_json(body),
        _ => return ("404 Not Found", TEXT, "Not found.\n".to_string()),
    })
}

pub fn body_limit(path: &str) -> usize {
    if path.starts_with("/api/stack/") || path == "/api/project/write" {
        stack_files::MAX_FILE
    } else {
        MAX_BODY
    }
}

pub fn json_result(result: Result<String, String>) -> (&'static str, &'static str, String) {
    match result {
        Ok(json) => ("200 OK", JSON, json),
        Err(e) => ("500 Internal Server Error", JSON, error_json(&e)),
    }
}

pub fn watch() -> bool {
    WATCH.get().copied().unwrap_or(false)
}

pub fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn web_dir() -> PathBuf {
    crate_dir().join("web")
}

pub fn content_type(file: &str) -> &'static str {
    match file.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("woff2") => "font/woff2",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("webmanifest") => "application/manifest+json",
        _ => "text/javascript; charset=utf-8",
    }
}

pub fn mode_json() -> String {
    let mut answer = serde_json::json!({ "mode": "local", "repo": find_stack::root().is_ok() });
    if watch() {
        let stamp = PAGES
            .iter()
            .filter_map(|(_, file, _)| {
                std::fs::metadata(web_dir().join(file))
                    .ok()?
                    .modified()
                    .ok()
            })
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

pub fn param(query: &str, key: &str) -> Option<String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| percent_decode(v))
}

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                i += 1;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_file_has_its_own_type() {
        for (path, source, built_in) in FILES {
            assert!(
                !content_type(source).starts_with("text/javascript"),
                "{path}"
            );
            assert!(!built_in.is_empty(), "{path}");
        }
    }

    #[test]
    fn the_link_card_is_in_the_kit() {
        assert!(crate_dir().join(LINK_CARD).is_file());
    }

    #[test]
    fn a_kept_secret_is_64_hex() {
        assert!(is_token(&new_token().unwrap()));
        assert!(!is_token(""));
        assert!(!is_token(&"a".repeat(63)));
        assert!(!is_token(&"g".repeat(64)));
    }
}
