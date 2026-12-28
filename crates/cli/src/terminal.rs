use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use whystack_engine::{Line, Outcome, Plan};

pub fn say(text: &str) {
    println!("whystack: {text}");
}

pub fn fail(text: &str, code: u8) -> ExitCode {
    eprintln!("whystack: {text}");
    ExitCode::from(code)
}

pub fn print(out: &[Line]) {
    for line in out {
        match line {
            Line::Say(t) => say(t),
            Line::Raw(t) => println!("{t}"),
        }
    }
}

pub fn done(outcome: Outcome) -> ExitCode {
    print(&outcome.out);
    if outcome.stale {
        return fail("the files changed after the plan, so nothing changed. Run again", 1);
    }
    if outcome.ok { ExitCode::SUCCESS } else { ExitCode::from(1) }
}

pub fn planned(plan: Result<Plan, String>) -> ExitCode {
    match plan {
        Ok(plan) => {
            print(&plan.out);
            plan.error.map_or(ExitCode::SUCCESS, |e| fail(&e, 1))
        }
        Err(e) => fail(&e, 1),
    }
}

pub fn told(result: Result<Vec<String>, String>) -> ExitCode {
    match result {
        Ok(said) => {
            said.iter().for_each(|line| say(line));
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, 1),
    }
}

pub fn confirm(question: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    print!("{question} [y/N] ");
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let mut reply = String::new();
    let _ = std::io::stdin().read_line(&mut reply);
    matches!(reply.trim(), "y" | "Y" | "yes")
}

pub fn folder(arg: Option<&str>) -> Result<PathBuf, String> {
    let dir = arg.unwrap_or(".");
    std::fs::canonicalize(dir).map_err(|_| format!("{dir} is no folder"))
}

pub fn flag(args: &[String], name: &str) -> Result<bool, String> {
    match args.iter().find(|a| *a != name) {
        Some(other) => Err(format!("unknown option {other}")),
        None => Ok(!args.is_empty()),
    }
}

pub fn columns(rows: &[Vec<String>]) -> String {
    let count = rows.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..count)
        .map(|i| rows.iter().filter_map(|r| r.get(i)).map(|c| c.chars().count()).max().unwrap_or(0))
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

    #[test]
    fn flag_takes_only_its_name() {
        let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        assert_eq!(flag(&args(&[]), "--yes"), Ok(false));
        assert_eq!(flag(&args(&["--yes"]), "--yes"), Ok(true));
        assert!(flag(&args(&["--no"]), "--yes").is_err());
    }
}
