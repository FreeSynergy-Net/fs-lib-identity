//! [`GroupApi`] and [`AccountApi`]: what the directory needs from a Kanidm server.
//!
//! Pattern: Adapter (its target interface) — [`crate::UpstreamGroups`] puts Kanidm's own client behind
//! it; tests put a stand-in behind it. `name` is a group name, SPN or UUID.

use async_trait::async_trait;
use kanidm_proto::v1::Entry;
use uuid::Uuid;

use crate::error::Result;

/// Pattern: Adapter (target interface) — the group calls of one Kanidm server.
#[async_trait]
pub trait GroupApi: Send + Sync {
    /// The group, or `None` if there is none.
    async fn group(&self, name: &str) -> Result<Option<Entry>>;
    /// Groups whose name contains the fragment.
    async fn search_groups(&self, fragment: &str) -> Result<Vec<Entry>>;
    /// Create an empty group.
    async fn create_group(&self, name: &str) -> Result<()>;
    /// Replace the description.
    async fn set_description(&self, name: &str, description: &str) -> Result<()>;
    /// Replace all members.
    async fn set_members(&self, name: &str, members: &[String]) -> Result<()>;
    /// Add members.
    async fn add_members(&self, name: &str, members: &[String]) -> Result<()>;
    /// Remove these members.
    async fn remove_members(&self, name: &str, members: &[String]) -> Result<()>;
    /// `true` if the group was deleted, `false` if it was not there.
    async fn delete_group(&self, name: &str) -> Result<bool>;
}

/// Pattern: Adapter (target interface) — the one account read of a Kanidm server.
#[async_trait]
pub trait AccountApi: Send + Sync {
    /// The current SPN of the person account with this UUID, or `None` if there is none.
    async fn spn_of(&self, account: Uuid) -> Result<Option<String>>;
}
