use super::*;

pub const PASS: &str = "all skills, links, configs, the stack, MCP files, and marketplaces pass";

pub struct Report<'a> {
    pub stack: &'a Stack,
    pub lines: Vec<String>,
}

impl Report<'_> {
    pub fn fail(&mut self, file: &Path, message: impl AsRef<str>) {
        self.lines
            .push(format!("{}: {}", self.stack.short(file), message.as_ref()));
    }
}

impl Stack {
    pub fn md_files(&self) -> Vec<String> {
        let git = whystack_base::runner::run_ok(
            whystack_base::runner::Spec::new("git")
                .arg("-C")
                .arg(&self.root)
                .args(["rev-parse", "--show-toplevel"]),
        );
        let top = git.map(|t| PathBuf::from(t.trim()));
        let same =
            top.is_some_and(|t| fs::canonicalize(t).ok() == fs::canonicalize(&self.root).ok());
        if same {
            let listed = whystack_base::runner::run_ok(
                whystack_base::runner::Spec::new("git")
                    .arg("-C")
                    .arg(&self.root)
                    .args(["ls-files", "*.md"]),
            )
            .unwrap_or_default();
            return listed.lines().map(str::to_string).collect();
        }
        let mut out = Vec::new();
        walk_md(&self.root, &self.root, &mut out);
        out
    }

    pub fn check(&self) -> Vec<String> {
        let mut report = Report {
            stack: self,
            lines: Vec::new(),
        };
        check_names(&mut report);
        check_skills(&mut report);
        check_links(&mut report);
        check_configs(&mut report);
        check_picks(&mut report);
        check_stack_file(&mut report);
        check_mcp_files(&mut report);
        check_market(&mut report);
        check_docs(&mut report);
        report.lines
    }
}

fn walk_md(root: &Path, dir: &Path, out: &mut Vec<String>) {
    for name in names_in(dir) {
        let path = dir.join(&name);
        if name == "node_modules" || (dir == root && (name == "state" || name == "projects")) {
            continue;
        }
        if path.is_dir() {
            walk_md(root, &path, out);
        } else if name.ends_with(".md")
            && let Ok(rest) = path.strip_prefix(root)
        {
            out.push(rest.display().to_string());
        }
    }
}

fn check_names(r: &mut Report) {
    let file = r.stack.root.join(".agents/plugins/marketplace.json");
    if !file.is_file() {
        return;
    }
    let other = read_json(&file).unwrap_or(Value::Null);
    if other["name"] != r.stack.market["name"] {
        r.fail(&file, "the name differs from the name in .claude-plugin/marketplace.json. Give both marketplaces one name");
    }
}

fn check_skills(r: &mut Report) {
    let mut seen = BTreeSet::new();
    for skill in r.stack.all_skills() {
        let file = skill.join("SKILL.md");
        let text = fs::read_to_string(&file).unwrap_or_default();
        let name = frontmatter(&text, "name");
        let desc = frontmatter(&text, "description");
        let folder = skill
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name != folder {
            r.fail(&file, format!("name '{name}' must match the folder name"));
        }
        if desc.is_empty() {
            r.fail(&file, "description is missing");
        }
        if desc.chars().count() > 1024 {
            r.fail(&file, "description is longer than 1024 characters");
        }
        if text.lines().count() > 500 {
            r.fail(
                &file,
                "SKILL.md is longer than 500 lines; move detail to references/",
            );
        }
        if !seen.insert(name.clone()) {
            r.fail(&file, format!("another skill is named {name}"));
        }
        let claude = if frontmatter(&text, "disable-model-invocation") == "true" {
            "invoke-only"
        } else {
            "auto"
        };
        let yaml = fs::read_to_string(skill.join("agents/openai.yaml")).unwrap_or_default();
        let off = yaml.lines().any(|l| {
            l.trim_start_matches(' ')
                .strip_prefix("allow_implicit_invocation:")
                .is_some_and(|v| v.trim_start_matches(' ').starts_with("false"))
        });
        let codex = if off { "invoke-only" } else { "auto" };
        if claude != codex {
            r.fail(&file, format!("Claude loads it {claude}, Codex {codex}; set both disable-model-invocation and agents/openai.yaml"));
        }
    }
}

fn md_in(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            md_in(&path, out);
        } else if path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
}

fn check_links(r: &mut Report) {
    for skill in r.stack.all_skills() {
        let real = fs::canonicalize(&skill).unwrap_or_else(|_| skill.clone());
        let mut files = Vec::new();
        md_in(&skill, &mut files);
        for file in files {
            let Ok(text) = fs::read_to_string(&file) else {
                r.fail(&file, "cannot read it");
                continue;
            };
            let dir = file.parent().unwrap_or(&skill).to_path_buf();
            for link in md_links(&text) {
                let inside = fs::canonicalize(dir.join(&link))
                    .is_ok_and(|p| p.starts_with(&real) && p != real);
                if !inside {
                    r.fail(
                        &file,
                        format!("link {link} is missing or outside the skill folder"),
                    );
                }
            }
        }
    }
    for doc in r.stack.md_files() {
        if doc.starts_with("roles/") || doc.starts_with("tools/") {
            continue;
        }
        let file = r.stack.root.join(&doc);
        let Ok(text) = fs::read_to_string(&file) else {
            r.fail(&file, "cannot read it");
            continue;
        };
        let dir = file.parent().unwrap_or(&r.stack.root).to_path_buf();
        for link in md_links(&text) {
            if !dir.join(&link).exists() {
                r.fail(&file, format!("link {link} does not exist"));
            }
        }
    }
}

fn check_configs(r: &mut Report) {
    for role in r.stack.roles().into_iter().filter(|r| r != "core") {
        let dir = r.stack.root.join(format!("roles/{role}/config"));
        let own = dir.join(format!("{role}.toml"));
        if !own.is_file() {
            r.fail(&own, format!("role {role} has no config/{role}.toml"));
        }
        for name in names_in(&dir).into_iter().filter(|n| n.ends_with(".toml")) {
            let cfg = name.trim_end_matches(".toml").to_string();
            if !r
                .stack
                .root
                .join(format!("roles/{role}/skills/{cfg}"))
                .is_dir()
            {
                r.fail(&dir.join(&name), format!("no skill {cfg} in role {role}"));
            }
        }
    }
}
