"""Synthetic parser/identity tests only; never actual product execution evidence."""
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tools"))
import pinned_qt_w62_w65_gate as u
import pinned_qt_w58_w61_gate as previous
import v3_release_gate as g


class W62W65GateTest(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        root=Path(self.temp.name).resolve()
        self.out=root/"acceptance"/("pinned-qt-"+u.LANE)
        (self.out/"visual").mkdir(parents=True)
        self.work=root/"isolated";self.work.mkdir()
        self.core=root/"core-source";self.qt=root/"qt-source";self.git=root/"fixture-git"
        for p,data in ((self.core,b"synthetic core"),(self.qt,b"synthetic Qt"),(self.git,b"synthetic Git"),
                       (self.work/"gitdock-core",b"synthetic core"),(self.work/"workspace_flow_test",b"synthetic Qt")):
            p.write_bytes(data)
        self.log=self.out/("qt-"+u.LANE+".log")
        self.blocks=[]
        for row in u.ROWS:
            fn,fmt=row.split(":")
            self.blocks.append((f"=== actual pinned Qt row {row} ===\n"
                                "PASS   : WorkspaceFlowTest::initTestCase()\n"
                                f"PASS   : WorkspaceFlowTest::{fn}({fmt})\n"
                                "PASS   : WorkspaceFlowTest::cleanupTestCase()\n"
                                "Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, 20ms\n"
                                f"actual row {row} exit=0\n").encode())
        self.valid=b"".join(self.blocks)
        self.log.write_bytes(self.valid)
        self.bind()

    def bind(self,code=0,**changes):
        data={"schema":"gitdock-source-only-pinned-qt-"+u.LANE+"-v1","candidate":g.BASE,
              "platform":"ubuntu-24.04","run_id":"123","run_attempt":"1",
              "source_only":True,"installed_acceptance":False,"production_package":False,
              "test_status":"passed" if code==0 else "failed","exit_code":code,
              "core_sha256":g.file_sha(self.core),"workspace_flow_test_sha256":g.file_sha(self.qt),
              "fixture_git_sha256":g.file_sha(self.git),"log_sha256":g.file_sha(self.log),
              "capture_count":0,"hook_interpreter_required":False}
        data.update(changes)
        (self.out/"manifest.json").write_text(json.dumps(data))

    def validate(self,code=0,**changes):
        args=dict(out=self.out,candidate=g.BASE,platform="ubuntu-24.04",run_id="123",attempt="1",
                  exit_code=code,source_core=self.core,source_qt=self.qt,git_exe=self.git,work=self.work)
        args.update(changes)
        return u.validate(**args)

    def test_exact_named_contract(self):
        self.assertEqual(len(u.ROWS),8)
        self.assertEqual(len(set(u.ROWS)),8)
        self.assertFalse(set(u.ROWS)&set(previous.ROWS))
        self.assertEqual(set(u.FUNCTIONS),{"reuseCandidateActualLateSelectionAndFreshPath",
                        "mergeToolDiagnosticActualOriginalLogAndPassiveExit","archiveOriginActualLateSelection",
                        "legacyLineDiagnosticActualSelectedLogAndStalePath"})
        self.assertEqual(self.validate(),{"diagnostics_bound":"true","visual_bound":"false"})

    def test_missing_failed_duplicate_stray_wrong_format(self):
        row=u.ROWS[0];fn,fmt=row.split(":")
        for n in range(len(self.blocks)):
            missing=b"".join(self.blocks[:n]+self.blocks[n+1:])
            bad_exit=self.valid.replace(f"actual row {u.ROWS[n]} exit=0".encode(),f"actual row {u.ROWS[n]} exit=1".encode(),1)
            for raw in (missing,bad_exit):
                self.log.write_bytes(raw);self.bind()
                with self.assertRaises(g.GateError):self.validate()
        for raw in (self.valid+self.blocks[0],self.valid+b"PASS : ForeignSuite::extra()\n",
                    b"PASS : ForeignSuite::extra()\n"+self.valid,
                    self.valid.replace(f"PASS   : WorkspaceFlowTest::{fn}({fmt})".encode(),f"PASS   : WorkspaceFlowTest::{fn}(sha256)".encode(),1),
                    self.valid+b"SKIP : WorkspaceFlowTest::unexpected()\n",
                    self.valid+b"FAIL! : WorkspaceFlowTest::unexpected()\n",
                    self.valid+b"QFATAL : WorkspaceFlowTest::unexpected()\n",
                    self.valid+b"=== actual pinned Qt row malformed header ===\n",
                    self.valid+b"actual row malformed\n",
                    self.valid.replace(b"Totals: 3 passed, 0 failed, 0 skipped",b"Totals: 2 passed, 0 failed, 1 skipped",1),
                    self.valid.replace(b"Totals: 3 passed, 0 failed, 0 skipped",b"Totals: 0 passed, 0 failed, 0 skipped",1)):
            self.log.write_bytes(raw);self.bind()
            with self.assertRaises(g.GateError):self.validate()

    def test_lifecycle_total_exit_order(self):
        head,init,selected,cleanup,total,exit_row=self.blocks[0].splitlines(keepends=True)
        for parts in ((head,selected,init,cleanup,total,exit_row),(head,init,cleanup,selected,total,exit_row),
                      (head,init,selected,total,cleanup,exit_row),(head,init,selected,cleanup,exit_row,total),
                      (head,init,selected,cleanup,total,total,exit_row),
                      (head,init,selected,cleanup,total,exit_row,exit_row),
                      (head,init,cleanup,total,exit_row)):
            self.log.write_bytes(b"".join(parts)+b"".join(self.blocks[1:]));self.bind()
            with self.assertRaises(g.GateError):self.validate()

    def test_raw_digest_lf_crlf_and_controls(self):
        crlf=self.valid.replace(b"\n",b"\r\n")
        self.log.write_bytes(crlf)
        with self.assertRaises(g.GateError):self.validate()
        self.bind();self.assertEqual(self.validate()["diagnostics_bound"],"true")
        for raw in (crlf+b"\0",crlf.replace(b"\r\n",b"\r",1),crlf+b"\xff"):
            self.log.write_bytes(raw);self.bind()
            with self.assertRaises((g.GateError,UnicodeDecodeError)):self.validate()

    def test_shell_records_the_actual_pipeline_exit(self):
        # Shell wiring regression only. Never substitute synthetic output
        # for actual executed Qt rows on a hosted candidate.
        root=Path(__file__).resolve().parents[1]/"tools"
        for lane in ("w62_w65","w66_w67","w68_w69","w70","w71","w72","w73","w74","w75","w76","w77","w78"):
            source=(root/f"pinned_qt_workbench_{lane}.sh").read_text()
            self.assertEqual(source.count('codes=("${PIPESTATUS[@]}")'),1,lane)
            self.assertEqual(source.count('row_rc="${codes[0]}"'),1,lane)
            self.assertEqual(source.count('if (( codes[1] != 0 )); then row_rc=1; fi'),1,lane)
            self.assertEqual(source.count("printf 'actual row %s exit=%d\\n' " + '"$row" "$row_rc" | tee -a "$log"'),1,lane)
            self.assertNotIn("printf 'actual row %s exit=%s\\n' " + '"$row" | tee -a "$log"',source,lane)

    def test_direct_binary_digest_and_windows_native_name_boundaries(self):
        self.assertEqual(u.binary_digest(self.core),g.file_sha(self.core))
        if os.name=="nt":
            # Native fixture only: alias creation must make observation fail
            # closed. No installed or production file is involved.
            alias=self.core.with_name("core-linked")
            os.link(self.core,alias)
            try:
                with self.assertRaises(g.GateError):u.binary_digest(self.core)
                with self.assertRaises(g.GateError):u.binary_digest(alias)
            finally:
                alias.unlink()
            self.assertEqual(u.binary_digest(self.core),g.file_sha(self.core))
            self.assertEqual(self.validate()["diagnostics_bound"],"true")

    def test_exact_identity_and_independent_executables(self):
        for field,value in (("candidate","a"*64),("platform","macos-15"),("run_id","124"),("run_attempt","2"),
                            ("capture_count",1),("source_only",False),("installed_acceptance",True),("production_package",True),
                            ("core_sha256","d"*64),("fixture_git_sha256","e"*64),("workspace_flow_test_sha256","f"*64)):
            self.bind(**{field:value})
            with self.assertRaises(g.GateError):self.validate()
        self.bind()
        for path in (self.core,self.qt,self.git,self.work/"gitdock-core",self.work/"workspace_flow_test"):
            prior=path.read_bytes();path.write_bytes(prior+b"tamper")
            with self.assertRaises(g.GateError):self.validate()
            path.write_bytes(prior)
        self.assertEqual(self.validate()["diagnostics_bound"],"true")
        for changes in ({"run_id":"124"},{"attempt":"2"},{"platform":"fixture"},{"candidate":"a"*64}):
            with self.assertRaises(g.GateError):self.validate(**changes)

    def test_no_capture_or_extra_members_even_failure(self):
        for path in (self.out/"visual"/"anything.png",self.out/"visual"/"orphan.scope.json",self.out/"other.png",self.out/"foreign.txt"):
            path.write_bytes(b"unexpected")
            for code in (0,1):
                self.bind(code)
                with self.assertRaises(g.GateError):self.validate(code)
            path.unlink()
        nested=self.out/"visual"/"nested";nested.mkdir()
        self.bind()
        with self.assertRaises(g.GateError):self.validate()

    def test_failure_diagnostics_never_success(self):
        # Actual failed-run shape may retain only a bounded prefix and zero
        # selected PASS, but must have authentic ordered known invocation.
        head,init,selected,cleanup,total,exit_row=self.blocks[0].splitlines(keepends=True)
        self.log.write_bytes(head+init+b"FAIL! : WorkspaceFlowTest::fixture failure\n"+
                             cleanup+total.replace(b"3 passed, 0 failed",b"2 passed, 1 failed")+exit_row.replace(b"exit=0",b"exit=1"))
        self.bind(1)
        self.assertEqual(self.validate(1),{"diagnostics_bound":"true","visual_bound":"false"})
        self.bind(0)
        with self.assertRaises(g.GateError):self.validate()
        self.log.write_bytes(self.log.read_bytes()+b"PASS : ForeignSuite::bad()\n");self.bind(1)
        with self.assertRaises(g.GateError):self.validate(1)

if __name__=="__main__":unittest.main()
