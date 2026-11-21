//! whystack-ui: a local page to review and manage the whystack setup.

mod acp;
mod atomic;
mod edit;
mod keychain;
mod limits;
mod mac;
mod mcp;
mod mcpsync;
mod prices;
mod providers;
mod repo;
mod resets;
mod setup;
mod tokens;
mod toolplugins;
mod updates;
mod usage;
mod workspace;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

const DEFAULT_PORT: u16 = 4747;
static PORT: OnceLock<u16> = OnceLock::new();
static WATCH: OnceLock<bool> = OnceLock::new();
/// The secret of this start. Every /api request must carry it in the page cookie, so another account on this
/// computer cannot call the API: it cannot read the 0600 file that holds the secret.
static TOKEN: OnceLock<String> = OnceLock::new();

const TEXT: &str = "text/plain; charset=utf-8";
const JSON: &str = "application/json; charset=utf-8";
const HTML: &str = "text/html; charset=utf-8";
const MAX_BODY: usize = 4 * 1024;

/// The hosted page shows this branch. A static host runs no server, so the export writes its data to files.
const HOSTED_BRANCH: &str = "main";

macro_rules! page {
    ($path:literal, $file:literal) => {
        ($path, $file, include_str!(concat!("../web/", $file)))
    };
}

/// Each page: its URL path, its file in ui/web/, and the copy built into the binary.
const PAGES: [(&str, &str, &str); 21] = [
    page!("/", "index.html"),
    page!("/app.css", "app.css"),
    page!("/app.js", "app.js"),
    page!("/check.js", "check.js"),
    page!("/dom.js", "dom.js"),
    page!("/edit.js", "edit.js"),
    page!("/hosted.js", "hosted.js"),
    page!("/manage.js", "manage.js"),
    page!("/mode.js", "mode.js"),
    page!("/model.js", "model.js"),
    page!("/navorder.js", "navorder.js"),
    page!("/palette.js", "palette.js"),
    page!("/sidefoot.js", "sidefoot.js"),
    page!("/usagemodal.js", "usagemodal.js"),
    page!("/plugins.js", "plugins.js"),
    page!("/toolswitch.js", "toolswitch.js"),
    page!("/updaterun.js", "updaterun.js"),
    page!("/projects.js", "projects.js"),
    page!("/resize.js", "resize.js"),
    page!("/stack.js", "stack.js"),
    page!("/welcome.js", "welcome.js"),
];

/// Inter, for Windows and Linux: their system fonts have no 500 or 600 weight, so the type levels look flat.
/// macOS keeps SF Pro. The font is Inter Variable 5.3.0, Latin only, under the SIL OFL 1.1 in web/fonts/Inter-LICENSE.txt.
const FONTS: [(&str, &str, &[u8]); 1] = [(
    "/fonts/inter-latin-wght.woff2",
    "fonts/inter-latin-wght.woff2",
    include_bytes!("../web/fonts/inter-latin-wght.woff2"),
)];
const FONT_LICENSE: &str = include_str!("../web/fonts/Inter-LICENSE.txt");

fn fail(message: &str) -> ! {
    eprintln!("whystack-ui: {message}");
    eprintln!("Usage: whystack-ui [--port <number>] [--no-open] [--watch] [--first-run]");
    eprintln!("       whystack-ui --export <folder>");
    std::process::exit(2);
}

