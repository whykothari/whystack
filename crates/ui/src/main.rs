mod pair;
mod routes;
mod secret;

use routes::*;
use secret::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};

use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, UNIX_EPOCH};
use whystack_health::programs::program_versions;
use whystack_base::{safe_write, whystack_folders, run_program};
use whystack_engine::{self as engine, mode::mode_diff};
use whystack_projects::{self as projects, files, folder_picker, workspace};
use whystack_providers::{
    agents::{self, acp_registry, connected_agents},
    mcp_servers,
    plugins as agent_plugins,
    updates,
    usage::{limit_resets, plan_limits, skill_loads, tokens},
};
use whystack_stack::{stack_files, hooks, plugins, repo, roles, find_stack, skills};

static WATCH: OnceLock<bool> = OnceLock::new();
static TOKEN: OnceLock<String> = OnceLock::new();
static IPV6: OnceLock<bool> = OnceLock::new();
const LOOPBACK: &str = "127.0.0.1";
const PAGE_NAME: &str = "whystack.localhost";

const TEXT: &str = "text/plain; charset=utf-8";
const JSON: &str = "application/json; charset=utf-8";
const MAX_BODY: usize = 4 * 1024;

const HOSTED_BRANCH: &str = "main";

macro_rules! page {
    ($path:literal, $file:literal) => {
        ($path, $file, include_str!(concat!("../web/", $file)))
    };
}

const PAGES: [(&str, &str, &str); 28] = [
    page!("/", "index.html"),
    page!("/app.css", "app.css"),
    page!("/app.js", "app.js"),
    page!("/auth.js", "auth.js"),
    page!("/check.js", "check.js"),
    page!("/dom.js", "dom.js"),
    page!("/edit.js", "edit.js"),
    page!("/hosted.js", "hosted.js"),
    page!("/manage.js", "manage.js"),
    page!("/md.js", "md.js"),
    page!("/mode.js", "mode.js"),
    page!("/model.js", "model.js"),
    page!("/navorder.js", "navorder.js"),
    page!("/notices.js", "notices.js"),
    page!("/palette.js", "palette.js"),
    page!("/pickmode.js", "pickmode.js"),
    page!("/sidefoot.js", "sidefoot.js"),
    page!("/usagemodal.js", "usagemodal.js"),
    page!("/plugins.js", "plugins.js"),
    page!("/toolswitch.js", "toolswitch.js"),
    page!("/updaterun.js", "updaterun.js"),
    page!("/updaterows.js", "updaterows.js"),
    page!("/updatepane.js", "updatepane.js"),
    page!("/projects.js", "projects.js"),
    page!("/resize.js", "resize.js"),
    page!("/search.js", "search.js"),
    page!("/stack.js", "stack.js"),
    page!("/welcome.js", "welcome.js"),
];

macro_rules! file {
    ($path:literal, $source:literal) => {
        (
            $path,
            $source,
            include_bytes!(concat!("../", $source)) as &[u8],
        )
    };
}

const FILES: [(&str, &str, &[u8]); 15] = [
    file!(
        "/fonts/inter-latin-wght.woff2",
        "web/fonts/inter-latin-wght.woff2"
    ),
    file!("/site.webmanifest", "web/site.webmanifest"),
    file!("/icons/favicon.svg", "web/icons/favicon.svg"),
    file!("/icons/mark.svg", "web/icons/mark.svg"),
    file!("/icons/mark-dark.svg", "web/icons/mark-dark.svg"),
    file!(
        "/icons/safari-pinned-tab.svg",
        "web/icons/safari-pinned-tab.svg"
    ),
    file!("/favicon.ico", "../../assets/brand/web/favicon.ico"),
    file!(
        "/icons/favicon-16.png",
        "../../assets/brand/web/favicon-16.png"
    ),
    file!(
        "/icons/favicon-32.png",
        "../../assets/brand/web/favicon-32.png"
    ),
    file!(
        "/icons/favicon-48.png",
        "../../assets/brand/web/favicon-48.png"
    ),
    file!(
        "/icons/apple-touch-icon.png",
        "../../assets/brand/web/apple-touch-icon.png"
    ),
    file!("/icons/icon-192.png", "../../assets/brand/web/icon-192.png"),
    file!("/icons/icon-512.png", "../../assets/brand/web/icon-512.png"),
    file!(
        "/icons/maskable-192.png",
        "../../assets/brand/web/maskable-192.png"
    ),
    file!(
        "/icons/maskable-512.png",
        "../../assets/brand/web/maskable-512.png"
    ),
];
const LINK_CARD: &str = "../../assets/brand/repository/open-graph-light-1200x630.png";
const FONT_LICENSE: &str = include_str!("../web/fonts/Inter-LICENSE.txt");

fn fail(message: &str) -> ! {
    eprintln!("whystack-ui: {message}");
    eprintln!(
        "Usage: whystack-ui [--port <number>] [--no-open] [--watch [--new-token]] [--first-run]"
    );
    eprintln!("       whystack-ui --export <folder>");
    std::process::exit(2);
}

