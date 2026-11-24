//! The agents that you connect to whystack. whystack asks an agent, such as for its MCP servers, only
//! when you connected it and the last read of the providers found it installed and signed in.
//! Each read compares the found agents with the read before it. A change becomes a notice, and the
//! notice stays until you act on it. The list is machine state, so it lives in the state folder.

use crate::mac::state_dir;
use crate::providers::{PROVIDERS, checks_login, save};
use serde_json::{Value, json};
use std::fs;
use std::sync::Mutex;

const FILE: &str = "connected.json";

/// One read-change-write at a time, as the page can ask from more than one thread.
static LOCK: Mutex<()> = Mutex::new(());

/// A change that waits for you: a new agent to connect, or a connected agent that is gone.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub id: String,
    pub kind: &'static str,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// The agents that you said yes to.
    pub connected: Vec<String>,
    /// The agents that the last read found installed and signed in.
    pub seen: Vec<String>,
    pub events: Vec<Event>,
    /// The agents that the update connected on a computer that used whystack before. One gray notice says so.
    pub moved: Vec<String>,
}

impl State {
    fn from_json(value: &Value) -> State {
        let ids = |key: &str| -> Vec<String> {
            value[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|id| known(id))
                .map(str::to_string)
                .collect()
        };
        let events = value["events"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| {
                let id = e["id"].as_str().filter(|id| known(id))?;
                let kind = match e["kind"].as_str()? {
                    "new" => "new",
                    "gone" => "gone",
                    _ => return None,
                };
                Some(Event {
                    id: id.to_string(),
                    kind,
                })
            })
            .collect();
        State {
            connected: ids("connected"),
            seen: ids("seen"),
            events,
            moved: ids("moved"),
        }
    }

    fn to_json(&self) -> Value {
        let events: Vec<Value> = self
            .events
            .iter()
            .map(|e| json!({ "id": e.id, "kind": e.kind }))
            .collect();
        json!({ "connected": self.connected, "seen": self.seen, "events": events, "moved": self.moved })
    }

    fn usable(&self, id: &str) -> bool {
        self.connected.iter().any(|c| c == id) && self.seen.iter().any(|s| s == id)
    }

    /// Compares a new read with the last one. A newly found agent that is not connected gets a "new"
    /// event. A connected agent that is not found now gets a "gone" event. An event for the same agent
    /// takes the place of the older one, so each agent has at most one.
    pub fn detect(&mut self, found: &[String]) {
        for id in found {
            if !self.seen.contains(id) && !self.connected.contains(id) {
                self.add(id, "new");
            }
        }
        for id in self.seen.clone() {
            if !found.contains(&id) && self.connected.contains(&id) {
                self.add(&id, "gone");
            }
        }
        self.seen = found.to_vec();
    }

    fn add(&mut self, id: &str, kind: &'static str) {
        self.done(id);
        self.events.push(Event {
            id: id.to_string(),
            kind,
        });
    }

    fn done(&mut self, id: &str) {
        self.events.retain(|e| e.id != id);
    }

    fn set(&mut self, id: &str, on: bool) {
        self.connected.retain(|c| c != id);
        if on {
            self.connected.push(id.to_string());
        }
        self.done(id);
    }

    /// The first read after this update, on a computer that used whystack before. It keeps only the
    /// agents whose sign-in check says signed in, and one notice says so. An agent with no sign-in
    /// check starts as not used: it gets a notice that asks you to connect it.
    pub fn moved_from(found: &[String]) -> State {
        let (checked, unchecked): (Vec<String>, Vec<String>) =
            found.iter().cloned().partition(|id| checks_login(id));
        State {
            connected: checked.clone(),
            seen: found.to_vec(),
            events: unchecked
                .into_iter()
                .map(|id| Event { id, kind: "new" })
                .collect(),
            moved: checked,
        }
    }
}

fn known(id: &str) -> bool {
    PROVIDERS.iter().any(|p| p.id == id)
}

