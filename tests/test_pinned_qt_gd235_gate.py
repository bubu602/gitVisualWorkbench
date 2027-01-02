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
import pinned_qt_gd235_gate as u
import v3_release_gate as gate


MARKERS=("XFAIL","XPASS","BPASS","BFAIL","BFAIL!","BXFAIL","BXPASS","BSKIP","BSKIP!")

START=b"********* Start testing of WorkspaceFlowTest *********\n"
FINISH=b"********* Finished testing of WorkspaceFlowTest *********\n"

def log(fmt,elapsed=42):
    return START+(f"PASS   : WorkspaceFlowTest::initTestCase()\n"
            f"PASS   : WorkspaceFlowTest::{u.CASE}({fmt})\n"
            f"PASS   : WorkspaceFlowTest::cleanupTestCase()\n"
            f"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, {elapsed}ms\n").encode()+FINISH


def frame_negatives(raw):
    body=raw[len(START):-len(FINISH)]
    foreign_start=START.replace(b"WorkspaceFlowTest",b"Foreign")
    foreign_finish=FINISH.replace(b"WorkspaceFlowTest",b"Foreign")
    malformed=tuple(START+prefix+body+FINISH
                    for marker in (b"Start",b"Finished")
                    for prefix in (b"********* "+marker+b" testing of \n",
                                   b"********* "+marker+b" testing of\n",
                                   b"*********\t"+marker+b"  testing\tof\t\n",
                                   b"********* "+marker+b" testing ofForeign\n"))
    return (body+FINISH,START+body,START+raw,raw+FINISH,
            foreign_start+body+FINISH,START+body+foreign_finish,
            b"foreign prefix\n"+raw,raw+b"foreign suffix\n",
            START+START+body+FINISH,START+body+FINISH+FINISH,
            START+foreign_start+body+FINISH,START+body+foreign_finish+FINISH,
            START+body+b"orphan internal tail\n"+FINISH,
            START+body+b"QINFO : orphan internal tail\n"+FINISH,
            START+body+b"QWARN : orphan internal tail\n"+FINISH,
            START+body+b"\n"+FINISH,
            body+START+FINISH,START+FINISH+body,*malformed)


