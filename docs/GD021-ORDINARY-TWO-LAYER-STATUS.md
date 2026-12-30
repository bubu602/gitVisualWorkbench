# GD021 — selected ordinary two-layer raw evidence

The ordinary selected-file route on Linux now offers a separate explicit consent
for HEAD → index and index → worktree. It consumes the existing one-shot
metadata-only raw plan; exact tree, staged snapshot, path, plan, selection epoch,
configuration/attribute seals, expiry and source identities are checked. The
native immutable HEAD tree/blob lookup and copied native index must agree with
the captured staged record (or the exact unchanged tracked entry). Both raw
comparisons share the very same verified index blob. Applicable ancestor
attribute files in HEAD, copied index, live worktree or admin area are refused.
The selected live file uses the existing bounded, no-follow checked reader.
Rechecks cover current source staged capture, exact live observation and
configuration/attributes; cancellation and expired plans fail closed. No live
write, index/object publication, raw byte IPC, hunk IDs, or selection write
capability is introduced.

The initial profile is intentionally narrower than general Git status: a direct
ordinary Linux worktree, an already committed regular path, unchanged or staged
modified in-place with the same mode, strict no-conversion profile. The result
identifies immutable HEAD and index blob OIDs and displays separate masked
difference rows (maximum 200 per layer); equality, missing/unresolved, mode,
binary and size limitations remain distinct. A private-key marker in any of
the three blobs masks rows across both layers. It is not ambient Git status,
does not inspect unselected worktree paths and cannot claim linked worktrees,
renames, added/unborn files, filters, or cross-platform source reads. Existing
standard attested and selected raw routes retain their gates.

Qt presents two status columns and separately navigable diff tabs, and applies
only a selected raw observation to the inventory. A changed selection epoch
(including A→B→A), tree, snapshot or navigation invalidates the pending view;
the modal defaults to Cancel. This source lane is a partial GD021 acceptance
candidate, not a formal all-screens or installed-build acceptance claim. The
dual-format native and Qt fixture tests document exact selected-path behavior
and stale selection. Runtime test results must be recorded separately.
