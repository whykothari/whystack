use serde_json::{Value, json};
use whystack_base::json_paths::pretty;

pub const FIRST: &str = "0.1.0";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Patch,
    Minor,
    Major,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::Patch => "patch",
            Level::Minor => "minor",
            Level::Major => "major",
        }
    }
}

pub fn bump(version: &str, level: Level) -> String {
    let mut parts = version.trim().trim_start_matches('v').split('.').map(|part| {
        let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<u32>().ok()
    });
    let (major, minor, patch) = match parts.next().flatten() {
        Some(major) => (major, parts.next().flatten().unwrap_or(0), parts.next().flatten().unwrap_or(0)),
        None => (0, 1, 0),
    };
    match level {
        Level::Patch => format!("{major}.{minor}.{}", patch.saturating_add(1)),
        Level::Minor => format!("{major}.{}.0", minor.saturating_add(1)),
        Level::Major => format!("{}.0.0", major.saturating_add(1)),
    }
}

struct Front<'a> {
    lines: Vec<&'a str>,
    end: usize,
    metadata: Option<usize>,
    version: Option<usize>,
    top: Option<usize>,
}

impl<'a> Front<'a> {
    fn of(text: &'a str) -> Option<Self> {
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        if lines.first()?.trim_end() != "---" {
            return None;
        }
        let end = 1 + lines[1..].iter().position(|l| l.trim_end() == "---")?;
        let metadata = (1..end).find(|&i| lines[i].starts_with("metadata:"));
        let mut front = Front { lines, end, metadata, version: None, top: None };
        let indent = front.indent();
        let version = front
            .children()
            .find(|&i| front.lines[i].strip_prefix(indent).is_some_and(|rest| rest.starts_with("version:")));
        front.version = version;
        let inline = front.inline().is_some_and(|list| list.split(',').any(is_version));
        if front.version.is_none() && !inline {
            front.top = (1..end)
                .find(|&i| front.lines[i].strip_prefix("version:").is_some_and(|value| !value.trim().is_empty()));
        }
        Some(front)
    }

    fn children(&self) -> impl Iterator<Item = usize> + '_ {
        let start = self.metadata.map_or(self.end, |at| at + 1);
        (start..self.end)
            .take_while(|&i| self.lines[i].starts_with([' ', '\t']) || self.lines[i].trim().is_empty())
            .filter(|&i| !self.lines[i].trim().is_empty())
    }

    fn indent(&self) -> &'a str {
        let first = self.children().next().map_or("", |i| self.lines[i]);
        &first[..first.len() - first.trim_start().len()]
    }

    fn inline(&self) -> Option<&'a str> {
        let value = self.lines[self.metadata?]["metadata:".len()..].trim();
        value.strip_prefix('{')?.strip_suffix('}')
    }

    fn bare(&self, at: usize) -> bool {
        self.lines[at]["metadata:".len()..].trim().is_empty() && self.children().all(|i| Some(i) == self.version)
    }
}

fn is_version(pair: &str) -> bool {
    pair.trim_start().starts_with("version:")
}

fn value_of(pair: &str) -> String {
    let value = pair.split_once(':').map_or("", |(_, v)| v).trim();
    let quoted = ['"', '\''].into_iter().find_map(|q| value.strip_prefix(q)?.split(q).next());
    quoted.unwrap_or_else(|| value.split(" #").next().unwrap_or("").trim()).to_string()
}

pub fn skill_version(text: &str) -> Option<String> {
    let front = Front::of(text)?;
    let own = match front.version.or(front.top) {
        Some(at) => Some(value_of(front.lines[at])),
        None => front.inline().and_then(|list| list.split(',').find(|p| is_version(p)).map(value_of)),
    };
    Some(own.filter(|v| !v.is_empty()).unwrap_or_else(|| FIRST.to_string()))
}

pub fn skill_without_version(text: &str) -> String {
    let Some(front) = Front::of(text) else {
        return text.to_string();
    };
    let mut lines: Vec<String> = front.lines.iter().map(|l| l.to_string()).collect();
    if let Some(top) = front.top {
        lines[top].clear();
    }
    let Some(at) = front.metadata else {
        return lines.concat();
    };
    if let Some(list) = front.inline() {
        let kept: Vec<&str> = list.split(',').filter(|p| !is_version(p)).map(str::trim).collect();
        lines[at] = format!("metadata: {{{}}}\n", kept.join(","));
    }
    if let Some(version) = front.version {
        lines[version].clear();
    }
    if front.bare(at) {
        lines[at].clear();
    }
    lines.concat()
}

pub fn skill_with_version(text: &str, version: &str) -> Option<String> {
    let front = Front::of(text)?;
    let mut lines: Vec<String> = front.lines.iter().map(|l| l.to_string()).collect();
    let end = if front.lines[0].ends_with("\r\n") { "\r\n" } else { "\n" };
    if let Some(at) = front.version.or(front.top) {
        let line = front.lines[at];
        let indent = &line[..line.len() - line.trim_start().len()];
        lines[at] = format!("{indent}version: \"{version}\"{end}");
        return Some(lines.concat());
    }
    let Some(at) = front.metadata else {
        lines.insert(front.end, format!("metadata:{end}  version: \"{version}\"{end}"));
        return Some(lines.concat());
    };
    if let Some(list) = front.inline() {
        let mut pairs = vec![format!("version: \"{version}\"")];
        pairs.extend(list.split(',').filter(|p| !is_version(p) && !p.trim().is_empty()).map(|p| p.trim().to_string()));
        lines[at] = format!("metadata: {{{}}}{end}", pairs.join(", "));
        return Some(lines.concat());
    }
    let indent = match front.indent() {
        "" => "  ",
        indent => indent,
    };
    lines.insert(at + 1, format!("{indent}version: \"{version}\"{end}"));
    Some(lines.concat())
}

pub fn manifest_version(text: &str) -> Option<String> {
    let value: Value = serde_json::from_str(text).ok()?;
    let found = value.as_object()?.get("version").and_then(Value::as_str).unwrap_or_default();
    Some(if found.is_empty() { FIRST.to_string() } else { found.to_string() })
}

pub fn manifest_without_version(text: &str) -> String {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(mut map)) => {
            map.shift_remove("version");
            Value::Object(map).to_string()
        }
        _ => text.to_string(),
    }
}

pub fn manifest_with_version(text: &str, version: &str) -> Option<String> {
    let mut value: Value = serde_json::from_str(text).ok()?;
    let old = value.as_object()?.get("version").cloned();
    value["version"] = json!(version);
    if let Some(old) = old {
        let quoted = old.to_string();
        for (at, _) in text.match_indices("\"version\"") {
            let start = at + "\"version\"".len();
            let rest = &text[start..];
            let Some(tail) = rest.trim_start().strip_prefix(':').map(str::trim_start) else { continue };
            if !tail.starts_with(&quoted) {
                continue;
            }
            let from = text.len() - tail.len();
            let new = format!("{}{}{}", &text[..from], json!(version), &text[from + quoted.len()..]);
            if serde_json::from_str::<Value>(&new).is_ok_and(|v| v == value) {
                return Some(new);
            }
        }
    }
    Some(pretty(&value))
}