fn main() {
    let mut port = DEFAULT_PORT;
    let mut open = true;
    let mut watch = false;
    let mut args = std::env::args().skip(1);
    setup::load();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--no-open" => open = false,
            "--watch" => watch = true,
            "--first-run" => setup::forget_own(),
            "--port" => {
                port = args
                    .next()
                    .and_then(|p| p.parse().ok())
                    .unwrap_or_else(|| fail("--port needs a number"));
            }
            "--export" => {
                let dir = args
                    .next()
                    .unwrap_or_else(|| fail("--export needs a folder"));
                if let Err(e) = export(Path::new(&dir)) {
                    eprintln!("whystack-ui: {e}");
                    std::process::exit(1);
                }
                return;
            }
            other => fail(&format!("unknown option {other}")),
        }
    }
    PORT.set(port).expect("the port is set once");
    WATCH.set(watch).expect("watch is set once");
    let token = new_token(watch).unwrap_or_else(|e| {
        eprintln!("whystack-ui: {e}");
        std::process::exit(1);
    });
    TOKEN.set(token).expect("the token is set once");
    let ipv4 = TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|e| {
        eprintln!(
            "whystack-ui: cannot listen on localhost:{port}: {e}. Stop the other copy, or use --port."
        );
        std::process::exit(1);
    });
    // The OS can send localhost to ::1 first. A computer with IPv6 off has no ::1, and IPv4 alone still works there.
    if let Ok(ipv6) = TcpListener::bind(("::1", port)) {
        thread::spawn(move || serve(ipv6));
    }
    let opener_file = save_token().unwrap_or_else(|e| {
        eprintln!("whystack-ui: {e}");
        std::process::exit(1);
    });
    let url = format!("http://localhost:{port}/");
    let watching = if watch {
        ", watching ui/web: pages reload when it changes"
    } else {
        ""
    };
    println!("whystack-ui: {url}{watching} (Ctrl-C stops it)");
    println!(
        "whystack-ui: to sign the browser in, open {}",
        setup::short(&opener_file)
    );
    if open {
        // macOS opens a URL with `open`, and Linux desktops with `xdg-open`.
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        // The file holds the secret, so the secret is never in the arguments of a process, which others can see.
        let _ = Command::new(opener).arg(&opener_file).status();
    }
    serve(ipv4);
}

/// The secret: 32 random bytes as hex. With --watch, the secret of the last start stays, so the open page keeps
/// working when bacon restarts the server. It stays only from a file that only this account can read.
fn new_token(watch: bool) -> Result<String, String> {
    if watch
        && let Some(old) = mac::state_dir()
            .ok()
            .and_then(|dir| read_private(&dir.join(token_name())))
    {
        return Ok(old);
    }
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| format!("cannot read /dev/urandom for the page secret: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The text of a file that only this account can read, if it is a secret.
fn read_private(file: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(file).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if !meta.is_file() || meta.permissions().mode() & 0o077 != 0 {
            return None;
        }
    }
    let text = std::fs::read_to_string(file).ok()?;
    let text = text.trim();
    (text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())).then(|| text.to_string())
}

fn token_name() -> String {
    format!("ui-token-{}", port())
}

fn port() -> u16 {
    PORT.get().copied().unwrap_or(DEFAULT_PORT)
}

/// The cookie of this port. Cookies do not keep ports apart, so the name does.
fn cookie_name() -> String {
    format!("whystack-ui-{}", port())
}

/// Writes the secret to ui-token-<port> in the state folder, and a page that signs the browser in to
/// ui-open-<port>.html, both 0600. The start opens that page, and /whystack in Claude Code does too.
/// First run moves the state folder into the new whystack home, so it calls this again. Returns the page file.
pub fn save_token() -> Result<PathBuf, String> {
    let token = TOKEN.get().ok_or("the page secret is not made yet")?;
    let dir = mac::state_dir()?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("cannot make {}: {e}", setup::short(&dir)))?;
    let url = format!("http://localhost:{}/?token={token}", port());
    let page = format!(
        "<!doctype html>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"refresh\" content=\"0;url={url}\">\n\
         <title>whystack</title>\n<p><a href=\"{url}\">Open whystack-ui</a></p>\n"
    );
    let opener = dir.join(format!("ui-open-{}.html", port()));
    for (file, text) in [
        (dir.join(token_name()), format!("{token}\n")),
        (opener.clone(), page),
    ] {
        atomic::write(&file, text, Some(0o600))
            .map_err(|e| format!("cannot write {}: {e}", setup::short(&file)))?;
    }
    Ok(opener)
}

