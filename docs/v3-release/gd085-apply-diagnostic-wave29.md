# GD085 native context-mismatch location, wave 29

Scope: actual fixed-commit private index check only, no patch application to
source, no execution capability, network, helper, write or communication.

- Actual commit type and exact immutable object bytes/hash are verified,
  actual native numstat paths are bounded and traversals refused. Private
  read-tree creates a separate disposable index; native
  `apply --check --cached --whitespace=nowarn` then checks the selected raw
  patch. Read back exact private index bytes before/after, return typed
  native exit value and invariant. Never consult the live worktree/index.
- GD085-B. On aggregate rejection, only native nonverbose C-locale diagnostic
  pairs `patch failed: path:old-start` and `path: patch does not apply` are
  mapped to unique actual native numstat paths and a failure old-block
  starting line. Exact missing/occupied target path diagnoses are similarly
  classified without a guessed hunk. Do not infer an unrelated file passed
  from lack of an error. Unsupported path characters, quoting, control bytes,
  ambiguous/repeated paths, suspicious declared headers, unknown or
  inconsistent diagnostics leave all paths unlocated, not silently accepted.
  No raw stderr, patch context, proposed line contents or token data returned.
- Existing typed input/result fields augmented by row observation/failed old
  lines and native check evidence. UI independently checks response shape,
  current exact selected target, input digest, known row states and location
  bounds. Failed hunk/path highlighted; other rows explicitly unlocated and
  not confirmed. Direct application remains disabled, including success.
  Recheck starts with a new deliberate file selection; an old target/old
  input is never an executable plan. Partial GD085-C scope only (no future
  production application mechanism or complete asynchronous acceptance).
- Existing aggregate successful result remains an ordinary private
  compatibility check and still cannot grant write authority.

Tests:
- `patch_apply_gd085_actual_failed_hunk_location_and_unknown_rows_both_formats`
  uses actual native diff of two commits against actual divergent selected
  commit, independently observes native old line 9, verifies the successful
  alternate base, missing target, unlocatable unusual path, forged traversal,
  stale tree, no private raw diagnostic content, unchanged complete source
  bytes with different live staged/unstaged content.
- `actual_apply_diagnostic_requires_exact_paired_unique_path_and_no_untrusted_lines`
  source unit covers exact paired lines, missing pair, mismatched path,
  overflow, unexpected lines, duplicate/unsafe paths and escaped metadata.
- Qt `patchApplyFailedNativeHunkAndNewSelectionActualDialogs` (SHA1/SHA256)
  verifies actual native fixture diagnostic, selected fixed target, exact
  failed hunk and unlocated row, blocked apply, no raw text leak, explicit
  corrected input selection and second successful typed private check;
  source index/refs/worktree and both selected patch files unchanged.
  Optional actual GD085 negative screen capture. Prior successful Qt route
  remains intact.

Standalone Git 2.56.1 actual private bare-index primitives verified in both
object formats: immutable selected target rejects at native old line 9;
alternate base passes; exact private index bytes unchanged in both.
Protocol descriptor and source diff check passed. Source checkpoint only:
Rust IPC / Qt product runtime tests have not executed in this wave. No
installed parity, all arbitrary Git diagnostic formats, full GD085 A/B/C,
or actual worktree application claim.
