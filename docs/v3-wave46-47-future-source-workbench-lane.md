# Held W46–W48 future dedicated source lane

This is source preparation only. The previous W44/W45 step and its predicates,
status and artifact paths remain unchanged. The reviewed CI75 parser correction
is incorporated; the new lane is separately wired into held source, not launched.
No actual native, Qt, visual fidelity, installed or release approval is
claimed. Wait for separate integrated candidate review and authorized launch.

If the next reviewed source candidate is launched, an explicit Linux-only
step invokes `tools/pinned_qt_workbench_w46_w47.sh` after the existing
ordinary Qt and build-pinned native core are available. Pass the actual
candidate as `EXPECTED_COMMIT`, the runner/run identity and existing normal
CI environment. The lane uses the already built pinned core, adjacent
private executable copies, per-row isolated HOME/cache/config/runtime,
actual Qt test names/data rows, no skip acceptance, and fixed bounded
timeouts. It does not alter installation/package output.

Mandatory actual distinct rows (each SHA-1 and SHA-256, 16 total):

- GD111/112: `referenceWorkbenchActualMergedAndExactScopes`
- GD118: `identityVariablePageActualShellAndRoles`
- GD125/135: `reportWorkbenchActualMetricsAndPrivacy`
- GD113: `refUpdateWorkbenchActualConditionsAndLateScope` (read-only; no update)
- GD114: `symbolicWorkbenchActualChainAndLateScope` and
  `symbolicWorkbenchActualDetachedHead`
- GD046: `replacementWorkbenchActualOneShot` (strict private native fixture)
- GD162: `localPreviewWorkbenchActualPortScopes` (disposable local socket,
  never starts a product service)

The separate `pinned_qt_w46_w47_gate.py` requires the 16 actual successful
rows, their distinct real exit records and exactly the 32 explicit scoped
PNG/sidecar pairs. Scope names and viewport binding remain fixed to their
audited actual fixtures; some screenshots are intentionally SHA-1 only
while geometry/behavior runs both formats. Unknown/legacy images cannot
substitute. Valid failed runs keep independently hashed diagnostics and
only genuine bound partial captures; incorrect or unrelated visual files
are withheld. The isolated lane's successful structural unit tests do not
represent native execution. No artifact upload or workflow activation is
performed by this source change. The explicit Linux step has a 45-minute
ceiling for at most fourteen 120-second and two 240-second rows, each with
five seconds kill grace. Only the corresponding formal Linux job ceiling
increases by 45 minutes. The existing matrix already disables fail-fast.
