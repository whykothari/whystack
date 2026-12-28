#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Install {
    None,
    Npm(&'static str),
    Formula(&'static str),
    Cask(&'static str),
}

impl Install {
    pub fn command(&self) -> Option<Vec<&'static str>> {
        match self {
            Install::None => None,
            Install::Npm(package) => Some(vec!["npm", "install", "-g", package]),
            Install::Formula(name) => Some(vec!["brew", "install", "--formula", name]),
            Install::Cask(name) => Some(vec!["brew", "install", "--cask", name]),
        }
    }

    pub fn line(&self) -> Option<String> {
        self.command().map(|words| words.join(" "))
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
    pub fn login_command(&self) -> Option<String> {
        let bin = self.bins.first()?;
        (!self.login.is_empty()).then(|| format!("{bin} {}", self.login.join(" ")))
    }
}

#[cfg(test)]
mod tests {
    use super::super::AGENTS;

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
        assert_eq!(Install::Cask("claude-code").line().unwrap(), "brew install --cask claude-code");
        assert_eq!(Install::None.line(), None);
    }
}
