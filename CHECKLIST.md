# Open work – fs-lib-identity

Open items for this repo. Done = tick the line in the same commit that does the work.

- [ ] 21.12. Child accounts: the caregiver decides the device and access, the child keeps an emergency exit · Children are not treated as rational deciders. The person who provides the device or the access decides; a child may not choose the emergency circle or end the caregiver link itself. The one exception no caregiver can block is the child's own emergency channel to police or help. No child-side self-determination mechanism (requests, deadline automation, child consent) is built.
- [ ] 21.12. Directory adapter writes deltas, not full lists · apply reads, then sends only our add and remove difference; fixes a re-add race after a member is removed in Kanidm
- [ ] 21.12. Implement the contract directory port in the Kanidm adapter · replace the old groups-core port with the contract GroupDirectory; semantics: unmapped people left out and returned, foreign members never removed, typed errors; after the 0.6.0 tag
- [ ] 21.12. Kanidm adapter behind one identity interface · The Kanidm wrapper goes over its REST API or client; we define the behaviour and take on what Kanidm cannot do, handing control back when it can; PAM and RADIUS are possibilities
- [ ] 21.12. Kanidm adapter KA-0 and KA-1 pushed (branch ka-0-1), not landed; breaking change StaticPersonMap::with returns Result; review before landing; live check of LinkedPersonMap in KA-7 · open
- [ ] 21.12. Kanidm adapter packages KA-2, KA-6, KA-7 and KA-8 not yet scheduled · Line names KA-0 to KA-8 but only KA-0, KA-1 and KA-3 to KA-5 have a schedule; the rest need a schedule
- [ ] 21.12. Kanidm adapter steps KA-2 onward after 0.6.0 · open
- [ ] 21.12. Live check of the Kanidm adapter · the design note says done but only run against the old 1.12.0 client; live run open
- [ ] 21.12. Person to Kanidm account link, one to one, keyed by account UUID · person map refuses a second person for an account and a second account for a person; SPN resolved once per run; unknown SPN is foreign
- [ ] 21.12. Program named fs-tasks slips past the installed check · the settings name-stripping removes fs-; identity::of must run ProgramName::parse first (before tag 0.0.16)
- [ ] 21.12. Rename the Kanidm adapter crate · from fs-identity-kanidm to fs-lib-identity-kanidm, only when the naming wave allows
- [ ] 21.12. SCIM client direction parked until Kanidm declares SCIM stable · card kept open, the provider direction belongs to the access module
- [ ] 21.12. Full security review of the Kanidm mirror bundle before switching it on · review KA-0 to KA-7 and the group mirror package; the mirror stays off until then
- [ ] 21.12. Check whether Kanidm accepts a group cycle (ID-0) · and finish the ID-1 follow-up (started)
- [ ] 21.12. Widen the identity tests · they run on Unix only and cover only the window place, not settings, the run mark or the name handed to services
- [ ] 21.12. Kanidm adapter packages KA-0 to KA-5 · one adapter library and one service; KA-0 and KA-1 start now, KA-3 to KA-5 wait for the 0.6.0 tag (started)
- [ ] 21.12. Rename the identity crate to a library, stage 2 · the program-style name holds code; proposed name fs-lib-kanidm (decision needed)
