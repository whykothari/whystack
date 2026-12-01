use crate::mac::state_dir;
use crate::providers::{PROVIDERS, checks_login, save};
use serde_json::{Value, json};
use std::fs;
use std::sync::Mutex;

const FILE: &str = "connected.json";

static LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub id: String,
    pub kind: &'static str,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub connected: Vec<String>,
    pub seen: Vec<String>,
    pub events: Vec<Event>,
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

fn products(read: &Value) -> impl Iterator<Item = &Value> {
    read["companies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["products"].as_array())
        .flatten()
}

pub fn found_ids(read: &Value) -> Vec<String> {
    products(read)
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

pub fn usable(id: &str) -> bool {
    current().is_some_and(|s| s.usable(id))
}

pub fn require(id: &str) -> Result<(), String> {
    if usable(id) {
        return Ok(());
    }
    let name = PROVIDERS.iter().find(|p| p.id == id).map_or(id, |p| p.name);
    Err(format!(
        "{name} is not connected to whystack, or it is not installed and signed in. Connect it on the Providers page."
    ))
}

fn shown_state(read: Option<&Value>, id: &str) -> &'static str {
    let row = read.into_iter().flat_map(products).find(|p| p["id"] == id);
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
}
