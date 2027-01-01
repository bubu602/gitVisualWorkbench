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
import pinned_qt_gd009_gate as u
import v3_release_gate as gate


MARKERS=("XFAIL","XPASS","BPASS","BFAIL","BFAIL!","BXFAIL","BXPASS","BSKIP","BSKIP!")
CATALOG="repositoryStructureCatalogActualAppendAndLateScope"

def log(fmt,elapsed=42):
    return (f"PASS   : WorkspaceFlowTest::initTestCase()\n"
            f"PASS   : WorkspaceFlowTest::{u.CASE}({fmt})\n"
            f"PASS   : WorkspaceFlowTest::cleanupTestCase()\n"
            f"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, {elapsed}ms\n").encode()


class Gd009Gate(unittest.TestCase):
    def test_exact_rows_and_no_double_credit(self):
        self.assertEqual(u.ROWS,tuple(f"{u.CASE}:{fmt}" for fmt in ("sha1","sha256")))
        import pinned_qt_gd013_gate as old
        import pinned_qt_gd013_catalog_gate as catalog
        self.assertFalse(set(u.ROWS)&(set(old.ROWS)|set(catalog.ROWS)))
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

    def test_all_nine_unexpected_terminal_forms_both_formats(self):
        for fmt in u.FORMATS:
            raw=log(fmt);a,b,c,d=raw.splitlines(keepends=True)
            for marker in MARKERS:
                for identity in (f"WorkspaceFlowTest::{u.CASE}({fmt})","Foreign::x()"):
                    extra=f"{marker}   : {identity}\n".encode()
                    for invalid in (extra+raw,a+b+extra+c+d,raw+extra):
                        with self.subTest(fmt=fmt,marker=marker,identity=identity):
                            with self.assertRaises(gate.GateError):u.validate_row(invalid,fmt)

    def test_discovery_requires_exact_single_fixed_tree(self):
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
class Gd009CMakeSelectorSynthetic(unittest.TestCase):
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
            " lines=raw.splitlines(keepends=True);index=int(pos);lines.insert(index,extra);raw=''.join(lines)\n"
            "log.write_text(raw);sys.exit(1 if mode=='failure' else 0)\n")
        self.executable.chmod(0o700)
        self.env=dict(os.environ,SYNTHETIC_DISCOVERY=str(self.discovery),SYNTHETIC_CALLS=str(self.calls),SYNTHETIC_MODE="good",SYNTHETIC_EXTRA=str(self.extra))

    def run_wrapper(self,names,*options,mode="good",script="RunWorkspaceFlow.cmake"):
        self.discovery.write_text("\n".join(names)+"\n");self.calls.unlink(missing_ok=True)
        result=subprocess.run([shutil.which("cmake"),f"-DTEST_EXECUTABLE={self.executable}",
             f"-DTEST_LOG={self.root/'test.log'}",*options,"-P",str(ROOT/"cmake"/script)],
             env=dict(self.env,SYNTHETIC_MODE=mode),stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=20)
        return result.returncode,json.loads(self.calls.read_text()) if self.calls.exists() else None,result.stdout

    def test_all_old_shards_stay_exact_after_one_exclusion(self):
        old=[f"oldSlot{i}" for i in range(63)]
        from pinned_qt_credential_settings_gate import CASES as credential_cases
        prior=old[:9]+[CATALOG,*credential_cases]+old[9:]
        for count in (12,24):
            new=prior[:17]+[u.CASE]+prior[17:]
            observed=[]
            for i in range(count):
                rc,selected,raw=self.run_wrapper(new,f"-DSHARD_COUNT={count}",f"-DSHARD_INDEX={i}","-DEXCLUDE_GD009=ON")
                self.assertEqual(rc,0,raw);self.assertEqual(selected,old[i::count])
                observed.extend(selected)
            self.assertCountEqual(observed,old)
        for invalid in (prior,prior+[u.CASE,u.CASE],prior+[u.CASE,old[0]]):
            rc,selected,_=self.run_wrapper(invalid,"-DSHARD_COUNT=12","-DSHARD_INDEX=1","-DEXCLUDE_GD009=ON")
            self.assertNotEqual(rc,0);self.assertIsNone(selected)

    def test_joint_current_prefix_catalog_and_new_exclusions(self):
        # Synthetic selector input only; all actual named Qt rows run separately.
        prefix="objectPrefixPageActualExplicitSelectionAndLateScope"
        gd017=("gitHelpWorkbenchActualSelectedNativeAndLateScope",
               "gitHelpWorkbenchActualIsolatedViewerMetadataAndLateScope")
        from pinned_qt_credential_settings_gate import CASES as credential_cases
        dedicated=(CATALOG,prefix,u.CASE,*gd017,*credential_cases)
        ordinary=[f"oldSlot{i}" for i in range(91)]
        names=ordinary[:7]+[gd017[0],credential_cases[0]]+ordinary[7:19]+[CATALOG]+ordinary[19:38]+[prefix]+ordinary[38:54]+[u.CASE]+ordinary[54:72]+[gd017[1],credential_cases[1]]+ordinary[72:]
        self.assertCountEqual(names,ordinary+list(dedicated))
        flags=("-DREQUIRE_PREFIX_DISCOVERY=ON","-DEXCLUDE_GD009=ON","-DEXCLUDE_GD017=ON")
        for count in (12,24):
            observed=[]
            for i in range(count):
                rc,selected,raw=self.run_wrapper(names,f"-DSHARD_COUNT={count}",f"-DSHARD_INDEX={i}",*flags)
                self.assertEqual(rc,0,raw)
                self.assertEqual(selected,ordinary[i::count])
                observed.extend(selected)
            self.assertCountEqual(observed,ordinary)
        for required in dedicated:
            for invalid in ([n for n in names if n!=required],names+[required]):
                rc,selected,raw=self.run_wrapper(invalid,"-DSHARD_COUNT=12","-DSHARD_INDEX=1",*flags)
                self.assertNotEqual(rc,0,raw)
                self.assertIsNone(selected)
        for i in range(len(flags)):
            invalid_flags=list(flags);invalid_flags[i]=invalid_flags[i].replace("=ON","=OFF")
            rc,selected,raw=self.run_wrapper(names,"-DSHARD_COUNT=12","-DSHARD_INDEX=1",*invalid_flags)
            self.assertNotEqual(rc,0,raw)
            self.assertIsNone(selected)

    def test_dedicated_exact_success_and_fail_closed(self):
        names=["first",CATALOG,u.CASE,"last"];script="RunWorkspaceFlowGd009.cmake"
        for fmt in u.FORMATS:
            opts=(f"-DGD009_FORMAT={fmt}",)
            rc,selected,raw=self.run_wrapper(names,*opts,script=script)
            self.assertEqual(rc,0,raw);self.assertEqual(selected,[f"{u.CASE}:{fmt}"])
            for marker in MARKERS:
                for identity in (f"WorkspaceFlowTest::{u.CASE}({fmt})","Foreign::x()"):
                    for position in (0,2,4):
                        self.extra.write_text(f"{position}\n{marker}   : {identity}\n")
                        rc,_,raw=self.run_wrapper(names,*opts,script=script,mode="marker")
                        self.assertNotEqual(rc,0,raw)
            for mode in ("missing","wrong","skip","foreign","failure"):
                rc,_,raw=self.run_wrapper(names,*opts,script=script,mode=mode)
                self.assertNotEqual(rc,0,raw)
            for invalid in ([u.CASE,u.CASE],["first",CATALOG,"last"]):
                rc,selected,_=self.run_wrapper(invalid,*opts,script=script)
                self.assertNotEqual(rc,0);self.assertIsNone(selected)
        rc,selected,_=self.run_wrapper(names,"-DGD009_FORMAT=other",script=script)
        self.assertNotEqual(rc,0);self.assertIsNone(selected)


if __name__=="__main__":
    unittest.main()
