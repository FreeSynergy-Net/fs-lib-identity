//! How the upstream client is set up.
//!
//! Pattern: Builder (upstream's `KanidmClientBuilder`) — we choose what it is given: an `https://`
//! server root, an optional private CA file, a time limit and the caller's token. We never call its
//! config-file readers or its `danger_*` switches.

use std::path::Path;

use kanidm_client::{KanidmClient, KanidmClientBuilder};
use url::Url;

use super::{UpstreamGroups, version};
use crate::error::{Error, Result};
use crate::token::Token;

const REQUEST_TIMEOUT_SECS: u64 = 30;

impl UpstreamGroups {
    /// A connection to `base_url` (`https://idm.example.org`). `ca_path` is a PEM file that adds a
    /// private CA to the trusted roots, for a server with its own certificate authority.
    ///
    /// A build with debug assertions asks the server for its version here and returns an error if it
    /// is not that of `kanidm_client` (which would otherwise end the process at the first call).
    /// Other builds send nothing here; there upstream only warns.
    pub async fn new(base_url: &str, token: Token, ca_path: Option<&Path>) -> Result<Self> {
        let base = server_root(base_url)?;
        let mut builder = KanidmClientBuilder::new()
            .address(base.clone())
            .request_timeout(REQUEST_TIMEOUT_SECS);
        if let Some(path) = ca_path {
            builder = builder
                .add_root_certificate_filepath(pem_file(path)?)
                .map_err(|e| Error::Setup(format!("CA certificate: {e:?}")))?;
        }
        let client = builder
            .build()
            .map_err(|e| Error::Setup(format!("{e:?}")))?;
        Self::connect(client, base, token).await
    }

    /// The built client becomes ours (apart from `new` so tests can reach a plain-HTTP answerer).
    pub(super) async fn connect(client: KanidmClient, base: String, token: Token) -> Result<Self> {
        if cfg!(debug_assertions) {
            version::settle(&client).await?;
        }
        client.set_token(token.expose().to_string()).await;
        Ok(Self::over(client, base))
    }
}

/// The server root, checked here: upstream panics on a URL it cannot parse, only warns about
/// `http://`, and drops a path prefix.
fn server_root(base_url: &str) -> Result<String> {
    let url = Url::parse(base_url).map_err(|e| Error::Setup(format!("server URL: {e}")))?;
    if url.scheme() != "https" {
        return Err(Error::Setup(
            "the server URL must start with https://".into(),
        ));
    }
    let plain = url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none()
        && url.username().is_empty()
        && url.password().is_none();
    if !plain {
        return Err(Error::Setup(
            "the server URL must be the server root, without path, query or credentials".into(),
        ));
    }
    Ok(url.into())
}

/// The path as upstream wants it, if the file holds a PEM certificate.
fn pem_file(path: &Path) -> Result<&str> {
    let pem = std::fs::read(path).map_err(|e| Error::Setup(format!("CA certificate: {e}")))?;
    if !String::from_utf8_lossy(&pem).contains("-----BEGIN CERTIFICATE-----") {
        return Err(Error::Setup(
            "CA certificate: no PEM certificate found".into(),
        ));
    }
    path.to_str()
        .ok_or_else(|| Error::Setup("CA certificate: the path is not UTF-8".into()))
}
