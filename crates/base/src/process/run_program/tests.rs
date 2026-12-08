use super::*;
use std::time::Instant;

#[test]
fn args_are_not_a_shell() {
    let out = run(Spec::new("/bin/echo").arg("a; echo b")).unwrap();
    assert!(out.ok);
    assert_eq!(out.stdout, "a; echo b\n");
}

#[test]
fn input_goes_on_stdin() {
    let out = run(Spec::new("/bin/cat").input("secret")).unwrap();
    assert_eq!(out.stdout, "secret");
}

#[test]
fn limit_stops_the_group() {
    let start = Instant::now();
    let mut spec = Spec::new("/bin/sh");
    spec.args(["-c", "sleep 30 & sleep 30"])
        .limit(Duration::from_millis(300));
    assert_eq!(run(&spec).unwrap_err(), Error::Limit(spec.limit));
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn one_error_type() {
    let e = run(&Spec::new("/no/such/program")).unwrap_err();
    assert!(matches!(e, Error::Start(_)));
    let text: String = e.into();
    assert!(text.starts_with("cannot start the command"));
}

#[test]
fn one_log_line_for_each_act() {
    static LINES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    set_log(|line| LINES.lock().unwrap().push(line.to_string()));
    let _ = run(Spec::new("/bin/echo").arg("logged-act"));
    let lines = LINES.lock().unwrap();
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.contains("echo logged-act"))
            .count(),
        1
    );
}

#[test]
fn stderr_and_dir() {
    let out = run(Spec::new("/bin/sh")
        .args(["-c", "pwd; echo e >&2"])
        .current_dir("/")
        .with_stderr())
    .unwrap();
    assert_eq!(out.stdout, "/\n");
    assert_eq!(out.stderr, "e\n");
    assert_eq!(out.all(), "/\n\ne\n");
}

#[test]
fn lookup() {
    assert!(find("sh").is_some() || find_in("sh", &[PathBuf::from("/bin")]).is_some());
    assert!(find_in("no-such-program-x", &[PathBuf::from("/bin")]).is_none());
}

#[test]
fn a_piped_stdin_stays_with_the_caller() {
    let mut child = spawn_with(&Spec::new("/bin/cat"), Stdio::piped(), Stdio::piped(), Stdio::null()).unwrap();
    let mut pipe = child.stdin.take().expect("the caller keeps the stdin pipe");
    pipe.write_all(b"mine").unwrap();
    drop(pipe);
    let mut out = String::new();
    child.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    assert_eq!(out, "mine");
    let _ = child.wait();
}
