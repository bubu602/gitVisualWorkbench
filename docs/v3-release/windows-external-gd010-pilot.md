# External Windows UIA pilot: GD-010-C (unsigned, diagnostic only)

Base `a47e865f5817f445e749a29a63c96ce2ae9a057ce322d606a95015825349796f`.
Reference GD-010 physical PDF page 51; exact canonical page row SHA256
`2c278a2a0add4316b7e5a642597d58e8a29d3f5e32f5f6b632fc5b9c67050380`
and GD-010-C case SHA256
`f0d1afe7c380934b2aeff9776b2cdd25835c7003f6dc8dd6c29e9f20348eef65`.
The pilot exercises cancellation and reopening; it does **not** claim A
(paused-rebase worktree isolation), B (moved-directory handling), all C
variants, visual design parity, signed package acceptance, install/upgrade/
uninstall acceptance, or formal release. No source fixture, PNG, reference
PDF, private data, signing material or actual native evidence is checked in.

## Run boundary

Use a disposable, freshly provisioned native Windows 11/Server desktop VM,
logged into a throwaway interactive local account, with a visible unlocked
desktop, working UI Automation provider, native Qt runtime, no existing
GitDock install/process/profile, no private repository/data, no overlay/remote
input, and sufficient screen resolution (prefer 1600x900 or larger).
Do not run on the developer or owner's desktop. The `--disposable-vm` flag
is explicit operator attestation, not an automated proof of VM isolation.
An ordinary hosted Windows CI build runner is not guaranteed to supply an
interactive visible desktop; if focus, UIA patterns or capture fail, preserve
the refusal and use an independently authorized interactive test VM. No
offscreen platform plugin, fake bitmap, preview entrypoint, injected widget
tests, IPC, direct preference edits, keyboard coordinates guessed from images,
or fallbacks to other processes.

Build exact candidate using existing production-identity packaging instructions
in [native-candidate-packaging.md](native-candidate-packaging.md), with
`GITDOCK_ENABLE_FORMAL_CANDIDATE_PACKAGING=ON` and
`GITDOCK_ENABLE_ACCEPTANCE_SMOKE=OFF`; the CMake guard rejects preview hooks in
this build. An independent build/package reviewer must provide an immutable
expected payload manifest, obtained from independently inspected exact
candidate package contents or the reviewed candidate's independent staged NSIS
payload (not from this pilot installation). All regular installed payload files,
including DLLs, plugins, core, UI and provenance, must be listed with exact
SHA256. Omit only the NSIS-generated root Uninstall.exe. Require canonical
package name `GitDock-<version>-candidate-unsigned-Windows-<arch>.exe`, package
SHA256, native source commit, and manifest SHA256 communicated independently.
Do not synthesize expected hashes by hashing this pilot's installed files.

Manifest exact schema:
```json
{
  "schema": "gitdock-external-native-payload-v1",
  "candidate": "<exact 40 or 64 lowercase hex source commit>",
  "package_sha256": "<independently verified exact installer SHA256>",
  "files": {
    "bin/GitDock.exe": "<actual UI SHA256>",
    "bin/gitdock-core.exe": "<actual core SHA256>",
    "bin/Qt6Core.dll": "<actual Qt core SHA256>",
    "bin/Qt6Gui.dll": "<actual Qt GUI SHA256>",
    "bin/Qt6Widgets.dll": "<actual Qt Widgets SHA256>",
    "share/gitdock/candidate-provenance.json": "<actual provenance SHA256>"
  }
}
```
The shown entries are a required minimum, not a complete payload manifest.
The installer itself remains unsigned and is only executed on explicit
authorization in the disposable VM. The driver verifies the package against
the independently pinned manifest before and after installation/run, refuses
pre-existing profile/product, calls actual NSIS into a fresh random local
directory, checks all installed file hashes and only allows the known generated
uninstaller beyond the manifest. It checks provenance's exact source commit,
production candidate state and no compiled Windows Git writer pin, installer
version and native UI/core PE machine identities. It launches the exact
installed normal UI and observes that its actual native child process is
the exact installed sibling core. This binds an actual candidate installation;
does not verify a signature or approve dependency trust closure.

