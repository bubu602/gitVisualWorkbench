# CI117 technical preview evidence

This record distinguishes source-build evidence, unsigned package production and hosted installed-preview validation. It does not establish formal screen acceptance or signed release acceptance.

- Tested source: `c9a9bb2a435a2c5cd234de3a1444860f4e05bb8bd99e9b25244cc0fb43ca6e8f`, tree `8b8887cbac136e03c9f3408849c99c14b943351f9bf806301240e6efb4633723`.
- [CI117 exact event](https://github.com/bubu602/gitVisualWorkbench/actions/runs/53295150107): success after the Linux-only attempt 2 installed-preview retry. All 14 mandatory logical jobs succeeded on the same immutable event; linux-fast was intentionally skipped. The eleven source/build jobs and macOS and Windows installed jobs are retained actual successes from attempt 1, not separately reexecuted or credited twice. The attempt-1 Linux install job 165074923157 timed out at the 300-second apt dependency/package install boundary, before any application test; cleanup was blocked by the dpkg frontend lock, leaving install/uninstall/source preservation unverified. Its separate failed report artifact 18468107333 (825 bytes, SHA-256 `f10350a5e7760366a8a7f475ca8b3de3eea8af06bb2257938ec582c8c6703fa3`) contains no native runs or observations. The same-event retry downloaded the original attempt-1 package, not a new build; no timeout or acceptance guard was relaxed.
- Ordinary source desktop CTest: Linux job 165048165310 completed 62/62 (1,092.32 seconds, maximum ordinary shard 7 113.56s); macOS job 165048165364 completed 74/74 (1,756.48s, maximum ordinary shard 13 111.32s); Windows job 165048165423 completed 74/74 (2,442.26s, maximum shard 8 119.81s). All 210/210 groups passed across the exact event. macOS ordinary shard 11 passed 58.56s and Windows shard 10 passed 74.02s, recovering their previous CI116 outer watchdog failures at 160.26s and 160.13s respectively; the immutable ordinary selector is unchanged. Successful CTest suppresses child output; no unsupported individual literal `internalComponentActualNavigation` or successful Windows GD202 internal-field assertion is represented as printed output. The separate pinned Linux GD192 and GD202 gates establish only their own selected native rows. Dedicated ordinary GD202 Linux SHA-1/256 2.05/2.04s, macOS 3.36/3.93s and Windows 4.76/4.82s passed. The Windows GD202 CI116 failures occurred at 96.35/96.27s; current passing groups and unchanged dedicated gate establish recovery, not the sole historical root cause.
- Separately pinned Linux source jobs: 154/154 actual named rows, 74 verified scopes, zero Unknown across 51 independently audited current raw ZIPs. Independently audited nine older targeted source gates on Linux main: 111/111 actual selected rows, 183 PNGs, 127 verified scopes and 56 explicit Unknown. FLOW01–15: 46/46 named selected actual rows, 262 PNGs, four verified scopes (only FLOW03), 258 Unknown. FLOW15 independently passed two rows with 24 Unknown; these are distinct source evidence sets, not additive formal screen credit. Unknown remains uncredited.
- Ordinary source capture archives: Linux 508 PNGs (198 verified scopes, 310 Unknown), macOS 449 (182 verified scopes, 267 Unknown), Windows 440 (182 verified scopes, 258 Unknown). Exact ZIP, PNG payloads, manifest and scope sidecars independently checked. Source visual review remains pending, not installed or formal visual acceptance.

| Source pin job (attempt 1) | Job ID | Actual named rows | Exact scoped PNGs | Explicit Unknown |
| --- | ---: | ---: | ---: | ---: |
| W68–W78 | 165048165305 | 74 | 46 | 0 |
| GD013 | 165048165444 | 20 | 4 | 0 |
| W79–W82 | 165048165368 | 26 | 24 | 0 |
| W83 | 165048165347 | 6 | 0 | 0 |
| W84 | 165048165060 | 6 | 0 | 0 |
| W85 | 165048165421 | 6 | 0 | 0 |
| W86 | 165048165307 | 8 | 0 | 0 |
| W87 | 165048165332 | 8 | 0 | 0 |

Each selected pin job independently matches the current immutable event, actual run/attempt, exact artifact identity and named literal rows, with no failed/skipped terminal markers. Behavior-only artifacts have no screenshot credit. W88/W89 future source is outside this tested event.

| Platform source capture | Producer job | Source ZIP artifact ID | Outer ZIP SHA-256 |
| --- | ---: | ---: | --- |
| Linux | 165048165310 | 18466821127 | `b9be0e7ea76eef8162214960182a3f6f087a955bc4a616f94dc8f1fd9f8590c6` |
| macOS | 165048165364 | 18466677188 | `ad1b023808e5e8ce88988cb34d514c00a49d6375081fbe4c3c17a48cca55d5ab` |
| Windows | 165048165423 | 18468425362 | `71bf3ec8fe19409053e07625266f631ed79e8e5726ff9f974079572a164fc74a` |

## Native diagnostics (separate from source/installed acceptance)

Linux actual native disposable ref transaction diagnostic artifact 18464214136: eight observations passed across both SHA formats, no writer, trust, durable store, installed or production authority. macOS system Apple Git artifact 18464357598 is a comparative diagnostic with six of eight observations passed; same-tip switch prepare rejected both formats, no cause established. Modern Homebrew Git comparator artifact 18465107898 has `diagnostic_failed=true`, zero case results and no observed provider or native primitive, pre-case rejection on the non-gating path. The specific failure stage is unknown, and its continuation status is not a green diagnostic. Its source-only proposed failure-stage logging amendment is outside this event. Windows native reference diagnostic 18464591535 passed eight disposable dual-format observations. The NT same-directory vault route 18464840924 passed its seven narrowly scoped observations, but the independent Win32 root-relative comparator was denied (winerror 87). Supplemental non-gating runtime lease 18463863399 and alias matrix 18463808457 remained negative: the strict exclusion condition failed; accepted held DELETE-open cases and a late synthetic hard-link demonstrate that installed links were not all frozen. No production authority, installed writer or trust follows; diagnostic continuation is not diagnostic success.

## Unsigned package production and hosted installed technical previews

These package ZIPs contain the original unsigned architecture-specific installers, checksums, provenance and pinned harness. The downstream native hosted installed previews independently bound the same event and exact original attempt-1 package/harness identity. Package production and installed jobs are distinct.

| Platform | Package producer job / attempt | Package ZIP artifact | Outer ZIP SHA-256 | Inner installer SHA-256 |
| --- | --- | ---: | --- | --- |
| Linux DEB | 165048165310 / 1 | 18466252559 | `d7af33900d503aaf3fbdbafe8f0ca1797ea8fd6949d8c009b9538c7a5cfd41de` | `c2a0583801accdde55f8641afe97e8e6b609ce5e0ad49448ded3907ba159dd8b` |
| macOS DMG | 165048165364 / 1 | 18466169907 | `995735de3afb2038fccad18c1e1d37655951f1ebdde0203122d3dc1576f5b0b7` | `ec2b4ad8ba0ce6e30ac16cc67c1d714a9d62d96cb0454f3a18caeb3a6d753b6f` |
| Windows EXE | 165048165423 / 1 | 18468406405 | `07f52dee4913300ecb4cbd34b5df747720188c374f805a2c56693c03495349c2` | `f6c30b5c76b53617819c715d8c14c5db89bc9ec047b68d444a967e02d2e1f078` |

Exact original package outer bytes (Linux 43,887,777; macOS 31,340,256; Windows 27,126,401) independently verified, and inner package, SHA256SUMS, provenance and harness digest matched. All producer artifacts bind run 53295150107 and immutable candidate; Linux/macOS harness SHA-256 `cba8b9b8d9bd82727c01512959864571fcc37750fb947042c86c7ac1e3511cc5`, Windows raw CRLF harness SHA-256 `d81a72ab7e27a6b9a8f508967a646df17ead88442ce2f2e732a5b6495c875027` (same immutable source after CRLF normalization). No signing/notarization claim.

| Platform | Installed job / attempt | Installed evidence artifact ID | Evidence ZIP SHA-256 | First/repeat app ms | First/repeat wall ms | Partial rows/true assertions/PNGs | Native install/uninstall/source preservation |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Linux | 165077625907 / 2 | 18468641755 | `30dce385fe68c4a12bb145c72ead1f745dc34a7e9f587bbfa2cc130311a5dc79` | 4771 / 4773 | 5700 / 7305 | 8 / 55 / 10 | apt/dpkg install/remove verified; source preserved |
| macOS | 165074923198 / 1 | 18467819024 | `04d93b29f8d0352f708e0a4429e752214598a660063ee4d7d57faba69c9fd359` | 10716 / 9201 | 12911 / 10294 | 6 / 42 / 8 | read-only DMG mount/private app copy/removal; source preserved |
| Windows | 165074923139 / 1 | 18468495706 | `4854fcb4e4889c7ec984162e789da80fbc7c89a44dc7ff251c7abee22987afcd` | 13435 / 14258 | 18266 / 16922 | 6 / 42 / 8 | NSIS native install/uninstall exit0, zero remaining entries; source preserved |

All three actual hosted reports independently matched original package provenance, raw ZIP/member CRC and actual printed host report; each ran first/repeat against a generated 20,000-commit SHA-1 fixture, observed 5,000 model rows and 25 history-page offsets per run, preserved all four repository-snapshot rounds, and verified native installation and removal. Linux used X11/xcb, actual apt/dpkg native install and removal; macOS used cocoa, hdiutil read-only mount and copied app removal (not standalone system uninstall exit proof); Windows used native NSIS with uninstall launcher exit 0 and zero remaining entries. All partial manifests/probe summaries state `release_eligible=false`; partial observation assertion entries (including repeated GD017 slice assertions) are not independent additional case credit, and supplemental GD002 captures have no own acceptance ID. No physical deployment, installed SHA-256 coverage, signed/notarized packages, full-screen visual verification, general writer authority, or formal release follows. These samples are not a full performance/UI benchmark.

## Case ledger reconciliation

The following 22 previously unimplemented distinct case rows have independently reviewed **bounded partial-source** evidence for this exact event and an independently verified separate ledger-only reconciliation. The mandatory exact event and bounded raw source/installed-preview evidence condition is satisfied; no formal case completion follows.

| Case | Pinned artifact ID | Bounded evidence only |
| --- | ---: | --- |
| GD-055-B | 18464464214 | Staged sparse-rule exceptions; no sparse apply or deletion. |
| GD-058-C | 18465208030 | Existing bundle preservation, cancel and explicit verified private alternate; no external save. |
| GD-078-C | 18463954299 | Selected private reuse-result retirement; no conflict application. |
| GD-080-A | 18465535367 | Selected SSH public-key verification; no signer trust or global identity claim. |
| GD-081-C | 18464852576 | Late selected tag metadata retired; no cryptographic tag verification. |
| GD-124-C | 18464673000 | Late selected object metadata retired; no object repair. |
| GD-128-C | 18464752609 | Known incomplete native packed subset refuses publication/cleanup. |
| GD-155-C | 18465736213 | Changed CVS input/target invalidates old preflight; no history import. |
| GD-164-B | 18465645446 | Bounded absent-helper and available safe-alternative inventory; no helper activation. |
| GD-168-C | 18465177031 | Passive diagnostic return with original audit; no extra business/tool/network task. |
| GD-173-A | 18464961786 | Selected direct FTP mirror configuration classification, no credential transfer or execution. |
| GD-179-B | 18465212065 | Explicit incoming-change intent warns and reselects distinct private merge draft; no real merge. |
| GD-182-B | 18464463855 | Actual second-pick rebase base/replay stage identity and mismatch refusal; no conflict apply. |
| GD-183-B | 18465820201 | Source/target ref drift retires direction and requires fresh preview; no real merge. |
| GD-191-B | 18463864619 | Changed staged-file scope retires old hunk coordinates and refreshes exact file. |
| GD-192-B | 18465810621 | Monitor-disabled explicit bounded fallback inventory and selected comparison; not full status. |
| GD-201-C | 18465700216 | Passive script-initialization diagnostic return preserves original audit; no script execution. |
| GD-202-C | 18465905196 | Actual selected repository fresh read retires old view; no recovery execution. |
| GD-203-C | 18465101334 | Selected conflict path fresh read retires old view; no conflict write. |
| GD-214-C | 18464293823 | Selected private archive inspection retirement and fresh exact read; no restore. |
| GD-223-B | 18465182145 | Separately consented disposable first commit and explicit direct remote configuration handoff; no default remote assumption or network. |
| GD-226-C | 18464388777 | Retired owned-receiver local readback equivalent; no actual network response or remote write. |

The separate ledger reconciliation changes 573 partial / 118 unimplemented / 14 fixture-only to 595 partial / 96 unimplemented / 14 fixture-only. GD016-A remains unimplemented because saving an alias was not observed; existing GD080-C remains unchanged. All 235 pages and 15 cross-page flows remain partial; zero formal screens accepted. This is not 22 completed screens.

This documentation and the separate ledger reconciliation are metadata descendants of the tested source, not separately executed native builds. Product source and gates remain unchanged.
