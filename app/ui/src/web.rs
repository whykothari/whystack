//! HTTPS calls to outside services, through ureq with rustls. The computer's own certificate store
//! checks each server, as curl does. Only https URLs are permitted, and each answer has a size limit.

use std::sync::OnceLock;
use std::time::Duration;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig};

/// One agent for the whole app, so calls to the same host can share a connection.
fn agent() -> &'static Agent {
    static AGENT: OnceLock<Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        Agent::config_builder()
            .https_only(true)
            .http_status_as_error(false)
            .tls_config(
                TlsConfig::builder()
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .build()
            .into()
    })
}

/// The body of a GET as text. Fails on a status that is not 2xx, a body over `max_bytes`, or no
/// answer in `timeout`.
pub fn get_text(url: &str, max_bytes: u64, timeout: Duration) -> Result<String, String> {
    let mut response = agent()
        .get(url)
        .config()
        .timeout_global(Some(timeout))
        .build()
        .call()
        .map_err(|e| e.to_string())?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    response
        .body_mut()
        .with_config()
        .limit(max_bytes)
        .read_to_string()
        .map_err(|e| e.to_string())
}

/// A call with headers and an optional JSON body: a POST with a body, else a GET. Gives the status and
/// the body, for any status, or None when no answer came. It follows no redirect, so the headers go
/// only to `url`.
pub fn call(
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
    max_bytes: u64,
    timeout: Duration,
) -> Option<(u16, String)> {
    fn setup<B>(
        r: ureq::RequestBuilder<B>,
        headers: &[(&str, &str)],
        timeout: Duration,
    ) -> ureq::RequestBuilder<B> {
        let mut r = r
            .config()
            .timeout_global(Some(timeout))
            .max_redirects(0)
            .build();
        for (name, value) in headers {
            r = r.header(*name, *value);
        }
        r
    }
    let sent = match body {
        Some(body) => setup(agent().post(url), headers, timeout).send(body),
        None => setup(agent().get(url), headers, timeout).call(),
    };
    let mut response = sent.ok()?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .with_config()
        .limit(max_bytes)
        .read_to_string()
        .ok()?;
    Some((status, text))
}
