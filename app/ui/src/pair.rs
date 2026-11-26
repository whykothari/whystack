//! Signs in one more browser with one click. A browser with no secret shows a code and a sign-in button. The
//! button asks the server, and the server shows a macOS dialog with the same code. When the person clicks Allow,
//! the browser that asked gets the secret. A program on this computer can also ask, but only a person at the Mac
//! can click Allow, and the code shows which browser asked. One request waits at a time, so no program can fill
//! the screen with dialogs.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

/// Seconds that the dialog waits for an answer. After that it counts as Deny.
const ANSWER_SECONDS: u64 = 120;
pub(crate) const OSASCRIPT: &str = "/usr/bin/osascript";
/// Seconds after a Deny or a timeout in which no new dialog shows, so no program can show dialog after dialog.
const REST_SECONDS: u64 = 30;

enum State {
    Waiting,
    Allowed,
    Denied,
}

struct Request {
    /// Only the browser that asked knows the id, so only that browser gets the secret.
    id: String,
    state: State,
    asked: Instant,
}

static REQUEST: Mutex<Option<Request>> = Mutex::new(None);
/// When the last Deny or timeout happened.
static DENIED_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// Starts a sign-in: makes a code, shows the dialog, and gives the browser the id and the code.
pub fn start_json() -> Result<String, String> {
    if !cfg!(target_os = "macos") {
        return Err(
            "This computer can’t show the sign-in dialog. Open the sign-in file at the path whystack-ui prints in the terminal."
                .into(),
        );
    }
    if let Some(left) = rest_left(
        *DENIED_AT
            .lock()
            .map_err(|_| "the sign-in state is broken")?,
    ) {
        return Err(format!("Wait {left} s before trying again."));
    }
    let mut request = REQUEST.lock().map_err(|_| "the sign-in state is broken")?;
    // The dialog gives up after ANSWER_SECONDS. The extra time covers a slow osascript.
    let busy = request.as_ref().is_some_and(|r| {
        matches!(r.state, State::Waiting)
            && r.asked.elapsed() < Duration::from_secs(ANSWER_SECONDS + 10)
    });
    if busy {
        return Err("Another sign-in dialog is open on your Mac.".into());
    }
    let id = crate::random_hex(16)?;
    let code = code(&crate::random_hex(2)?);
    *request = Some(Request {
        id: id.clone(),
        state: State::Waiting,
        asked: Instant::now(),
    });
    drop(request);
    let (for_dialog, shown) = (id.clone(), code.clone());
    thread::spawn(move || {
        let allowed = dialog(&shown);
        if !allowed && let Ok(mut at) = DENIED_AT.lock() {
            *at = Some(Instant::now());
        }
        if let Ok(mut request) = REQUEST.lock()
            && let Some(r) = request.as_mut().filter(|r| r.id == for_dialog)
        {
            r.state = if allowed {
                State::Allowed
            } else {
                State::Denied
            };
        }
    });
    Ok(serde_json::json!({ "id": id, "code": code }).to_string())
}

/// The answer for the browser that asked: waiting, denied, gone, or allowed with the secret. A final answer
/// ends the request, so the secret goes out once.
pub fn status_json(id: &str) -> Result<String, String> {
    let id = id.trim();
    let mut request = REQUEST.lock().map_err(|_| "the sign-in state is broken")?;
    let ours = request
        .as_ref()
        .is_some_and(|r| !id.is_empty() && crate::same_secret(id, &r.id));
    if !ours {
        return Ok(serde_json::json!({ "state": "gone" }).to_string());
    }
    let answer = match request.as_ref().map(|r| &r.state) {
        Some(State::Allowed) => serde_json::json!({
            "state": "allowed",
            "token": crate::token(),
        }),
        Some(State::Denied) => serde_json::json!({ "state": "denied" }),
        _ => return Ok(serde_json::json!({ "state": "waiting" }).to_string()),
    };
    *request = None;
    Ok(answer.to_string())
}

/// The whole seconds left in the rest after a Deny at `denied`, or None when no rest is left.
fn rest_left(denied: Option<Instant>) -> Option<u64> {
    let rest = Duration::from_secs(REST_SECONDS);
    let gone = denied?.elapsed();
    (gone < rest).then(|| (rest - gone).as_secs_f64().ceil() as u64)
}

