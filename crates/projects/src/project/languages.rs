use crate::workspace::allowed;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use whystack_base::run_program::{self, Spec};

type Language = (&'static str, &'static str, &'static [&'static str]);

const LANGUAGES: [Language; 31] = [
    ("Astro", "#ff5a03", &["astro"]),
    ("C", "#555555", &["c", "h"]),
    ("C#", "#178600", &["cs"]),
    ("C++", "#f34b7d", &["cc", "cpp", "cxx", "hpp"]),
    ("CSS", "#663399", &["css"]),
    ("Dart", "#00b4ab", &["dart"]),
    ("Elixir", "#6e4a7e", &["ex", "exs"]),
    ("Go", "#00add8", &["go"]),
    ("HTML", "#e34c26", &["html", "htm"]),
    ("Haskell", "#5e5086", &["hs"]),
    ("Java", "#b07219", &["java"]),
    ("JavaScript", "#f1e05a", &["js", "jsx", "mjs", "cjs"]),
    ("Jupyter Notebook", "#da5b0b", &["ipynb"]),
    ("Kotlin", "#a97bff", &["kt", "kts"]),
    ("Liquid", "#67b8de", &["liquid"]),
    ("Lua", "#000080", &["lua"]),
    ("MDX", "#fcb32c", &["mdx"]),
    ("Objective-C", "#438eff", &["m", "mm"]),
    ("PHP", "#4f5d95", &["php"]),
    ("Python", "#3572a5", &["py"]),
    ("R", "#198ce7", &["r"]),
    ("Ruby", "#701516", &["rb"]),
    ("Rust", "#dea584", &["rs"]),
    ("SCSS", "#c6538c", &["scss", "sass"]),
    ("SQL", "#e38c00", &["sql"]),
    ("Scala", "#c22d40", &["scala"]),
    ("Shell", "#89e051", &["sh", "bash", "zsh"]),
    ("Svelte", "#ff3e00", &["svelte"]),
    ("Swift", "#f05138", &["swift"]),
    ("TypeScript", "#3178c6", &["ts", "tsx", "mts", "cts"]),
    ("Vue", "#41b883", &["vue"]),
];

const NOT_OURS: [&str; 6] = ["node_modules", "vendor", "third_party", "dist", "build", "Pods"];

fn language_of(path: &str) -> Option<usize> {
    let (folders, file) = path.rsplit_once('/').unwrap_or(("", path));
    if folders.split('/').any(|part| NOT_OURS.contains(&part)) || file.contains(".min.") {
        return None;
    }
    let kind = file.rsplit_once('.')?.1.to_lowercase();
    LANGUAGES.iter().position(|(_, _, kinds)| kinds.contains(&kind.as_str()))
}

fn read(dir: &Path) -> Vec<Value> {
    let args = ["ls-files", "--cached", "--others", "--exclude-standard", "-z"];
    let found = run_program::run_ok(Spec::new("git").arg("-C").arg(dir).args(args)).unwrap_or_default();
    let mut sums: BTreeMap<usize, u64> = BTreeMap::new();
    for path in found.split('\0') {
        if let Some(at) = language_of(path)
            && let Ok(meta) = fs::symlink_metadata(dir.join(path))
            && meta.is_file()
        {
            *sums.entry(at).or_default() += meta.len();
        }
    }
    let mut rows: Vec<_> = sums.into_iter().filter(|(_, bytes)| *bytes > 0).collect();
    rows.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
    rows.iter()
        .map(|(at, bytes)| json!({ "name": LANGUAGES[*at].0, "color": LANGUAGES[*at].1, "bytes": bytes }))
        .collect()
}

pub fn languages_json(dir: &str) -> Result<String, String> {
    Ok(json!({ "languages": read(&allowed(dir)?) }).to_string())
}

#[cfg(test)]
mod tests;
