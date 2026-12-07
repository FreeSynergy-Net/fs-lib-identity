//! The version check that comes before upstream's own.
//!
//! Pattern: Proxy (protection) — upstream's client is only used once the server is known to be of its
//! version; deviation: the guard runs once, at construction, not in front of every call.
//!
//! Why: `kanidm_client` built with debug assertions calls `std::process::exit(1)` on the first
//! response it sees whose version differs from its own (or is missing). A library must not end its
//! host, so we ask first through upstream's plain `reqwest` client, which does not check, and then
//! let upstream spend its one check on an answer we just saw to be good. No token is set yet.

use kanidm_client::KanidmClient;
use kanidm_proto::constants::KVERSION;

use super::errors::failed;
use crate::error::{Error, Result};

/// The version of the pinned `kanidm_client`; upstream keeps its own constant private, and a test
/// holds this one and the `=` pin in `Cargo.toml` together.
const CLIENT_VERSION: &str = "1.12.2";
const ROUTE: &str = "/status";

pub(super) async fn settle(client: &KanidmClient) -> Result<()> {
    let answer = client.client().get(client.make_url(ROUTE)).send().await;
    let answer = answer.map_err(|e| Error::Transport(e.without_url().to_string()))?;
    let server = answer
        .headers()
        .get(KVERSION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("unknown");
    if server != CLIENT_VERSION {
        return Err(Error::Setup(format!(
            "Kanidm server {server}, client {CLIENT_VERSION} (HTTP {} from {ROUTE}): both must be \
             the same version in a build with debug assertions",
            answer.status().as_u16()
        )));
    }
    let spent: std::result::Result<bool, _> = client.perform_get_request(ROUTE).await;
    spent
        .map(drop)
        .map_err(|e| failed(format!("GET {ROUTE}"), e))
}
