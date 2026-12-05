use super::*;

fn priced(rates: Value) -> Row {
    let table = model_prices::parse(&json!({ "m": rates }));
    let mut row = Row::default();
    let rec = Rec {
        hour: 0,
        key: None,
        model: "m".into(),
        fast: false,
        tokens: [100, 1000, 300, 200, 50, 0],
    };
    add_rec(&mut row, &rec, &table);
    row
}

#[test]
fn leaves_a_cost_empty_without_its_rate() {
    let all = json!({
        "input_cost_per_token": 1.0, "output_cost_per_token": 2.0,
        "cache_read_input_token_cost": 0.1, "cache_creation_input_token_cost": 1.25,
        "cache_creation_input_token_cost_above_1hr": 2.0
    });
    let row = priced(all.clone());
    assert_eq!(
        row.cost,
        Some([Some(100.0), Some(100.0), Some(525.0), Some(100.0)])
    );
    assert_eq!(row.savings, Some(900.0));

    let mut no_1h = all.clone();
    no_1h
        .as_object_mut()
        .map(|o| o.remove("cache_creation_input_token_cost_above_1hr"));
    let row = priced(no_1h);
    assert_eq!(
        row.cost,
        Some([Some(100.0), Some(100.0), None, Some(100.0)])
    );
    assert_eq!(row.savings, Some(900.0));

    let mut no_read = all;
    no_read
        .as_object_mut()
        .map(|o| o.remove("cache_read_input_token_cost"));
    let row = priced(no_read);
    assert_eq!(
        row.cost,
        Some([Some(100.0), None, Some(525.0), Some(100.0)])
    );
    assert_eq!(row.savings, None);
}

#[test]
fn reads_times() {
    assert_eq!(parse_time("1970-01-01T00:00:01.5Z"), Some(1500));
    assert_eq!(parse_time("2000-03-01T00:00:00Z"), Some(951_868_800_000));
    assert_eq!(parse_time("1970-01-01T05:30:00+05:30"), Some(0));
    assert_eq!(parse_time("not a time"), None);
}

#[test]
fn reads_claude_requests() {
    let line = r#"{"type":"assistant","timestamp":"1970-01-01T02:10:00Z","requestId":"r1","message":{"id":"m1","model":"claude-opus-4-5","usage":{"input_tokens":10,"cache_read_input_tokens":200,"cache_creation_input_tokens":30,"cache_creation":{"ephemeral_1h_input_tokens":5},"output_tokens":40,"iterations":[{"type":"advisor_message","model":"claude-haiku-4-5","input_tokens":3,"output_tokens":4}]}}}"#;
    let recs = read_claude(line);
    assert_eq!(recs.len(), 2);
    assert_eq!(recs[0].hour, 2);
    assert_eq!(recs[0].key.as_deref(), Some("m1:r1"));
    assert_eq!(recs[0].tokens, [10, 200, 30, 5, 40, 0]);
    assert_eq!(recs[1].model, "claude-haiku-4-5");
    let synthetic = line.replace("claude-opus-4-5", "<synthetic>");
    assert!(read_claude(&synthetic).is_empty());
}

#[test]
fn reads_codex_turns_once() {
    let log = [
        r#"{"type":"session_meta","timestamp":"1970-01-01T00:00:00Z","payload":{"id":"s"}}"#,
        r#"{"type":"turn_context","timestamp":"1970-01-01T00:00:01Z","payload":{"model":"gpt-5-codex"}}"#,
        r#"{"type":"event_msg","timestamp":"1970-01-01T00:00:02Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":100,"cached_input_tokens":60,"output_tokens":20,"reasoning_output_tokens":5,"total_tokens":120},"total_token_usage":{"input_tokens":100,"cached_input_tokens":60,"output_tokens":20,"reasoning_output_tokens":5,"total_tokens":120}}}}"#,
        r#"{"type":"event_msg","timestamp":"1970-01-01T00:00:03Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":100,"cached_input_tokens":60,"output_tokens":20,"reasoning_output_tokens":5,"total_tokens":120},"total_token_usage":{"input_tokens":100,"cached_input_tokens":60,"output_tokens":20,"reasoning_output_tokens":5,"total_tokens":120}}}}"#,
    ]
    .join("\n");
    let recs = read_codex(&log);
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0].tokens, [40, 60, 0, 0, 20, 5]);
    assert_eq!(recs[0].model, "gpt-5-codex");
}

