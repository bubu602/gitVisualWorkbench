# Formal-candidate native install identity and signature verification

This mode prepares the intended production install identity for later independent signing and complete V3 acceptance. It never signs, publishes, tags, merges, uploads, or declares a formal release. Existing CI preview builds stay explicitly unpinned/unsigned and install separately.

## Candidate build
Use a clean, exact reviewed native checkout. Do not build the production-identity candidate with the preview-only acceptance entrypoints; a real external native UI driver and independent reviewer must inspect the signed installed candidate. Windows/Linux/macOS must ultimately use the same exact source commit.

Linux example (build and package outputs are outside the source checkout; the approved native executable and trusted SHA256 must already have been independently verified, not automatically granted by the runtime):
```sh
cmake -S . -B ../gitdock-build-candidate -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DGITDOCK_ENABLE_FORMAL_CANDIDATE_PACKAGING=ON \
  -DGITDOCK_CANDIDATE_COMMIT=<exact-commit> \
  -DGITDOCK_TRUSTED_GIT_EXECUTABLE=<canonical-approved-git> \
  -DGITDOCK_TRUSTED_GIT_SHA256=<independently-approved-sha256>
cmake --build ../gitdock-build-candidate --config Release
cpack --config ../gitdock-build-candidate/CPackConfig.cmake -C Release -B ../gitdock-candidate-dist
```

Windows/macOS use their existing native dependency/toolchain setup and the same explicit candidate flag/commit, without Linux-only Git pin arguments. Those platforms do not gain unsupported mutation functionality merely by packaging. The production-identity candidate installs as GitDock (Linux package `gitdock`, private prefix `/opt/gitdock` rather than preview); its artifact name explicitly contains `candidate-unsigned`. The build guard checks exact commit/clean checkout and selected Linux Git bytes at configuration, build and before packaging install. The installed provenance JSON records candidate, native architecture, version and build pin; no release is claimed. Ignored build files and the build environment still require independently reviewed clean CI provenance.

No unreviewed external Git binary is bundled. Linux's strictly gated ordinary writes work only with the independently approved exact selected executable matching the build pin; mismatching or system-updated Git must fail closed. macOS/Windows cannot currently claim Linux-specific ordinary writer capability. Safe portable trust enrollment, actual 235/705/15 acceptance, license/SBOM checks, and signing identities remain separate blockers.

## Sign and verify
Only the authorized release owner with the genuine signing identities may sign the exact generated package; this repository does not contain or request private keys or certificates. An authorized native runner can independently verify an already signed exact package with:

- Linux: `python tools/verify_native_candidate_signature.py --package <absolute.deb> --signature <absolute.sig> --keyring <approved-public-keyring> --expected-signer <approved-primary-fingerprint> --report <new-absolute.json>`. Native `gpgv` verifies a detached signature against the approved public keyring and exact primary fingerprint, then native `dpkg-deb` verifies the production package identity/architecture.
- Windows: use the same tool on native Windows with `--package <absolute.exe> --expected-signer <approved-certificate-sha256> --signtool <canonical-signtool.exe> --report <new-absolute.json>`; actual SignTool Authenticode policy/all signature verification plus PowerShell signer fingerprint, validity and timestamp.
- macOS: use native Apple Silicon with `--package <absolute.dmg> --expected-signer <approved-Team-ID> --report <new-absolute.json>`; native codesign strict verification, stapled notarization and Gatekeeper, then read-only mount the actual image and verify the contained GitDock.app and nested signature. Never auto-delete an uncertain mounted directory.

The verifier has no sign/submit/publish operation, refuses a mismatched signer, wrong architecture or changed package bytes, and writes a new signature observation file, not a release manifest. Actual native signing and verification must be performed with real authorized identities by native CI/release reviewers. The partial-source repository cannot declare any platform signature successful merely because the helper exists.

Then the external independent reviewer must bind actual installed candidate package bytes, signature, install/launch/upgrade/uninstall/dependency logs, exact original 235 screenshots/705 test assertions/15 flows and reference manifest to the same source candidate, and provide the verified external manifest SHA via the formal release gate. Only after independent complete acceptance and explicitly approved release actions can the result be called formal V3. No signed or official release has been produced by this preparation alone.
