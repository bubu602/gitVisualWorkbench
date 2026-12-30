"""Structural upload boundary tests only; no CI, native UI, or installer."""
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tools"))
import pinned_qt_upload_gate as u
import source_visual_manifest as v
import v3_release_gate as g
from test_source_visual_manifest import png


class PinnedQtUploadGateTest(unittest.TestCase):
    def fixture(self,root,valid,success=False):
        out=root/"acceptance"/"pinned-qt-flow02";(out/"visual").mkdir(parents=True)
        log=out/"qt-flow02.log";log.write_bytes(b"source test fixture log")
        data={"schema":"gitdock-source-only-pinned-qt-flow02-v1","candidate":g.BASE,
              "source_only":True,"installed_acceptance":False,"production_package":False,
              "test_status":"passed" if success else "failed","exit_code":0 if success else 1,
              "core_sha256":"a"*64,"workspace_flow_test_sha256":"b"*64,"fixture_git_sha256":"c"*64,
              "hook_interpreter_required":False,"log_sha256":g.file_sha(log),"source_visual_manifest_sha256":None}
        if valid:
            (out/"visual"/"GD-095--legacyFixture.png").write_bytes(png())
            result=v.manifest(out/"visual",g.BASE,"fixture","fixture-run","success" if success else "failure")
            m=out/"visual"/"source-visual-manifest.json";m.write_text(json.dumps(result),encoding="utf-8")
            data["source_visual_manifest_sha256"]=g.file_sha(m)
        (out/"manifest.json").write_text(json.dumps(data),encoding="utf-8")
        return out

    def check(self,out,valid,success=False):
        return u.validate(out,"flow02",g.BASE,"fixture","fixture-run","success" if success else "failure",valid,0 if success else 1)

    def test_valid_partial_failure_visual_upload_and_success(self):
        for success in (False,True):
            with self.subTest(success=success),tempfile.TemporaryDirectory() as root:
                out=self.fixture(Path(root).resolve(),True,success)
                self.assertEqual(self.check(out,True,success),{"diagnostics_bound":"true","visual_bound":"true"})

    def test_invalid_visual_subtree_withheld_without_deleting_evidence(self):
        with tempfile.TemporaryDirectory() as root:
            out=self.fixture(Path(root).resolve(),False)
            artifact=out/"visual"/"unbound.txt";artifact.write_text("unbound fixture data",encoding="utf-8")
            self.assertEqual(self.check(out,False),{"diagnostics_bound":"true","visual_bound":"false"})
            self.assertTrue(artifact.is_file())
            with self.assertRaises(g.GateError):self.check(out,False,True)

    def test_changed_extra_visual_or_wrong_manifest_digest_refused(self):
        with tempfile.TemporaryDirectory() as root:
            out=self.fixture(Path(root).resolve(),True)
            png_path=out/"visual"/"GD-095--legacyFixture.png"
            png_path.write_bytes(png(500,300))
            with self.assertRaises(g.GateError):self.check(out,True)
            png_path.write_bytes(png())
            (out/"visual"/"unexpected.txt").write_text("fixture",encoding="utf-8")
            with self.assertRaises(g.GateError):self.check(out,True)
            (out/"visual"/"unexpected.txt").unlink()
            with (out/"visual"/"source-visual-manifest.json").open("a",encoding="utf-8") as f:f.write("\n")
            with self.assertRaises(g.GateError):self.check(out,True)

    def test_diagnostic_tamper_refused_even_with_visual_unbound(self):
        with tempfile.TemporaryDirectory() as root:
            out=self.fixture(Path(root).resolve(),False)
            (out/"qt-flow02.log").write_bytes(b"changed")
            with self.assertRaises(g.GateError):self.check(out,False)

if __name__=="__main__":
    unittest.main()
