use std::sync::{Arc, OnceLock};
use std::time::Duration;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig};

#[expect(deprecated)]
fn agent() -> &'static Agent {
    static AGENT: OnceLock<Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        Agent::config_builder()
            .https_only(true)
            .http_status_as_error(false)
            .tls_config(
                TlsConfig::builder()
                    .root_certs(RootCerts::PlatformVerifier)
                    .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
                    .build(),
            )
            .build()
            .into()
    })
}

pub fn query_part(q: &str) -> String {
    q.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

pub fn get_text(url: &str, max_bytes: u64, timeout: Duration) -> Result<String, String> {
    let mut response =
        agent().get(url).config().timeout_global(Some(timeout)).build().call().map_err(|e| e.to_string())?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    response.body_mut().with_config().limit(max_bytes).read_to_string().map_err(|e| e.to_string())
}

pub fn get_bytes(url: &str, max_bytes: u64, timeout: Duration) -> Result<Vec<u8>, String> {
    let mut response =
        agent().get(url).config().timeout_global(Some(timeout)).build().call().map_err(|e| e.to_string())?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    response.body_mut().with_config().limit(max_bytes).read_to_vec().map_err(|e| e.to_string())
}

pub fn call(
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
    max_bytes: u64,
    timeout: Duration,
) -> Option<(u16, String)> {
    fn setup<B>(r: ureq::RequestBuilder<B>, headers: &[(&str, &str)], timeout: Duration) -> ureq::RequestBuilder<B> {
        let mut r = r.config().timeout_global(Some(timeout)).max_redirects(0).build();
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
    let text = response.body_mut().with_config().limit(max_bytes).read_to_string().ok()?;
    Some((status, text))
}
