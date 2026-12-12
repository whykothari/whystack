use crate::terminal::{columns, fail, say};
use serde_json::Value;
use std::process::ExitCode;
use whystack_providers::usage::skill_loads::count_usage;

fn number(value: &Value) -> String {
    value.as_u64().unwrap_or(0).to_string()
}

pub fn run() -> ExitCode {
    let usage = match count_usage() {
        Ok(usage) => usage,
        Err(e) => return fail(&e, 1),
    };
    let ids: Vec<&str> = usage["providers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["logs"] == true)
        .filter_map(|p| p["id"].as_str())
        .collect();
    if ids.is_empty() {
        say("no agent with logs is connected to whystack. Connect one on the Providers page of whystack ui");
        return ExitCode::SUCCESS;
    }
    let head = ["skill"].into_iter().chain(ids.iter().copied()).chain(["total"]);
    let mut table = vec![head.map(str::to_string).collect::<Vec<_>>()];
    for skill in usage["skills"].as_array().into_iter().flatten() {
        let mut row = vec![skill["name"].as_str().unwrap_or_default().to_string()];
        row.extend(ids.iter().map(|id| number(&skill["by"][id])));
        row.push(number(&skill["total"]));
        table.push(row);
    }
    print!("{}", columns(&table));
    ExitCode::SUCCESS
}
