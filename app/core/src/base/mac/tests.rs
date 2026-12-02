use super::{link_row, picked_mode};
use std::fs;

#[test]
fn link_row_sends_where_the_link_points_now() {
    let dir = std::env::temp_dir().join(format!("whystack-link-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let (want, other, place) = (dir.join("want"), dir.join("other"), dir.join("place"));
    fs::write(&want, "").unwrap();
    fs::write(&other, "").unwrap();

    let row = link_row(&place, &want);
    assert_eq!(row["state"], "missing");
    assert!(row["now"].is_null());

    std::os::unix::fs::symlink(&other, &place).unwrap();
    let row = link_row(&place, &want);
    assert_eq!(row["state"], "other");
    assert_eq!(row["now"], other.display().to_string());
    assert_eq!(row["target"], want.display().to_string());

    fs::remove_file(&place).unwrap();
    std::os::unix::fs::symlink(&want, &place).unwrap();
    assert_eq!(link_row(&place, &want)["now"], want.display().to_string());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn picked_mode_reads_the_top_level_key() {
    let dir = std::env::temp_dir().join(format!("whystack-pick-{}", std::process::id()));
    fs::create_dir_all(dir.join(".whystack")).unwrap();
    let file = dir.join(".whystack/config.toml");
    for (text, want) in [
        ("mode = \"design\" # mine\n", "design"),
        ("mode = 'design'\n", "design"),
        ("\"mode\" = \"design\"\n", "design"),
        ("'mode' = 'design'\n", "design"),
        ("modes = \"x\"\n", ""),
        ("# a note\n[codex]\nmode = \"weird\"\n", ""),
        ("mode = none # bare\n", "none"),
    ] {
        fs::write(&file, text).unwrap();
        assert_eq!(picked_mode(&dir), want, "{text}");
    }
    fs::remove_dir_all(&dir).unwrap();
}
