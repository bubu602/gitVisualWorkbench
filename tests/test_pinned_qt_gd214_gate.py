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
import pinned_qt_gd214_gate as u
import v3_release_gate as gate


MARKERS=("XFAIL","XPASS","BPASS","BFAIL","BFAIL!","BXFAIL","BXPASS","BSKIP","BSKIP!")

def log(fmt,elapsed=42):
    return (u.START+f"PASS   : WorkspaceFlowTest::initTestCase()\n"
            f"PASS   : WorkspaceFlowTest::{u.CASE}({fmt})\n"
            f"PASS   : WorkspaceFlowTest::cleanupTestCase()\n"
            f"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, {elapsed}ms\n"+u.FINISH).encode()


class Gd214Gate(unittest.TestCase):
    def test_registered_identity_matches_exact_routes(self):
        source=(ROOT/"desktop/tests/WorkspaceFlowTest.cpp").read_text()
        self.assertEqual(source.count("void "+u.CASE+"(){"),1)
        self.assertEqual(source.count("void "+u.CASE+"_data(){"),1)
        self.assertRegex(source,r"#if defined\(Q_OS_LINUX\)\n(?:    //[^\n]*\n)*    void "+u.CASE+r"_data\(\)\{")
        rows=source.split("void "+u.CASE+"_data(){",1)[1].split("\n",1)[0]
        self.assertIn('for(auto f:{"sha1","sha256"})QTest::newRow(f)',rows)
        self.assertIn("set(selected "+u.CASE+")",(ROOT/"cmake/RunWorkspaceFlowGd214.cmake").read_text())
        self.assertIn("set(gd214_case "+u.CASE+")",(ROOT/"cmake/RunWorkspaceFlow.cmake").read_text())
        self.assertIn('"' + u.CASE + ':$format"',(ROOT/"tools/pinned_qt_gd214.sh").read_text())
        build=(ROOT/"CMakeLists.txt").read_text()
        self.assertIn('"-DEXCLUDE_GD214=ON"',build)
        self.assertIn('set(workspace_flow_gd214_exclusion "-DEXCLUDE_GD214=ON")',build)
        self.assertIn("workspace_flow_gd214_exclusion",build)
        self.assertIn("RunWorkspaceFlowGd214.cmake",(ROOT/"tools/pinned_qt_gd214.sh").read_text())

    def test_nested_foreign_malformed_and_after_totals_frames(self):
        for fmt in u.FORMATS:
            raw=log(fmt);start,a,b,c,d,finish=raw.splitlines(keepends=True)
            for extra in (b"********* Start testing of ForeignTest *********\n",
                          b"  * Finished testing of ForeignTest *\n",
                          b"*** Start testing of WorkspaceFlowTest\n",
                          b"*** Finished testing of WorkspaceFlowTest\n"):
                for invalid in (start+extra+a+b+c+d+finish,start+a+b+extra+c+d+finish,start+a+b+c+d+extra+finish):
                    with self.assertRaises(gate.GateError):u.validate_row(invalid,fmt)
            for invalid in (start+a+b+c+d+b"arbitrary orphan\n"+finish,start+a+b+c+d+b"\n"+finish):
                with self.assertRaises(gate.GateError):u.validate_row(invalid,fmt)

    def test_exact_rows_and_no_double_credit(self):
        self.assertEqual(u.ROWS,tuple(f"{u.CASE}:{fmt}" for fmt in ("sha1","sha256")))
        from pinned_qt_credential_settings_gate import CASES as prior_credentials
        self.assertNotIn(u.CASE,prior_credentials)
        import pinned_qt_gd013_gate as old
        import pinned_qt_gd013_catalog_gate as catalog
        import pinned_qt_w75_gate as w75
        import pinned_qt_gd153_gate as prior_gd153
        import pinned_qt_gd189_retained_gate as prior_retained
        self.assertFalse(set(u.ROWS)&(set(old.ROWS)|set(catalog.ROWS)|set(w75.ROWS)|set(prior_gd153.ROWS)|set(prior_retained.ROWS)))
        self.assertEqual(len(old.ROWS),2)
        self.assertEqual(len(old.REQUIRED_SCOPES),2)
        for fmt in u.FORMATS:
            self.assertEqual(u.validate_row(log(fmt),fmt),42)
            self.assertEqual(u.validate_row(log(fmt).replace(b"\n",b"\r\n"),fmt),42)
            self.assertEqual(u.validate_row(log(fmt,160000),fmt),160000)

    def test_missing_foreign_wrong_order_skip_failure_and_budget(self):
        raw=log("sha1")
        start,a,b,c,d,finish=raw.splitlines(keepends=True)
        for invalid in (start+a+c+d+finish,start+a+b+b+c+d+finish,start+b+a+c+d+finish,start+a+c+b+d+finish,start+a+b+d+c+finish,
                        start+a+b+c+d+d+finish,raw.replace(b"(sha1)",b"(sha256)"),
                        raw.replace(b"3 passed",b"0 passed"),
                        raw.replace(b"0 skipped",b"1 skipped"),
                        raw+b"SKIP : foreign\n",raw+b"FAIL! : foreign\n",
                        raw+b"QFATAL : foreign\n",raw+b"PASS : foreign\n",
                        raw+b"\0",raw.replace(b"\n",b"\r",1),raw+b"\xff",
                        raw[:-1],raw[len(start):],raw[:-len(finish)],start+raw,raw+finish,b"foreign\n"+raw,raw+b"foreign\n",raw+b"  XPASS : foreign\n",raw.replace(b"PASS   :",b" PASS  :",1),
                        log("sha1",160001),log("sha1",999999999999999999)):
            with self.subTest(invalid=invalid[:70]):
                with self.assertRaises((gate.GateError,UnicodeError)):u.validate_row(invalid,"sha1")

    def test_all_nine_unexpected_terminal_forms_both_formats(self):
        for fmt in u.FORMATS:
            raw=log(fmt);start,a,b,c,d,finish=raw.splitlines(keepends=True)
            for marker in MARKERS:
                for identity in (f"WorkspaceFlowTest::{u.CASE}({fmt})","Foreign::x()"):
                    extra=f"{marker}   : {identity}\n".encode()
                    for invalid in (start+extra+a+b+c+d+finish,start+a+b+extra+c+d+finish,start+a+b+c+d+extra+finish,raw+extra):
                        with self.subTest(fmt=fmt,marker=marker,identity=identity):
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
            for fmt in u.FORMATS:
                (out/f"qt-{fmt}.log").write_bytes(log(fmt))
                (out/f"qt-{fmt}.log.functions").write_bytes(discovery)
            exits=out/"row-exits.tsv";exact_exits="".join(f"{row}\t0\n" for row in u.ROWS).encode();exits.write_bytes(exact_exits)
            ctx=dict(candidate="a"*64,platform="ubuntu-24.04",run_id="123",attempt="1",
                     source_core=paths[0],source_qt=paths[1],git_exe=paths[2],
                     work=work,expected_pins=pins)
            actual=u.bind(out,**ctx)
            self.assertEqual(tuple(row["row"] for row in actual["rows"]),u.ROWS)
            self.assertTrue(actual["source_only"])
            self.assertFalse(actual["visual_credit"] or actual["installed_acceptance"] or actual["production_package"] or actual["formal_credit"])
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
            for invalid in (exact_exits.replace(b"\t0",b"\t1",1),exact_exits.splitlines(keepends=True)[0],exact_exits+exact_exits):
                exits.write_bytes(invalid)
                with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**ctx)
            exits.write_bytes(exact_exits)
            (out/"foreign.png").write_bytes(b"not a capture")
            with self.assertRaises(gate.GateError):u.evidence(out,with_manifest=True,**ctx)