Install driver dependencies into a separate Python venv on the test VM:
```powershell
python -m venv C:\GD010PilotDriver
C:\GD010PilotDriver\Scripts\python.exe -m pip install -r tools/external-ui/requirements-windows.txt
C:\GD010PilotDriver\Scripts\python.exe -B tools/external-ui/test_windows_gd010.py -v
C:\GD010PilotDriver\Scripts\python.exe -B tools/external-ui/windows_gd010.py `
  --disposable-vm `
  --candidate <reviewed-exact-commit> `
  --package 'C:\Candidate\GitDock-0.1.0-candidate-unsigned-Windows-AMD64.exe' `
  --manifest 'C:\Candidate\independent-payload.json' `
  --manifest-sha256 <independent-manifest-sha256> `
  --git 'C:\Program Files\Git\mingw64\bin\git.exe' `
  --git-sha256 <independently-approved-native-Git-sha256> `
  --output 'C:\Candidate\GD010-external-ui-run'
```
Use the canonical actual approved native Git executable, not an ambient shim
or arbitrary executable. The output directory must not exist and must be
outside the source checkout. Current runner source tests (5) only validate
manifest/hash/path guards, actual physical test snapshot changes and refusal
without native disposable VM authorization; they do not run Windows UIA.

## External observations

* New private disposable synthetic A/B Git repositories are created with
  committed, staged, unstaged and untracked content. Native Git is pinned;
  maintenance, hooks, global Git config, remote and user source data are absent.
  A full bounded physical source snapshot (directory/file identity, length,
  mtime, mode, link count and every file SHA256) precedes install/open; exact
  original source state is checked after cancellation and again on exit,
  including failure cleanup. No app-driven repository mutation is authorized.
* Standard production GUI executable starts with **no arguments** and no
  preview probe. Native UIA finds exact main window by PID and visible title,
  observes the actual recent-repositories table/grid and expected row count.
* Opens synthetic A through actual directory chooser. Native keyboard only
  types into the observed focused location Edit of the owned dialog. Requires
  visible trust dialog with exact fixture path, approved native Git path and
  read-only warning; explicit real Yes only on A. Actual installed core child
  process path is verified.
* Returns to real GD-010, requires one authorized row and persistent preferences.
  Selects synthetic B, verifies its trust dialog, clicks real Cancel, requires
  one unchanged authorized recent row and exact unchanged QSettings recents,
  favorites and observed data. Exits normally, restarts the actual installed
  application, verifies A only and identical persisted preference values.
  Uses real recent open button on A with observed selected path, reauthorizes
  exact path/Git, verifies actual native installed core and the one retained
  recent row; checks unchanged recents/favorites membership. Only authorized
  last-observed timestamps may update.
* Physical native desktop crop only, captured by Pillow ImageGrab with
  verified foreground HWND/PID, per-monitor DPI awareness, non-occluded
  visible bounds and top-level z-order verification. Exact PNG bytes, SHA256
  and actual dimensions recorded per screenshot. No synthetic PNG or source
  widget screenshot. Capture failure makes pilot fail.
* Output is a new report.json and captured PNGs. JSON has fixed reference
  hashes, candidate/package/manifest/UI/core/Git digest, source before/after
  hashes, observation flags and sanitized failure code; no raw arbitrary
  exception strings or registry data. PNGs contain only synthetic fixture UI
  and test VM paths. Keep report/PNGs as a separate explicitly unsigned
  diagnostic artifact. A nonzero exit is refusal, and missing report is no
  evidence. Never treat artifact presence alone as a pass.

The tiny fixture and fresh installation are left inside the disposable VM
on purpose, including after uncertainty: do not recursively remove unknown
files or use an uninstaller against a possibly unrelated environment. Discard
the VM using the operator's normal infrastructure. No native GUI execution,
screenshots, signing, workflow invocation or package compilation was performed
while implementing this pilot. The report **always** keeps
`signed_candidate_verified=false`, `formal_case_verified=false`,
`formal_release_approved=false`, and `release_eligible=false`.
The independent formal gate remains unchanged.
