"""Pure source tests only. Never pretend Linux/mocks exercise a native GUI."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import windows_gd010 as pilot


class SourceTests(unittest.TestCase):
    def test_reject_unsafe_manifest_members(self):
        for value in ("../evil","C:/elsewhere","bin/../x","bin/x:ads","bin/NUL.exe",
                      "bin/space. ","bin/aux","bin/trailing.","bin//file","/absolute"):
            with self.subTest(value=value):
                self.assertFalse(pilot.relative_member(value))
        self.assertTrue(pilot.relative_member("bin/GitDock.exe"))

    def test_snapshot_observes_real_bytes_and_path_change(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d); f=p/"x"; f.write_bytes(b"one")
            before=pilot.snapshot(p)
            f.write_bytes(b"two")
            self.assertNotEqual(pilot.snapshot(p),before)
            f.rename(p/"y")
            self.assertNotEqual(pilot.snapshot(p).keys(),before.keys())

    def test_manifest_requires_independent_exact_digest_and_candidate(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d); package=p/"package.exe"; package.write_bytes(b"synthetic parser test only")
            manifest=p/"manifest.json"; candidate="1"*64
            manifest.write_text(json.dumps({"schema":"gitdock-external-native-payload-v1",
                "candidate":candidate,"package_sha256":pilot.hash_file(package),
                "files":dict.fromkeys(pilot.REQUIRED,"a"*64)}))
            digest=pilot.hash_file(manifest)
            self.assertEqual(pilot.load_manifest(manifest,digest,candidate,package)["candidate"],candidate)
            with self.assertRaises(pilot.Refusal):
                pilot.load_manifest(manifest,"0"*64,candidate,package)
            with self.assertRaises(pilot.Refusal):
                pilot.load_manifest(manifest,digest,"2"*64,package)
            package.write_bytes(b"changed")
            with self.assertRaises(pilot.Refusal):
                pilot.load_manifest(manifest,digest,candidate,package)

    def test_duplicate_json_refused(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/"json";p.write_text('{"candidate":"x","candidate":"y"}')
            with self.assertRaises(pilot.Refusal):pilot.unique_json(p)

    def test_without_disposable_native_permission_fails_closed(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d).resolve(); output=p/"result"
            invocation=[sys.executable,"-B",str(Path(pilot.__file__)),"--candidate","1"*64,
                        "--package",str(p/"never-exists.exe"),"--manifest",str(p/"missing.json"),
                        "--manifest-sha256","a"*64,"--git",str(p/"git.exe"),"--git-sha256","b"*64,
                        "--output",str(output)]
            result=subprocess.run(invocation,capture_output=True,timeout=15)
            self.assertNotEqual(result.returncode,0)
            report=json.loads((output/"report.json").read_text())
            self.assertEqual(report["failure"]["code"],"native_disposable_windows_vm_required")
            self.assertFalse(report["pilot_observations_passed"])
            self.assertFalse(report["formal_case_verified"])
            self.assertFalse(report["signed_candidate_verified"])
            self.assertFalse(report["release_eligible"])
            self.assertEqual(report["screenshots"],[])
            self.assertNotEqual(subprocess.run(invocation,capture_output=True,timeout=15).returncode,0)
            self.assertEqual(json.loads((output/"report.json").read_text()),report)


if __name__=="__main__":
    unittest.main()
