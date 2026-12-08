//! [`LinkedPersonMap`]: the account links of the people (person, Kanidm UUID), resolved for one run.
//!
//! Pattern: Strategy — a [`PersonMap`] whose key is the account's UUID. The SPN changes on a rename or
//! a new domain, so it is read once per account when the map is built and never stored. Members are
//! written by UUID, so a name that moved to someone else after the read cannot take rights with it.

use uuid::Uuid;

use crate::api::AccountApi;
use crate::error::Result;
use crate::people::{PersonMap, StaticPersonMap};

/// The person map of one mirror run. Build a new one for every run.
#[derive(Clone, Debug, Default)]
pub struct LinkedPersonMap {
    ids: StaticPersonMap,
    names: StaticPersonMap,
}

impl LinkedPersonMap {
    /// Build the map from `(person IRI, account UUID)` links. Links that are not one to one are
    /// refused before any request; then each account is read once. A person whose account Kanidm does
    /// not have is left without one; an SPN no link resolves to belongs to nobody.
    pub async fn resolve(links: &[(String, Uuid)], accounts: &dyn AccountApi) -> Result<Self> {
        let mut ids = StaticPersonMap::new();
        for (person, account) in links {
            ids = ids.with(person.clone(), account.to_string())?;
        }
        let mut names = StaticPersonMap::new();
        for (i, (person, account)) in links.iter().enumerate() {
            if links[..i].iter().any(|(p, _)| p == person) {
                continue; // the same link twice: one read
            }
            if let Some(spn) = accounts.spn_of(*account).await? {
                names = names.with(person.clone(), spn)?;
            }
        }
        Ok(Self { ids, names })
    }
}

impl PersonMap for LinkedPersonMap {
    fn account_of(&self, person: &str) -> Option<String> {
        self.names.account_of(person)?;
        self.ids.account_of(person)
    }

    fn person_of(&self, member: &str) -> Option<String> {
        self.names.person_of(member)
    }
}
