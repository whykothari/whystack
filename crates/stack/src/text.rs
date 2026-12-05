use serde_json::Value;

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

pub fn header(line: &str) -> Option<&str> {
    let line = line.trim();
    let inner = line
        .strip_prefix("[[")
        .and_then(|l| l.split("]]").next())
        .or_else(|| line.strip_prefix('[').and_then(|l| l.split(']').next()))?;
    Some(inner.trim())
}

pub fn toml_array(items: &[String], one_line: bool) -> String {
    if items.is_empty() {
        return "[]".to_string();
    }
    if one_line {
        let quoted: Vec<String> = items
            .iter()
            .map(|item| Value::String(item.clone()).to_string())
            .collect();
        return format!("[{}]", quoted.join(", "));
    }
    let lines: String = items
        .iter()
        .map(|item| format!("  {},\n", Value::String(item.clone())))
        .collect();
    format!("[\n{lines}]")
}

pub fn matching(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let (opener, closer) = match bytes[open] {
        b'[' => (b'[', b']'),
        b'{' => (b'{', b'}'),
        _ => return None,
    };
    let mut depth = 0;
    let mut quote: Option<u8> = None;
    let mut comment = false;
    let mut i = open;
    while i < bytes.len() {
        let b = bytes[i];
        if comment {
            comment = b != b'\n';
        } else if let Some(q) = quote {
            if b == b'\\' && q == b'"' {
                i += 1;
            } else if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'#' && opener == b'[' {
            comment = true;
        } else if b == opener {
            depth += 1;
        } else if b == closer {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

pub fn json_match(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let (opener, closer) = if bytes[open] == b'[' {
        (b'[', b']')
    } else {
        (b'{', b'}')
    };
    let (mut depth, mut in_string, mut i) = (0, false, open);
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i += 1;
            } else if b == b'"' {
                in_string = false;
            }
        } else if b == b'"' {
            in_string = true;
        } else if b == opener {
            depth += 1;
        } else if b == closer {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

pub fn first_table(text: &str) -> usize {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if line.trim_start().starts_with('[') {
            return at;
        }
        at += line.len();
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_frontmatter() {
        let text = "---\nname: x\ndescription:  hi\n---\nname: y\n";
        assert_eq!(frontmatter(text, "name"), "x");
        assert_eq!(frontmatter(text, "description"), "hi");
        assert_eq!(frontmatter("name: x", "name"), "");
    }

    #[test]
    fn finds_local_links() {
        let text = "[a](b.md) [c](https://x) [d](e.md#top) [f](#here)";
        assert_eq!(md_links(text), ["b.md", "e.md"]);
    }

    #[test]
    fn knows_a_domain() {
        for good in ["github.com", "*.github.com", "localhost:8080", "a"] {
            assert!(is_domain(good), "{good}");
        }
        for bad in ["-a.com", "a..com", "https://a.com", "a.com:123456", "a b"] {
            assert!(!is_domain(bad), "{bad}");
        }
    }

    #[test]
    fn knows_an_mcp_url() {
        assert!(is_mcp_url("https://mcp.example.com/sse"));
        assert!(is_mcp_url("http://127.0.0.1:8080"));
        assert!(!is_mcp_url("https://xn--80ak6aa92e.com"));
        assert!(!is_mcp_url("ftp://a.com"));
        assert!(!is_mcp_url("https://a.com:99999"));
        assert!(!is_mcp_url("https://a.com/#x"));
    }

    #[test]
    fn puts_top_level_keys_before_the_first_table() {
        assert_eq!(first_table("[claude]\nx = 1\n"), 0);
        assert_eq!(first_table("# a\nmcp = []\n  [codex]\n"), 13);
        assert_eq!(first_table("a = 1\n"), 6);
    }
}
