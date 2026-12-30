# GD-128 / GD-131: independent-copy simulations only

V3 physical pages 169 (pack refs) and 172 (repack) reviewed. The actual
repository maintenance dialog provides both operations while retaining the
scope/option/result layout. These are **not source execution controls** and
do not grant cleanup permission, guarantee protection from external writers,
or announce completion of formal V3 destructive workflows.

## GD-131 repack simulation

Capture the direct bounded object store and validated ref/reflog OID
roots; copy the source staged index using the existing isolated snapshot
routine. Verify original pack pairs in the copy. Inspect actual Git
object-size headers with cat-file; reject more than 5000 objects or
128 MiB aggregate uncompressed size. Check at least 256 MiB available in
the **private simulation volume**, not the source volume. Run Git
`repack -a -q` on the private copy with no deletion option, bounded
process/resource monitor and timeout. Re-read generated pack/index pairs,
verify each, and compare every original pack/index byte-for-byte in the
copy. A corrupt pack, insufficient space, resource limit or unexpected
result stops simulation; source remains untouched. Report measured logical
pack+index bytes, each pack's ID/count and old/new status. Capture the
source object/refs/index state again and discard stale output.

GD131-A core/Qt tests perform actual private repack, show old and new
verified packs, and assert original source files unchanged. GD131-B core
fixture damages an existing pack and verifies refusal without any source
cleanup. GD131-C adds a bounded **required-object output coverage** gate. Before and
after actual private repack, verify the exact synthetic ref inventory and
fixed HEAD, the copied raw index digest, and exact native index stages
(ordinary regular/symlink stage-0 only; unresolved, sparse and foreign
gitlink profiles are refused). The required set comes from monitored
native `rev-list --objects --all --indexed-objects --no-object-names`
(index option only when copied index is present). Every directly captured
ref/reflog/index object must occur in the bounded full-ID set. No zero-root
or unsupported profile is labeled complete. Verified retained and new
pack/index inventories must contain every required ID, preserve original
private pack IDs/bytes/physical identity, have no orphan auxiliaries, and
remain byte/identity-identical on reread. This does not certify all
unreachable objects or an archive.

The shared production verifier returns a typed unverified result for
missing output pair, changed retained pair, rejected native verification,
missing required IDs or changed output/required set; no candidate rows or
after-byte success value are returned. Other process/resource/cancel or
uncertain capture errors remain typed failures, never verification.
Source object/ref/index recapture remains mandatory before returning a
typed result. Require the actual captured HEAD to match the opened commit
and the physical repository/root identity to match the opened identity
before snapshotting, after captured roots, and after terminal recapture;
a same-path replacement or changed HEAD fails stale. This is source byte
and root-identity observation, not per-file source physical identity proof
or an external-writer lock. Cancellation is checked before the terminal
result. The result UI and task audit distinguish these failed
observations and offer no cleanup or dependent execution.

The actual generated both-format unit source test
`actual_private_repack_missing_index_and_whole_new_pair_refused_both_formats`
runs native private repack with a distinct staged-only object and retained
old pack. An independent fixture actor hides the actual new index and
then the entire new pack pair (including any auxiliary files) ONLY inside
that disposable cache, retaining their bytes. The same verifier must
refuse each incomplete result and preserve source/old pack bytes and
identity. This is not an IPC test hook or a fabricated Qt failure; the
normal IPC/Qt positive paths check the coverage receipt. Actual source
repack execution and real backup/external writer coordination remain
intentionally unsupported. Tests not yet compiled or run for this source
checkpoint.

## GD-128 pack-refs simulation

Capture verified effective mappings of direct files-layout refs, with
loose/packed/symbolic state. Other backends, unclear layouts, invalid
symrefs and malformed input fail closed. Use safe generated surrogate
filenames in a private object-backed Git repository rather than source
names, including OS-specific dangerous names. Run actual Git
`pack-refs --all --no-prune` on these surrogate direct refs. Compare
private show-ref outputs before/after, each unchanged private loose ref
file, and the complete packed-ref mapping. Source symbolic refs are
reported as retained, not put in the candidate set. Re-capture source
objects and validated refs to reject stale observations. Never write
packed-refs or loose refs in the source. Safe display rendering may
redact names; full Git object IDs remain selectable.

GD128-A core/Qt actual simulation asserts direct ref mapping and loose
retention, symbolic ref is not a candidate, original source byte snapshot
unchanged. GD128-B direct storage validation rejects unsupported/malformed
layouts and provides no migration; actual alternate backends must still
receive native testing. GD128-C exact private source mapping readback and
generation checks. Full real-source pack-refs write, permission/backup
coordination and write-mode acceptance remain outside this preview.

Cumulative dual-SHA IPC verification and native integrated Qt/package
validation are tracked separately.
