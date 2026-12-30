# GD087 / GD093 native input boundaries, wave 26

No source writes, network, new protocol tags or execution capabilities.
The existing typed input/result pair retains the exact SHA-256 input digest.

- GD087-B. Native `patch-id --stable` can emit an apparently valid ID for a
  bare or truncated diff header. A read-only private native
  `apply --numstat --allow-empty` parser must independently observe actual
  additions/deletions/binary metadata or (for zero-line entries) a nonempty
  native structural summary. No live index or worktree is consulted/applied.
  Empty file, prose, header-only, zero-change metadata and corrupt hunk give
  explicit `not_computable` (no ID, no applicability, no match). Native
  mode-only changes and actual textual diffs retain their real stable IDs;
  validate complete nonzero ID and source-ID records before showing them.
  This is aggregate input evidence, not complete per-patch series integrity
  or a claim that a patch could actually be applied. Existing fixed-commit
  identity also explicitly refuses missing differences and zero IDs.
- GD093-B. Real `interpret-trailers --parse` handles the selected bounded
  message; no colon splitting or synthetic keys. Empty selection and prose
  with colons but no valid native tail block produce typed `no_trailers`
  and no copy action. Positive control preserves native duplicate key order
  and unfolded continuation; copying uses the exact decoded native output,
  never rewrites the input. A terminal colon block that Git itself recognizes
  as a trailer is not arbitrarily relabeled as prose.
- Results and UI remain tied to current generation, tree and input digest;
  source physical opened identity is checked before/after raw input query.
  Explicit empty/ready statuses and result shape are independently checked
  before showing the modal.

Tests added:
- `patch_trailer_gd087_no_diff_cannot_be_patch_id_both_formats` real native
  false header ID evidence, six no-diff/corrupt inputs, independently native
  real patch and mode-only change, fixed empty commit comparisons refuse.
- `patch_trailer_gd093_native_body_colons_empty_and_duplicate_fields_both_formats`
  actual native parser output equals product result; file bytes and entire
  disposable source remain unchanged.
- Qt `patchInputNoncomputableAndTrailerEmptyActualDialogs` eight data rows
  actual local file chooser and real typed results: zero bytes/header-only,
  prose colons/positive duplicate-tail copy, disabled copy and sentinel on
  empty, exact source index/HEAD/ref/worktree and selected file bytes.
  Optional source captures are real GD087/GD093 negative states.

Standalone Git 2.56.1 fixture primitives independently passed for SHA-1 and
SHA-256 (including false header patch-id, no-change native parser, valid
text/mode, prose and duplicate trailing fields). Source checkpoint only:
Rust IPC/Qt tests need authorized execution; no installed/parity/ledger claim.

Actual exact normal product `d84a29fec89442fd308ab8897dd41988ae5751a471d667124db0670ec7cd8881` compiled and the two distinct dual-format GD087/GD093 boundary fixtures passed under both mandatory pins. Core SHA-256 `76606b418a4f5de4575b17b664927faa69897547dab6b4df2ccfa066e57d483f`, protocol harness SHA-256 `5ba851f586dc955917dcd10be66e9e33f58a9092abeaf2bea38cb2b54040b004`. Actual native no valid diff versus false header-only patch-id refusal; actual interpret-trailers empty/prose colon and duplicate field order, source unchanged. Existing partial GD087-B strengthened, GD093-B native partial evidence newly indexed; exact Qt interaction and installed formal still pending. Same 4/4 actual native group 26.49s included dual-format GD091 damaged-mail and selected native private-move durable replay/source invariance; no ordinary source move authorized.
