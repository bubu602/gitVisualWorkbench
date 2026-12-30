"""Validate candidate source guard on disposable real Git repositories.
No synthetic signature, signing credentials, formal release, or app installer.
"""
import hashlib
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GIT = shutil.which("git")
CMAKE = shutil.which("cmake")


@unittest.skipUnless(GIT and CMAKE, "native Git and CMake required for configuration guard test")
class FormalCandidateGuardTest(unittest.TestCase):
    def fixture(self, fmt):
        td = tempfile.TemporaryDirectory()
        self.addCleanup(td.cleanup)
        work = Path(td.name)
        source = work / "source"
        source.mkdir()
        env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
        env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_TERMINAL_PROMPT="0")
        def git(*args):
            return subprocess.run([GIT, "-C", str(source), *args], env=env,
                                  check=True, capture_output=True, text=True).stdout.strip()
        git("init", "-q", "--template=", "-b", "main", "--object-format=" + fmt)
        (source / "tracked").write_text("original\n", encoding="utf-8")
        git("add", "--", "tracked")
        git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
            "commit", "-q", "-m", "fixture")
        return work, source, git("rev-parse", "HEAD")

    def guard(self, source, commit, trusted=None, pin=None):
        args = [CMAKE, "-DSOURCE_DIR=" + str(source), "-DGIT_EXE=" + str(GIT),
                "-DEXACT_COMMIT=" + commit]
        if trusted is not None:
            args.extend(["-DTRUSTED_GIT=" + str(trusted), "-DTRUSTED_GIT_SHA=" + str(pin)])
        args.extend(["-P", str(ROOT / "cmake" / "VerifyCandidateSource.cmake")])
        return subprocess.run(args, capture_output=True, text=True, timeout=20)

    def test_actual_clean_exact_dual_format_and_refuse_dirty(self):
        for fmt in ("sha1", "sha256"):
            with self.subTest(fmt=fmt):
                work, source, commit = self.fixture(fmt)
                self.assertEqual(self.guard(source, commit).returncode, 0)
                self.assertNotEqual(self.guard(source, "0" * len(commit)).returncode, 0)
                self.assertNotEqual(self.guard(source, commit[:12]).returncode, 0)
                (source / "tracked").write_text("changed\n", encoding="utf-8")
                self.assertNotEqual(self.guard(source, commit).returncode, 0)
                (source / "tracked").write_text("original\n", encoding="utf-8")
                self.assertEqual(self.guard(source, commit).returncode, 0)
                (source / "untracked").write_text("extra\n", encoding="utf-8")
                self.assertNotEqual(self.guard(source, commit).returncode, 0)

    def test_pin_file_bytes_are_independently_rechecked(self):
        work, source, commit = self.fixture("sha1")
        # Guard unit fixture, not a Git executable or a signing identity.
        approved = work / "approved-fixture"
        approved.write_bytes(b"exact fixture bytes")
        sha = hashlib.sha256(approved.read_bytes()).hexdigest()
        self.assertEqual(self.guard(source, commit, approved, sha).returncode, 0)
        approved.write_bytes(b"substituted fixture bytes")
        self.assertNotEqual(self.guard(source, commit, approved, sha).returncode, 0)
        self.assertNotEqual(self.guard(source, commit, approved.parent, sha).returncode, 0)
        if os.name != "nt":
            alias = work / "symlink"
            alias.symlink_to(approved)
            current = hashlib.sha256(approved.read_bytes()).hexdigest()
            self.assertNotEqual(self.guard(source, commit, alias, current).returncode, 0)


if __name__ == "__main__":
    unittest.main()
