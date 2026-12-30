"""Native signature verification tests. Test identity is disposable and never release evidence."""
import os
import platform
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import verify_native_candidate_signature as v


class IdentityTest(unittest.TestCase):
    def test_explicit_primary_pinned_signature(self):
        primary, sub = "A" * 40, "B" * 40
        out = f"[GNUPG:] VALIDSIG {sub} 2026-01-01 123 0 4 0 1 8 00 {primary}\n"
        self.assertEqual(v.verified_openpgp_identity(out, primary), (primary, sub))
        with self.assertRaises(v.SignatureError):
            v.verified_openpgp_identity(out, sub)
        with self.assertRaises(v.SignatureError):
            v.verified_openpgp_identity(out + "[GNUPG:] REVKEYSIG fixture\n", primary)
        with self.assertRaises(v.SignatureError):
            v.verified_openpgp_identity(out + out, primary)
        with self.assertRaises(v.SignatureError):
            v.verified_openpgp_identity("[GNUPG:] GOODSIG fixture\n", primary)


@unittest.skipUnless(platform.system() == "Linux" and all(shutil.which(x) for x in ("gpg", "gpgv", "dpkg-deb")),
                     "native gpg, gpgv and dpkg-deb tools required")
class NativeLinuxSignatureTest(unittest.TestCase):
    def test_actual_disposable_key_sign_verify_and_reject_tamper_or_wrong_signer(self):
        with tempfile.TemporaryDirectory(prefix="gd-signature-unit-") as name:
            root = Path(name).resolve()
            home = root / "gpg-home"
            home.mkdir(mode=0o700)
            staging = root / "package"
            (staging / "DEBIAN").mkdir(parents=True)
            (staging / "DEBIAN" / "control").write_text(
                "Package: gitdock\nVersion: 0.0.0\nArchitecture: amd64\n"
                "Maintainer: Fixture <fixture@example.invalid>\nDescription: disposable signature test\n",
                encoding="utf-8")
            package = root / "fixture.deb"
            def call(*args):
                return subprocess.run([str(x) for x in args], capture_output=True, check=True,
                                      timeout=40).stdout
            call("dpkg-deb", "--build", staging, package)
            # Entire signing key created inside the test temp directory; no
            # actual candidate, user key, network or release authority.
            prefix = ["gpg", "--batch", "--homedir", home]
            call(*prefix, "--pinentry-mode", "loopback", "--passphrase", "",
                 "--quick-generate-key", "GitDock disposable fixture <fixture@example.invalid>",
                 "ed25519", "sign", "1d")
            records = call(*prefix, "--with-colons", "--fingerprint").decode().splitlines()
            fingerprint = next(r.split(":")[9] for r in records if r.startswith("fpr:"))
            keyring, sig = root / "fixture.gpg", root / "fixture.sig"
            keyring.write_bytes(call(*prefix, "--export", fingerprint))
            call(*prefix, "--pinentry-mode", "loopback", "--passphrase", "",
                 "--local-user", fingerprint, "--output", sig, "--detach-sign", package)
            log = []
            result = v.verify(package, fingerprint, signature=sig, keyring=keyring, log=log)
            self.assertEqual(result["signer"], fingerprint)
            self.assertFalse(result["formal_release_approved"])
            self.assertEqual(result["result"], "pass")
            with self.assertRaises(v.SignatureError):
                v.verify(package, "0" * 40, signature=sig, keyring=keyring, log=[])
            with package.open("ab") as f:
                f.write(b"tampered")
            with self.assertRaises(v.SignatureError):
                v.verify(package, fingerprint, signature=sig, keyring=keyring, log=[])


if __name__ == "__main__":
    unittest.main()
