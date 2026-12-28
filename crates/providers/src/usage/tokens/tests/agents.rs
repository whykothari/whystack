use super::*;
use std::fs;

const HOUR: u64 = 24;

fn shutdown(id: &str, input: u64, extra: &str) -> String {
    let (cached, output) = (input / 2, input / 10);
    format!(
        r#"{{"type":"session.shutdown","id":"{id}","timestamp":"1970-01-02T00:30:00.000Z"{extra},"data":{{"modelMetrics":{{"claude-opus-5":{{"requests":{{"count":1}},"usage":{{"inputTokens":{input},"cacheReadTokens":{cached},"cacheWriteTokens":10,"outputTokens":{output},"reasoningTokens":4}}}}}}}}}}"#
    )
}

#[test]
fn counts_only_what_a_resumed_copilot_session_adds() {
    let log = [
        r#"{"type":"session.start","timestamp":"1970-01-02T00:00:00Z","data":{}}"#.to_string(),
        shutdown("a", 1000, ""),
        "{broken".to_string(),
        shutdown("a2", 1000, r#","checkpoint":true"#),
        shutdown("b", 1600, ""),
        shutdown("c", 200, ""),
    ]
    .join("\n");
    let recs = agent_tokens::read(Kind::Copilot, &log);
    let tokens: Vec<[u64; 6]> = recs.iter().map(|r| r.tokens).collect();
    assert_eq!(tokens, [[490, 500, 10, 0, 100, 4], [300, 300, 0, 0, 60, 0], [90, 100, 10, 0, 20, 4]]);
    assert_eq!((recs[0].hour, recs[0].model.as_str()), (HOUR, "claude-opus-5"));
    assert_eq!(recs[0].key.as_deref(), Some("a:claude-opus-5"));
}

#[test]
fn reads_antigravity_turns_without_the_effort_in_the_model() {
    let log = r#"{"step_index":0,"type":"USER_INPUT","created_at":"1970-01-02T00:00:00Z","content":"x"}
not json
{"step_index":1,"type":"PLANNER_RESPONSE","created_at":"1970-01-02T00:00:03Z","model":"gemini-4-hydrogen-high","input_tokens":2853,"cache_read_tokens":9516,"output_tokens":158}"#;
    let recs = agent_tokens::read(Kind::Antigravity, log);
    assert_eq!(recs.len(), 1);
    assert_eq!((recs[0].hour, recs[0].model.as_str()), (HOUR, "gemini-4-hydrogen"));
    assert_eq!(recs[0].tokens, [2853, 9516, 0, 0, 158, 0]);
}

#[test]
fn reads_each_model_of_a_grok_turn() {
    let file = r#"{"sessionId":"s","turns":[
        {"turnId":"t1","endedAt":"1970-01-02T00:00:00Z","inputTokens":100,"modelUsage":{
            "grok-4.6":{"inputTokens":100,"cachedReadTokens":30,"cacheCreationTokens":0,"outputTokens":20,"reasoningTokens":3,"totalTokens":120},
            "grok-mini":{"inputTokens":70,"cachedReadTokens":30,"outputTokens":20,"totalTokens":120}}},
        {"turnId":"t2","endedAt":"1970-01-02T01:00:00Z","primaryModelId":"grok-4.6","inputTokens":5,"outputTokens":1,"totalTokens":6},
        {"turnId":"t3","endedAt":"bad","primaryModelId":"grok-4.6","inputTokens":5}]}"#;
    let recs = agent_tokens::read(Kind::Grok, file);
    let tokens: Vec<[u64; 6]> = recs.iter().map(|r| r.tokens).collect();
    assert_eq!(tokens, [[70, 30, 0, 0, 20, 3], [70, 30, 0, 0, 20, 0], [5, 0, 0, 0, 1, 0]]);
    assert_eq!(recs[0].key.as_deref(), Some("t1:grok-4.6"));
    assert!(agent_tokens::read(Kind::Grok, "{half").is_empty());
}

#[test]
fn leaves_out_grok_subagents_that_their_parent_counts() {
    let dir = std::env::temp_dir().join(format!("whystack-grok-{}", std::process::id()));
    let grok = SOURCES.iter().position(|s| s.kind == Kind::Grok).unwrap();
    for session in ["parent", "child", "other"] {
        fs::create_dir_all(dir.join(session)).unwrap();
        fs::write(dir.join(session).join("usage.json"), "{}").unwrap();
    }
    fs::create_dir_all(dir.join("parent/subagents/one")).unwrap();
    fs::write(dir.join("parent/subagents/one/meta.json"), r#"{"subagent_id":"child"}"#).unwrap();
    let mut files = Vec::new();
    scan(&dir, SystemTime::UNIX_EPOCH, grok, true, &mut files);
    agent_tokens::drop_grok_children(&mut files);
    let mut left: Vec<_> = files.iter().map(|f| f.0.strip_prefix(&dir).unwrap().to_path_buf()).collect();
    left.sort();
    assert_eq!(left, [PathBuf::from("other/usage.json"), PathBuf::from("parent/usage.json")]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn reads_all_usage_entries_of_pi() {
    let log = r#"{"type":"session","version":3,"id":"u","timestamp":"1970-01-02T00:00:00.000Z","cwd":"/p"}
{"type":"message","id":"a","timestamp":"1970-01-02T00:00:01.000Z","message":{"role":"assistant","provider":"anthropic","model":"claude-sonnet-5","usage":{"input":10,"output":20,"cacheRead":300,"cacheWrite":40,"cacheWrite1h":15,"reasoning":5,"totalTokens":370}}}
{"type":"message","id":"b","timestamp":
{"type":"usage","id":"c","timestamp":"1970-01-02T00:00:02.000Z","kind":"cache_warm","provider":"anthropic","model":"claude-sonnet-5","usage":{"input":0,"output":0,"cacheRead":50,"cacheWrite":0}}
{"type":"message","id":"d","timestamp":"1970-01-02T00:00:03.000Z","message":{"role":"user","content":"hi"}}
{"type":"compaction","id":"e","timestamp":"1970-01-02T00:00:04.000Z","usage":{"input":7,"output":1}}"#;
    let recs = agent_tokens::read(Kind::Pi, log);
    let read: Vec<(&str, [u64; 6])> = recs.iter().map(|r| (r.model.as_str(), r.tokens)).collect();
    assert_eq!(
        read,
        [
            ("claude-sonnet-5", [10, 300, 40, 15, 20, 5]),
            ("claude-sonnet-5", [0, 50, 0, 0, 0, 0]),
            ("tools and summaries", [7, 0, 0, 0, 1, 0]),
        ]
    );
    let fork = agent_tokens::read(Kind::Pi, log);
    assert_eq!(once([(0, "pi", recs), (1, "pi", fork)].into_iter()).len(), 3);
}

#[test]
fn prices_the_models_of_each_agent() {
    let rate = json!({ "input_cost_per_token": 1.0, "output_cost_per_token": 2.0 });
    let table = model_prices::parse(&json!({
        "github_copilot/claude-opus-4.8": rate, "gemini/gemini-4-hydrogen": rate, "xai/grok-4.6": rate
    }));
    for model in ["claude-opus-4.8", "gemini-4-hydrogen", "grok-4.6", "anthropic/claude-opus-4.8"] {
        assert!(model_prices::lookup(&table, model).is_some(), "{model}");
    }
    assert!(model_prices::lookup(&table, "tools and summaries").is_none());
}
