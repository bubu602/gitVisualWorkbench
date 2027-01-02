#!/usr/bin/env bash
# Independently pinned behavior-only execution of the bounded external actor HEAD/index drift and selected read-only terminal return fixture.
# Never substitutes for cross-platform CTest execution or formal acceptance.
set -euo pipefail
commit="$(git --no-replace-objects rev-parse HEAD)"
platform="${PINNED_QT_FIXTURE_PLATFORM:?}"
run_id="${GITHUB_RUN_ID:?}"
attempt="${GITHUB_RUN_ATTEMPT:?}"
[[ "$commit" =~ ^([a-f0-9]{40}|[a-f0-9]{64})$ ]]
test "$commit" = "${EXPECTED_COMMIT:?}"
test "$(uname -s)" = Linux
test "$platform" = ubuntu-24.04
[[ "$run_id" =~ ^[1-9][0-9]{0,19}$ && "$attempt" =~ ^[1-9][0-9]{0,5}$ ]]
mkdir -p "$PWD/acceptance"
out="$PWD/acceptance/pinned-qt-gd235"
mkdir -m 700 "$out"
work="$(mktemp -d "${RUNNER_TEMP:?}/gitdock-qt-gd235.XXXXXX")"
trap 'rm -rf -- "$work"' EXIT
mapfile -d '' candidates < <(find build -type f -name workspace_flow_test -print0)
(( ${#candidates[@]} == 1 ))
core="$(readlink -f "$RUNNER_TEMP/gitdock-owned-runtime-target/debug/gitdock-core")"
qt="$(readlink -f "${candidates[0]}")"
git_exe="$(readlink -f "$(command -v git)")"
test -f "$core" && test -x "$core" && test -f "$qt" && test -x "$qt"
install -m 700 "$core" "$work/gitdock-core"
install -m 700 "$qt" "$work/workspace_flow_test"
hash() { sha256sum "$1" | cut -d' ' -f1; }
core_pin="$(hash "$work/gitdock-core")"
qt_pin="$(hash "$work/workspace_flow_test")"
git_pin="$(hash "$git_exe")"
[[ "$core_pin" =~ ^[0-9a-f]{64}$ && "$qt_pin" =~ ^[0-9a-f]{64}$ && "$git_pin" =~ ^[0-9a-f]{64}$ ]]
test "$core_pin" = "${EXPECTED_BUILD_CORE_PIN:?}"
test "$qt_pin" = "${EXPECTED_BUILD_QT_PIN:?}"
test "$git_pin" = "${EXPECTED_BUILD_GIT_PIN:?}"
test "$(hash "$core")" = "$core_pin" && test "$(hash "$qt")" = "$qt_pin"
export GITDOCK_REQUIRE_PINNED_OWNED_TEST=1 QT_QPA_PLATFORM=offscreen
unset GITDOCK_COMMON_SOURCE_CAPTURE GITDOCK_SOURCE_CAPTURE_UNIQUE GITDOCK_CAPTURE_CANDIDATE GITDOCK_CAPTURE_PLATFORM GITDOCK_CAPTURE_RUN
rc=0
: > "$out/row-exits.tsv"
for format in sha1 sha256; do
    row_root="$work/row-$format"
    if ! mkdir -m 700 "$row_root" "$row_root/home" "$row_root/cache" "$row_root/data" "$row_root/config" "$row_root/runtime" "$row_root/temp"; then
        rc=1
        printf '%s\t%s\n' "terminalReturnActualExternalHeadIndexDriftAndRetiredSession:$format" 1 >> "$out/row-exits.tsv"
        continue
    fi
    echo "=== actual pinned Qt GD235 row terminalReturnActualExternalHeadIndexDriftAndRetiredSession:$format ==="
    # Same actual CMake dedicated 160s child watchdog and 180s outer bound
    # as ordinary. Each row uses fresh home/temp, no screenshot request.
    if HOME="$row_root/home" XDG_CACHE_HOME="$row_root/cache" XDG_DATA_HOME="$row_root/data" \
       XDG_CONFIG_HOME="$row_root/config" XDG_RUNTIME_DIR="$row_root/runtime" TMPDIR="$row_root/temp" \
       timeout --kill-after=5s 180s cmake "-DTEST_EXECUTABLE=$work/workspace_flow_test" \
       "-DTEST_LOG=$out/qt-$format.log" "-DGD235_FORMAT=$format" \
       -P "$PWD/cmake/RunWorkspaceFlowGd235.cmake"; then
        printf '%s\t%s\n' "terminalReturnActualExternalHeadIndexDriftAndRetiredSession:$format" 0 >> "$out/row-exits.tsv"
        echo "actual GD235 row $format exit=0"
    else
        row_rc=$?
        printf '%s\t%s\n' "terminalReturnActualExternalHeadIndexDriftAndRetiredSession:$format" "$row_rc" >> "$out/row-exits.tsv"
        echo "::error::actual GD235 row $format exit=$row_rc"
        rc=1
    fi
done
if [[ "$(hash "$work/gitdock-core")" != "$core_pin" || "$(hash "$work/workspace_flow_test")" != "$qt_pin" || "$(hash "$git_exe")" != "$git_pin" || "$(hash "$core")" != "$core_pin" || "$(hash "$qt")" != "$qt_pin" || "$(git --no-replace-objects rev-parse HEAD)" != "$commit" ]]; then
    rc=1
fi
# Failed/partial raw output remains in actual job logs, never binds a success
# manifest or artifact. Both real rows were attempted independently.
(( rc == 0 )) || exit "$rc"
python3 tools/pinned_qt_gd235_gate.py --directory "$out" --candidate "$commit" \
    --platform "$platform" --run-id "$run_id" --attempt "$attempt" --source-core "$core" \
    --source-qt "$qt" --git-exe "$git_exe" --work "$work" \
    --core-pin "$core_pin" --qt-pin "$qt_pin" --git-pin "$git_pin"
