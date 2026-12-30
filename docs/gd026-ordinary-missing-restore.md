# GD026 – ordinary direct selected missing-file recovery (narrow)

The actual product entry **恢复缺失文件 · 受限普通事务** accepts a single exact
relative index path and explicit read permission. The current selected stage-0
regular-file index blob is the source, not the HEAD blob; modes 100644/100755.
Native pinned Git verifies the complete raw native index catalog and selected
object hash privately. No automatic checkout or deletion. Existing live files,
missing parent directories, symlinks, unsupported index features, conflicts,
configured filters/attributes, unsupported install/platform, and ops/lock
states are refused. This is not a general GD026 implementation for overwriting
modified files, and does not claim a general effective Git status.

* Review: independent private candidate, anchored target absence and metadata
  identity, strict source profile. Source unchanged.
* Backup: explicitly chosen empty external private 0700 vault; new-only durable
  task-store record includes original raw index, exact selected path/head/OID,
  explicit prior missing marker, file mode and selected recovery bytes; receipt
  and challenge bind the review and backup. Independently rebuilt native index
  catalog and hash/file readback before confirmation. No source write.
* Confirm: independent affirmative UI confirmation, one-shot receipt/challenge,
  persistent attempt record. Revalidate exact source metadata, full raw index,
  absent target, attributes, pinned binary, durable record and hold cooperative
  index and native HEAD/branch validation locks. Create an anonymous inode in
  the anchored target parent via Linux O_TMPFILE, fsync mode and bytes, recheck,
  publish only with atomic no-replace linkat (including fd symlink fallback for
  kernels/permissions where AT_EMPTY_PATH is unavailable). No named temporary
  source worktree path; no replacement, no live-source file removal.
* Outcome: independently re-read the published file identity/mode/raw bytes and
  raw source index/ref/structure, fsync directory, persist and re-read result.
  Uncertain or stale publication is not replayed or destructively rolled back.
  This provides strict normal cooperative Git lock semantics; it does not
  promise isolation against a hostile same-user process racing metadata changes.
  No hooks, network, commit, ref/object mutation or index replacement.

Protocol tags 345–348 in both envelopes. Actual disposable SHA-1 and SHA-256
fixtures exercise a staged executable blob different from HEAD and verify the
only changed path is the selected working file. Additional fixture cases
exercise existing target and late occupation. No arbitrary user repository
test. Qt syntax verification is separate from a release GUI acceptance test.
