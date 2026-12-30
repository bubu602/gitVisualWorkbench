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
import test_source_visual_manifest as source_tests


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

    def test_flow03_policy_actual_scopes_require_explicit_bound_sidecars(self):
        with tempfile.TemporaryDirectory() as root:
            out=Path(root).resolve()/"acceptance"/"pinned-qt-flow03"
            directory=out/"visual";directory.mkdir(parents=True)
            log=out/"qt-flow03.log"
            lines="".join(f"PASS   : WorkspaceFlowTest::pinnedFlow03ActualGeneratedPolicyPreview({fmt})\n" for fmt in ("sha1","sha256"))
            log.write_text(lines,encoding="utf-8")
            for name in u.FLOW03_POLICY_SCOPES:
                scope,surface,size=v.SCOPED_FIXTURES[name]
                source_tests.SourceVisualManifestTest.scope_fixture(directory,name,scope,surface,size,size)
            # Independent GD229 legacy capture remains valid, not scoped.
            (directory/"GD-229-actual-generated-policy-refusal-preview--pinnedFlow03ActualGeneratedPolicyPreview--sha1.png").write_bytes(png())
            def bind(success):
                manifest=directory/"source-visual-manifest.json"
                if manifest.exists():manifest.unlink()
                status="success" if success else "failure"
                actual=v.manifest(directory,g.BASE,"fixture","fixture-run",status)
                manifest.write_text(json.dumps(actual),encoding="utf-8")
                data={"schema":"gitdock-source-only-pinned-qt-flow03-v1","candidate":g.BASE,
                      "source_only":True,"installed_acceptance":False,"production_package":False,
                      "test_status":"passed" if success else "failed","exit_code":0 if success else 1,
                      "core_sha256":"a"*64,"workspace_flow_test_sha256":"b"*64,"fixture_git_sha256":"c"*64,
                      "hook_interpreter_required":False,"log_sha256":g.file_sha(log),
                      "source_visual_manifest_sha256":g.file_sha(manifest)}
                (out/"manifest.json").write_text(json.dumps(data),encoding="utf-8")
                return u.validate(out,"flow03",g.BASE,"fixture","fixture-run",status,True,0 if success else 1)
            self.assertEqual(len(u.FLOW03_POLICY_SCOPES),4)
            for separator in ("\n","\r\n"):
                with self.subTest(separator=repr(separator)):
                    log.write_bytes(lines.replace("\n",separator).encode())
                    self.assertEqual(bind(True)["visual_bound"],"true")
                    for modified in (
                        lines.splitlines()[0]+"\n",
                        lines+lines,
                        lines.replace("(sha1)","(sha1) extra",1),
                        lines+"SKIP   : WorkspaceFlowTest::pinnedFlow03ActualGeneratedPolicyPreview(sha1)\n",
                        lines+"FAIL!  : WorkspaceFlowTest::pinnedFlow03ActualGeneratedPolicyPreview(sha1)\n",
                        lines+"QFATAL : WorkspaceFlowTest::pinnedFlow03ActualGeneratedPolicyPreview(sha1)\n",
                    ):
                        log.write_bytes(modified.replace("\n",separator).encode())
                        with self.assertRaises(g.GateError):bind(True)
            # A bare CR is not a native line ending and must never hide a
            # trailing failure or an extra diagnostic record.
            log.write_bytes((lines+"diagnostic\rhidden").encode())
            with self.assertRaises(g.GateError):bind(True)
            log.write_bytes(lines.encode())
            image=directory/sorted(u.FLOW03_POLICY_SCOPES)[0]
            image.with_name(image.name+".scope.json").unlink()
            with self.assertRaises(g.GateError):bind(True)
            # Correctly recorded failure still retains valid partial images.
            self.assertEqual(bind(False)["visual_bound"],"true")
            self.assertTrue(image.is_file())

    def workbench_fixture(self,root):
        # Structural fixture only: synthetic images/log lines here do not
        # claim actual Qt/native runtime or visual acceptance.
        out=root/"acceptance"/"pinned-qt-workbench-prototypes";(out/"visual").mkdir(parents=True)
        for name in u.WORKBENCH_REQUIRED_SCOPES:
            scope,surface,size=v.SCOPED_FIXTURES[name]
            source_tests.SourceVisualManifestTest.scope_fixture(out/"visual",name,scope,surface,size,size)
        log=out/"qt-workbench-prototypes.log"
        lines=[]
        for row in u.WORKBENCH_ROWS:
            fn,fmt=row.split(":")
            lines += [f"=== actual pinned Qt row {row} ===",
                      "PASS   : WorkspaceFlowTest::initTestCase()",
                      f"PASS   : WorkspaceFlowTest::{fn}({fmt})",
                      "PASS   : WorkspaceFlowTest::cleanupTestCase()",
                      f"actual row {row} exit=0"]
        log.write_text("\n".join(lines)+"\n",encoding="utf-8")
        return out

    def bind_workbench(self,out,success=True):
        visual=out/"visual";manifest=visual/"source-visual-manifest.json"
        if manifest.exists():manifest.unlink()
        status="success" if success else "failure"
        result=v.manifest(visual,g.BASE,"fixture","fixture-run",status)
        manifest.write_text(json.dumps(result),encoding="utf-8")
        data={"schema":"gitdock-source-only-pinned-qt-workbench-prototypes-v1","candidate":g.BASE,
              "source_only":True,"installed_acceptance":False,"production_package":False,
              "test_status":"passed" if success else "failed","exit_code":0 if success else 1,
              "core_sha256":"a"*64,"workspace_flow_test_sha256":"b"*64,"fixture_git_sha256":"c"*64,
              "hook_interpreter_required":False,"log_sha256":g.file_sha(out/"qt-workbench-prototypes.log"),
              "source_visual_manifest_sha256":g.file_sha(manifest)}
        (out/"manifest.json").write_text(json.dumps(data),encoding="utf-8")
        return result

    def check_workbench(self,out,success=True):
        return u.validate(out,"workbench-prototypes",g.BASE,"fixture","fixture-run",
                          "success" if success else "failure",True,0 if success else 1)

    def test_workbench_exact_required_rows_and_scopes(self):
        with tempfile.TemporaryDirectory() as root:
            out=self.workbench_fixture(Path(root).resolve())
            result=self.bind_workbench(out)
            self.assertEqual(len(u.WORKBENCH_ROWS),12)
            self.assertEqual(len(u.WORKBENCH_REQUIRED_SCOPES),34)
            self.assertEqual(len(result["captures"]),34)
            self.assertEqual(self.check_workbench(out),{"diagnostics_bound":"true","visual_bound":"true"})
            self.assertFalse(result["release_eligible"])
            log=out/"qt-workbench-prototypes.log";original=log.read_text()
            first=u.WORKBENCH_ROWS[0];fn,fmt=first.split(":")
            for separator in ("\n","\r\n"):
                with self.subTest(separator=repr(separator)):
                    log.write_bytes(original.replace("\n",separator).encode())
                    self.bind_workbench(out)
                    self.assertEqual(self.check_workbench(out)["visual_bound"],"true")
                    for modified in (
                        original.replace(f"PASS   : WorkspaceFlowTest::{fn}({fmt})\n","",1),
                        original+f"PASS   : WorkspaceFlowTest::{fn}({fmt})\n",
                        original+f"PASS   : WorkspaceFlowTest::{fn}({fmt}) extra\n",
                        original+ "PASS   : WorkspaceFlowTest::Unexpected(extra)\n",
                        original+"SKIP   : WorkspaceFlowTest::Unexpected()\n",
                        original+"FAIL!  : WorkspaceFlowTest::Unexpected()\n",
                        original+"QFATAL : WorkspaceFlowTest::Unexpected()\n",
                        original.replace(f"actual row {first} exit=0",f"actual row {first} exit=1",1),
                        original+f"actual row {first} exit=0\n",
                    ):
                        log.write_bytes(modified.replace("\n",separator).encode())
                        self.bind_workbench(out)
                        with self.assertRaises(g.GateError):self.check_workbench(out)
            log.write_bytes((original+"diagnostic\rhidden").encode());self.bind_workbench(out)
            with self.assertRaises(g.GateError):self.check_workbench(out)
            log.write_text(original);self.bind_workbench(out)
            self.assertEqual(self.check_workbench(out)["visual_bound"],"true")

    def test_workbench_unknown_scope_cannot_satisfy_success_but_partial_failure_is_retained(self):
        with tempfile.TemporaryDirectory() as root:
            out=self.workbench_fixture(Path(root).resolve())
            # A structurally valid image with no independently bound scope
            # is unknown; it must not substitute for the required live page.
            image=out/"visual"/sorted(u.WORKBENCH_REQUIRED_SCOPES)[0]
            sidecar=image.with_name(image.name+".scope.json");sidecar.unlink()
            partial=self.bind_workbench(out)
            self.assertEqual(sum(x["capture_scope"]["sidecar_verified"] for x in partial["captures"]),33)
            with self.assertRaises(g.GateError):self.check_workbench(out)
            # A failed actual stage may still retain valid partial diagnostic
            # artifacts without presenting them as a passed suite.
            self.bind_workbench(out,False)
            self.assertEqual(self.check_workbench(out,False),{"diagnostics_bound":"true","visual_bound":"true"})
            self.assertTrue(image.is_file())

if __name__=="__main__":
    unittest.main()
