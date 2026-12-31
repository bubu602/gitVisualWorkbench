# CI97 technical preview evidence

This record reconciles bounded case-level source evidence in the formal-development ledger. It is not complete formal screen, signed package, or release acceptance.

- Tested product source: `0a8a61b16be17f9f0cebda39a6c405c7b7c31359a6020d5945c7d27981125204` (tree `1709acf6f355662e6b530ee3e5c161cbb2d0763296f45c92eaf49d797ebcba94`).
- [CI97 exact workflow run](https://github.com/bubu602/gitVisualWorkbench/actions/runs/52931931088): success. The initial macOS installed-preview child was cancelled before execution; the same-run, same-candidate single-job retry succeeded using the exact original package. No product change was made during the retry.
- All five required source/native jobs passed. Targeted actual gates: 166/166 passed, with 183 scoped captures and 30 explicit Unknown captures. Separate FLOW06: 10/10 actual passed, 32 Unknown; FLOW12, FLOW14 and FLOW15 each passed two actual source rows, with 14, 16 and 24 Unknown captures respectively. Unknown is not acceptance.
- Ordinary desktop regression: Linux 16/16, macOS 28/28, Windows 28/28, zero wrapper timeouts. Actual GD167 fixed-heading workbench captures at 1600×900 and 1100×650 independently verified on all three platforms, together with GD039, GD057, GD091, GD095 and GD233. macOS workspace_flow_7 passed in 83.79 seconds under the unchanged 160-second inner watchdog; successful CTest output does not expose individual child rows, and SHA-1 actual scoped captures are separate from both-format test selection.
- Current source archives: Linux 500 captures, macOS 441, Windows 432. Archive CRC, PNG/sidecar/candidate identity and bounded capture scope independently checked. Actual GD099/GD105 native checks passed. Source evidence is not installed screen acceptance.
- Independent installed-preview evidence: exact unsigned package, native install and uninstall, unchanged generated repository and 20,000 commits, with actual partial observations on all three platforms. Each report states `release_eligible=false`.

| Platform | Unsigned package SHA-256 | Actual installed evidence artifact ID | Installed evidence ZIP SHA-256 |
| --- | --- | --- | --- |
| Linux DEB | `b2c6a70a45f6c40427a49f65dad5da11a59b94700390503b7db0a742158549e2` | 18318412401 | `178a379528bbfabf03d17be1b85d8f8b6a99b80bbe229b5fb9a1752ea47e26bb` |
| macOS DMG | `e85dd74463249e56c3cbeaf61720ad318b14b8aa606ac041bda2539a7f81e365` | 18319098269 | `e3066cb93b1fd35ba9cc4b1e5d463566da3abaadbcaf741d8414ee7248a8aaa6` |
| Windows EXE | `17bacf45c3488619aa8134f7a30382c5fd2a7af3678487b9844e346a62a9a2d7` | 18317898817 | `1b1a9ed7dc69403b4de7e820f273c635e194ddb1c5e468cfddfce62a68aaa779` |

Independent reviewers validated original package and report candidate/run, member digests, harness identity and observed install, uninstall and repository invariants. Windows and macOS each report six partial observations; Linux eight. No signing, notarization, general deployment or formal release is implied.

Ledger reconciliation: three W81 bounded case rows and eleven previously existing actual native/UI source cases are now recorded as partial, based on the exact current dual-format named fixture evidence and original-case scope review. This adds fourteen partial cases to the last stable ledger, not fourteen completed screens or newly delivered features. GD199-B and unverified acquisition/authority cases remain held. The actual ledger now has 553/705 partial, 138 unimplemented and 14 fixture-only cases; all 235 pages and 15 flows remain partial, zero formal screens accepted.

This ledger and evidence record are documentation-only changes after the tested product source. Product and gate source remain unchanged; the documentation descendant is not claimed as a separately executed native build.
