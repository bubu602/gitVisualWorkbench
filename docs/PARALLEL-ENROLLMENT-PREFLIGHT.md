# Existing-repository write enrollment preflight (not authorization)

Tag 170 is a read-only diagnostic on the already-opened, trusted repository
context. It does not create an enrollment token, persist secrets, invoke Git,
acquire a repository lock or expose raw config/index contents or their digest.
Linux-only initial profile: ordinary, same Git/common directory, canonical
root, attached loose branch, owner-owned same-device and same-mount metadata,
no group/other writable entries, symlinks, hardlinked files, special files,
external locks, alternate objects, packed refs, split/promisor indices or
sequencer state. It scans at most 8,192 metadata entries / depth 16; config
64KiB, index 32MiB. Exact raw HEAD/config/index/loose-tip bytes and directory
and file metadata are compared in two independent observations. No object
content integrity or effective configuration assertion is made. Unknown
config grammar and hooks (including samples) fail conservatively. Windows
and macOS are explicitly unsupported for this initial structural preflight.

A structural candidate is not permission to write or a durable identity
credential. The two observations do not exclude a same-user hostile process,
A-B-A replacement, future external writers, noncooperating editors,
configuration semantics, filesystem/network failures, mount namespace
changes, or worktree attributes/filters. No existing-repository mutation
entry is enabled. A preflight result must not be reused as a write token.

## Required future durable enrollment and transaction gates

1. Explicit user-selected repository and narrowly scoped intent; a verified
   shipped native executable and its runtime/linker dependencies; stable
   non-attacker-writable application state root and OS installation trust;
   sibling paths never derived from unvalidated text.
2. Capture root, Git/common dir, refs backend, object and index identity,
   raw branch and expected old (or expected absent), complete raw config
   policy and object/index/worktree observations. Pin OS-level handle and
   physical identities during acquisition; support only reviewed local FS.
3. Durable private enrollment record (version, physical identities, policy,
   exact immutable operation scope, independent integrity), protected with
   authenticated OS account binding; invalidation/revocation and migration.
   Never silently grant broad capability, accept shared/linked repos, or
   trust a path on reopen. Use OS-native reparse/ACL and mount checks.
4. An operation-specific, bounded, independently verified backup of exact
   original layers, restore to a freshly allocated repository and re-read
   all state. Store immutable evidence + durable readback receipt before
   crossing any irreversible boundary. A restore receipt alone is not
   authority to mutate.
5. Recheck entire observed scope under the required native ordered locks.
   Native expected-old or expected-absent compare-and-swap ref transaction;
   index native lock expected raw bytes and exact replacement if in scope.
   External writers must be blocked or detected; never clear their locks.
   Same-user malicious mutation needs separate threat mitigation.
6. One-time exact operation confirmation and durable claimed task ledger;
   replay and ambiguous/lost responses only reconcile exact verified state.
   Reopen independently, observe all layers and exact resulting commit/ref,
   bind durable publication receipt; preserve uncertainty on ambiguous state.
7. Dual object formats and platform-native crash/lock/fault/race tests,
   formal threat review and signed installation verification before enabling
   any ordinary repository live write. Missing guarantees fail closed.

These conditions are future safety gates, not assertions of completed screening
or existing repository enrollment. The separate application-owned runtime
continues to use exact executable SHA checks and is not widened by this route.
