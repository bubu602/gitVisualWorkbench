# GD229 / GD230 — Native controlled receiver policy
The separate sidebar entry **本地接收策略与版本变化** opens a fresh CoreClient.
The explicit consent creates a bounded private disposable source and bare receiver,
never accesses an ordinary repository, and never uses a URL, a transport helper,
a credential, a network connection, or caller-selected Git command/ref/OID.
An installation compile-time executable pin is required; the receive-pack child
Git lookup is restricted to a separately copied/attested exact executable.

1. The real pinned receiver accepts a generated initial pack and a fast-forward update.
2. A generated divergent candidate is rejected by native `receive.denyNonFastForwards=true`,
   observed via the actual report-status packet response (not predicted).
3. A later candidate descends from the actual advanced tip, but its request carries the
   stale reviewed old tip. The receiver rejects the compare-and-swap; no force option exists.
4. Native ref read and strict fsck independently verify the actual advanced tip after
   all attempts, alongside source byte seals. The fixed safe new-branch alternative
   `refs/heads/gitdock-review` is verified absent and previewed only, never created.
5. External authentication and real server policy remain unknown—not inferred from
   the generated local fixture. This does not enable general push or remote operations.

The fixture is temporary with no recovery write authority; closing/failure/cancel
does not trigger replay. An interrupted rehearsal produces no certified observation.
The typed IPC accepts only object format (SHA-1 or SHA-256) and explicit creation.
