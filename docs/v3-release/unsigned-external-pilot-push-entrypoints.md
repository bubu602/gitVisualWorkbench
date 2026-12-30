# Dedicated unsigned external GD010 pilot entrypoints

These are **diagnostic** workflows, not signed or formal release jobs. They
exist because a workflow_dispatch file on a sprint branch may not yet be
discoverable on the repository's default branch. The only new push triggers
are the explicitly named pilot branch on each platform. Both use the exact
event SHA; every manual dispatch requires an explicit candidate that equals
the dispatch SHA. The existing exact clean checkout and package/artifact
review checks remain. Do not merge dev/main just to discover a workflow.

## Windows

An explicitly approved push of an exact candidate to `ci/v3-pilot-windows`
queues `windows-unsigned-candidate-pilot.yml`: unsigned native x64 package
build, independently downloaded artifact and native NSIS archive inspection.
No GUI attempt is implied by the push. It records `not_requested` unless
the independent operator has explicitly configured all relevant repository
variables:

* `GITDOCK_WINDOWS_PILOT_RUN_EXTERNAL=true` requests the additional pilot.
* `GITDOCK_WINDOWS_PILOT_APPROVED_DISPOSABLE_DESKTOP=true` explicitly attests
  the fresh disposable desktop/account (not a user's machine).
* `GITDOCK_WINDOWS_PILOT_APPROVED_GIT_SHA256`: independently reviewed exact
  actual native executable, not wrapper, not a digest auto-enrolled by CI.

Missing desktop/Git approval when a GUI is requested is a blocked native
preflight, never an installer launch or a formal pass. Even with approvals
the native desktop probe must pass independently before install. The
original manual workflow still requires the same separate explicit inputs.

## macOS

An explicitly approved push of an exact candidate to `ci/v3-pilot-macos`
queues the native arm64 unsigned DMG builder and the separate native GD010
diagnostic workflow. They are deliberately independent; the latter will not
read an automatically supplied build output as independent approval. The
push diagnostic uses the hosted runner only and existing
`macos-unsigned-ui-diagnostic-review` environment; a self-hosted disposable
GUI runner remains manual-only and explicitly selected/approved.

To run the independent diagnostic after reviewing the actual build, the
operator must provide separately approved repository variables (never filled
by the build workflow):

* `GITDOCK_MACOS_PILOT_APPROVED_BUILD_RUN_ID`: exact successful candidate build run.
* `GITDOCK_MACOS_PILOT_APPROVED_PACKAGE_SHA256`: independently reviewed DMG digest.
* `GITDOCK_MACOS_PILOT_APPROVED_GIT_PATH` and
  `GITDOCK_MACOS_PILOT_APPROVED_GIT_SHA256`: reviewed canonical actual native Git.
* `GITDOCK_MACOS_PILOT_APPROVED_DISPOSABLE_GUI=true`: explicit fresh disposable
  GUI account acknowledgment, no user data nor existing app.

Without separately reviewed inputs the independent diagnostic fails closed
and preserves workflow-outcome (if the job is allowed to start). After actual
artifact review, use an exact-candidate re-run of the independent pilot if
the approved values are available to that run; if unavailable, do not
substitute self-generated approval or another SHA. The artifact downloader
still uses the separately reviewed run ID in the same repository, and the
installer checks candidate/run/package digest and native prerequisites. No
automatic Accessibility or Screen Recording grant, no self-hosted fallback.

The Linux pilot workflow and its independently approved build-time Git pin
remain entirely unchanged. Both added push routes retain unsigned identity,
`release_eligible=false`, no signing, no release authority and no ordinary
writer authorization. Actual native jobs and independent review still
required; a source syntax test is not an installed GUI observation.
