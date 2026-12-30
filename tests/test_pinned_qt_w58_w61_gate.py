"""Synthetic structural assertions only; these fixtures never evidence UI execution."""
import json
import sys
import tempfile
import unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tools"))
import pinned_qt_w58_w61_gate as u
import pinned_qt_upload_gate as previous
import pinned_qt_w46_w47_gate as prior
import source_visual_manifest as v
import pinned_qt_w55_w57_gate as previous55
import pinned_qt_w52_w54_gate as previous52
import pinned_qt_w49_w51_gate as previous49
import v3_release_gate as g
import test_source_visual_manifest as source_tests

class W58W61GateTest(unittest.TestCase):
    def setup_evidence(self,root):
        out=root/"acceptance"/"pinned-qt-workbench-w58-w61";(out/"visual").mkdir(parents=True)
        for name in u.REQUIRED_SCOPES:
            kind,surface,size=v.SCOPED_FIXTURES[name]
            dims=size or ((1040,610) if name.startswith("GD-197") else (890,520))
            source_tests.SourceVisualManifestTest.scope_fixture(out/"visual",name,kind,surface,dims,dims)
        log=out/"qt-workbench-w58-w61.log"
        lines=[]
        for row in u.ROWS:
            fn,fmt=row.split(":")
            lines.extend([f"=== actual pinned Qt row {row} ===","PASS   : WorkspaceFlowTest::initTestCase()",
                          f"PASS   : WorkspaceFlowTest::{fn}({fmt})","PASS   : WorkspaceFlowTest::cleanupTestCase()","Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, 20ms",f"actual row {row} exit=0"])
        log.write_bytes(("\n".join(lines)+"\n").encode("utf-8"))
        return out
    def bind(self,out,success=True,visual_bound=True):
        visual=out/"visual";m=visual/"source-visual-manifest.json";m.unlink(missing_ok=True)
        status="success" if success else "failure";code=0 if success else 1
        if visual_bound:m.write_text(json.dumps(v.manifest(visual,g.BASE,"fixture","fixture-run",status)))
        log=out/"qt-workbench-w58-w61.log"
        data={"schema":"gitdock-source-only-pinned-qt-workbench-w58-w61-v1","candidate":g.BASE,
              "source_only":True,"installed_acceptance":False,"production_package":False,"test_status":"passed" if success else "failed",
              "exit_code":code,"core_sha256":"a"*64,"workspace_flow_test_sha256":"b"*64,"fixture_git_sha256":"c"*64,
              "hook_interpreter_required":False,"log_sha256":g.file_sha(log),"source_visual_manifest_sha256":g.file_sha(m) if visual_bound else None}
        (out/"manifest.json").write_text(json.dumps(data))
    def check(self,out,success=True,visual_bound=True):
        return u.validate(out,u.LANE,g.BASE,"fixture","fixture-run","success" if success else "failure",visual_bound,0 if success else 1)
    def test_exact_contract_and_each_actual_pass_exit(self):
        self.assertEqual(len(u.ROWS),12);self.assertEqual(len(u.REQUIRED_SCOPES),5)
        self.assertFalse(set(u.ROWS)&set(previous55.ROWS));self.assertFalse(u.REQUIRED_SCOPES&previous55.REQUIRED_SCOPES)
        self.assertFalse(set(u.ROWS)&set(previous52.ROWS));self.assertFalse(u.REQUIRED_SCOPES&previous52.REQUIRED_SCOPES)
        self.assertFalse(set(u.ROWS)&set(previous49.ROWS));self.assertFalse(u.REQUIRED_SCOPES&previous49.REQUIRED_SCOPES)
        self.assertEqual(len(previous.WORKBENCH_ROWS),12);self.assertEqual(len(previous.WORKBENCH_REQUIRED_SCOPES),34)
        self.assertEqual(len(prior.ROWS),16);self.assertEqual(len(prior.REQUIRED_SCOPES),32);self.assertFalse(set(u.ROWS)&set(prior.ROWS));self.assertFalse(u.REQUIRED_SCOPES&prior.REQUIRED_SCOPES)
        with tempfile.TemporaryDirectory() as name:
            out=self.setup_evidence(Path(name).resolve());self.bind(out)
            self.assertEqual(self.check(out),{"diagnostics_bound":"true","visual_bound":"true"})
            log=out/"qt-workbench-w58-w61.log";valid=log.read_text();row=u.ROWS[0];fn,fmt=row.split(":")
            self.assertEqual(set(u.FUNCTIONS[-2:]),{"threeWayFileActualLateSelectionAndFreshPath","selectedPackUnpackStaleRequiresFreshIndependentChoice"})
            for new in u.ROWS:
                new_fn,new_fmt=new.split(":")
                for changed in (valid.replace(f"PASS   : WorkspaceFlowTest::{new_fn}({new_fmt})\n","",1),valid.replace(f"actual row {new} exit=0",f"actual row {new} exit=1",1)):
                    log.write_bytes(changed.encode("utf-8"));self.bind(out)
                    with self.assertRaises(g.GateError):self.check(out)
            for changed in (valid.replace(f"PASS   : WorkspaceFlowTest::{fn}({fmt})\n","",1),
                            valid+f"PASS   : WorkspaceFlowTest::{fn}({fmt})\n",
                            valid+"SKIP   : WorkspaceFlowTest::Unexpected()\n",
                            valid.replace("Totals: 3 passed, 0 failed, 0 skipped","Totals: 2 passed, 0 failed, 1 skipped",1),
                            valid.replace("Totals: 3 passed, 0 failed, 0 skipped","Totals: 0 passed, 0 failed, 0 skipped",1),
                            valid.replace(f"=== actual pinned Qt row {row} ===",f"=== actual pinned Qt row {u.ROWS[1]} ===",1),
                            valid.replace(f"PASS   : WorkspaceFlowTest::{fn}({fmt})",f"PASS   : WorkspaceFlowTest::{fn}(sha256)",1),
                            valid.replace(f"actual row {row} exit=0",f"actual row {row} exit=1",1)):
                log.write_bytes(changed.encode("utf-8"));self.bind(out)
                with self.assertRaises(g.GateError):self.check(out)
    def test_reject_foreign_pass_and_disordered_lifecycle_terminal(self):
        with tempfile.TemporaryDirectory() as name:
            out=self.setup_evidence(Path(name).resolve());self.bind(out)
            log=out/"qt-workbench-w58-w61.log";valid=log.read_bytes()
            row=u.ROWS[0];fn,fmt=row.split(":")
            init=b"PASS   : WorkspaceFlowTest::initTestCase()\n"
            selected=f"PASS   : WorkspaceFlowTest::{fn}({fmt})\n".encode()
            cleanup=b"PASS   : WorkspaceFlowTest::cleanupTestCase()\n"
            totals=b"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, 20ms\n"
            exit_row=f"actual row {row} exit=0\n".encode()
            ordered=init+selected+cleanup+totals+exit_row
            self.assertIn(ordered,valid)
            for changed in (
                valid.replace(selected,selected+b"PASS : ForeignSuite::extra()\n",1),
                b"PASS : ForeignSuite::extra()\n"+valid,
                valid.replace(ordered,selected+init+cleanup+totals+exit_row,1),
                valid.replace(ordered,init+cleanup+selected+totals+exit_row,1),
                valid.replace(ordered,init+selected+totals+cleanup+exit_row,1),
                valid.replace(ordered,init+selected+exit_row+cleanup+totals,1),
                valid.replace(ordered,init+selected+cleanup+exit_row+totals,1),
                valid+b"diagnostic\0data\n",
            ):
                log.write_bytes(changed);self.bind(out)
                with self.assertRaises(g.GateError):self.check(out)
    def test_exact_lf_crlf_binding_and_lone_cr_refusal(self):
        with tempfile.TemporaryDirectory() as name:
            out=self.setup_evidence(Path(name).resolve());self.bind(out)
            log=out/"qt-workbench-w58-w61.log";lf=log.read_bytes();crlf=lf.replace(b"\n",b"\r\n")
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
    def test_unknown_foreign_and_changed_scope_refused(self):
        with tempfile.TemporaryDirectory() as name:
            out=self.setup_evidence(Path(name).resolve());self.bind(out)
            self.assertEqual(self.check(out),{"diagnostics_bound":"true","visual_bound":"true"})
            image=out/"visual"/sorted(u.REQUIRED_SCOPES)[0];raw=image.read_bytes();side=image.with_name(image.name+".scope.json");data=json.loads(side.read_text())
            image.unlink();side.unlink();self.bind(out)
            with self.assertRaises(g.GateError):self.check(out)
            # Unknown image is never a valid replacement, even on failed run.
            image.write_bytes(raw);self.bind(out,False)
            with self.assertRaises(g.GateError):self.check(out,False)
            side.write_text(json.dumps(data));self.bind(out)
            foreign=out/"visual"/"GD-095--objectInspectorNavigatesTreeAndReturns.png";foreign.write_bytes(raw);self.bind(out,False)
            with self.assertRaises(g.GateError):self.check(out,False)
            foreign.unlink();self.bind(out,False);self.assertEqual(self.check(out,False),{"diagnostics_bound":"true","visual_bound":"true"})
            bad={"captures":[{"path":image.name,"capture_scope":{"kind":"unknown","sidecar_verified":False}}]}
            with self.assertRaises(g.GateError):u.validate_w58_w61_partial(bad)
            side.write_text(json.dumps(dict(data,surface="foreign_surface")))
            with self.assertRaises(g.GateError):self.check(out,False)
            side.write_text(json.dumps(data));self.bind(out)
            image.write_bytes(raw+b"tamper")
            with self.assertRaises(g.GateError):self.check(out)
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
