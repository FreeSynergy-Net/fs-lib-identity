//! Exactly one person per account, the account known by its UUID.

mod common;

use std::sync::Arc;

use common::{FakeKanidm, dg, person};
use fs_groups_core::GroupDirectory;
use fs_identity_kanidm::{
    Change, Error, FOREIGN, KanidmDirectory, LinkedPersonMap, PersonMap, StaticPersonMap,
    naming::group_name,
};
use fs_objects::ObjectId;
use uuid::Uuid;

/// The UUIDs of the stand-in's accounts.
const ADA: Uuid = Uuid::from_u128(1);
const BO: Uuid = Uuid::from_u128(2);
const GONE: Uuid = Uuid::from_u128(99);

async fn linked(k: &Arc<FakeKanidm>, links: &[(&str, Uuid)]) -> KanidmDirectory {
    let links: Vec<_> = links.iter().map(|(n, id)| (person(n), *id)).collect();
    let map = LinkedPersonMap::resolve(&links, k.as_ref()).await.unwrap();
    KanidmDirectory::new(k.clone(), Arc::new(map))
}

#[tokio::test]
async fn a_person_without_an_account_is_listed_and_the_others_are_written() {
    let k = FakeKanidm::new();
    let d = linked(&k, &[("ada", ADA), ("cy", GONE)]).await;
    let id = ObjectId::new();
    let want = dg(id, "Club", &["ada", "cy", "ghost"], &[]);
    let report = d.apply_report(&want, false).await.unwrap();
    assert_eq!(report.changes, [Change::Create]);
    assert_eq!(report.unmapped, [person("cy"), person("ghost")]);
    assert_eq!(k.stored(&group_name(id)).unwrap().members, ["ada@idm.test"]);
    k.clear_log();
    let again = d.apply_report(&want, false).await.unwrap();
    assert_eq!(
        (again.changes.len(), again.unmapped.len(), k.writes()),
        (0, 2, 0)
    );
}

#[test]
fn the_static_map_refuses_a_second_person_or_account() {
    let map = StaticPersonMap::new()
        .with(person("ada"), "ada@idm.test")
        .unwrap();
    for (who, account) in [("bo", " ADA@idm.test"), ("ada", "bo@idm.test")] {
        let refused = map.clone().with(person(who), account);
        assert!(matches!(refused, Err(Error::AlreadyLinked { .. })), "{who}");
    }
    let same = map.with(person("ada"), "ada@idm.test").unwrap();
    assert_eq!(same.person_of("ada@idm.test"), Some(person("ada")));
}

#[tokio::test]
async fn the_linked_map_refuses_a_second_person_or_account_before_any_request() {
    let k = FakeKanidm::new();
    for links in [[("ada", ADA), ("bo", ADA)], [("ada", ADA), ("ada", BO)]] {
        let links = links.map(|(n, id)| (person(n), id));
        let refused = LinkedPersonMap::resolve(&links, k.as_ref()).await;
        assert!(matches!(refused, Err(Error::AlreadyLinked { .. })));
    }
    assert_eq!(k.calls().len(), 0);
    let twice = [(person("ada"), ADA), (person("ada"), ADA)];
    LinkedPersonMap::resolve(&twice, k.as_ref()).await.unwrap();
    assert_eq!(k.calls().len(), 1, "one read per account");
}

#[tokio::test]
async fn a_renamed_account_is_still_the_same_person() {
    let k = FakeKanidm::new();
    let id = ObjectId::new();
    let want = dg(id, "Club", &["ada"], &[]);
    linked(&k, &[("ada", ADA)])
        .await
        .apply(&want)
        .await
        .unwrap();
    k.rename("ada", "lovelace");
    let d = linked(&k, &[("ada", ADA)]).await;
    assert_eq!(d.read(id).await.unwrap().unwrap(), want);
    k.clear_log();
    d.apply(&want).await.unwrap();
    assert_eq!(k.writes(), 0);
}

#[tokio::test]
async fn an_spn_no_link_resolves_to_is_foreign_and_stays() {
    let k = FakeKanidm::new();
    let id = ObjectId::new();
    let d = linked(&k, &[("ada", ADA), ("bo", BO)]).await;
    d.apply(&dg(id, "Club", &["ada", "bo"], &[])).await.unwrap();
    // Bo's link is taken away: the account is nobody's now, and never removed.
    let d = linked(&k, &[("ada", ADA)]).await;
    let seen = d.read(id).await.unwrap().unwrap();
    assert!(seen.members.contains(&format!("{FOREIGN}bo@idm.test")));
    let report = d
        .apply_report(&dg(id, "Club", &[], &[]), false)
        .await
        .unwrap();
    assert_eq!(report.findings[0].account, "bo@idm.test");
    assert_eq!(k.stored(&group_name(id)).unwrap().members, ["bo@idm.test"]);
}

#[tokio::test]
async fn a_name_that_moved_after_the_run_began_takes_no_rights_with_it() {
    let k = FakeKanidm::new();
    let d = linked(&k, &[("ada", ADA)]).await;
    k.rename("ada", "lovelace");
    k.rename("stranger", "ada");
    let id = ObjectId::new();
    d.apply(&dg(id, "Club", &["ada"], &[])).await.unwrap();
    assert_eq!(
        k.stored(&group_name(id)).unwrap().members,
        ["lovelace@idm.test"]
    );
}
