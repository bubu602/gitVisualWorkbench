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
import pinned_qt_gd203_gate as u
import v3_release_gate as gate


MARKERS=("XFAIL","XPASS","BPASS","BFAIL","BFAIL!","BXFAIL","BXPASS","BSKIP","BSKIP!")

def log(fmt,elapsed=42):
    return (u.START+f"PASS   : WorkspaceFlowTest::initTestCase()\n"
            f"PASS   : WorkspaceFlowTest::{u.CASE}({fmt})\n"
            f"PASS   : WorkspaceFlowTest::cleanupTestCase()\n"
            f"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, {elapsed}ms\n"+u.FINISH).encode()


class Gd203Gate(unittest.TestCase):
    def test_registered_identity_matches_exact_routes(self):
        source=(ROOT/"desktop/tests/WorkspaceFlowTest.cpp").read_text()
        self.assertEqual(source.count("void "+u.CASE+"(){"),1)
        self.assertEqual(source.count("void "+u.CASE+"_data(){"),1)
        self.assertRegex(source,r"#if defined\(Q_OS_LINUX\)\n(?:    //[^\n]*\n)*    void "+u.CASE+r"_data\(\)\{")
        rows=source.split("void "+u.CASE+"_data(){",1)[1].split("\n",1)[0]
        self.assertIn('for(auto f:{"sha1","sha256"})QTest::newRow(f)',rows)
        self.assertIn("set(selected "+u.CASE+")",(ROOT/"cmake/RunWorkspaceFlowGd203.cmake").read_text())
        self.assertIn("set(gd203_case "+u.CASE+")",(ROOT/"cmake/RunWorkspaceFlow.cmake").read_text())
        self.assertIn('"' + u.CASE + ':$format"',(ROOT/"tools/pinned_qt_gd203.sh").read_text())
        build=(ROOT/"CMakeLists.txt").read_text()
        self.assertIn('"-DEXCLUDE_GD203=ON"',build)
        self.assertIn('set(workspace_flow_gd203_exclusion "-DEXCLUDE_GD203=ON")',build)
        self.assertIn("workspace_flow_gd203_exclusion",build)
        self.assertIn("RunWorkspaceFlowGd203.cmake",(ROOT/"tools/pinned_qt_gd203.sh").read_text())

    def test_nested_foreign_malformed_and_after_totals_frames(self):
        for fmt in u.FORMATS:
            raw=log(fmt);start,a,b,c,d,finish=raw.splitlines(keepends=True)
            for extra in (b"********* Start testing of ForeignTest *********\n",
                          b"  * Finished testing of ForeignTest *\n",
                          b"*** Start testing of WorkspaceFlowTest\n",
                          b"*** Finished testing of WorkspaceFlowTest\n"):
                for invalid in (start+extra+a+b+c+d+finish,start+a+b+extra+c+d+finish,start+a+b+c+d+extra+finish):
                    with self.assertRaises(gate.GateError):u.validate_row(invalid,fmt)
            self.assertEqual(u.validate_row(start+a+b+c+b"QINFO : valid pre-total diagnostic\n"+d+finish,fmt),42)
            for invalid in (start+a+b+c+d+b"arbitrary orphan\n"+finish,start+a+b+c+d+b"QINFO : orphan\n"+finish,start+a+b+c+d+b"QWARN : orphan\n"+finish,start+a+b+c+d+b"\n"+finish):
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
        import importlib
        for n in ('009','016','017','038','041','055','058','060','078','081','120','124','128','153','155','164','168','179','182','191','192','201','202','214','223','226','234',):
            prior_module=importlib.import_module("pinned_qt_gd"+n+"_gate")
            self.assertFalse(set(u.ROWS)&set(getattr(prior_module,"ROWS",())))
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
class Gd203CMakeSynthetic(unittest.TestCase):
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

    def run_wrapper(self,names,*options,mode="good",script="RunWorkspaceFlowGd203.cmake"):
        self.discovery.write_bytes(names if isinstance(names,bytes) else ("\n".join(names)+"\n").encode());self.calls.unlink(missing_ok=True);self.discovery_calls.unlink(missing_ok=True)
        result=subprocess.run([shutil.which("cmake"),f"-DTEST_EXECUTABLE={self.executable}",
             f"-DTEST_LOG={self.root/'test.log'}",*options,"-P",str(ROOT/"cmake"/script)],
             env=dict(self.env,SYNTHETIC_MODE=mode),stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=20)
        return result.returncode,json.loads(self.calls.read_text()) if self.calls.exists() else None,result.stdout

    def test_preserves_all_prior_ordinary_shards(self):
        import re
        from pinned_qt_credential_settings_gate import CASES as credentials
        source=(ROOT/"desktop/tests/WorkspaceFlowTest.cpp").read_text(encoding="utf-8")
        wrapper=(ROOT/"cmake/RunWorkspaceFlow.cmake").read_text(encoding="utf-8")
        oldids=tuple(n for n in re.findall(r"^[ \t]*set\(gd(\d{3})_case [A-Za-z][A-Za-z0-9_]*\)$",wrapper,re.M)
                     if n not in ("009","017","041","153","203"))
        cmakelists=(ROOT/"CMakeLists.txt").read_text(encoding="utf-8")
        linuxids={n for n in oldids if f'set(workspace_flow_gd{n}_exclusion "-DEXCLUDE_GD{n}=ON")' in cmakelists}
        named={n:re.search(r"^[ \t]*set\(gd"+n+r"_case ([A-Za-z][A-Za-z0-9_]*)\)$",wrapper,re.M)[1] for n in oldids}
        dedicated={"repositoryStructureCatalogActualAppendAndLateScope","objectPrefixPageActualExplicitSelectionAndLateScope",
                   "integrityRetainedReportsActualSelectedHistoryAndAudit","fixedTreeWorkbenchActualVersionRetiresOwnedRead",
                   "gitHelpWorkbenchActualSelectedNativeAndLateScope","gitHelpWorkbenchActualIsolatedViewerMetadataAndLateScope",
                   "migrationQuiltActualRetiresChangedInputAndFreshRead",*credentials}
        gd041="orderedCherryPrivateReceiptSurvivesPageReopen"
        flags=("-DREQUIRE_PREFIX_DISCOVERY=ON","-DEXCLUDE_GD009=ON","-DEXCLUDE_GD017=ON","-DREQUIRE_RETAINED_DISCOVERY=ON","-DEXCLUDE_GD153=ON")
        for platform,count in (("Linux",12),("Windows",24),("macOS",24)):
            stack=[];registered=[]
            for line in source.splitlines():
                if re.match(r"^\s*#\s*(if|ifdef|ifndef)\b",line):stack.append(line)
                elif re.match(r"^\s*#\s*(elif|else)\b",line):stack[-1]+=" | "+line
                elif re.match(r"^\s*#\s*endif\b",line):stack.pop()
                else:
                    m=re.match(r"^    void ([A-Za-z][A-Za-z0-9_]*)\s*\(\s*\)\s*\{",line)
                    if m and not m[1].endswith("_data") and m[1] not in ("init","cleanup","initTestCase","cleanupTestCase"):
                        self.assertTrue(all(k in ("#if defined(Q_OS_LINUX)","#ifdef Q_OS_LINUX","#if defined(Q_OS_UNIX)") for k in stack),stack)
                        if all("Q_OS_LINUX" in k and platform=="Linux" or "Q_OS_UNIX" in k and platform!="Windows" for k in stack):registered.append(m[1])
            linux=platform=="Linux"
            self.assertEqual(registered.count(u.CASE),int(linux));self.assertEqual(len(registered),len(set(registered)))
            prior=[n for n in registered if n!=u.CASE];selectedids=[n for n in oldids if n not in linuxids or linux]
            excluded=dedicated|{named[n] for n in selectedids}|({gd041} if linux else set())
            self.assertTrue(excluded.issubset(prior));ordinary=[n for n in prior if n not in excluded]
            previous=flags+tuple(f"-DEXCLUDE_GD{n}=ON" for n in selectedids)+(("-DEXCLUDE_GD041=ON",) if linux else ())
            scope=previous+(("-DEXCLUDE_GD203=ON",) if linux else ())
            selected_all=[]
            for index in range(count):
                opts=(f"-DSHARD_COUNT={count}",f"-DSHARD_INDEX={index}")
                rc,old,raw=self.run_wrapper(prior,*opts,*previous,script="RunWorkspaceFlow.cmake")
                self.assertEqual(rc,0,raw);self.assertEqual(old,ordinary[index::count])
                rc,selected,raw=self.run_wrapper(registered,*opts,*scope,script="RunWorkspaceFlow.cmake")
                self.assertEqual(rc,0,raw);self.assertEqual(selected,old);selected_all.extend(selected)
            self.assertCountEqual(selected_all,ordinary)
            for required in (*sorted(excluded),*((u.CASE,) if linux else ())):
                for invalid in ([n for n in registered if n!=required],registered+[required]):
                    rc,selected,raw=self.run_wrapper(invalid,f"-DSHARD_COUNT={count}","-DSHARD_INDEX=1",*scope,script="RunWorkspaceFlow.cmake")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
            opts=(f"-DSHARD_COUNT={count}","-DSHARD_INDEX=1")
            for invalid_flags in ((previous,scope+("-DEXCLUDE_GD203=OFF",)) if linux else (scope+("-DEXCLUDE_GD203=ON",),scope+("-DEXCLUDE_GD203=OFF",))):
                rc,selected,raw=self.run_wrapper(registered,*opts,*invalid_flags,script="RunWorkspaceFlow.cmake")
                self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
            if not linux:
                rc,selected,raw=self.run_wrapper(registered+[u.CASE],*opts,*scope,script="RunWorkspaceFlow.cmake")
                self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)

    def test_exact_raw_byte_normalization_and_refusals(self):
        names=("first\n"+u.CASE+"\nlast\n").encode();fmt="sha1";opts=(f"-DGD203_FORMAT={fmt}",)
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
                      "-DEXCLUDE_GD203=ON","-DEXCLUDE_GD164=ON","-DEXCLUDE_GD164=OFF","-DEXCLUDE_GD041=ON","-DEXCLUDE_GD009=ON","-DEXCLUDE_GD017=ON","-DEXCLUDE_GD153=ON",
                      "-DEXCLUDE_GD058=ON","-DEXCLUDE_GD155=ON","-DEXCLUDE_GD168=ON","-DEXCLUDE_GD055=ON","-DEXCLUDE_GD081=ON","-DEXCLUDE_GD223=ON","-DEXCLUDE_GD179=ON","-DEXCLUDE_GD124=ON","-DEXCLUDE_GD226=ON",
                      "-DREQUIRE_PREFIX_DISCOVERY=ON","-DREQUIRE_RETAINED_DISCOVERY=ON",
                      "-DEXCLUDE_GD055=OFF","-DEXCLUDE_GD058=OFF","-DEXCLUDE_GD081=OFF","-DEXCLUDE_GD155=OFF","-DEXCLUDE_GD168=OFF","-DEXCLUDE_GD223=OFF","-DEXCLUDE_GD124=OFF","-DEXCLUDE_GD179=OFF","-DEXCLUDE_GD226=OFF","-DEXCLUDE_GD078=ON","-DEXCLUDE_GD078=OFF","-DEXCLUDE_GD203=OFF","-DEXCLUDE_GD202=ON","-DEXCLUDE_GD202=OFF",
                      "-DEXCLUDE_GD016=ON","-DEXCLUDE_GD016=OFF","-DEXCLUDE_GD191=ON","-DEXCLUDE_GD191=OFF","-DEXCLUDE_GD201=ON","-DEXCLUDE_GD201=OFF"):
            rc,selected,result=self.run_wrapper(names,*opts,mixed)
            self.assertNotEqual(rc,0,result);self.assertIsNone(selected)

    def test_all_prior_reciprocal_and_non_linux_refused_before_child(self):
        names=["first",u.CASE,"last"]
        prior=sorted(p for p in (ROOT/"cmake").glob("RunWorkspaceFlowGd*.cmake") if p.name!="RunWorkspaceFlowGd203.cmake")
        required={'009','016','017','038','041','055','058','060','078','081','120','124','128','153','155','164','168','179','182','191','192','201','202','214','223','226','234'}
        self.assertTrue(required.issubset({p.stem[-3:] for p in prior}))
        actual_rows=("sha1-missing","sha256-missing","sha1-configured","sha256-stale","sha1-close","sha256-stale-config")
        for wrapper in prior:
            ident=wrapper.stem[-3:]
            if ident=="223":owners=[(f"-DGD223_ROW={row}",) for row in actual_rows]
            elif ident=="017":owners=[(f"-DGD017_FORMAT={fmt}",f"-DGD017_LANE={lane}") for fmt in u.FORMATS for lane in ("workbench","viewer")]
            else:owners=[(f"-DGD{ident}_FORMAT={fmt}",) for fmt in u.FORMATS]
            for owner in owners:
                for flag in ("-DEXCLUDE_GD203=ON","-DEXCLUDE_GD203=OFF","-DGD203_FORMAT=sha1","-DGD203_FORMAT=sha256"):
                    rc,selected,raw=self.run_wrapper(names,*owner,flag,script=wrapper.name)
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists())
                    self.assertIn(b"Invalid mixed GD203 selector",raw)
            for fmt in u.FORMATS:
                for flag in (f"-DGD{ident}_FORMAT=sha1",f"-DGD{ident}_FORMAT=sha256",f"-DEXCLUDE_GD{ident}=ON",f"-DEXCLUDE_GD{ident}=OFF"):
                    rc,selected,raw=self.run_wrapper(names,f"-DGD203_FORMAT={fmt}",flag)
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists())
                    if ident=="182":self.assertIn(b"Conflicting GD182 selector",raw)
                    elif ident=="214":self.assertIn(b"Invalid mixed GD214 selector",raw)
                    elif ident in required:self.assertIn(b"Invalid mixed GD203 dedicated invocation",raw)
        for fmt in u.FORMATS:
            for flag in (*(f"-DGD223_ROW={row}" for row in actual_rows),"-DGD017_LANE=workbench","-DGD017_LANE=viewer"):
                rc,selected,raw=self.run_wrapper(names,f"-DGD203_FORMAT={fmt}",flag)
                self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists())
                self.assertIn(b"Invalid mixed GD203 dedicated invocation",raw)
            rc,selected,raw=self.run_wrapper(names,f"-DGD203_FORMAT={fmt}","-DSHARD_COUNT=12","-DSHARD_INDEX=0",script="RunWorkspaceFlow.cmake")
            self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists())
            for host in ("Darwin","Windows","FreeBSD"):
                include=self.root/"simulated-host.cmake"
                include.write_text(f'set(CMAKE_HOST_SYSTEM_NAME "{host}")\ninclude("{ROOT}/cmake/RunWorkspaceFlowGd203.cmake")\n')
                self.calls.unlink(missing_ok=True);self.discovery_calls.unlink(missing_ok=True)
                result=subprocess.run([shutil.which("cmake"),f"-DTEST_EXECUTABLE={self.executable}",f"-DTEST_LOG={self.root/'host.log'}",f"-DGD203_FORMAT={fmt}","-P",str(include)],env=self.env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=20)
                self.assertNotEqual(result.returncode,0,result.stdout);self.assertFalse(self.calls.exists());self.assertFalse(self.discovery_calls.exists())

    def test_w87_complete_reciprocal_actual_selector_matrix(self):
        old = ('009','016','017','038','041','055','058','060','078','081','120','124','128','153','155','164','168','179','182','191','192','201','202','214','223','226','234',)
        new = ("203","173","080","183")
        owners = old + new
        diagnostics = {"203":"Invalid mixed GD203 selector","173":"Conflicting GD173 selector",
                       "080":"Conflicting GD080 selector","183":"Invalid mixed GD183 selector"}
        rows = ("sha1-missing","sha256-missing","sha1-configured","sha256-stale","sha1-close","sha256-stale-config")
        names = ["first",u.CASE,"last"]
        for owner in owners:
            script = f"RunWorkspaceFlowGd{owner}.cmake"
            self.assertTrue((ROOT/"cmake"/script).is_file())
            valid = [(f"-DGD{owner}_FORMAT={fmt}",) for fmt in u.FORMATS]
            if owner == "223":valid = [(f"-DGD223_ROW={row}",) for row in rows]
            elif owner == "017":valid = [(f"-DGD017_FORMAT={fmt}",f"-DGD017_LANE={lane}") for fmt in u.FORMATS for lane in ("workbench","viewer")]
            for own in valid:
                for other in new:
                    if other == owner:continue
                    for flag,value in ((f"EXCLUDE_GD{other}","ON"),(f"EXCLUDE_GD{other}","OFF"),
                                       (f"GD{other}_FORMAT","sha1"),(f"GD{other}_FORMAT","sha256")):
                        rc,selected,raw=self.run_wrapper(names,*own,f"-D{flag}={value}",script=script)
                        self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists())
                        self.assertIn(diagnostics[other].encode(),raw)
        # Every new fixed wrapper also refuses every actual prior selector
        # before discovery, including both special row/lane selectors.
        for owner in new:
            for fmt in u.FORMATS:
                script=f"RunWorkspaceFlowGd{owner}.cmake"
                for other in old:
                    foreign=[f"-DEXCLUDE_GD{other}=ON",f"-DEXCLUDE_GD{other}=OFF"]
                    if other=="223":foreign.extend(f"-DGD223_ROW={row}" for row in rows)
                    elif other=="017":foreign.extend(("-DGD017_FORMAT=sha1","-DGD017_FORMAT=sha256","-DGD017_LANE=workbench","-DGD017_LANE=viewer"))
                    else:foreign.extend((f"-DGD{other}_FORMAT=sha1",f"-DGD{other}_FORMAT=sha256"))
                    for flag in foreign:
                        rc,selected,raw=self.run_wrapper(names,f"-DGD{owner}_FORMAT={fmt}",flag,script=script)
                        self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists())
                        if other=="182":self.assertIn(b"Conflicting GD182 selector",raw)
                        elif other=="214":self.assertIn(b"Invalid mixed GD214 selector",raw)

    def test_outer_frame_exact_and_no_tail_both_formats(self):
        names=["first",u.CASE,"last"]
        for fmt in u.FORMATS:
            raw=log(fmt);start,a,b,c,d,finish=raw.splitlines(keepends=True)
            for extra in (b"********* Start testing of ForeignTest *********\n",b"  * Finished testing of ForeignTest *\n",b"*** Start testing of WorkspaceFlowTest\n",b"*** Finished testing of WorkspaceFlowTest\n"):
                for invalid in (start+extra+a+b+c+d+finish,start+a+b+extra+c+d+finish,start+a+b+c+d+extra+finish):
                    self.extra.write_bytes(invalid);rc,_,result=self.run_wrapper(names,f"-DGD203_FORMAT={fmt}",mode="raw");self.assertNotEqual(rc,0,result)
            self.extra.write_bytes(start+a+b+c+b"QINFO : valid pre-total diagnostic\n"+d+finish)
            rc,selected,result=self.run_wrapper(names,f"-DGD203_FORMAT={fmt}",mode="raw");self.assertEqual(rc,0,result);self.assertEqual(selected,[f"{u.CASE}:{fmt}"])
            for invalid in (start+a+b+c+d+b"arbitrary orphan\n"+finish,start+a+b+c+d+b"QINFO : orphan\n"+finish,start+a+b+c+d+b"QWARN : orphan\n"+finish,start+a+b+c+d+b"\n"+finish):
                self.extra.write_bytes(invalid);rc,_,result=self.run_wrapper(names,f"-DGD203_FORMAT={fmt}",mode="raw");self.assertNotEqual(rc,0,result)

    def test_fixed_exact_success_and_fail_closed(self):
        names=["first",u.CASE,"last"]
        for fmt in u.FORMATS:
            opts=(f"-DGD203_FORMAT={fmt}",)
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
        rc,selected,_=self.run_wrapper(names,"-DGD203_FORMAT=other")
        self.assertNotEqual(rc,0);self.assertIsNone(selected)
        rc,selected,_=self.run_wrapper(names)
        self.assertNotEqual(rc,0);self.assertIsNone(selected)


if __name__=="__main__":
    unittest.main()
