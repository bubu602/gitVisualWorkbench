# FLOW-07 in-app hard reset: production publication gate

Source review: `c1e490cff62271de0575f380bfcb357067999c7f3eaaed86a139386daa03fa76`.
This is a design/safety review, not an executor or additional runtime acceptance.
The exact existing dual-format FLOW-07 external-actor protocol fixture is
recorded in [flow07-external-reset-restore.md](flow07-external-reset-restore.md).
The canonical FLOW-07 row requires an actual confirmed reset of the original
directory with staged, unstaged, and same-name untracked content at risk, then
independent restoration in a new directory/branch. Newly added covered files
must invalidate the previous confirmation and interrupted restore must retain
the archive and remaining copies.

## Existing usable evidence and missing authority

* GD043's fixed HEAD→target comparison is read-only. The disabled write
  control must stay disabled: path overlap is not an inventory of live files.
* GD210 private capture/restoration and GD211 durable new-only GDA publication
  independently verify actual original logical index, raw physical index,
  worktree bytes/modes, and bounded old/target history. The archive fingerprint
  binds the source tree, selected commits, copied index snapshot, and captured
  live paths (including ignored untracked content). The archive reconstructs
  the **current** branch/history scope, not a general filesystem snapshot or
  all refs/reflogs; the recovered logical index is separate from the retained
  raw-index archive. It is a recovery asset, never an execution permit.
* GD212 `reset_rehearsal/readback.rs` reads only a strict direct Linux
  `refs/heads/main` source, checks local config, attribute absence, source
  identity, archive identity and private reset expectations; its one-shot
  observation matches actual old→target HEAD and branch log append, ORIG_HEAD,
  source index and live paths. It does not identify a command's actor or
  authorize writes. The result's `app_source_reset_executed` stays false.
* GD213/214 `backup_restore_destination` publishes to an absent independently
  selected directory, with new-only staging and independent readback; it
  cannot safely replace an existing source directory. Its named recovery
  branch and retained raw archive do not authorize rolling back the old root.

## Why neither native Git nor existing Linux locks close the gap

A pinned Git executable plus a fresh archive and exact typed branch confirmation
would still be insufficient. Holding the current Git index lock and prepared
HEAD/ref locks fences cooperating Git operations, but does not prevent an
editor, filesystem operation, or other process from modifying a root path or
adding a new collision. Native hard reset acquires its own locks and updates
working files, index, tip, ORIG_HEAD and logs at distinct times; invoking it
while our locks are held is not a solution, and releasing them opens a race.

The existing ordinary source writer for a missing selected file safely uses a
new-only publication; it never overwrites an occupied path. For occupied
working paths, the ordinary Linux pathname operations do not give an atomic
"replace/delete iff this exact inode AND content/mode/stamp still match"
operation. An immediate observation followed by rename, exchange, unlink or
open/truncate leaves a race. An already-open handle keeps an inode referenced
but cannot prevent a new path binding or another writable handle. Exchange
can retain the displaced inode but is not conditional; exchanging back could
overwrite another external change. Directory rename/exchange similarly moves
the source/metadata subtree and breaks its identity and open-handle behavior.

A backup verified before confirmation does not include a racing later edit.
Post-publication detection/Unknown cannot retroactively protect these bytes.
A journal and staged files on their own do not make a multi-file Git reset
atomic or make destructive rollback safe. Never implement rollback by
automatically issuing another reset, copying archived bytes over live paths,
or restoring earlier raw index/ref bytes over subsequent user changes.

## Smallest safe future transaction design (not yet available)

1. Keep a strict typed profile, independent of the observation action. Bind
   canonical direct source root, common and metadata identities/mount IDs,
   pinned Git installation, exact symbolic HEAD and loose branch old OID,
   immutable target commit and complete target tree, complete raw index and
   stage-0 catalog, config/attributes/sequence/locks, all potentially affected
   paths and both missing and present observations, all untracked/ignored risk
   paths, and required ref/reflog/ORIG_HEAD before-state. Reject unsupported
   nested paths, links, aliases, sparse/split/special index, filters/attributes,
   hooks, submodules, nested mount and other profiles. No ambient selection.
