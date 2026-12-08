//! Which Kanidm account is which person.
//!
//! Pattern: Strategy — the program that knows both worlds (people in fs-people, accounts in Kanidm)
//! supplies the map; this crate guesses nothing. `account_of` gives the string sent in `member`
//! (an SPN `name@domain` or a UUID); `person_of` reads what Kanidm sends back, which is the SPN.
//! One person has at most one account and one account at most one person.

use std::collections::BTreeMap;

use crate::error::{Error, Result};

/// Pattern: Strategy — the mapping between person IRIs (as fs-groups holds them) and Kanidm accounts.
pub trait PersonMap: Send + Sync {
    /// The account for a person, as it should be sent to Kanidm. `None` if the person has none.
    fn account_of(&self, person: &str) -> Option<String>;
    /// The person for a member string that Kanidm sent back (an SPN). `None` if unknown.
    fn person_of(&self, member: &str) -> Option<String>;
}

/// A fixed map, built by the caller. Give the SPN (`ada@idm.example.org`), since that is what
/// Kanidm returns; a UUID here would never match what is read back.
#[derive(Clone, Debug, Default)]
pub struct StaticPersonMap {
    forward: BTreeMap<String, String>,
    backward: BTreeMap<String, String>,
}

/// One spelling per account.
fn normal(account: &str) -> String {
    account.trim().to_lowercase()
}

impl StaticPersonMap {
    /// An empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one person and their account. The account is trimmed and lower-cased (Kanidm answers SPNs
    /// in lower case), and so is the member string looked up in `person_of`. A second account for a
    /// person or a second person for an account is refused; the same pair again changes nothing.
    pub fn with(mut self, person: impl Into<String>, account: impl Into<String>) -> Result<Self> {
        let (person, account) = (person.into(), normal(&account.into()));
        let other_account = self.forward.get(&person).is_some_and(|a| *a != account);
        let other_person = self.backward.get(&account).is_some_and(|p| *p != person);
        if other_account || other_person {
            return Err(Error::AlreadyLinked { person, account });
        }
        self.backward.insert(account.clone(), person.clone());
        self.forward.insert(person, account);
        Ok(self)
    }
}

impl PersonMap for StaticPersonMap {
    fn account_of(&self, person: &str) -> Option<String> {
        self.forward.get(person).cloned()
    }

    fn person_of(&self, member: &str) -> Option<String> {
        self.backward.get(&normal(member)).cloned()
    }
}
