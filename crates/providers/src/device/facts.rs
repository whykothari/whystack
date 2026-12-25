use serde_json::{Value, json};
use std::path::Path;
use std::thread;
use std::time::Duration;
use whystack_base::run_program::{Spec, run_ok};

const LIMIT: Duration = Duration::from_secs(3);
const DATA_VOLUME: &str = "/System/Volumes/Data";
const BLOCK: u64 = 1024;

fn ask(program: &str, args: &[&str]) -> Option<String> {
    let text = run_ok(Spec::new(program).args(args).limit(LIMIT))?.trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn sysctl(key: &str) -> Option<String> {
    ask("/usr/sbin/sysctl", &["-n", key])
}

pub fn disk(text: &str) -> Option<(u64, u64)> {
    let mut parts = text.lines().nth(1)?.split_whitespace().skip(1);
    let size = parts.next()?.parse::<u64>().ok()?;
    let free = parts.nth(1)?.parse::<u64>().ok()?;
    Some((size * BLOCK, free * BLOCK))
}

pub fn read() -> Value {
    let volume = if Path::new(DATA_VOLUME).is_dir() { DATA_VOLUME } else { "/" };
    thread::scope(|scope| {
        let name = scope.spawn(|| ask("/usr/sbin/scutil", &["--get", "ComputerName"]));
        let os = scope.spawn(|| ask("/usr/bin/sw_vers", &["-productVersion"]));
        let chip = scope.spawn(|| sysctl("machdep.cpu.brand_string"));
        let cores = scope.spawn(|| sysctl("hw.ncpu"));
        let memory = scope.spawn(|| sysctl("hw.memsize"));
        let disk = ask("/bin/df", &["-k", volume]).as_deref().and_then(disk);
        let number = |text: Option<String>| text.and_then(|t| t.parse::<u64>().ok());
        json!({
            "name": name.join().ok().flatten(),
            "os": os.join().ok().flatten().map(|v| format!("macOS {v}")),
            "chip": chip.join().ok().flatten(),
            "cores": number(cores.join().ok().flatten()),
            "memory": number(memory.join().ok().flatten()),
            "size": disk.map(|(size, _)| size),
            "free": disk.map(|(_, free)| free),
        })
    })
}
