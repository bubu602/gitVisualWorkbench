# GD074 / GD075 merge review boundary, wave 25

Scope: existing bounded private native merge simulation and selected conflict
inspection; no new protocol tags, source mutation, external merge helper,
working-tree merge or execution receipt.

- GD074-B: real native merge-tree exit 1 is a conflict even when the provider
  reports only the generated tree ID and enumerates no path. Verify actual
  private tree type before returning typed Conflict with zero **enumerated**
  paths, no result tree receipt, no inspect/execute/merge-message action.
  The dialog says that no paths listed does not mean no conflicts and directs
  manual review or reselection. No invented files or clean status.
- GD075-B: selected immutable conflict base/target/source remain independently
  looked up; a missing base stays missing, not an empty substitute. Binary,
  missing, unsupported or oversized sides cannot become text. Explain the
  exact missing-base or non-text reason and return to choose a usable version
  or actual conflict path. Disable text simulation, preference/reuse, local
  draft edits and resolution. Direct forged requests still reject.
- Both queries now additionally bind physical opened repository identity
  and reject changed identity, unsupported object layout or changed local
  config at recheck. The real source custom merge driver still is not used.

Test source:
- `merge_review_gd074_actual_native_conflict_without_path_records_both_formats`
  invokes actual native Git in a disposable provider adapter (Unix); retains
  full output as evidence, reduces only the reported path records while
  preserving native exit 1 and actual generated tree ID; confirms no private
  tree receipt, no fabricated path lookup, all source bytes unchanged.
- `merge_review_gd075_missing_base_binary_refuse_text_merge_both_formats`
  uses real add/add and binary conflicts, exact committed side metadata,
  rejects four direct text modes, and checks a separate actual valid text
  conflict succeeds. Complete source byte snapshots in both hash formats.
- Qt `mergePreviewNativeConflictWithoutPathsActualDialog` (Unix adapter) and
  `mergeFileUnavailableBaseAndBinaryActualDialogs` (both formats) inspect
  actual typed product/dialog path and disabled controls, selected real
  rows, unchanged index/refs/worktree bytes. Optional actual modal captures.

Source checkpoint only: standalone native Git fixtures confirmed exit 1,
actual three conflict path records, exact private-candidate tree type and
missing base in SHA-1 and SHA-256. This is not GitDock Rust IPC or Qt runtime
evidence; tests above await authorized compilation and execution. Arbitrary
alternative three-files selection, nonordinary merge strategies, installed
visual parity, full GD074/075 or FLOW-11 acceptance are not claimed.

Actual exact native normal mandatory-pinned product `c35f572fe068b2fd0fa4c0e69db66035c1f17b6583f54344349a34745c3d1028` passed both distinct dual-format GD074/GD075 boundary fixtures; core SHA-256 `21bc2a1c208b6dce1647cf3f6d2e508c09c610a362a8c31b1e40d4fb76f2c602`, protocol harness `78003c53a03006316e690f7745a010cc24e024349f2174f9ba85347609dbfc8b`. Actual native conflict exit with real tree but omitted paths remains typed conflict and no executable tree, actual missing base and nontext binary refuse text merge, real text fallback, exact source unchanged. Existing partial GD074-B/GD075-B strengthened, no new formal criteria, real Qt interaction/canonical rendered review pending. Same run historical branch and GD032/GD040 regressions 5/5, 41.91s.

Later exact normal product `bbdf77001b25fecf0fd1a6be9154448fd7976875c504f24081d43d81ba9bb52b` compiled and all five native GD074/GD075/GD007/GD032/GD040 tests again passed (51.95s combined with separately failed GD139). Native core SHA-256 `4e4ce0f72e5570931d9cea9eb317297a9b34ae0098233ef406af19105f62460d`, protocol harness `97873912882284cc1db42a8847c7c8bbb42f7b1fee5ce231fe42646bf4c8682f`. GD139 selected-pack local actual target returned Unsupported because the managed `/tmp` has duplicate same mount/device/root records and strict mount identity guard refuses ambiguous selection; no positive GD139 or installation claim.
