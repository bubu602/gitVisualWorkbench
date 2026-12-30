# Opt-in unsigned Windows production-identity candidate and external pilot

Source-only workflow draft from exact `ac6712c3f514b7f293dbc89b7ba7a1fbbd04619e67fe7b480179024c360e3872`.
Manual workflow `windows-unsigned-candidate-pilot.yml`, no push/PR trigger,
no release/tag/signing, read-only repository permission and no persisted checkout
credentials. No native build, hosted runner invocation or installer execution
was performed while drafting this workflow. Native feasibility remains a blocker.

## Separate exact build and independent native review

1. Manually dispatch at the reviewed exact source candidate. Build-only is
   the default (`run_external_pilot=false`). Both native x64 Windows jobs detect
   SHA-1/SHA-256 checkout object format, use the immutable checkout action,
   verify event commit after checkout, and refuse changed source. The build
   checks tracked, untracked and ignored source state before configuration and
   after CPack. Build, dependency files, CPack stage and diagnostic output are
   outside source.
2. Build native Release with exactly the existing CI Rust 1.101.0, Qt 6.8.3
   (MSVC x64), native vcpkg release-only Protobuf triplet and NSIS. Configure
   production identity `GITDOCK_ENABLE_FORMAL_CANDIDATE_PACKAGING=ON`,
   candidate exact commit, preview packaging OFF, preview acceptance smoke
   OFF, and BUILD_TESTING OFF. Explicit check of CMakeCache and existing
   candidate source guard. No Windows compiled Git writer pin: unsupported
   Windows mutations remain unavailable. Native x64 UI/core PE identities and
   installed provenance are validated against the CPack staging tree.
3. Bind exact unsigned installer bytes, complete regular CPack staged payload
   (including private runtime files), exact source/run/attempt and manifest
   SHA256. Require a new unique CPack NSIS staging root; do not fallback to
   an installed tree or derive expected payload from the later UI installation.
   Artifact contains only one unsigned EXE, expected payload manifest and
   candidate-artifact context. By default it is a diagnostic build artifact,
   not a signed acceptance statement.
4. A different native Windows runner downloads the exact named same-run
   artifact and verifies expected commit, run/build-attempt and both SHA256
   values using the first job's outputs. An independent non-installing 7-Zip
   inspection requires actual NSIS type, a supported exact root or $INSTDIR
   layout, no unknown extra runtime files, safe unique archive member names
   and exact complete expected payload. Extract only verified expected file
   members into a new disposable temp root, compare every file SHA256, recheck
   provenance and x64 PE machines and rehash original inputs. NSIS-generated
   Uninstall.exe and inert installer metadata are not installed-runtime expected
   payload entries. Unknown archive layout, missing stage/NSIS/7-Zip, changed
   digest, failed command or unexpected member is refusal; never derive
   expected manifest from this extraction or later installed candidate.
   Logs and inspection report are separate from unsigned package artifact.
   No signature verification or independent human release approval is implied.

Job outputs bind exact build-run candidate/hash and named artifact run attempt
even if only the review job is rerun. A moving branch that no longer resolves
to the event's exact commit fails closed. The source tests validate parser and
refusal behavior only (not real NSIS extraction or native UI).

## External GUI pilot, opt-in and fail closed

The default build-only invocation does not install or drive a GUI, and records
`pilot_observations_passed=false`, status `not_requested`. To attempt the
already integrated external GD-010-C driver, explicitly set both
`run_external_pilot=true`, `approved_disposable_desktop=true` and enter the
independently approved exact actual native Git SHA256 (not PATH launcher or
wrapper). This attestation is required, not automatic VM proof. CI workflow
does not auto-enroll any Git binary or grant ordinary writer permissions.

The independent job only launches the actual NSIS installer if all archive
checks pass, the native user is in an active nonzero Windows session, actual
input desktop has name Default, an actual native foreground window exists,
the product profile and process set are fresh, and the canonical actual
native Git executable matches separately approved bytes. Before installing
the package, driver dependency environment must be fresh (Python 3.12 with
existing pinned direct UIA/Pillow dependencies), approved desktop and Git
hash must be present, and the preflight report must confirm observations.
The existing driver uses its normal installed no-argument app/actual native
UIA and physical screenshot path; no offscreen Qt, preview IPC, direct
preference modifications or synthetic screen generation. See
[windows-external-gd010-pilot.md](windows-external-gd010-pilot.md).

A GitHub-hosted Windows runner can be an ephemeral VM but need not have an
interactive unlocked UIA desktop. If it is headless, locked, not fresh, has
missing dependencies, or lacks approved Git pin, the pilot is blocked and
the job fails (retain separate diagnostic report, never assert success).
Use an independently authorized fresh interactive disposable native VM for
manual execution under the existing external pilot documentation when hosted
runner preflight fails. No personal desktop/user repository path is accepted.
No package uninstall is claimed, and VM disposal is the operator's duty.

## Unresolved approval/dependency and release boundaries

* Native runner image, VS toolchain, native Qt/protobuf/vcpkg/NSIS package
  dependencies and real 7-Zip NSIS layout still need actual run evidence and
  independent dependency/license/SBOM review. The workflow deliberately
  refuses missing NSIS rather than automatically installing an unreviewed
  installer tool; use approved preprovisioned runner or separately reviewed
  dependency setup. Immutable action revisions and fixed toolchain versions
  are reused from existing CI; the runner's vcpkg port bytes/version are
  logged, not a formally approved complete dependency pin. UI driver direct
  versions are pinned, transitive PyPI/dependency closure still requires
  independent review.
* Archived expected manifest is bound to actual pre-installer CPack staging
  and verified by separate CI archive extraction. This is independent
  machine inspection only, not the independent human release evaluator or
  a signed package review. A successful build does not imply a successful
  archive inspection, actual installation, GUI operation or any formal case.
* Signature identities, Authenticode signing, package install/upgrade/
  uninstall acceptance, complete GD-010 A/B/C and all 235/705/15 original
  cases, formal evidence review and release authorization remain separate.
  Every report's `signed_candidate_verified`, `formal_case_verified`,
  `formal_release_approved` and `release_eligible` are always false. No gate
  status, dev integration, release artifact publication or production capability
  changed by this workflow.
