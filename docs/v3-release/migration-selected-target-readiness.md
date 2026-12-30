# GD-151 / GD-152 explicitly selected local readiness (partial)

Base `de0211ec4ad5585fc80eae3b5d2a9c2eefbc8c86630ac9833b50ecb18b65f5ea`.
Physical PDF pages 192 (GD-151 Subversion), 193 (GD-152 Perforce).
Original A/B/C require environment and mapping/range checks, blocked missing
dependency/occupied target or inaccessible source, and changed-input old-plan
refusal. This source-only narrow implementation provides authoritative actual
local path observation, not a migration execution capability.

Previously `MigrationBridge` reported native command and PATH-file inventory,
while Qt's target `QDir::entryList().isEmpty()` could confuse unavailable
enumeration with an empty directory and UI canonicalization could hide a
selected alias. The new additive typed request/result at envelope 570
`MigrationTargetReview` gates the real SVN/P4 selector; older Arch/CVS
capability/author-map flows remain unchanged.

## Safety and semantics

* Linux native ordinary direct opened context only: exact previously trusted
  tree identity verified before/after. Selected local paths must be explicit,
  absolute normalized lexical paths (no dot/dotdot, slash aliases, control
  characters or relative components). The local SVN directory is separately
  selected, the P4 depot and remote-SVN source are **not** accessed or sent
  as raw addresses/credentials to core. Qt still distinguishes the original
  modes (standard layout vs trunk; snapshot vs history); these are input
  scopes only, not observed external revisions or mappings. Invalid or
  unavailable local source is not silently reclassified as a network path.
* Bounded Linux mount information and root-to-leaf capability observation:
  allow only known local filesystem types (ext2/3/4, XFS, Btrfs, tmpfs,
  overlay), reject unknown/network/auto mounts, subdirectory mount aliases,
  duplicate same-device/root mount identities and symlinks. Exact no-follow
  component opens, device/inode and mount-ID agreement plus actual open
  descriptor pathname, reject lexical or physical overlap with the selected
  peer or opened Git root/metadata. This is a bounded read-only observation
  under ordinary OS conditions, not protection from privileged concurrent
  mount changes/kernel actors or a guarantee that all overlay backing storage
  is physically local. No external service or network protocol is invoked.
* Target is empty only after successful actual one-entry-bounded directory
  enumeration proves no entries; hidden or ordinary entries yield nonempty.
  Missing, inaccessible, unsafe path/filesystem and overlap are distinct
  statuses, never empty. Source local directory access is observed similarly
  without reading file content or declaring an SVN repository/Perforce
  depot valid. Target write permission and remote source access are never
  certified, and directory metadata does not certify contents or subsequent
  mutation safety. No filesystem creation, deletion or write at either
  selected path. A private Git command-inventory cache is allowed only
  provably outside selected roots; unsafe/unverified selection blocks that
  check, not a synthetic capability pass.
* Exact existing approved Git executable runs only fixed
  `--list-cmds=builtins,main` in private cache (no PATH 'others' scan by Git,
  bridge, arbitrary command or dependency execution). Optional svn/p4
  dependency is bounded fixed-name nofollow metadata observation across
  absolute safe local PATH entries: executable-file observed, known not
  found, or incomplete/unverified. No dependency version or effective
  runnable/runtime trust claim. No raw PATH, Git process stderr or remote
  addresses are returned, copied or retained in audit.
* SHA256 observation binds exact current tree and physical scope, user-input
  nonce, selected local directory strings, source category, mapping mode,
  path/identity/metadata state, capability status and dependency observation.
  Both source/target observations must match across command inventory. A
  typed repeat rechecks everything with the same input and expected
  observation; changed mode, nonce, path, actual emptiness or dependency
  observation returns stale. Changing form input creates a new nonce and
  discards the previous UI observation. There is no continuation/execution
  API or token, even for an unchanged empty destination. In-place source
  file edits are not observed from directory metadata alone; the result
  explicitly does not establish content/revision freshness.
* Windows/macOS authoritative path proof is not enabled: typed Unsupported
  instead of falsely showing an empty directory from ambient Qt metadata.
  Portable no-reparse/handle/mount capability and native tests are still
  required. Existing read-only capability requests remain distinct legacy
  observations, not target readiness.

## Tests and remaining original acceptance

Source includes actual dual SHA1/SHA256 normal-protocol fixture for distinct
empty/nonempty (hidden foreign entry), missing, actual unreadable directory
when native permission denies, symlink and ancestor alias, non-directory,
source/target/repository overlap, stale expected observation when mode/
input/selection/actual target changes, missing local source, P4 external
source unknown, dependency file visibility without execution (sentinel
script would write if launched), real installed command list, known missing
PATH dependency, and unchanged source/selection files. Non-Linux normal
protocol case requires explicit Unsupported without target mutation.
Focused real Linux Qt test uses actual normal SVN and P4 dialogs/typed
response, verifies source/target states and no raw depot disclosure, and
captures actual visible dialog only if source capture enabled and assertions
pass. Legacy CVS test is unchanged.

Run when an exclusive native test slot is available:
`cargo test --locked --manifest-path core/Cargo.toml --test protocol selected_migration_local_readiness_binding_both_formats -- --nocapture`.
The actual Qt case is `migrationSelectedSvnAndPerforceCoreReadiness`.

This source checkpoint has **not** been compiled or run against actual
native core/Qt while two build slots are occupied. The protobuf schema
was validated by actual protoc, source diff clean. No actual screenshot,
installed platform package, network source accessibility test, remote
revision collection, effective dependency combination, target write permission,
clone/import/sync, external migration or complete original case pass.
Formal acceptance ledger and release gate remain unchanged.
