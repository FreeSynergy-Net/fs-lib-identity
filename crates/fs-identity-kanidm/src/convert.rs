//! Directory group <-> Kanidm entry.
//!
//! Pattern: Adapter — the one place that maps our vocabulary (name, members, nested) to Kanidm's
//! attributes (`name`, `description`, `member`) and back. Kanidm vocabulary stops here.

use fs_groups_core::DirectoryGroup;
use kanidm_proto::v1::Entry;

use crate::error::{Error, Result};
use crate::naming::{group_id, group_name};
use crate::people::PersonMap;

/// What `read` returns for a member Kanidm has that we cannot map to a person: the raw value after
/// this prefix. `read` shows it; `apply` reports it and leaves it alone (ADR 0035 addendum).
pub const FOREIGN: &str = "kanidm:";

/// The raw values (as Kanidm answered them) of the members of a read group that nobody mapped.
pub fn foreign_accounts(group: &DirectoryGroup) -> Vec<String> {
    group
        .members
        .iter()
        .filter_map(|m| m.strip_prefix(FOREIGN))
        .map(str::to_string)
        .collect()
}

/// What to add to and remove from `member`. Only values of ours are in it: members nobody mapped are
/// in neither list, so a request never names them.
#[derive(Debug, Default)]
pub struct Delta {
    /// Accounts and nested group names that are wanted and not there.
    pub add: Vec<String>,
    /// Values Kanidm answered that are ours and no longer wanted.
    pub remove: Vec<String>,
}

impl Delta {
    /// Nothing to write.
    pub fn is_empty(&self) -> bool {
        self.add.is_empty() && self.remove.is_empty()
    }
}

/// The change from the member values `have` to the `wanted` group; against no values it is the whole
/// member list of a new group. [`FOREIGN`] strings in `wanted` are not ours and are never written.
/// Fails, before anything is written, if a wanted person has no account.
pub fn member_delta(
    have: &[String],
    wanted: &DirectoryGroup,
    people: &dyn PersonMap,
) -> Result<Delta> {
    let mut delta = Delta::default();
    let (mut persons, mut nested) = (vec![], vec![]);
    for value in have {
        if let Some(child) = group_id(value) {
            if wanted.nested.contains(&child) {
                nested.push(child);
            } else {
                delta.remove.push(value.clone());
            }
        } else if let Some(person) = people.person_of(value) {
            if wanted.members.contains(&person) {
                persons.push(person);
            } else {
                delta.remove.push(value.clone());
            }
        }
    }
    let mut missing = vec![];
    let ours = wanted.members.iter().filter(|m| !m.starts_with(FOREIGN));
    for person in ours.filter(|m| !persons.contains(m)) {
        match people.account_of(person) {
            Some(account) => delta.add.push(account),
            None => missing.push(person.clone()),
        }
    }
    if !missing.is_empty() {
        return Err(Error::UnmappedPeople(missing));
    }
    let children = wanted.nested.iter().filter(|id| !nested.contains(id));
    delta.add.extend(children.map(|id| group_name(*id)));
    Ok(delta)
}

/// The values of an attribute (empty if absent).
pub fn values<'a>(entry: &'a Entry, attr: &str) -> &'a [String] {
    entry.attrs.get(attr).map_or(&[], Vec::as_slice)
}

/// Read a Kanidm entry as a directory group; `None` if it is not one of ours (name without our prefix).
pub fn from_entry(entry: &Entry, people: &dyn PersonMap) -> Option<DirectoryGroup> {
    let first = |attr| values(entry, attr).first().map(String::as_str);
    let id = group_id(first("name").or_else(|| first("spn"))?)?;
    let mut group = DirectoryGroup {
        id,
        name: first("description").unwrap_or_default().to_string(),
        members: vec![],
        nested: vec![],
    };
    for value in values(entry, "member") {
        if let Some(child) = group_id(value) {
            group.nested.push(child);
        } else if let Some(person) = people.person_of(value) {
            group.members.push(person);
        } else {
            group.members.push(format!("{FOREIGN}{value}"));
        }
    }
    Some(group.normalised())
}
