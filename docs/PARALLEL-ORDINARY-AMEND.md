# GD024 bounded ordinary message amendment

This is a separate normal-binary typed capability (450–452). It is not the
generic amend draft, not the normal staged-content commit, and not an owned
fixture-only command. The strict Linux direct normal repository gate is unchanged:
one local main, flat bounded existing root regular files, exact SHA-1/SHA-256 DIRC
v2 raw bytes, minimal repository config, no hooks, no unsupported metadata,
physical source identities, build-pinned Git, explicit trusted Open.

The amend profile requires an existing unsigned commit with a root or a single
parent and no extra commit headers. The exact old tree and raw parent header
are retained; new message must differ. The explicitly supplied author/committer
identity and current UTC date replace those fields. There is no signature
regeneration. This is a history rewrite, not an append.

The existing staged tree is reconstructed from copied raw index and staged
objects and independently restored along with live bytes and reachable old
history. The amend candidate uses the old HEAD tree, not the staged tree.
The source index bytes, inode, worktree members, permissions and staged data
remain unchanged. The native prepared expected-old update-ref CAS holds the
source index lease and native main/HEAD locks; verified immutable object
publication never authorizes arbitrary Git commands. Each request requires a
separate explicit plan/confirm, opaque separate GDOA vault, exact receipt and
challenge, no automatic retry, read-only recovery. Uncertainty is not success.

Only existing direct Linux main repositories whose old tree and full raw index
fit the same narrow flat bounded profile are supported. Shared-history impact
cannot be established without remote checks; this operation does not contact
the network. Reflog-only/unreachable history is not archived and the current
private temporary-root vault is not a permanent cross-platform retention
policy. General amend staged-content selection, merge commits, signed commits,
hooks, complex repository configuration, Windows/macOS native write capability,
remote histories and full GD024 formal visual/flow acceptance remain out of
scope.

## Verified execution evidence

Exact implementation/test commit `e49093e61122d9bc02be1c0f8e41c1c84cfa507a3e55ba60650911e6047aa806`.
Pinned normal Linux executable integration target `ordinary_born_runtime`:
3 passed, 0 failed, 0 ignored (76.73s). The amend test exercised four
fresh disposable ordinary repositories (both SHA formats, both root and
single-parent old commits): exact original tree/parent count and identity,
new message, raw index and staged/live preservation, old commit restored
from the independent bundle, false confirmation rejected, completed
receipt replay without a second mutation, restart/read-only recovery and
cross-profile recovery refusal. Existing actual born positive and
foreign-lock/inode/live/external-winner refusal tests also passed. Generated
Qt protobuf plus focused OwnedFirstDialog.cpp syntax passed; no integrated
Qt runtime or Windows/macOS write acceptance claimed.