/// Compares in time that does not depend on where the texts differ.
fn same_secret(given: &str, token: &str) -> bool {
    given.len() == token.len()
        && given
            .bytes()
            .zip(token.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// The value of our cookie in a Cookie header.
fn cookie_value<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    header
        .split(';')
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

/// Shown at / to a browser with no secret, such as a new tab at localhost:4747.
fn locked_page() -> String {
    let file = mac::state_dir()
        .map(|dir| setup::short(&dir.join(format!("ui-open-{}.html", port()))))
        .unwrap_or_default();
    format!(
        "<!doctype html>\n<meta charset=\"utf-8\">\n<title>whystack</title>\n\
         <p>This browser is not signed in to whystack-ui.</p>\n\
         <p>Run <code>whystack ui</code>, or /whystack in Claude Code. Or open <code>{file}</code>.</p>\n"
    )
}

/// Sets the cookie and goes on to /. A page goes on, not a redirect: the browser can come from a file page or
/// another app, and a SameSite=Strict cookie is sent only when the next step starts on this page.
fn signed_in_page() -> String {
    "<!doctype html>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"refresh\" content=\"0;url=/\">\n\
     <title>whystack</title>\n<p><a href=\"/\">Open whystack-ui</a></p>\n"
        .to_string()
}

/// Writes the hosted page: each page file, and the data of main that the local page asks the server for.
fn export(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    let write = |name: &str, text: &str| {
        std::fs::write(dir.join(name), text).map_err(|e| format!("cannot write {name}: {e}"))
    };
    for (_, file, built_in) in PAGES {
        write(file, built_in)?;
    }
    // The hosted page ships the font, so the licence goes with it.
    std::fs::create_dir_all(dir.join("fonts")).map_err(|e| format!("cannot make fonts: {e}"))?;
    for (_, file, built_in) in FONTS {
        std::fs::write(dir.join(file), built_in)
            .map_err(|e| format!("cannot write {file}: {e}"))?;
    }
    write("fonts/Inter-LICENSE.txt", FONT_LICENSE)?;
    write("install.sh", include_str!("../web/install.sh"))?;
    write("files.json", &repo::files_json(HOSTED_BRANCH)?)?;
    write("changes.json", &repo::changes_json(HOSTED_BRANCH)?)?;
    println!(
        "whystack-ui: wrote the hosted page of {HOSTED_BRANCH} to {}",
        dir.display()
    );
    Ok(())
}

fn serve(listener: TcpListener) {
    for stream in listener.incoming().flatten() {
        // A browser opens spare connections that send nothing, so one thread each keeps the page from waiting on them.
        thread::spawn(move || {
            if let Err(e) = handle(stream) {
                eprintln!("whystack-ui: {e}");
            }
        });
    }
}

fn handle(stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    // The 16 KiB cap is for the request line and headers. The body gets its own cap below.
    let mut reader = BufReader::new((&stream).take(16 * 1024));
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    let mut host = String::new();
    let mut origin = String::new();
    let mut cookie = String::new();
    let mut length = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("host") {
                host = value.trim().to_string();
            } else if name.eq_ignore_ascii_case("origin") {
                origin = value.trim().to_string();
            } else if name.eq_ignore_ascii_case("cookie") {
                cookie = value.trim().to_string();
            } else if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap_or(usize::MAX);
            }
        }
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));

    // Another site can point its own name at 127.0.0.1. Some requests run whystack commands, so only our own host names get an answer.
    let port = port();
    let own_host = ["localhost", "127.0.0.1", "[::1]"]
        .iter()
        .any(|name| host == format!("{name}:{port}"));
    let token = TOKEN.get().map(String::as_str).unwrap_or("");
    let signed_in = !token.is_empty()
        && cookie_value(&cookie, &cookie_name()).is_some_and(|v| same_secret(v, token));
    let mut set_cookie = None;
    let (status, content_type, body) = if !own_host {
        (
            "403 Forbidden",
            TEXT,
            "This page answers only on localhost.\n".to_string(),
        )
    } else if path.starts_with("/api/") && !signed_in {
        (
            "401 Unauthorized",
            JSON,
            error_json(
                "This browser is not signed in to whystack-ui. Open it again with whystack ui.",
            ),
        )
    } else if method == "GET" && path == "/" && param(query, "token").is_some() {
        if param(query, "token").is_some_and(|t| !token.is_empty() && same_secret(&t, token)) {
            set_cookie = Some(format!(
                "{}={token}; Path=/; HttpOnly; SameSite=Strict",
                cookie_name()
            ));
            ("200 OK", HTML, signed_in_page())
        } else {
            ("403 Forbidden", HTML, locked_page())
        }
    } else if method == "GET" && path == "/" && !signed_in {
        ("401 Unauthorized", HTML, locked_page())
    } else if method == "POST" {
        // A form on another site can still post here with our host name, but the browser then sends that site's origin.
        if origin != format!("http://{host}") {
            (
                "403 Forbidden",
                TEXT,
                "Only this page can change things.\n".to_string(),
            )
        } else if length > body_limit(path) {
            (
                "413 Content Too Large",
                TEXT,
                "The request body is too large.\n".to_string(),
            )
        } else {
            let mut body = vec![0; length];
            // Some body bytes can already be in the buffer. A limit of length bytes covers the rest.
            reader.get_mut().set_limit(length as u64);
            reader.read_exact(&mut body)?;
            post(path, &String::from_utf8_lossy(&body))
        }
    } else if let Some((_, file, built_in)) =
        FONTS.iter().find(|(p, _, _)| method == "GET" && *p == path)
    {
        return match font_bytes(file, built_in) {
            Ok(bytes) => send(&stream, "200 OK", "font/woff2", &bytes, None),
            Err(e) => send(
                &stream,
                "500 Internal Server Error",
                TEXT,
                e.as_bytes(),
                None,
            ),
        };
    } else if method != "GET" {
        (
            "405 Method Not Allowed",
            TEXT,
            "Only GET and POST work here.\n".to_string(),
        )
    } else {
        route(path, query)
    };

    send(
        &stream,
        status,
        content_type,
        body.as_bytes(),
        set_cookie.as_deref(),
    )
}

