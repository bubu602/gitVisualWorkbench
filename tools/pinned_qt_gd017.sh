#!/usr/bin/env bash
# Separate build-pinned actual GD017 source evidence; no ordinary or formal credit.
set -euo pipefail
lane="${1:?fixed GD017 lane required}"
(( $# == 1 ))
case "$lane" in
    workbench) case_name=gitHelpWorkbenchActualSelectedNativeAndLateScope ;;
    viewer) case_name=gitHelpWorkbenchActualIsolatedViewerMetadataAndLateScope ;;
    *) exit 2 ;;
esac
commit="$(git rev-parse HEAD)"
platform="${PINNED_QT_FIXTURE_PLATFORM:?}"
run_id="${GITHUB_RUN_ID:?}"
attempt="${GITHUB_RUN_ATTEMPT:?}"
[[ "$commit" =~ ^([a-f0-9]{40}|[a-f0-9]{64})$ ]]
test "$commit" = "${EXPECTED_COMMIT:?}"
test "$(uname -s)" = Linux
test "$platform" = ubuntu-24.04
[[ "$run_id" =~ ^[1-9][0-9]{0,19}$ && "$attempt" =~ ^[1-9][0-9]{0,5}$ ]]
mkdir -p "$PWD/acceptance"
out="$PWD/acceptance/pinned-qt-gd017-$lane"
mkdir -m 700 "$out"
work="$(mktemp -d "${RUNNER_TEMP:?}/gitdock-qt-gd017-$lane.XXXXXX")"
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
if [[ "$lane" == workbench ]]; then
    mkdir -m 700 "$out/visual"
    export GITDOCK_COMMON_SOURCE_CAPTURE="$out/visual" GITDOCK_SOURCE_CAPTURE_UNIQUE=1
    export GITDOCK_CAPTURE_CANDIDATE="$commit" GITDOCK_CAPTURE_PLATFORM="$platform" GITDOCK_CAPTURE_RUN="$run_id"
fi
rc=0
for format in sha1 sha256; do
    row_root="$work/row-$format"
    if ! mkdir -m 700 "$row_root" "$row_root/home" "$row_root/cache" "$row_root/data" "$row_root/config" "$row_root/runtime" "$row_root/temp"; then
        rc=1
        continue
    fi
    echo "=== actual pinned Qt GD017 row $case_name:$format ==="
    # Same actual CMake dedicated 160s child watchdog and 180s outer bound
    # as ordinary. Each row uses fresh home/temp; only workbench captures.
    if HOME="$row_root/home" XDG_CACHE_HOME="$row_root/cache" XDG_DATA_HOME="$row_root/data" \
       XDG_CONFIG_HOME="$row_root/config" XDG_RUNTIME_DIR="$row_root/runtime" TMPDIR="$row_root/temp" \
       timeout --kill-after=5s 180s cmake "-DTEST_EXECUTABLE=$work/workspace_flow_test" \
       "-DTEST_LOG=$out/qt-$format.log" "-DGD017_FORMAT=$format" "-DGD017_LANE=$lane" \
       -P "$PWD/cmake/RunWorkspaceFlowGd017.cmake"; then
        echo "actual GD017 row $format exit=0"
    else
        row_rc=$?
        echo "::error::actual GD017 row $format exit=$row_rc"
        rc=1
    fi
done
if [[ "$(hash "$work/gitdock-core")" != "$core_pin" || "$(hash "$work/workspace_flow_test")" != "$qt_pin" || "$(hash "$git_exe")" != "$git_pin" || "$(hash "$core")" != "$core_pin" || "$(hash "$qt")" != "$qt_pin" || "$(git rev-parse HEAD)" != "$commit" ]]; then
    rc=1
fi
# Failed/partial raw output remains in actual job logs, never binds a success
# manifest or artifact. Both real rows were attempted independently.
(( rc == 0 )) || exit "$rc"
python3 tools/pinned_qt_gd017_gate.py --lane "$lane" --directory "$out" --candidate "$commit" \
    --platform "$platform" --run-id "$run_id" --attempt "$attempt" --source-core "$core" \
    --source-qt "$qt" --git-exe "$git_exe" --work "$work" \
    --core-pin "$core_pin" --qt-pin "$qt_pin" --git-pin "$git_pin"
