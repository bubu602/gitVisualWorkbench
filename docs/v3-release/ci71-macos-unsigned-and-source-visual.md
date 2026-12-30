# CI71 macOS unsigned candidate and actual ordinary source visual evidence

Exact remote candidate `e73f8b3db68f5ff1adf3418ed3488e355bba44a52b6096b91db7e60cd6f7c61d`. Separate build and source-test evidence below. Neither constitutes installed or signed acceptance, formal-case approval or release eligibility.

## Unsigned candidate, actual build success

Run 52717963690, macOS job 163156257646, completed successfully. Artifact 18229046037 `GitDock-unsigned-macos-external-pilot-input`, 29,912,025 ZIP bytes, SHA-256 `c9449a42def7a187c66950baf5fd8a745c2dee07ec57f1fb265652d71c58a9fc`. Separate outcome 18228771790, 3,284 ZIP bytes, SHA-256 `29bf82837862a47f6aeca5dea7e456a6a0bed03cb981351757f8c876577cbc6b`. Both ZIP SHA values match connector metadata and all member CRCs pass. BUILD-ARTIFACT.json is byte-identical in both archives, SHA-256 `ade667dc25cc689a8c066953fff6cc5e885ce4e8bf4f3f7a62d96389e8d8d5fe`.

Actual `GitDock-0.1.0-candidate-unsigned-Darwin-arm64.dmg`: 29,999,683 bytes, SHA-256 `223710f243c6f563009b4c4c2d5549c1b372b6ce47f0cddd9333ba18ca29cbe3`, equal to BUILD manifest. Independent UDIF trailer readback: koly signature, version 4, header size 512, single segment; data fork offset 0 length 29,986,092; bounded plist at offset 29,986,092 length 13,079 decodes as resource-fork (blkx/plst). Declared data CRC32 0x064a40ca equals independently computed data fork CRC32. Bundle manifest SHA-256 recorded by build `f404d233191fb84a64b9510862adbe89266a2790fb5c7711b2711d3d5fc8f4df`; this review did not mount the DMG or independently enumerate the bundle.

All six source-checkout phase records verify exact expected/observed candidate and SHA256 object format, zero tracked changes, ignored paths, unknown extras; only known generated aqtinstall.log at after-provisioning and original-preserved phases. Four other phases clean. Native build provenance Darwin arm64, version 0.1.0, compiled Git pin empty (not isolated pinned source-test writer permission), formal_release_approved_at_packaging=false, requires_independent_native_signature_and_v3_acceptance=true. Actual build outcome success, signature_verified=false, formal_release_approved=false, release_eligible=false; loader_ad_hoc_integrity_only=true. No installation, signature or independent bundle acceptance claimed.

## Actual ordinary desktop source-test screenshots, group failure

Native matrix run 52717949948 macOS job 163156213860: **12/16 desktop groups passed**, four failed; actual job log has the following failures (not inferred from missing screenshots):

- privateExtractActualTypeHandoffAndIndependentCopies(sha1): GD-105 capture rejected viewport 296x486.
- branchSelectionActualOccupiedDetailNoSwitch(sha256): actual fixture `git worktree add -q <selected linked path> other` returned failure; no claim that the second-format branch selection passed.
- objectQueryPageActualShellAndSelection(sha1) and (sha256): both actual narrow-page predicates for complete visible run/open/back/copy controls, rows, navigation and active page selection failed.
- actualTreeConstructRowBlockersAndVerifiedReentry(sha1): GD-102 capture rejected viewport 296x433.

Source visual artifact 18227413722, 16,874,421 ZIP bytes, SHA-256 `ae464c10f3de010c33a2c518e87128e28ae7022d96f0eaacc46571e3dc9851e6`, exact connector hash; archive CRC clean, no duplicate members, exact declared PNG set. Visual manifest SHA-256 `0fb3e85b01d15861dd4a6eda4b3f9086d45576cf38e7d4bbfe1a39e0e0bade64`, exact candidate/run/macOS-15; source_test_status=failure, native_installed=false, release_eligible=false, visual_review=pending.

All 192 actual PNGs fully decoded and match declared dimensions, SHA-256 and immutable canonical reference SHA/kind. 185 distinct RGBA+dimension pixel hashes, 117 distinct GD page IDs plus FLOW-08/FLOW-10. Seven identical same-ID pairs across format variants: GD-014 same-count config recheck, GD-015 identity cancel/reopen, GD-016 external alias risk and local alias cancel/reopen, GD-027 target-appeared conflict, GD-034 selected states and empty state. No identical pixels across different canonical IDs. Compared with earlier CI67 ordinary macOS (106 distinct GD, 142 valid PNGs), added GD-015/016/017/027/034/035/047/085/099/103/104, none lost. These counts concern ordinary source archive only.

Actual GD-095 SHA1 wide persistent page capture exists (1600x900, SHA-256 `20dcd2611d396792e4d431a4781401e895a14747827cb7ae0d76c4ee6c89546f`); also the actual legacy quick inspector dialog (900x550, SHA-256 `394a80788cfe224fb6d77f262eeca3d473f095f94251a441748c2d1148519949`). There is no actual narrow full-page capture. The wide image records a reached state, not proof of successful complete test or responsive fidelity, since both narrow assertions failed. No raw private reference images are included here. No acceptance ledger modified.
