"""Synthetic parser/shard-selection tests only, never actual product evidence."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/"tools"))
import pinned_qt_gd080_gate as u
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
            START+body+b"\n"+FINISH,
            body+START+FINISH,START+FINISH+body,*malformed)


class Gd080Gate(unittest.TestCase):
    def test_exact_rows_and_no_double_credit(self):
        self.assertEqual(u.ROWS,tuple(f"{u.CASE}:{fmt}" for fmt in ("sha1","sha256")))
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

    def test_registered_source_and_literal_gate_selection_agree(self):
        source=(ROOT/"desktop/tests/WorkspaceFlowTest.cpp").read_text(encoding="utf-8")
        self.assertEqual(source.count("void "+u.CASE+"(){"),1)
        self.assertEqual(source.count("void "+u.CASE+"_data(){"),1)
        from pinned_qt_gd016_gate import CASE as prior_gd016
        self.assertNotEqual(u.CASE,prior_gd016)
        slot=source.index("void "+u.CASE+"_data(){")
        guard=source.rfind("#if defined(Q_OS_LINUX)",0,slot)
        self.assertGreater(guard,source.rfind("#endif",0,slot))
        self.assertGreater(source.find("#endif",slot),source.index("void "+u.CASE+"(){"))
        self.assertIn('for(auto f:{"sha1","sha256"})QTest::newRow(f)',source[slot:source.index("void "+u.CASE+"(){")])
        build=(ROOT/"CMakeLists.txt").read_text(encoding="utf-8")
        self.assertIn('set(workspace_flow_gd080_exclusion "-DEXCLUDE_GD080=ON")',build)
        self.assertNotIn('add_test(NAME workspace_flow_gd080_',build)
        for relative in ("cmake/RunWorkspaceFlow.cmake","cmake/RunWorkspaceFlowGd080.cmake","tools/pinned_qt_gd080.sh"):
            self.assertIn(u.CASE,(ROOT/relative).read_text(encoding="utf-8"))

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
            for invalid in frame_negatives(log(fmt)):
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
            paths=[root/"core",root/"qt",root/"git",root/"ssh-keygen"]
            patch=mock.patch.object(u,"SYSTEM_VERIFIER",paths[3]);patch.start();self.addCleanup(patch.stop)
            for path,copy in zip(paths,(work/"gitdock-core",work/"workspace_flow_test",None,None)):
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
            self.assertEqual(actual["system_ssh_keygen_sha256"],pins[3])
            self.assertFalse(actual["visual_credit"] or actual["installed_acceptance"] or actual["production_package"] or actual["formal_credit"] or actual["signer_identity_credit"] or actual["global_trust_credit"] or actual["private_key_access_authorized"] or actual["production_writes_authorized"])
            self.assertEqual(actual,u.evidence(out,with_manifest=True,**ctx))
            for key,value in (("platform","foreign"),("candidate","bad"),("run_id","0"),("attempt","0"),
                              ("expected_pins",("b"*64,*pins[1:])),("expected_pins",pins[:3])):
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
class Gd080CMakeSynthetic(unittest.TestCase):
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
            "raw=f'********* Start testing of WorkspaceFlowTest *********\\nPASS   : WorkspaceFlowTest::initTestCase()\\nPASS   : WorkspaceFlowTest::{fn}({fmt})\\nPASS   : WorkspaceFlowTest::cleanupTestCase()\\nTotals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, 42ms\\n********* Finished testing of WorkspaceFlowTest *********\\n'\n"
            "if mode=='skip':raw=raw.replace('PASS   : WorkspaceFlowTest::'+fn,'SKIP   : WorkspaceFlowTest::'+fn)\n"
            "if mode=='foreign':raw+='PASS   : Foreign::x()\\n'\n"
            "if mode=='marker':\n"
            " pos,extra=pathlib.Path(os.environ['SYNTHETIC_EXTRA']).read_text().split('\\n',1)\n"
            " lines=raw.splitlines(keepends=True);lines.insert(int(pos),extra);raw=''.join(lines)\n"
            "if mode=='raw':log.write_bytes(pathlib.Path(os.environ['SYNTHETIC_EXTRA']).read_bytes());sys.exit(0)\n"
            "log.write_text(raw);sys.exit(1 if mode=='failure' else 0)\n")
        self.executable.chmod(0o700)
        self.env=dict(os.environ,SYNTHETIC_DISCOVERY=str(self.discovery),SYNTHETIC_CALLS=str(self.calls),SYNTHETIC_MODE="good",SYNTHETIC_EXTRA=str(self.extra))

    def run_wrapper(self,names,*options,mode="good",script="RunWorkspaceFlowGd080.cmake"):
        self.discovery.write_bytes(names if isinstance(names,bytes) else ("\n".join(names)+"\n").encode());self.calls.unlink(missing_ok=True)
        result=subprocess.run([shutil.which("cmake"),f"-DTEST_EXECUTABLE={self.executable}",
             f"-DTEST_LOG={self.root/'test.log'}",*options,"-P",str(ROOT/"cmake"/script)],
             env=dict(self.env,SYNTHETIC_MODE=mode),stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=20)
        return result.returncode,json.loads(self.calls.read_text()) if self.calls.exists() else None,result.stdout

    def test_preserves_all_prior_ordinary_shards(self):
        # Exact W86 pinned/ordinary exclusions, including all seven prior
        # Linux-only slots. The new eighth Linux-only slot never consumes an
        # ordinary ordinal; non-Linux discovery contains none of these eight.
        from pinned_qt_credential_settings_gate import CASES as credentials
        dedicated=("repositoryStructureCatalogActualAppendAndLateScope",
                   "objectPrefixPageActualExplicitSelectionAndLateScope",
                   "integrityRetainedReportsActualSelectedHistoryAndAudit",
                   "fixedTreeWorkbenchActualVersionRetiresOwnedRead",
                   "gitHelpWorkbenchActualSelectedNativeAndLateScope",
                   "gitHelpWorkbenchActualIsolatedViewerMetadataAndLateScope",
                   "migrationQuiltActualRetiresChangedInputAndFreshRead",
                   "bundleSelectedCollisionCancelAndExplicitPrivateAlternate",
                   "migrationCvsImportActualRetiresChangedSelectionAndFreshRead",
                   "browserDiagnosticActualPassiveAuditAndRetiredView",
                   "sparseRuleActualStagedExceptionsAndLateScope",
                   "selectedTagSignatureDetailsActualLateSelection",
                   "integritySelectedObjectMetadataActualRetiresLateSelection",
                   "mergeStrategyIncomingIntentExplicitReselect",
                   "reuseCandidateActualNavigationAndSelectedObjectRetirement",
                   "recoveryLiveActualSelectedRepositoryRetiresLateView",
                   "commandCenterSavedDirectAliasActualPreviewAndRetiredReceipt",
                   "componentStagedRouteRefreshesChangedExactFile",
                   "scriptInitDiagnosticActualPassiveAuditAndRetiredView","maintenancePackRefsActualIncompleteOutputNoAuthority",*credentials)
        linux_only=("orderedCherryPrivateReceiptSurvivesPageReopen","firstCommitActualRemoteReviewWithoutDefault",
                    "ownedRemoteActualTargetSwitchRetiresLateReadback","credentialUnavailableActualBundledInventoryAndSafeAlternative","rebaseConflictNamedDirectionActualSecondPick","monitorFallbackActualSelectedScanAndRetiredReads","backupInspectionActualReselectionRetiresLateArchive")
        old=[f"oldSlot{i}" for i in range(91)]
        flags=("-DREQUIRE_PREFIX_DISCOVERY=ON","-DREQUIRE_RETAINED_DISCOVERY=ON",
               *("-DEXCLUDE_GD"+n+"=ON" for n in ("009","017","153","058","155","168","055","081","124","179","078","202","016","191","201","128")))
        linux_flags=tuple("-DEXCLUDE_GD"+n+"=ON" for n in ("041","223","226","164","182","192","214","080"))
        for count in (12,24):
            linux=count==12
            required=(*dedicated,*((*linux_only,u.CASE) if linux else ()))
            prior=old[:17]+list(required)+old[17:]
            scope=flags+(linux_flags if linux else ())
            selected_all=[]
            for index in range(count):
                rc,selected,raw=self.run_wrapper(prior,f"-DSHARD_COUNT={count}",f"-DSHARD_INDEX={index}",*scope,script="RunWorkspaceFlow.cmake")
                self.assertEqual(rc,0,raw);self.assertEqual(selected,old[index::count]);selected_all.extend(selected)
            self.assertCountEqual(selected_all,old)
            for required_name in required:
                for invalid in ([n for n in prior if n!=required_name],prior+[required_name]):
                    rc,selected,raw=self.run_wrapper(invalid,f"-DSHARD_COUNT={count}","-DSHARD_INDEX=1",*scope,script="RunWorkspaceFlow.cmake")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
            if linux:
                for invalid_flags in (tuple(x if x!="-DEXCLUDE_GD080=ON" else "-DEXCLUDE_GD080=OFF" for x in scope),
                                      tuple(x for x in scope if x!="-DEXCLUDE_GD080=ON")):
                    rc,selected,raw=self.run_wrapper(prior,f"-DSHARD_COUNT={count}","-DSHARD_INDEX=1",*invalid_flags,script="RunWorkspaceFlow.cmake")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
            else:
                for unexpected in (*linux_only,u.CASE):
                    rc,selected,raw=self.run_wrapper(prior+[unexpected],"-DSHARD_COUNT=24","-DSHARD_INDEX=1",*scope,script="RunWorkspaceFlow.cmake")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
                rc,selected,raw=self.run_wrapper(prior,"-DSHARD_COUNT=24","-DSHARD_INDEX=1",*scope,"-DEXCLUDE_GD080=ON",script="RunWorkspaceFlow.cmake")
                self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)

    def test_all_old_selectors_and_reciprocal_wrappers(self):
        names=["first",u.CASE,"last"]
        prior_flags=('EXCLUDE_GD009', 'EXCLUDE_GD016', 'EXCLUDE_GD017', 'EXCLUDE_GD038', 'EXCLUDE_GD041', 'EXCLUDE_GD055', 'EXCLUDE_GD058', 'EXCLUDE_GD060', 'EXCLUDE_GD078', 'EXCLUDE_GD081', 'EXCLUDE_GD120', 'EXCLUDE_GD124', 'EXCLUDE_GD128', 'EXCLUDE_GD153', 'EXCLUDE_GD155', 'EXCLUDE_GD164', 'EXCLUDE_GD168', 'EXCLUDE_GD179', 'EXCLUDE_GD182', 'EXCLUDE_GD191', 'EXCLUDE_GD192', 'EXCLUDE_GD201', 'EXCLUDE_GD202', 'EXCLUDE_GD214', 'EXCLUDE_GD223', 'EXCLUDE_GD226', 'EXCLUDE_GD234', 'GD009_FORMAT', 'GD016_FORMAT', 'GD017_FORMAT', 'GD017_LANE', 'GD038_FORMAT', 'GD041_FORMAT', 'GD055_FORMAT', 'GD058_FORMAT', 'GD060_FORMAT', 'GD078_FORMAT', 'GD081_FORMAT', 'GD120_FORMAT', 'GD124_FORMAT', 'GD128_FORMAT', 'GD153_FORMAT', 'GD155_FORMAT', 'GD164_FORMAT', 'GD168_FORMAT', 'GD179_FORMAT', 'GD182_FORMAT', 'GD191_FORMAT', 'GD192_FORMAT', 'GD201_FORMAT', 'GD202_FORMAT', 'GD214_FORMAT', 'GD223_FORMAT', 'GD223_ROW', 'GD226_FORMAT', 'GD234_FORMAT')
        for fmt in u.FORMATS:
            for flag in prior_flags:
                for value in ("ON","OFF") if flag.startswith("EXCLUDE_") else ("sha1","sha256"):
                    rc,selected,raw=self.run_wrapper(names,f"-DGD080_FORMAT={fmt}",f"-D{flag}={value}")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
            for script in sorted((ROOT/"cmake").glob("RunWorkspaceFlowGd*.cmake")):
                if script.name=="RunWorkspaceFlowGd080.cmake":continue
                for flag in (f"-DGD080_FORMAT={fmt}","-DEXCLUDE_GD080=OFF","-DEXCLUDE_GD080=ON"):
                    rc,selected,raw=self.run_wrapper(names,flag,script=script.name)
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
                    self.assertIn(b"Conflicting GD080 selector",raw)

    def test_exact_raw_byte_normalization_and_refusals(self):
        names=("first\n"+u.CASE+"\nlast\n").encode();fmt="sha1";opts=(f"-DGD080_FORMAT={fmt}",)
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
            opts=(f"-DGD080_FORMAT={fmt}",)
            rc,selected,raw=self.run_wrapper(names,*opts)
            self.assertEqual(rc,0,raw);self.assertEqual(selected,[f"{u.CASE}:{fmt}"])
            for marker in MARKERS:
                for identity in (f"WorkspaceFlowTest::{u.CASE}({fmt})","Foreign::x()"):
                    for indent in (""," \t"):
                        for position in (0,2,4):
                            self.extra.write_text(f"{position}\n{indent}{marker}   : {identity}\n")
                            rc,_,raw=self.run_wrapper(names,*opts,mode="marker")
                            self.assertNotEqual(rc,0,raw)
            for bad in frame_negatives(log(fmt)):
                self.extra.write_bytes(bad);rc,_,raw=self.run_wrapper(names,*opts,mode="raw")
                self.assertNotEqual(rc,0,raw)
            for mode in ("missing","wrong","skip","foreign","failure"):
                rc,_,raw=self.run_wrapper(names,*opts,mode=mode)
                self.assertNotEqual(rc,0,raw)
            for invalid in ([u.CASE,u.CASE],["first","last"]):
                rc,selected,_=self.run_wrapper(invalid,*opts)
                self.assertNotEqual(rc,0);self.assertIsNone(selected)
        for invalid in (("-DGD080_FORMAT=other",),(),("-DGD080_FORMAT=sha1","-DDEDICATED_RETAINED_FORMAT=sha1"),("-DGD080_FORMAT=sha1","-DEXCLUDE_GD080=ON")):
            rc,selected,_=self.run_wrapper(names,*invalid)
            self.assertNotEqual(rc,0);self.assertIsNone(selected)
        # Every ordinary-only selector is mutually exclusive with a fixed
        # dedicated format, even if the ordinary flag is set to OFF.
        for fmt in u.FORMATS:
            for flag in ("EXCLUDE_GD041","EXCLUDE_GD009","EXCLUDE_GD017","EXCLUDE_GD153",
                         "REQUIRE_PREFIX_DISCOVERY","REQUIRE_RETAINED_DISCOVERY","EXCLUDE_GD080",
                         "EXCLUDE_GD058","EXCLUDE_GD155","EXCLUDE_GD168","EXCLUDE_GD055","EXCLUDE_GD223","EXCLUDE_GD081","EXCLUDE_GD124","EXCLUDE_GD078",
                         "EXCLUDE_GD179","EXCLUDE_GD226","EXCLUDE_GD164","EXCLUDE_GD202","EXCLUDE_GD191","EXCLUDE_GD201","EXCLUDE_GD016"):
                for value in ("ON","OFF"):
                    rc,selected,raw=self.run_wrapper(names,f"-DGD080_FORMAT={fmt}",f"-D{flag}={value}")
                    self.assertNotEqual(rc,0,raw);self.assertIsNone(selected)
                    self.assertTrue(b"Invalid GD080 dedicated invocation" in raw or b"Invalid mixed GD080 dedicated invocation" in raw)


if __name__=="__main__":
    unittest.main()
