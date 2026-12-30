# GD031 strict staged-only first stash / keep-index

This is a narrow actual normal-binary operation (typed 480–482), not a
general ordinary `stash push` and not the synthetic exercise. It requires
an already trusted direct Linux current-main files-backend repository,
single branch, SHA-1 or SHA-256 exact bounded native DIRC v2 index, one to four
root regular tracked files, unchanged physical identities and strict minimal
configuration. The first stash ref and reflog must both be absent. No extra
untracked/ignored files, hooks, signing, alternate object stores, special
files, worktrees or unsupported metadata are accepted.

The entire raw index and all staged/live bytes are bound; live bytes and
modes must already match the staged entries. There must be a real staged
change against HEAD. This is exactly the subcase of native
`stash push --keep-index` needing no worktree cleanup. Any unstaged difference
is refused, never silently cleaned. The private candidate uses pinned native
`stash create` with the explicit author identity and message, verifies its
two parents (original HEAD, exact native index commit), index parent of
original HEAD, same WIP/index trees, and all stage member objects. Independent
old reachable-history, index and live restoration precedes any source write.
Original raw index is separately immutable and verified.

Only the newly reachable immutable object pack and explicit first
`refs/stash` publication are allowed. Native prepared absent-reference CAS
uses a separate native verification-only main/HEAD guard that is always
aborted, never committed, and a separate stash-only ref creation transaction.
It uses verified main/HEAD/stash lock identities, the exact index lease, native
Git digest, physical ref/reflog parent directories and before-image.
The new single reflog entry must be zero-old to exact candidate, the explicit
committer and native stash message. Existing HEAD/main reflog bytes and
physical identity are sealed into before/post fingerprints and rechecked
while guard locks are held and after abort; uncertain guard release remains
unknown pending exact read-only reconciliation. Native readback also checks exact stash
shape, source HEAD/index/live and original member identities. Receipt plan
domain and GDOS private vault are disjoint from commit/amend; the archive
format remains branch-ref-only and is not silently widened. Read-only recovery
verifies the same source/receipt; no automatic retry or repeated stash.
External winner, lost acknowledgement and post-publication uncertainty
are not treated as verified success.

The user-facing candidate, explicit confirmation and recovery are separate
from the preflight and synthetic stash exercise. The full GD031 and FLOW10
are not accepted: existing stash append/drop/apply, arbitrary unstaged
cleanup, untracked/ignored inclusion, switching with dirty worktrees,
platform-wide writes and permanent backup retention remain outside this
bounded profile. Only disposable generated repositories are used in tests.


Initial exact protocol test at ea01124: 4/5 passed; the positive stash
test detected a real collateral HEAD reflog entry from committing native
verify-main and create-stash together. This first source is not accepted.
Disposable dual-format native primitive tests established that the separate
prepare-only main verification guard plus stash-only create transaction,
followed by guard abort, creates the correct stash reflog while both prior
HEAD/main logs remain byte-for-byte unchanged. The original strong fixture
snapshot assertions are retained, not relaxed.

## Rebased shared reference safety

The first fixed stash-only transaction implementation remains isolated after
its aggregate resource-kill (no runtime acceptance). Rebased onto exact
wave15 `516b0dcfee13733f053072cffe4884b3bff26f2c77b8efcd4301f2e6b716b327`,
which already contains the actual dual-format validated shared branch/tag/
navigation reflog-safety source. Stash now uses its own dedicated single-ref
transaction and reuses the verified `PreparedStage` main/HEAD abort-only
guard and `RefLogSnapshot` proof. It does not change the shared tag/navigation
protocol or repeat original amend/audit patches. The native stash-only
transaction verifies exact new ref and one-entry reflog while the original
guard is still held, then releases the verify-only guard by successful
native abort. Root/main logs are sealed into the durable receipt observation,
so any old corruption or later divergence fails closed. Full positive and
negative normal product execution on this exact rebased source remains
pending.

A disposable native message probe also found that Git preserves repeated
ASCII spaces in the stash commit message but collapses them in the reflog
subject. This profile refuses consecutive ASCII spaces, controls,
leading/trailing whitespace and other unsupported message forms before
object/ref mutation, rather than permitting a publication whose exact
subject proof cannot succeed. Ordinary UTF-8 text (including Chinese) and
single spaces remain supported and were observed to preserve exact bytes.

## Exact actual normal-binary acceptance

Tested checkpoint `d910af65931685b9d3c76a3b7792ff5304832adde45414c87369dbbee073446f`.
Pinned normal Linux core with Git 2.56.1: focused `ordinary_first_stash`
integration tests **2 passed, 0 failed, 0 ignored**, 69.30s. Actual generated
ordinary repositories in both SHA-1 and SHA-256 prove the first staged-only
stash shape with old HEAD first parent, exact native index parent, identical
WIP/index trees, actual stash ref/reflog and native stash listing, independent
previous history/stage/live restoration, and exact original HEAD/main refs,
both pre-existing HEAD/main logs, raw staged index and live bytes. The
previously failing main/HEAD reflog regression now passes unchanged.
No-change, unstaged difference, ignored extra, unsupported repeated-space
message, orphan/existing/external winning stash and later HEAD/stash reflog
tamper are refused; duplicate confirmation and read-only restart recovery
do not create a second stash. This proves the bounded normal-binary operation,
not general stash application/unstaged cleanup or full FLOW10/GD031 formal
acceptance. Full integrated CI remains separate.
