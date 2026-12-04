pub fn frontmatter(text: &str, key: &str) -> String {
    let mut lines = text.lines();
    if lines.next() != Some("---") {
        return String::new();
    }
    let prefix = format!("{key}:");
    for line in lines {
        if line == "---" {
            break;
        }
        if let Some(rest) = line.strip_prefix(&prefix) {
            return rest.trim_start_matches(' ').to_string();
        }
    }
    String::new()
}

pub fn md_links(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut rest = line;
        while let Some(at) = rest.find("](") {
            let after = &rest[at + 2..];
            let Some(end) = after.find(')') else {
                break;
            };
            let link = &after[..end];
            let link = link.split('#').next().unwrap_or("");
            let scheme = link
                .split_once(':')
                .is_some_and(|(s, _)| s.chars().all(|c| c.is_ascii_lowercase()));
            if !link.is_empty() && !scheme {
                out.push(link.to_string());
            }
            rest = &after[end + 1..];
        }
    }
    out
}

fn label_ok(label: &str) -> bool {
    let b = label.as_bytes();
    !b.is_empty()
        && b[0].is_ascii_alphanumeric()
        && b[b.len() - 1].is_ascii_alphanumeric()
        && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-')
}

pub fn is_domain(entry: &str) -> bool {
    let entry = entry.strip_prefix("*.").unwrap_or(entry);
    let (host, port) = match entry.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (entry, None),
    };
    if let Some(p) = port
        && (!(1..=5).contains(&p.len()) || !p.bytes().all(|c| c.is_ascii_digit()))
    {
        return false;
    }
    host.split('.').all(label_ok)
}

fn octet(text: &str) -> bool {
    let ok = !text.is_empty() && text.len() <= 3 && text.bytes().all(|c| c.is_ascii_digit());
    ok && (text.len() == 1 || !text.starts_with('0')) && text.parse::<u16>().is_ok_and(|n| n <= 255)
}

pub fn is_host(host: &str) -> bool {
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() == 4 && parts.iter().all(|p| octet(p)) {
        return true;
    }
    let Some((last, rest)) = parts.split_last() else {
        return false;
    };
    let last_ok = last.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && last.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-');
    last_ok
        && rest
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
}

pub fn is_port(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 5
        && text.bytes().all(|c| c.is_ascii_digit())
        && (text.len() < 5 || text.parse::<u32>().is_ok_and(|n| n <= 65535))
        && !(text.len() == 5 && text.starts_with('0'))
}

pub fn is_mcp_url(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    if tail.contains('#') || tail.chars().any(char::is_whitespace) {
        return false;
    }
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if port.is_some_and(|p| !is_port(p)) || !is_host(host) {
        return false;
    }
    !host
        .split('.')
        .any(|l| l.to_ascii_lowercase().starts_with("xn--"))
}

pub fn is_token_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"!#$%&*+.^_`|~-".contains(&c))
}

pub fn is_header_value(text: &str) -> bool {
    text.chars()
        .all(|c| c == '\t' || (' '..='~').contains(&c) || ('\u{80}'..='\u{ff}').contains(&c))
}

pub fn simple_name(text: &str, extra: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}
