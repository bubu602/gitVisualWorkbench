# GD048 / GD230 — Existing candidate, different selected HEAD

A narrow additional ref-only path, offered only after actual controlled-local
advertisement/private pack verification and evidence that the candidate is
already a commit in the selected source. Missing candidate goes to the separate
controlled import review. Incomplete/corrupt closure or unsupported source
layout does not authorize a plan.

The previous source gates remain: exact direct config (one controlled enrolled
local receiver), ordinary in-place .git, fixed main HEAD, reflogs explicitly
off, no alternate/ref replacement/include/helper/network or ordinary remote
URL authority. The candidate may now differ from the selected local HEAD.
The independently approved source-external vault stores a separate V3 receipt
binding the exact pinned source HEAD, actual candidate, receiver and complete
anchored object layout seal, and the precise absent/old tracking backup.
V1/V2 receipt encoding is unchanged. There is no object write, import, HEAD,
index, config or working-tree write; only the fixed tracking ref is eligible.

For V3 the native source is read under its strict object layout (same-mount,
nofollow, bounded complete loose and pack/index/rev names). The actual source
candidate pack is independently strict-indexed, fscked and read back privately;
where an old tracking tip exists native Git verifies a genuine fast-forward.
The process has no external helpers, lazy fetch, or network. The same anchored
object seal and actual source closure are checked at preparation, confirmation,
publication and restart. Under the native Git tracking lock the expected old
ref, pinned source HEAD, config, directory anchors and object seal must match.
No-replace creation or expected-old fast-forward remains the only mutation.
An ambiguous interruption stays Unknown; recheck is read-only and can never
replay a confirmation or independently repair objects.

The Qt dialog shows source HEAD separately from candidate and explicitly says
the candidate is already present and no object import occurs. An independent
explicit vault consent and confirmation are required, as before.

Concurrency hardening: readback repeats the complete scene after native closure
and ref verification. For controlled missing-object import, the exact new
pack/index and full object-layout seal are checked under the native tracking
lock, before CAS. Final verification repeats source-native closure, exact
material and scene; observed changes remain Unknown, never replay/rollback.
