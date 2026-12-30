# GD035 selected branch details and occupied-worktree safe action

GD035-A/B/C are selected detail and occupancy cases, not a general checkout.
New typed 878/879 binds the exact opened tree/current full HEAD and selected
full local ref + full OID, including distinct current/selected branch.
Selection changes details only and never performs a switch, reset, stash,
rename, delete, checkout or network request. Existing strict same-tip writer
gates remain unchanged. Different-tip/tree source checkout/stash-and-switch
still needs a separately verified source file/index/ref transaction and
independent multi-tip durable backup; a symbolic HEAD update alone must not
be used to generalize that write. The previous same-tip GDA adapter restores
only the same exact OID in both refs; it is not a proof for differing tips.

Direct bounded source physical identity, current HEAD/direct refs including
packed/direct selected refs, source config, physical raw index, bounded source
object files and actual complete native registered worktree inventory are
rechecked. Unborn/shallow/sequence/redirected or alternate/grafted/replaced
history, unverified refs, truncated branch/occupancy list and foreign locks
refuse rather than invent values. The existing fixed local native worktree
inventory runs read-only; no listed external worktree path is opened by the
selection action. All graph work uses separate complete bounded copied native
object store, no source alternate/config/index/worktree. Actual native
rev-list exact selected-vs-current counts, actual latest selected commit time
and redacted subject are shown.

For exactly configured local upstream (branch.remote=.) or ordinary
single canonical remote.<name>.fetch=+refs/heads/*:refs/remotes/<name>/*
(with/without force marker) and one exact merge branch, inspect actual
direct local ref. Independently bind only the two exact refs and selected
verified config keys to the private native namespace and verify Git
for-each-ref upstream mapping and rev-list ahead/behind. Missing, no config
and unsupported/multiple/symbolic/custom mappings are distinct. No remote
URL is read as a destination or used; all graph counts are against local
observations, last successful fetch is explicitly unknown. Do not equate a
tracking ref timestamp or latest commit time with fetch time.

Qt actual branch list selection refreshes only the selected details; current
branch styled separately. Exact request/generation + current selection/tree/
HEAD binds result, previous response cannot overwrite new choice; rapid
selection replaces queued request with latest. Existing same-tip ref-only
rename/delete/switch controls now also require current selected detail with
no other registered occupancy, still subject to their original full native
confirmation/backup/stale gates when invoked. Occupied path list displays
actual native registration. Explicit "open worktree" chooses an existing
eligible unlocked/nonprunable registered path, asks trust consent, and uses
the existing verified worktree opening gateway with optional new exact
expected selected branch/OID. The gateway now refuses if that bound branch
or tip no longer occupies the chosen registration; existing unscoped
inventory-opening callers remain unchanged. No source path switch occurs on
selection or consent cancellation.

## Evidence

Disposable native primitive 4/4 (SHA1/SHA256 × free/actual occupied linked
branch): independent private native selected-vs-current divergent 1/1 and
local upstream 1/0 graph counts, native exact for-each-ref upstream mapping,
actual external fixture native worktree registration and complete source
snapshot unchanged. Product test source
branch_selection::actual_selected_noncurrent_branch_local_upstream_occupancy_and_stale_both_formats
covers actual selected/current/unknown fetch, nonstandard upstream, wrong
selection/context, real moved ref, foreign lock, actual linked occupancy,
stale expected registered branch/tip refusal and actual explicit eligible
registered worktree open, with complete source and linked fixture snapshots.
Qt test branchSelectionActualOccupiedDetailNoSwitch two hash rows drives
actual selected occupied detail, native tracking comparison, disabled
switch/delete, rapid selection and explicit canceled worktree trust
dialog; optional source-built GD-035 capture. Schema/diff pass. Exact new
native and Qt execution remain pending; no installed or GD037 complete
stash-and-switch claim.
