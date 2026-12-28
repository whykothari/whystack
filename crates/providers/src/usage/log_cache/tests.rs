use super::*;
use std::fs;

#[test]
fn reads_only_the_new_lines_of_a_log() {
    let dir = std::env::temp_dir().join(format!("whystack-log-cache-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.jsonl");
    let cache = LogCache::<Vec<String>> {
        file: "unused.json",
        version: 1,
        key: "lines",
        to_json: |lines| json!(lines),
        from_json: |v| Some(whystack_stack::stack_files::strings(v)),
        read_log: crate::usage::skill_loads::read_lines,
        seen: Mutex::new(None),
    };
    let add = |lines: &mut Vec<String>, _: &LogFile, text: &str| {
        lines.extend(text.lines().map(str::to_string));
    };
    let mut seen = HashMap::new();
    let mut read = |text: &str, time: u64, resumes: bool| {
        fs::write(&path, text).unwrap();
        let files = [(path.clone(), 0, text.len() as u64, time)];
        let changed = cache.read_changed(&mut seen, &files, |_, _| resumes, add);
        seen = cache.read_saved(&cache.saved(&seen));
        (changed, seen[&path].data.clone())
    };
    assert_eq!(read("one\ntw", 1, true), (true, vec!["one".to_string()]));
    assert_eq!(read("one\ntw", 1, true), (false, vec!["one".to_string()]));
    assert_eq!(read("ONE\ntwo\n", 2, true), (true, vec!["one".to_string(), "two".to_string()]));
    assert_eq!(read("ONE\ntwo\nthree\n", 3, false).1, ["ONE", "two", "three"]);
    assert_eq!(read("new\n", 4, true).1, ["new"]);
    assert!(cache.read_changed(&mut seen, &[], |_, _| true, add) && seen.is_empty());
    let old = json!({ "version": 0, "files": { "a": { "size": 1, "time": 1, "offset": 1, "lines": [] } } });
    assert!(cache.read_saved(&old).is_empty());
    fs::remove_dir_all(dir).unwrap();
}
