use crate::terminal::{columns, fail, say};
use std::process::ExitCode;

pub fn run(part: Option<&str>) -> ExitCode {
    let file = match whystack_base::whystack_folders::state_dir() {
        Ok(state) => state.join("changelog"),
        Err(e) => return fail(&e, 1),
    };
    let Ok(text) = std::fs::read_to_string(&file) else {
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
