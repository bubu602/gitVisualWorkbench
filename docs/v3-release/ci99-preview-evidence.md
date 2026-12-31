# CI99 technical preview evidence

This record reconciles two bounded case-level source observations in the formal-development ledger. It is not complete formal screen, signed package, or release acceptance.

- Tested product source: `74b3914613d2c86eb9693b07bc339082abfdc7f49eefcf635f92006c9f4814d7` (tree `4af213d6f00f46acf5625de325e4af8be9adbcdc237c7c99be53a9337fde2d2d`).
- [CI99 exact workflow run](https://github.com/bubu602/gitVisualWorkbench/actions/runs/52952751328): success, all eight required jobs passed on attempt 1; linux-fast was intentionally skipped. The prior CI98 Windows/macOS desktop runs failed strict heading visibility on GD194/GD198. CI99 changes only the shared passive workbench heading layout and strengthens the existing capture guard; no font, viewport, timeout or acceptance relaxation.
- Targeted actual gates: 172/172 passed, 189 scoped source captures and 30 explicit Unknown captures. Separate FLOW06: 10/10 actual passed, 32 Unknown; FLOW12, FLOW14 and FLOW15 each passed two actual source rows, with 14, 16 and 24 Unknown captures respectively. Unknown is not acceptance. Actual GD099/GD105 native regression checks passed.
- Ordinary desktop regression: Linux 16/16, macOS 28/28, Windows 28/28; all 72 groups passed, zero wrapper timeouts. For GD194/GD198, the actual 1600×900 and 1100×650 source captures are independently verified on each platform, alongside GD039, GD057, GD091, GD095, GD167 and GD233. macOS workspace_flow_12/13 passed in 89.97/78.14 seconds and Windows workspace_flow_11/12 in 48.99/66.73 seconds, under the unchanged 160-second wrapper. Passing CTest output suppresses per-row stdout; both object formats are bound by exact fixture discovery, partition and child exit, with SHA-1 scoped screenshots independently checked.
- Current ordinary source archives: Linux 504 PNGs, macOS 445, Windows 436. Raw archive CRC, exact PNG and sidecar digests, candidate/run binding and capture scope independently checked. These are source captures, not native installed screen acceptance.
- Independent actual installed technical previews: exact unsigned package, native installation and uninstall, unchanged generated repository, 20,000 commits, with partial observations on all three platforms. Each report states `release_eligible=false`.

| Platform | Unsigned package SHA-256 | Actual installed evidence artifact ID | Installed evidence ZIP SHA-256 |
| --- | --- | --- | --- |
| Linux DEB | `356bf7273358b7b4b9312fcfdb335ef48095281661d033341e36ce06cbff025f` | 18328590061 | `9e72a76b11fd04662bbdbe38c383468f2eec088ef1d9c9ab72b41f1a93d28526` |
| macOS DMG | `93d05ee9c206869f7548b78074b5b78754aa704a4d7691a89f52bb64de2785c4` | 18327909581 | `f6456b4528406a50c7b296d32bc42361e872811bee91a644da47b2b73a520307` |
| Windows EXE | `bb9cf83eb7cbd9abe7f71daaf01e208761ba991460fcc31b6e36dd385f7d9730` | 18326299458 | `47a5a08802b1bedad64f188b68568a72fb5a99d31dfca840897f6d0e18276a26` |

Independent review checked the original packages, report candidate/run/harness identity, archive members and observations, install, uninstall and preserved repository invariants. Windows and macOS each report six partial observations; Linux eight. No signing, notarization, general deployment or formal release is implied. Widget captures alone do not establish an unobscured full-size native-window presentation.

Ledger reconciliation: the condition for the two reviewed scoped case rows GD194-C and GD198-C is now met for **bounded partial** Linux source evidence. Both include an explicit passive catalogue diagnosis, isolated late-response retirement and a fresh selection-bound audit observation without invoking a real parent writer, helper, prompt session, business action or external transfer. The original GD051-C target-switch condition remains unimplemented; GD194/GD198 A/B remain held. This changes two case rows, not two completed screens. The ledger now records 555/705 partial, 136 unimplemented and 14 fixture-only cases; 235 pages and 15 flows remain partial, zero formal screens accepted.

This ledger and evidence record are documentation-only changes after the tested product source. Product and gate source remain unchanged; the documentation descendant is not claimed as a separately executed native build.
