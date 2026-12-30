"""Native diagnostic tests. Non-Windows refusal is tested, not a native pass."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

PROBE = Path(__file__).resolve().parents[1] / "probe_windows_private_vault.py"
OBSERVATIONS = {
    "protected_same_volume_directory", "create_new_file_flush_readback",
    "foreign_target_preserved", "handle_relative_no_replace_publication",
    "reparse_rejected", "hardlink_rejected", "inherited_dacl_rejected",
}


class VaultProbe(unittest.TestCase):
    def invoke(self, report):
        return subprocess.run([sys.executable, str(PROBE), "--report", str(report)],
                              capture_output=True, text=True, timeout=90)

    def test_existing_report_not_overwritten(self):
        with tempfile.TemporaryDirectory() as d:
            report = Path(d) / "report.json"
            report.write_bytes(b"foreign")
            self.assertNotEqual(self.invoke(report).returncode, 0)
            self.assertEqual(report.read_bytes(), b"foreign")

    @unittest.skipUnless(os.name == "nt", "requires native Windows")
    def test_native_actual_fixture(self):
        # CI supplies an absolute new artifact path; local execution uses a
        # disposable report. The artifact survives failure for investigation.
        with tempfile.TemporaryDirectory() as d:
            report = Path(os.environ.get("GITDOCK_WINDOWS_VAULT_REPORT", Path(d) / "report.json"))
            result = self.invoke(report)
            observed = json.loads(report.read_text(encoding="utf-8"))
            self.assertFalse(observed["namespace_crash_durability_verified"])
            self.assertFalse(observed["production_writes_authorized"])
            self.assertFalse(observed["installed_package_verified"])
            self.assertEqual(result.returncode, 0, (observed, result.stderr))
            self.assertTrue(observed["primitive_observations_passed"])
            self.assertEqual(observed["observations"], dict.fromkeys(OBSERVATIONS, True))
            self.assertIsInstance(observed["directory_flush"]["returned_success"], bool)

    @unittest.skipIf(os.name == "nt", "non-Windows refusal only")
    def test_non_windows_fail_closed(self):
        with tempfile.TemporaryDirectory() as d:
            report = Path(d) / "report.json"
            self.assertNotEqual(self.invoke(report).returncode, 0)
            observed = json.loads(report.read_text(encoding="utf-8"))
            self.assertFalse(observed["primitive_observations_passed"])
            self.assertFalse(observed["namespace_crash_durability_verified"])
            self.assertFalse(observed["production_writes_authorized"])
            self.assertEqual(observed["observations"], {})


if __name__ == "__main__":
    unittest.main()
