# Ordinary tracked working-file deletion: exact private proof only

Distinct from GD028 index-only stop-tracking and GD029 untracked clean review.
The explicit selected regular file must be exactly the current stage-0 index
blob in native raw bytes and executable mode (the staged blob may differ from
HEAD). Direct existing committed Linux repository, strict config, no attributes,
fixed installation Git, ordinary supported v2 raw index, no locks. Review opens
only the selected working-file bytes, not other tracked worktree contents.

* A private native index candidate preserves all original raw index records and
  the original fixed HEAD. One selected file is reconstructed from actual
  staged blob bytes. Native literal Git diff of the private file first proves
  no change. Actual unlink is performed exclusively through the anchored
  disposable private directory, then native Git reports exactly D for the
  selected path and the raw index/catalog and HEAD are independently checked.
* Explicitly selected external empty owner-private 0700 durable vault; new-only
  task-store backup has full original raw index, exact selected path, fixed
  OID/mode, original selected bytes and receipt. A fresh independent private
  repository reconstructs raw index and selected object from the archive
  without a source alternate, then repeats the actual private-file delete and
  native selected-path D readback.
* Final recheck binds original file identity/parent chain, bytes, mode, complete
  raw index and source metadata plus independently verified backup. Any
  external change invalidates review. Separate cancel receipt retains backup.

Linux unlinkat and renameat2 cannot atomically compare the current *source*
name's expected inode and remove it. A file descriptor or pre-unlink comparison
still allows a same-user replacement race, and exchange/rollback could affect
an unrelated winner. Therefore no ordinary source deletion is implemented or
advertised, not even for an unmodified file. All protocol result fields have
execution_allowed=false. No source lock, rename, unlink, cleanup or actual
working tree mutation is authorized. Private proof is not a write ticket.

Actual fixture tests check both hash formats, staged content differing from
HEAD but matching live bytes, durable independent backup and cancellation,
dirty/attributes rejection and identical-byte replacement-inode invalidation.
Desktop actual workflow regression is separate and needs pinned runtime.
