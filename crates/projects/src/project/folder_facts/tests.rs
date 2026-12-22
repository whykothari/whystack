use super::*;

#[test]
fn counts_every_file_once_and_dates_only_your_files() {
    let dir = std::env::temp_dir().join(format!("whystack-facts-{}", std::process::id()));
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("target")).unwrap();
    let file = |path: &str, bytes: usize, at: u64| {
        fs::write(dir.join(path), vec![1; bytes]).unwrap();
        let open = fs::OpenOptions::new().write(true).open(dir.join(path)).unwrap();
        open.set_modified(UNIX_EPOCH + Duration::from_secs(at)).unwrap();
    };
    file("src/a.rs", 100_000, 1_000);
    file("target/out", 100_000, 9_000);
    fs::hard_link(dir.join("target/out"), dir.join("target/same")).unwrap();
    std::os::unix::fs::symlink("/", dir.join("root")).unwrap();
    let link = fs::symlink_metadata(dir.join("root")).unwrap();
    let facts = read(&dir).unwrap();
    let blocks = |path: &str| fs::metadata(dir.join(path)).unwrap().blocks() * 512;
    assert_eq!(facts["size"], blocks("src/a.rs") + blocks("target/out") + link.blocks() * 512);
    assert_eq!(facts["updated"].as_u64(), link.modified().ok().and_then(seconds));
    fs::remove_file(dir.join("root")).unwrap();
    assert_eq!(read(&dir).unwrap()["updated"], 1_000);
    fs::remove_dir_all(&dir).unwrap();
    assert!(read(&dir).is_err());
}
