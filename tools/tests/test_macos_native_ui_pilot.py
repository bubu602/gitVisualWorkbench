import importlib.util
import json
from pathlib import Path
import plistlib
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("pilot", Path(__file__).parents[1] / "run_macos_native_ui_pilot.py")
pilot = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pilot)


class NativePilotSourceTests(unittest.TestCase):
    def test_source_snapshot_is_sensitive_to_bytes_modes_and_rejects_links(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name).resolve()
            (root / ".git").mkdir()
            file = root / ".git/index"
            file.write_bytes(b"one")
            baseline = pilot.manifest(root)
            file.write_bytes(b"two")
            self.assertNotEqual(baseline, pilot.manifest(root))
            file.write_bytes(b"one")
            self.assertEqual(baseline, pilot.manifest(root))
            file.chmod(0o700)
            self.assertNotEqual(baseline, pilot.manifest(root))
            (root / "link").symlink_to(file)
            with self.assertRaises(pilot.PilotError):
                pilot.manifest(root)
            self.assertEqual(pilot.manifest(root, allow_internal_links=True)["link"][0], "link")
            (root / "link").unlink()
            (root / "link").symlink_to(root.parent)
            with self.assertRaises(pilot.PilotError):
                pilot.manifest(root, allow_internal_links=True)

    def test_provenance_rejects_preview_or_wrong_commit(self):
        with tempfile.TemporaryDirectory() as name:
            app = Path(name).resolve() / "GitDock.app"
            (app / "Contents/Resources").mkdir(parents=True)
            (app / "Contents/MacOS").mkdir()
            for binary in ("GitDock", "gitdock-core"):
                (app / "Contents/MacOS" / binary).write_bytes(b"fixture")
            (app / "Contents/Info.plist").write_bytes(plistlib.dumps(
                {"CFBundleIdentifier": "com.gitdock.workbench", "CFBundleExecutable": "GitDock"}))
            data = {"schema": "gitdock-native-candidate-build-v1", "candidate": "a"*64,
                    "native_system": "Darwin", "native_processor": "arm64",
                    "formal_release_approved_at_packaging": False,
                    "requires_independent_native_signature_and_v3_acceptance": True}
            record = app / "Contents/Resources/candidate-provenance.json"
            record.write_text(json.dumps(data))
            self.assertEqual(pilot.provenance(app, "a"*64), data)
            with self.assertRaises(pilot.PilotError):
                pilot.provenance(app, "b"*64)
            data["formal_release_approved_at_packaging"] = True
            record.write_text(json.dumps(data))
            with self.assertRaises(pilot.PilotError):
                pilot.provenance(app, "a"*64)

    def test_non_native_platform_refuses_before_side_effects(self):
        with patch.object(pilot.platform, "system", return_value="Linux"), \
             patch.object(pilot, "compare_package") as package:
            with self.assertRaises(pilot.PilotError):
                pilot.pilot(None, {})
            package.assert_not_called()


if __name__ == "__main__":
    unittest.main()
