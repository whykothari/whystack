mod tools;

use serde_json::{Value, json};
use std::io::{BufRead, Write};

const VERSIONS: [&str; 4] = ["2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26"];

const INSTRUCTIONS: &str = "whystack picks the mode of a project and links the stack. To change anything, call plan first, show the plan to the user, and call the matching apply tool with its sum only after the user agrees. The harness asks the user before each apply tool runs. Never run whystack mode, allow, or link in a shell: use these tools. For whystack undo or deps, ask the user to run the command in a terminal. With no whystack tools, run whystack ui and tell the user to open the page in the browser.";

pub fn serve(write: bool) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = handle(&line, write) {
            writeln!(stdout, "{reply}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

pub fn handle(line: &str, write: bool) -> Option<Value> {
    let Ok(msg) = serde_json::from_str::<Value>(line) else {
        return Some(error(Value::Null, -32700, "the message is not JSON"));
    };
    let id = msg.get("id").cloned()?;
    let params = &msg["params"];
    let reply = match msg["method"].as_str().unwrap_or_default() {
        "initialize" => Ok(initialize(params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools::list(write) })),
        "tools/call" => Ok(tools::call(params, write)),
        other => Err(format!("no method {other}")),
    };
    Some(match reply {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(e) => error(id, -32601, &e),
    })
}

fn initialize(params: &Value) -> Value {
    let asked = params["protocolVersion"].as_str().unwrap_or_default();
    let version = VERSIONS
        .iter()
        .find(|v| **v == asked)
        .copied()
        .unwrap_or(VERSIONS[1]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "whystack", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn error(id: Value, code: i64, text: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": text } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(method: &str, params: Value, write: bool) -> Value {
        let line =
            json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
        handle(&line, write).unwrap()
    }

    fn names(write: bool) -> Vec<String> {
        ask("tools/list", json!({}), write)["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn initialize_keeps_a_known_version() {
        let r = ask(
            "initialize",
            json!({ "protocolVersion": "2025-06-18" }),
            false,
        );
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(r["result"]["serverInfo"]["name"], "whystack");
        let r = ask(
            "initialize",
            json!({ "protocolVersion": "1999-01-01" }),
            false,
        );
        assert_eq!(r["result"]["protocolVersion"], VERSIONS[1]);
    }

    #[test]
    fn a_notification_gets_no_reply() {
        assert!(
            handle(
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
                false
            )
            .is_none()
        );
    }

    #[test]
    fn bad_input_gets_an_error() {
        assert_eq!(handle("not json", false).unwrap()["error"]["code"], -32700);
        assert_eq!(ask("nope", json!({}), false)["error"]["code"], -32601);
    }

    #[test]
    fn read_only_lists_only_read_tools() {
        assert_eq!(names(false), ["mode_show", "plan"]);
        assert_eq!(
            names(true),
            [
                "mode_show",
                "plan",
                "mode_apply",
                "allow_apply",
                "link_apply"
            ]
        );
    }

    #[test]
    fn each_tier_has_its_marks() {
        let all = ask("tools/list", json!({}), true)["result"]["tools"].clone();
        let tool = |n: &str| {
            all.as_array()
                .unwrap()
                .iter()
                .find(|t| t["name"] == n)
                .unwrap()
                .clone()
        };
        let plan = tool("plan");
        assert_eq!(plan["annotations"]["readOnlyHint"], true);
        assert!(plan.get("_meta").is_none());
        let mode = tool("mode_apply");
        assert_eq!(mode["annotations"]["readOnlyHint"], false);
        assert_eq!(mode["annotations"]["destructiveHint"], false);
        assert_eq!(mode["_meta"]["anthropic/requiresUserInteraction"], true);
        let link = tool("link_apply");
        assert_eq!(link["annotations"]["destructiveHint"], true);
        assert_eq!(link["_meta"]["anthropic/requiresUserInteraction"], true);
    }

    #[test]
    fn read_only_refuses_an_apply() {
        let r = ask(
            "tools/call",
            json!({ "name": "link_apply", "arguments": { "sum": "x" } }),
            false,
        );
        assert_eq!(r["result"]["isError"], true);
        assert!(
            r["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("--write")
        );
    }

    #[test]
    fn an_apply_needs_a_sum() {
        let r = ask(
            "tools/call",
            json!({ "name": "link_apply", "arguments": {} }),
            true,
        );
        assert_eq!(r["result"]["isError"], true);
        assert!(
            r["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("sum")
        );
    }
}
