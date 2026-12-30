# GD099 / GD101 actual index blockers and private export readback, wave 31

Scope: actual copied-index native operations; no arbitrary external
destination, source index/worktree/object/ref write, production checkout-index,
commit publication, network or helper.

## GD099-B and private-output readback
A selected batch that includes an actual unresolved index path is stopped
before any private export output is allocated, including otherwise valid
selected siblings. "All" selection lists every actual unresolved path; an
explicit subset never expands its selected paths. Native stage rows retain
full objects/modes/stage numbers, with distinct unmerged or special/flags
typed blocker reason. Existing plain conflict strings remain compatible.
Only exact unmerged path is actionable; same actual raw snapshot and opaque
physical index identity are forwarded to existing IndexConflict read-only
review. No fake empty file, fallback to worktree, arbitrary directory or
partial success. External destination requests remain refused (no claim of
general destination-path review or external collision/publication).

For an otherwise supported explicit private export, use existing native
bounded blob verification including exact hash, then no-follow application
private directory capability and new-only file creation. Independently
reopen each newly created private file with exact identity/size/hash readback;
all files and root directory identity are rechecked before revealing private
path. Final physical source index/repository/config recheck is required.
Result exposes actual staged content OID, private-output SHA-256, byte count,
index mode metadata, and readback status; never reads dirty working bytes.
Stored temporary copy remains owned by existing cache lifecycle until close;
no claim file is immutable after observed readback.

## GD101-B
Actual native index inventory unresolved stages are detected before
regular-inventory and write-tree commands. Return typed actual unresolved
paths and their observed stages, no tree object/result and no continuation
proof. The UI displays only actual blocked entries, enables explicit selected
conflict handoff with exact physical snapshot/identity, no tree/commit or ref
operation. Existing successful private tree path remains unchanged.
A changed source index invalidates old handoff; no switch to a different
selection or fallback to actual index.

Existing IndexObjectResult fields 14/15 (index identity and blockers),
PrivateExportQuery field 10 (optional expected prior physical identity),
PrivateExportResult fields 8–10 (identity, blockers, output readback),
PrivateExportRow fields 5–7 (SHA-256, verification, exact path), shared typed
blocker enum/message. No new dispatcher action tags.

## Test source
- `index_export_tree_gd099_gd101_actual_unmerged_batch_and_conflict_handoff_both_formats`:
  actual disposable merge with real three-stage/missing-stage conflict and
  separately staged clean sibling; native ls-files exact stage reference and
  actual write-tree failure; mixed export blocks all output and lists only
  selected conflict, all-selection lists both; separately selected normal
  staged file private output equals staged not dirty worktree bytes with
  exact SHA/native ID readback; external output refused; blocked write-tree
  yields no tree/commit proof, exact selected existing conflict handoff and
  changed source snapshot rejection. Complete source byte snapshots; temp
  output removed on session close.
- Qt `actualIndexExportAndTreeConflictHandoff` four SHA-1/SHA-256 data rows
  actual selected batch and write-tree buttons in native merge state, typed
  blocker paths and real stages, no output/commit continuation, selected
  actual conflict modal and exact physical token. Export scenario independently
  selects the normal sibling and validates private staged bytes/hash, not
  dirty worktree. Optional actual GD099 canonical and GD101 negative variant
  captures. Source index/ref/worktree unchanged.

Standalone Git 2.56.1 native fixture primitives passed both SHA-1/SHA-256:
actual six native stage records, native write-tree fails with unmerged paths,
explicit staged file differs from dirty worktree. SDK proto descriptor/source
diff checks passed. This is source-only; GitDock IPC/Qt run still pending.
No general external destination/no-overwrite GD099-C, installed parity,
production write or full all-platform acceptance claim.
