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

/// The member values to send for a group: accounts, then nested group names. Fails, before anything
/// is written, if a person has no account.
pub fn member_values(group: &DirectoryGroup, people: &dyn PersonMap) -> Result<Vec<String>> {
    let (mut accounts, mut missing) = (vec![], vec![]);
    for person in &group.members {
        match people.account_of(person) {
            Some(a) => accounts.push(a),
            None => missing.push(person.clone()),
        }
    }
    if !missing.is_empty() {
        return Err(Error::UnmappedPeople(missing));
    }
    accounts.extend(group.nested.iter().map(|id| group_name(*id)));
    Ok(accounts)
}

/// The values of an attribute (empty if absent).
fn values<'a>(entry: &'a Entry, attr: &str) -> &'a [String] {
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