@unittest.skipUnless(shutil.which("cmake") and os.name=="posix","actual CMake parser test runtime unavailable")
class Gd214CMakeSynthetic(unittest.TestCase):
    # Synthetic *parser input*, not a mock of the native fixture or an
    # acceptance result. The real CI target still executes actual Qt/Git.
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name)
        self.executable=self.root/"synthetic-parser-input"
        self.calls=self.root/"args.json";self.discovery_calls=self.root/"discovery-called";self.discovery=self.root/"discovery.txt";self.extra=self.root/"extra.txt"
        self.executable.write_text("#!/usr/bin/env python3\n"+
            "import json,os,pathlib,sys\nargs=sys.argv[1:]\n"
            "if args[0]=='--gitdock-list-tests':\n"
            " pathlib.Path(os.environ['SYNTHETIC_DISCOVER_CALLS']).write_text('discovered');pathlib.Path(args[1]).write_bytes(pathlib.Path(os.environ['SYNTHETIC_DISCOVERY']).read_bytes());sys.exit(0)\n"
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
            "log.write_text('********* Start testing of WorkspaceFlowTest *********\\n'+raw+'********* Finished testing of WorkspaceFlowTest *********\\n');sys.exit(1 if mode=='failure' else 0)\n")
        self.executable.chmod(0o700)
        self.env=dict(os.environ,SYNTHETIC_DISCOVERY=str(self.discovery),SYNTHETIC_DISCOVER_CALLS=str(self.discovery_calls),SYNTHETIC_CALLS=str(self.calls),SYNTHETIC_MODE="good",SYNTHETIC_EXTRA=str(self.extra))

    def run_wrapper(self,names,*options,mode="good",script="RunWorkspaceFlowGd214.cmake"):
        self.discovery.write_bytes(names if isinstance(names,bytes) else ("\n".join(names)+"\n").encode());self.calls.unlink(missing_ok=True);self.discovery_calls.unlink(missing_ok=True)
        result=subprocess.run([shutil.which("cmake"),f"-DTEST_EXECUTABLE={self.executable}",
             f"-DTEST_LOG={self.root/'test.log'}",*options,"-P",str(ROOT/"cmake"/script)],
             env=dict(self.env,SYNTHETIC_MODE=mode),stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=20)
        return result.returncode,json.loads(self.calls.read_text()) if self.calls.exists() else None,result.stdout

    def test_preserves_all_prior_ordinary_shards(self):
        from pinned_qt_credential_settings_gate import CASES as credentials
        ordinary_flags=("GD009","GD017","GD153","GD058","GD155","GD168","GD055","GD081","GD124","GD179","GD078","GD202","GD016","GD191","GD201")
        linux_flags=("GD041","GD223","GD226","GD164")
        selector=(ROOT/"cmake/RunWorkspaceFlow.cmake").read_text()
        import re
        def spell(flag):
            found=re.search(r"set\("+flag.lower()+r"_case(?:s)? ([A-Za-z0-9_ ]+)\)",selector)
            self.assertIsNotNone(found,flag)
            return tuple(found.group(1).split())
        dedicated=("repositoryStructureCatalogActualAppendAndLateScope",
                   "objectPrefixPageActualExplicitSelectionAndLateScope",
                   "integrityRetainedReportsActualSelectedHistoryAndAudit",
                   *credentials,*(name for flag in ordinary_flags for name in spell(flag)))
        linux_cases=tuple(name for flag in linux_flags for name in spell(flag))
        old=[f"oldSlot{i}" for i in range(91)]
        flags=("-DREQUIRE_PREFIX_DISCOVERY=ON","-DREQUIRE_RETAINED_DISCOVERY=ON",*("-DEXCLUDE_"+f+"=ON" for f in ordinary_flags))
        for platform,count in (("linux",12),("windows",24),("macos",24)):
            linux=platform=="linux"
            prior=old[:17]+list(dedicated)+list(linux_cases if linux else ())+old[17:]
            scope=flags+((*("-DEXCLUDE_"+f+"=ON" for f in linux_flags),"-DEXCLUDE_GD214=ON") if linux else ())
            current=prior+([u.CASE] if linux else [])
            selected_all=[]
            for index in range(count):
                rc,selected,raw=self.run_wrapper(current,f"-DSHARD_COUNT={count}",f"-DSHARD_INDEX={index}",*scope,script="RunWorkspaceFlow.cmake")
                self.assertEqual(rc,0,raw);self.assertEqual(selected,old[index::count]);selected_all.extend(selected)
            self.assertCountEqual(selected_all,old)
            for required in (*dedicated,*((*linux_cases,u.CASE) if linux else ())):
                for invalid in ([n for n in current if n!=required],current+[required]):
                    rc,selected,raw=self.run_wrapper(invalid,f"-DSHARD_COUNT={count}","-DSHARD_INDEX=1",*scope,script="RunWorkspaceFlow.cmake")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
            if linux:
                omitted=tuple(x for x in scope if x!="-DEXCLUDE_GD214=ON")
                malformed=tuple(x if x!="-DEXCLUDE_GD214=ON" else "-DEXCLUDE_GD214=OFF" for x in scope)
                for invalid in (omitted,malformed):
                    rc,selected,raw=self.run_wrapper(current,f"-DSHARD_COUNT={count}","-DSHARD_INDEX=1",*invalid,script="RunWorkspaceFlow.cmake")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
            else:
                for stray in (*linux_cases,u.CASE):
                    rc,selected,raw=self.run_wrapper(current+[stray],"-DSHARD_COUNT=24","-DSHARD_INDEX=1",*scope,script="RunWorkspaceFlow.cmake")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
                rc,selected,raw=self.run_wrapper(current,"-DSHARD_COUNT=24","-DSHARD_INDEX=1",*scope,"-DEXCLUDE_GD214=ON",script="RunWorkspaceFlow.cmake")
                self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)

    def test_exact_raw_byte_normalization_and_refusals(self):
        names=("first\n"+u.CASE+"\nlast\n").encode();fmt="sha1";opts=(f"-DGD214_FORMAT={fmt}",)
        raw=log(fmt)
        for discovery,content in ((names.replace(b"\n",b"\r\n"),raw.replace(b"\n",b"\r\n")),
                                  (names.replace(b"\n",b"\r\n",1),raw.replace(b"\n",b"\r\n",1)),
                                  (names,u.START.encode()+b"QINFO : "+b"x"*(8191-len(u.START.encode())-len(b"QINFO : "))+b"\r\n"+raw[len(u.START.encode()):])):
            self.extra.write_bytes(content);rc,selected,result=self.run_wrapper(discovery,*opts,mode="raw")
            self.assertEqual(rc,0,result);self.assertEqual(selected,[f"{u.CASE}:{fmt}"])
        self.extra.write_bytes(raw)
        for bad in (names+b"\0",names[:-1],names.replace(b"\n",b"\r",1),names.replace(b"\n",b";",1)):
            rc,selected,result=self.run_wrapper(bad,*opts,mode="raw")
            self.assertNotEqual(rc,0,result);self.assertIsNone(selected)
        for bad in (raw+b"\0",raw[:-1],raw.replace(b"\n",b"\r",1),raw+b"  XPASS : foreign\n",
                    raw.replace(b"PASS   :",b" PASS  :",1),log(fmt,160001),raw[len(u.START.encode()):],raw[:-len(u.FINISH.encode())],u.START.encode()+raw,raw+u.FINISH.encode(),raw+b"foreign\n"):
            self.extra.write_bytes(bad);rc,_,result=self.run_wrapper(names,*opts,mode="raw")
            self.assertNotEqual(rc,0,result)
        for mixed in ("-DSHARD_INDEX=0","-DSHARD_COUNT=12","-DDEDICATED_FORMAT=sha1","-DDEDICATED_PREFIX_FORMAT=sha1","-DDEDICATED_RETAINED_FORMAT=sha1",
                      "-DEXCLUDE_GD214=ON","-DEXCLUDE_GD164=ON","-DEXCLUDE_GD164=OFF","-DEXCLUDE_GD041=ON","-DEXCLUDE_GD009=ON","-DEXCLUDE_GD017=ON","-DEXCLUDE_GD153=ON",
                      "-DEXCLUDE_GD058=ON","-DEXCLUDE_GD155=ON","-DEXCLUDE_GD168=ON","-DEXCLUDE_GD055=ON","-DEXCLUDE_GD081=ON","-DEXCLUDE_GD223=ON","-DEXCLUDE_GD179=ON","-DEXCLUDE_GD124=ON","-DEXCLUDE_GD226=ON",
                      "-DREQUIRE_PREFIX_DISCOVERY=ON","-DREQUIRE_RETAINED_DISCOVERY=ON",
                      "-DEXCLUDE_GD055=OFF","-DEXCLUDE_GD058=OFF","-DEXCLUDE_GD081=OFF","-DEXCLUDE_GD155=OFF","-DEXCLUDE_GD168=OFF","-DEXCLUDE_GD223=OFF","-DEXCLUDE_GD124=OFF","-DEXCLUDE_GD179=OFF","-DEXCLUDE_GD226=OFF","-DEXCLUDE_GD078=ON","-DEXCLUDE_GD078=OFF","-DEXCLUDE_GD214=OFF","-DEXCLUDE_GD202=ON","-DEXCLUDE_GD202=OFF",
                      "-DEXCLUDE_GD016=ON","-DEXCLUDE_GD016=OFF","-DEXCLUDE_GD191=ON","-DEXCLUDE_GD191=OFF","-DEXCLUDE_GD201=ON","-DEXCLUDE_GD201=OFF"):
            rc,selected,result=self.run_wrapper(names,*opts,mixed)
            self.assertNotEqual(rc,0,result);self.assertIsNone(selected)

    def test_all_prior_reciprocal_and_non_linux_refused_before_child(self):
        names=["first",u.CASE,"last"]
        prior=sorted(p for p in (ROOT/"cmake").glob("RunWorkspaceFlowGd*.cmake") if p.name!="RunWorkspaceFlowGd214.cmake")
        self.assertGreaterEqual(len(prior),23)
        for wrapper in prior:
            ident=wrapper.stem[-3:]
            for flag in ("-DEXCLUDE_GD214=ON","-DEXCLUDE_GD214=OFF","-DGD214_FORMAT=sha1"):
                rc,selected,raw=self.run_wrapper(names,("-DGD223_ROW=sha1-missing" if ident=="223" else f"-DGD{ident}_FORMAT=sha1"),flag,script=wrapper.name)
                self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists())
            for flag in (f"-DGD{ident}_FORMAT=sha1",f"-DEXCLUDE_GD{ident}=ON",f"-DEXCLUDE_GD{ident}=OFF"):
                rc,selected,raw=self.run_wrapper(names,"-DGD214_FORMAT=sha1",flag)
                self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists())
        for row in ("sha1-missing","sha256-missing","sha1-configured","sha256-stale","sha1-close","sha256-stale-config"):
            rc,selected,raw=self.run_wrapper(names,"-DGD214_FORMAT=sha1",f"-DGD223_ROW={row}")
            self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists())
        rc,selected,raw=self.run_wrapper(names,"-DGD214_FORMAT=sha1","-DGD017_LANE=workbench")
        self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists())
        rc,selected,raw=self.run_wrapper(names,"-DGD214_FORMAT=sha1","-DSHARD_COUNT=12","-DSHARD_INDEX=0",script="RunWorkspaceFlow.cmake")
        self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists())
        for host in ("Darwin","Windows"):
            include=self.root/"simulated-host.cmake"
            include.write_text(f'set(CMAKE_HOST_SYSTEM_NAME "{host}")\ninclude("{ROOT}/cmake/RunWorkspaceFlowGd214.cmake")\n')
            self.calls.unlink(missing_ok=True);self.discovery_calls.unlink(missing_ok=True);result=subprocess.run([shutil.which("cmake"),f"-DTEST_EXECUTABLE={self.executable}",f"-DTEST_LOG={self.root/'host.log'}","-DGD214_FORMAT=sha1","-P",str(include)],env=self.env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=20)
            self.assertNotEqual(result.returncode,0,result.stdout);self.assertFalse(self.calls.exists());self.assertFalse(self.discovery_calls.exists())

    def test_outer_frame_exact_and_no_tail_both_formats(self):
        names=["first",u.CASE,"last"]
        for fmt in u.FORMATS:
            raw=log(fmt);start,a,b,c,d,finish=raw.splitlines(keepends=True)
            for extra in (b"********* Start testing of ForeignTest *********\n",b"  * Finished testing of ForeignTest *\n",b"*** Start testing of WorkspaceFlowTest\n",b"*** Finished testing of WorkspaceFlowTest\n"):
                for invalid in (start+extra+a+b+c+d+finish,start+a+b+extra+c+d+finish,start+a+b+c+d+extra+finish):
                    self.extra.write_bytes(invalid);rc,_,result=self.run_wrapper(names,f"-DGD214_FORMAT={fmt}",mode="raw");self.assertNotEqual(rc,0,result)
            for invalid in (start+a+b+c+d+b"arbitrary orphan\n"+finish,start+a+b+c+d+b"\n"+finish):
                self.extra.write_bytes(invalid);rc,_,result=self.run_wrapper(names,f"-DGD214_FORMAT={fmt}",mode="raw");self.assertNotEqual(rc,0,result)

    def test_fixed_exact_success_and_fail_closed(self):
        names=["first",u.CASE,"last"]
        for fmt in u.FORMATS:
            opts=(f"-DGD214_FORMAT={fmt}",)
            rc,selected,raw=self.run_wrapper(names,*opts)
            self.assertEqual(rc,0,raw);self.assertEqual(selected,[f"{u.CASE}:{fmt}"])
            for marker in MARKERS:
                for identity in (f"WorkspaceFlowTest::{u.CASE}({fmt})","Foreign::x()"):
                    for position in (0,2,4):
                        self.extra.write_text(f"{position}\n{marker}   : {identity}\n")
                        rc,_,raw=self.run_wrapper(names,*opts,mode="marker")
                        self.assertNotEqual(rc,0,raw)
            for mode in ("missing","wrong","skip","foreign","failure"):
                rc,_,raw=self.run_wrapper(names,*opts,mode=mode)
                self.assertNotEqual(rc,0,raw)
            for invalid in ([u.CASE,u.CASE],["first","last"]):
                rc,selected,_=self.run_wrapper(invalid,*opts)
                self.assertNotEqual(rc,0);self.assertIsNone(selected)
        rc,selected,_=self.run_wrapper(names,"-DGD214_FORMAT=other")
        self.assertNotEqual(rc,0);self.assertIsNone(selected)
        rc,selected,_=self.run_wrapper(names)
        self.assertNotEqual(rc,0);self.assertIsNone(selected)


if __name__=="__main__":
    unittest.main()
