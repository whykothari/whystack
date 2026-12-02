use super::*;

pub struct Provider {
    pub id: &'static str,
    pub company: &'static str,
    pub name: &'static str,
    pub bins: &'static [&'static str],
    pub apps: &'static [&'static str],
    pub config: &'static str,
    pub mcp: bool,
    pub acp: &'static str,
    pub install: &'static str,
    pub site: &'static str,
}

pub const PROVIDERS: [Provider; 10] = [
    Provider {
        id: "claude",
        company: "Anthropic",
        name: "Claude Code",
        bins: &["claude"],
        apps: &["Claude.app"],
        config: ".claude",
        mcp: true,
        acp: "claude-acp",
        install: "curl -fsSL https://claude.ai/install.sh | bash",
        site: "https://claude.com/product/claude-code",
    },
    Provider {
        id: "codex",
        company: "OpenAI",
        name: "Codex",
        bins: &["codex"],
        apps: &["Codex.app", "ChatGPT.app"],
        config: ".codex",
        mcp: true,
        acp: "codex-acp",
        install: "npm install -g @openai/codex",
        site: "https://developers.openai.com/codex",
    },
    Provider {
        id: "antigravity",
        company: "Google",
        name: "Antigravity",
        bins: &["agy", "antigravity"],
        apps: &["Antigravity.app"],
        config: ".gemini/antigravity",
        mcp: false,
        acp: "antigravity-acp",
        install: "",
        site: "https://antigravity.google",
    },
    Provider {
        id: "grok",
        company: "xAI",
        name: "Grok Build",
        bins: &["grok"],
        apps: &[],
        config: ".grok",
        mcp: false,
        acp: "grok-build",
        install: "npm install -g @xai-official/grok",
        site: "https://x.ai/cli",
    },
    Provider {
        id: "grok-bot",
        company: "xAI",
        name: "Grok Bot",
        bins: &[],
        apps: &["Grok Bot.app"],
        config: "",
        mcp: false,
        acp: "",
        install: "",
        site: "https://x.ai/bot",
    },
    Provider {
        id: "cursor",
        company: "xAI",
        name: "Cursor",
        bins: &["cursor-agent", "cursor"],
        apps: &["Cursor.app"],
        config: ".cursor",
        mcp: false,
        acp: "cursor",
        install: "curl https://cursor.com/install -fsS | bash",
        site: "https://cursor.com/cli",
    },
    Provider {
        id: "vscode",
        company: "Microsoft",
        name: "VS Code",
        bins: &["code"],
        apps: &["Visual Studio Code.app"],
        config: ".vscode",
        mcp: false,
        acp: "",
        install: "",
        site: "https://code.visualstudio.com",
    },
    Provider {
        id: "copilot",
        company: "Microsoft",
        name: "GitHub Copilot CLI",
        bins: &["copilot"],
        apps: &[],
        config: ".copilot",
        mcp: false,
        acp: "github-copilot-cli",
        install: "npm install -g @github/copilot",
        site: "https://github.com/features/copilot/cli",
    },
    Provider {
        id: "opencode",
        company: "OpenCode",
        name: "OpenCode",
        bins: &["opencode"],
        apps: &[],
        config: ".config/opencode",
        mcp: false,
        acp: "opencode",
        install: "curl -fsSL https://opencode.ai/install | bash",
        site: "https://opencode.ai",
    },
    Provider {
        id: "muse",
        company: "Meta",
        name: "Muse Code",
        bins: &["muse"],
        apps: &[],
        config: "",
        mcp: false,
        acp: "muse-code",
        install: "",
        site: "https://dev.meta.ai/docs/muse-code",
    },
];

pub fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = runner::path_dirs();
    if let Some(h) = home() {
        dirs.push(h.join(".local/bin"));
        dirs.push(h.join(".grok/bin"));
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    dirs
}

pub fn search_path() -> std::ffi::OsString {
    std::env::join_paths(search_dirs()).unwrap_or_default()
}

