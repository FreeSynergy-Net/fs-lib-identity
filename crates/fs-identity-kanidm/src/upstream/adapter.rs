//! The adapter itself: each [`GroupApi`] call is one upstream call.
//!
//! Pattern: Adapter — our names and errors outside, `kanidm_client` inside.

use async_trait::async_trait;
use kanidm_client::{ClientError, KanidmClient, StatusCode};
use kanidm_proto::v1::Entry;

use super::errors::failed;
use crate::api::GroupApi;
use crate::error::{Error, Result};

/// One Kanidm server, reached with one service-account token.
pub struct UpstreamGroups {
    client: KanidmClient,
    base: String,
}

impl UpstreamGroups {
    pub(super) fn over(client: KanidmClient, base: String) -> Self {
        Self { client, base }
    }
}

impl std::fmt::Debug for UpstreamGroups {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpstreamGroups")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

/// An id as one path segment; the upstream client puts it into the URL as it is.
fn segment(s: &str) -> Result<&str> {
    let bad = s.is_empty()
        || s == "."
        || s == ".."
        || s.chars().any(|c| {
            matches!(c, '/' | '\\' | '?' | '#' | '%') || c.is_whitespace() || c.is_control()
        });
    if bad {
        Err(Error::BadId(s.into()))
    } else {
        Ok(s)
    }
}

fn borrowed(members: &[String]) -> Vec<&str> {
    members.iter().map(String::as_str).collect()
}

#[async_trait]
impl GroupApi for UpstreamGroups {
    async fn group(&self, name: &str) -> Result<Option<Entry>> {
        let name = segment(name)?;
        let answer = self.client.idm_group_get(name).await;
        answer.map_err(|e| failed(format!("GET /v1/group/{name}"), e))
    }

    async fn search_groups(&self, fragment: &str) -> Result<Vec<Entry>> {
        let fragment = segment(fragment)?;
        let answer = self.client.idm_group_search(fragment).await;
        answer.map_err(|e| failed(format!("GET /v1/group/_search/{fragment}"), e))
    }

    async fn create_group(&self, name: &str) -> Result<()> {
        let answer = self.client.idm_group_create(segment(name)?, None).await;
        answer.map_err(|e| failed("POST /v1/group".into(), e))
    }

    async fn set_description(&self, name: &str, description: &str) -> Result<()> {
        let name = segment(name)?;
        let answer = self
            .client
            .idm_group_set_description(name, description)
            .await;
        answer.map_err(|e| failed(format!("PUT /v1/group/{name}/_attr/description"), e))
    }

    async fn set_members(&self, name: &str, members: &[String]) -> Result<()> {
        let name = segment(name)?;
        let members = borrowed(members);
        let answer = self.client.idm_group_set_members(name, &members).await;
        answer.map_err(|e| failed(format!("PUT /v1/group/{name}/_attr/member"), e))
    }

    async fn add_members(&self, name: &str, members: &[String]) -> Result<()> {
        let name = segment(name)?;
        let members = borrowed(members);
        let answer = self.client.idm_group_add_members(name, &members).await;
        answer.map_err(|e| failed(format!("POST /v1/group/{name}/_attr/member"), e))
    }

    async fn remove_members(&self, name: &str, members: &[String]) -> Result<()> {
        let name = segment(name)?;
        let members = borrowed(members);
        let answer = self.client.idm_group_remove_members(name, &members).await;
        answer.map_err(|e| failed(format!("DELETE /v1/group/{name}/_attr/member"), e))
    }

    async fn delete_group(&self, name: &str) -> Result<bool> {
        let name = segment(name)?;
        match self.client.idm_group_delete(name).await {
            Ok(()) => Ok(true),
            Err(ClientError::Http(StatusCode::NOT_FOUND, ..)) => Ok(false),
            Err(e) => Err(failed(format!("DELETE /v1/group/{name}"), e)),
        }
    }
}
