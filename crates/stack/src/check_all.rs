use crate::Stack;
use crate::agent_settings::check_stack_file;
use crate::mcp_servers::check_mcp_files;
use crate::plugins::{check_market, check_names};
use crate::roles::{check_configs, check_picks};
use crate::skills::check_skills;
use crate::stack_files::names_in;
use crate::text_checks::md_links;
use std::fs;
use std::path::{Path, PathBuf};

pub const PASS: &str = "all skills, links, configs, the stack, MCP files, and marketplaces pass";

pub struct Report<'a> {
    pub stack: &'a Stack,
    pub(crate) installed: crate::registry::lock::Rows,
    pub lines: Vec<String>,
}

impl Report<'_> {
    pub fn shop_skill(&self, skill: &Path) -> bool {
        skill.strip_prefix(&self.stack.root).is_ok_and(|rel| {
            self.installed.keys().any(|key| {
                ["plugins/", "hooks/", "mods/"].iter().any(|top| key.starts_with(top)) && rel.starts_with(key)
            })
        })
    }

    pub fn fail(&mut self, file: &Path, message: impl AsRef<str>) {
        self.lines.push(format!("{}: {}", self.stack.short(file), message.as_ref()));
    }
}

impl Stack {
    pub fn md_files(&self) -> Vec<String> {
        let git = whystack_base::run_program::run_ok(
            whystack_base::run_program::Spec::new("git")
                .arg("-C")
                .arg(&self.root)
                .args(["rev-parse", "--show-toplevel"]),
        );
        let top = git.map(|t| PathBuf::from(t.trim()));
        let same = top.is_some_and(|t| fs::canonicalize(t).ok() == fs::canonicalize(&self.root).ok());
        if same {
            let listed = whystack_base::run_program::run_ok(
                whystack_base::run_program::Spec::new("git").arg("-C").arg(&self.root).args(["ls-files", "*.md"]),
            )
            .unwrap_or_default();
            return listed.lines().map(str::to_string).collect();
        }
        let mut out = Vec::new();
        walk_md(&self.root, &self.root, &mut out);
        out
    }

    pub fn check(&self) -> Vec<String> {
        let installed = match crate::registry::lock::read(&self.root) {
            Ok(rows) => rows,
            Err(e) => return vec![e],
        };
        let mut report = Report { stack: self, installed, lines: Vec::new() };
        let renames = crate::registry::old_names(&self.root);
        if !renames.is_empty() {
            report.lines.push(format!(
                "this stack has the old folder names: {}. Change the same names in both marketplaces, then run whystack link",
                renames.join(", ")
            ));
            return report.lines;
        }
        if !crate::registry::on(&self.root) {
            report.lines.push(crate::roles::OLD_LAYOUT.to_string());
            return report.lines;
        }
        check_names(&mut report);
        check_skills(&mut report);
        check_links(&mut report);
        check_configs(&mut report);
        check_picks(&mut report);
        check_stack_file(&mut report);
        check_mcp_files(&mut report);
        check_market(&mut report);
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
    let skills: Vec<_> = r.stack.all_skills().into_iter().filter(|s| !r.shop_skill(s)).collect();
    for skill in skills {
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
                let inside = fs::canonicalize(dir.join(&link)).is_ok_and(|p| p.starts_with(&real) && p != real);
                if !inside {
                    r.fail(&file, format!("link {link} is missing or outside the skill folder"));
                }
            }
        }
    }
    for doc in r.stack.md_files() {
        if matches!(
            doc.split_once('/'),
            Some(("roles" | crate::registry::PLUGINS | crate::registry::SKILLS | crate::registry::HOOKS, _))
        ) {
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
