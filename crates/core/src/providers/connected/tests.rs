use super::*;

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn finds_installed_and_signed_in() {
    let read = json!({ "companies": [
        { "products": [
            { "id": "claude", "path": "~/bin/claude", "auth": { "state": "signed_in" } },
            { "id": "codex", "path": "~/bin/codex", "auth": { "state": "signed_out" } },
        ] },
        { "products": [
            { "id": "grok", "path": "~/bin/grok", "auth": { "state": "unknown" } },
            { "id": "cursor", "path": null, "app": "/Applications/Cursor.app", "auth": { "state": "unknown" } },
            { "id": "opencode", "path": null, "app": null, "auth": null },
            { "id": "nobody", "path": "~/bin/nobody" },
        ] },
    ] });
    assert_eq!(found_ids(&read), ids(&["claude", "cursor"]));
}

#[test]
fn the_move_keeps_only_signed_in_agents() {
    let state = State::moved_from(&ids(&["claude", "cursor"]));
    assert_eq!(state.connected, ids(&["claude"]));
    assert_eq!(state.moved, ids(&["claude"]));
    assert_eq!(
        state.events,
        vec![Event {
            id: "cursor".into(),
            kind: "new"
        }]
    );
    assert!(!state.usable("cursor"));
}

#[test]
fn a_change_waits_for_you() {
    let mut state = State::moved_from(&ids(&["claude", "codex"]));
    assert!(state.usable("codex"));
    state.detect(&ids(&["claude", "opencode"]));
    assert_eq!(
        state.events,
        vec![
            Event {
                id: "opencode".into(),
                kind: "new"
            },
            Event {
                id: "codex".into(),
                kind: "gone"
            },
        ]
    );
    assert!(!state.usable("codex"));
    assert!(!state.usable("opencode"));
    state.detect(&ids(&["claude", "opencode"]));
    assert_eq!(state.events.len(), 2);
    state.detect(&ids(&["claude", "opencode", "codex"]));
    assert_eq!(state.events.len(), 2);
    assert!(state.usable("codex"));
    state.set("opencode", true);
    state.done("codex");
    assert!(state.events.is_empty());
    assert!(state.usable("opencode"));
}

#[test]
fn a_disconnected_agent_asks_only_after_a_change() {
    let mut state = State::moved_from(&ids(&["claude", "cursor"]));
    state.set("cursor", true);
    state.set("cursor", false);
    state.detect(&ids(&["claude", "cursor"]));
    state.detect(&ids(&["claude"]));
    assert!(state.events.is_empty());
    state.detect(&ids(&["claude", "cursor"]));
    assert_eq!(
        state.events,
        vec![Event {
            id: "cursor".into(),
            kind: "new"
        }]
    );
    assert!(!state.usable("cursor"));
}

#[test]
fn reads_its_own_file() {
    let mut state = State::moved_from(&ids(&["claude"]));
    state.detect(&ids(&["codex"]));
    let back = State::from_json(&state.to_json());
    assert_eq!(back, state);
    let odd = State::from_json(
        &json!({ "connected": ["claude", "nobody"], "events": [{ "id": "claude", "kind": "odd" }] }),
    );
    assert_eq!(odd.connected, ids(&["claude"]));
    assert!(odd.events.is_empty());
}