/// Four digits from two random bytes. The small bias does not matter: the code only shows which browser asked.
fn code(hex: &str) -> String {
    let n = u16::from_str_radix(hex, 16).unwrap_or(0);
    format!("{:04}", n % 10_000)
}

/// The dialog, in JavaScript for Automation, so it can use AppKit: a native alert with the code large in its
/// own box. Return does not click Allow, and Escape clicks Deny, so an Allow is always on purpose. The code comes
/// in as an argument, never as script text. Codex wrote the copy.
const DIALOG: &str = r#"ObjC.import("Cocoa");
function run(argv) {
  const code = argv[0];
  const app = $.NSApplication.sharedApplication;
  app.setActivationPolicy($.NSApplicationActivationPolicyAccessory);
  const alert = $.NSAlert.alloc.init;
  alert.messageText = "Confirm browser sign-in";
  alert.informativeText = "Click Allow only if the browser you’re using to sign in shows code " + code + ".";
  const symbol = $.NSImage.imageWithSystemSymbolNameAccessibilityDescription("lock.shield", "");
  if (!symbol.isNil()) alert.icon = symbol;
  const allow = alert.addButtonWithTitle("Allow");
  const deny = alert.addButtonWithTitle("Deny");
  allow.keyEquivalent = "";
  deny.keyEquivalent = "\u001b";
  const text = $.NSMutableAttributedString.new;
  text.replaceCharactersInRangeWithString($.NSMakeRange(0, 0), code);
  const all = $.NSMakeRange(0, code.length);
  text.addAttributeValueRange($.NSFontAttributeName, $.NSFont.monospacedSystemFontOfSizeWeight(30, $.NSFontWeightSemibold), all);
  text.addAttributeValueRange($.NSKernAttributeName, $(8), all);
  const label = $.NSTextField.labelWithAttributedString(text);
  label.sizeToFit;
  const w = label.frame.size.width, h = label.frame.size.height;
  const box = $.NSBox.alloc.initWithFrame($.NSMakeRect(0, 0, w + 40, h + 18));
  box.boxType = $.NSBoxCustom;
  box.cornerRadius = 10;
  box.borderWidth = 1;
  box.borderColor = $.NSColor.separatorColor;
  box.fillColor = $.NSColor.controlBackgroundColor;
  box.contentViewMargins = $.NSMakeSize(0, 0);
  // The kern also follows the last digit, so the label moves right by half of it to look centred.
  label.setFrameOrigin($.NSMakePoint(24, 9));
  box.contentView.addSubview(label);
  alert.accessoryView = box;
  app.activateIgnoringOtherApps(true);
  alert.window.level = $.NSFloatingWindowLevel;
  return alert.runModal == $.NSAlertFirstButtonReturn ? "allow" : "deny";
}"#;

/// Shows the dialog and returns true only for Allow. Deny, Escape, no answer in ANSWER_SECONDS, or an error all
/// count as no. With no answer, the server closes the dialog.
fn dialog(code: &str) -> bool {
    let Ok(mut child) = Command::new(OSASCRIPT)
        .args(["-l", "JavaScript", "-e", DIALOG, code])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let until = Instant::now() + Duration::from_secs(ANSWER_SECONDS);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut out = String::new();
                if let Some(mut stdout) = child.stdout.take() {
                    let _ = stdout.read_to_string(&mut out);
                }
                return status.success() && out.trim() == "allow";
            }
            Ok(None) if Instant::now() < until => thread::sleep(Duration::from_millis(200)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_has_four_digits() {
        assert_eq!(code("0000"), "0000");
        assert_eq!(code("ffff"), "5535");
        assert_eq!(code("0007"), "0007");
    }

    #[test]
    fn rest_counts_down_after_a_deny() {
        assert_eq!(rest_left(None), None);
        assert_eq!(rest_left(Some(Instant::now())), Some(REST_SECONDS));
        let earlier = Instant::now() - Duration::from_secs(REST_SECONDS - 5);
        assert!(matches!(rest_left(Some(earlier)), Some(4 | 5)));
        assert_eq!(
            rest_left(Some(Instant::now() - Duration::from_secs(REST_SECONDS))),
            None
        );
    }

    #[test]
    fn unknown_id_is_gone() {
        assert!(status_json("").unwrap().contains("gone"));
        assert!(status_json("abc").unwrap().contains("gone"));
    }
}
