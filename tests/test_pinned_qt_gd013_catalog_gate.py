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
import pinned_qt_gd013_catalog_gate as u
import v3_release_gate as gate


def log(fmt,elapsed=42):
    return (f"PASS   : WorkspaceFlowTest::initTestCase()\n"
            f"PASS   : WorkspaceFlowTest::{u.CASE}({fmt})\n"
            f"PASS   : WorkspaceFlowTest::cleanupTestCase()\n"
            f"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, {elapsed}ms\n").encode()


class CatalogGate(unittest.TestCase):
    def test_exact_rows_and_no_double_credit(self):
        self.assertEqual(u.ROWS,tuple(f"{u.CASE}:{fmt}" for fmt in ("sha1","sha256")))
        import pinned_qt_gd013_gate as old
        self.assertFalse(set(u.ROWS)&set(old.ROWS))
        self.assertEqual(len(old.ROWS),2)
        self.assertEqual(len(old.REQUIRED_SCOPES),2)
        for fmt in u.FORMATS:
            self.assertEqual(u.validate_row(log(fmt),fmt),42)
            self.assertEqual(u.validate_row(log(fmt).replace(b"\n",b"\r\n"),fmt),42)
            self.assertEqual(u.validate_row(log(fmt,160000),fmt),160000)

    def test_missing_foreign_wrong_order_skip_failure_and_budget(self):
        raw=log("sha1")
        a,b,c,d=raw.splitlines(keepends=True)
        for invalid in (a+c+d,a+b+b+c+d,b+a+c+d,a+c+b+d,a+b+d+c,
                        a+b+c+d+d,raw.replace(b"(sha1)",b"(sha256)"),
                        raw.replace(b"3 passed",b"0 passed"),
                        raw.replace(b"0 skipped",b"1 skipped"),
                        raw+b"SKIP : foreign\n",raw+b"FAIL! : foreign\n",
                        raw+b"QFATAL : foreign\n",raw+b"PASS : foreign\n",
                        raw+b"\0",raw.replace(b"\n",b"\r",1),raw+b"\xff",
                        log("sha1",160001),log("sha1",999999999999999999)):
            with self.subTest(invalid=invalid[:70]):
                with self.assertRaises((gate.GateError,UnicodeError)):u.validate_row(invalid,"sha1")

    def test_expected_and_blacklisted_terminal_markers_never_success(self):
        for fmt in u.FORMATS:
            lines=log(fmt).splitlines(keepends=True)
            for marker in ("XFAIL","XPASS","BPASS","BFAIL","BXFAIL","BXPASS","BFAIL!","BSKIP","BSKIP!"):
                for target in ("ForeignSuite::unexpected()",f"WorkspaceFlowTest::{u.CASE}({fmt})"):
                    extra=f"{marker}  : {target} unexpected terminal event\n".encode()
                    for pos in range(len(lines)+1):
                        with self.subTest(fmt=fmt,marker=marker,target=target,pos=pos):
                            raw=b"".join(lines[:pos])+extra+b"".join(lines[pos:])
                            with self.assertRaises(gate.GateError):u.validate_row(raw,fmt)

    def test_discovery_requires_exact_single_catalog(self):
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
            for fmt in u.FORMATS:
                (out/f"qt-{fmt}.log").write_bytes(log(fmt))
                (out/f"qt-{fmt}.log.functions").write_bytes(discovery)
            ctx=dict(candidate="a"*64,platform="ubuntu-24.04",run_id="123",attempt="1",
                     source_core=paths[0],source_qt=paths[1],git_exe=paths[2],
                     work=work,expected_pins=pins)
            actual=u.bind(out,**ctx)
            self.assertEqual(tuple(row["row"] for row in actual["rows"]),u.ROWS)
            self.assertTrue(actual["source_only"])
            self.assertFalse(actual["visual_credit"] or actual["installed_acceptance"] or actual["production_package"])
            self.assertEqual(actual,u.evidence(out,with_manifest=True,**ctx))
            for key,value in (("platform","foreign"),("candidate","bad"),("run_id","0"),("attempt","0"),
                              ("expected_pins",("b"*64,*pins[1:]))):
                with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**dict(ctx,**{key:value}))
            for binary in (*paths,work/"gitdock-core",work/"workspace_flow_test"):
                prior=binary.read_bytes();binary.write_bytes(prior+b"x")
                with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**ctx)
                binary.write_bytes(prior)
            row=out/"qt-sha256.log";row.write_bytes(log("sha1"))
            with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**ctx)
            row.write_bytes(log("sha256"));row.unlink()
            with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**ctx)
            row.write_bytes(log("sha256"))
            (out/"qt-sha256.log.functions").write_bytes(discovery+b"extra\n")
            with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**ctx)
            (out/"qt-sha256.log.functions").write_bytes(discovery)
            (out/"foreign.png").write_bytes(b"not a capture")
            with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**ctx)


