# W49–W51 independent future actual source lane (held)

The reviewed CI76 gates and W46–W48 lane are unchanged. This adds the separate
`tools/pinned_qt_workbench_w49_w51.sh` and `tools/pinned_qt_w49_w51_gate.py`,
separately wired to held CI77 workflow source, not launched. No native or Qt runtime, installed or formal acceptance
is established by these source or synthetic tests.

The separate Linux-only CI step uses the already built isolated pinned
native core and normal Qt fixture binary, `EXPECTED_COMMIT` and runner/run
identity. Per-row private HOME/cache/config/runtime and adjacent copied
executables isolate the exact test fixture; immutable hashes and checked-out
candidate are rechecked. Twelve rows have 120-second bounds, two GD158 rows
180-second bounds, each with 5-second TERM/KILL grace. The step ceiling
of 40 minutes accommodates the theoretical row bounds and binding overhead.
Each actual failure propagates; independent remaining rows continue.

Mandatory actual functions, each on both SHA-1 and SHA-256 (14 exact rows):

- GD047 `remoteConfigWorkbenchActualPrivateCandidate`: 4 SHA-1 genuine scopes.
- GD048 `fetchReviewWorkbenchActualLocalRecheck`: 4 SHA-1 genuine scopes,
  actual local tracking evidence only; neither remote fetch nor server receipt.
- GD049 `pullReviewWorkbenchActualDivergence`: 2 SHA-1 scopes, local bounded preview only.
- GD115 `revisionRangeWorkbenchActualMergePagingAndLateScope`: 2 SHA-1 scopes.
- GD116 `revisionResolveWorkbenchActualParentAmbiguityAndLateScope`: 2 SHA-1 scopes.
- GD117 `revisionFormatWorkbenchActualRecordsAndLateScope`: 2 SHA-1 scopes,
  actual fixed format-rev mandatory under pinned fixture, no raw output or source write.
- GD158 `rewriteWorkbenchActualSelectedScope`: 8 both-format scopes.

Exact PASS and zero exit records are mandatory, as are all 24 explicit PNG
and scope-sidecar pairs. Raw diagnostic bytes remain SHA-256 bound; only the
strict semantic UTF-8 line parser normalizes complete CRLF. Bare CR, failed,
skipped, duplicate, missing or nonzero rows fail success binding.
A failed lane may preserve independently bound diagnostic log and manifest
plus genuine bound partial captures; unrecognized or unbound visual content
is withheld, not uploaded as success. The separate workflow upload uses the
separate `diagnostics_bound`/`visual_bound` outputs with no continue-on-error.
Prior two dedicated lane steps, ordinary tests, upload paths, runtime privileges
and packaging are unchanged. The cross-platform Python group adds the new gate
unit only; only the formal Linux job ceiling increases 145 to 185 minutes.
Existing matrix fail-fast:false and Windows/macOS timeouts remain unchanged.
