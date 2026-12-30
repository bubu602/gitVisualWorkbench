# GD-135 / GD-136: local safe export

The V3 reference physical pages 176 and 177 were reviewed. Actual
repository sidebar entries open the statistics diagnostic and editable
problem-report forms with path selection, identifier, preview and explicit
new-file publication. This implementation intentionally produces GitDock's
safe statistics payloads instead of invoking raw Git diagnose or bugreport,
whose system/path/identity data have not been attested for safe disclosure.

## GD-135 diagnostic archive

- Core prepares a small deterministic store-only ZIP containing exactly
  summary.json and README.txt with actual bounded object counts/logical
  bytes when available, observed volume-free bytes when available, numeric
  Git version and static platform/architecture. Unavailable statistics
  are explicitly unavailable, not zero. No source path, repository/branch
  name, ref name/OID, log, credential, configuration, identity, environment
  value, arbitrary Git output or object content goes into exported entries.
- ZIP central and local directory records, contents, CRC32, lengths and
  entry offsets are read back in core before publication. IPC returns
  entry manifest (name, length, SHA-256) and archive SHA-256. Qt independently
  checks archive SHA, entry headers/lengths/names and entry SHA before
  enabling output. Full-metadata mode is disabled; aggregate statistics
  are still metadata and must be reviewed before any separate sharing.
- No arbitrary output path is ever sent to the core. User explicitly
  selects/types an existing local directory and safe identifier; Qt
  rejects source repository/git/common directories and metadata ancestors,
  existing or symlink output names, relative paths, invalid identifiers and
  oversized/empty payload. It writes a unique same-directory temporary
  candidate, checks bytes, rechecks canonical destination, publishes using
  same-directory no-clobber hard link, and reads final bytes back. Hard-link
  failure or conflict leaves existing output untouched; failed final readback
  is explicitly incomplete and not removed. No source write or upload/share.
- Hard-link publication intentionally fails closed on unsupported
  filesystems. This does not assert immunity to an adversarial external
  directory replacement process. Windows/macOS native filesystem
  behavior still requires testing.

## GD-136 local issue draft

Core supplies editable statistics-only UTF-8 template, with digest and
the same non-disclosure restrictions. User writes/edits actual behavior,
expected outcome and reproduction steps in the Qt inline editor. New-only
publication uses the same checked destination/digest path and shows actual
local path and digest. Manual content is the user's local draft and may
be sensitive; no automatic external editor, diagnostic attachment, issue
submission, upload or share. Inline editor avoids reliance on a configured
external editor; the displayed path supports opening manually. Native
external-editor failure handling and full bugreport command output remain
deliberately outside this safe slice.

## Acceptance mapping

- GD135-A: actual dual-SHA core archive entry/header/hash assertions and
  actual Qt output with final byte/digest readback, real file manifest.
- GD135-B: fixture includes private remote secret, commit message/path/OID;
  assert absent from archive and issue payload. Full metadata unavailable;
  indirect object store yields explicitly unavailable stats, no raw path.
- GD135-C: actual Qt existing file preserved, blocked source output and new
  file path readback, no external submission.
- GD136-A: actual Qt local inline edit and saved draft path/readback.
- GD136-B: no external editor launched; inline edit and manual path are
  available, full external-editor-failure case not implemented.
- GD136-C: actual Qt attempted same-name draft rewrite preserves old file;
  user can choose another identifier/directory. Existing generation guards
  discard late results. Source index/ref/worktree snapshots unchanged.

Full raw Git diagnostic/bugreport behavior, metadata sharing authorization,
adversarial external writer coordination, native package and cross-platform
acceptance are not implied by these safe local exports.
