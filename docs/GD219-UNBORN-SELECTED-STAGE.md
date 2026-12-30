# GD219 — ordinary unborn new-file selected-line staging

This distinct Linux build-pinned workflow starts in a trusted opened unborn
symbolic `main` repository with no ref/reflog/linked/packed/external metadata
feature or hooks and strict local config (explicit core.autocrlf=false,
core.ignorecase=false, core.filemode=true; no ambient filter/attribute
conversion). It supports an explicitly selected ordinary safe ASCII root file
that is genuinely **absent from the real index**, not intent-to-add or a
pre-existing staged entry. No physical index and an existing native v2 index
with other entries are distinct and bound cases. SHA-1/SHA-256 index checksums
and every other physical index record are verified. Applicable local root
.gitignore and metadata info/exclude are bounded, no-follow observed and
rechecked; the pinned private Git name-only placeholder must be unignored.
No unrelated working-file contents are read.

A pinned private native staged snapshot must match the actual UI snapshot.
The empty-base → exact live-file preview exposes complete (at most 200)
sanitized raw diff rows with immutable IDs, no raw bytes. Selected rows
derive a native private candidate, read back and shown in a separate projected
index pane. Neither a stale, unsupported, invalid, hidden, or duplicate
selection nor missing masked/new-object consent falls back to whole-file
staging. Existing unrelated staged and working entries are retained.

The existing stage transaction independently verifies immutable durable
backup/receipt and one-shot attempt/result records. This lane binds original
index physical identity/digest or absence, exact selected original bytes/mode,
applicable rule observations, source identities, new object proof and precise
candidate. It acquires the existing exclusive index lease and a dedicated
native expected-absent-main ref verify transaction that holds actual HEAD/ref
locks. **The ref transaction is aborted, never committed.** It creates only
the required immutable native blob via the existing anonymous no-replace
publication; source index is then exact expected-old CAS under the native
locks (for initially absent physical index: anchored RENAME_NOREPLACE).
Published index bytes/identity, source object and all original unselected
index records plus selected live file are rechecked. HEAD remains unborn;
there is no commit, arbitrary command, automatic write or replay. Any
post-object or post-index uncertainty retains receipt/material and does not
clean or retry. Source confirmed only by actual readback.

Native disposable tests cover exactly the requested seven-to-five line
selection with masked key, SHA-1/SHA-256, absent/existing index, unchanged
other staged/live bytes, stale/invalid/lock/ignore refusals, no replay and
cancellation after source object publication. The exact isolated pinned product IPC source `7b1c0ecceab1b6736cd0973085b9ed13839fc475806ce14f5f02375b277b9efb` passed 3/3 actual tests, 59.35 seconds, including all four hash/index profiles and both-hash cancellation. Qt source and test syntax passed; full native GUI runtime/installed evidence remain pending. This is a narrow
ordinary pipeline, not general Git write support or installed formal
acceptance. First commit is a separately authorized workflow.
