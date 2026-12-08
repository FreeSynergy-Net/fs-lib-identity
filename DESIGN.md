# fs-identity – Design

`fs-identity` is the identity wrapper of FreeSynergy (name provisional). This repo holds the Kanidm adapter
(`crates/fs-identity-kanidm`). Kanidm is a mirror target, never the point of truth for groups (ADR 0047): fs-groups decides,
this crate brings Kanidm to that state. Without Kanidm, programs run alone (ADR 0024). Kanidm's vocabulary
(`member`, `description`, SPN, class) stays inside this crate; above it, only `fs_groups_core::GroupDirectory`.

## State

Version 0.1.0.

| Area | State |
|---|---|
| `KanidmDirectory`: `GroupDirectory` over REST v1 (`apply` idempotent and reading first, `remove`, `read`, `list`) | done |
| Upstream `kanidm_client` 1.12.2 behind `GroupApi` / `UpstreamGroups` (no own client) | done, not yet run live |
| Key: group id <-> group name `fsg-<uuid>` (see below) | done |
| `GroupApi` so tests need no server; a Kanidm stand-in in `tests/common` | done |
| Person map (`PersonMap`, `StaticPersonMap`, `LinkedPersonMap`) built by the caller, one person to one account | done |
| Capabilities report: `directory.apply`, `directory.read`; `invite.create` and `right.grant` unsupported with reasons | done |
| Run against a real Kanidm 1.12.0 (podman, throwaway container, own CA) | **done once**, see "Verified" |
| SCIM, PAM, RADIUS, sign-in / credential flows, OAuth2 clients | **not built** |
| Tests | 42 offline + 1 live (`#[ignore]`) |

## Routes used (v1.12.x, by `kanidm_client`)

| Purpose | Route |
|---|---|
| create | `POST /v1/group` body `{"attrs": {"name": [..]}}` (`idm_group_create`), then the two `PUT`s below |
| read | `GET /v1/group/{id}`: 200 with `null` when absent; `{id}` may be name, SPN or UUID |
| read account | `GET /v1/person/{uuid}` (`idm_person_account_get`): the current SPN, once per account and run |
| list ours | `GET /v1/group/_search/fsg-`: names containing the text; we keep only names that start with it and hold a UUID |
| delete | `DELETE /v1/group/{id}`: 404 when absent (treated as done) |
| replace / append / remove | `PUT` / `POST` / `DELETE` on `/v1/group/{id}/_attr/{attr}`, body `["v", ...]` (`idm_group_set_description`, `idm_group_set_members`, `idm_group_add_members`, `idm_group_remove_members`) |

`apply` writes `description` and the members of a **new** group with `PUT`. Members of an existing group are written as changes only:
`DELETE` for our values no longer wanted, then `POST` for the missing ones, so a member someone else removed between our read and our
write is not written back, and a member nobody mapped is in no request. A new group takes three writes, a member change up to two; if
one fails the group holds less than wanted, never more, and the next `apply` completes it.

## The key (id mapping)

Kanidm stores no foreign id on a group and has no custom attributes (research note, section 3). The group **name**
is derived from our id: `fsg-<hyphenated UUIDv7>` (40 characters; Kanidm allows `^[a-z][a-z0-9-_.]{0,63}$`).
Why the name: it is unique, addressable (`GET /v1/group/{name}` accepts it), never changed by us, and visible to admins.
Not the Kanidm UUID: Kanidm assigns it, so we would need our own table, which breaks when Kanidm is restored or recreated.
Not the `description`: free text that people edit, not unique. Not a name from the display name: changes on rename, collides.
The display name goes to `description`. The prefix lets `list` find our groups with one search and keeps hand-made groups out of reach.
Nested groups are sent as members by that name (Kanidm resolves names, SPNs and UUIDs the same way; an unknown value silently becomes a
non-existent reference, so the nested group must exist first: fs-groups applies children before parents).

## Structure and pattern map (ADR 0043)

| Module | Pattern | Why |
|---|---|---|
| `directory.rs` | Adapter (+ Strategy) | Kanidm behind `GroupDirectory` |
| `api.rs` | Adapter (target interface) | `GroupApi`; tests plug in a stand-in |
| `upstream/*` | Adapter | `kanidm_client` behind `GroupApi`; HTTPS only, private CA as root certificate, errors translated |
| `token.rs` | Newtype | token that `Debug` hides |
| `convert.rs` | Adapter | `DirectoryGroup` <-> Kanidm attributes, the only place of the attribute names |
| `naming.rs` | Adapter (pure) | id <-> name |
| `people.rs` | Strategy | the caller knows which person has which account |
| `linked.rs` | Strategy | links by account UUID, SPN resolved per run |

## Decisions (the owner may change them)

* **People are mapped by the caller** (`PersonMap`). One person has at most one account and one account at most one person; a second one
  is refused. The caller normally has account links (person, Kanidm UUID) and builds a `LinkedPersonMap` for every run: it reads each
  account once for its current SPN (Kanidm answers members as SPNs) and writes members by UUID, so a rename cannot move rights to
  someone else. Only person accounts resolve. Nothing is ever matched by name or mail. `StaticPersonMap` takes SPNs.