2. Independently recover the **actual** durable original image and compare to
   the complete fresh before-state. Generate target index and target content
   in a separate private repo from actual objects; independently validate
   every staged object, raw candidate index, exact target mode/path/content,
   preserved unrelated files, removed paths, and planned ref/log delta. Keep
   immutable source/target/backup digests and physically anchored identities.
3. Before any source publication, durably persist a new, explicit, single-use
   typed confirmation and operation journal under a separately selected
   protected vault. Confirm exact branch name, old/target OIDs, complete
   affected paths, original archive digest and risk actions. Generation,
   change of context, expiration, cancel, changed source or duplicate use
   invalidate authority. A durable state machine records requested/prepared/
   publication-possible, completed/unknown, and per-resource evidence.
4. Require a real kernel/filesystem or managed-workspace mechanism to guarantee
   exclusion of all competing writes to the relevant worktree bindings and
   file contents throughout the critical phase (not merely an advisory lock),
   or a verified conditional publication for each individual existing path
   with lossless retained old and competing data. No such production primitive
   is currently implemented. **Do not proceed if this condition is not met.**
   Given that primitive, retain each old byte/mode/image before publication;
   use the existing exact expected-old index and prepared ref publication
   logic only after independently proving its eligibility under the same held
   authority. New-only paths require atomic no-replacement. For removed paths
   use a verified conditional retention operation, not unconditional unlink.
   Include exact ORIG_HEAD and log semantics in the publication contract.
5. Cancellation before possible publication aborts; after possible publication
   reconcile authoritative readback independently with a non-canceled bounded
   query. No automatic replay or rollback. Mark completed only with full
   target HEAD/ref, index, worktree path/mode/bytes, preserved unrelated data,
   expected Git metadata changes, retained archive/journal and verified
   post-state. Partial/interrupted state is Unknown and exposes retained
   recovery assets. Recover only into a separate new destination unless a
   fresh specifically authorized safe transaction proves the current state
   still permits a conditional restoration.

A distinct future ref-only action could be considered when the preexisting
source index and **all** working paths already exactly equal the selected
immutable target and there is no worktree change, with strict ref-CAS,
reflog/ORIG_HEAD semantics and durable independent recoverability. It is not a
hard reset; it cannot exercise FLOW-07's three at-risk categories. The existing
ref-only branch primitives also intentionally reject profiles with existing
reflogs. Do not broaden or rename those writers to create the appearance of
support for hard reset.

## Required acceptance before enabling the production control

Actual dual-SHA normal disposable source tests must include the complete
canonical FLOW-07 chain through real app confirmation/execution, with separate
staged/unstaged/colliding and unrelated untracked path data; original mode and
raw-index evidence; branch and target mismatch refusal; an addition or edit
between archive and confirm and between final proof and each publication
point; directory/file identity swaps, held locks, unsupported metadata and
permissions; interruption before/after every publication boundary; retained
racing bytes and no blind rollback/replay; valid independent restoration into
a new directory; real Qt route/consent, successful and Unknown receipts, and
installed platform acceptance. File-lock cooperation or shell-only fixture
actions cannot satisfy the concurrency acceptance.

Until the worktree authority and interrupted-publication contract exist, retain
the original external-observation / independent-restore workflow, truthful
partial FLOW-07 release status, and disabled GD043 hard-reset mutation. No new
IPC tags, production executor or release gate promotion are added by this
review.

## Alternative: retain old root and atomically exchange directory names

A separately generated and fully verified target sibling, exchanged with the
old root using Linux `renameat2(..., RENAME_EXCHANGE)`, would make the two
**namespace names** change atomically. The old directory is not destroyed, so
its preexisting file descriptors and current working directories continue to
refer to the retained old inode. This is materially different from operating
on the original Git repository in place. It is not an ordinary hard reset.

