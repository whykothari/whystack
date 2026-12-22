use crate::workspace::{add_folder_json, add_json};
use serde_json::json;
use whystack_base::run_program::{self, Spec};

pub const CHOOSE_SECONDS: u64 = 600;

pub const READY_SECONDS: u64 = 300;

pub static CHOOSING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub static READY: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);

pub const FOLDER_DIALOG: &str = r#"ObjC.import("Cocoa");
function run() {
  const app = $.NSApplication.sharedApplication;
  app.setActivationPolicy($.NSApplicationActivationPolicyAccessory);
  const panel = $.NSOpenPanel.openPanel;
  panel.canChooseFiles = false;
  panel.canChooseDirectories = true;
  panel.allowsMultipleSelection = false;
  panel.message = "Pick a project folder, or a folder that holds projects.";
  panel.prompt = "Add folder";
  panel.directoryURL = $.NSURL.fileURLWithPath($.NSHomeDirectory());
  if ($.NSFileHandle.fileHandleWithStandardInput.availableData.length == 0) return "";
  app.activateIgnoringOtherApps(true);
  panel.level = $.NSFloatingWindowLevel;
  return panel.runModal == $.NSModalResponseOK ? ObjC.unwrap(panel.URL.path) : "";
}"#;

pub fn ready_lock() -> std::sync::MutexGuard<'static, Option<std::process::Child>> {
    READY.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn spawn_helper() -> Result<std::process::Child, String> {
    use std::process::Stdio;
    run_program::spawn_with(
        Spec::new(whystack_base::whystack_folders::OSASCRIPT).args(["-l", "JavaScript", "-e", FOLDER_DIALOG]),
        Stdio::piped(),
        Stdio::piped(),
        Stdio::piped(),
    )
    .map_err(|e| format!("cannot open the folder dialog: {e}"))
}

pub fn ready_json() -> Result<String, String> {
    if !cfg!(target_os = "macos") {
        return Ok(json!({ "ready": false }).to_string());
    }
    let mut ready = ready_lock();
    if let Some(child) = ready.as_mut()
        && matches!(child.try_wait(), Ok(None))
    {
        return Ok(json!({ "ready": true }).to_string());
    }
    let child = spawn_helper()?;
    let pid = child.id();
    *ready = Some(child);
    drop(ready);
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(READY_SECONDS));
        let mut ready = ready_lock();
        if ready.as_ref().is_some_and(|c| c.id() == pid)
            && let Some(mut child) = ready.take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    });
    Ok(json!({ "ready": true }).to_string())
}

pub fn choose_json() -> Result<String, String> {
    match pick_folder()? {
        Some(path) => add_json(&json!({ "path": path }).to_string()),
        None => Ok(json!({ "cancelled": true }).to_string()),
    }
}

pub fn choose_folder_json() -> Result<String, String> {
    match pick_folder()? {
        Some(path) => add_folder_json(&json!({ "path": path }).to_string()),
        None => Ok(json!({ "cancelled": true }).to_string()),
    }
}

pub fn pick_folder() -> Result<Option<String>, String> {
    use std::sync::atomic::Ordering;
    if !cfg!(target_os = "macos") {
        return Err("This computer can’t show a folder dialog. Type the path of the folder.".into());
    }
    if CHOOSING.swap(true, Ordering::SeqCst) {
        return Err("A folder dialog is open on your Mac already.".into());
    }
    let picked = folder_dialog();
    CHOOSING.store(false, Ordering::SeqCst);
    let path = picked?;
    Ok((!path.is_empty()).then_some(path))
}

pub fn folder_dialog() -> Result<String, String> {
    use std::io::{Read, Write};
    use std::time::{Duration, Instant};
    let ready = ready_lock().take().and_then(|mut c| match c.try_wait() {
        Ok(None) => Some(c),
        _ => None,
    });
    let mut child = match ready {
        Some(child) => child,
        None => spawn_helper()?,
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(b"open\n");
    }
    let until = Instant::now() + Duration::from_secs(CHOOSE_SECONDS);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let (mut out, mut err) = (String::new(), String::new());
                if let Some(mut s) = child.stdout.take() {
                    let _ = s.read_to_string(&mut out);
                }
                if let Some(mut s) = child.stderr.take() {
                    let _ = s.read_to_string(&mut err);
                }
                if !status.success() {
                    return Err(format!("the folder dialog failed: {}", err.trim()));
                }
                return Ok(out.strip_suffix('\n').unwrap_or(&out).to_string());
            }
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(String::new());
            }
        }
    }
}
