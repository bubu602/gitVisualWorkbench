#!/usr/bin/env bash
# Explicit source-test-only lane. The normal release/installer output is not
# replaced, copied back, published or pinned by this script.
set -euo pipefail
out="$PWD/acceptance/pinned-qt-flow06"
mkdir -p "$out/visual"
work="$(mktemp -d "${RUNNER_TEMP:?}/gitdock-qt-flow06.XXXXXX")"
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
out=pathlib.Path(sys.argv[1]); code=int(sys.argv[3]); log=out/'qt-flow06.log'; visual=out/'visual'/'source-visual-manifest.json'
(out/'manifest.json').write_text(json.dumps({
  'schema':'gitdock-source-only-pinned-qt-flow06-v1','candidate':sys.argv[2],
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
    python3 tools/pinned_qt_upload_gate.py --directory "$out" --lane "flow06" --candidate "$commit" \
      --platform "${PINNED_QT_FIXTURE_PLATFORM:-${RUNNER_OS:-Linux}}" --run-id "${GITHUB_RUN_ID:-local-source}" \
      --test-status "$status" --visual-rc "$visual_rc" --exit-code "$rc"
    if (( $? != 0 )); then rc=1; fi
  fi
  rm -rf -- "$work"
  exit "$rc"
}
trap finish EXIT
: > "$out/qt-flow06.log"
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
export QT_QPA_PLATFORM=offscreen HOME="$work/home" XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/data" XDG_CONFIG_HOME="$work/config"
set +e
rc=0
for row in 'pinnedFlow06DraftBackupAndExternalScope:sha1-skip' 'pinnedFlow06DraftBackupAndExternalScope:sha256-skip' 'pinnedFlow06DraftBackupAndExternalScope:sha1-abort' 'pinnedFlow06DraftBackupAndExternalScope:sha256-abort' 'pinnedFlow06DraftBackupAndExternalScope:sha1-occupied' 'pinnedFlow06DraftBackupAndExternalScope:sha256-occupied' 'pinnedFlow06DraftBackupAndExternalScope:sha1-cancel' 'pinnedFlow06DraftBackupAndExternalScope:sha256-cancel' 'ordinaryRebasePrivateActionActualDialog:sha1-skip' 'ordinaryRebasePrivateActionActualDialog:sha256-skip'; do
  printf '\n=== actual pinned Qt row %s ===\n' "$row" | tee -a "$out/qt-flow06.log"
  QTEST_FUNCTION_TIMEOUT=480000 timeout 490 "$work/workspace_flow_test" "$row" -o -,txt 2>&1 | tee -a "$out/qt-flow06.log"
  row_rc=${PIPESTATUS[0]}
  printf 'actual row %s exit=%s\n' "$row" "$row_rc" | tee -a "$out/qt-flow06.log"
  if (( rc == 0 && row_rc != 0 )); then rc=$row_rc; fi
done
set -e
# A skip or a zero-test false green is not a valid pinned source check.
if (( rc == 0 )); then
  for format in sha1 sha256; do
    for operation in skip abort occupied cancel; do
      row="pinnedFlow06DraftBackupAndExternalScope($format-$operation)"
      if ! grep -F "PASS   : WorkspaceFlowTest::$row" "$out/qt-flow06.log" >/dev/null; then rc=1; fi
      for name in GD-203-actual-paused-first-with-draft GD-208-actual-draft-backup-review GD-231-actual-draft-backup-task; do
        if ! test -s "$out/visual/$name--pinnedFlow06DraftBackupAndExternalScope--$format-$operation.png"; then rc=1; fi
      done
    done
    if ! test -s "$out/visual/GD-203-actual-next-after-external-skip--pinnedFlow06DraftBackupAndExternalScope--$format-skip.png"; then rc=1; fi
    if ! test -s "$out/visual/GD-208-actual-external-abort-with-verified-backup--pinnedFlow06DraftBackupAndExternalScope--$format-abort.png"; then rc=1; fi
    if ! test -s "$out/visual/GD-208-actual-retained-backup-cancel--pinnedFlow06DraftBackupAndExternalScope--$format-cancel.png"; then rc=1; fi
    # Separate actual private one-step skip review. Not the source multi-step skip.
    if ! grep -F "PASS   : WorkspaceFlowTest::ordinaryRebasePrivateActionActualDialog($format-skip)" "$out/qt-flow06.log" >/dev/null; then rc=1; fi
    if ! test -s "$out/visual/GD-207-private-skip-review--ordinaryRebasePrivateActionActualDialog--$format-skip.png"; then rc=1; fi
  done
  if grep -E '^SKIP +:' "$out/qt-flow06.log" >/dev/null; then rc=1; fi
fi
exit "$rc"
