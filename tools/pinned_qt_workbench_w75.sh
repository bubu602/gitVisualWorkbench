#!/usr/bin/env bash
# Source-only W75 four actual fixtures. Exactly eight SHA1
# scopes permitted, SHA256 behavior only. No installed or formal acceptance.
set -euo pipefail
out="$PWD/acceptance/pinned-qt-workbench-w75"
mkdir -p "$PWD/acceptance"
mkdir "$out" "$out/visual"
work="$(mktemp -d "${RUNNER_TEMP:?}/gitdock-qt-w75.XXXXXX")"
commit="$(git rev-parse HEAD)"
platform="${PINNED_QT_FIXTURE_PLATFORM:?}"
run_id="${GITHUB_RUN_ID:?}"
attempt="${GITHUB_RUN_ATTEMPT:?}"
rc=1
core=""
qt=""
git_exe=""
core_sha=missing
qt_sha=missing
git_pin=missing
log="$out/qt-workbench-w75.log"
: > "$log"
visual_bound=false
bind_visual() {
  # Each invocation operates only on this newly allocated lane output.
  # No existing manifest is overwritten; failed validation produces none.
  python3 - "$out" "$commit" "$platform" "$run_id" "$rc" <<'PY_BIND'
import json,pathlib,sys
sys.path.insert(0,"tools")
import pinned_qt_w75_gate as gate
import source_visual_manifest as visual
out=pathlib.Path(sys.argv[1]);directory=out/"visual";success=int(sys.argv[5])==0
try:
    actual=visual.manifest(directory,sys.argv[2],sys.argv[3],sys.argv[4],"success" if success else "failure")
    gate.validate_captures(actual,directory,success)
    with (directory/"source-visual-manifest.json").open("x",encoding="utf-8") as f:
        json.dump(actual,f,indent=2,ensure_ascii=False)
except (OSError,ValueError,KeyError,TypeError):
    print("W75 visual binding refused.")
    sys.exit(1)
PY_BIND
}
write_manifest() {
  python3 - "$out" "$commit" "$platform" "$run_id" "$attempt" "$rc" "$core_sha" "$qt_sha" "$git_pin" "$visual_bound" <<'PY'
import hashlib,json,pathlib,sys
sys.path.insert(0,"tools")
from pinned_qt_upload_gate import regular_read
out=pathlib.Path(sys.argv[1]);code=int(sys.argv[6]);log=out/"qt-workbench-w75.log"
log_raw=regular_read(log,32*1024*1024)
raw=None;count=None
if sys.argv[10]=="true":
    v=out/"visual"/"source-visual-manifest.json"
    raw=regular_read(v,4*1024*1024);count=len(json.loads(raw)["captures"])
with (out/"manifest.json").open("x",encoding="utf-8") as f:
    json.dump({
  "schema":"gitdock-source-only-pinned-qt-workbench-w75-v1",
  "candidate":sys.argv[2],"platform":sys.argv[3],"run_id":sys.argv[4],"run_attempt":sys.argv[5],
  "source_only":True,"installed_acceptance":False,"production_package":False,
  "test_status":"passed" if code==0 else "failed","exit_code":code,
  "core_sha256":sys.argv[7],"workspace_flow_test_sha256":sys.argv[8],"fixture_git_sha256":sys.argv[9],
  "hook_interpreter_required":False,"capture_count":count,
  "log_sha256":hashlib.sha256(log_raw).hexdigest(),
  "source_visual_manifest_sha256":hashlib.sha256(raw).hexdigest() if raw is not None else None,
},f,indent=2)
PY
}
bind_gate() {
  python3 tools/pinned_qt_w75_gate.py --directory "$out" --candidate "$commit" \
    --platform "$platform" --run-id "$run_id" --attempt "$attempt" --exit-code "$rc" \
    --source-core "$core" --source-qt "$qt" --git-exe "$git_exe" --work "$work" --visual-bound "$visual_bound"
}
finish() {
  local shell_rc=$?
  if (( shell_rc != 0 && rc == 0 )); then rc=$shell_rc; fi
  trap - EXIT
  set +e
  # Validate successful row set before binding visual status so a zero-exit
  # skipped/missing row cannot create a success manifest.
  if (( rc == 0 )); then
    if ! python3 - "$log" <<'PY_ROWS'
import pathlib,sys
sys.path.insert(0,"tools")
import pinned_qt_w75_gate as gate
try:
    gate.validate_rows(gate.regular_read(pathlib.Path(sys.argv[1]),32*1024*1024),True)
except (OSError,ValueError,KeyError,TypeError):sys.exit(1)
PY_ROWS
    then rc=1; fi
  fi
  if bind_visual; then visual_bound=true
  elif (( rc == 0 )); then
    # Missing expected captures make the actual step fail. A valid known
    # subset may then bind as failure only; foreign/invalid stays withheld.
    rc=1
    if bind_visual; then visual_bound=true; fi
  fi
  if [[ "$visual_bound" != true ]]; then rc=1; fi
  if write_manifest; then
    if ! bind_gate; then rc=1; fi
  else
    rc=1
  fi
  rm -rf -- "$work"
  exit "$rc"
}
trap finish EXIT
[[ "$commit" =~ ^([a-f0-9]{40}|[a-f0-9]{64})$ ]]
test "$(uname -s)" = Linux
test "$platform" = ubuntu-24.04
test "$commit" = "${EXPECTED_COMMIT:?}"
[[ "$run_id" =~ ^[1-9][0-9]{0,19}$ && "$attempt" =~ ^[1-9][0-9]{0,5}$ ]]
mapfile -d '' candidates < <(find build -type f -name workspace_flow_test -print0)
(( ${#candidates[@]} == 1 ))
core="$(readlink -f "$RUNNER_TEMP/gitdock-owned-runtime-target/debug/gitdock-core")"
qt="$(readlink -f "${candidates[0]}")"
git_exe="$(readlink -f "$(command -v git)")"
test -f "$core" && test -x "$core" && test -f "$qt" && test -x "$qt"
install -m 700 "$core" "$work/gitdock-core"
install -m 700 "$qt" "$work/workspace_flow_test"
hash() { sha256sum "$1" | cut -d' ' -f1; }
core_sha="$(hash "$work/gitdock-core")"
qt_sha="$(hash "$work/workspace_flow_test")"
git_pin="$(hash "$git_exe")"
[[ "$core_sha" =~ ^[a-f0-9]{64}$ && "$qt_sha" =~ ^[a-f0-9]{64}$ && "$git_pin" =~ ^[a-f0-9]{64}$ ]]
test "$(hash "$core")" = "$core_sha"
test "$(hash "$qt")" = "$qt_sha"
# Bind the actual isolated runtime to the digests observed immediately after
# compiling the pinned core and Qt test, not merely the current paths.
test "$git_pin" = "${EXPECTED_BUILD_GIT_PIN:?}"
test "$core_sha" = "${EXPECTED_BUILD_CORE_PIN:?}"
test "$qt_sha" = "${EXPECTED_BUILD_QT_PIN:?}"
export GITDOCK_REQUIRE_PINNED_OWNED_TEST=1
export GITDOCK_COMMON_SOURCE_CAPTURE="$out/visual" GITDOCK_SOURCE_CAPTURE_UNIQUE=1
export GITDOCK_CAPTURE_CANDIDATE="$commit" GITDOCK_CAPTURE_PLATFORM="$platform" GITDOCK_CAPTURE_RUN="$run_id"
export QT_QPA_PLATFORM=offscreen
set +e
rc=0
for row in \
    mailmapWorkbenchActualFixedIdentityAndLateScope:sha1 \
    mailmapWorkbenchActualFixedIdentityAndLateScope:sha256 \
    httpsRemoteWorkbenchActualSelectedPolicyAndRefsRoute:sha1 \
    httpsRemoteWorkbenchActualSelectedPolicyAndRefsRoute:sha256 \
    initCompatWorkbenchActualCatalogAndPassiveHandoff:sha1 \
    initCompatWorkbenchActualCatalogAndPassiveHandoff:sha256 \
    stripspaceWorkbenchActualRuleInputCancellation:sha1 \
    stripspaceWorkbenchActualRuleInputCancellation:sha256; do
    fn="${row%%:*}"; format="${row#*:}"
    printf '\n=== actual pinned Qt row %s ===\n' "$row" | tee -a "$log"
    row_root="$work/row-$fn-$format"
    if ! mkdir -m 700 "$row_root" "$row_root/home" "$row_root/cache" "$row_root/data" "$row_root/config" "$row_root/runtime"; then
      printf 'actual row %s exit=1\n' "$row" | tee -a "$log"
      rc=1
      continue
    fi
    HOME="$row_root/home" XDG_CACHE_HOME="$row_root/cache" XDG_DATA_HOME="$row_root/data" \
      XDG_CONFIG_HOME="$row_root/config" XDG_RUNTIME_DIR="$row_root/runtime" \
      QTEST_FUNCTION_TIMEOUT=175000 timeout --kill-after=5s 180s "$work/workspace_flow_test" "$row" -o -,txt 2>&1 | \
      (ulimit -f 32768; tee -a "$log")
    codes=("${PIPESTATUS[@]}")
    row_rc="${codes[0]}"
    if (( codes[1] != 0 )); then row_rc=1; fi
    printf 'actual row %s exit=%d\n' "$row" "$row_rc" | tee -a "$log"
    if (( rc == 0 && row_rc != 0 )); then rc=$row_rc; fi
done
set -e
if [[ "$(hash "$work/gitdock-core")" != "$core_sha" || "$(hash "$work/workspace_flow_test")" != "$qt_sha" || "$(hash "$git_exe")" != "$git_pin" || "$(git rev-parse HEAD)" != "$commit" || "$git_pin" != "$EXPECTED_BUILD_GIT_PIN" || "$core_sha" != "$EXPECTED_BUILD_CORE_PIN" || "$qt_sha" != "$EXPECTED_BUILD_QT_PIN" ]]; then rc=1; fi
exit "$rc"
