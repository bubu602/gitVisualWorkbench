#!/usr/bin/env bash
# Source-only actual W62–W65 local/private query fixtures. No screenshots
# defined for this lane; the isolated visual directory must stay empty.
set -euo pipefail
out="$PWD/acceptance/pinned-qt-workbench-w62-w65"
mkdir -p "$PWD/acceptance"
mkdir "$out" "$out/visual"
work="$(mktemp -d "${RUNNER_TEMP:?}/gitdock-qt-w62-w65.XXXXXX")"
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
log="$out/qt-workbench-w62-w65.log"
: > "$log"
write_manifest() {
  python3 - "$out" "$commit" "$platform" "$run_id" "$attempt" "$rc" "$core_sha" "$qt_sha" "$git_pin" <<'PY'
import hashlib,json,pathlib,sys
out=pathlib.Path(sys.argv[1]); code=int(sys.argv[6]); log=out/'qt-workbench-w62-w65.log'
# Bound raw diagnostic before hashing (no silently truncated log).
if log.stat().st_size>32*1024*1024:sys.exit(1)
(out/'manifest.json').write_text(json.dumps({
  'schema':'gitdock-source-only-pinned-qt-workbench-w62-w65-v1',
  'candidate':sys.argv[2],'platform':sys.argv[3],'run_id':sys.argv[4],'run_attempt':sys.argv[5],
  'source_only':True,'installed_acceptance':False,'production_package':False,
  'test_status':'passed' if code==0 else 'failed','exit_code':code,
  'core_sha256':sys.argv[7],'workspace_flow_test_sha256':sys.argv[8],'fixture_git_sha256':sys.argv[9],
  'hook_interpreter_required':False,'capture_count':0,'log_sha256':hashlib.sha256(log.read_bytes()).hexdigest(),
},indent=2)+'\n')
PY
}
bind_gate() {
  python3 tools/pinned_qt_w62_w65_gate.py --directory "$out" --candidate "$commit" \
    --platform "$platform" --run-id "$run_id" --attempt "$attempt" --exit-code "$rc" \
    --source-core "$core" --source-qt "$qt" --git-exe "$git_exe" --work "$work"
}
finish() {
  local shell_rc=$?
  if (( shell_rc != 0 && rc == 0 )); then rc=$shell_rc; fi
  trap - EXIT
  set +e
  # First validate successful evidence without emitting any output key.
  # Invalid success becomes a failed run; only independently safe failure
  # diagnostics can subsequently be bound. Unexpected images stay withheld.
  if write_manifest; then
    if (( rc == 0 )); then
      if ! GITHUB_OUTPUT= bind_gate; then rc=1; write_manifest || rc=1; fi
    fi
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
export GITDOCK_REQUIRE_PINNED_OWNED_TEST=1
export GITDOCK_COMMON_SOURCE_CAPTURE="$out/visual" GITDOCK_SOURCE_CAPTURE_UNIQUE=1
export GITDOCK_CAPTURE_CANDIDATE="$commit" GITDOCK_CAPTURE_PLATFORM="$platform" GITDOCK_CAPTURE_RUN="$run_id"
export QT_QPA_PLATFORM=offscreen
set +e
rc=0
for row in \
    reuseCandidateActualLateSelectionAndFreshPath:sha1 \
    reuseCandidateActualLateSelectionAndFreshPath:sha256 \
    mergeToolDiagnosticActualOriginalLogAndPassiveExit:sha1 \
    mergeToolDiagnosticActualOriginalLogAndPassiveExit:sha256 \
    archiveOriginActualLateSelection:sha1 \
    archiveOriginActualLateSelection:sha256 \
    legacyLineDiagnosticActualSelectedLogAndStalePath:sha1 \
    legacyLineDiagnosticActualSelectedLogAndStalePath:sha256; do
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
if [[ "$(hash "$work/gitdock-core")" != "$core_sha" || "$(hash "$work/workspace_flow_test")" != "$qt_sha" || "$(hash "$git_exe")" != "$git_pin" || "$(git rev-parse HEAD)" != "$commit" ]]; then rc=1; fi
exit "$rc"
