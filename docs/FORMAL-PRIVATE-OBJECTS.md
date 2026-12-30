# Formal V3 GD098–109: private object/index wave

Source: supplied GitDock-V3 PDF physical pages 139–150, all rendered and visually reviewed; matching SPEC sections. Twelve entry points/functional adaptations (including GD106 routed to the existing worktree gate). The original integrated layout, side-by-side diff rendering and all production mutation gates are not release-complete.

## GD098 / GD100 / GD101 — private index operations
A fresh private bare object view is created outside the source paths. For read-tree, native read-tree receives a complete valid tree OID and an explicitly private, initially nonexistent GIT_INDEX_FILE; then actual entries are returned. No worktree synchronization. For write-tree and mode simulation, the existing bounded direct index capture copies only the source index bytes; private ls-files --stage --sparse -z verifies exact records, including conflict stages. Native write-tree creates and verifies the actual private tree, refuses unmerged entries; mode simulation uses fixed update-index -z --index-info for the existing selected ordinary stage-0 blob and verifies all other entries and content OID unchanged. No production index mode/write/sync action; real worktree content equality is deliberately unverified under the ordinary-install live-read denial. Source index digest/config/locks rechecked. Returned private tree identifiers are not source object publication.

## GD099 / GD105 — private temporary file export
Require explicit private-copy confirmation. Select exact regular stage-0 paths or bounded all-index set; unmerged, symlink, gitlink and sparse/special entries stop export. Source blob bytes are read without filters from the private object view and written only to newly allocated application-owned temporary files using create-new, protected directory and file permissions. No production directory/destination overwrite, executable launch or source writes. Exact staged version is exported, not live modifications. Single-object extraction requires actual blob type. Per-context cap four retained outputs; temporary path remains accessible until repository closes, then existing verified cache cleanup owns it. Arbitrary target path selection/overwrite and automatic external viewer are not implemented.

## GD102 / GD103 / GD104 — private native construction
Typed tree member manifest, complete object IDs, actual mode/type checks, names checked for valid single component and duplicate/case ambiguity. Real private mktree -z output verified by raw tree member listing. Real private commit-tree with verified tree/ordered parents and explicit synthetic deterministic preview identity; real private strict mktag with verified target/type/name and synthetic tagger. Result full OID/type/header checks. No source identity acquisition, signing, source object publish, branch or tag ref creation. Private objects are simulation outputs and may not exist in actual source storage after response; release write acceptance remains partial.

## GD106 / GD107 / GD108 / GD109 — guarded comparisons
GD106 links existing worktree/index screen; ordinary installations remain live-read denied, existing attested fixture only (not new production worktree access). GD107 compares explicitly selected tree or opened HEAD against private source index snapshot, including native empty private tree for unborn HEAD, conflict status, stats and fixed path patch. GD108 compares two verified complete tree IDs with actual native raw/numstat and selected safe patch; swap reverses exact endpoints and invalid side is identified. Index snapshot recheck before returning, later select uses pinned digest. Patches bounded and withheld whole if non-UTF8, suspicious credential content or unsafe controls; raw external diff/text conversion disabled. No side-by-side rendering parity yet.

GD109 accepts typed regular blob pairs or an exact immutable blob containing strict NUL raw-diff records for mode 100644 and status M. Validate all records before comparison, report record number and byte offset for truncated input, preserve input order. Actual native experimental git diff-pairs -z --numstat and optional fixed patch per pair. Older native unavailable is explicit; no fake fallback. Nonregular/add/delete/rename modes and arbitrary live input files are outside this narrow first implementation.

Actual SHA1/SHA256 protocol tests cover private index read-tree/mode/write-tree, source snapshot equality, stale digest, unmerged refusal, exact export bytes and private cleanup, real private tree/commit/tag creation, tree reversal and staged patch, unborn tree comparison, actual diff-pairs native capability and NUL truncation. Actual Qt action flows and late-response test included. Execution evidence reported separately; Windows/macOS release and original layout parity remain pending.

## Wave37 GD100 independent generated read-tree slot and actual staged view

The read-tree request cannot supply an external or actual index path: its
unused path/executable/expected-index fields are rejected, along with existing
production-write and synchronize-worktree options. The application allocates
a fresh generated cache outside repository/worktree/object roots. The actual
private cache lease verifies root identity and ownership; the fixed native
index and index.lock names are looked up without following links. An occupied
name stops before native read-tree and returns a typed collision with no
temporary rows. A separate explicit retry submits the same fixed tree
selection into a newly allocated private cache, never a fallback path.
No arbitrary temporary pathname is published; the receipt's opaque slot ID
identifies only the generated allocation and cannot be used as a path.

A bounded physical source-index observation (raw digest and file identity,
or verified absence) before and after the task must match. Native read-tree
still writes solely to its scoped private index. The independently observed
physical private index is rechecked around native index-row readback;
a stale source or private index, or remaining lock, fails closed. Typed
receipt includes the source observation state, digest/opaque identity,
initial slot absence and private index digest, not raw index bytes.
The generated directory's original cache lease/cleanup owns its lifecycle;
the result does not promise a still-existing file or crash-cleanup success.

The actual native-result dialog distinguishes collision and successful
readback, displays the selected scope and proof, and permits fresh
application-generated retry on collision. A successful private read can
optionally retain a modeless immutable read-only receipt and enter the real
workspace, which obtains its own fresh native Staged query. The original
private rows and actual staged model are separate; neither a temporary path
nor a writer is available from the receipt. It closes on reopen/offline;
a real index refresh in the main workspace leaves the old receipt unchanged.

Actual private-cache unit fixtures exercise occupied file, lock and (Unix)
private source symlink/hard-link collisions, source-root alias refusal and
fresh independent allocation with source bytes unchanged, without introducing
a production collision-injection endpoint. Both-format public native
protocol fixture source uses two actual independent concurrent clients for
private read-tree and real staged view; tests unique fresh slots, exact
different HEAD/index contents, forbidden arbitrary path, retained source
snapshot and external actor staged-index change. Both-format Qt source
fixture uses actual fixed target form, typed native response, visible
modeless private readback alongside genuinely refreshed main staged
view, external fixture actor staged change, immutable private row and exact
source snapshots; captures actual verified distinct views. The collision
unit fixture proves the shared actual slot guard; it does not manufacture a
public IPC/UI collision in a production run. Source only; exact native/Qt and
installed acceptance remain pending.
