# GD080/081 actual selected tag and metadata-only signature boundaries

Base c065a89d2381f23bafd4100d53defbec3513f2b20f8ae60b69a96ae1ec788d53.
Original GD081-B: selecting lightweight tag explains absence of a verifiable
tag object and exposes its target detail. The prior UI derived this from a
cached display row and an immediate message box. It did not independently
reobserve the exact tag reference and hash the selected target. An external
tag movement during that selection could leave a stale target.

New typed selected-tag read-only protocol 706/707. Bounded actual native
RefList now carries an exact action key only for direct safe ordinary ASCII
local tags whose full name is not masked/truncated/symbolic. All others
remain visible metadata but cannot enter this exact route. Never reconstruct
a command operand from a display label. The new request binds current tree,
exact ref, observed object OID/type and any directly observed commit target.
Core reobserves the actual exact ref row with native Git before/after,
validates the selected ref/type/peel and opened physical identity/config/
object-store topology, reads bounded actual object bytes in an independent
private read-only object view and verifies their hash without writing. For a
lightweight tag, target hash is verified but target commit signature is
**not** read or attributed to the tag. No tag object, no tag signature,
no verifier. Annotated tag review retains exact tag object metadata and
independently verifies direct target identity/type/hash; tagged commit and
tag signature conclusions remain separate. Noncommit target metadata is
read-only and cannot open a fabricated commit detail. Missing/too large/
unsupported or changed references fail closed. Same-name external movement
invalidates the original exact selected query; fresh selection can read
the new target. No source/remote write or arbitrary verifier execution.

The actual Qt tag picker requires exact selected row, generation, tree
and supported direct reference before submitting. Separate product
lightweight and annotated result dialogs require echoed selection and
actual target hash; lightweight explicitly explains absent tag object and
offers exact target commit detail. Annotated remains metadata-only. Refresh
rechecks the same selected exact tag, never silently follows a changed ref.
No independent tag signature is inferred from a signed-looking target.

GD080-B metadata boundary is strengthened without pretending cryptographic
verification is implemented. Actual native hash-verified object metadata
identifies unsigned, unknown format, malformed envelope or recognized
complete envelope marker; none implies signature validity. The display
distinguishes actual envelope, public key unselected/unread, known default
executable discoverability only (not effective configured verifier), actual
program execution/error unobserved, and validity/trust not verified. Unsigned
is not applicable, not signature-invalid. Neither actual missing public key
nor actual program verification error can be observed safely in this
metadata-only lane: no public-key selection or independently authorized
verifier exists. Those exact original GD080-B subcases remain unmet, and
GD080/081 cryptographic verification A remains unsupported. No configured
verifier, credential, key or trust-store file is run/read. No key lookup,
network, verify-commit or verify-tag action added. Existing signature
metadata independently checks source physical scope before/after.

Actual test sources:
* tag_signature_scope_gd081_actual_lightweight_annotation_target_and_stale_both_formats:
  native dual-hash disposable repository actual direct commit/tree/blob
  light tags, light tag to synthetic signed-looking commit (no tag metadata),
  unsigned and synthetic annotated tags, masked ref not actionable, exact
  target object identity/type/hash, wrong type/target/tree/ref rejection,
  external moved light tag old selection rejected and fresh actual target.
  Complete original source recursive path and bytes unchanged except the
  explicit independent fixture ref movement. No source verification helper.
* tag_signature_scope_gd080_actual_unsigned_unknown_malformed_unverified_no_helper_both_formats:
  actual generated stored Git objects with no signature or synthetic unknown/
  incomplete/recognized envelope. Configured fixture unavailable verifier/
  placeholder signing-key values not returned, no helper execution, exact
  metadata classification and complete source unchanged. Synthetic markers
  are explicitly NOT cryptographic signature material.
* Qt selectedTagSignatureActualLightAnnotatedAndStale dual-format: actual
  tag list selects light then annotated exact tag, actual separate target
  metadata and commit details, external fixture actor moves tag after list
  observation, old query fails before stale dialog/navigation. Original
  source index/HEAD/main/worktree unchanged and only explicit fixture tag
  movement retained.
* Qt signaturePrerequisitesUnknownAreNotInvalid dual-format: actual selected
  unsigned root and stored synthetic envelope commit, actual prerequisite
  table distinctions, no invented key/program/validity conclusion. Source
  configuration, index/HEAD/main/worktree unchanged. Actual viewport capture
  opportunities GD080-unverified and GD081-lightweight, not generated here.

Source-only checkpoint. SDK protocol descriptor and diff check passed.
Separate disposable native Git-only experiments verified actual exact direct
tag/peeled/type rows, raw target object hashes and moved tag both formats.
Not a GitDock core/Qt compile or actual cryptographic verification.
No release ledger promotion.

Actual exact normal pinned native dual-format both targeted GD080/GD081 test fixtures passed on `fe73aa6e9dfcfc013551a6077e6e5e078f724b23c55977085f4e1e010e132710` (normal core SHA-256 `6cfa72171f69e76e7806ad4020b0a46c143b137d91e19c125a8790fb05c3e3df`, protocol harness `3ba6205125458c86a0e81de2f2e3a7cce2a288148cb648c298e64858fa0835a5`). Exact actual native light/annotated/direct target and stale moved-ref behavior; actual unsigned/unknown/malformed/recognized envelope classifications and no helper execution. Existing partial GD080-B/GD081-B strengthened. Missing key and real verifier error/trust still not observed; actual Qt source and installation not run here. Same 4/5 targeted native suite included successful GD040 and GD032 regression; GD137/138 protected local output test refused synthetic `.git` ancestor exactly as designed (InvalidRequest, no output), no positive output or acceptance claim in managed environment.
