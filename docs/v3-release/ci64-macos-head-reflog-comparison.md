# CI64 macOS: selected historical comparison exact row binding

Actual run 52698455100, candidate 00cf24105b10fd1f84df10cea7a60193dee06d40a4ee2236d33a176e761e6155, macos-15 job 163091787484:
15/16 CTest groups passed (94%). The sole product failure was
`reflogSelectedHistoricalComparisonCopiesExactOidAndDiscardsHiddenSelection`:
phase 1, no modal, status 请求参数无效. Previously known GD013 clipboard and
invalid switch command fixture issues did not recur. All printed native Rust
groups passed, including 184 protocol cases. The separate platform ref primitive
diagnostic remained failed, with no ordinary platform write authorization.

The historical dialog passed an actual selected old HEAD reflog commit to the
existing branch comparison API; its core accepted only opened HEAD or branch-tip
OIDs, hence an ordinary older commit was rejected before any Git graph query.
Add a narrow additive one-based `head_reflog_row` query and response field;
zero preserves the original branch-tip-only policy. For the new path, require
one exact opened HEAD operand, two full object IDs, the selected exact commit
OID at the current bounded native HEAD reflog row, and repeat the observation
after the read. Changed/missing row is stale; never transform a displayed
reflog selector into a command or accept arbitrary object IDs. Preserve existing
graph/config/shallow/context checks, exact UI generation/request/response
matching, and native fixed read-only Git arguments. Historical results retain
exact scope when swapping sides and offer no merge/rebase actions.

The added native protocol source test covers SHA-1 and SHA-256 actual old/new
commits, an unlisted real commit, ordinary rejection, invalid row/non-HEAD
scope, stale row, forward/reverse topology, native append shifting the row,
and preservation of source snapshot. Existing Qt real selected row test keeps
all old assertions and now also requires row echo and disabled merge/rebase
actions. Source correction and tests not yet compiled or run on this checkpoint.
No formal or installed acceptance claim.

Actual CI64 source-only screenshot artifact 18220107653: 8,775,332 bytes,
ZIP SHA-256 0125ccf62fc54673358aae964ddda85c218bb7b31a26d5447fe73de15c0fc07e,
matches upload log; manifest SHA-256
510ecaf28407b5117f36fe93511f6a0a38104002b9431c1b4c54b4f75af1583a.
117 actual PNG, 113 GD captures covering 97 distinct GD pages and four FLOW
captures covering FLOW08/10. Exact CRC, unique flat membership, canonical
CSV reference hashes, PNG file SHA-256 and fully decoded dimensions/pixel
identity all checked; no duplicate decoded pixel images. Compared to CI62 Mac,
added GD013/066/080/081, no lost page IDs. All visual review remains pending;
source test status failure, native-installed false, release-eligible false.

Actual corrected normal native core source `188d6c1fced92b574f84ec8f8d73046a4f7ad61d595cc4b3a844cfda21ea41bd` compiled and `selected_head_reflog_comparison_requires_exact_current_row_both_formats` passed in both SHA1/SHA256, together with GD091/private selected move/GD087/GD093 exact native regressions: 5/5 passed, 27.09s. Core SHA-256 `dad137668c9dba12e2175b46132fe7cfbbfa3ad8fe7e6a06ef8fc91a1bf8012a`, protocol harness `219a83d7caab438fd8702c51fb074110aad47751952dd71a81696ea13368f9ad`; both mandatory native Git2.56.1 `97544cf49c1d8cd7e4963e396bea2b7a54c408992c7afbea6ecee013fe51a755` and shell `a6f559e00b69a4aa4d8cb607be18d9386c5aee55c509e2c075549dcf00e00fc7`. Actual old exact selected row/target and reverse compare accepted; unrelated/non-HEAD/wrong row/external appended reflog stale refused. Source unchanged; no merge/rebase writer authorization. Exact native product pass, real Mac Qt rerun still pending, no installed/formal approval.
