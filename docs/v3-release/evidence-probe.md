# Actual installed-app evidence plumbing (GD-017 partial only)

The explicit acceptance-preview entrypoint `--v3-evidence-probe <new empty absolute dir>` uses the visible command center in the same app, selects a real restore topic, verifies the installed-only filter does not fabricate results, opens the embedded fallback, verifies its copyable official link, and returns to the original query. Qt widget grabs are actual rendered application pixels, not reference artwork. The entrypoint is absent from builds that do not opt into CI acceptance. It uses isolated settings, opens no repository, launches no external viewer and writes only the specified probe directory.

The existing dedicated installed package harness can export `v3-partial/partial-manifest.json`, exact-ID observations and PNGs **before uninstall**; the manifest is bound to the downloaded artifact's independently checked candidate, package hash, run ID and runner, actual display backend and before/after disposable fixture hash. This is not a release manifest. Entries use `result: partial`, `release_eligible: false`, do not assert viewer absence, design parity or exact-case completion, and are rejected by the formal gate. Local extracted/offscreen probes must pass `native_installed=False` and cannot represent native installer acceptance.

Push only an explicitly approved exact candidate to `ci/v3-native` (Windows/Linux) or `ci/v3-macos` (macOS arm64) to use the opt-in workflow paths; the sprint branch does not automatically queue CI. Existing preview-only CI behavior is retained. Review and expand case-specific capture as functionality is implemented, then rerun an identical formal candidate on all three native platforms. Do not convert this manifest into a formal release manifest, reuse screenshots, claim a platform with no real installed run, or use a digest computed by this same candidate as independent attestation. The original reference files stay outside GitHub.

## Local extraction proof

Exact development candidate `a2295c257896eb86a6fd85a648a2565a74fca40ed4a5c45db4be95d02577e58d` was built as an unsigned Linux DEB (SHA-256 `78de8934d3601ae2e6627a96ce72e9c691fdc036e8e23285c160d83b2d04ee45`). The actual extracted application ran the fixed explicit partial probe using the offscreen backend. All eight observed assertions passed; two distinct PNGs and exact-ID observations were produced, and the disposable repository snapshot was unchanged. The output manifest explicitly records `native_installed: false` and `release_eligible: false`; this is a proof of the evidence-capture plumbing, not the native installer gate or formal GD017 completion.

## GD-010 and GD-013 partial main-window observations

The acceptance-preview build adds a separately explicit
`--v3-repository-evidence-probe <absolute Git> <disposable fixture> <new empty output dir>`
entrypoint. It uses isolated settings, trusted fixture-only Open, the actual
recent repository list and selected path control, then the actual dedicated
repository structure main page. Captures are actual full rendered Qt main
window pixels at the requested 1600×900 size, not PDF images or composed
mockups. Assertions are separately recorded for GD-010 and GD-013 according to
their actual observed controls and metadata. No remote operation, repository
mutation or automatic linked-worktree access occurs; original fixture byte
snapshot is checked before/after the two partial probe applications by the
package harness. A linked selection and moved-path/paused-rebase scenarios
have targeted real source-build tests but are not claimed by this capture.

The partial export now contains four IDs (GD-010, GD-013, GD-017, GD-017-B)
with separate assertion/scope records and individual runtime PNG hashes.
Duplicate PNG bytes fail the partial probe, and all records remain
`result: partial`, `release_eligible: false`. Only independent installed-native
runs may label `native_installed:true`. The formal gate still rejects these
records; the original visual sources remain private and are not packaged.

## GD-001 and GD-002 source and installed-preview partial observations

The same explicit repository evidence probe now selects a real loaded history
revision, verifies its full selected object identity, actual graph row, local
branch-tip label from the opened repository snapshot and changed-file table.
GD-001 PNG is the real main-window screen. The workspace path opens the actual
staged summary, selects a real indexed path, checks the selected-file metadata,
opens the existing guarded staged diff and verifies actual loaded lines and
raw path identity. It then enters the real file inventory and, only when
available, explicitly requests the selected worktree preview. GD-002 PNG is
the actual side-by-side inventory/diff or the explicit unavailable state, not
a simulated patch. The staged overview and actual guarded staged diff are also captured as
`GD-002-overview.png` and `GD-002-staged-diff.png` in the probe directory and exported as separately hashed supplemental artifacts; only GD-002's main capture is entered in the partial manifest results. The original reference depicts actual
index/worktree mutations, which remain unavailable and are not claimed.

Canonical references GD-001 and GD-002 join the existing four partial IDs;
each has separate observed assertions and scope. The disposable fixture byte
snapshot is unchanged on return; the installed harness remains opt-in. Local
source captures explicitly do not establish native installer evidence, design
parity, full original A/B/C, or release eligibility.
