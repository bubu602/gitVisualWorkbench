# Scoped app-owned tag and same-commit HEAD navigation (GD035–040)

After the independently backed owned branch-move lineage, normal core tags
241–246 support one lightweight and one unsigned annotated local tag, one
same-commit branch switch to the already verified owned branch, then one
same-commit detached HEAD at an owned tag. The explicitly named object is
always the exact verified current commit; different-tree checkout, stash,
force, tracking, remote tags, signing, hooks, arbitrary user-repository
enrollment and later repeated operations are not supported. The user can
inspect and confirm each separately. No working file, index, or existing
branch ref is overwritten or moved by these operations.

Original v1 manifest remains heads-only; the new receipt binds complete
sorted owned-tag metadata (name, object, peeled commit, annotation digest)
and full before/expected state, plus the exact immutable raw index backup
and explicitly named full branch+tag bundle. The independent restore imports
all listed refs and tag objects into fresh scratch and reads actual complete
refs, tag payloads, HEAD, index, worktree and commit back. Existing strict
restore profile is not widened. Lightweight tag creates only a native ref;
annotated tag validates the exact unsigned object in private storage with
Git mktag before one-time local source object materialization. The source
ref CAS is expected absent. Same-operation duplicate never gets a new permit.

The new typed receipt distinguishes both tag modes, switch and detach.
Existing v1 ledger Branch intent represents shared local reference mutation
for the two tag types; this is not a ledger schema migration that would
invalidate earlier durable tasks. Checkout uses dedicated Checkout intent.
All claim the common object/index/ref resources, hold the original owned
Store anchors, reverify durable backups and acquire native index exclusion.
Tag transactions verify current main, the other already-owned branch and
expected-absent tag under native prepared locks. Branch switch uses exact
native symref-update HEAD with expected old symbolic ref and destination
verify, and detach uses native no-deref HEAD expected-old commit plus
noncurrent branch and owned tag verifies. Git files backend cannot also
verify the currently checked-out ref in the same prepared transaction as
HEAD update because it would double-lock HEAD; the held HEAD/target locks,
source same-commit scope, full under-lock re-observation and readback do not
overwrite that old branch or working layers. A concurrent divergence is not
success. No broad external-writer or same-user hostile exclusion claim.
Do not retry publication on unknown results; only observation-based recovery.

The exact executable SHA check and private generated root remain required.
Linux pinned bootstrap tests are the intended evidence, not installed
Windows/macOS authorization or broad ordinary-repository release coverage.
The historical first/branch recovery routes continue to require their own
exact current state and fail closed after later navigation. New navigation
recovery reads the original physical enrollment, validates the generated
HEAD state and immutable receipt; no reusable permission is minted.
