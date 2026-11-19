//! whystack-ui: a local page to review and manage the whystack setup.

mod keychain;
mod repo;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

const DEFAULT_PORT: u16 = 4747;
static PORT: OnceLock<u16> = OnceLock::new();
static WATCH: OnceLock<bool> = OnceLock::new();

const TEXT: &str = "text/plain; charset=utf-8";
const JSON: &str = "application/json; charset=utf-8";
const MAX_BODY: usize = 4 * 1024;

macro_rules! page {
    ($path:literal, $file:literal) => {
        ($path, $file, include_str!(concat!("../web/", $file)))
    };
}

/// Each page: its URL path, its file in ui/web/, and the copy built into the binary.
const PAGES: [(&str, &str, &str); 11] = [
    page!("/", "index.html"),
    page!("/app.css", "app.css"),
    page!("/app.js", "app.js"),
    page!("/check.js", "check.js"),
    page!("/devaccess.js", "devaccess.js"),
    page!("/dom.js", "dom.js"),
    page!("/mode.js", "mode.js"),
    page!("/model.js", "model.js"),
    page!("/resize.js", "resize.js"),
    page!("/stack.js", "stack.js"),
    page!("/welcome.js", "welcome.js"),
];

fn fail(message: &str) -> ! {
    eprintln!("whystack-ui: {message}");
    eprintln!("Usage: whystack-ui [--port <number>] [--no-open] [--watch]");
    std::process::exit(2);
}

fn main() {
    let mut port = DEFAULT_PORT;
    let mut open = true;
    let mut watch = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--no-open" => open = false,
            "--watch" => watch = true,
            "--port" => {
                port = args
                    .next()
                    .and_then(|p| p.parse().ok())
                    .unwrap_or_else(|| fail("--port needs a number"));
            }
            other => fail(&format!("unknown option {other}")),
        }
    }
    PORT.set(port).expect("the port is set once");
    WATCH.set(watch).expect("watch is set once");
    let ipv4 = TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|e| {
        eprintln!(
            "whystack-ui: cannot listen on localhost:{port}: {e}. Stop the other copy, or use --port."
        );
        std::process::exit(1);
    });
    // macOS can send localhost to ::1 first. A Mac with IPv6 off has no ::1, and IPv4 alone still works there.
    if let Ok(ipv6) = TcpListener::bind(("::1", port)) {
        thread::spawn(move || serve(ipv6));
    }
    let url = format!("http://localhost:{port}/");
    let watching = if watch {
        ", watching ui/web: pages reload when it changes"
    } else {
        ""
    };
    println!("whystack-ui: {url}{watching} (Ctrl-C stops it)");
    if open {
        let _ = Command::new("open").arg(&url).status();
    }
    serve(ipv4);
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
    let mut reader = BufReader::new((&stream).take(16 * 1024));
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    let mut host = String::new();
    let mut origin = String::new();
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
    let port = PORT.get().copied().unwrap_or(DEFAULT_PORT);
    let own_host = ["localhost", "127.0.0.1", "[::1]"]
        .iter()
        .any(|name| host == format!("{name}:{port}"));
    let (status, content_type, body) = if !own_host {
        (
            "403 Forbidden",
            TEXT,
            "This page answers only on localhost.\n".to_string(),
        )
    } else if method == "POST" {
        // A form on another site can still post here with our host name, but the browser then sends that site's origin.
        if origin != format!("http://{host}") {
            (
                "403 Forbidden",
                TEXT,
                "Only this page can change things.\n".to_string(),
            )
        } else if length > MAX_BODY {
            (
                "413 Content Too Large",
                TEXT,
                "The request body is too large.\n".to_string(),
            )
        } else {
            let mut body = vec![0; length];
            reader.read_exact(&mut body)?;
            post(path, &String::from_utf8_lossy(&body))
        }
    } else if method != "GET" {
        (
            "405 Method Not Allowed",
            TEXT,
            "Only GET and POST work here.\n".to_string(),
        )
    } else {
        route(path, query)
    };

    let mut out = &stream;
    write!(
        out,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    out.write_all(body.as_bytes())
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
    let result = match path {
        "/api/mode" => Ok(mode_json()),
        "/api/dev-code" => keychain::get_json(),
        // Read at each request, so a dev that the owner adds works after a git pull, with no new build.
        "/devs.json" => std::fs::read_to_string(web_dir().join("devs.json"))
            .map_err(|e| format!("cannot read devs.json: {e}")),
        "/api/refs" => repo::refs_json(),
        "/api/files" => {
            let reference = param(query, "ref").unwrap_or_else(|| repo::WORKTREE.to_string());
            match repo::is_known(&reference) {
                Ok(true) => repo::files_json(&reference),
                Ok(false) => {
                    return (
                        "400 Bad Request",
                        JSON,
                        error_json(&format!("no branch named {reference}")),
                    );
                }
                Err(e) => Err(e),
            }
        }
        _ => return ("404 Not Found", TEXT, "Not found.\n".to_string()),
    };
    json_result(result)
}

fn post(path: &str, body: &str) -> (&'static str, &'static str, String) {
    json_result(match path {
        "/api/check" => repo::check_json(),
        "/api/dev-code" => keychain::set_json(body),
        "/api/dev-code/forget" => keychain::delete_json(),
        _ => return ("404 Not Found", TEXT, "Not found.\n".to_string()),
    })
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

/// The page shows local-only parts when this answers. With --watch it also asks for the stamp each second and reloads when it changes.
fn mode_json() -> String {
    if !watch() {
        return "{\"mode\":\"local\"}".to_string();
    }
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
    format!("{{\"mode\":\"local\",\"watch\":\"{stamp}\"}}")
}

fn error_json(message: &str) -> String {
    format!("{{\"error\":{}}}", repo::json_str(message))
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