/// The agents in a providers read that are installed and signed in. An agent with a sign-in check
/// (Claude, Codex, Grok) counts only when the check says signed in, so a failed check pauses it.
/// The providers read keeps one good result over one failure, so one slow check does not.
/// An agent with no sign-in check counts when it is installed.
pub fn found_ids(read: &Value) -> Vec<String> {
    read["companies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["products"].as_array())
        .flatten()
        .filter(|p| !p["path"].is_null() || !p["app"].is_null())
        .filter(|p| {
            let id = p["id"].as_str().unwrap_or_default();
            !checks_login(id) || p["auth"]["state"] == "signed_in"
        })
        .filter_map(|p| p["id"].as_str())
        .filter(|id| known(id))
        .map(str::to_string)
        .collect()
}

fn load() -> Option<State> {
    let text = fs::read_to_string(state_dir().ok()?.join(FILE)).ok()?;
    serde_json::from_str::<Value>(&text)
        .ok()
        .map(|v| State::from_json(&v))
}

fn store(state: &State) -> Result<(), String> {
    save(&state_dir()?.join(FILE), &state.to_json().to_string())
}

/// Runs after each read of the providers. Before the first run of the setup there is no stack and no
/// list, so it waits: the setup page saves the first list.
pub fn after_read(read: &Value) {
    let _lock = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let found = found_ids(read);
    let state = match load() {
        Some(mut state) => {
            state.detect(&found);
            state
        }
        None if crate::setup::root().is_ok() => State::moved_from(&found),
        None => return,
    };
    let _ = store(&state);
}

/// The saved list. With no list yet on a computer with a stack, it reads the providers first, which makes one.
fn current() -> Option<State> {
    if let Some(state) = load() {
        return Some(state);
    }
    if crate::setup::root().is_err() {
        return None;
    }
    let _ = crate::providers::providers_json(false);
    load()
}

/// True when whystack may ask this agent: you connected it, and the last read found it installed and signed in.
pub fn usable(id: &str) -> bool {
    current().is_some_and(|s| s.usable(id))
}

/// The same, as an error for a request that would ask the agent.
pub fn require(id: &str) -> Result<(), String> {
    if usable(id) {
        return Ok(());
    }
    let name = PROVIDERS.iter().find(|p| p.id == id).map_or(id, |p| p.name);
    Err(format!(
        "{name} is not connected to whystack, or it is not installed and signed in. Connect it on the Providers page."
    ))
}

/// The state of an agent in the last saved read: signed_in, signed_out, unchecked (its sign-in check
/// failed), installed (it has no sign-in check), or missing.
fn shown_state(read: Option<&Value>, id: &str) -> &'static str {
    let row = read
        .and_then(|r| r["companies"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|c| c["products"].as_array())
        .flatten()
        .find(|p| p["id"] == id);
    let Some(row) = row else { return "missing" };
    if row["path"].is_null() && row["app"].is_null() {
        return "missing";
    }
    match row["auth"]["state"].as_str() {
        Some("signed_in") => "signed_in",
        Some("signed_out") => "signed_out",
        _ if checks_login(id) => "unchecked",
        _ => "installed",
    }
}

fn agent_json(read: Option<&Value>, id: &str) -> Value {
    let provider = PROVIDERS.iter().find(|p| p.id == id);
    json!({
        "id": id,
        "name": provider.map(|p| p.name),
        "company": provider.map(|p| p.company),
        "state": shown_state(read, id),
        "checks": checks_login(id),
    })
}

/// Marks each product of a providers read with whether it is connected, for the Providers page.
pub fn annotate(read: &mut Value) {
    let state = current().unwrap_or_default();
    let found = found_ids(read);
    let mut count = 0;
    for company in read["companies"].as_array_mut().into_iter().flatten() {
        for row in company["products"].as_array_mut().into_iter().flatten() {
            let id = row["id"].as_str().unwrap_or_default().to_string();
            let on = state.connected.contains(&id);
            count += usize::from(on);
            row["connected"] = json!(on);
            row["found"] = json!(found.contains(&id));
        }
    }
    read["connectedCount"] = json!(count);
}

/// GET /api/connections: the connected list, the found agents, and the notices that wait for you.
/// With `fresh`, it reads the providers again first, which finds any change.
pub fn status_json(fresh: bool) -> Result<String, String> {
    if fresh {
        crate::providers::providers_json(true)?;
    }
    let state = current().unwrap_or_default();
    let read = crate::providers::saved();
    let read = read.as_ref();
    let events: Vec<Value> = state
        .events
        .iter()
        .map(|e| {
            let mut agent = agent_json(read, &e.id);
            agent["kind"] = json!(e.kind);
            agent["found"] = json!(state.seen.contains(&e.id));
            agent["connected"] = json!(state.connected.contains(&e.id));
            agent
        })
        .collect();
    let moved: Vec<Value> = state.moved.iter().map(|id| agent_json(read, id)).collect();
    Ok(json!({
        "connected": state.connected,
        "found": state.seen,
        "usable": state.connected.iter().filter(|id| state.seen.contains(id)).collect::<Vec<_>>(),
        "events": events,
        "moved": moved,
    })
    .to_string())
}

fn ids_of(value: &Value) -> Result<Vec<String>, String> {
    let ids: Vec<String> = match (&value["ids"], &value["id"]) {
        (Value::Array(list), _) => list
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        (_, Value::String(id)) => vec![id.clone()],
        _ => return Err("id is missing".to_string()),
    };
    match ids.iter().find(|id| !known(id)) {
        Some(id) => Err(format!("no provider named {id}")),
        None => Ok(ids),
    }
}

fn change(apply: impl FnOnce(&mut State) -> Result<(), String>) -> Result<String, String> {
    let _lock = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut state = load().unwrap_or_default();
    apply(&mut state)?;
    store(&state)?;
    drop(_lock);
    status_json(false)
}

/// POST /api/connections/set {id or ids, on}: connects or disconnects agents. Either answers the notice of that agent.
/// An agent connects only when the last read found it, as whystack cannot use it before that.
pub fn set_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let ids = ids_of(&value)?;
    let on = value["on"].as_bool().ok_or("on is missing")?;
    change(|state| {
        if on && let Some(id) = ids.iter().find(|id| !state.seen.contains(id)) {
            let name = PROVIDERS
                .iter()
                .find(|p| p.id == id)
                .map_or("it", |p| p.name);
            return Err(format!("Install {name} and sign in to it first."));
        }
        for id in &ids {
            state.set(id, on);
        }
        Ok(())
    })
}

