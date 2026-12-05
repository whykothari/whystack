use crate::Stack;
use crate::stack_files::names_in;
use crate::mcp_servers::check_mcp_files;
use crate::plugins::{check_market, check_names};
use crate::roles::{check_configs, check_picks};
use crate::agent_settings::check_stack_file;
use crate::skills::check_skills;
use crate::text_checks::md_links;
use std::fs;
use std::path::{Path, PathBuf};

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
        let git = whystack_base::run_program::run_ok(
            whystack_base::run_program::Spec::new("git")
                .arg("-C")
                .arg(&self.root)
                .args(["rev-parse", "--show-toplevel"]),
        );
        let top = git.map(|t| PathBuf::from(t.trim()));
        let same =
            top.is_some_and(|t| fs::canonicalize(t).ok() == fs::canonicalize(&self.root).ok());
        if same {
            let listed = whystack_base::run_program::run_ok(
                whystack_base::run_program::Spec::new("git")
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

pub fn check_docs(r: &mut Report) {
    for doc in r.stack.md_files() {
        if doc.starts_with("reports/")
            || doc.starts_with("research_notes/")
            || doc.contains("node_modules")
        {
            continue;
        }
        let file = r.stack.root.join(&doc);
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        if names_gone_command(&text) {
            r.fail(
                &file,
                "names a command that is gone: whystack use, whystack sync, or link --roles",
            );
        }
    }
}

pub fn names_gone_command(text: &str) -> bool {
    if text.contains("link --roles") {
        return true;
    }
    ["whystack use ", "whystack sync "].iter().any(|cmd| {
        text.match_indices(cmd).any(|(at, _)| {
            text[at + cmd.len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase() || c == '<')
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_a_gone_command() {
        assert!(names_gone_command("run whystack use engineering"));
        assert!(names_gone_command("whystack sync <x>"));
        assert!(!names_gone_command("whystack use"));
        assert!(!names_gone_command("whystack mode engineering"));
    }
}
