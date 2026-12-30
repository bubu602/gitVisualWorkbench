#!/usr/bin/env bash
# Explicit source-test-only lane. The normal release/installer output is not
# replaced, copied back, published or pinned by this script.
set -euo pipefail
out="$PWD/acceptance/pinned-qt-flow03"
mkdir -p "$out/visual"
work="$(mktemp -d "${RUNNER_TEMP:?}/gitdock-qt-flow03.XXXXXX")"
trap 'rm -rf -- "$work"' EXIT
mkdir -m 700 "$work/home" "$work/cache" "$work/data" "$work/config"
# Bind source identity immediately, even when an input is missing.
commit="$(git rev-parse HEAD)"
platform="${PINNED_QT_FIXTURE_PLATFORM:-${RUNNER_OS:-Linux}}"
run_id="${GITHUB_RUN_ID:-local-source}"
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
      --platform "$platform" \
      --run-id "$run_id" --test-status "$status"
  local visual_rc=$?
  if (( visual_rc != 0 )); then rc=1; fi
  python3 - "$out" "$commit" "$rc" "$core_sha" "$qt_sha" "$git_pin" "$visual_rc" <<'PY'
import hashlib,json,pathlib,sys
out=pathlib.Path(sys.argv[1]); code=int(sys.argv[3]); log=out/'qt-flow03.log'; visual=out/'visual'/'source-visual-manifest.json'
(out/'manifest.json').write_text(json.dumps({
  'schema':'gitdock-source-only-pinned-qt-flow03-v1','candidate':sys.argv[2],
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
    python3 tools/pinned_qt_upload_gate.py --directory "$out" --lane "flow03" --candidate "$commit" \
      --platform "$platform" --run-id "$run_id" \
      --test-status "$status" --visual-rc "$visual_rc" --exit-code "$rc"
    if (( $? != 0 )); then rc=1; fi
  fi
  rm -rf -- "$work"
  exit "$rc"
}
trap finish EXIT
: > "$out/qt-flow03.log"
[[ "$commit" =~ ^([a-f0-9]{40}|[a-f0-9]{64})$ ]]
test "$commit" = "${EXPECTED_COMMIT:-${GITHUB_SHA:-$commit}}"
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
export GITDOCK_CAPTURE_CANDIDATE="$commit" GITDOCK_CAPTURE_PLATFORM="$platform" GITDOCK_CAPTURE_RUN="$run_id"
export QT_QPA_PLATFORM=offscreen HOME="$work/home" XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/data" XDG_CONFIG_HOME="$work/config"
set +e
timeout 1200 "$work/workspace_flow_test" pinnedFlow03AuthAndLocalAlternative pinnedFlow03ActualGeneratedPolicyPreview -o -,txt 2>&1 | tee "$out/qt-flow03.log"
rc=${PIPESTATUS[0]}
set -e
# A skip or a zero-test false green is not a valid pinned source check.
if (( rc == 0 )); then
  for row in 'pinnedFlow03AuthAndLocalAlternative(sha1)' 'pinnedFlow03AuthAndLocalAlternative(sha256)' 'pinnedFlow03ActualGeneratedPolicyPreview(sha1)' 'pinnedFlow03ActualGeneratedPolicyPreview(sha256)'; do
    if ! grep -F "PASS   : WorkspaceFlowTest::$row" "$out/qt-flow03.log" >/dev/null; then rc=1; fi
  done
  if grep -E '^SKIP +:' "$out/qt-flow03.log" >/dev/null; then rc=1; fi
  # Captures are actual scoped Qt states. The external checked-out-receiver
  # refusal itself is independent fixture-only and not rendered as a fake
  # product failure. GD229 is the distinct generated private policy proof.
  for format in sha1 sha256; do
    for name in GD-224-actual-main-direction-before-auth GD-225-actual-loopback-auth-refusal \
                GD-036-actual-local-feature-proof-selected GD-003-actual-local-feature-direction; do
      if ! test -s "$out/visual/$name--pinnedFlow03AuthAndLocalAlternative--$format.png"; then rc=1; fi
    done
    if ! test -s "$out/visual/GD-229-actual-generated-policy-refusal-preview--pinnedFlow03ActualGeneratedPolicyPreview--$format.png"; then rc=1; fi
  done
  # The generated policy fixture explicitly captures both live push pages
  # in the SHA1 row. Legacy modal PNGs never substitute for scoped pages.
  if (( rc == 0 )); then
    if ! python3 - "$out" "$commit" "$platform" "$run_id" <<'PYTHON'
import pathlib,sys
sys.path.insert(0,'tools')
import pinned_qt_upload_gate as gate
import source_visual_manifest as visual
out=pathlib.Path(sys.argv[1])
try:
    observed=visual.manifest(out/'visual',sys.argv[2],sys.argv[3],sys.argv[4],'success')
    gate.validate_flow03_policy_scope(gate.regular_read(out/'qt-flow03.log',32*1024*1024),observed)
except (OSError,ValueError,KeyError,TypeError):
    print('Required FLOW03 generated-policy actual capture scopes unavailable.')
    sys.exit(1)
PYTHON
    then rc=1; fi
  fi
fi
exit "$rc"