@unittest.skipUnless(shutil.which("cmake") and os.name=="posix","actual CMake parser test runtime unavailable")
class CMakeSelectorSynthetic(unittest.TestCase):
    # Synthetic *parser input*, not a mock of the native fixture or an
    # acceptance result. The real CI target still executes actual Qt/Git.
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name)
        self.executable=self.root/"synthetic-parser-input"
        self.calls=self.root/"args.json";self.discovery=self.root/"discovery.txt"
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
            "if mode.startswith('terminal-'):\n"
            " _,marker,position=mode.split('-');lines=raw.splitlines(keepends=True);at=int(position);lines.insert(at,marker+' : Foreign::x() unexpected terminal event\\n');raw=''.join(lines)\n"
            "log.write_text(raw);sys.exit(1 if mode=='failure' else 0)\n")
        self.executable.chmod(0o700)
        self.env=dict(os.environ,SYNTHETIC_DISCOVERY=str(self.discovery),SYNTHETIC_CALLS=str(self.calls),SYNTHETIC_MODE="good")

    def run_wrapper(self,names,*options,mode="good"):
        self.discovery.write_text("\n".join(names)+"\n");self.calls.unlink(missing_ok=True)
        result=subprocess.run([shutil.which("cmake"),f"-DTEST_EXECUTABLE={self.executable}",
             f"-DTEST_LOG={self.root/'test.log'}",*options,"-P",str(ROOT/"cmake/RunWorkspaceFlow.cmake")],
             env=dict(self.env,SYNTHETIC_MODE=mode),stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=20)
        return result.returncode,json.loads(self.calls.read_text()) if self.calls.exists() else None,result.stdout

    def test_all_old_shards_stay_exact_after_one_exclusion(self):
        old=[f"oldSlot{i}" for i in range(63)]
        from pinned_qt_gd095_prefix_gate import CASE as prefix_case
        from pinned_qt_credential_settings_gate import CASES as credential_cases
        excluded=[prefix_case,*credential_cases]
        for count in (12,24):
            new=old[:17]+[u.CASE,*excluded]+old[17:]
            observed=[]
            for i in range(count):
                rc,selected,raw=self.run_wrapper(new,f"-DSHARD_COUNT={count}",f"-DSHARD_INDEX={i}")
                self.assertEqual(rc,0,raw);self.assertEqual(selected,old[i::count])
                observed.extend(selected)
            self.assertCountEqual(observed,old)
        for invalid in (old+excluded,old+excluded+[u.CASE,u.CASE],old+excluded+[u.CASE,old[0]]):
            rc,selected,_=self.run_wrapper(invalid,"-DSHARD_COUNT=12","-DSHARD_INDEX=1")
            self.assertNotEqual(rc,0);self.assertIsNone(selected)

    def test_dedicated_exact_success_and_fail_closed(self):
        names=["first",u.CASE,"last"]
        for fmt in u.FORMATS:
            rc,selected,raw=self.run_wrapper(names,f"-DDEDICATED_FORMAT={fmt}")
            self.assertEqual(rc,0,raw);self.assertEqual(selected,[f"{u.CASE}:{fmt}"])
        for mode in ("missing","wrong","skip","foreign","failure"):
            rc,_,raw=self.run_wrapper(names,"-DDEDICATED_FORMAT=sha1",mode=mode)
            self.assertNotEqual(rc,0,raw)
        for marker in ("XFAIL","XPASS","BPASS","BFAIL","BXFAIL","BXPASS","BFAIL!","BSKIP","BSKIP!"):
            for pos in range(5):
                with self.subTest(marker=marker,pos=pos):
                    rc,_,raw=self.run_wrapper(names,"-DDEDICATED_FORMAT=sha1",mode=f"terminal-{marker}-{pos}")
                    self.assertNotEqual(rc,0,raw)
        for invalid in ([u.CASE,u.CASE],["first","last"]):
            rc,selected,_=self.run_wrapper(invalid,"-DDEDICATED_FORMAT=sha1")
            self.assertNotEqual(rc,0);self.assertIsNone(selected)
        for opts in (["-DDEDICATED_FORMAT=other"],["-DDEDICATED_FORMAT=sha1","-DSHARD_COUNT=12","-DSHARD_INDEX=1"]):
            rc,selected,_=self.run_wrapper(names,*opts)
            self.assertNotEqual(rc,0);self.assertIsNone(selected)


if __name__=="__main__":
    unittest.main()
