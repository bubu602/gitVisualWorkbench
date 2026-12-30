# CI70 actual source-only native Qt FLOW12 and FLOW13

Exact candidate `3b869deb161d91753b313f7907cd79013078d3109b429f707beddc0ab60bb010`, run 52715855605, Linux job 163149170830 (ubuntu-24.04, Qt 6.8.3). Both dedicated lanes completed successfully. This is source evidence only, not installed/production-package acceptance, and not a formal visual-fidelity review. Both manifests bind:

- Normal isolated build-pinned source-test core SHA-256 `bbea1daa0a67f471272dc2530f78a29584b58365a63841c4a6b6041065f4825d`.
- Actual desktop test harness SHA-256 `05554f45e89f24c607eb75f836440deb8698eeac7242012a0ce263db9a1dd09e`.
- Native Git fixture pin `08ca4d2ee4d8915e86f1faaa52603752507c57af1d16d451dec9992bc9b6d801`; hook interpreter not required in these two read-only lanes.
- source_only=true, installed_acceptance=false, production_package=false, test_status=passed, exit_code=0; visual manifest native_installed=false, release_eligible=false, source_test_status=success, visual_review=pending.

## FLOW12

Artifact 18228385356, 1,550,617 bytes, exact ZIP SHA-256 `c6836a040661662dd71c11eb7ca28f2e7a4154936511c3fbfc29b8847793f3f5`; ZIP CRC clean. Mandatory real Qt rows advancedLogRealNativeSessionsAndPathBoundary(sha1) PASS 1201ms and (sha256) PASS 1199ms. Both logs exit=0, 3 passed including init/cleanup, zero failures/skips/blacklisted. Log SHA `1998c36a9f1952a9627b45e3ab828bbdfe8c6a09fd549b5064c1e6e293602a6b`; manifest SHA `cbad92127758c74707983e59cdc1eb3ee5bae5f898e3c48dd37dfbbe9bcd0dc2`; source visual manifest SHA `2db24c438d936b258694a4043794517d919a27769b3eca5a85486a1cd18fa0d2`.

All 14 expected PNGs exist, across four canonical page IDs: GD-002 (2), GD-231 (2), GD-234 (2), GD-235 (8). Each expected semantic variant has both SHA formats. Image full decode and dimension/hash/reference checks passed. Actual rendered dimensions span 960x600 to 1600x900. 12 unique RGBA+dimension pixel hashes: SHA1/SHA256 GD-002 refreshed workspace and GD-234 fixed atomic path/limit pairs are visually identical within their own IDs; no other duplicate.

Actual bounded fixed native log with spaced path as one argument, exact command-copy without execution, first three-row result, first selection retained with two sessions, second isolated empty session, unsupported option refusal without native process, scoped redacted audit, fresh workspace after query. No arbitrary shell/command submission or unsupported write was executed.

## FLOW13

Artifact 18228450081, 928,437 bytes, exact ZIP SHA-256 `0d0cda286ff4f6e5a515f2ad52abdc6ace36e4f35e2ff0054de52295b6224c0a`; ZIP CRC clean. Mandatory real Qt rows pinnedFlow13ActualPrivateIndexChainAndStaleRef(sha1) PASS 1582ms and (sha256) PASS 1555ms; both log exit=0, 3 passed including init/cleanup, zero failures/skips/blacklisted. Log SHA `6874454fcffee2fff855e1fe96fcead73a556b5246fb581d3575d970886ee3a0`; manifest SHA `38dc683c412797b0d229ab4cfcdb16f15869ab0a61da2a26b95aa6944a698849`; source visual manifest SHA `9fcaead538042a4e6abf8c75f49f793f4e20cc3c29408b991922f5dbe7edf5e5`.

All 18 expected PNGs exist, 18 unique RGBA+dimension pixel hashes across six canonical page IDs: GD-095 (2), GD-096 (2), GD-100 (2), GD-101 (2), GD-103 (4), GD-113 (6). All variants both formats. Image full decode and dimensions (minimum width 632, maximum 900; minimum height 360, maximum 550), byte SHA and immutable canonical reference kind/hash passed.

Actual HEAD object/tree link via legacy quick object dialog, live raw selected file hash without object creation, private HEAD tree index, private staged tree, temporary synthetic commit bound to exact parent/tree and independent native no-write hash readback, unpublished target refusal and known target read-only ref review, stale old ref refusal following independently performed disposable fixture CAS. No application source object publication/ref mutation or generic source writer; legacy quick dialog capture does not establish full-page visual equivalence.

## Verification scope

Combined 4/4 actual mandatory rows pass, 32 genuine source PNGs, 30 distinct pixel hashes across 10 canonical GD page IDs. No hash duplicates across canonical IDs, including across archives. Archive membership is exact, every PNG matches declared SHA, dimensions and immutable reference SHA/kind, all referenced files present, no duplicate ZIP member names. This validates source-test captures and observed constrained behavior only. It neither approves release nor changes acceptance ledger, installed/platform certification, or independently assessed original 235-screen fidelity.
