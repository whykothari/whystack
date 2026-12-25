use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Install {
    None,
    Npm(&'static str),
    Script(&'static str),
}

impl Install {
    pub fn line(&self) -> Option<String> {
        match self {
            Install::None => None,
            Install::Npm(package) => Some(format!("npm install -g {package}")),
            Install::Script(url) => Some(format!("curl -fsSL {url} | bash")),
        }
    }
}

pub struct Agent {
    pub id: &'static str,
    pub project_files: &'static [&'static str],
    pub company: &'static str,
    pub name: &'static str,
    pub bins: &'static [&'static str],
    pub apps: &'static [&'static str],
    pub config: &'static str,
    pub mcp: bool,
    pub acp: &'static str,
    pub install: Install,
    pub site: &'static str,
    pub login: &'static [&'static str],
    pub logout: &'static [&'static str],
}

impl Agent {
    pub fn config_dir(&self, home: &Path) -> Option<std::path::PathBuf> {
        (!self.config.is_empty()).then(|| home.join(self.config))
    }

    pub fn login_command(&self) -> Option<String> {
        let bin = self.bins.first()?;
        (!self.login.is_empty()).then(|| format!("{bin} {}", self.login.join(" ")))
    }
}

#[cfg(test)]
mod tests {
    use super::super::AGENTS;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    fn has_word(text: &str, word: &str) -> bool {
        text.match_indices(word).any(|(at, _)| {
            let before = text[..at].chars().next_back();
            let after = text[at + word.len()..].chars().next();
            !before.is_some_and(|c| c.is_ascii_alphanumeric()) && !after.is_some_and(|c| c.is_ascii_alphanumeric())
        })
    }

    #[test]
    fn base_names_no_agent() {
        let mut files = Vec::new();
        sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../base/src"), &mut files);
        assert!(!files.is_empty());
        for file in files {
            let text = fs::read_to_string(&file).unwrap().to_lowercase();
            for agent in &AGENTS {
                assert!(!has_word(&text, agent.id), "{} names the agent {}", file.display(), agent.id);
            }
        }
    }

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<&str> = AGENTS.iter().map(|a| a.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), AGENTS.len());
    }

    #[test]
    fn install_line_is_what_the_page_shows() {
        use super::Install;
        assert_eq!(Install::Npm("@openai/codex").line().unwrap(), "npm install -g @openai/codex");
        assert_eq!(
            Install::Script("https://claude.ai/install.sh").line().unwrap(),
            "curl -fsSL https://claude.ai/install.sh | bash"
        );
        assert_eq!(Install::None.line(), None);
    }
}
