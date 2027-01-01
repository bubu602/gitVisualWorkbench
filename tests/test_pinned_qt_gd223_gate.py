"""Synthetic parser/shard-selection tests only, never actual product evidence."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/"tools"))
import pinned_qt_gd223_gate as u
import v3_release_gate as gate


MARKERS=("XFAIL","XPASS","BPASS","BFAIL","BFAIL!","BXFAIL","BXPASS","BSKIP","BSKIP!")

def log(fmt,elapsed=42):
    return (f"PASS   : WorkspaceFlowTest::initTestCase()\n"
            f"PASS   : WorkspaceFlowTest::{u.CASE}({fmt})\n"
            f"PASS   : WorkspaceFlowTest::cleanupTestCase()\n"
            f"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, {elapsed}ms\n").encode()


class Gd223Gate(unittest.TestCase):
    def test_exact_rows_and_no_double_credit(self):
        self.assertEqual(u.ROWS,tuple(f"{u.CASE}:{fmt}" for fmt in ("sha1-missing","sha256-missing","sha1-configured","sha256-stale","sha1-close","sha256-stale-config")))
        import pinned_qt_gd013_gate as old
        import pinned_qt_gd013_catalog_gate as catalog
        import pinned_qt_w75_gate as w75
        import pinned_qt_gd153_gate as prior_gd153
        import pinned_qt_gd189_retained_gate as prior_retained
        self.assertFalse(set(u.ROWS)&(set(old.ROWS)|set(catalog.ROWS)|set(w75.ROWS)|set(prior_gd153.ROWS)|set(prior_retained.ROWS)))
        self.assertEqual(len(old.ROWS),2)
        self.assertEqual(len(old.REQUIRED_SCOPES),2)
        for fmt in u.DATA_ROWS:
            self.assertEqual(u.validate_row(log(fmt),fmt),42)
            self.assertEqual(u.validate_row(log(fmt).replace(b"\n",b"\r\n"),fmt),42)
            self.assertEqual(u.validate_row(log(fmt,160000),fmt),160000)
            for other in u.DATA_ROWS:
                if other!=fmt:
                    with self.assertRaises(gate.GateError):u.validate_row(log(other),fmt)
        for foreign in ("sha1","sha256","sha256-configured","sha1-stale","sha256-close"):
            with self.assertRaises(gate.GateError):u.validate_row(log(foreign),foreign)

    def test_missing_foreign_wrong_order_skip_failure_and_budget(self):
        raw=log("sha1-missing")
        a,b,c,d=raw.splitlines(keepends=True)
        for invalid in (a+c+d,a+b+b+c+d,b+a+c+d,a+c+b+d,a+b+d+c,
                        a+b+c+d+d,raw.replace(b"(sha1-missing)",b"(sha256-missing)"),
                        raw.replace(b"3 passed",b"0 passed"),
                        raw.replace(b"0 skipped",b"1 skipped"),
                        raw+b"SKIP : foreign\n",raw+b"FAIL! : foreign\n",
                        raw+b"QFATAL : foreign\n",raw+b"PASS : foreign\n",
                        raw+b"\0",raw.replace(b"\n",b"\r",1),raw+b"\xff",
                        raw[:-1],raw+b"  XPASS : foreign\n",raw.replace(b"PASS   :",b" PASS  :",1),
                        log("sha1-missing",160001),log("sha1-missing",999999999999999999)):
            with self.subTest(invalid=invalid[:70]):
                with self.assertRaises((gate.GateError,UnicodeError)):u.validate_row(invalid,"sha1-missing")

    def test_all_nine_unexpected_terminal_forms_both_formats(self):
        for fmt in u.DATA_ROWS:
            raw=log(fmt);a,b,c,d=raw.splitlines(keepends=True)
            for marker in MARKERS:
                for identity in (f"WorkspaceFlowTest::{u.CASE}({fmt})","Foreign::x()"):
                    for indent in (""," \t"):
                        extra=f"{indent}{marker}   : {identity}\n".encode()
                        for invalid in (extra+raw,a+b+extra+c+d,raw+extra):
                            with self.subTest(fmt=fmt,marker=marker,identity=identity,indent=indent):
                                with self.assertRaises(gate.GateError):u.validate_row(invalid,fmt)

    def test_discovery_requires_exact_single_column(self):
        raw=("first\n"+u.CASE+"\nlast\n").encode()
        self.assertEqual(u.validate_discovery(raw),["first",u.CASE,"last"])
        for invalid in (b"first\nlast\n",raw+u.CASE.encode()+b"\n",raw+b"last\n",
                        raw+b"bad-name\n",raw+b"\n",raw[:-1],raw+b"\0",
                        raw.replace(b"\n",b"\x0b",1)):
            with self.assertRaises(gate.GateError):u.validate_discovery(invalid)

    def test_manifest_exact_raw_and_pins(self):
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp).resolve()
            out=root/"acceptance"/u.LANE;out.mkdir(parents=True)
            work=root/"work";work.mkdir()
            paths=[root/"core",root/"qt",root/"git"]
            for path,copy in zip(paths,(work/"gitdock-core",work/"workspace_flow_test",None)):
                path.write_bytes(path.name.encode())
                if copy is not None:copy.write_bytes(path.read_bytes())
            pins=tuple(u.binary_digest(p) for p in paths)
            discovery=("other\n"+u.CASE+"\n").encode()
            for fmt in u.DATA_ROWS:
                (out/f"qt-{fmt}.log").write_bytes(log(fmt))
                (out/f"qt-{fmt}.log.functions").write_bytes(discovery)
            exits=out/"row-exits.tsv";exact_exits="".join(f"{row}\t0\n" for row in u.ROWS).encode();exits.write_bytes(exact_exits)
            ctx=dict(candidate="a"*64,platform="ubuntu-24.04",run_id="123",attempt="1",
                     source_core=paths[0],source_qt=paths[1],git_exe=paths[2],
                     work=work,expected_pins=pins)
            actual=u.bind(out,**ctx)
            self.assertEqual(tuple(row["row"] for row in actual["rows"]),u.ROWS)
            self.assertTrue(actual["source_only"])
            self.assertFalse(actual["visual_credit"] or actual["installed_acceptance"] or actual["production_package"] or actual["formal_credit"] or actual["remote_mutation_credit"] or actual["production_writes_authorized"] or actual["ordinary_credit"])
            self.assertTrue(actual["disposable_generated_fixture_only"])
            self.assertEqual(actual,u.evidence(out,with_manifest=True,**ctx))
            for key,value in (("platform","foreign"),("candidate","bad"),("run_id","0"),("attempt","0"),
                              ("expected_pins",("b"*64,*pins[1:]))):
                with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**dict(ctx,**{key:value}))
            for binary in (*paths,work/"gitdock-core",work/"workspace_flow_test"):
                prior=binary.read_bytes();binary.write_bytes(prior+b"x")
                with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**ctx)
                binary.write_bytes(prior)
            row=out/"qt-sha256-missing.log";row.write_bytes(log("sha1-missing"))
            with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**ctx)
            row.write_bytes(log("sha256-missing"));row.unlink()
            with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**ctx)
            row.write_bytes(log("sha256-missing"))
            (out/"qt-sha256-missing.log.functions").write_bytes(discovery+b"extra\n")
            with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**ctx)
            (out/"qt-sha256-missing.log.functions").write_bytes(discovery)
            for invalid in (exact_exits.replace(b"\t0",b"\t1",1),exact_exits.splitlines(keepends=True)[0],exact_exits+exact_exits):
                exits.write_bytes(invalid)
                with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**ctx)
            exits.write_bytes(exact_exits)
            (out/"foreign.png").write_bytes(b"not a capture")
            with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**ctx)


@unittest.skipUnless(shutil.which("cmake") and sys.platform=="linux","Linux actual CMake parser runtime unavailable")
class Gd223CMakeSynthetic(unittest.TestCase):
    # Synthetic *parser input*, not a mock of the native fixture or an
    # acceptance result. The real CI target still executes actual Qt/Git.
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name)
        self.executable=self.root/"synthetic-parser-input"
        self.calls=self.root/"args.json";self.discovery=self.root/"discovery.txt";self.extra=self.root/"extra.txt"
        self.executable.write_text("#!/usr/bin/env python3\n"+
            "import json,os,pathlib,sys\nargs=sys.argv[1:]\n"
            "if args[0]=='--gitdock-list-tests':\n"
            " pathlib.Path(args[1]).write_bytes(pathlib.Path(os.environ['SYNTHETIC_DISCOVERY']).read_bytes());sys.exit(0)\n"
            "pathlib.Path(os.environ['SYNTHETIC_CALLS']).write_text(json.dumps(args[3:]))\n"
            "log=pathlib.Path(args[1].rsplit(',',1)[0]);mode=os.environ['SYNTHETIC_MODE']\n"
            "if mode=='missing':sys.exit(0)\n"
            "if ':' not in args[-1]:log.write_text('Synthetic ordinary parser input\\n');sys.exit(0)\n"
            "fn,fmt=args[-1].split(':');fmt='other' if mode=='wrong' else fmt\n"
            "raw=f'PASS   : WorkspaceFlowTest::initTestCase()\\nPASS   : WorkspaceFlowTest::{fn}({fmt})\\nPASS   : WorkspaceFlowTest::cleanupTestCase()\\nTotals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, 42ms\\n'\n"
            "if mode=='skip':raw=raw.replace('PASS   : WorkspaceFlowTest::'+fn,'SKIP   : WorkspaceFlowTest::'+fn)\n"
            "if mode=='foreign':raw+='PASS   : Foreign::x()\\n'\n"
            "if mode=='marker':\n"
            " pos,extra=pathlib.Path(os.environ['SYNTHETIC_EXTRA']).read_text().split('\\n',1)\n"
            " lines=raw.splitlines(keepends=True);lines.insert(int(pos),extra);raw=''.join(lines)\n"
            "if mode=='raw':log.write_bytes(pathlib.Path(os.environ['SYNTHETIC_EXTRA']).read_bytes());sys.exit(0)\n"
            "log.write_text(raw);sys.exit(1 if mode=='failure' else 0)\n")
        self.executable.chmod(0o700)
        self.env=dict(os.environ,SYNTHETIC_DISCOVERY=str(self.discovery),SYNTHETIC_CALLS=str(self.calls),SYNTHETIC_MODE="good",SYNTHETIC_EXTRA=str(self.extra))

    def run_wrapper(self,names,*options,mode="good",script="RunWorkspaceFlowGd223.cmake"):
        self.discovery.write_bytes(names if isinstance(names,bytes) else ("\n".join(names)+"\n").encode());self.calls.unlink(missing_ok=True)
        result=subprocess.run([shutil.which("cmake"),f"-DTEST_EXECUTABLE={self.executable}",
             f"-DTEST_LOG={self.root/'test.log'}",*options,"-P",str(ROOT/"cmake"/script)],
             env=dict(self.env,SYNTHETIC_MODE=mode),stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=20)
        return result.returncode,json.loads(self.calls.read_text()) if self.calls.exists() else None,result.stdout

    def test_preserves_all_prior_ordinary_shards(self):
        # Preserve Linux-only pin exclusions and Mac/Windows absence.
        from pinned_qt_credential_settings_gate import CASES as credentials
        dedicated=("repositoryStructureCatalogActualAppendAndLateScope",
                   "objectPrefixPageActualExplicitSelectionAndLateScope",
                   "integrityRetainedReportsActualSelectedHistoryAndAudit",
                   "fixedTreeWorkbenchActualVersionRetiresOwnedRead",
                   "gitHelpWorkbenchActualSelectedNativeAndLateScope",
                   "gitHelpWorkbenchActualIsolatedViewerMetadataAndLateScope",
                   "migrationQuiltActualRetiresChangedInputAndFreshRead",*credentials)
        gd041="orderedCherryPrivateReceiptSurvivesPageReopen"
        old=[f"oldSlot{i}" for i in range(91)]
        flags=("-DREQUIRE_PREFIX_DISCOVERY=ON","-DEXCLUDE_GD009=ON","-DEXCLUDE_GD017=ON",
               "-DREQUIRE_RETAINED_DISCOVERY=ON","-DEXCLUDE_GD153=ON")
        for count,linux in ((12,True),(24,False)):
            prior=old[:17]+list(dedicated)+([gd041] if linux else [])+old[17:]
            names=prior+([u.CASE] if linux else [])
            scope=flags+(("-DEXCLUDE_GD041=ON","-DEXCLUDE_GD223=ON") if linux else ())
            selected_all=[]
            for index in range(count):
                rc,selected,raw=self.run_wrapper(names,f"-DSHARD_COUNT={count}",f"-DSHARD_INDEX={index}",*scope,script="RunWorkspaceFlow.cmake")
                self.assertEqual(rc,0,raw);self.assertEqual(selected,old[index::count]);selected_all.extend(selected)
            self.assertCountEqual(selected_all,old)
            for required in (*dedicated,*((gd041,u.CASE) if linux else ())):
                for invalid in ([n for n in names if n!=required],names+[required]):
                    rc,selected,raw=self.run_wrapper(invalid,f"-DSHARD_COUNT={count}","-DSHARD_INDEX=1",*scope,script="RunWorkspaceFlow.cmake")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
            if linux:
                for bad_scope in (tuple(x for x in scope if x!="-DEXCLUDE_GD223=ON"),
                                  tuple(x.replace("-DEXCLUDE_GD223=ON","-DEXCLUDE_GD223=OFF") for x in scope)):
                    rc,selected,raw=self.run_wrapper(names,"-DSHARD_COUNT=12","-DSHARD_INDEX=1",*bad_scope,script="RunWorkspaceFlow.cmake")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
            else:
                for unexpected in (gd041,u.CASE):
                    rc,selected,raw=self.run_wrapper(names+[unexpected],"-DSHARD_COUNT=24","-DSHARD_INDEX=1",*scope,script="RunWorkspaceFlow.cmake")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)

    def test_exact_raw_byte_normalization_and_refusals(self):
        names=("first\n"+u.CASE+"\nlast\n").encode();fmt="sha1-missing";opts=(f"-DGD223_ROW={fmt}",)
        raw=log(fmt)
        for discovery,content in ((names.replace(b"\n",b"\r\n"),raw.replace(b"\n",b"\r\n")),
                                  (names.replace(b"\n",b"\r\n",1),raw.replace(b"\n",b"\r\n",1)),
                                  (names,b"QINFO : "+b"x"*(8191-len(b"QINFO : "))+b"\r\n"+raw),
                                  (names,log(fmt,160000))):
            self.extra.write_bytes(content);rc,selected,result=self.run_wrapper(discovery,*opts,mode="raw")
            self.assertEqual(rc,0,result);self.assertEqual(selected,[f"{u.CASE}:{fmt}"])
        self.extra.write_bytes(raw)
        for bad in (names+b"\0",names[:-1],names.replace(b"\n",b"\r",1),names.replace(b"\n",b";",1)):
            rc,selected,result=self.run_wrapper(bad,*opts,mode="raw")
            self.assertNotEqual(rc,0,result);self.assertIsNone(selected)
        for bad in (raw+b"\0",raw[:-1],raw.replace(b"\n",b"\r",1),raw+b"  XPASS : foreign\n",
                    raw.replace(b"PASS   :",b" PASS  :",1),log(fmt,160001),log(fmt,999999999999999999)):
            self.extra.write_bytes(bad);rc,_,result=self.run_wrapper(names,*opts,mode="raw")
            self.assertNotEqual(rc,0,result)
        rc,selected,result=self.run_wrapper(names,*opts,"-DSHARD_INDEX=0")
        self.assertNotEqual(rc,0,result);self.assertIsNone(selected)

    def test_fixed_exact_success_and_fail_closed(self):
        names=["first",u.CASE,"last"]
        for fmt in u.DATA_ROWS:
            opts=(f"-DGD223_ROW={fmt}",)
            rc,selected,raw=self.run_wrapper(names,*opts)
            self.assertEqual(rc,0,raw);self.assertEqual(selected,[f"{u.CASE}:{fmt}"])
            for marker in (MARKERS if fmt in ("sha1-missing","sha256-stale-config") else ()):
                for identity in (f"WorkspaceFlowTest::{u.CASE}({fmt})","Foreign::x()"):
                    for indent in (""," \t"):
                        for position in (0,2,4):
                            self.extra.write_text(f"{position}\n{indent}{marker}   : {identity}\n")
                            rc,_,raw=self.run_wrapper(names,*opts,mode="marker")
                            self.assertNotEqual(rc,0,raw)
            for mode in ("missing","wrong","skip","foreign","failure"):
                rc,_,raw=self.run_wrapper(names,*opts,mode=mode)
                self.assertNotEqual(rc,0,raw)
            for invalid in ([u.CASE,u.CASE],["first","last"]):
                rc,selected,_=self.run_wrapper(invalid,*opts)
                self.assertNotEqual(rc,0);self.assertIsNone(selected)
        for invalid in (("-DGD223_ROW=other",),(),("-DGD223_ROW=sha1",),("-DGD223_ROW=sha256-configured",),("-DGD223_ROW=sha1-stale",),("-DGD223_ROW=sha256-close",),("-DGD223_ROW=sha1-missing","-DDEDICATED_RETAINED_FORMAT=sha1"),("-DGD223_ROW=sha1-missing","-DEXCLUDE_GD223=ON")):
            rc,selected,_=self.run_wrapper(names,*invalid)
            self.assertNotEqual(rc,0);self.assertIsNone(selected)
        # Every ordinary-only selector is mutually exclusive with a fixed
        # dedicated format, even if the ordinary flag is set to OFF.
        for fmt in u.DATA_ROWS:
            for flag in ("EXCLUDE_GD041","EXCLUDE_GD009","EXCLUDE_GD017","EXCLUDE_GD153",
                         "REQUIRE_PREFIX_DISCOVERY","REQUIRE_RETAINED_DISCOVERY","EXCLUDE_GD223",
                         "EXCLUDE_GD058","EXCLUDE_GD155","EXCLUDE_GD168","EXCLUDE_GD055","EXCLUDE_GD081",
                         "EXCLUDE_GD124","EXCLUDE_GD179","EXCLUDE_GD226",
                         "EXCLUDE_GD078","EXCLUDE_GD164","EXCLUDE_GD202",
                         "EXCLUDE_GD016","EXCLUDE_GD191","EXCLUDE_GD201",
                         "EXCLUDE_GD128"):
                for value in ("ON","OFF"):
                    rc,selected,raw=self.run_wrapper(names,f"-DGD223_ROW={fmt}",f"-D{flag}={value}")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
                    self.assertIn(b"Invalid GD223 dedicated invocation",raw)


if __name__=="__main__":
    unittest.main()
