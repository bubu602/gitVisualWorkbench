# GD008-B: actual dirty-start blocker review

Original design physical page 49, SPEC GD008-B: dirty worktree cannot safely
be saved; stay at the original starting point, show blocking files, preserve
selected good/bad. The old boundary screen showed only generic unknown
worktree state and a disabled start. That did not identify the files.

The native boundary dialog now offers a separate explicit read-only review
of the selected save scope. The same existing private native bisect graph
query validates the exact full good/bad commit IDs and ancestor relation.
Only this separately requested review may additionally capture actual HEAD
versus index with existing private staged snapshot/rechecks. On the existing
strict, attested direct Linux raw status profile, it may additionally call
the bounded ordinary batch raw scan with explicit blocking-path disclosure.
This reuses the existing fixed Git/private index/anchored nofollow reads;
no ambient status execution, checkout, stash, bisect start or test command.
The original staged/modified/missing/untracked counts now have corresponding
actual unique raw path identities and flags from the same independently
rechecked observation; regular startup batch queries remain counts-only.
If both index and raw evidence exist, require exact staged key agreement.

The exact response scope and generation are checked before displaying the
same boundary screen with real blocker paths. Both full selected IDs remain
unchanged. Start is explicitly blocked; the clipboard remains text-only.
Stale or canceled results cannot furnish a new observation; unsupported raw
profiles visibly report unstaged/untracked unknown (the staged observation
remains independent). Even an empty observed scope does not imply safe save
or cleanliness: ignored files are not checked. Cancel/reopen retains exact
bounds in the same generation without reusing prior worktree proof. Changing
a bound invalidates the table immediately. Graph-only candidate calculation
remains available and does not scan or mutate the worktree; it is not actual
bisect execution.

Source tests add SHA-1/SHA-256 actual staged/live dirty files, real explicit
native index receipt and UI blocker table, clipboard and exact retained
boundaries, no extra query or native session, source HEAD/branch/index/log/
config/worktree preserved. The strict native batch fixture now asserts
actual staged+modified/missing/untracked path rows and count-only opt-out.
Capture GD-008-dirty-blocked-start is optional actual native source rendering
only after real assertions. This commit is source-only, not yet native tested;
no installed/formal claim. GD008-A actual checkout/start, GD008-C actual
running session recovery, and unsupported platform live/untracked scanning
remain incomplete.
