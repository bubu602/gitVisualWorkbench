# CI60 macOS selected listener diagnostic

Exact candidate 945b5b18989759da7bb93711385ce9eb5663eddfd4c0b4b884c3475ec31e5f84,
run 52690520364, job 163065928266: macOS desktop source suite 8/16 CTest
entries passed. The blank native message-title failures and three modal
timeouts repeat CI59 and are handled by the later separate wave21 source
changes. No native rerun of those fixes was in this candidate.

The new failure in
`storageStaticAndCapabilityObservedWithoutServiceLaunch` was
"actual selected daemon listener observation mismatch" in GD-148 phase 1.
A real GD-148 result dialog appeared. The old compound assertion did not
record which predicate failed, so the exact runtime cause is not established.
The core is intentionally conservative on non-Linux: both listener tables
remain unknown, never zero-as-observed or a service-stop claim. It echoes the
selected port and the existing response router checks the exact request scope.

This follow-up replaces the platform-dependent static integer prompt with a
named, real QDialog / QSpinBox and explicit OK/Cancel. The actual visible
integer and the typed readback must match, with no change to the bounded port
range, default, request scope, no-bind/no-connect policy or core behavior.
The fixture chooses 29418 in the real integer control, independently checks
the visible locale-aware value, uses the actual enabled OK button, then
asserts exact typed daemon/tree/port, no history, coherent observation flags
and displayed counts. Non-Linux requires both unknown flags and zero internal
counts. If it fails again the per-predicate diagnostic now identifies the
failing condition and actual receipt port. Existing source byte-preservation
and local archive fallback assertions remain unchanged. The patch is
source-only; native macOS execution and a genuine GD-148 capture remain pending.
