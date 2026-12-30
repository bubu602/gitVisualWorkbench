# GD-140 / GD-141 bounded local history stream

Reviewed V3 physical pages 181 and 182. Actual sidebar entries provide
explicit selected commit / anonymization settings, verified local stream
output, and restricted independent empty-target import preflight.
No raw source write, target overwrite, external network or upload.

## GD140: history export

- User explicitly chooses one full commit OID; verify it is a commit and
  capture the direct source object store within prior bounds. Validate
  uncompressed object size/count budget and use an independent bare copy
  with fixed safe surrogate branch refs/heads/gitdock-export.
- Run actual Git fast-export --use-done-feature --signed-tags=strip, with
  optional user-selected Git --anonymize. Uncommitted worktree and index
  edits are excluded, no source ref names determine write paths. Ordinary
  stream contains selected reachable history, commit metadata and file
  contents; anonymous mode still does not guarantee privacy (structure
  and time metadata may remain). Explicit local output only, warning
  before generating, no automatic sharing.
- Maximum 384 KiB raw stream. Before publication parse restricted stream
  commands with exact numeric data lengths and verify import/readback in
  a separate empty private target. Report actual imported commit count,
  blob records, synthetic branch, private tip and stream SHA-256.
  Unsupported history/export syntax, resource limit, incomplete stream or
  changed source produces no output. User chooses existing non-source/
  non-metadata directory and safe file identifier. New-only status/digest
  readback uses the same no-clobber publisher as GD135.

## GD141: restricted input and private preflight

- User explicitly chooses a trusted bounded local file with compatible
  header. Read only its bounded bytes, not arbitrary source/core paths.
  Only the safe one-tip export subset is accepted. Before spawning Git,
  allowlist fixed synthetic refs (gitdock-export or anonymized numeric
  ref), bounded marks, known file ops and data blocks with exact byte
  lengths. Reject external mark-file features, arbitrary refs, arbitrary
  options, commands, paths/inline file operations, malformed/truncated
  streams and unknown syntax. Command-like text within a data blob is
  bytes, not a command.
- Actual fast-import --done --quiet runs only in an independently
  initialized empty bare target, without force/overwrite. Verify the
  single expected ref, full tip, actual reachable commit count and object
  budget. Show input SHA-256 and private target readback. No real target
  directory chooser, no actual source import, no executable follow-on
  authorization. A new input gets a fresh private preflight.

A/B/C: dual SHA real export/import fixtures verify selected unsigned tip,
actual commit count, normal vs anonymized content, command-like blob data,
malicious external-mark feature and truncated stream rejection, full
source snapshot unchanged. Actual Qt local new-only export, collision,
private import and forbidden feature rejection. Large streaming files,
arbitrary streams/refs/renames and full signed-history fidelity, source
target selection/execution, backup/concurrency coordination, native
cross-platform/package acceptance remain unverified or unsupported.
