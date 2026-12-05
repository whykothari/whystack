use crate::{fail, say};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime};
use whystack_stack::find_stack;
use whystack_stack::Stack;

fn stack() -> Result<(PathBuf, Stack), String> {
    let root = find_stack::root()?;
    let stack = Stack::load(&root)?;
    Ok((root, stack))
}

pub fn columns(rows: &[Vec<String>]) -> String {
    let count = rows.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..count)
        .map(|i| {
            rows.iter()
                .filter_map(|r| r.get(i))
                .map(|c| c.chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut out = String::new();
    for row in rows {
        let last = row.len().saturating_sub(1);
        for (i, cell) in row.iter().enumerate() {
            out.push_str(cell);
            if i < last {
                let pad = widths[i] - cell.chars().count() + 2;
                out.push_str(&" ".repeat(pad));
            }
        }
        out.push('\n');
    }
    out
}

pub fn check() -> ExitCode {
    let (_, stack) = match stack() {
        Ok(found) => found,
        Err(e) => return fail(&e, 1),
    };
    let lines = stack.check();
    for line in &lines {
        say(line);
    }
    if lines.is_empty() {
        say("all skills, links, configs, the stack, MCP files, and marketplaces pass");
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

pub fn deps() -> ExitCode {
    let root = match find_stack::root() {
        Ok(root) => root,
        Err(e) => return fail(&e, 1),
    };
    let _held = match whystack_stack::repo::stack_writer() {
        Ok(lock) => lock,
        Err(e) => return fail(&e, 1),
    };
    match whystack_stack::roles::write_deps(&root) {
        Ok(done) => {
            say(&done);
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, 1),
    }
}

pub fn log(part: Option<&str>) -> ExitCode {
    let file = match whystack_base::whystack_folders::state_dir() {
        Ok(state) => state.join("changelog"),
        Err(e) => return fail(&e, 1),
    };
    let Ok(text) = fs::read_to_string(&file) else {
        say("no changes logged on this device yet");
        return ExitCode::SUCCESS;
    };
    let rows: Vec<Vec<String>> = text
        .lines()
        .map(|l| l.split('\t').map(str::to_string).collect::<Vec<_>>())
        .filter(|cells| part.is_none_or(|p| cells.get(1).map(String::as_str) == Some(p)))
        .collect();
    print!("{}", columns(&rows));
    ExitCode::SUCCESS
}

fn recent_logs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let month = Duration::from_secs(30 * 24 * 60 * 60);
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            recent_logs(&path, out);
        } else if meta.is_file()
            && path.extension().is_some_and(|e| e == "jsonl")
            && meta
                .modified()
                .ok()
                .and_then(|m| SystemTime::now().duration_since(m).ok())
                .is_some_and(|age| age < month)
        {
            out.push(path);
        }
    }
}

fn counts(dir: &Path, needles: &[Vec<String>]) -> Vec<usize> {
    let mut files = Vec::new();
    recent_logs(dir, &mut files);
    let mut out = vec![0; needles.len()];
    for file in files {
        let Ok(bytes) = fs::read(&file) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        for (n, set) in out.iter_mut().zip(needles) {
            *n += set.iter().map(|w| text.matches(w.as_str()).count()).sum::<usize>();
        }
    }
    out
}

pub fn stats() -> ExitCode {
    let (_, stack) = match stack() {
        Ok(found) => found,
        Err(e) => return fail(&e, 1),
    };
    let home = find_stack::home().unwrap_or_default();
    let names: Vec<String> = stack
        .all_skills()
        .iter()
        .filter_map(|s| s.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    let claude = counts(
        &home.join(".claude/projects"),
        &names
            .iter()
            .map(|n| vec![format!("\"skill\":\"{n}\""), format!("<command-name>/{n}</command-name>")])
            .collect::<Vec<_>>(),
    );
    let codex = counts(
        &home.join(".codex/sessions"),
        &names.iter().map(|n| vec![format!("skills/{n}/SKILL.md")]).collect::<Vec<_>>(),
    );
    let mut rows: Vec<(usize, Vec<String>)> = names
        .into_iter()
        .zip(claude.into_iter().zip(codex))
        .map(|(name, (c, x))| (c, vec![name, c.to_string(), x.to_string()]))
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.join("\t").cmp(&b.1.join("\t"))));
    let mut table = vec![vec!["skill".to_string(), "claude".to_string(), "codex".to_string()]];
    table.extend(rows.into_iter().map(|(_, r)| r));
    print!("{}", columns(&table));
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_pad_like_column_t() {
        let rows = vec![
            vec!["a".to_string(), "bb".to_string(), "x".to_string()],
            vec!["ccc".to_string(), "d".to_string(), "y".to_string()],
        ];
        assert_eq!(columns(&rows), "a    bb  x\nccc  d   y\n");
    }
}
