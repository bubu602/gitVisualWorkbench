# External macOS GUI pilot: GD010-C (partial, diagnostic only)

This pilot is **not** a Qt offscreen/preview exercise and does not use a preview-only
acceptance flag, Qt test object, internal IPC hook, or reference image. It drives
the actual production-identity installed executable using macOS Accessibility
and PID-targeted native keyboard events, captures the actual visible candidate
window, and independently observes source bytes. It is **not** a signature,
notarization, V3 formal screen pass, GD010-A (paused rebase isolation), GD010-B
(moved directory recovery) or comprehensive GD010-C acceptance. It has not yet
been run on native macOS.

## Runner requirements

- Dedicated, newly created, disposable macOS arm64 VM/account, logged in to an
  unlocked, visible graphical desktop; no user repositories, GitDock history,
  external credentials, private files, other active app sessions, or existing
  GitDock config. Never run in someone's actual daily-use account.
- The exact formal-candidate DMG, from the independently verified build commit
  with the formal production identity. Install from that DMG using the normal
  explicit installer workflow into `/Applications/GitDock.app`. Do not use
  preview packaging, ad hoc test builds, altered application binaries, or
  bypass Gatekeeper. Unsigned/ad-hoc candidate execution is a diagnostic only
  and must be authorized/possible under the native runner's normal security
  policy; if blocked, stop. The pilot does not install, sign, notarize or alter
  OS security configuration.
- Python 3.11+ and runner-installed mutually compatible versions of
  `pyobjc-framework-Cocoa`, `pyobjc-framework-Quartz`,
  `pyobjc-framework-ApplicationServices`. Installation is a separate runner
  setup step, not performed automatically by the script. Native tools
  `hdiutil`, `defaults`, `screencapture` and real approved native Git.
- Grant Accessibility and Screen Recording permission to the actual driver
  host/interpreter through System Settings, only for the isolated account.
  No automatic consent prompts or permission changes are requested. The
  preflight refuses unless both permissions are already granted. A visible
  window with observable accessibility labels and a working native directory
  chooser is mandatory. If labels differ on a particular macOS version, the
  pilot fails rather than choosing approximate controls.
- Provide independently pinned SHA-256 values for the exact DMG and approved Git
  binary. The app's candidate build JSON must match the independently expected
  full Git commit; the mounted read-only package's bundle tree must exactly
  match the installed bundle content, file modes and internal symlinks.
  This is package/content provenance, not trusted signing identity.
- Output is a new empty canonical directory outside all repository/installation
  data. The script creates its own bounded disposable fixture and accepts no
  user source repository path. All native Git calls target that fixture only.
  Use an output directory that can be safely inspected or retained for
  diagnostic evidence.

## Invocation (on the isolated runner only)

```sh
python3 tools/run_macos_native_ui_pilot.py \
  --isolated-runner \
  --package /absolute/canonical/GitDock.dmg \
  --package-sha256 <independently-verified-package-sha256> \
  --candidate <exact-full-source-commit> \
  --app /Applications/GitDock.app \
  --git /absolute/canonical/git \
  --git-sha256 <independently-approved-git-sha256> \
  --output /absolute/canonical/new-empty-evidence-directory
```

No arbitrary keyboard coordinates or other-app interaction. The exact process,
its bundle/executable paths and frontmost PID are checked before native input.
The actual trust confirmation must show the generated fixture path and approved
Git path before the pilot presses Cancel and then, separately, reopens the same
fixture and explicitly confirms. The ordinary product page must show the actual
fixture and branch, then the real recent repository row, before a positive
diagnostic report. Source SHA-256 inventory covers every regular file, directory,
mode and bytes (including `.git`) before, after cancellation, after open, and
after process termination. No config or Git object is modified by the pilot
outside its generated fixture; GitDock naturally updates the dedicated
account's normal recent preferences after successful verified open. Destroy the
dedicated disposable account/VM after preserving approved diagnostic artifacts.

The report and PNG files are native screenshots of the actual visible app
window, bound to the candidate process/window ID and content digest. A failed
or blocked execution emits a failure report and exits nonzero; incomplete
screenshots are diagnostic, not a pass. The report intentionally sets
`formal_release_approved=false`, `release_eligible=false` and
`signature_verified=false` regardless of success. Before true formal acceptance,
repeat a separately reviewed external driver on a signed/notarized approved
candidate, independently verify signature and notarization, review screenshot
and repository identity/source evidence, and execute remaining GD010 and V3
cases. No packaging or remote/native execution is performed here.

