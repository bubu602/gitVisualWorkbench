# GD061/062 genuine immutable selected file/range preflight

Base `1dbd3bb20339b6216c3d6c5bb775942ac7b183dd3b3fc5aded417a0d9c7f1d15`.
Original GD061-B: binary or absent previous version disables upward
navigation while retaining the file detail. GD062-B: outside actual line
range, show the valid interval and do not submit until reselected.

Previously the direct compatibility GD190 history-file entry presented
unconditional 1..65536 line spinboxes and could issue actual blame outside
the committed file's real range. Binary/absent text was a generic unsupported
reply, not a fixed selected-file detail. Existing text context knew the
actual count but its separate getInt dialogs could silently clamp beyond
that count. This change keeps ordinary existing text open behavior and
introduces an explicit **actual** fixed file "核对行范围 / 追溯" entry from
the existing commit tree selection and the existing GD190 entry.

New typed metadata-only IPC 670/671. The query binds opened tree, immutable
commit, raw selected path and optional already-observed blob OID (mandatory
when supplied by actual selected tree row). Core checks actual fixed tree
entry in private read-only object view, native exact object metadata, actual
byte length and object hash for bounded blobs. It returns exact text count,
empty, binary/non-UTF8, missing path, missing object, unsupported entry, or
limited state without returning content. Missing objects are not empty or
binary; no fetch. Oversize data is not read. Native source config, layout,
physical opened root/common identity, shallow observation, cancellation and
query scope are rechecked. Existing blame independently revalidates source
identity and exact committed text path and range. No source mutation or
ambient file scan, no author email or unmasked content in preflight.

The actual fixed selected-file detail retains commit, path, object,
mode and verified size; binary/empty/missing/shallow/unsupported/limited
states disable all line controls and upward navigation. Closing retains
history detail; explicit return navigates to fixed parent tree. Valid bounded
text shows actual interval, allows invalid entered range to remain visually
invalid, disables query until start/end and <=101 span match observed
interval, and rechecks current generation, tree, commit and actual
selection before issuing blame. The same explicit validation controls
are used by the existing committed-text context's custom annotation range.
No previous-version authority is inferred from metadata; actual blame
still enables upward navigation only for an actual retained previous
version, and a new/root file keeps it disabled.

Source fixtures: native `commit_line_scope_gd061_gd062_actual_binary_empty_range_and_missing_object_both_formats`
covers actual two-format text CRLF/last-line count, binary NUL, empty,
over-budget object, missing actual committed blob, absent path, wrong
expected blob, obsolete tree, independent core rejection of invalid line
queries/binary, valid range and no predecessor. Complete source snapshot
unchanged including differing index/live bytes. The lightweight disposable
Git-only experiment confirmed actual two-format missing-object metadata
and original 3-line attribution with modified stage; not a GitDock run.
Qt `commitLineScopeBinaryAndInvalidRangeRealDialogs` dual-format source
uses real commit-tree row selection, binary metadata/hash and disabled
line/previous controls, valid text count two, invalid end=3 retains
explicit 1..2 error and unchanged request ID/no blame, valid reselection
issues one actual blame, new file predecessor remains disabled, exact
source index/ref/HEAD and binary/live bytes unchanged. Existing direct
component navigation/normal context tests retain original real routes.

Descriptor generation and source diff checks passed. Source-only checkpoint:
no heavy native or Qt build/runtime performed for this change, no release
ledger promotion. GD066-B and GD070-B existing product implementation is
unchanged here; this work does not claim those additional cases.

Actual exact normal pinned protocol product `160d86c79fef12e0bcc910ff4df51cb488e42f7ce239eca679335bb4bfa44133` passed the dual-format GD061/062 line-scope test. Core SHA-256 `ca3ee98d01db51d9ae02ef65180ba104d044130277fd0001f73f4f15d436ff7e`, protocol harness SHA-256 `facb54b616743c17d05283b59cfba41b5bc88bd17aba07e1ad31e301818aa8c6`; Git 2.56.1 SHA-256 `97544cf49c1d8cd7e4963e396bea2b7a54c408992c7afbea6ecee013fe51a755`. Native actual binary/empty/missing/limited/text, exact selected scope, invalid range refusal and valid actual blame; partial GD061-B/GD062-B evidence only; Qt actual rendering/selection interaction pending. The subsequent test-only portability fix uses existing fixture loose-object removal helper; exact new candidate rerun required.
