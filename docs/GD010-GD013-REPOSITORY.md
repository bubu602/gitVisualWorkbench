# GD-010 / GD-013 — actual repository read-only foundations

Design baseline: original V3 PDF physical pages 51 and 54, plus GD-202. The
rendered references were consulted locally; no design image was duplicated
or treated as a runtime screenshot.

## GD-010 recent repositories

Only successful verified Open responses persist the canonical worktree root
and last-observed branch/type/sequence. The list distinguishes prior observations
and directory accessibility from live repository or remote synchronization.
Favorites and recents are local preferences, not repository mutation.
Stale directory entries expose explicit relocation and removal; relocation does
not replace the old path until the selected destination is trusted and actually
opened. Cancel leaves old records intact. Removing a record only deletes local
preference metadata. Opening a worktree with a real unfinished Git sequence
shows a separate GD-202 read-only context before the ordinary history page,
bound to actual root and Git metadata directory. Refresh reopens and rechecks.
No auto continuation, commit, push or data changes; new-window mode disabled
pending independent-session validation.

## GD-013 repository structure

Typed private query 111/112 uses fixed Git rev-parse arguments for actual
root, Git directory, common directory, per-worktree index path, primary object
directory, object format and ref storage backend. A missing/unsupported probe
is unknown, not guessed. Bare indexes are not applicable. Ref storage accepts
only Git's exact "files" or "reftable"; an old Git echoing the option must
not masquerade as support. No path is opened merely because it appears in a
registration. A linked selection requires explicit independent trust and an
exact registered key freshly returned by the fixed current worktree inventory,
then verifies that the selected path is the actual Git root sharing the current
common repository. The temporary observed context never replaces the current
repository session. Fixed fields and registration list are re-read before
return; UI binds response to generation, current page and expected tree.
Raw field display switches already-observed values, never reruns Git implicitly.
No arbitrary command execution, clone, network activity or repository writes.

Actual linked worktree and moved-directory Qt fixtures plus real paused rebase
are targeted for testing. This is still partial V3 implementation: full original
visual conformity, native installed three-platform evidence, exact formal
A/B/C and associated FLOW completion not yet claimed; GD-202 full step state
and real safe recovery actions remain gated, as do new-window and remote actions.
