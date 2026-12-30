"""Synthetic structural assertions only; these fixtures never evidence UI execution."""
import json
import sys
import tempfile
import unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tools"))
import pinned_qt_w55_w57_gate as u
import pinned_qt_upload_gate as previous
import pinned_qt_w46_w47_gate as prior
import source_visual_manifest as v
import pinned_qt_w52_w54_gate as previous52
import pinned_qt_w49_w51_gate as previous49
import v3_release_gate as g
import test_source_visual_manifest as source_tests

class W55W57GateTest(unittest.TestCase):
    def setup_evidence(self,root):
        out=root/"acceptance"/"pinned-qt-workbench-w55-w57";(out/"visual").mkdir(parents=True)
        for name in u.REQUIRED_SCOPES:
            kind,surface,size=v.SCOPED_FIXTURES[name]
            source_tests.SourceVisualManifestTest.scope_fixture(out/"visual",name,kind,surface,size,size)
        for name in u.LEGACY_UNKNOWN:(out/"visual"/name).write_bytes(source_tests.png(640,400))
        log=out/"qt-workbench-w55-w57.log"
        lines=[]
        for row in u.ROWS:
            fn,fmt=row.split(":")
            lines.extend([f"=== actual pinned Qt row {row} ===","PASS   : WorkspaceFlowTest::initTestCase()",
                          f"PASS   : WorkspaceFlowTest::{fn}({fmt})","PASS   : WorkspaceFlowTest::cleanupTestCase()",f"actual row {row} exit=0"])
        log.write_bytes(("\n".join(lines)+"\n").encode("utf-8"))
        return out
    def bind(self,out,success=True,visual_bound=True):
        visual=out/"visual";m=visual/"source-visual-manifest.json";m.unlink(missing_ok=True)
        status="success" if success else "failure";code=0 if success else 1
        if visual_bound:m.write_text(json.dumps(v.manifest(visual,g.BASE,"fixture","fixture-run",status)))
        log=out/"qt-workbench-w55-w57.log"
        data={"schema":"gitdock-source-only-pinned-qt-workbench-w55-w57-v1","candidate":g.BASE,
              "source_only":True,"installed_acceptance":False,"production_package":False,"test_status":"passed" if success else "failed",
              "exit_code":code,"core_sha256":"a"*64,"workspace_flow_test_sha256":"b"*64,"fixture_git_sha256":"c"*64,
              "hook_interpreter_required":False,"log_sha256":g.file_sha(log),"source_visual_manifest_sha256":g.file_sha(m) if visual_bound else None}
        (out/"manifest.json").write_text(json.dumps(data))
    def check(self,out,success=True,visual_bound=True):
        return u.validate(out,u.LANE,g.BASE,"fixture","fixture-run","success" if success else "failure",visual_bound,0 if success else 1)
    def test_exact_contract_and_each_actual_pass_exit(self):
        self.assertEqual(len(u.ROWS),12);self.assertEqual(len(u.REQUIRED_SCOPES),4);self.assertEqual(len(u.LEGACY_UNKNOWN),1)
        self.assertFalse(set(u.ROWS)&set(previous52.ROWS));self.assertFalse(u.REQUIRED_SCOPES&previous52.REQUIRED_SCOPES)
        self.assertFalse(set(u.ROWS)&set(previous49.ROWS));self.assertFalse(u.REQUIRED_SCOPES&previous49.REQUIRED_SCOPES)
        self.assertEqual(len(previous.WORKBENCH_ROWS),12);self.assertEqual(len(previous.WORKBENCH_REQUIRED_SCOPES),34)
        self.assertEqual(len(prior.ROWS),16);self.assertEqual(len(prior.REQUIRED_SCOPES),32);self.assertFalse(set(u.ROWS)&set(prior.ROWS));self.assertFalse(u.REQUIRED_SCOPES&prior.REQUIRED_SCOPES)
        with tempfile.TemporaryDirectory() as name:
            out=self.setup_evidence(Path(name).resolve());self.bind(out)
            self.assertEqual(self.check(out),{"diagnostics_bound":"true","visual_bound":"true"})
            log=out/"qt-workbench-w55-w57.log";valid=log.read_text();row=u.ROWS[0];fn,fmt=row.split(":")
            self.assertEqual(set(u.FUNCTIONS[-2:]),{"archWorkbenchActualMaskedSourceAndLateScope","migrationGuiEnvironmentPreservesActualSelection"})
            for new in u.ROWS:
                new_fn,new_fmt=new.split(":")
                for changed in (valid.replace(f"PASS   : WorkspaceFlowTest::{new_fn}({new_fmt})\n","",1),valid.replace(f"actual row {new} exit=0",f"actual row {new} exit=1",1)):
                    log.write_bytes(changed.encode("utf-8"));self.bind(out)
                    with self.assertRaises(g.GateError):self.check(out)
            for changed in (valid.replace(f"PASS   : WorkspaceFlowTest::{fn}({fmt})\n","",1),
                            valid+f"PASS   : WorkspaceFlowTest::{fn}({fmt})\n",
                            valid+"SKIP   : WorkspaceFlowTest::Unexpected()\n",
                            valid.replace(f"actual row {row} exit=0",f"actual row {row} exit=1",1)):
                log.write_bytes(changed.encode("utf-8"));self.bind(out)
                with self.assertRaises(g.GateError):self.check(out)
    def test_exact_lf_crlf_binding_and_lone_cr_refusal(self):
        with tempfile.TemporaryDirectory() as name:
            out=self.setup_evidence(Path(name).resolve());self.bind(out)
            log=out/"qt-workbench-w55-w57.log";lf=log.read_bytes();crlf=lf.replace(b"\n",b"\r\n")
            self.assertNotEqual(u.digest(lf),u.digest(crlf))
            log.write_bytes(crlf)
            with self.assertRaises(g.GateError):self.check(out) # old raw digest fails
            self.bind(out);self.assertEqual(self.check(out),{"diagnostics_bound":"true","visual_bound":"true"})
            row=u.ROWS[0];fn,fmt=row.split(":")
            for changed in (crlf.replace(b"\r\n",b"\r",1),
                            crlf+b"stray\r",crlf+b"\xff",
                            crlf+f"PASS   : WorkspaceFlowTest::{fn}({fmt})\r\n".encode(),
                            crlf+b"SKIP   : WorkspaceFlowTest::Unexpected()\r\n",
                            crlf.replace(f"actual row {row} exit=0".encode(),f"actual row {row} exit=1".encode(),1)):
                log.write_bytes(changed);self.bind(out)
                with self.assertRaises((g.GateError,UnicodeDecodeError)):self.check(out)
    def test_legacy_never_substitutes_or_accepts_foreign(self):
        with tempfile.TemporaryDirectory() as name:
            out=self.setup_evidence(Path(name).resolve());self.bind(out)
            self.assertEqual(self.check(out),{"diagnostics_bound":"true","visual_bound":"true"})
            image=out/"visual"/sorted(u.LEGACY_UNKNOWN)[0];raw=image.read_bytes();image.unlink();self.bind(out)
            with self.assertRaises(g.GateError):self.check(out)
            image.write_bytes(raw);foreign=out/"visual"/"GD-095--objectInspectorNavigatesTreeAndReturns.png";foreign.write_bytes(raw);self.bind(out,False)
            with self.assertRaises(g.GateError):self.check(out,False)
            foreign.unlink();self.bind(out,False);self.assertEqual(self.check(out,False),{"diagnostics_bound":"true","visual_bound":"true"})
            bad={"captures":[{"path":image.name,"capture_scope":{"kind":"workbench_wide","sidecar_verified":True}}]}
            with self.assertRaises(g.GateError):u.validate_w55_w57_partial(bad)
    def test_partial_and_unbound_are_not_success(self):
        with tempfile.TemporaryDirectory() as name:
            out=self.setup_evidence(Path(name).resolve());image=out/"visual"/sorted(u.REQUIRED_SCOPES)[0]
            side=image.with_name(image.name+".scope.json");side.unlink();self.bind(out)
            with self.assertRaises(g.GateError):self.check(out)
            self.bind(out,False)
            with self.assertRaises(g.GateError):self.check(out,False)
            self.bind(out,False,False);self.assertEqual(self.check(out,False,False),{"diagnostics_bound":"true","visual_bound":"false"})
            self.assertTrue(image.exists());image.unlink()
            self.bind(out,False,True);self.assertEqual(self.check(out,False,True),{"diagnostics_bound":"true","visual_bound":"true"})

if __name__=="__main__":unittest.main()