#[test]
fn skips_the_copied_history_of_a_fork() {
    let log = [
        r#"{"type":"session_meta","timestamp":"1970-01-01T00:00:00Z","payload":{"id":"s","forked_from_id":"p"}}"#,
        r#"{"type":"turn_context","timestamp":"1970-01-01T00:00:00.010Z","payload":{"model":"gpt-5"}}"#,
        r#"{"type":"event_msg","timestamp":"1970-01-01T00:00:00.020Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":9,"output_tokens":1,"total_tokens":10},"total_token_usage":{"input_tokens":9,"output_tokens":1,"total_tokens":10}}}}"#,
        r#"{"type":"event_msg","timestamp":"1970-01-01T00:00:09Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":5,"output_tokens":2,"total_tokens":7},"total_token_usage":{"input_tokens":14,"output_tokens":3,"total_tokens":17}}}}"#,
    ]
    .join("\n");
    let recs = read_codex(&log);
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0].tokens[UNCACHED], 5);
}
fn claude(at: &str, usage: &str) -> String {
    format!(
        r#"{{"type":"assistant","timestamp":"{at}","requestId":"r1","message":{{"id":"m1","model":"claude-opus-4-5","usage":{usage}}}}}"#
    )
}

#[test]
fn counts_a_resumed_claude_message_once() {
    let full = r#"{"input_tokens":2,"cache_read_input_tokens":900,"cache_creation_input_tokens":30,"output_tokens":70}"#;
    let zero = r#"{"input_tokens":0,"cache_read_input_tokens":0,"cache_creation_input_tokens":0,"output_tokens":0}"#;
    let first = [
        claude("1970-01-01T00:00:01Z", full),
        claude("1970-01-01T00:00:02Z", full),
    ]
    .join("\n");
    let resumed = [
        claude("1970-01-01T00:00:01Z", full),
        claude("1970-01-01T00:00:02Z", zero),
    ]
    .join("\n");
    let read = vec![
        (0, "claude", read_claude(&first)),
        (1, "claude", read_claude(&resumed)),
    ];
    let recs = once(read.into_iter());
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0].0.tokens, [2, 900, 30, 0, 70, 0]);
}

#[test]
fn skips_fork_copies_by_thread_id() {
    let usage = |n: u64| {
        format!(
            r#"{{"input_tokens":{n},"output_tokens":1,"total_tokens":{}}}"#,
            n + 1
        )
    };
    let record = |at: &str, thread: &str, n: u64| {
        format!(
            r#"{{"type":"token_usage_record","timestamp":"{at}","payload":{{"response_id":"x","thread_id":"{thread}","usage":{}}}}}"#,
            usage(n)
        )
    };
    let log = [
        r#"{"type":"session_meta","timestamp":"1970-01-01T00:00:00Z","payload":{"id":"c","forked_from_id":"p"}}"#.to_string(),
        r#"{"type":"turn_context","timestamp":"1970-01-01T00:00:00.010Z","payload":{"model":"gpt-5"}}"#.to_string(),
        record("1970-01-01T00:00:00.020Z", "p", 9),
        record("1970-01-01T00:00:00.300Z", "c", 5),
        record("1970-01-01T00:00:09Z", "c", 4),
    ]
    .join("\n");
    let recs = read_codex(&log);
    let counts: Vec<u64> = recs.iter().map(|r| r.tokens[UNCACHED]).collect();
    assert_eq!(counts, [5, 4]);
}

#[test]
fn counts_two_equal_codex_requests() {
    let count = |at: &str, total: Option<u64>| {
        let total = total.map_or(String::new(), |t| {
            format!(
                r#","total_token_usage":{{"input_tokens":{t},"output_tokens":0,"total_tokens":{t}}}"#
            )
        });
        format!(
            r#"{{"type":"event_msg","timestamp":"{at}","payload":{{"type":"token_count","info":{{"last_token_usage":{{"input_tokens":10,"output_tokens":0,"total_tokens":10}}{total}}}}}}}"#
        )
    };
    let start =
        r#"{"type":"turn_context","timestamp":"1970-01-01T00:00:00Z","payload":{"model":"gpt-5"}}"#;
    let with_total = [
        start.to_string(),
        count("1970-01-01T00:00:01Z", Some(10)),
        count("1970-01-01T00:00:02Z", Some(10)),
        count("1970-01-01T00:00:03Z", Some(20)),
    ]
    .join("\n");
    assert_eq!(read_codex(&with_total).len(), 2);
    let without_total = [
        start.to_string(),
        count("1970-01-01T00:00:01Z", None),
        count("1970-01-01T00:00:02Z", None),
    ]
    .join("\n");
    assert_eq!(read_codex(&without_total).len(), 2);
}
