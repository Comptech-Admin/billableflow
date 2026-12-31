//! Reads the newest release on GitHub.
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};

const PAGE: &str = "https://github.com/Comptech-Admin/billableflow/releases/latest/download/latest.json";

/// The tests, which run on Linux, use a page and key of their own.
fn or_test(name: &str, real: &str) -> String {
    let test = if cfg!(windows) { None } else { std::env::var(name).ok() };
    test.unwrap_or_else(|| real.into())
}
pub fn page() -> String {
    or_test("BILLABLEFLOW_UPDATE_PAGE", PAGE)
}
pub fn key() -> String {
    or_test("BILLABLEFLOW_UPDATE_KEY", billableflow_core::online::KEY)
}

pub fn get(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(cfg!(windows))
        .user_agent("BillableFlow")
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into();
    let offline = |e: ureq::Error| match e {
        ureq::Error::StatusCode(c) => format!("The update page is not available right now ({c})."),
        ureq::Error::BodyExceedsLimit(_) => "The download is not the expected size, so it was not used.".into(),
        _ => format!("Could not reach the update page. Check the internet connection. ({e})"),
    };
    agent.get(url).call().map_err(offline)?.body_mut().with_config().limit(limit + 1).read_to_vec().map_err(offline)
}
