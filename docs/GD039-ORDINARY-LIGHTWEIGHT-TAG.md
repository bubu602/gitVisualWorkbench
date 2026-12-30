# Strict ordinary lightweight tag — related GD039 and one-shot GD036-C

Canonical GD038 is detached checkout and GD040 is annotated tag creation; this lightweight-tag slice is related to GD039 tag management and the shared duplicate-confirmation semantics, not a substitute for either original page or its exact acceptance. No GD038 or GD040 criteria promotion.

Normal Open can plan an explicitly selected local lightweight tag for the
unchanged exact current main commit only. The new action pair is separate
from both ordinary branch creation and app-owned tag navigation; it shares
the existing fixed create-only protobuf shape but has a separate one-shot
context slot, separate action/response and domain-separated receipt. Branch
confirmation cannot authorize a tag, and any unrelated request retires the
old tag plan. Fresh consent selects an existing exact GDA and empty private
0700 vault, then a second explicit default-No confirmation.

The strict current ordinary branch gate is retained: build-pinned private
native Git, canonical direct Linux files repository, current single loose
main, exact full raw index + working/object/image comparison and independent
durable GDA restore, no current HEAD/main reflog, unsupported hooks/config,
packed refs or linked modes. The tag namespace must already exist and be
empty, including no prior tag log. No annotations, object creation, signing,
arbitrary historical target, checkout, overwriting, deletion, remote operation
or generic command is added.

The tag-specific native gate prepares a separate main/HEAD verify-only
transaction and the absent-only native `create refs/tags/<name> <current>`
mutation. The raw index lock and both native ref-lock groups stay held while
the caller compares the complete original physical source image with only
those exact locks excluded. The verify-only transaction always aborts; it is
never committed. New tag is the sole permitted snapshot delta; the actual
native tag ref bytes and independent durable receipt must agree before
recording Completed; otherwise a claimed transaction is Unknown, never
retried or automatically rolled back. The private ledger uses existing
'branch' intent for ref-only actions, with distinct tag domain in plan digest.
No broader trust or arbitrary same-UID adversarial filesystem CAS is claimed.

Native test source:
`ordinary_branch::ordinary_lightweight_tag_actual_gda_bound_decline_cross_scope_stale_and_single_use_dual_format`
checks both SHA formats, actual GDA, explicit decline/no replay, branch-vs-tag
separation, foreign lock and different external tag winner, exact new tag
only, actual native ref/object type, durable SQLite Completed count one and
restart/replay refusal. Existing branch tests remain regression-required.
A standalone actual Git 2.56.1 two-format primitive smoke passed 2/2:
native main/HEAD verify prepare, separate absent tag prepare/commit,
guard abort, exact complete byte snapshot except one tag, duplicate create
refusal. This is not a full product IPC run. Qt source exposes separate
lightweight tag choice via actual tag draft; no formal visual/install claim.

Actual exact normal product dual-format IPC test passed on `160d86c79fef12e0bcc910ff4df51cb488e42f7ce239eca679335bb4bfa44133` with mandatory pinned Git 2.56.1, pinned native core SHA-256 `ca3ee98d01db51d9ae02ef65180ba104d044130277fd0001f73f4f15d436ff7e`, protocol harness SHA-256 `facb54b616743c17d05283b59cfba41b5bc88bd17aba07e1ad31e301818aa8c6`. Actual GD039-related lightweight tag ref/object and replay safety evidence; no exact GD038/GD040 promotion or native Qt/installation proof.
