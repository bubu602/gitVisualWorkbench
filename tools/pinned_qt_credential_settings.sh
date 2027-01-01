#!/usr/bin/env bash
# Four behavior-only real Qt rows. No screenshots, installed or full-workbench credit.
set -euo pipefail
commit="$(git --no-replace-objects rev-parse --verify HEAD)"
platform="${PINNED_QT_FIXTURE_PLATFORM:?}"
run_id="${GITHUB_RUN_ID:?}"
attempt="${GITHUB_RUN_ATTEMPT:?}"
[[ "$commit" =~ ^([a-f0-9]{40}|[a-f0-9]{64})$ ]]
test "$commit" = "${EXPECTED_COMMIT:?}"
test "$(uname -s)" = Linux
test "$platform" = ubuntu-24.04
[[ "$run_id" =~ ^[1-9][0-9]{0,19}$ && "$attempt" =~ ^[1-9][0-9]{0,5}$ ]]
checkout="$(pwd -P)"
test "$checkout" = "$(git rev-parse --show-toplevel)"
git --no-replace-objects diff --quiet --
git --no-replace-objects diff --cached --quiet --
mkdir -p "$checkout/acceptance"
out="$checkout/acceptance/pinned-qt-credential-settings"
mkdir -m 700 "$out"
work="$(mktemp -d "${RUNNER_TEMP:?}/gitdock-qt-credential-settings.XXXXXX")"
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
# Independently hash the exact immutable Git blobs, then compare working
# sources before and after the rows. The manifest binds those source bytes.
source_paths=(desktop/tests/WorkspaceFlowTest.cpp desktop/src/ConnectionSecurity.cpp desktop/src/MainWindow.cpp desktop/src/MainWindow.h core/src/git/connection_security.rs core/src/git/internal_components.rs core/tests/protocol/connection_security.rs protocol/gitdock.proto)
source_args=()
for path in "${source_paths[@]}"; do
    pin="$(git --no-replace-objects cat-file blob "$commit:$path" | sha256sum | cut -d' ' -f1)"
    [[ "$pin" =~ ^[0-9a-f]{64}$ ]]
    test "$(hash "$checkout/$path")" = "$pin"
    source_args+=(--source-pin "$pin")
done
export GITDOCK_REQUIRE_PINNED_OWNED_TEST=1 QT_QPA_PLATFORM=offscreen
unset GITDOCK_COMMON_SOURCE_CAPTURE GITDOCK_SOURCE_CAPTURE_UNIQUE GITDOCK_CAPTURE_CANDIDATE GITDOCK_CAPTURE_PLATFORM GITDOCK_CAPTURE_RUN
cases=(credentialSelectedDraftCancelAndAlternateHelperActual componentCacheReturnActualSelectedSettingsAndAudit)
rc=0
: > "$out/row-exits.tsv"
for case in "${cases[@]}"; do
    for format in sha1 sha256; do
        row="$case:$format"
        row_root="$work/row-$case-$format"
        if ! mkdir -m 700 "$row_root" "$row_root/home" "$row_root/cache" "$row_root/data" "$row_root/config" "$row_root/runtime" "$row_root/temp"; then
            printf '::error::actual credential settings row %s setup failed\n' "$row"
            rc=1
            continue
        fi
        printf '=== actual pinned credential settings row %s ===\n' "$row"
        # Same per-row 160s child / 180s outer limit as ordinary. A failure
        # never prevents the other separately launched rows from being tried.
        if HOME="$row_root/home" XDG_CACHE_HOME="$row_root/cache" XDG_DATA_HOME="$row_root/data" \
           XDG_CONFIG_HOME="$row_root/config" XDG_RUNTIME_DIR="$row_root/runtime" TMPDIR="$row_root/temp" \
           timeout --kill-after=5s 180s cmake "-DTEST_EXECUTABLE=$work/workspace_flow_test" \
           "-DTEST_LOG=$out/qt-$case-$format.log" "-DCREDENTIAL_CASE=$case" "-DCREDENTIAL_FORMAT=$format" \
           -P "$checkout/cmake/RunCredentialSettings.cmake"; then
            row_rc=0
        else
            row_rc=$?
            rc=1
        fi
        printf 'actual credential settings row %s exit=%d\n' "$row" "$row_rc"
        printf '%s\t%d\n' "$row" "$row_rc" >> "$out/row-exits.tsv"
    done
done
if [[ "$(hash "$work/gitdock-core")" != "$core_pin" || "$(hash "$work/workspace_flow_test")" != "$qt_pin" || "$(hash "$git_exe")" != "$git_pin" || "$(hash "$core")" != "$core_pin" || "$(hash "$qt")" != "$qt_pin" || "$(git --no-replace-objects rev-parse --verify HEAD)" != "$commit" ]]; then
    rc=1
fi
if ! git --no-replace-objects diff --quiet -- || ! git --no-replace-objects diff --cached --quiet --; then
    rc=1
fi
for i in "${!source_paths[@]}"; do
    if [[ "$(hash "$checkout/${source_paths[i]}")" != "${source_args[2*i+1]}" ]]; then rc=1; fi
done
# Keep failed raw rows in the actual host job log. Never bind/upload a
# success manifest from an incomplete, malformed, or nonzero actual row.
(( rc == 0 )) || exit "$rc"
python3 tools/pinned_qt_credential_settings_gate.py --directory "$out" --candidate "$commit" \
    --platform "$platform" --run-id "$run_id" --attempt "$attempt" --source-core "$core" \
    --source-qt "$qt" --git-exe "$git_exe" --work "$work" --checkout "$checkout" \
    --core-pin "$core_pin" --qt-pin "$qt_pin" --git-pin "$git_pin" "${source_args[@]}"