class Gd235Gate(unittest.TestCase):
    def test_exact_rows_and_no_double_credit(self):
        self.assertEqual(u.ROWS,tuple(f"{u.CASE}:{fmt}" for fmt in ("sha1","sha256")))
        import pinned_qt_gd013_gate as old
        import pinned_qt_gd013_catalog_gate as catalog
        import pinned_qt_w75_gate as w75
        import pinned_qt_gd153_gate as prior_gd153
        import pinned_qt_gd189_retained_gate as prior_retained
        self.assertFalse(set(u.ROWS)&(set(old.ROWS)|set(catalog.ROWS)|set(w75.ROWS)|set(prior_gd153.ROWS)|set(prior_retained.ROWS)))
        import importlib
        for id in ('009', '016', '017', '038', '041', '055', '058', '060', '078', '080', '081', '120', '124', '128', '153', '155', '164', '168', '173', '179', '182', '183', '191', '192', '201', '202', '203', '214', '223', '226', '234'):
            self.assertFalse(set(u.ROWS)&set(getattr(importlib.import_module(f"pinned_qt_gd{id}_gate"),"ROWS",())))
        self.assertEqual(len(old.ROWS),2)
        self.assertEqual(len(old.REQUIRED_SCOPES),2)
        for fmt in u.FORMATS:
            self.assertEqual(u.validate_row(log(fmt),fmt),42)
            self.assertEqual(u.validate_row(log(fmt).replace(b"\n",b"\r\n"),fmt),42)
            self.assertEqual(u.validate_row(log(fmt,160000),fmt),160000)

    def test_registered_source_and_literal_gate_selection_agree(self):
        source=(ROOT/"desktop/tests/WorkspaceFlowTest.cpp").read_text(encoding="utf-8")
        self.assertEqual(source.count("void "+u.CASE+"(){"),1)
        self.assertEqual(source.count("void "+u.CASE+"_data(){"),1)
        self.assertNotEqual(u.CASE,"maintenanceRepackAndPackRefsSimulateWithoutWrites")
        self.assertNotEqual(u.CASE,"maintenanceIntegrityFiltersActualDanglingAndMissing")
        rows=source.split("void "+u.CASE+"_data(){",1)[1].split("\n",1)[0]
        self.assertIn('for(auto f:{"sha1","sha256"})QTest::newRow(f)',rows)
        for relative in ("cmake/RunWorkspaceFlow.cmake","cmake/RunWorkspaceFlowGd235.cmake","tools/pinned_qt_gd235.sh"):
            self.assertIn(u.CASE,(ROOT/relative).read_text(encoding="utf-8"))
        shell=(ROOT/"tools/pinned_qt_gd235.sh").read_text(encoding="utf-8")
        self.assertIn('"-DGD235_FORMAT=$format"',shell)
        self.assertIn('RunWorkspaceFlowGd235.cmake',shell)
        self.assertNotIn('RunWorkspaceFlowGd183.cmake',shell)
        build=(ROOT/"CMakeLists.txt").read_text(encoding="utf-8")
        self.assertIn('"-DEXCLUDE_GD235=ON"',build)
        self.assertIn('add_test(NAME workspace_flow_gd235_${format}',build)
        self.assertIn('set_tests_properties(workspace_flow_gd235_${format} PROPERTIES TIMEOUT 180',build)
        core=(ROOT/"core/tests/protocol/advanced_log.rs").read_text(encoding="utf-8")
        self.assertIn('fn terminal_return_actual_external_head_index_drift_and_old_scope_refusal_both_formats()',core)
        self.assertIn('#[cfg(target_os="linux")]\n#[test]\nfn terminal_return_refuses_same_path_replaced_physical_repository_both_formats()',core)

    def test_missing_foreign_wrong_order_skip_failure_and_budget(self):
        raw=log("sha1")
        a,b,c,d=raw[len(START):-len(FINISH)].splitlines(keepends=True)
        for invalid in (*(START+body+FINISH for body in (a+c+d,a+b+b+c+d,b+a+c+d,a+c+b+d,a+b+d+c,a+b+c+d+d)),raw.replace(b"(sha1)",b"(sha256)"),
                        raw.replace(b"3 passed",b"0 passed"),
                        raw.replace(b"0 skipped",b"1 skipped"),
                        raw+b"SKIP : foreign\n",raw+b"FAIL! : foreign\n",
                        raw+b"QFATAL : foreign\n",raw+b"PASS : foreign\n",
                        raw+b"\0",raw.replace(b"\n",b"\r",1),raw+b"\xff",
                        raw[:-1],raw+b"  XPASS : foreign\n",raw.replace(b"PASS   :",b" PASS  :",1),
                        log("sha1",160001),log("sha1",999999999999999999)):
            with self.subTest(invalid=invalid[:70]):
                with self.assertRaises((gate.GateError,UnicodeError)):u.validate_row(invalid,"sha1")

    def test_all_nine_unexpected_terminal_forms_both_formats(self):
        for fmt in u.FORMATS:
            raw=log(fmt);a,b,c,d=raw[len(START):-len(FINISH)].splitlines(keepends=True)
            for marker in MARKERS:
                for identity in (f"WorkspaceFlowTest::{u.CASE}({fmt})","Foreign::x()"):
                    for indent in (""," \t"):
                        extra=f"{indent}{marker}   : {identity}\n".encode()
                        for invalid in (extra+raw,START+a+b+extra+c+d+FINISH,raw+extra):
                            with self.subTest(fmt=fmt,marker=marker,identity=identity,indent=indent):
                                with self.assertRaises(gate.GateError):u.validate_row(invalid,fmt)

    def test_outermost_frame_and_immediate_totals(self):
        for fmt in u.FORMATS:
            raw=log(fmt);j=raw.index(b"Totals:");valid=raw[:j]+b"QINFO : actual pre-total diagnostic\n"+raw[j:]
            self.assertEqual(u.validate_row(valid,fmt),42)
            for invalid in frame_negatives(raw):
                with self.subTest(fmt=fmt,invalid=invalid[:70]):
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
            self.assertTrue(actual["external_fixture_actor_only"])
            self.assertFalse(actual["actual_terminal_write"] or actual["full_gd235_acceptance"])
            self.assertFalse(actual["visual_credit"] or actual["installed_acceptance"] or actual["production_package"] or actual["formal_credit"] or actual["output_publish_authorized"] or actual["reference_write_authorized"] or actual["cleanup_authorized"] or actual["production_writes_authorized"])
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
class Gd235CMakeSynthetic(unittest.TestCase):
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
            "raw=f'********* Start testing of WorkspaceFlowTest *********\\nPASS   : WorkspaceFlowTest::initTestCase()\\nPASS   : WorkspaceFlowTest::{fn}({fmt})\\nPASS   : WorkspaceFlowTest::cleanupTestCase()\\nTotals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, 42ms\\n********* Finished testing of WorkspaceFlowTest *********\\n'\n"
            "if mode=='skip':raw=raw.replace('PASS   : WorkspaceFlowTest::'+fn,'SKIP   : WorkspaceFlowTest::'+fn)\n"
            "if mode=='foreign':raw+='PASS   : Foreign::x()\\n'\n"
            "if mode=='marker':\n"
            " pos,extra=pathlib.Path(os.environ['SYNTHETIC_EXTRA']).read_text().split('\\n',1)\n"
            " lines=raw.splitlines(keepends=True);lines.insert(int(pos),extra);raw=''.join(lines)\n"
            "if mode=='raw':log.write_bytes(pathlib.Path(os.environ['SYNTHETIC_EXTRA']).read_bytes());sys.exit(0)\n"
            "log.write_text(raw);sys.exit(1 if mode=='failure' else 0)\n")
        self.executable.chmod(0o700)
        self.env=dict(os.environ,SYNTHETIC_DISCOVERY=str(self.discovery),SYNTHETIC_DISCOVER_CALLS=str(self.discovery_calls),SYNTHETIC_CALLS=str(self.calls),SYNTHETIC_MODE="good",SYNTHETIC_EXTRA=str(self.extra))

    def run_wrapper(self,names,*options,mode="good",script="RunWorkspaceFlowGd235.cmake"):
        self.discovery.write_bytes(names if isinstance(names,bytes) else ("\n".join(names)+"\n").encode());self.calls.unlink(missing_ok=True);self.discovery_calls.unlink(missing_ok=True)
        result=subprocess.run([shutil.which("cmake"),f"-DTEST_EXECUTABLE={self.executable}",
             f"-DTEST_LOG={self.root/'test.log'}",*options,"-P",str(ROOT/"cmake"/script)],
             env=dict(self.env,SYNTHETIC_MODE=mode),stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=20)
        return result.returncode,json.loads(self.calls.read_text()) if self.calls.exists() else None,result.stdout

    def test_preserves_all_prior_ordinary_shards(self):
        # Real source slot discovery projection. Synthetic wrapper input is
        # only a parser oracle, never actual Qt evidence.
        import re
        from pinned_qt_credential_settings_gate import CASES as credentials
        source=(ROOT/"desktop/tests/WorkspaceFlowTest.cpp").read_text(encoding="utf-8")
        wrapper=(ROOT/"cmake/RunWorkspaceFlow.cmake").read_text(encoding="utf-8")
        oldids=tuple(id for id in re.findall(r"^[ \t]*set\(gd(\d{3})_case [A-Za-z][A-Za-z0-9_]*\)$",wrapper,re.M) if id not in ("009","017","041","153","235"))
        linuxids={id for id in oldids if id in ("223","226","164")}
        # Detect future Linux-only selectors from actual CMake configuration, not a guessed host.
        cmakelists=(ROOT/"CMakeLists.txt").read_text(encoding="utf-8")
        linuxids|={id for id in oldids if f"set(workspace_flow_gd{id}_exclusion \"-DEXCLUDE_GD{id}=ON\")" in cmakelists}
        named={id:re.search(r"^[ \t]*set\(gd"+id+r"_case ([A-Za-z][A-Za-z0-9_]*)\)$",wrapper,re.M)[1] for id in oldids}
        dedicated={"repositoryStructureCatalogActualAppendAndLateScope",
                   "objectPrefixPageActualExplicitSelectionAndLateScope",
                   "integrityRetainedReportsActualSelectedHistoryAndAudit",
                   "fixedTreeWorkbenchActualVersionRetiresOwnedRead",
                   "gitHelpWorkbenchActualSelectedNativeAndLateScope",
                   "gitHelpWorkbenchActualIsolatedViewerMetadataAndLateScope",
                   "migrationQuiltActualRetiresChangedInputAndFreshRead",*credentials}
        gd041="orderedCherryPrivateReceiptSurvivesPageReopen"
        flags=("-DREQUIRE_PREFIX_DISCOVERY=ON","-DEXCLUDE_GD009=ON","-DEXCLUDE_GD017=ON",
               "-DREQUIRE_RETAINED_DISCOVERY=ON","-DEXCLUDE_GD153=ON")
        for platform in ("Linux","Windows","macOS"):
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
            self.assertIn(u.CASE,registered)
            self.assertEqual(len(registered),len(set(registered)))
            prior=[n for n in registered if n!=u.CASE]
            selectedids=[id for id in oldids if id not in linuxids or platform=="Linux"]
            excluded=dedicated|{named[id] for id in selectedids}|({gd041} if platform=="Linux" else set())
            self.assertTrue(excluded.issubset(prior))
            ordinary=[n for n in prior if n not in excluded]
            previous=flags+tuple(f"-DEXCLUDE_GD{id}=ON" for id in selectedids)+(("-DEXCLUDE_GD041=ON",) if platform=="Linux" else ())
            scope=previous+("-DEXCLUDE_GD235=ON",)
            for count in (12,24):
                got=[]
                for index in range(count):
                    opts=(f"-DSHARD_COUNT={count}",f"-DSHARD_INDEX={index}")
                    rc,old,raw=self.run_wrapper(prior,*opts,*previous,script="RunWorkspaceFlow.cmake")
                    self.assertEqual(rc,0,raw);self.assertEqual(old,ordinary[index::count])
                    rc,current,raw=self.run_wrapper(registered,*opts,*scope,script="RunWorkspaceFlow.cmake")
                    self.assertEqual(rc,0,raw);self.assertEqual(current,old);got.extend(current)
                self.assertCountEqual(got,ordinary)
                opts=(f"-DSHARD_COUNT={count}","-DSHARD_INDEX=1")
                for invalid,used in ((prior,scope),(registered+[u.CASE],scope),(registered,previous),(registered,previous+("-DEXCLUDE_GD235=OFF",))):
                    rc,selected,raw=self.run_wrapper(invalid,*opts,*used,script="RunWorkspaceFlow.cmake")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
                if platform!="Linux":
                    for name in (gd041,*(named[id] for id in linuxids)):
                        rc,selected,raw=self.run_wrapper(registered+[name],*opts,*scope,script="RunWorkspaceFlow.cmake")
                        self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)

    def test_all_actual_prior_dedicated_reciprocal_before_discovery(self):
        names=["first",u.CASE,"last"]
        prior=sorted(p for p in (ROOT/"cmake").glob("RunWorkspaceFlowGd*.cmake") if p.name!="RunWorkspaceFlowGd235.cmake")
        required=set(('009', '016', '017', '038', '041', '055', '058', '060', '078', '080', '081', '120', '124', '128', '153', '155', '164', '168', '173', '179', '182', '183', '191', '192', '201', '202', '203', '214', '223', '226', '234'))
        self.assertTrue(required.issubset({p.stem[-3:] for p in prior}))
        actual_rows=("sha1-missing","sha256-missing","sha1-configured","sha256-stale","sha1-close","sha256-stale-config")
        for wrapper in prior:
            ident=wrapper.stem[-3:]
            if ident=="223":owners=[(f"-DGD223_ROW={row}",) for row in actual_rows]
            elif ident=="017":owners=[(f"-DGD017_FORMAT={fmt}",f"-DGD017_LANE={lane}") for fmt in u.FORMATS for lane in ("workbench","viewer")]
            else:owners=[(f"-DGD{ident}_FORMAT={fmt}",) for fmt in u.FORMATS]
            for own in owners:
                for flag in ("-DEXCLUDE_GD235=ON","-DEXCLUDE_GD235=OFF","-DGD235_FORMAT=sha1","-DGD235_FORMAT=sha256"):
                    rc,selected,raw=self.run_wrapper(names,*own,flag,script=wrapper.name)
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists());self.assertIn(b"Conflicting GD235 selector",raw)
            for fmt in u.FORMATS:
                for flag in (f"-DGD{ident}_FORMAT=sha1",f"-DGD{ident}_FORMAT=sha256",f"-DEXCLUDE_GD{ident}=ON",f"-DEXCLUDE_GD{ident}=OFF"):
                    rc,selected,raw=self.run_wrapper(names,f"-DGD235_FORMAT={fmt}",flag)
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists());self.assertIn({"004":b"Conflicting GD004 selector","011":b"Conflicting GD011 selector","037":b"Conflicting GD037 selector","122":b"Invalid mixed GD122 selector","080":b"Conflicting GD080 selector","173":b"Conflicting GD173 selector","182":b"Conflicting GD182 selector","183":b"Invalid mixed GD183 selector","203":b"Invalid mixed GD203 selector","214":b"Invalid mixed GD214 selector"}.get(ident,b"Invalid mixed GD235 dedicated invocation"),raw)
        for fmt in u.FORMATS:
            for mixed in ("-DGD017_LANE=workbench","-DGD017_LANE=viewer",*(f"-DGD223_ROW={row}" for row in actual_rows)):
                rc,selected,raw=self.run_wrapper(names,f"-DGD235_FORMAT={fmt}",mixed)
                self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists())
            rc,selected,raw=self.run_wrapper(names,f"-DGD235_FORMAT={fmt}","-DSHARD_COUNT=12","-DSHARD_INDEX=0",script="RunWorkspaceFlow.cmake")
            self.assertNotEqual(rc,0,raw);self.assertIsNone(selected);self.assertFalse(self.discovery_calls.exists())

    def test_exact_raw_byte_normalization_and_refusals(self):
        names=("first\n"+u.CASE+"\nlast\n").encode();fmt="sha1";opts=(f"-DGD235_FORMAT={fmt}",)
        raw=log(fmt)
        for discovery,content in ((names.replace(b"\n",b"\r\n"),raw.replace(b"\n",b"\r\n")),
                                  (names.replace(b"\n",b"\r\n",1),raw.replace(b"\n",b"\r\n",1)),
                                  (names,START+b"QINFO : "+b"x"*(8191-len(START)-len(b"QINFO : "))+b"\r\n"+raw[len(START):]),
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
        for fmt in u.FORMATS:
            opts=(f"-DGD235_FORMAT={fmt}",)
            rc,selected,raw=self.run_wrapper(names,*opts)
            self.assertEqual(rc,0,raw);self.assertEqual(selected,[f"{u.CASE}:{fmt}"])
            for marker in MARKERS:
                for identity in (f"WorkspaceFlowTest::{u.CASE}({fmt})","Foreign::x()"):
                    for indent in (""," \t"):
                        for position in (0,2,4):
                            self.extra.write_text(f"{position}\n{indent}{marker}   : {identity}\n")
                            rc,_,raw=self.run_wrapper(names,*opts,mode="marker")
                            self.assertNotEqual(rc,0,raw)
            good=log(fmt);j=good.index(b"Totals:");self.extra.write_bytes(good[:j]+b"QINFO : actual pre-total diagnostic\n"+good[j:])
            rc,selected,raw=self.run_wrapper(names,*opts,mode="raw");self.assertEqual(rc,0,raw);self.assertEqual(selected,[f"{u.CASE}:{fmt}"])
            for bad in frame_negatives(good):
                self.extra.write_bytes(bad);rc,_,raw=self.run_wrapper(names,*opts,mode="raw")
                self.assertNotEqual(rc,0,raw)
            for mode in ("missing","wrong","skip","foreign","failure"):
                rc,_,raw=self.run_wrapper(names,*opts,mode=mode)
                self.assertNotEqual(rc,0,raw)
            for invalid in ([u.CASE,u.CASE],["first","last"]):
                rc,selected,_=self.run_wrapper(invalid,*opts)
                self.assertNotEqual(rc,0);self.assertIsNone(selected)
        for invalid in (("-DGD235_FORMAT=other",),(),("-DGD235_FORMAT=sha1","-DDEDICATED_RETAINED_FORMAT=sha1"),("-DGD235_FORMAT=sha1","-DEXCLUDE_GD235=ON")):
            rc,selected,_=self.run_wrapper(names,*invalid)
            self.assertNotEqual(rc,0);self.assertIsNone(selected)
        # Every ordinary-only selector is mutually exclusive with a fixed
        # dedicated format, even if the ordinary flag is set to OFF.
        for fmt in u.FORMATS:
            for flag in ("EXCLUDE_GD041","EXCLUDE_GD009","EXCLUDE_GD017","EXCLUDE_GD153",
                         "REQUIRE_PREFIX_DISCOVERY","REQUIRE_RETAINED_DISCOVERY","EXCLUDE_GD235",
                         "EXCLUDE_GD058","EXCLUDE_GD155","EXCLUDE_GD168","EXCLUDE_GD055","EXCLUDE_GD223","EXCLUDE_GD081","EXCLUDE_GD124","EXCLUDE_GD078",
                         "EXCLUDE_GD179","EXCLUDE_GD226","EXCLUDE_GD164","EXCLUDE_GD202","EXCLUDE_GD191","EXCLUDE_GD201","EXCLUDE_GD016"):
                for value in ("ON","OFF"):
                    rc,selected,raw=self.run_wrapper(names,f"-DGD235_FORMAT={fmt}",f"-D{flag}={value}")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
                    self.assertIn(b"Invalid mixed GD235 dedicated invocation",raw)


if __name__=="__main__":
    unittest.main()