fn send(
    stream: &TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    cookie: Option<&str>,
) -> std::io::Result<()> {
    let mut out = stream;
    let cookie = cookie
        .map(|c| format!("Set-Cookie: {c}\r\nReferrer-Policy: no-referrer\r\n"))
        .unwrap_or_default();
    write!(
        out,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{cookie}\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    out.write_all(body)
}

/// The font from disk with --watch, else the copy built into the binary.
fn font_bytes(
    file: &str,
    built_in: &'static [u8],
) -> Result<std::borrow::Cow<'static, [u8]>, String> {
    if watch() {
        std::fs::read(web_dir().join(file))
            .map(std::borrow::Cow::Owned)
            .map_err(|e| format!("cannot read {file}: {e}\n"))
    } else {
        Ok(std::borrow::Cow::Borrowed(built_in))
    }
}

fn route(path: &str, query: &str) -> (&'static str, &'static str, String) {
    if let Some((_, file, built_in)) = PAGES.iter().find(|(p, _, _)| *p == path) {
        let body = if watch() {
            std::fs::read_to_string(web_dir().join(file))
        } else {
            Ok(built_in.to_string())
        };
        return match body {
            Ok(body) => ("200 OK", content_type(file), body),
            Err(e) => (
                "500 Internal Server Error",
                TEXT,
                format!("cannot read {file}: {e}\n"),
            ),
        };
    }
    let get = |key: &str| param(query, key);
    let result = match path {
        "/api/mode" => Ok(mode_json()),
        "/api/files" => repo::files_json(repo::WORKTREE),
        "/api/mac" => mac::mac_json(),
        "/api/projects" => mac::projects_json(),
        "/api/usage" => usage::usage_json(get("fresh").is_some()),
        "/api/tokens" => tokens::tokens_json(get("fresh").is_some()),
        "/api/providers" => providers::providers_json(get("fresh").is_some()),
        "/api/stack/hooks" => edit::hooks_json(),
        "/api/workspaces" => workspace::workspaces_json(),
        "/api/project/tree" => workspace::tree_json(&get("dir").unwrap_or_default()),
        "/api/project/file" => workspace::file_json(
            &get("dir").unwrap_or_default(),
            &get("path").unwrap_or_default(),
        ),
        "/api/mcp" => mcp::status_json(&get("dir").unwrap_or_default()),
        "/api/mcp/jobs" => mcp::jobs_json(&get("dir").unwrap_or_default()),
        "/api/plugins" => toolplugins::status_json(&get("dir").unwrap_or_default()),
        "/api/providers/jobs" => providers::login_jobs_json(),
        "/api/acp" => acp::registry_json(get("fresh").is_some()),
        "/api/updates" => updates::updates_json(),
        "/api/limits" => limits::limits_json(get("id").as_deref(), get("fresh").is_some()),
        "/api/updates/jobs" => updates::jobs_json(),
        _ => return ("404 Not Found", TEXT, "Not found.\n".to_string()),
    };
    json_result(result)
}