pub fn find_bin(name: &str) -> Option<PathBuf> {
    runner::find_in(name, &search_dirs())
}

pub fn run_capped(spec: &mut Spec, limit: Duration) -> Result<(bool, String), String> {
    let out = runner::run(spec.limit(limit))?;
    Ok((out.ok, out.stdout))
}

pub fn run_capped_all(spec: &mut Spec, limit: Duration) -> Result<(bool, String), String> {
    let out = runner::run(spec.limit(limit).with_stderr())?;
    Ok((out.ok, out.all()))
}

pub fn version(bin: &Path) -> Option<String> {
    let (ok, text) = run_capped(Spec::new(bin).arg("--version"), Duration::from_secs(5)).ok()?;
    let line = text
        .lines()
        .find(|l| !l.trim().is_empty())?
        .trim()
        .to_string();
    (ok && line.len() <= 80).then_some(line)
}

pub fn auth(id: &str, bin: &Path) -> Value {
    let unknown = json!({ "state": "unknown" });
    let limit = Duration::from_secs(10);
    match id {
        "claude" => {
            let Ok((_, text)) =
                run_capped(Spec::new(bin).args(["auth", "status", "--json"]), limit)
            else {
                return unknown;
            };
            let Ok(status) = serde_json::from_str::<Value>(&text) else {
                return unknown;
            };
            signed(status["loggedIn"].as_bool(), status["authMethod"].clone())
        }
        "codex" => match run_capped_all(Spec::new(bin).args(["login", "status"]), limit) {
            Ok((true, text)) => {
                let method = text
                    .lines()
                    .find_map(|l| l.strip_prefix("Logged in using "))
                    .and_then(|rest| rest.split(" - ").next());
                json!({ "state": "signed_in", "detail": method })
            }
            Ok((false, _)) => json!({ "state": "signed_out" }),
            Err(_) => unknown,
        },
        "grok" => {
            let mut state = grok_state(bin, limit);
            if state == Some(false) {
                state = grok_state(bin, limit).or(state);
            }
            signed(state, json!("Grok account"))
        }
        _ => unknown,
    }
}

pub fn signed(state: Option<bool>, detail: Value) -> Value {
    match state {
        Some(true) => json!({ "state": "signed_in", "detail": detail }),
        Some(false) => json!({ "state": "signed_out" }),
        None => json!({ "state": "unknown" }),
    }
}

pub fn grok_state(bin: &Path, limit: Duration) -> Option<bool> {
    match run_capped_all(Spec::new(bin).arg("models"), limit) {
        Ok((true, text)) => grok_signed_in(&text),
        _ => None,
    }
}

pub fn grok_signed_in(text: &str) -> Option<bool> {
    let text = text.to_lowercase();
    if text.contains("you are logged in") {
        Some(true)
    } else if text.contains("not authenticated") || text.contains("not logged in") {
        Some(false)
    } else {
        None
    }
}

pub fn login_args(id: &str) -> Option<&'static [&'static str]> {
    match id {
        "claude" => Some(&["auth", "login"]),
        "codex" | "grok" | "muse" => Some(&["login"]),
        _ => None,
    }
}

pub fn logout_args(id: &str) -> Option<&'static [&'static str]> {
    match id {
        "claude" => Some(&["auth", "logout"]),
        "codex" => Some(&["logout"]),
        _ => None,
    }
}

pub fn install_command(id: &str) -> Option<(&'static str, &'static str)> {
    PROVIDERS
        .iter()
        .find(|p| p.id == id && !p.install.is_empty())
        .map(|p| (p.name, p.install))
}

pub fn checks_login(id: &str) -> bool {
    matches!(id, "claude" | "codex" | "grok")
}

pub fn login_command(provider: &Provider) -> Option<String> {
    let bin = provider.bins.first()?;
    login_args(provider.id).map(|args| format!("{bin} {}", args.join(" ")))
}
