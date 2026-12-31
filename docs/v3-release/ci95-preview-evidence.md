# CI95 technical preview evidence

This record reconciles the bounded source evidence in the formal-development ledger. It does not certify any complete formal screen, signed installer, or release.

- Tested product source: `b0bc9a5bf0f1fa48578c45512e57d1252177e9f33712560b2328491180522e46` (tree `3fd0f224d27e92b8c578507c56987558b573bc7ddc3922dd007482868f7b31da`).
- [CI95 exact workflow run](https://github.com/bubu602/gitVisualWorkbench/actions/runs/52911930999): success. The initial macOS installed-preview job was cancelled before executing; the same-run, same-candidate single-job retry succeeded. No product source changed.
- All five required source/native jobs passed. Targeted fixture gates: 160/160 actual passed, 177 scoped observations and 30 explicit Unknown observations; separate FLOW06: 10/10 actual passed and 32 Unknown. An Unknown is not a verified result.
- Ordinary desktop regression: Linux 16/16, macOS 28/28, Windows 28/28; zero wrapper timeouts. Exact source-capture archives independently checked: Linux 494, macOS 435, Windows 426 PNGs with bound sidecars. Capture content is source evidence, not screen-level formal acceptance.
- The actual source-captured GD057, GD091 and GD095 wide/narrow workbench pairs were independently verified on all three platforms. The exact native GD099/GD105 tests passed. Prior and new targeted evidence plus narrowly bounded FLOW06 evidence justify only the case-level partial ledger reconciliation.
- Independent installed-preview evidence: exact unsigned package, native install/uninstall, unchanged generated repository, 20,000 commits and actual recorded partial observations on all three platforms. Each report has `release_eligible=false`.

| Platform | Unsigned package SHA-256 | Installed evidence artifact ID | Installed evidence ZIP SHA-256 |
| --- | --- | --- | --- |
| Linux DEB | `1bea983ec58b8c64ddf04043d207a5ca7cd28cd4302511dca76049ee231afe4c` | 18309439986 | `adfde9e6fb8692c943251ca76fcede92b64b90492732daafb9d39aaa58f17046` |
| macOS DMG | `079368a7f64cc232f4116abe129d83b0a8f0fe1590b3ee6d51ca4d6d6ac60f10` | 18312340952 | `00236d1621c2527183b9830d3b1f054e99a3977b5efaaf16fbbbfe7396d62314` |
| Windows EXE | `9414d8806005a24d749e40eb6b25db0e95b1aaf116441055313f2b7eae615a05` | 18311225359 | `859d1fec646d86bce39858d21f1d85eb7c8f826afc4a101130d606764671b6fc` |

All three installed evidence archives were independently checked against exact run, source candidate, package/harness identity, member digests and the retained installation and repository observations. Windows and macOS each have six partial observations; Linux has eight. No signing, notarization, general deployment, or formal release eligibility is implied.

Ledger: 539/705 acceptance cases are partially implemented, 152 unimplemented, 14 fixture-only. All 235 screens and 15 flows remain partial; zero formal screens accepted. The 21 bounded case reconciliations do not grant credit to unverified source-only work or the held acquisition/authority cases. No original private design or acceptance specification is reproduced here.

The ledger and this record are documentation-only changes after the tested product source. They do not change the product or test gates; they are not claimed as a separately executed native build.
