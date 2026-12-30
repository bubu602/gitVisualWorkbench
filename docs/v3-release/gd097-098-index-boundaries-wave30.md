# GD097 / GD098 selected index boundaries, wave 30

No new production write or execution capability. Source index, worktree,
object store and refs stay unchanged; legacy private index simulation remains
available with explicit live-unverified status.

## GD097-B
Actual native copied-index inventory now verifies physical source repository
identity and original index file identity before/after the query. The opaque
index-selection token binds exact raw digest/device/inode/length (not raw
filesystem IDs in the protocol, not a transaction lock). Conflict review
can bind the prior inventory token; distinct identical-byte replacement is
rejected as stale. Within conflict review, physical index and source
identity are independently reread. The typed native stages remain exact:
missing stage has no object/mode/bytes/lines, distinct from an actual present
empty blob with a nonempty object ID and zero bytes. UI validates inventory
shape and bound results, explains each absent stage without guessing branch
or rename history, shows no fake mode or byte count for missing side. The
existing manual candidate remains non-writing and never automatically
substitutes an empty blob for absence.

## GD098-B/C, narrower private simulation
Actual stage-0 regular row selected in index inventory can explicitly consent
to compare only that real file's raw content (Linux existing supported
live-hash profile). The new query requires exact previous raw snapshot and
physical identity token. Reuses existing SelectedLiveHash prepare/read
membership, HEAD/index/identity/no-follow/same-mount/filter-free native hash
and one-shot checks on an isolated cloned context. No generic live reader;
the selected path must be verified in both HEAD and index. Repeats the same
explicitly authorized selected-path hash after the private candidate operation
and checks original index identity again; no raw working bytes in result.

If raw live content differs from staged object, stop **before** any private
mode modification or candidate and display actual staged/live hashes and
original mode. If equal, existing native private `update-index --index-info`
plus exact post-read inventory proves only the selected mode differs with
same content OID, every other item unchanged. All ordinary source writing
remains disabled, even on success; non-Linux guarded live route unavailable.
Exact selection is reloaded for a new confirmation rather than replaying
an old snapshot. Same-byte index inode replacement and external content
change invalidate the prior guarded query. Existing plain private simulation
does not imply a live comparison.

Typed fields extend existing IndexInspectResult (opaque identity field 7),
IndexConflictQuery (expected identity field 6), IndexObjectQuery (explicit
selected live comparison and expected identity fields 9/10), and
IndexObjectResult (live OID/bytes/verification/private-candidate fields
10–13). No new action tags.

## Test source
- `index_mode_gd097_actual_missing_stage_distinct_from_existing_empty_blob_both_formats`:
  actual Git add/add and modify/delete merge paused in disposable repo,
  native ls-files stage rows exact, actual missing base/side, existing empty
  blob side, complete source byte snapshots, same-content new index inode
  invalidates prior selected conflict token and newly observed token accepts.
- Linux `index_mode_gd098_selected_actual_live_differs_and_mode_only_fresh_snapshot_both_formats`:
  actual unrelated live content, explicit raw native digest, blocked candidate,
  no raw secret in response, existing unverified legacy route, missing/stale
  selection and production-write refusal, external fixture content alignment,
  actual isolated native mode-only candidate with same content ID and other
  index rows unchanged, source real bytes/mode unchanged; same-byte physical
  replacement and changed staged bytes invalidate original token.
- Qt `actualConflictMissingStageVersusEmptyBlobDialog` and Linux
  `selectedIndexModeActualLiveDifferenceAndPrivateCandidate` dual-format
  actual native product modal source tests. Actual Git merge with missing stage
  versus empty blob; guarded ordinary selected path consent, paused mismatch,
  independent fresh selection/consent then verified private candidate, blocked
  real index write, source index/ref/worktree invariants. Optional actual
  GD097 detail variant and canonical GD098 source captures.

Standalone Git 2.56.1 SHA1/SHA256 primitives passed: actual add/add +
modify/delete native stage rows with absent stage and present empty blob,
native raw live hash mismatch, isolated mode-only index retaining exact staged
OID and original source index bytes. SDK descriptor/source diff checks passed.
Source-only checkpoint; no product Rust/Qt runtime, installed parity, actual
ordinary index mode publication or all-platform guarded live claim.
