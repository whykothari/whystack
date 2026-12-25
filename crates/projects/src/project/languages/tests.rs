use super::*;

#[test]
fn counts_the_code_of_the_project_by_language() {
    let dir = std::env::temp_dir().join(format!("whystack-languages-{}", std::process::id()));
    fs::create_dir_all(dir.join("node_modules")).unwrap();
    run_program::run_ok(Spec::new("git").arg("-C").arg(&dir).args(["init", "-q"])).unwrap();
    for (path, bytes) in [("a.rs", 300), ("b.tsx", 100), ("c.ts", 50), ("notes.md", 900), ("node_modules/x.js", 900)] {
        fs::write(dir.join(path), vec![b'a'; bytes]).unwrap();
    }
    let rows = read(&dir);
    fs::remove_dir_all(&dir).unwrap();
    let named: Vec<_> = rows.iter().map(|r| (r["name"].as_str().unwrap(), r["bytes"].as_u64().unwrap())).collect();
    assert_eq!(named, [("Rust", 300), ("TypeScript", 150)]);
}
