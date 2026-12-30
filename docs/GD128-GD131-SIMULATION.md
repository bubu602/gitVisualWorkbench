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
cleanup. GD131-C generation checks, private readback and complete source
byte comparisons. Actual source repack execution and real backup/external
writer coordination are intentionally not implemented.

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