A small disposable Linux syscall experiment (no GitDock build and no actual
user data) demonstrated three relevant properties:

* After exchange the original pathname has the prepared directory inode; the
  sibling pathname has the original inode. Existing old file and directory
  descriptors still write the retained original. A subsequent absolute
  pathname lookup writes the replacement instead.
* Retaining the old inode therefore protects writes to existing descriptors
  from an overwrite by this operation, but splits old and new consumers.
  Editors often save via temporary-file rename / absolute pathname; a Git
  process might use its existing cwd and separately cached absolute metadata
  paths. Neither is constrained to the retained image. The original archive
  is still the pre-confirmation observation, not a freeze of the retained
  directory's later contents.
* Substituting a foreign directory at the source name **after** successful
  identity observation and **before** the exchange caused the exchange to
  move that foreign directory too. The syscall has no expected-old-inode
  compare-and-swap operand for either entry. Unlike RENAME_NOREPLACE, both
  destinations must already exist; pinning the parent directory descriptor and
  comparing entry identities before the syscall do not close this race.

Additional blockers for ordinary Git repositories:

* Source root/metadata/common identities necessarily change at the original
  path; current GitDock context and tree/receipt scopes must be invalidated.
  Existing worktree registration, open IDEs, shells, absolute hooks/config
  paths, file watchers and other processes can now point at different
  repositories. Restricting to standalone/no-other-worktree does not close
  this split. The original FLOW-07 expects continued semantics of the
  original directory and branch, not merely reusing its pathname.
* Current GDA restores current branch and old/target history; it does not
  reproduce all original repository metadata, arbitrary refs, reflogs,
  remotes, local config, links, object packs and ancillary state. A new
  prepared target built from it would not preserve ordinary hard-reset
  semantics even with the same branch name. A whole-repository clone/copy
  also requires a coherent source snapshot and private validation; it must
  preserve unrelated untracked content, actual metadata and expected reset
  logs rather than silently dropping/recreating them. Source mount roots,
  nested mounts, linked worktrees, parent/ancestor path relocation and
  nonregular entries remain unsupported.
* An owned non-group-writable parent is not an exclusive namespace: an
  ordinary same-UID process can rename either name. A parent fd pins the
  directory, not the two entries, and can continue naming a directory which
  has itself moved away from the path the operator confirmed. Recheck both
  names, anchored parent and path after publication cannot erase an
  unauthorized foreign-directory move. A foreign substitution cannot be
  automatically "exchanged back", because that second exchange is also
  unconditional.
* Atomic namespace visibility is not crash durability. Even in an
  independently enforced exclusive parent, prepare and fsync candidate
  files/directories, retain and verify archive, persist an intent journal
  with both anchored names and physical identities, fsync the journal,
  exchange once, then fsync parent and record independently verified actual
  bindings. A crash before durable terminal receipt must be reconciled
  against both exact identities, including old retained original and
  target, not automatically replayed; exchange is its own inverse. If
  either identity/name is missing, moved, replaced, or ambiguous, preserve
  all visible assets and report Unknown. Never automatically delete the
  retained old directory or claim that post-exchange foreign edits were
  included in the prior immutable backup.

A permissible distinct user-visible feature is **"Create an independent
target-version repository; keep current repository unchanged"**, using the
already established GD213 new-only destination pattern: actual immutable
target and verified bounded history, actual clean target index/worktree
plus explicitly selected preserved data, separate protected archive, absent
non-source output, no overwrite, independent identity/target verification,
and explicit fresh Open of the new repository. It is not the original
FLOW-07 same-source hard reset. A future managed-workspace version switch
could be designed only when exclusive namespace control is enforced by a
separate trusted workspace authority (not user-writable ordinary directory),
all consumers use the managed model, the entire old image is retained and
there is explicit separate consent for changed root identity/path semantics.
No such production authority exists here. Do not add a RENAME_EXCHANGE
fallback or weaken the existing new-only publication primitive.
