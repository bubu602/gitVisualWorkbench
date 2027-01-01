# CI111 technical preview evidence

This record is bounded source and hosted installed-preview evidence for the formal-development sprint, not complete formal screen or signed release acceptance.

- Tested source: `6335a9630061a8ab2054fa1cf89643981427c09aafed19af940d0e4e4a7581ff` (tree `883abe6fc8a9400e37b982ed372ca681d0f9a4ec5714cf9b2091b1acb14d718a`).
- [CI111 exact event](https://github.com/bubu602/gitVisualWorkbench/actions/runs/53182879054): success on the same immutable event after a Windows-only retry. All nine required jobs passed; linux-fast intentionally skipped. The Linux, macOS and three pinned source jobs are reused successes from attempt 1, not reexecuted or credited twice. The first Windows job was cancelled near the 75-minute overall ceiling after 26/46 CTest results passed, without a recorded test assertion failure. Attempt 2 Windows job 164719287663 completed 46/46 CTest, 2,135.06 seconds total, with a maximum shard of 103.83 seconds. The whole host job completed in approximately 69m33s. No test timeout or acceptance guard was relaxed.
- Ordinary native desktop CTest: Linux 34/34, macOS 46/46, Windows 46/46; 126/126 groups passed across the exact event. Successful ordinary CTest suppresses child stdout; no unsupported individual literal row claim is made.
- Separately pinned source jobs: 104/104 named actual rows, 74 verified scopes, zero Unknown. Separately audited Linux targeted source gates: 111/111 named actual rows, 183 PNGs, 127 verified scopes and 56 explicit Unknown. FLOW01–15 independently recorded 46/46 actual selected rows, 262 PNGs, four verified scopes and 258 Unknown. These are distinct evidence sets, not a sum of formal screen acceptance; Unknown remains uncredited.
- Ordinary source capture archives: Linux 508 PNGs (198 verified scopes, 310 Unknown), macOS 449 (182 verified scopes, 267 Unknown), Windows attempt 2 440 (182 verified scopes, 258 Unknown). Artifact ZIP, manifest, PNG and scope-sidecar identities independently checked. These are source-build captures with visual review pending, not installed screen acceptance.

## Hosted installed technical previews

The attempt-2 installed jobs 164745948113 (Linux), 164745947970 (macOS), and 164745947967 (Windows) each completed successfully on the same event and independently matched the exact original unsigned package and report. The supplied harness executed native installation, two 20,000-commit SHA-1 index/history/staged-preview runs, 5,000 visible model rows and 25 history page offsets per run, four repository-snapshot rounds with the generated source preserved, and uninstall verification. Windows additionally reports uninstall exit 0 and no remaining installation entries. The macOS harness removes the private copied app after a verified read-only DMG mount; no standalone system uninstall exit claim is made. The Linux job actually unpacked, installed and removed its DEB using apt/dpkg.

| Platform | Unsigned package artifact ID | Inner package SHA-256 | Installed evidence artifact ID | Evidence ZIP SHA-256 |
| --- | --- | --- | --- | --- |
| Linux DEB | 18421368052 | `859f87d60083ede5bfc11ad20d5cc8d0641a84f56e7080de80cfd90287f85af9` | 18425178911 | `0b3354b7d8d8ef0496a599320c60bd6f16bd5f40cb9df5f4d6b5fa5fa83f6d1e` |
| macOS DMG | 18420274656 | `b8272df15e032302fd6154b020f1855b8e82bb0549a733c37e3b34f0e232a7ac` | 18426285702 | `9a033ac87c9e3be4821c48c0275afff8e50d727b0b1b1f563b5f0b946978fb00` |
| Windows EXE | 18425507916 | `e78f56abf17ef640130f414f3f18702b98e81385d1fefe0869eeb1e6160c28fd` | 18425981480 | `558564e294f4e7911239b62b9b357986d645372b0b23452b95cf4e7bfb53fae8` |

| Platform | First/repeat app elapsed (ms) | First/repeat wall (ms) | Partial observations / true assertions / PNGs |
| --- | --- | --- | --- |
| Linux | 5332 / 5266 | 6123 / 6158 | 8 / 55 / 10 |
| macOS | 12115 / 12088 | 15094 / 13422 | 6 / 42 / 8 |
| Windows | 13062 / 11815 | 17453 / 12953 | 6 / 42 / 8 |

All three reports state `release_eligible=false`. None establishes physical deployment, installed SHA-256 coverage, signed/notarized packaging, whole-screen visual acceptance, general writer authority, or formal release. Supplemental Windows native disposable primitives passed eight observations; the NT same-directory vault primitive passed its narrow checks, but the Win32 root-relative comparison and runtime alias exclusion diagnostic remain negative (the latter is explicitly non-gating). The macOS system-Git diagnostic remains a separate limited comparison, not a writer proof. No new authority follows from these results.

## Case ledger reconciliation

The exact six independently reviewed case rows GD038-B, GD041-C, GD060-C, GD153-C, GD189-A and GD234-C now satisfy their bounded **partial-source** evidence condition. GD041 is a private ordered preview retained when leaving and returning to History in the same running window, with explicit reopening of the same receipt; it does not establish actual live cherry-pick, persistence after restart or installed execution. The separate ledger-only reconciliation changes six previously unimplemented case rows from 567 partial / 124 unimplemented / 14 fixture-only to 573 partial / 118 unimplemented / 14 fixture-only. All 235 pages and 15 cross-page flows remain partial; zero formal screens are accepted. This is not six completed screens.

The documentation and separate ledger reconciliation are metadata descendants of the tested source, not separately executed native builds. Product source and gates remain unchanged.
