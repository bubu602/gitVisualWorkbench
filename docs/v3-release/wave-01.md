# V3 wave 01 — first integrated development checkpoint

Scope: 12 page slices, not 12 accepted screens. This branch is a development checkpoint, not the release candidate. The official target remains all 235 screens, 705 exact cases and 15 flows.

| Screens | Real implementation slice | Outstanding |
|---|---|---|
|012, 217|Linux bounded initialization preflight and explicit trust, actual empty-workspace guidance, isolated fixture init|Native cross-platform, crash recovery, exclusive publication, true creation and first-commit flow|
|017, 234|Searchable local command center, structured routing to existing controls|Installed handbook verification, complete visual layout, native acceptance|
|062, 067, 070, 071|Fixed-history annotate, membership comparison, historical changes and directory last-change|Raw output, additional controls and exact design/acceptance|
|082, 096|Git reference grammar/collision check and immutable committed blob hash|Live content operation remains gated; exact visual/failure paths|
|125, 132|Real object-store space and private pack verification|Exact design and native acceptance|
|217–223, 231–235 foundation|Prepared expected-absent native reference transaction and durable first-commit receipt, independent isolated restore|Typed confirmation integration, recovery UI, production enablement and full flow|

Independent targeted integration runs reported green: GD062/067/070/071 real SHA-1 + SHA-256 protocol tests; GD082 real dual-format protocol check; GD125/132 real dual-format protocol pack/object checks; six first-commit Rust tests including durable lost-result verification, expected-absent race and index drift. These do not cover all precise acceptance IDs. The combined exact source tree, complete Rust/Qt regression, native package verification and design evidence are still pending. No live write permission is added or formal acceptance credited. Individual implementation notes at the paths referenced by the ledger document limits.

Baseline ledger was 58 partial, 10 fixture-only, 167 unimplemented. This checkpoint indexes 66 partial, 10 fixture-only, 159 unimplemented; 0 verified. None of the 705 cases or 15 flows are marked release-verified. Do not treat the partial count as a release percentage.