fn post(path: &str, body: &str) -> (&'static str, &'static str, String) {
    json_result(match path {
        "/api/check" => repo::check_json(),
        "/api/use" => mac::use_json(body),
        "/api/run" => mac::run_json(body),
        "/api/mcp/login" => mcp::login_json(body),
        "/api/mcp/logout" => mcp::logout_json(body),
        "/api/mcp/toggle" => mcpsync::toggle_json(body),
        "/api/plugins/set" => toolplugins::set_json(body),
        "/api/providers/login" => providers::login_json(body),
        "/api/providers/logout" => providers::logout_json(body),
        "/api/providers/install" => updates::install_json(body),
        "/api/updates/run" => updates::run_json(body),
        "/api/limits/reset" => resets::reset_json(body),
        "/api/setup" => setup::setup_json(body),
        "/api/workspaces/add" => workspace::add_json(body),
        "/api/workspaces/remove" => workspace::remove_json(body),
        "/api/project/write" => workspace::write_json(body),
        "/api/project/delete" => workspace::delete_json(body),
        "/api/stack/write" => edit::write_json(body),
        "/api/stack/skill" => edit::new_skill_json(body),
        "/api/stack/skill/delete" => edit::delete_skill_json(body),
        "/api/stack/skill/off" => edit::skill_off_json(body),
        "/api/stack/hooks" => edit::set_hooks_json(body),
        "/api/stack/tool" => edit::new_tool_json(body),
        "/api/stack/role" => edit::new_role_json(body),
        "/api/stack/profile" => edit::new_profile_json(body),
        "/api/stack/role/tools" => edit::role_tools_json(body),
        _ => return ("404 Not Found", TEXT, "Not found.\n".to_string()),
    })
}

/// A stack edit or a project file save can send a whole file. Every other request stays small.
fn body_limit(path: &str) -> usize {
    if path.starts_with("/api/stack/") || path == "/api/project/write" {
        edit::MAX_FILE
    } else {
        MAX_BODY
    }
}

fn json_result(result: Result<String, String>) -> (&'static str, &'static str, String) {
    match result {
        Ok(json) => ("200 OK", JSON, json),
        Err(e) => ("500 Internal Server Error", JSON, error_json(&e)),
    }
}

fn watch() -> bool {
    WATCH.get().copied().unwrap_or(false)
}

fn web_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("web")
}

fn content_type(file: &str) -> &'static str {
    match file.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        _ => "text/javascript; charset=utf-8",
    }
}

/// The page shows local-only parts when this answers, and the first-run setup when no repo is set.
/// With --watch it also gives a stamp that the page asks for each second, and it reloads when the stamp changes.
fn mode_json() -> String {
    let mut answer = serde_json::json!({ "mode": "local", "repo": setup::root().is_ok() });
    if watch() {
        let stamp = PAGES
            .iter()
            .filter_map(|(_, file, _)| {
                std::fs::metadata(web_dir().join(file))
                    .ok()?
                    .modified()
                    .ok()
            })
            .filter_map(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|age| age.as_nanos())
            .max()
            .unwrap_or(0);
        answer["watch"] = stamp.to_string().into();
    }
    answer.to_string()
}

fn error_json(message: &str) -> String {
    serde_json::json!({ "error": message }).to_string()
}

fn param(query: &str, key: &str) -> Option<String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| percent_decode(v))
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                i += 1;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