## Optional independent manual GitHub Actions workflow pair

The source-only workflow pair is intentionally **not** triggered by push or
normal CI. Neither workflow has been dispatched or validated on a native runner.
The candidate build workflow and external driver workflow are separate:
no automatically propagated package approval, no release/tag signing actions.

1. Make `.github/workflows/macos-unsigned-candidate.yml` and
   `.github/workflows/macos-native-ui-pilot.yml` available on the repository's
   default branch before relying on GitHub's manual workflow dispatch
   registration. A workflow file present only on a development branch may not
   be discoverable/dispatchable. Once registered, select the independently
   reviewed ref explicitly; the workflow refuses if the dispatch event SHA,
   requested full candidate commit, checkout HEAD/object format, and clean
   source do not match. No need to update or merge the default branch solely
   to simulate a successful dispatch.
2. Dispatch **macOS unsigned production identity candidate (diagnostic)** with
   the exact reviewed full source commit. It builds on native arm64 with the
   pinned workflow action revisions, Rust 1.101.0, Qt 6.8.3, native protobuf
   and Ninja, outside the source tree; preview smoke/preview packaging/testing
   are disabled, formal *candidate* identity only. The build's internal ad-hoc
   code seal is loader integrity, not a Developer ID signature. The output is
   a same-run diagnostic artifact containing precisely the DMG and
   `BUILD-ARTIFACT.json`. Read-only mount verification checks native arm64
   binary architectures, bundle identity, candidate provenance, ad-hoc
   resource integrity and complete bundle file manifest.
3. An independent reviewer checks the source commit, successful build run ID,
   artifact contents, DMG SHA256 and metadata. Do not use the build's own
   asserted checksum alone as authorization; download and independently hash
   the actual DMG. The second workflow has its own explicit package SHA256
   input and same-repository build run ID. Also independently pin the exact
   canonical native Git binary on the separate pilot host and verify its
   actual bytes and identity.
4. Configure the GitHub environment
   **macos-unsigned-ui-diagnostic-review** with an independent required
   reviewer and restrict access to trusted, reviewed repository refs before
   any runner is made available. The workflow cannot create or verify those
   organization-side protections. For a real dedicated GUI pilot use an
   independently prepared, ephemeral self-hosted macOS arm64 runner with the
   literal label `gitdock-macos-disposable-gui`, no reusable credentials or
   user files, and runner-side preinstalled/reviewed Python and PyObjC
   dependencies. Grant native permissions to that exact driver host only via
   the runner's normal System Settings. Do not use the user's normal Mac or
   ordinary self-hosted work machine. Destroy it after the run. Do not
   dispatch against an unreviewed branch or keep a reusable GUI runner bound
   to this workflow. The isolated acknowledgement is deliberately mandatory.
5. Dispatch **macOS installed external GD010 pilot (diagnostic)** on the same
   exact source commit, enter the reviewed candidate build run ID, approved
   independent package SHA256, canonical Git path and independent Git SHA256.
   Select the prepared `isolated-gui` runner only after the prerequisites above
   are verified, or `hosted` for a disposable hosted diagnostic (not an
   assumption that TCC is available). The workflow refuses any missing
   dependency, Accessibility/Screen Recording permission, active visible
   console, account isolation or evidence mismatch before copying executable
   code. It **does not install PyObjC automatically, request OS consent,
   reset TCC, tamper with quarantine, sign, notarize, apply Gatekeeper overrides,
   use sudo for candidate installation, or overwrite an existing app**.
   It copies the verified read-only DMG's bundle into the standard app location
   using native `ditto` (preserves xattrs/resource forks), then independently
   repeats the real external pilot.
6. A hosted runner may be unable to grant Accessibility/Screen Recording or
   may lack preinstalled PyObjC or an ordinary visible graphical session.
   That is a real blocked/failed diagnostic, not a skipped pass. The step
   should preserve the controlled failure in `install-outcome.json`; the
   always-run outcome step preserves explicit job failure even if an earlier
   step (checkout, download, dependencies) fails. No attempt is made to change
   the host security policy. A failed/canceled run is not formal evidence.
   The separate package build artifact can still be reviewed independently.
7. All artifacts, including success, are diagnostic only; no workflow is
   connected to publication, release gates, formal installer signoff,
   notarization or acceptance counters. Formal acceptance still requires the
   separately reviewed signed/notarized candidate, actual native full-screen
   visual and functional cases, and independent approvals described in the
   existing release gate.

No actual installer build, remote dispatch, or production permission changes
are part of this source checkpoint.
