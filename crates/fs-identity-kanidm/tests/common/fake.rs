//! The Kanidm stand-in itself: stored groups and the call log (as REST v1 routes).

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use fs_identity_kanidm::{AccountApi, Error, GroupApi, KanidmDirectory, Result};
use kanidm_proto::v1::Entry;
use uuid::Uuid;

use super::{REALM, people};

#[derive(Clone, Debug)]
pub struct Stored {
    pub name: String,
    pub uuid: String,
    pub description: Option<String>,
    pub members: Vec<String>, // SPNs
}

#[derive(Default)]
pub struct FakeKanidm {
    pub groups: Mutex<Vec<Stored>>,
    pub log: Mutex<Vec<(String, String)>>,
    /// Person accounts: UUID and current SPN.
    pub accounts: Mutex<Vec<(Uuid, String)>>,
    /// An admin removes this member right after the next group read (between our read and write).
    pub removed_after_read: Mutex<Option<String>>,
}

impl FakeKanidm {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            accounts: Mutex::new(
                (1..)
                    .zip(["ada", "bo", "cy", "stranger", "zed"])
                    .map(|(i, n)| (Uuid::from_u128(i), format!("{n}@{REALM}")))
                    .collect(),
            ),
            ..Self::default()
        })
    }
    pub fn directory(self: &Arc<Self>) -> KanidmDirectory {
        KanidmDirectory::new(self.clone(), Arc::new(people()))
    }
    pub fn calls(&self) -> Vec<(String, String)> {
        self.log.lock().unwrap().clone()
    }
    pub fn writes(&self) -> usize {
        self.calls().iter().filter(|(m, _)| m != "GET").count()
    }
    pub fn clear_log(&self) {
        self.log.lock().unwrap().clear();
    }
    pub fn stored(&self, name: &str) -> Option<Stored> {
        self.groups
            .lock()
            .unwrap()
            .iter()
            .find(|g| g.name == name)
            .cloned()
    }
    fn resolve(&self, v: &str) -> Option<String> {
        let groups = self.groups.lock().unwrap();
        let name = v.split('@').next().unwrap_or(v);
        if let Some(g) = groups.iter().find(|g| g.name == name || g.uuid == v) {
            return Some(format!("{}@{REALM}", g.name));
        }
        let accounts = self.accounts.lock().unwrap();
        let found = accounts
            .iter()
            .find(|(id, a)| a == v || a.split('@').next() == Some(v) || id.to_string() == v);
        found.map(|(_, a)| a.clone())
    }
    /// An admin renames an account: the UUID stays, the SPN changes everywhere.
    pub fn rename(&self, old: &str, new: &str) {
        let (old, new) = (format!("{old}@{REALM}"), format!("{new}@{REALM}"));
        let mut accounts = self.accounts.lock().unwrap();
        let members = &mut self.groups.lock().unwrap();
        let names = accounts.iter_mut().map(|(_, a)| a);
        for value in names.chain(members.iter_mut().flat_map(|g| &mut g.members)) {
            if *value == old {
                value.clone_from(&new);
            }
        }
    }
    fn entry(g: &Stored) -> Entry {
        let one = |v: &str| vec![v.to_string()];
        let mut attrs = std::collections::BTreeMap::from([
            ("name".to_string(), one(&g.name)),
            ("spn".to_string(), one(&format!("{}@{REALM}", g.name))),
            ("uuid".to_string(), one(&g.uuid)),
            ("member".to_string(), g.members.clone()),
        ]);
        if let Some(d) = &g.description {
            attrs.insert("description".to_string(), one(d));
        }
        Entry { attrs }
    }
    fn record(&self, method: &str, path: String) {
        self.log.lock().unwrap().push((method.to_string(), path));
    }
    fn find(&self, id: &str) -> Option<usize> {
        self.groups
            .lock()
            .unwrap()
            .iter()
            .position(|g| g.name == id || g.uuid == id || format!("{}@{REALM}", g.name) == id)
    }
    /// Change the members of a group; an unknown value is refused, as Kanidm does.
    fn members(
        &self,
        method: &str,
        id: &str,
        values: &[String],
        change: impl FnOnce(&mut Vec<String>, Vec<String>),
    ) -> Result<()> {
        let route = format!("/v1/group/{id}/_attr/member");
        self.record(method, route.clone());
        let fail = |status| Error::Status {
            status,
            route: format!("{method} {route}"),
            detail: String::new(),
        };
        let i = self.find(id).ok_or_else(|| fail(404))?;
        let resolved: Option<Vec<_>> = values.iter().map(|v| self.resolve(v)).collect();
        let resolved = resolved.ok_or_else(|| fail(500))?;
        change(&mut self.groups.lock().unwrap()[i].members, resolved);
        Ok(())
    }
}

