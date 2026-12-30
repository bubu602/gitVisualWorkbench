# External Linux installed-candidate GD-010 pilot (unsigned, incomplete)

This is a **new diagnostic prerequisite**, not a formal V3, signed, installed-preview or source-test acceptance artifact. It drives actual ordinary production-identity GitDock from `/opt/gitdock/bin/GitDock`, without any test argument or app-side Qt test hook. It verifies its exact native `gitdock` DEB and installed payload against the independently supplied candidate commit and package SHA-256, plus the build's approved Git executable digest. It refuses the preview package, an uninstalled/extracted-only payload, mismatched package bytes, abnormal runtime, missing/ambiguous native accessibility controls, and changed repository bytes. It uses disposable synthetic Git source only, private isolated HOME/XDG, new D-Bus session and Xvfb display; it never opens the existing user's display/settings or repository.

## Dedicated native Linux runner invocation

Require the candidate's normal package dependencies, CJK fonts, plus distro `python3`, `python3-pyatspi`, `at-spi2-core`, `dbus`, `dbus-x11`, `xvfb`, `xauth`, `xdotool`, `openbox`, and `imagemagick`. Install the selected exact candidate DEB on a disposable runner with normal native `dpkg`/`apt` package installation, not merely extraction. Run the driver as the unprivileged runner user. Do not run package installation or the pilot on a user's existing workstation. No default candidate download, account login or installer signing is performed by this tool.

```sh
# On the dedicated runner only; package source and SHA independently approved.
sudo apt-get install -y python3-pyatspi at-spi2-core dbus dbus-x11 xvfb xauth xdotool openbox imagemagick fonts-noto-cjk
sudo apt-get install -y /absolute/path/to/GitDock-3.0.0-candidate-unsigned-Linux-x86_64.deb
/usr/bin/python3 tools/native_gd010_pilot.py \
  --package /absolute/path/to/GitDock-3.0.0-candidate-unsigned-Linux-x86_64.deb \
  --package-sha256 "$INDEPENDENT_EXPECTED_PACKAGE_SHA256" \
  --candidate "$EXACT_PACKAGE_SOURCE_COMMIT" \
  --git "$(readlink -f /usr/bin/git)" \
  --output /absolute/new/independent/pilot-output
```

The driver starts a private X11 window manager and ordinary app, identifies the exact external AT-SPI application PID, types the explicit disposable directory in the actual directory dialog, cancels first trust prompt (checks the fresh recent list remains empty), repeats and confirms the exact fixture/Git trust scope, verifies the real core subprocess points to the installed binary, returns to actual verified recent row and selected path, and grabs the visible PID-bound native main window via external X11 ImageMagick `import`. It closes through the real window manager and verifies source and installed inventory again. The diagnostics JSON is deliberately **not** a recognized formal acceptance manifest. An unsuccessful run produces `outcome=not_completed` with no completed screenshot. The driver does not inject private app state, fabricate pixels, compare visual fidelity to an original, test actual rebase-paused GD010-A or moved-directory GD010-B, claim all GD010-C, prove native signature, or authorize a release.

AT-SPI and actual candidate run are required to verify selector availability, locale/font behavior, UI actions and screenshot. On any runner with missing or ambiguous controls this pilot fails closed, rather than guessing or falling back to internal preview hooks. Pure helper tests are available with `/usr/bin/python3 -B -m unittest discover -s tools/tests -p test_native_gd010_pilot.py`; those tests check only provenance/physical inventory and screenshot-header validation, not native UI success.

An optional, manually dispatched `.github/workflows/linux-production-ui-pilot.yml` prepares the unsigned ordinary production identity with an **explicit independently approved Git digest** and exact reviewed candidate commit, then installs the exact artifact on a separate disposable Ubuntu runner and invokes the external driver unprivileged. The build-run package hash is passed to the diagnostic runner so changed artifact bytes are refused; it is only build-derived diagnostic provenance, not independent signed formal acceptance. An unavailable approval digest, different runner executable, selector, capture, install or package check fails closed. It is not triggered by routine CI or a source push, and no publish/sign/release action is present. A real independently signed candidate and independent reviewer still must repeat the exact full formal evidence contract.

The standalone workflow is source preparation only until it is available to the authorized runner. GitHub may require a `workflow_dispatch` workflow to be present on the repository's default branch; the formal development branch must not be merged or published merely to enable this diagnostic. Use an explicitly authorized reviewed CI workflow/ref or a dedicated disposable native runner if dispatch is unavailable, and keep the independent expected Git identity and exact artifact validation intact.
