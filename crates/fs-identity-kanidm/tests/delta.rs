//! Members are written as changes only (add/remove), never as a replacement of the whole list.

mod common;

use common::{FakeKanidm, dg, person};
use fs_groups_core::GroupDirectory;
use fs_identity_kanidm::naming::group_name;
use fs_objects::ObjectId;

#[tokio::test]
async fn a_member_removed_between_read_and_write_is_not_re_added() {
    let k = FakeKanidm::new();
    let d = k.directory();
    let id = ObjectId::new();
    d.apply(&dg(id, "Club", &["ada", "bo"], &[])).await.unwrap();
    *k.removed_after_read.lock().unwrap() = Some("bo@idm.test".into());
    d.apply(&dg(id, "Club", &["ada", "bo", "cy"], &[]))
        .await
        .unwrap();
    assert_eq!(
        k.stored(&group_name(id)).unwrap().members,
        ["ada@idm.test", "cy@idm.test"]
    );
}

#[tokio::test]
async fn a_change_removes_then_adds_and_never_names_a_foreign_member() {
    let k = FakeKanidm::new();
    let d = k.directory();
    let id = ObjectId::new();
    d.apply(&dg(id, "Club", &["ada"], &[])).await.unwrap();
    k.groups.lock().unwrap()[0]
        .members
        .push("stranger@idm.test".into());
    k.clear_log();
    d.apply(&dg(id, "Club", &["bo"], &[])).await.unwrap();
    let writes: Vec<_> = k
        .calls()
        .into_iter()
        .map(|(method, _)| method)
        .filter(|m| m != "GET")
        .collect();
    assert_eq!(writes, ["DELETE", "POST"], "no PUT of the whole list");
    assert_eq!(
        k.stored(&group_name(id)).unwrap().members,
        ["stranger@idm.test", "bo@idm.test"]
    );
}

#[tokio::test]
async fn a_group_read_back_with_a_foreign_member_is_quiet_and_never_writes_it() {
    let k = FakeKanidm::new();
    let d = k.directory();
    let id = ObjectId::new();
    d.apply(&dg(id, "Club", &["ada"], &[])).await.unwrap();
    k.groups.lock().unwrap()[0]
        .members
        .push("stranger@idm.test".into());
    let held = d.read(id).await.unwrap().unwrap();
    k.clear_log();
    let report = d.apply_report(&held, false).await.unwrap();
    assert_eq!(
        (report.changes.len(), report.findings.len(), k.writes()),
        (0, 1, 0)
    );
}

#[test]
fn accounts_are_trimmed_and_lower_cased_and_found_that_way() {
    use fs_identity_kanidm::{PersonMap, StaticPersonMap};
    let m = StaticPersonMap::new()
        .with(person("ada"), "  Ada@IDM.test ")
        .unwrap();
    assert_eq!(
        m.account_of(&person("ada")).as_deref(),
        Some("ada@idm.test")
    );
    assert_eq!(m.person_of("ADA@idm.test"), Some(person("ada")));
    assert_eq!(m.person_of(" ada@idm.test"), Some(person("ada")));
}
