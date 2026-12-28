use super::*;
use std::fs;
use std::path::Path;

const EFFORTS: [&str; 5] = ["-low", "-medium", "-high", "-xhigh", "-max"];
const PI_EXTRAS: &str = "tools and summaries";

pub(super) fn read(kind: Kind, text: &str) -> Vec<Rec> {
    match kind {
        Kind::Copilot => read_copilot(text),
        Kind::Antigravity => values(text).filter_map(|r| antigravity(&r)).collect(),
        Kind::Grok => read_grok(text),
        Kind::Pi => values(text).filter_map(|r| pi(&r)).collect(),
        Kind::Claude => read_claude(text),
        Kind::Codex => read_codex(text),
    }
}

pub(super) fn read_log(path: &Path, from: u64) -> Option<(u64, String)> {
    if path.ends_with("usage.json") {
        let text = fs::read_to_string(path).ok()?;
        return Some((text.len() as u64, text));
    }
    read_lines(path, from)
}

fn values(text: &str) -> impl Iterator<Item = Value> {
    text.lines().filter_map(|l| serde_json::from_str(l).ok())
}

fn hour_at(time: &Value) -> Option<u64> {
    u64::try_from(parse_time(time.as_str()?)?.div_euclid(3_600_000)).ok()
}

pub(crate) fn rec(key: Option<String>, hour: u64, model: &str, tokens: [u64; 6]) -> Option<Rec> {
    let used = !model.is_empty() && tokens.iter().any(|n| *n > 0);
    used.then(|| Rec { key, hour, model: model.to_string(), fast: false, tokens })
}

fn read_copilot(text: &str) -> Vec<Rec> {
    let mut before: HashMap<String, [u64; 6]> = HashMap::new();
    let mut out = Vec::new();
    for record in values(text).filter(|r| r["type"] == "session.shutdown" && r["checkpoint"] != true) {
        let Some(hour) = hour_at(&record["timestamp"]) else { continue };
        let now: HashMap<String, [u64; 6]> = record["data"]["modelMetrics"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(model, metric)| (model.clone(), copilot_tokens(&metric["usage"])))
            .collect();
        let grown = before
            .iter()
            .all(|(model, old)| now.get(model).is_some_and(|new| new.iter().zip(old).all(|(new, old)| new >= old)));
        for (model, tokens) in &now {
            let old = before.get(model).filter(|_| grown).copied().unwrap_or_default();
            let key = record["id"].as_str().map(|id| format!("{id}:{model}"));
            out.extend(rec(key, hour, model, std::array::from_fn(|i| tokens[i] - old[i])));
        }
        before = now;
    }
    out
}

fn copilot_tokens(usage: &Value) -> [u64; 6] {
    let n = |key: &str| count(&usage[key]);
    let (cached, write, output) = (n("cacheReadTokens"), n("cacheWriteTokens"), n("outputTokens"));
    let uncached = n("inputTokens").saturating_sub(cached + write);
    [uncached, cached, write, 0, output, n("reasoningTokens").min(output)]
}

fn antigravity(record: &Value) -> Option<Rec> {
    let model = record["model"].as_str()?;
    let model = EFFORTS.iter().find_map(|e| model.strip_suffix(e)).unwrap_or(model);
    let n = |key: &str| count(&record[key]);
    let tokens = [n("input_tokens"), n("cache_read_tokens"), 0, 0, n("output_tokens"), 0];
    rec(None, hour_at(&record["created_at"])?, model, tokens)
}

fn read_grok(text: &str) -> Vec<Rec> {
    let file: Value = serde_json::from_str(text).unwrap_or_default();
    file["turns"].as_array().into_iter().flatten().flat_map(grok_turn).collect()
}

fn grok_turn(turn: &Value) -> Vec<Rec> {
    let Some(hour) = hour_at(&turn["endedAt"]) else {
        return Vec::new();
    };
    let row = |model: &str, usage: &Value| {
        let key = turn["turnId"].as_str().map(|id| format!("{id}:{model}"));
        rec(key, hour, model, grok_tokens(usage))
    };
    match turn["modelUsage"].as_object().filter(|m| !m.is_empty()) {
        Some(models) => models.iter().filter_map(|(model, usage)| row(model, usage)).collect(),
        None => row(turn["primaryModelId"].as_str().unwrap_or(""), turn).into_iter().collect(),
    }
}

fn grok_tokens(usage: &Value) -> [u64; 6] {
    let n = |key: &str| count(&usage[key]);
    let (input, output) = (n("inputTokens"), n("outputTokens"));
    let (cached, write) = (n("cachedReadTokens"), n("cacheCreationTokens"));
    let apart = cached + write > 0 && n("totalTokens") == input + cached + write + output;
    let uncached = if apart { input } else { input.saturating_sub(cached + write) };
    [uncached, cached, write, 0, output, n("reasoningTokens").min(output)]
}

pub(super) fn drop_grok_children(files: &mut Vec<LogFile>) {
    let children: HashSet<String> = files
        .iter()
        .filter(|f| f.0.ends_with("usage.json"))
        .filter_map(|f| fs::read_dir(f.0.with_file_name("subagents")).ok())
        .flat_map(|dir| dir.flatten())
        .flat_map(|child| {
            let meta = load(&child.path().join("meta.json")).unwrap_or_default();
            let ids = ["child_session_id", "subagent_id"].map(|key| meta[key].as_str().map(str::to_string));
            ids.into_iter().flatten().chain([child.file_name().to_string_lossy().into_owned()])
        })
        .collect();
    files.retain(|f| {
        let session = f.0.parent().and_then(Path::file_name).map(|n| n.to_string_lossy());
        !f.0.ends_with("usage.json") || !session.is_some_and(|s| children.contains(s.as_ref()))
    });
}

fn pi(record: &Value) -> Option<Rec> {
    let message = &record["message"];
    let (usage, model) = match record["type"].as_str()? {
        "message" if message["role"] == "assistant" => {
            (&message["usage"], message["responseModel"].as_str().or(message["model"].as_str())?)
        }
        "message" if message["role"] == "toolResult" => (&message["usage"], PI_EXTRAS),
        "usage" => (&record["usage"], record["model"].as_str()?),
        "compaction" | "branch_summary" => (&record["usage"], PI_EXTRAS),
        _ => return None,
    };
    let time = &record["timestamp"];
    let key = record["id"].as_str().map(|id| format!("{id}:{}", time.as_str().unwrap_or("")));
    let n = |key: &str| count(&usage[key]);
    let (write, output) = (n("cacheWrite"), n("output"));
    let tokens = [n("input"), n("cacheRead"), write, n("cacheWrite1h").min(write), output, n("reasoning").min(output)];
    rec(key, hour_at(time)?, model, tokens)
}
