# Application-owned non-current branch reference create/move

Only an opaque, fully completed owned first→selected-stage→born-commit
lineage is eligible, under the exact build-pinned native executable.
Tags 200–202 implement separate plan/confirm/recover, not an ordinary
repository command. One new short ASCII leaf local reference at exact
verified main commit, followed by one optional ref-only move. A current
branch, case collision, hierarchy, external target, duplicate name, foreign
lock, unsupported config or reflog history is refused. No checkout,
network, force, tracking config edits or ordinary repository enrollment.

The ref-only profile explicitly does not migrate reflog history; create
uses native Git with core.logAllRefUpdates=false and requires there was
no old or prospective branch reflog. The rename requires that newly
created non-current branch still exactly matches its durable receipt and
that no such reflog exists, so no reflog history is lost. Full Git branch
rename with tracking/reflog/current branch/worktree behavior remains
outside scope.

The shared branch coordinator's v2 receipt binds prior physical/logical
state, target object and expected outcome plus the independently read-back
v1 history bundle archive and exact original raw index Backup record.
The legacy fixture-only v1 receipt is not accepted by this runtime.
Preparation restores to a fresh private repository and independently reads
back full refs, index, worktree, target and original history. Confirm claims
durable one-shot ledger task. Native expected-old main verify and expected-
absent create, optional old ref expected-value delete, all prepare together
under native HEAD/main/old/new locks (and packed-refs lock for delete) plus
index exclusion. Full state is re-read under prepared locks. Commit once,
re-observe all actual layers; lost/unknown result only reconciled by readback.
No retry, rollback or lock deletion on uncertainty.

The normal core continues to deny the route for an ordinary opened
repository or unpinned executable. Current owned bootstrap temporary
storage/installation and same-user hostile-race assumptions remain as
documented; this is not general production authorization or complete
formal ordinary-branch acceptance.
