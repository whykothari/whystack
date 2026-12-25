mod page_token;
mod pairing;
mod routes;
mod transport;
mod web_files;

use page_token::{IPV6, TOKEN, new_token, page_host, save_token, saved_token};
use std::net::TcpListener;
use std::path::Path;
use std::thread;
use transport::{LOOPBACK, serve};
use web_files::{WATCH, export};
use whystack_base::run_program;
use whystack_health::programs::program_versions;
use whystack_stack::find_stack;

fn fail(message: &str) -> ! {
    eprintln!("whystack-ui: {message}");
    eprintln!("Usage: whystack-ui [--port <number>] [--no-open] [--watch [--new-token]] [--first-run]");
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
            "--first-run" => find_stack::load(),
            "--version" => {
                println!("{}", program_versions::line(program_versions::UI, program_versions::VERSION));
                return;
            }
            "--port" => {
                port = args.next().and_then(|p| p.parse().ok()).unwrap_or_else(|| fail("--port needs a number"));
            }
            "--export" => {
                let dir = args.next().unwrap_or_else(|| fail("--export needs a folder"));
                if let Err(e) = export(Path::new(&dir)) {
                    eprintln!("whystack-ui: {e}");
                    std::process::exit(1);
                }
                return;
            }
            other => fail(&format!("unknown option {other}")),
        }
    }
    if let Some(said) =
        program_versions::check((program_versions::UI, program_versions::VERSION), program_versions::CLI)
    {
        eprintln!("whystack-ui: warning: {said}");
    }
    whystack_base::page_settings::set_port(port);
    whystack_base::page_settings::on_stack_change(save_token);
    WATCH.set(watch).expect("watch is set once");
    if watch {
        let state = whystack_base::whystack_folders::state_dir().unwrap_or_else(|e| fail(&e));
        let keyed = whystack_base::encryption::stored_key(&state).unwrap_or_else(|e| fail(&e));
        if !state.join("vault.key").is_file() && (state.join("whystack.db").is_file() || keyed) {
            fail(&format!(
                "{} uses the Keychain vault key, so --watch does not open it. Start --watch with its own HOME",
                state.display()
            ));
        }
        whystack_base::macos_keychain::turn_off();
        whystack_base::encryption::key_for(&state).unwrap_or_else(|e| fail(&e));
        run_program::set_log(|line| eprintln!("whystack-ui: {line}"));
    }
    let kept = if watch && !new_secret { saved_token() } else { None };
    let token = kept.map_or_else(new_token, Ok).unwrap_or_else(|e| {
        eprintln!("whystack-ui: {e}");
        std::process::exit(1);
    });
    TOKEN.set(token).expect("the token is set once");
    let ipv4 = TcpListener::bind((LOOPBACK, port)).unwrap_or_else(|e| {
        eprintln!("whystack-ui: cannot listen on {LOOPBACK}:{port}: {e}. Stop the other copy, or use --port.");
        std::process::exit(1);
    });
    let ipv6 = TcpListener::bind(("::1", port)).ok();
    IPV6.set(ipv6.is_some()).expect("ipv6 is set once");
    if let Some(ipv6) = ipv6 {
        thread::spawn(move || serve(ipv6));
    }
    if find_stack::root().is_ok() {
        thread::spawn(whystack_engine::registries::refresh_old);
        thread::spawn(whystack_projects::project::folder_facts::read_missing);
    }
    let opener_file = save_token().unwrap_or_else(|e| {
        eprintln!("whystack-ui: {e}");
        std::process::exit(1);
    });
    let url = format!("http://{}:{port}/", page_host());
    let watching = if watch { ", watching ui/web: pages reload when it changes" } else { "" };
    println!("whystack-ui: {url}{watching} (Ctrl-C stops it)");
    println!("whystack-ui: to sign the browser in, open {}", find_stack::short(&opener_file));
    if open {
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let _ = run_program::run(run_program::Spec::new(opener).arg(&opener_file));
    }
    serve(ipv4);
}
