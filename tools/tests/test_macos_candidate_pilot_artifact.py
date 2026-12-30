import json
from pathlib import Path
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch

TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TOOLS))
import macos_candidate_pilot_artifact as artifact
from run_macos_native_ui_pilot import PilotError, sha

COMMIT = "a" * 64
PIN = "b" * 64


class ArtifactSourceTests(unittest.TestCase):
    def metadata(self):
        return {"schema": "gitdock-macos-unsigned-candidate-artifact-v1",
                "candidate": COMMIT, "build_run_id": "12", "package_sha256": PIN,
                "platform": "Darwin", "architecture": "arm64",
                "formal_release_approved": False, "release_eligible": False,
                "bundle_manifest_sha256": "c" * 64}

    def test_independent_metadata_mismatch_refuses(self):
        data = self.metadata()
        self.assertEqual(artifact.validate_build_metadata(data, candidate=COMMIT,
                             run_id="12", package_sha256=PIN), data)
        for kwargs in [{"candidate": "d"*64, "run_id": "12", "package_sha256": PIN},
                       {"candidate": COMMIT, "run_id": "13", "package_sha256": PIN},
                       {"candidate": COMMIT, "run_id": "12", "package_sha256": "d"*64}]:
            with self.assertRaises(PilotError):
                artifact.validate_build_metadata(data, **kwargs)
        data["release_eligible"] = True
        with self.assertRaises(PilotError):
            artifact.validate_build_metadata(data, candidate=COMMIT, run_id="12", package_sha256=PIN)

    def test_missing_permission_blocks_before_mount_copy(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root).resolve()
            d = root / "artifact"
            d.mkdir()
            package = d / "GitDock-0.1.0-candidate-unsigned-Darwin-arm64.dmg"
            package.write_bytes(b"fixture unsigned artifact bytes")
            git = root / "git"
            git.write_bytes(b"fixture approved executable bytes")
            data = self.metadata()
            data["package_name"] = package.name
            data["package_sha256"] = sha(package)
            (d / "BUILD-ARTIFACT.json").write_text(json.dumps(data))
            args = SimpleNamespace(isolated_runner=True, candidate=COMMIT,
                package_sha256=sha(package), git_sha256=sha(git), git=git,
                directory=d, run_id="12")
            with patch.object(artifact, "native_macos"), patch.object(artifact, "Ax",
                    side_effect=PilotError("Accessibility permission missing; no pilot action")), \
                    patch.object(artifact, "inspect_mount") as mount:
                with self.assertRaises(PilotError):
                    artifact.install_for_pilot(args)
                mount.assert_not_called()

    def test_package_requires_unique_arm64_unsigned_candidate(self):
        with tempfile.TemporaryDirectory() as root:
            d = Path(root).resolve()
            wrong = d / "GitDock-preview-Darwin-arm64.dmg"
            wrong.write_bytes(b"fixture")
            with self.assertRaises(PilotError):
                artifact.read_package(d)
            wrong.unlink()
            exact = d / "GitDock-0.1.0-candidate-unsigned-Darwin-arm64.dmg"
            exact.write_bytes(b"fixture")
            self.assertEqual(artifact.read_package(d), exact)
            wrong.write_bytes(b"fixture")
            with self.assertRaises(PilotError):
                artifact.read_package(d)


if __name__ == "__main__":
    unittest.main()
