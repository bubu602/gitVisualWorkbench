#!/usr/bin/env bash
# Exact source-only W52–W54 live workbench actual fixture lane. Reuses the
# already built isolated native core; never edits or pins package output.
set -euo pipefail
out="$PWD/acceptance/pinned-qt-workbench-w52-w54"
mkdir -p "$PWD/acceptance"
mkdir "$out" "$out/visual"
work="$(mktemp -d "${RUNNER_TEMP:?}/gitdock-qt-w52-w54.XXXXXX")"
commit="$(git rev-parse HEAD)"
platform="${PINNED_QT_FIXTURE_PLATFORM:-${RUNNER_OS:-Linux}}"
run_id="${GITHUB_RUN_ID:-local-source}"
rc=1
core_sha=missing
qt_sha=missing
git_pin=missing
: > "$out/qt-workbench-w52-w54.log"
finish() {
  local shell_rc=$?
  if (( shell_rc != 0 && rc == 0 )); then rc=$shell_rc; fi
  trap - EXIT
  set +e
  local status=failure
  if (( rc == 0 )); then status=success; fi
  python3 tools/source_visual_manifest.py --directory "$out/visual" --candidate "$commit" \
      --platform "$platform" --run-id "$run_id" --test-status "$status"
  local visual_rc=$?
  if (( visual_rc == 0 )); then
    # Reject an accidental unrelated/unbound visual even in a failed row,
    # but retain independently bound diagnostic log and failure manifest.
    python3 - "$out" <<'PY_SCOPE'
import json,pathlib,sys
sys.path.insert(0,'tools')
import pinned_qt_w52_w54_gate as gate
try:
    path=pathlib.Path(sys.argv[1])/'visual'/'source-visual-manifest.json'
    gate.validate_w52_w54_partial(json.loads(gate.regular_read(path,4*1024*1024)))
except (OSError,ValueError,KeyError,TypeError):
    sys.exit(1)
PY_SCOPE
    visual_rc=$?
  fi
  if (( visual_rc != 0 )); then rc=1; status=failure; fi
  python3 - "$out" "$commit" "$rc" "$core_sha" "$qt_sha" "$git_pin" "$visual_rc" <<'PY'
import hashlib,json,pathlib,sys
out=pathlib.Path(sys.argv[1]); code=int(sys.argv[3]); log=out/'qt-workbench-w52-w54.log'; visual=out/'visual'/'source-visual-manifest.json'
(out/'manifest.json').write_text(json.dumps({
  'schema':'gitdock-source-only-pinned-qt-workbench-w52-w54-v1','candidate':sys.argv[2],
  'source_only':True,'installed_acceptance':False,'production_package':False,
  'test_status':'passed' if code==0 else 'failed','exit_code':code,
  'core_sha256':sys.argv[4],'workspace_flow_test_sha256':sys.argv[5],
  'fixture_git_sha256':sys.argv[6],'hook_interpreter_required':False,
  'log_sha256':hashlib.sha256(log.read_bytes()).hexdigest() if log.is_file() else None,
  'source_visual_manifest_sha256':hashlib.sha256(visual.read_bytes()).hexdigest() if sys.argv[-1]=='0' and visual.is_file() else None,
},indent=2)+'\n')
PY
  if (( $? != 0 )); then rc=1
  else
    # Only the independently bound files are eligible for upload. The same
    # exact success contract is rechecked by the upload gate.
    python3 tools/pinned_qt_w52_w54_gate.py --directory "$out" --lane workbench-w52-w54 --candidate "$commit" \
        --platform "$platform" --run-id "$run_id" --test-status "$status" --visual-rc "$visual_rc" --exit-code "$rc"
    if (( $? != 0 )); then rc=1; fi
  fi
  rm -rf -- "$work"
  exit "$rc"
}
trap finish EXIT
[[ "$commit" =~ ^([a-f0-9]{40}|[a-f0-9]{64})$ ]]
test "$(uname -s)" = Linux
test "$commit" = "${EXPECTED_COMMIT:?expected exact checked-out candidate required}"
mapfile -d '' candidates < <(find build -type f -name workspace_flow_test -print0)
(( ${#candidates[@]} == 1 ))
core="$RUNNER_TEMP/gitdock-owned-runtime-target/debug/gitdock-core"
test -f "$core" && test -x "$core" && test -x "${candidates[0]}"
install -m 700 "$core" "$work/gitdock-core"
install -m 700 "${candidates[0]}" "$work/workspace_flow_test"
hash() { sha256sum "$1" | cut -d' ' -f1; }
core_sha="$(hash "$work/gitdock-core")"
qt_sha="$(hash "$work/workspace_flow_test")"
git_exe="$(readlink -f "$(command -v git)")"
git_pin="$(hash "$git_exe")"
[[ "$git_pin" =~ ^[a-f0-9]{64}$ ]]
test "$(hash "$core")" = "$core_sha"
test "$(hash "${candidates[0]}")" = "$qt_sha"
export GITDOCK_REQUIRE_PINNED_OWNED_TEST=1
export GITDOCK_COMMON_SOURCE_CAPTURE="$out/visual" GITDOCK_SOURCE_CAPTURE_UNIQUE=1
export GITDOCK_CAPTURE_CANDIDATE="$commit" GITDOCK_CAPTURE_PLATFORM="$platform" GITDOCK_CAPTURE_RUN="$run_id"
export QT_QPA_PLATFORM=offscreen
# These seven existing typed query and private-review functions use only
# isolated disposable fixture repositories; no source write, external network,
# installed or formal approval. Every row runs independently and fails closed.
set +e
rc=0
# Explicit exact rows, including nonstandard GD085 dual-mode tags.
for row in \
    urlWorkbenchActualMaskedHostAndLateScope:sha1 \
    urlWorkbenchActualMaskedHostAndLateScope:sha256 \
    liveRefsWorkbenchActualReceiverConsent:sha1 \
    liveRefsWorkbenchActualReceiverConsent:sha256 \
    unbornGuideAbandonDraftAndNewSession:sha1 \
    unbornGuideAbandonDraftAndNewSession:sha256 \
    versionDiffModesAndMetadataKeepActualSelectedObjects:sha1 \
    versionDiffModesAndMetadataKeepActualSelectedObjects:sha256 \
    taskAuditActualPendingSwitchKeepsOriginalRecord:sha1 \
    taskAuditActualPendingSwitchKeepsOriginalRecord:sha256 \
    maintenanceLegacyRoutesToGcPrecheckWithoutExecution:sha1 \
    maintenanceLegacyRoutesToGcPrecheckWithoutExecution:sha256 \
    patchApplyChangedSelectedFileRejectsAuthenticOldSuccess:sha1-changed-file \
    patchApplyChangedSelectedFileRejectsAuthenticOldSuccess:sha1-pending-reselect \
    patchApplyChangedSelectedFileRejectsAuthenticOldSuccess:sha256-changed-file \
    patchApplyChangedSelectedFileRejectsAuthenticOldSuccess:sha256-pending-reselect \
    daemonWorkbenchActualLocalListenerUnknownAndLateScope:sha1 \
    daemonWorkbenchActualLocalListenerUnknownAndLateScope:sha256 \
    cvsWorkbenchActualMappingLockedAndAudit:sha1 \
    cvsWorkbenchActualMappingLockedAndAudit:sha256; do
    fn="${row%%:*}"
    format="${row#*:}"
    limit=120
    if [[ "$fn" == patchApplyChangedSelectedFileRejectsAuthenticOldSuccess ]]; then limit=180; fi
    printf '\n=== actual pinned Qt row %s ===\n' "$row" | tee -a "$out/qt-workbench-w52-w54.log"
    # Each actual invocation has its own private configuration, cache and
    # runtime; previous QSettings or core session data cannot bleed into
    # a different fixture/mode/hash format. The two executable copies
    # remain adjacent and immutable for the entire lane.
    row_root="$work/row-$fn-$format"
    if ! mkdir -m 700 "$row_root" "$row_root/home" "$row_root/cache" "$row_root/data" "$row_root/config" "$row_root/runtime"; then
      printf 'actual row %s exit=1\n' "$row" | tee -a "$out/qt-workbench-w52-w54.log"
      rc=1
      continue
    fi
    HOME="$row_root/home" XDG_CACHE_HOME="$row_root/cache" XDG_DATA_HOME="$row_root/data" \
      XDG_CONFIG_HOME="$row_root/config" XDG_RUNTIME_DIR="$row_root/runtime" \
      QTEST_FUNCTION_TIMEOUT="$(( (limit-5)*1000 ))" timeout --kill-after=5s "${limit}s" "$work/workspace_flow_test" "$row" -o -,txt 2>&1 | tee -a "$out/qt-workbench-w52-w54.log"
    codes=("${PIPESTATUS[@]}")
    row_rc="${codes[0]}"
    if (( codes[1] != 0 )); then row_rc=1; fi
    printf 'actual row %s exit=%s\n' "$row" "$row_rc" | tee -a "$out/qt-workbench-w52-w54.log"
    if (( rc == 0 && row_rc != 0 )); then rc=$row_rc; fi
done
set -e
if [[ "$(hash "$work/gitdock-core")" != "$core_sha" || "$(hash "$work/workspace_flow_test")" != "$qt_sha" || "$(hash "$git_exe")" != "$git_pin" || "$(git rev-parse HEAD)" != "$commit" ]]; then rc=1; fi
if (( rc == 0 )); then
  # Require all 20 exact PASS/exit rows and all 16 explicit actual scoped
  # PNG+sidecar pairs, plus 17 exact legacy unknown captures. Unknown/legacy never satisfy scoped coverage.
  if ! python3 - "$out" "$commit" "$platform" "$run_id" <<'PY'
import pathlib,sys
sys.path.insert(0,'tools')
import pinned_qt_w52_w54_gate as gate
import source_visual_manifest as visual
out=pathlib.Path(sys.argv[1])
try:
    observed=visual.manifest(out/'visual',sys.argv[2],sys.argv[3],sys.argv[4],'success')
    gate.validate_w52_w54_success(gate.regular_read(out/'qt-workbench-w52-w54.log',32*1024*1024),observed)
except (OSError,ValueError,KeyError,TypeError):
    print('Required workbench actual rows or capture scopes unavailable.')
    sys.exit(1)
PY
  then rc=1; fi
fi
exit "$rc"