#[async_trait]
impl AccountApi for FakeKanidm {
    async fn spn_of(&self, account: Uuid) -> Result<Option<String>> {
        self.record("GET", format!("/v1/person/{account}"));
        let accounts = self.accounts.lock().unwrap();
        let found = accounts.iter().find(|(id, _)| *id == account);
        Ok(found.map(|(_, spn)| spn.clone()))
    }
}

#[async_trait]
impl GroupApi for FakeKanidm {
    async fn group(&self, name: &str) -> Result<Option<Entry>> {
        self.record("GET", format!("/v1/group/{name}"));
        let found = self.find(name);
        let answer = found.map(|i| Self::entry(&self.groups.lock().unwrap()[i]));
        if let (Some(i), Some(gone)) = (found, self.removed_after_read.lock().unwrap().take()) {
            self.groups.lock().unwrap()[i]
                .members
                .retain(|m| *m != gone);
        }
        Ok(answer)
    }
    async fn search_groups(&self, fragment: &str) -> Result<Vec<Entry>> {
        self.record("GET", format!("/v1/group/_search/{fragment}"));
        let groups = self.groups.lock().unwrap();
        let found = groups.iter().filter(|g| g.name.contains(fragment));
        Ok(found.map(Self::entry).collect())
    }
    async fn create_group(&self, name: &str) -> Result<()> {
        self.record("POST", "/v1/group".into());
        if self.find(name).is_some() {
            return Err(Error::Status {
                status: 409,
                route: "POST /v1/group".into(),
                detail: String::new(),
            });
        }
        let mut groups = self.groups.lock().unwrap();
        let uuid = format!("00000000-0000-4000-8000-{:012}", groups.len() + 1);
        groups.push(Stored {
            name: name.into(),
            uuid,
            description: None,
            members: vec![],
        });
        Ok(())
    }
    async fn set_description(&self, name: &str, description: &str) -> Result<()> {
        self.record("PUT", format!("/v1/group/{name}/_attr/description"));
        let i = self
            .find(name)
            .expect("the directory writes only what it read or made");
        self.groups.lock().unwrap()[i].description = Some(description.into());
        Ok(())
    }
    async fn set_members(&self, name: &str, members: &[String]) -> Result<()> {
        self.members("PUT", name, members, |have, new| *have = new)
    }
    async fn add_members(&self, name: &str, members: &[String]) -> Result<()> {
        self.members("POST", name, members, Extend::extend)
    }
    async fn remove_members(&self, name: &str, members: &[String]) -> Result<()> {
        self.members("DELETE", name, members, |have, gone| {
            have.retain(|m| !gone.contains(m));
        })
    }
    async fn delete_group(&self, name: &str) -> Result<bool> {
        self.record("DELETE", format!("/v1/group/{name}"));
        let Some(i) = self.find(name) else {
            return Ok(false);
        };
        let mut groups = self.groups.lock().unwrap();
        let spn = format!("{}@{REALM}", groups.remove(i).name);
        groups
            .iter_mut()
            .for_each(|g| g.members.retain(|m| *m != spn));
        Ok(true)
    }
}
