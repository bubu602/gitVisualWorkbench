# GD005-B · actual merge whole-file choice (partial source milestone)

This extends the existing selected native copied-index conflict review, not the
historical merge simulation and not the generated recovery lab. In a real
merge's unresolved index, a present zero-byte blob is distinguished from a
missing stage. Delete/modify cannot be turned into an arbitrary text draft;
a regular text conflict still has its existing privately hashed text draft.
Whole choices allow a verified present Stage 2 or Stage 3, or explicit removal
of all selected-path index stages. The chooser exposes the exact intended
candidate and does not write textual markers (nor source working bytes).
The private native update-index result independently verifies the complete
other-path catalog and exact one-path conflict count reduction.

The candidate's v2 binding includes the physical copied-index identity token
in addition to the raw index digest, repository/HEAD/operation/stages. Same
bytes installed at a different index inode no longer authorize an earlier
candidate choice. Final physical index re-observation compares with copy time.
No wire field changed. Receipt and GUI clearly report the source unresolved;
actual source write, deletion or merge continuation remain unavailable. The
existing separately supported strict externally-completed rebase index route
is unchanged, and is not generalized to merge or deletion here.

Evidence on this source checkpoint:
- Standalone pinned Git 2.56.1 (SHA-1 and SHA-256) actual merge with binary,
  delete/modify nonempty and delete/modify empty paths: 7/7 independent
  private native candidate index results per format with exact stage/blob
  and complete source snapshot equality. This is primitive evidence only.
- Product IPC test source:
  `binary_conflict_preview::binary_conflict_preview_actual_merge_binary_delete_modify_whole_choices_both_formats`
  checks actual three conflict paths, exact stage OID/raw blob/SHA256,
  missing-stage and arbitrary-text refusal, keep/remove private candidate,
  complete source byte equality, and Unix equal-bytes/new-inode stale choice.
- Qt test source `actualConflictMissingStageVersusEmptyBlobDialog` now
  exercises both formats × keep/remove, a real unresolved merge,
  recovery-to-read-only-history navigation, selected actual index path,
  disabled text controls, explicit selection, private typed proof and actual
  GD005 capture. No source index/HEAD/merge-head/ref/worktree change.
- Descriptor generation and diff checks passed. Product native/Qt runtime,
  cross-platform CI and installed visual/functional acceptance are pending.