/// POST /api/connections/dismiss {id} or {moved: true}: answers a notice and changes nothing else.
pub fn dismiss_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    if value["moved"] == true {
        return change(|state| {
            state.moved.clear();
            Ok(())
        });
    }
    let ids = ids_of(&value)?;
    change(|state| {
        for id in &ids {
            state.done(id);
        }
        Ok(())
    })
}

/// POST /api/connections/setup {ids}: the first list, from the setup page. The setup made the stack, so
/// the list goes to its state folder. It starts with no notices.
pub fn setup_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let ids = ids_of(&value)?;
    let read = match crate::providers::saved() {
        Some(read) => read,
        None => serde_json::from_str(&crate::providers::providers_json(true)?)
            .map_err(|e| e.to_string())?,
    };
    let found = found_ids(&read);
    let _lock = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let state = State {
        connected: ids.into_iter().filter(|id| found.contains(id)).collect(),
        seen: found,
        events: Vec::new(),
        moved: Vec::new(),
    };
    store(&state)?;
    drop(_lock);
    status_json(false)
}

#[cfg(test)]
mod tests {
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
        // Codex is signed out, and the sign-in check of Grok failed, so neither counts.
        // Cursor has no sign-in check, so its install counts.
        assert_eq!(found_ids(&read), ids(&["claude", "cursor"]));
    }

    #[test]
    fn the_move_keeps_only_signed_in_agents() {
        // Cursor has no sign-in check, so the move does not use it. A notice asks you instead.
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
        // OpenCode is new, and Codex signs out.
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
        // A read with no change keeps the events, as you did not act on them.
        state.detect(&ids(&["claude", "opencode"]));
        assert_eq!(state.events.len(), 2);
        // Codex is back. Its event stays until you answer it, and whystack uses it again.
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
        // While Cursor stays as it is, only the Providers page shows it. Its removal is no notice either.
        state.detect(&ids(&["claude", "cursor"]));
        state.detect(&ids(&["claude"]));
        assert!(state.events.is_empty());
        // A new install is a change, so whystack asks again. It still does not use Cursor.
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
        // Unknown ids and kinds in a hand-edited file drop out.
        let odd = State::from_json(
            &json!({ "connected": ["claude", "nobody"], "events": [{ "id": "claude", "kind": "odd" }] }),
        );
        assert_eq!(odd.connected, ids(&["claude"]));
        assert!(odd.events.is_empty());
    }
}
