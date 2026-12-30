# Application-owned selected-content follow-up

A completed first-commit opaque application-owned enrollment may receive a
single selected-content staging operation and a separate subsequent born
commit. This is not ordinary repository enrollment or permission to mutate
a user repository. No user-supplied path, filename, ref, Git args, hook,
signing command, network, arbitrary executable, or recovery retry.

Tags 171 and 172 use the normal core only when no ordinary repository is
open and the exact installation bootstrap executable SHA256 is pinned.
The first record's durable Store lock is held throughout preparation and
confirmation; the second operation also holds the stage Store lock. Existing
first-commit code is not widened. The new dialogs use a fresh core session.
Ordinary installed builds without a pin and unsupported platforms fail
closed. Temporary OS storage may be cleaned; formal installation
attestation and an approved durable application state parent remain gates.

Workflow:

1. Enter a proposed change to the single owned UTF-8 draft. This is a
   proposal, not a worktree edit. Preview returns bounded stable LCS
   edit IDs, masked presentation rows, and exact preview context seal.
   Choose additions/deletions; plan binds the source image, input bytes,
   generation and exact selected IDs. No implicit whole-file fallback.
2. Build a new native raw index in separately initialized Git scratch,
   compare exact indexed object, build v1 history bundle archive of original
   born state and all staged/worktree bytes, independently restore and read
   back exact original history, commit stamp, staged and working layers;
   store immutable backup and receipt. Show candidate, require exact
   one-shot explicit confirmation.
3. Claim durable stage task, acquire exclusive native index.lock and use
   Git's native expected-old verify transaction to hold both HEAD and ref
   locks. Re-read entire source image under locks. Git writes the proposed
   blob; app publishes only Git-produced exact raw index bytes via fsynced
   native index.lock and atomic same-dir replacement. HEAD and worktree
   remain unchanged. Lost response may only reconcile from persisted receipt.
4. The separate commit plan requires the exact completed stage receipt and
   its actual readback. In independent Git scratch, import and verify
   current born history, construct the exact staged tree and child commit
   with one exact old parent, fixed owned identity and user message. Back up
   and independently restore the staged born repository again. Verify
   staged tree, old stamp, full archive and new durable receipt before
   showing candidate and requesting explicit confirmation.
5. Claim separate commit task. Hold native index.lock and prepared expected-
   old ref transaction locks; re-observe source and candidate tree, import
   exact Git-created candidate objects, publish CAS and re-read all layers.
   Never retry ambiguous publication or restore automatically. The earlier
   stage receipt is an intermediate state, not a promise that it remains
   current after the subsequent commit. Final commit receipt can be
   observation-only recovered using the opaque workspace ID.

The source profile is deliberately tiny, Unix-only bootstrap, a private
owned directory with one regular draft file, ordinary files ref backend and
strict physical identities. Same-user hostile races, platform ACL/reparse
and mount namespace attack surfaces, installation signing, arbitrary user
repository ancestry, ordinary worktree edits, hooks, signatures, remote
operations, arbitrary branch or repeated operations are not enabled by this
milestone. A partial stage/commit sequence is never reported as an atomic
multi-resource transaction.

Raw-index durability hardening: stage and born receipts v2 additionally bind
the exact original raw index digest as a separate immutable Backup record
in the same protected Store. The actual raw bytes are read back before
confirmation, under transaction locks, and during recovery/status.
Receipts v1 and enrollment v1 are refused rather than migrated or replayed.
