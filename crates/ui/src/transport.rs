use crate::page_token::{IPV6, port, same_secret, token};
use crate::routes::{body_limit, error_json, post, route};
use crate::web_files::served;
use std::io::{BufRead, BufReader, Read, Take, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;
use whystack_base::web_request::percent_decode;

pub const LOOPBACK: &str = "127.0.0.1";
pub const PAGE_NAME: &str = "whystack.localhost";
pub const TEXT: &str = "text/plain; charset=utf-8";
pub const JSON: &str = "application/json; charset=utf-8";
const NO_STORE: &str = "Cache-Control: no-store";
const KEEP: &str = "Cache-Control: max-age=31536000, immutable";
const MAX_HEAD: u64 = 16 * 1024;
const IDLE: Duration = Duration::from_secs(60);
const READING: Duration = Duration::from_secs(5);
const ICON_HEADERS: &str = "Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; sandbox\r\n\
     Cache-Control: max-age=86400";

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
    stream.set_nodelay(true)?;
    let mut reader = BufReader::new((&stream).take(0));
    while answer(&stream, &mut reader)? {}
    Ok(())
}

fn answer(stream: &TcpStream, reader: &mut BufReader<Take<&TcpStream>>) -> std::io::Result<bool> {
    let mut request_line = String::new();
    reader.get_mut().set_limit(MAX_HEAD);
    stream.set_read_timeout(Some(IDLE))?;
    if !reader.read_line(&mut request_line).is_ok_and(|read| read > 0) {
        return Ok(false);
    }
    stream.set_read_timeout(Some(READING))?;
    let mut host = String::new();
    let mut origin = String::new();
    let mut given = String::new();
    let mut length = 0;
    let mut open = request_line.trim_end().ends_with("HTTP/1.1");
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            open = false;
            break;
        }
        if line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            let value = value.trim();
            if name.eq_ignore_ascii_case("host") {
                host = value.to_string();
            } else if name.eq_ignore_ascii_case("origin") {
                origin = value.to_string();
            } else if name.eq_ignore_ascii_case("x-whystack-token") {
                given = value.to_string();
            } else if name.eq_ignore_ascii_case("content-length") {
                length = value.parse().unwrap_or(usize::MAX);
            } else if name.eq_ignore_ascii_case("transfer-encoding")
                || (name.eq_ignore_ascii_case("connection")
                    && value.split(',').any(|part| part.trim().eq_ignore_ascii_case("close")))
            {
                open = false;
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
    let mut unread = length > 0;
    open &= matches!(method, "GET" | "POST");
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
            unread = false;
            post(path, &String::from_utf8_lossy(&body))
        }
    } else if method != "GET" {
        ("405 Method Not Allowed", TEXT, "Only GET and POST work here.\n".to_string())
    } else if let Some((kind, bytes)) = whystack_providers::mcp_servers::public_registry::icon(path)
        .or_else(|| whystack_engine::registries::icon(path))
        .or_else(|| whystack_stack::plugins::picture(path))
    {
        return send(stream, "200 OK", kind, ICON_HEADERS, &bytes, open && !unread);
    } else if let Some(file) = served(path) {
        return match file {
            Ok(file) => {
                let headers = if file.keep { KEEP } else { NO_STORE };
                send(stream, "200 OK", file.kind, headers, &file.bytes, open && !unread)
            }
            Err(e) => send(stream, "500 Internal Server Error", TEXT, NO_STORE, e.as_bytes(), open && !unread),
        };
    } else {
        route(path, query)
    };

    send(stream, status, content_type, NO_STORE, body.as_bytes(), open && !unread)
}

fn send(
    mut stream: &TcpStream,
    status: &str,
    content_type: &str,
    headers: &str,
    body: &[u8],
    open: bool,
) -> std::io::Result<bool> {
    let connection = if open { "keep-alive" } else { "close" };
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Referrer-Policy: no-referrer\r\n{headers}\r\nX-Content-Type-Options: nosniff\r\nConnection: {connection}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    stream.write_all(&out)?;
    Ok(open)
}

pub fn param(query: &str, key: &str) -> Option<String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| percent_decode(&v.replace('+', " ")))
}
