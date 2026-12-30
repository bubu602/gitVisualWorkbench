# GD-042 scoped exact inverse commit

A separate app-owned workflow may reverse the last independently backed
born child, before any later branch/tag/navigation. This is a real new
single-parent inverse commit, not an amend, reset, branch movement to the
old commit, or metadata-only commit. The original first commit and child
remain in history. Only the last owned child with exactly one verified
owned root parent and one fixed regular UTF-8 draft file is eligible.
No arbitrary revision, merge, conflict sequencer, user repository, hook,
signature, force, worktree rewrite or remote operation is enabled.

Tags 271–273 plan, explicitly confirm and observation-only recover each
phase, staged inverse and new inverse commit. The native adapter verifies
actual raw current commit and exact parent identity/author/committer/tree,
reads the parent's sole draft blob, independently generates the complete
selected inverse native index and checks its exact blob ID. Full v1 history,
staged/worktree bytes and original raw index are archived, independently
restored and checked before the receipt can be confirmed. Original current
raw index digest and expected new raw index are bound; native index.lock
publication uses the existing expected-old HEAD/ref-verify coordinator.
The working file and HEAD are unchanged during this first phase.

The next explicit plan requires the exact completed revert-stage receipt
and readback. It independently verifies the original owned child and
parent again, derives the candidate tree from the staged inverse, and
requires it to equal the parent's exact original tree (not the child
tree). The new commit has the current child as its one exact parent and
fixed owned identity; its message begins with Revert and the entire
original child OID, optionally followed by a user reason. The precommit
staged state receives a distinct complete independent logical backup and
immutable exact raw index record. Only one verified native expected-old
publication follows the separate confirmation, holding native index/HEAD/ref
locks. Readback verifies the new exact commit, tree, original live file and
stage state. Lost reply can only be reconciled against persisted evidence.

Original owned Store anchors, historical original stage/commit records and
the revert-stage anchor are retained throughout the relevant operations.
Earlier original receipts may be historical/stale after the new inverse
commit; they are never silently reused or replayed. Ordinary user sources
remain fail-closed, no generalized cherry-pick/reset/merge. Linux pinned
generated-workspace evidence is not installed cross-platform authorization
or full GD-042 acceptance.
