# GD204 narrow real conflict staging: source checkpoint, verification pending

The existing GD205 whole-stage route accepts only the exact externally prepared
working file already equal to stage 2 or 3, and remains a separate authorization
boundary. The new GD204 manual route has independent IPC actions 560–563 and
cannot be confirmed through GD205's old actions.

Supported scope is intentionally narrow: native Linux build-pinned Git, ordinary
direct nonbare nonshallow repository, strict detached merge-backend paused
rebase, physically bound index and repository, no unsupported local config,
links, hooks, worktrees, alternates, attributes/filters or external locks. One
selected path must have exactly stages 1, 2, and 3 (explicit expected ordered
OIDs, all same normal file mode). User explicitly supplies the complete new
marker-free UTF-8 LF draft (max 256 KiB, final LF, no CR/NUL/control or marker
block line); the actual external-editor-prepared working file is read through
the existing bounded physical observation and must equal that draft byte-for-byte
and mode-for-mode. The candidate blob must be missing from the actual source
object store, and may not be any of the original three stage values.

The core computes the native candidate in a separate pinned private native Git
repository, rehashes it, constructs the selected stage-0 index replacement
privately, checks exact raw rows for every other path and compatible resolve-undo
records. User must independently authorize a durable 0700 external empty vault
backup and then separately authorize both the exact new object and selected
index publication. Backup contains original raw conflict index, all three
selected stage blob bytes/metadata, exact working file and candidate/object
identity proof. It is independently restored/hashed in a second temporary
native repository before issuing confirmation. No working file is overwritten.

The existing one-shot native index lease and prepared detached HEAD/original
branch verify-only ref transaction are reused. Before irreversible work, persist
a durable attempt record and verify all source/backup/ref/index evidence under
leases. Native-compressed candidate loose object is published through the
existing constrained O_TMPFILE + anchored no-replace link primitive; all other
source metadata must match the original fingerprint apart from the exact
verified new-object addition. The expected-old index CAS then publishes the
native private candidate index. Exact candidate object, raw index, physical
index publication identity, selected working file, ref/rebase structure and
durable record readback are required for completion. A partial/uncertain
publication conservatively reports Unknown, leaves immutable backup/attempt
records, forbids cleanup or retry, and permits only readback of the consumed
session. Cancellation after new-object publication preserves a typed Unknown
and immutable terminal record (a separate noncanceled token is used only for
terminal receipt persistence, never source work). No automatic continue, skip,
abort, rewrite, push, worktree file editing, or general arbitrary object writer
is enabled. Other platforms and unsupported situations remain fail-closed.

Qt offers a separate route from the previous private manual candidate or
three-stage read-only observation, with explicit external-prepared draft,
independent backup and two final consent checkboxes. Actual candidate/receipt
and terminal facts are checked; unknown/failed outcomes are not displayed as
completed. No draft text is copied into the audit record.

Source test cases `manual_800_line_conflict_external_draft_exact_new_blob_and_index_dualformat`
and `manual_800_line_conflict_cancel_after_actual_blob_link_unknown_no_replay_dualformat`
construct actual disposable native SHA-1/SHA-256 paused rebases with 800-line
text and another unresolved path. They exercise exact new blob/index,
source-byte equality except authorized addition/index, old-route refusal,
missing consent, external lock, stale live file, invalid draft/OID, no replay and
cancellation after observing the actual irreversible source object link.
These are test **sources**, not native test results. Native dual-format and Qt
verification, platform security review, and the remainder of GD204's original
full interaction/visual cases are still required. Do not promote this source
checkpoint to a complete screen or FLOW-12 result merely on compilation.

## Actual targeted native validation

Exact implementation commit
`b10e05147745eadc16bd0bb8b4c82ede3cd7b2c0f1f9b633e27ff63ba2314a8e`
was built and tested on native Linux with actual Git 2.56.1,
approved executable SHA-256
`97544cf49c1d8cd7e4963e396bea2b7a54c408992c7afbea6ecee013fe51a755`,
explicit required pinned-test flag, locked/offline Cargo, low-debug nonincremental
build and single job. Build 2m54s. The two targeted protocol tests named above,
each exercising actual generated SHA-1 and SHA-256 repositories, passed
**2/2, 0 failed**, in 124.21s (208 other protocol cases filtered).

This proves bounded actual external-prepared manual new-object/index staging
and after-real-link cancellation behavior, including exact independent backup,
approved object/index-only mutation, stale workfile and competing lock refusal,
old endpoint denial, explicit new-object authorization, durable Unknown receipt
and no replay. Both product/core and test binary were preserved: actual
core SHA-256
`7b81113a75ed07a0371c2dbd88a63b5b7dd55c1af57106cc33a8bf7595e77181`;
protocol SHA-256
`bc0b7569f27319285f3ff64d6287fcb134130b7f44faef1a9bf162a1c6d320c6`;
native log SHA-256
`898e51fd25cbc568f45dbe4ca5f6c94df3c8fc6d97e76374d80e44600336d873`.

The above is exact **core source-build protocol evidence** only. Qt compilation,
actual GUI interaction and source screenshot/installed signed candidate
acceptance were not executed in this run. The scope, platform and security
constraints and remaining visual/functional cases still apply; GD204 is not
declared formally complete.
