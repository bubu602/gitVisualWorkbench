#!/usr/bin/env bash
# Explicit source-test-only lane. The normal release/installer output is not
# replaced, copied back, published or pinned by this script.
set -euo pipefail
out="$PWD/acceptance/pinned-qt-transaction-views"
mkdir -p "$out/visual"
work="$(mktemp -d "${RUNNER_TEMP:?}/gitdock-qt-transaction-views.XXXXXX")"
trap 'rm -rf -- "$work"' EXIT
mkdir -m 700 "$work/home" "$work/cache" "$work/data" "$work/config"
# Bind source identity immediately, even when an input is missing.
commit="$(git rev-parse HEAD)"
rc=1
core_sha=missing
qt_sha=missing
git_pin=missing
finish() {
  # The visual manifest is an independent source-only binding. A successful
  # test with no real captures, an invalid image or a manifest failure must
  # fail this lane as well. Partial evidence from failed tests is retained.
  trap - EXIT
  set +e
  local status=failure
  if (( rc == 0 )); then status=success; fi
  python3 tools/source_visual_manifest.py --directory "$out/visual" --candidate "$commit" \
      --platform "${PINNED_QT_FIXTURE_PLATFORM:-${RUNNER_OS:-Linux}}" \
      --run-id "${GITHUB_RUN_ID:-local-source}" --test-status "$status"
  local visual_rc=$?
  if (( visual_rc != 0 )); then rc=1; fi
  python3 - "$out" "$commit" "$rc" "$core_sha" "$qt_sha" "$git_pin" "$visual_rc" <<'PY'
import hashlib,json,pathlib,sys
out=pathlib.Path(sys.argv[1]); code=int(sys.argv[3]); log=out/'qt-transaction-views.log'; visual=out/'visual'/'source-visual-manifest.json'
(out/'manifest.json').write_text(json.dumps({
  'schema':'gitdock-source-only-pinned-qt-transaction-views-v1','candidate':sys.argv[2],
  'source_only':True,'installed_acceptance':False,'production_package':False,
  'test_status':'passed' if code==0 else 'failed','exit_code':code,
  'core_sha256':sys.argv[4],'workspace_flow_test_sha256':sys.argv[5],
  'fixture_git_sha256':sys.argv[6],'hook_interpreter_required':False,
  'log_sha256':hashlib.sha256(log.read_bytes()).hexdigest() if log.is_file() else None,
  'source_visual_manifest_sha256':hashlib.sha256(visual.read_bytes()).hexdigest() if sys.argv[-1]=='0' and visual.is_file() else None,
},indent=2)+'\n')
PY
  local manifest_rc=$?
  if (( manifest_rc != 0 )); then rc=1
  else
    # Upload exactly the validated log/manifest, and include visual files
    # only when the prior binding and independent post-binding recheck pass.
    python3 tools/pinned_qt_upload_gate.py --directory "$out" --lane "transaction-views" --candidate "$commit" \
      --platform "${PINNED_QT_FIXTURE_PLATFORM:-${RUNNER_OS:-Linux}}" --run-id "${GITHUB_RUN_ID:-local-source}" \
      --test-status "$status" --visual-rc "$visual_rc" --exit-code "$rc"
    if (( $? != 0 )); then rc=1; fi
  fi
  rm -rf -- "$work"
  exit "$rc"
}
trap finish EXIT
: > "$out/qt-transaction-views.log"
mapfile -d '' candidates < <(find build -type f -name workspace_flow_test -print0)
(( ${#candidates[@]} == 1 ))
core="$RUNNER_TEMP/gitdock-owned-runtime-target/debug/gitdock-core"
test -f "$core" && test -x "$core" && test -x "${candidates[0]}"
install -m 700 "$core" "$work/gitdock-core"
install -m 700 "${candidates[0]}" "$work/workspace_flow_test"
core_sha="$(sha256sum "$work/gitdock-core" | cut -d' ' -f1)"
qt_sha="$(sha256sum "$work/workspace_flow_test" | cut -d' ' -f1)"
git_pin="$(sha256sum "$(readlink -f "$(command -v git)")" | cut -d' ' -f1)"
[[ "$git_pin" =~ ^[a-f0-9]{64}$ ]]
# Existing CoreClient starts the actual executable adjacent to its test
# harness. The required pin-test flag is local to this invocation, without
# rebuilding, GITHUB_ENV, or modifying the release package/core.
export GITDOCK_REQUIRE_PINNED_OWNED_TEST=1
export GITDOCK_COMMON_SOURCE_CAPTURE="$out/visual" GITDOCK_SOURCE_CAPTURE_UNIQUE=1
export GITDOCK_CAPTURE_CANDIDATE="$commit"
export GITDOCK_CAPTURE_PLATFORM="${PINNED_QT_FIXTURE_PLATFORM:-${RUNNER_OS:-Linux}}"
export GITDOCK_CAPTURE_RUN="${GITHUB_RUN_ID:-local-source}"
export QT_QPA_PLATFORM=offscreen HOME="$work/home" XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/data" XDG_CONFIG_HOME="$work/config"
set +e
timeout 1200 "$work/workspace_flow_test" \
  ordinaryUnstageLinesPinnedOrRefusedActualDialog ordinaryConflictIndexActualReadyStageOrRefusedDialog \
  ordinaryUnstagePinnedOrRefusedActualDialog ordinaryStagePublicationPinnedOrRefused \
  ordinaryFileDeletePrivateProofBackupRecheckCancel ordinaryCleanRealReviewChangedAndCancel \
  ordinaryUntrackPinnedOrRefusedActualDialog ordinaryRestorePinnedOrRefusedActualDialog \
  selectedLiveRemoteFetchPreviewRequiresSeparateConsentAndRealPack -o -,txt 2>&1 | tee "$out/qt-transaction-views.log"
rc=${PIPESTATUS[0]}
set -e
# A skip or a zero-test false green is not a valid pinned source check.
if (( rc == 0 )); then
  for row in 'ordinaryUnstageLinesPinnedOrRefusedActualDialog()' 'ordinaryConflictIndexActualReadyStageOrRefusedDialog()' \
             'ordinaryUnstagePinnedOrRefusedActualDialog()' 'ordinaryStagePublicationPinnedOrRefused(sha1)' \
             'ordinaryStagePublicationPinnedOrRefused(sha1-new)' 'ordinaryStagePublicationPinnedOrRefused(sha256)' \
             'ordinaryStagePublicationPinnedOrRefused(sha256-new)' 'ordinaryFileDeletePrivateProofBackupRecheckCancel()' \
             'ordinaryCleanRealReviewChangedAndCancel()' 'ordinaryUntrackPinnedOrRefusedActualDialog()' \
             'ordinaryRestorePinnedOrRefusedActualDialog()' \
             'selectedLiveRemoteFetchPreviewRequiresSeparateConsentAndRealPack(sha1)' \
             'selectedLiveRemoteFetchPreviewRequiresSeparateConsentAndRealPack(sha256)'; do
    if ! grep -F "PASS   : WorkspaceFlowTest::$row" "$out/qt-transaction-views.log" >/dev/null; then rc=1; fi
  done
  if grep -E '^SKIP +:' "$out/qt-transaction-views.log" >/dev/null; then rc=1; fi
  # Genuine canonical operation views only. No GD002 three-column claim
  # from the single-layer staging dialog, or local deletion from untracking.
  for pair in \
      'GD-026-pinned-actual-missing-file-review--ordinaryRestorePinnedOrRefusedActualDialog' \
      'GD-026-pinned-actual-restored-readback--ordinaryRestorePinnedOrRefusedActualDialog' \
      'GD-028-pinned-actual-index-removal-review--ordinaryUntrackPinnedOrRefusedActualDialog' \
      'GD-028-pinned-actual-untrack-readback--ordinaryUntrackPinnedOrRefusedActualDialog' \
      'GD-029-pinned-actual-clean-candidate-review--ordinaryCleanRealReviewChangedAndCancel' \
      'GD-029-pinned-actual-changed-clean-review--ordinaryCleanRealReviewChangedAndCancel' \
      'GD-205-pinned-actual-whole-version-candidate--ordinaryConflictIndexActualReadyStageOrRefusedDialog' \
      'GD-205-pinned-actual-binary-index-readback--ordinaryConflictIndexActualReadyStageOrRefusedDialog'; do
    if ! test -s "$out/visual/$pair.png"; then rc=1; fi
  done
  for format in sha1 sha256; do
    for name in GD-142-local-verified-pack GD-143-local-verified-receipt GD-144-server-unobservable GD-142-selected-task-existing-receipt GD-144-selected-task-server-unobservable GD-142-full-workbench GD-142-narrow-workbench GD-144-full-workbench GD-144-narrow-workbench; do
      if ! test -s "$out/visual/$name--selectedLiveRemoteFetchPreviewRequiresSeparateConsentAndRealPack--$format.png"; then rc=1; fi
      if [[ "$name" == *-workbench ]] && ! test -s "$out/visual/$name--selectedLiveRemoteFetchPreviewRequiresSeparateConsentAndRealPack--$format.png.scope.json"; then rc=1; fi
    done
  done
  for format in sha1 sha1-new sha256 sha256-new; do
    for name in GD-022-pinned-actual-committed-row-selection GD-022-pinned-actual-committed-index-readback; do
      if ! test -s "$out/visual/$name--ordinaryStagePublicationPinnedOrRefused--$format.png"; then rc=1; fi
    done
  done
fi
exit "$rc"