* **A person without an account** is left out and listed in `Report::unmapped`; the rest of the group is written.
* **A member Kanidm has that nobody mapped** (no person or role for the account) is read as `kanidm:<value>`. `apply` does **not** remove it
  (this replaces the earlier rule "the next `apply` removes it"; ADR 0035 addendum, ADR 0082 "report instead of overwrite"). The comparison
  ignores such members, and a write never names them (changes only); a `kanidm:` string in a wanted group is not written either. They are
  returned as `Finding { group, account, reason: NotMapped }` in the `Report` of `KanidmDirectory::apply_report(group, dry_run)`, sorted by
  group and account, and printed by the example. `dry_run` writes nothing and shows the changes and findings that would result. The trait
  method `GroupDirectory::apply` (fixed by fs-groups) returns `()`, so it reports nothing; use `apply_report` when findings matter.
* **Roles are not mirrored.** `DirectoryGroup` has no role; a person is a plain member. The research note's idea of one Kanidm group per
  `(group, role)` would need the contract to say so.
* **Delete goes to Kanidm's recycle bin first.** Creating the same name again afterwards worked against 1.12.0 (live test).
* `capabilities()` lists `invite.create` and `right.grant` as unsupported, with the issue numbers, so a UI can say where each lives.
* The token is passed in by the caller, never read from the environment or a file, never logged: `UpstreamGroups` hands it to
  `kanidm_client::set_token`; the header is marked sensitive by reqwest; `Debug` of `Token` and `UpstreamGroups` hide it. We never call the
  config-file readers or the token cache of `kanidm_client`.
* Plain `http://` is refused. Certificate checks are never turned off; a private CA is a PEM file (`ca_path`).
* Pin: `=1.12.2`, the exact version of the server we ship (fs-kanidm still ships 1.12.0 and has to be raised); client and server are
  always the same patch and are raised together, each raise its own run (workflow `wrapper-einbindung`).

## Limits of `kanidm_client` 1.12.2 we live with (not changed by us)

* Its client type derives `Debug` **including the token**. It stays private inside `UpstreamGroups` and is never printed.
* Debug builds of it end the process when the server version is not exactly 1.12.2. We never reach that: with debug assertions
  `UpstreamGroups::new` asks `GET /status` first (no token) and returns `Error::Setup` on another or missing `x-kanidm-version`, then
  lets upstream do its one-time check on the same route. Release builds only warn. We never set `KANIDM_DEV_YOLO`. Not covered: a server
  changed between those two requests, and a host that turns debug assertions on for `kanidm_client` alone.
* No setting for the redirect policy or HTTPS-only. reqwest 0.13.5 drops `Authorization` when host, port or scheme change.

## Verified

* The live runs below were made with the former own client. `kanidm_client` has not been run against a server yet.
* Offline: tests against a stand-in written from reading the source (resolution of names / SPNs / UUIDs, SPNs in answers, 404 on delete,
  409 on a duplicate name, the end-to-end path `GroupRepo::sync_to` -> `KanidmDirectory`).
* Live, once, on 2026-11-06: `docker.io/kanidm/server:1.12.0` under podman, bound to 127.0.0.1, own throwaway CA, bootstrapped with
  `kanidmd recover-account idm_admin`, a service account in `idm_group_admins` with a read-write API token. The ignored test
  `tests/live.rs` (create, nested, read back, idempotent apply, hand edit of an own member healed, list, remove, re-create after delete) passed.
* Live again on 2026-11-16, locally only (podman, `docker.io/kanidm/server:1.12.0`, 127.0.0.1, throwaway CA, no real server): the same test
  with the new step "a directory that does not know the account reports it as a finding and leaves it a member" passed. Kanidm 1.12.1 not
  run (image not present locally).
  Not covered live: `sync_to` end to end, people lists with several accounts, large groups, token expiry.

## Open points

* The name of the repo and crate.
* Findings and unmapped persons are lost on the main path: `GroupDirectory::apply` of fs-groups-core returns nothing, so `sync_to` does
  not see them, and a group with a person without an account counts as updated at every run (nothing is written). The contract port
  `fs_group_directory::GroupDirectory` returns both and replaces this one.
* Handing control back when Kanidm gains a feature (ADR 0047): invitations (kanidm#4659), finer delegation (kanidm#4641), custom fields (kanidm#3493).
* A contract test in CI against a pinned container (research note 1.5, point 5) is not set up; the live test is run by hand.
* Sign-in and credential flows are not built.
* The live test has to be run again with `kanidm_client`, and has to show that `/status` carries `x-kanidm-version`.

## Crates

`fs-groups-core`, `fs-objects`, `fs-interfaces` (git tags v0.0.1), `kanidm_client` and `kanidm_proto` 1.12.2 (MPL-2.0), `url`,
`uuid`, `thiserror`, `async-trait`. Cost of the Kanidm crates: 265 -> 503 crates in the normal and build tree (among them `gix` as a build
dependency and an OpenTelemetry stack through `sketching`); all licences are on the allow list.
