# GD048 / GD230 — Existing ordinary tracking tip, strict fast-forward
The narrowly approved ordinary source capability now supports an existing
loose tracking tip as well as the original absent-only case. The source must
still satisfy the exact direct config, same-mount anchored directory layout,
reflog-off and enrolled controlled receiver constraints. The currently selected
local HEAD already contains the actual advertised remote candidate. There is
no object import, force, deletion, configuration/HEAD/index/worktree change.

For an existing ref, preparation captures the exact canonical old OID bytes,
mode, inode, device and change timestamps. The local candidate closure is
copied only to a private disposable receiver, strictly indexed and fsck-verified.
Native Git independently proves merge-base equals old and left/right counts
are 0 / positive. Equal, missing, divergent, unrelated or non-fast-forward
old tips fail closed; they never create a publication plan. The current
controlled receiver can have a verified later commit, but must retain original
registered directory/metadata identity and actual verified candidate tip.

The approved vault stores an immutable V2 receipt and old-ref byte backup
(before confirmation); V1 absence receipts remain compatible. The confirmation
dialog displays the exact previous OID, actual FF evidence, fixed ref name and
new candidate. A fresh one-time challenge is required. Confirmation rechecks
the old-ref observation, source config and HEAD, receiver bytes and actual
candidate closure/ancestry before claiming the durable task.

Under the native Git-compatible exclusive lock name, the anchored writer
rechecks old bytes and inode/mode/timestamps immediately before atomic
lockfile rename. This is the standard cooperative Git lockfile CAS semantics;
the absent-only path retains the stronger atomic no-replace link. Existing
ref mode is preserved. Cooperative concurrent Git writers are fenced; an
uncooperative same-user raw filesystem writer is outside Git lock guarantees.
Independent pinned native show-ref verifies the actual new OID. Any ambiguous
interrupt is Unknown; readback never retries or rolls back a changed ref.
