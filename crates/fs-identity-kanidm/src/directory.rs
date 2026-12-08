//! [`KanidmDirectory`]: Kanidm as a `GroupDirectory` (ADR 0047).
//!
//! Pattern: Adapter (+ Strategy) — the groups core says what should be; this brings Kanidm there over
//! REST v1 through [`GroupApi`]. `apply` reads first and writes only what differs, so a repeat is
//! quiet and a hand edit of our own members in Kanidm is put back; members nobody mapped are reported,
//! never removed. Members of an existing group are written as changes only (add/remove), never as a
//! replacement of the whole list. Cycles are refused in fs-groups, not here.

use std::sync::Arc;

use async_trait::async_trait;
use fs_groups_core::{DirectoryGroup, GroupDirectory, Result};
use fs_interfaces::Capabilities;
use fs_objects::ObjectId;

use crate::api::GroupApi;
use crate::convert::{foreign_accounts, from_entry, member_delta, values};
use crate::naming::{PREFIX, group_name};
use crate::people::PersonMap;
use crate::report::{Change, Finding, Reason, Report};

/// Kanidm as a directory that mirrors our groups.
#[derive(Clone)]
pub struct KanidmDirectory {
    api: Arc<dyn GroupApi>,
    people: Arc<dyn PersonMap>,
}

impl KanidmDirectory {
    /// A directory over a server and a person map.
    pub fn new(api: Arc<dyn GroupApi>, people: Arc<dyn PersonMap>) -> Self {
        Self { api, people }
    }
}

impl KanidmDirectory {
    /// Bring one group to the wanted state and say what was done and what was left alone.
    ///
    /// Only our own (mapped) members and nested groups are removed or added, so a member someone else
    /// changed since the read is not written back. Members Kanidm has that nobody mapped are never
    /// named in a request and are returned as findings (ADR 0035 addendum, ADR 0082). With
    /// `dry_run`, nothing is written; the report shows what would be.
    ///
    /// A person without an account is left out and listed in [`Report::unmapped`]; the rest is
    /// written.
    ///
    /// A new group takes three writes (create, description, members); a change of members takes up to
    /// two (remove, then add). If one fails, the group stays with less than wanted, never more, and the
    /// next run completes it.
    pub async fn apply_report(&self, group: &DirectoryGroup, dry_run: bool) -> Result<Report> {
        let wanted = group.clone().normalised();
        let name = group_name(wanted.id);
        let people = self.people.as_ref();
        let mut report = Report::default();
        let Some(entry) = self.api.group(&name).await? else {
            report.changes.push(Change::Create);
            let new = member_delta(&[], &wanted, people);
            report.unmapped = new.unmapped;
            if !dry_run {
                self.api.create_group(&name).await?;
                self.api.set_description(&name, &wanted.name).await?;
                if !new.add.is_empty() {
                    self.api.set_members(&name, &new.add).await?;
                }
            }
            return Ok(report.finish());
        };
        let Some(current) = from_entry(&entry, self.people.as_ref()) else {
            return Ok(report); // cannot happen: the name is ours; nothing to compare
        };
        let foreign = foreign_accounts(&current);
        report.findings = foreign
            .iter()
            .map(|account| Finding {
                group: wanted.id,
                account: account.clone(),
                reason: Reason::NotMapped,
            })
            .collect();
        if current.name != wanted.name {
            report.changes.push(Change::SetDescription);
            if !dry_run {
                self.api.set_description(&name, &wanted.name).await?;
            }
        }
        let delta = member_delta(values(&entry, "member"), &wanted, people);
        report.unmapped.clone_from(&delta.unmapped);
        if !delta.is_empty() {
            report.changes.push(Change::SetMembers);
            if !dry_run {
                if !delta.remove.is_empty() {
                    self.api.remove_members(&name, &delta.remove).await?;
                }
                if !delta.add.is_empty() {
                    self.api.add_members(&name, &delta.add).await?;
                }
            }
        }
        Ok(report.finish())
    }
}

#[async_trait]
impl GroupDirectory for KanidmDirectory {
    fn capabilities(&self) -> Capabilities {
        let mut c = Capabilities::new("kanidm");
        c.supported("directory.apply").supported("directory.read");
        c.unsupported(
            "invite.create",
            "Kanidm has no invitations; fs-groups keeps them (kanidm#4659)",
        );
        c.unsupported(
            "right.grant",
            "Kanidm delegation is all or nothing; fs-groups keeps the finer rights (kanidm#4641)",
        );
        c
    }

    async fn read(&self, id: ObjectId) -> Result<Option<DirectoryGroup>> {
        let entry = self.api.group(&group_name(id)).await?;
        Ok(entry.and_then(|e| from_entry(&e, self.people.as_ref())))
    }

    async fn list(&self) -> Result<Vec<DirectoryGroup>> {
        let found = self.api.search_groups(PREFIX).await?;
        Ok(found
            .iter()
            .filter_map(|e| from_entry(e, self.people.as_ref()))
            .collect())
    }

    async fn apply(&self, group: &DirectoryGroup) -> Result<()> {
        self.apply_report(group, false).await?;
        Ok(())
    }

    async fn remove(&self, id: ObjectId) -> Result<()> {
        self.api.delete_group(&group_name(id)).await?;
        Ok(())
    }
}
