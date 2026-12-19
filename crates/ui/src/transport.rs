use crate::page_token::{IPV6, port, same_secret, token};
use crate::routes::{body_limit, error_json, post, route};
use crate::web_files::{FILES, content_type, file_bytes};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

pub const LOOPBACK: &str = "127.0.0.1";
pub const PAGE_NAME: &str = "whystack.localhost";
pub const TEXT: &str = "text/plain; charset=utf-8";
pub const JSON: &str = "application/json; charset=utf-8";

pub fn serve(listener: TcpListener) {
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
    let token = token();
    let signed_in = !token.is_empty() && same_secret(&given, token);
    let (status, content_type, body) = if !own_host {
        ("403 Forbidden", TEXT, "This page answers only on localhost.\n".to_string())
    } else if path.starts_with("/api/") && !signed_in {
        (
            "401 Unauthorized",
            JSON,
            error_json("This browser is not signed in to whystack-ui. Open it again with whystack ui."),
        )
    } else if method == "POST" {
        if origin != format!("http://{host}") {
            ("403 Forbidden", TEXT, "Only this page can change things.\n".to_string())
        } else if length > body_limit(path) {
            ("413 Content Too Large", TEXT, "The request body is too large.\n".to_string())
        } else {
            let mut body = vec![0; length];
            reader.get_mut().set_limit(length as u64);
            reader.read_exact(&mut body)?;
            post(path, &String::from_utf8_lossy(&body))
        }
    } else if let Some((kind, bytes)) = (method == "GET")
        .then(|| {
            whystack_providers::mcp_servers::public_registry::icon(path)
                .or_else(|| whystack_engine::registries::icon(path))
        })
        .flatten()
    {
        return send_icon(&stream, kind, &bytes);
    } else if let Some((kind, bytes)) = (method == "GET").then(|| whystack_stack::plugins::picture(path)).flatten() {
        return send_icon(&stream, kind, &bytes);
    } else if let Some((_, source, built_in)) = FILES.iter().find(|(p, _, _)| method == "GET" && *p == path) {
        return match file_bytes(source, built_in) {
            Ok(bytes) => send(&stream, "200 OK", content_type(source), &bytes),
            Err(e) => send(&stream, "500 Internal Server Error", TEXT, e.as_bytes()),
        };
    } else if method != "GET" {
        ("405 Method Not Allowed", TEXT, "Only GET and POST work here.\n".to_string())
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

fn send_icon(stream: &TcpStream, content_type: &str, body: &[u8]) -> std::io::Result<()> {
    let mut out = stream;
    write!(
        out,
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; sandbox\r\n\
         Referrer-Policy: no-referrer\r\nCache-Control: max-age=86400\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    out.write_all(body)
}

pub fn param(query: &str, key: &str) -> Option<String> {
    query.split('&').filter_map(|pair| pair.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| percent_decode(v))
}

pub fn percent_decode(s: &str) -> String {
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