fn main() {
    if whystack_base::refuse_test_build("whystack-ui") {
        std::process::exit(1);
    }
    whystack_projects::project::use_mode_source(whystack_engine::mode::project_list::projects);
    let mut port = whystack_base::page_settings::DEFAULT_PORT;
    let mut open = true;
    let mut watch = false;
    let mut new_secret = false;
    let mut args = std::env::args().skip(1);
    find_stack::load();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--no-open" => open = false,
            "--watch" => watch = true,
            "--new-token" => new_secret = true,
            "--first-run" => find_stack::forget_own(),
            "--version" => {
                println!("{}", program_versions::line(program_versions::UI, program_versions::VERSION));
                return;
            }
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
    if let Some(said) = program_versions::check((program_versions::UI, program_versions::VERSION), program_versions::CLI) {
        eprintln!("whystack-ui: warning: {said}");
    }
    whystack_base::page_settings::set_port(port);
    whystack_base::page_settings::on_stack_change(save_token);
    WATCH.set(watch).expect("watch is set once");
    if watch {
        whystack_base::macos_keychain::turn_off();
        run_program::set_log(|line| eprintln!("whystack-ui: {line}"));
    }
    let kept = if watch && !new_secret {
        saved_token()
    } else {
        None
    };
    let token = kept.map_or_else(new_token, Ok).unwrap_or_else(|e| {
        eprintln!("whystack-ui: {e}");
        std::process::exit(1);
    });
    TOKEN.set(token).expect("the token is set once");
    let ipv4 = TcpListener::bind((LOOPBACK, port)).unwrap_or_else(|e| {
        eprintln!(
            "whystack-ui: cannot listen on {LOOPBACK}:{port}: {e}. Stop the other copy, or use --port."
        );
        std::process::exit(1);
    });
    let ipv6 = TcpListener::bind(("::1", port)).ok();
    IPV6.set(ipv6.is_some()).expect("ipv6 is set once");
    if let Some(ipv6) = ipv6 {
        thread::spawn(move || serve(ipv6));
    }
    let opener_file = save_token().unwrap_or_else(|e| {
        eprintln!("whystack-ui: {e}");
        std::process::exit(1);
    });
    let url = format!("http://{}:{port}/", page_host());
    let watching = if watch {
        ", watching ui/web: pages reload when it changes"
    } else {
        ""
    };
    println!("whystack-ui: {url}{watching} (Ctrl-C stops it)");
    println!(
        "whystack-ui: to sign the browser in, open {}",
        find_stack::short(&opener_file)
    );
    if open {
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let _ = run_program::run(run_program::Spec::new(opener).arg(&opener_file));
    }
    serve(ipv4);
}

fn export(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    let write = |name: &str, text: &str| {
        std::fs::write(dir.join(name), text).map_err(|e| format!("cannot write {name}: {e}"))
    };
    for (_, file, built_in) in PAGES {
        write(file, built_in)?;
    }
    for (path, _, built_in) in FILES {
        let file = dir.join(&path[1..]);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot make {}: {e}", parent.display()))?;
        }
        std::fs::write(&file, built_in).map_err(|e| format!("cannot write {path}: {e}"))?;
    }
    let card = crate_dir().join(LINK_CARD);
    std::fs::copy(&card, dir.join("link-card.png"))
        .map_err(|e| format!("cannot copy {}: {e}", card.display()))?;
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
    let mut given = String::new();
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
            } else if name.eq_ignore_ascii_case("x-whystack-token") {
                given = value.trim().to_string();
            } else if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap_or(usize::MAX);
            }
        }
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));

    let port = port();
    let ipv6 = IPV6.get().copied().unwrap_or(false);
    let own_host = [PAGE_NAME, "localhost", LOOPBACK, "[::1]"]
        .iter()
        .filter(|name| ipv6 || **name != "[::1]")
        .any(|name| host == format!("{name}:{port}"));
    let token = TOKEN.get().map(String::as_str).unwrap_or("");
    let signed_in = !token.is_empty() && same_secret(&given, token);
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
    } else if method == "POST" {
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
            reader.get_mut().set_limit(length as u64);
            reader.read_exact(&mut body)?;
            post(path, &String::from_utf8_lossy(&body))
        }
    } else if let Some((_, source, built_in)) =
        FILES.iter().find(|(p, _, _)| method == "GET" && *p == path)
    {
        return match file_bytes(source, built_in) {
            Ok(bytes) => send(&stream, "200 OK", content_type(source), &bytes),
            Err(e) => send(&stream, "500 Internal Server Error", TEXT, e.as_bytes()),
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

    send(&stream, status, content_type, body.as_bytes())
}

fn send(stream: &TcpStream, status: &str, content_type: &str, body: &[u8]) -> std::io::Result<()> {
    let mut out = stream;
    write!(
        out,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Referrer-Policy: no-referrer\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    out.write_all(body)
}

fn file_bytes(
    source: &str,
    built_in: &'static [u8],
) -> Result<std::borrow::Cow<'static, [u8]>, String> {
    if watch() {
        std::fs::read(crate_dir().join(source))
            .map(std::borrow::Cow::Owned)
            .map_err(|e| format!("cannot read {source}: {e}\n"))
    } else {
        Ok(std::borrow::Cow::Borrowed(built_in))
    }
}
