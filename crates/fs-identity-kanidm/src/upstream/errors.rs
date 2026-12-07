//! Upstream's `ClientError` as our [`Error`].
//!
//! Pattern: Adapter (pure function) — no text here can hold the token: URLs are cut from transport
//! errors and variants we do not expect are named, not printed.

use kanidm_client::ClientError;

use crate::error::Error;

const DETAIL_CHARS: usize = 300;

fn short(detail: &str) -> String {
    detail.chars().take(DETAIL_CHARS).collect()
}

pub(super) fn failed(route: String, error: ClientError) -> Error {
    match error {
        ClientError::Http(status, operation, opid) => Error::Status {
            status: status.as_u16(),
            route,
            detail: short(&format!("{operation:?} (operation {opid})")),
        },
        ClientError::InvalidRequest(detail) => Error::Status {
            status: 422,
            route,
            detail: short(&detail),
        },
        ClientError::Transport(e) => Error::Transport(e.without_url().to_string()),
        ClientError::UntrustedCertificate(detail) => {
            Error::Transport(format!("untrusted certificate: {}", short(&detail)))
        }
        ClientError::JsonDecode(e, opid) => Error::Decode {
            route,
            detail: format!("{} (operation {opid})", e.without_url()),
        },
        _ => Error::Transport(format!("{route}: the Kanidm client failed")),
    }
}
