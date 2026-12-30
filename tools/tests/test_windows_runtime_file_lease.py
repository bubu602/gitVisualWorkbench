"""Non-Windows refusal and exact native Windows inert-file observations."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

PROBE=Path(__file__).resolve().parents[1]/"probe_windows_runtime_file_lease.py"

class RuntimeFileLease(unittest.TestCase):
    def invoke(self,path):
        return subprocess.run([sys.executable,"-B",str(PROBE),"--report",str(path)],
                              capture_output=True,text=True,timeout=60)
    def check_never_authorized(self,result):
        for key in ("dependency_trust_closure_verified","loader_containment_verified",
                    "namespace_crash_durability_verified","production_writes_authorized",
                    "installed_package_verified"):
            self.assertIs(result[key],False)
    def test_existing_report_unchanged(self):
        with tempfile.TemporaryDirectory() as p:
            report=Path(p)/"report.json";report.write_bytes(b"foreign")
            self.assertNotEqual(self.invoke(report).returncode,0)
            self.assertEqual(report.read_bytes(),b"foreign")
    @unittest.skipIf(os.name=="nt","non-Windows refusal only")
    def test_non_windows_refusal(self):
        with tempfile.TemporaryDirectory() as p:
            report=Path(p)/"report.json"; self.assertNotEqual(self.invoke(report).returncode,0)
            observed=json.loads(report.read_text()); self.assertFalse(observed["primitive_observations_passed"])
            self.check_never_authorized(observed)
    @unittest.skipUnless(os.name=="nt","native Windows evidence only")
    def test_native_synthetic_alias_sharing(self):
        with tempfile.TemporaryDirectory() as p:
            report=Path(os.environ.get("GITDOCK_WINDOWS_RUNTIME_LEASE_REPORT",str(Path(p)/"report.json")))
            r=self.invoke(report); observed=json.loads(report.read_text()); self.check_never_authorized(observed)
            self.assertEqual(r.returncode,0,(observed,r.stderr))
            self.assertTrue(observed["primitive_observations_passed"])
            for key in ("preexisting_writer_denial","original_write_denial","original_delete_denial",
                        "alias_write_denial","alias_delete_denial"):
                self.assertEqual(observed[key],32)
            self.assertEqual(observed["fixture_hardlink_count"],2)
            self.assertTrue(observed["independent_copy_single_link"])
            self.assertTrue(observed["post_release_writer_openable"])

if __name__=="__main__":
    unittest.main()
