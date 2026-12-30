"""Source-only parser, provenance and refusal tests; no native installer/UI."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import windows_candidate_artifact as candidate
import windows_gd010 as pilot


def listing(names):
    return "7-Zip synthetic parser fixture only\nType = Nsis\n\n----------\n"+ "\n\n".join(
        "Path = "+name+"\nSize = 10\nAttributes = A" for name in names)+"\n"


class CandidateInspectionSource(unittest.TestCase):
    def test_native_archive_exact_layout_variants(self):
        files={"bin/GitDock.exe":"a"*64,"share/gitdock/candidate-provenance.json":"b"*64}
        for prefix in ("","$INSTDIR/"):
            with self.subTest(prefix=prefix):
                entries=candidate.archive_listing(listing([prefix+x for x in files]+["$PLUGINSDIR/System.dll","[NSIS].nsi"]))
                actual,members=candidate.select_archive_payload(entries,files)
                self.assertEqual(actual,prefix)
                self.assertEqual(set(members),{prefix+x for x in files})

    def test_reject_traversal_alias_unrecognized_archive(self):
        for names in (["../outside"],["bin/GitDock.exe","bin/gitdock.exe"],["bin/x:ads"],["$PLUGINSDIR/../escape"]):
            with self.subTest(names=names),self.assertRaises(pilot.Refusal):
                candidate.archive_listing(listing(names))
        with self.assertRaises(pilot.Refusal):candidate.archive_listing("Type = 7z\n----------\nPath = foo\nSize = 1")

    def test_reject_partial_or_additional_runtime(self):
        files={"bin/GitDock.exe":"a"*64,"bin/gitdock-core.exe":"b"*64}
        for names in (["bin/GitDock.exe"],["bin/GitDock.exe","bin/gitdock-core.exe","bin/unknown.dll"],
                      ["bin/GitDock.exe","bin/gitdock-core.exe","$INSTDIR/bin/GitDock.exe","$INSTDIR/bin/gitdock-core.exe"]):
            with self.subTest(names=names),self.assertRaises(pilot.Refusal):
                candidate.select_archive_payload(candidate.archive_listing(listing(names)),files)

    def test_nonapproved_desktop_refuses_before_install(self):
        with tempfile.TemporaryDirectory() as directory:
            report=Path(directory).resolve()/"result.json"
            proc=subprocess.run([sys.executable,"-B",str(Path(candidate.__file__)),"preflight",
                                 "--git-sha256","a"*64,"--report",str(report)],capture_output=True,timeout=20)
            self.assertNotEqual(proc.returncode,0)
            observed=json.loads(report.read_text())
            self.assertEqual(observed["failure"]["code"],"explicit_disposable_desktop_approval_required")
            self.assertFalse(observed["interactive_desktop_observed"])
            self.assertFalse(observed["release_eligible"])
            self.assertFalse(observed["signed_candidate_verified"])

    def test_inspection_requires_real_native_context(self):
        if sys.platform=="win32":self.skipTest("non-Windows source refusal only")
        with tempfile.TemporaryDirectory() as directory:
            path=Path(directory).resolve()
            report=path/"result.json"
            proc=subprocess.run([sys.executable,"-B",str(Path(candidate.__file__)),"inspect","--dist",str(path),
                                "--candidate","1"*64,"--run-id","1","--run-attempt","1","--package-sha256","a"*64,
                                "--manifest-sha256","b"*64,"--report",str(report)],capture_output=True,timeout=20)
            self.assertNotEqual(proc.returncode,0)
            observed=json.loads(report.read_text())
            self.assertFalse(observed["independent_archive_inspection_verified"])
            self.assertFalse(observed["release_eligible"])


if __name__=="__main__":
    unittest.main()
