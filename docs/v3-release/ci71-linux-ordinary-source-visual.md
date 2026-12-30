# CI71 Linux ordinary source visual evidence

Exact remote candidate `e73f8b3db68f5ff1adf3418ed3488e355bba44a52b6096b91db7e60cd6f7c61d`, native matrix run 52717949948 Linux job 163156213177 (ubuntu-24.04). Actual ordinary desktop result **13/16 groups passed**, three groups failed (81% rounded in native log), across four failure classes. Independently observed job log:

- objectQueryPageActualShellAndSelection(sha1) and (sha256): both narrow complete visibleInPage(run/open/back/copy), rows, nav, active page predicate failed.
- branchSelectionActualOccupiedDetailNoSwitch(sha256): fixture native `git worktree add -q <linked path> other` returned false.
- actualTreeConstructRowBlockersAndVerifiedReentry(sha1): GD-102 capture failed at 296x447 viewport.
- privateExtractActualTypeHandoffAndIndependentCopies(sha1): GD-105 capture failed at 306x500 viewport.

These are actual failing cases, not inferred from missing screenshots. Dedicated pinned FLOW01–14 source steps succeeded independently and do not turn ordinary source failure into success. Wave38 source corrections for these failure classes are not yet native-verified here; await CI72 actual results.

## Exact ordinary source artifact

Artifact 18228753184, 21,192,573 ZIP bytes, SHA-256 `d82b95d1ab1f306ac177f681e8f187e772142b558788cbea0f1b9ec5d0e99f03`, matches connector metadata. ZIP CRCs clean, no duplicate member names, exact declared PNG set. Manifest SHA-256 `9584b7f7181232b865a65b387551a1534800c06f479fcd604646502c6db0803b`, exact candidate, runner and run, source_test_status=failure, native_installed=false, release_eligible=false, visual_review=pending.

- 224 genuine source PNGs, all fully decoded and matching declared dimensions, byte SHA-256 and canonical immutable reference SHA/kind.
- 216 distinct RGBA+dimension pixel hashes; 131 distinct GD page IDs plus FLOW-08/FLOW-09/FLOW-10.
- Eight same-ID identical format pairs: FLOW-09 blocker, GD-014 same-count external config change, GD-015 identity cancel/reopen, GD-016 external alias risk and local alias cancel/reopen, GD-027 target-appeared conflict, GD-034 selected and no-applicable-attributes states. Zero cross-ID duplicate pixels.
- Compared with CI70 ordinary Linux (204 PNGs / 201 distinct pixel hashes / 130 GD), +20 PNGs / +15 distinct pixel hashes / +1 canonical GD-047; no lost canonical IDs. 104 GD IDs absent from this ordinary archive only, not the union of dedicated pinned source images or capability.
- Actual GD-095 wide persistent page capture SHA1 1600x900 SHA-256 `701641a50be2ee78da3be95ccbe3ed3a77d59b1d222e72d47c381473384898b3`. Actual legacy quick inspector dialog 900x550 SHA-256 `d7b4aa816566863450077abb7eb9edacabb56a470b3c3bc6d5a7c88f961620a6`. No actual narrow full-page capture. Wide reached state is not evidence of responsive test pass: both native narrow predicates failed.

Source-only constrained evidence; no installed, signed, formal visual fidelity or release approval. No raw original design/captures or ledger changes.
