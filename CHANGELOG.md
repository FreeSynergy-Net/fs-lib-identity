# Changelog

## Unreleased

* Added: `LinkedPersonMap::resolve(links, accounts)` for account links by Kanidm UUID, and the trait `AccountApi` (implemented by
  `UpstreamGroups`).
* Changed (breaking): `StaticPersonMap::with` returns a `Result` and refuses a second person or account (`Error::AlreadyLinked`).
* Changed (breaking): a person without an account no longer fails the group; they are left out and listed in `Report::unmapped`.
  `Error::UnmappedPeople` is gone.
* Fixed: members of an existing group are written as changes only (remove, then add), no longer as a replacement of the whole list; a
  member removed in Kanidm between read and write is not re-added.
* Changed: `StaticPersonMap` trims and lower-cases accounts; a `kanidm:` string in a wanted group is ignored instead of failing it.
* Changed (breaking): Kanidm's own `kanidm_client` 1.12.2 (MPL-2.0, unchanged, from crates.io) replaces our REST client and HTTP seam.
  `KanidmClient`, `Entry`, `HttpSeam`, `ReqwestSeam`, `Request`, `Response` and `Method` are gone; new: the trait `GroupApi` and its
  adapter `UpstreamGroups::new(url, token, ca_path)` (async; the private CA is a PEM file path, no longer bytes).
  `KanidmDirectory::new` takes a `GroupApi`.
* Changed: a new group is written in three requests (create, description, members); a failure leaves less than wanted, never more.
* Changed: `rust-version` 1.99 (needed by `kanidm_client`). The server URL must be the root of an `https://` server.
* Fixed: in a build with debug assertions `UpstreamGroups::new` returns an error when the server's version is not the client's, instead
  of `kanidm_client` ending the host process at the first call. It therefore needs the server to be reachable there.
* Changed: `kanidm_client` and `kanidm_proto` are pinned to exactly `=1.12.2`.
* Security: `url` 2.5.9 (RUSTSEC-2026-0592).
* Changed: `apply` no longer removes Kanidm members that nobody mapped (`kanidm:<value>`). It reports them and leaves them in place;
  the comparison ignores them and no write names them (ADR 0035 addendum, ADR 0082).
* Added: `KanidmDirectory::apply_report(group, dry_run)` returning a `Report` (`changes`, sorted `findings`); types `Report`, `Finding`,
  `Reason`, `Change`. `GroupDirectory::apply` keeps its signature and calls it.
* Added: `convert::foreign_accounts` (internal) and tests in `tests/unmapped.rs`.
