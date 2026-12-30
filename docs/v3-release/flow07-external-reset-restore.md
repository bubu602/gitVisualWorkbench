# FLOW-07 coherent external reset and independent restore (source-only fixture)

Base `4a82c134b2ba3876da6e85c1afe8ce9f41b553daee121e3185dcc205de7fb317`.
Canonical FLOW-07 row SHA256 `e078752ab225e83d5b7abaf35daed4413ea673f2f982937704d90ba2ec1b9be2`.
Original route GD-043 → GD-210 → GD-211 → GD-212 → GD-213 → GD-214 →
GD-052. The original flow requires actual branch confirmation and reset,
a fresh directory and branch with restored old base and three layer boundaries,
newly added covered file invalidation, and interrupted restore retention.

This **partial** source protocol fixture composes actual existing typed
product capabilities in one continuous ordinary generated repository per
SHA1/SHA256. No new IPC, production source change, normal user repository
access, actual product destructive reset action, or release gate promotion.
The independent test actor invokes real native `git reset --hard <exact
target>` only on the generated disposable fixture, after checking the actual
durable independently verified archive, same-source observation plan,
exact current branch `refs/heads/main`, original tip, and unchanged source
identity/bytes. This explicit actor branch confirmation is **not** a claim of
app or UI branch confirmation.

## Exact assertions in the composed source case

* GD-043: real product immutable HEAD→target risk; exact six changed paths,
  actual two staged overlapping paths, explicit worktree-inspected=false.
  The source includes distinct staged-only and unstaged-only tracked edits,
  a staged+live executable, a same-name untracked collision and a separate
  unrelated untracked sentinel. Native raw index, logical index and complete
  physical source snapshot captured before any product read.
* GD-210: actual typed private independent capture and durable new-only GDA
  publication with logical and raw-index verification and source-match flag;
  separately reopen actual GDA, compare manifest digest, old head and target,
  recover raw bytes and every recorded worktree byte/mode; duplicate export
  must fail without changing archive. After initial GDA, the independent
  fixture actor creates a previously absent path the target would overwrite.
  Old exact ResetReadbackPrepare lease must return StaleContext, without any
  source reset or change to first GDA. Fresh independent capture/export into
  a distinct second GDA; verify both immutable archives.
* GD-211: fresh typed ResetReadbackPrepare verifies actual archived old source
  and independent native private rehearsal; requires echoed exact selection,
  plan id, archive/source proof flags, app_source_reset_executed=false.
  Then only the test actor performs external fixture reset with exact branch
  and target. The product itself does not expose or execute this reset.
* GD-212: immediately consume exact same scoped observation plan, no
  intervening product request. Require actual native external transition
  result, exact old/new tips and archive manifest, ref-log/index/worktree
  matching, each old/new digest, colliding paths become tracked, removed
  path absent and unrelated untracked data retained. Actual native target
  logical index and bytes independently checked, no source writes by readback,
  duplicate plan reuse rejected.
* GD-213: independently reopen reset source in a new product core process
  via explicit trusted Open, inspect the old GDA, native private reconstruction
  with exact original head and raw digest. Preflight a separate new directory;
  independently occupy it before confirmation and require the actual typed
  execution to fail without overwriting foreign bytes. Then select another
  absent path and a new recovery branch and require actual new-only directory
  publication and verified destination/archive flags. First and second archives
  and already-reset source remain unchanged. The occupancy refusal is not a
  fabricated mid-publication cancellation or claimed recovery from interrupted
  write.
* GD-214: actual native independent restored HEAD/old main/new recovered branch,
  exact original logical index byte stream, separately retained original raw
  index sidecar, staged-only and live-only distinctions plus executable
  mode and untracked collisions, every original worktree byte and physical
  mode. No object alternates. Actual source retains target and separate
  recovered repo retains old layers. Both archives and competing destination
  remain unchanged; compare complete physical source/recovered file identities,
  types, link counts, permissions and bytes across product read-only actions.
* GD-052: real native worktree lists for the original reset source and restored
  standalone repository, one actual current entry each, exact branch and tip.
  Independent restore is **not** silently a linked worktree in the original
  common repository: cross-scope WorktreeOpen is explicitly rejected even
  with trust; explicit fresh trusted normal Open returns different tree,
  repo and common identity. Restored context untrusted WorktreeOpen is
  refused. No implicit navigation, registration or writes.

## Evidence limitations and next verification

This change adds `core/tests/protocol/flow07_reset_restore.rs` and module
registration only. To run on native Linux with the project's existing
toolchain and test cache:

```sh
cargo test --locked --manifest-path core/Cargo.toml --test protocol flow07_external_reset_after_archive_and_independent_restore_both_formats -- --nocapture
```

No full native compile or execution was performed while preparing this source
checkpoint; rustfmt component is not installed on current toolchain. Any
failure, especially unexpected stale-source/restore/physical identity mismatch,
must be investigated and preserved, never suppressed or converted into a
passing fixture. The source case does not implement destructive app reset,
UI interactions, exact original design screenshots, actual mid-publication
interruption/retention proof or Windows/macOS installed acceptance. Existing
formal FLOW-07 ledger level remains unchanged. Original physical visual source
and full canonical acceptance CSV/flow definitions remain unchanged.

## Later exact integrated native observation

Wave18 local exact source `3a9888e7287f4ca4c04b4ab9c95d2faa4a8cbe7fbb586ff1b51934720ed32e2b` (CI58 candidate tree) was built with the normal pinned Git2.56.1 executable. The exact test above passed **1/1** in 19.49s, both SHA-1 and SHA-256. Product binary SHA-256 `8b66ea34d4840ada9a46c5e229513b5d6ebdbf046938a3563dc631cc1889d240`, protocol test SHA-256 `ad36abfe498be08c9c2b1899bd77ffb29b2860a392008d825283cb0160ccadf8`. This establishes the actual partial core chain described above, not in-app hard reset or complete installed flow.
