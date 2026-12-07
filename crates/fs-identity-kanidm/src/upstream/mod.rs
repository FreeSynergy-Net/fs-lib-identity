//! [`UpstreamGroups`]: Kanidm's own `kanidm_client`, unchanged, behind [`GroupApi`].
//!
//! Pattern: Adapter — the one place that names `kanidm_client`. It sets the client up (HTTPS only,
//! certificate checks never off, token from the caller) and translates its errors. The upstream
//! client derives `Debug` including the token, so it is never printed and never handed out.

mod adapter;
mod errors;
mod setup;
#[cfg(test)]
mod tests;
mod version;

pub use adapter::UpstreamGroups;
