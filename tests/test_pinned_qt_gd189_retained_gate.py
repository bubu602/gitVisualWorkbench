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
import pinned_qt_gd189_retained_gate as u
import pinned_qt_gd013_catalog_gate as old_catalog
import test_pinned_qt_gd013_catalog_gate as old_tests
import v3_release_gate as gate


def log(fmt,elapsed=42):
    return (f"PASS   : WorkspaceFlowTest::initTestCase()\n"
            f"PASS   : WorkspaceFlowTest::{u.CASE}({fmt})\n"
            f"PASS   : WorkspaceFlowTest::cleanupTestCase()\n"
            f"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, {elapsed}ms\n").encode()


class RetainedGate(unittest.TestCase):
    def test_exact_rows_and_no_double_credit(self):
        self.assertEqual(u.ROWS,tuple(f"{u.CASE}:{fmt}" for fmt in ("sha1","sha256")))
        import pinned_qt_gd013_gate as old
        self.assertFalse(set(u.ROWS)&set(old.ROWS))
        self.assertEqual(len(old.ROWS),2)
        self.assertEqual(len(old.REQUIRED_SCOPES),2)
        self.assertFalse(set(u.ROWS)&set(old_catalog.ROWS))
        self.assertEqual(u.OTHER_CASE,old_catalog.CASE)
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

    def test_unexpected_qt_terminal_tags_even_foreign_or_trailing(self):
        raw=log("sha1")
        for tag in (b"XFAIL",b"XPASS",b"BPASS",b"BFAIL",b"BFAIL!",b"BXFAIL",b"BXPASS",b"BSKIP",b"BSKIP!"):
            for terminal in (tag+b" : Foreign::row()\n",tag+b" : WorkspaceFlowTest::"+u.CASE.encode()+b"(sha1)\n"):
                for invalid in (terminal+raw,raw+terminal,raw.replace(b"Totals:",terminal+b"Totals:")):
                    with self.subTest(tag=tag,terminal=terminal):
                        with self.assertRaises(gate.GateError):u.validate_row(invalid,"sha1")

    def test_discovery_requires_exact_single_retained_and_catalog(self):
        raw=("first\n"+u.OTHER_CASE+"\n"+u.CASE+"\nlast\n").encode()
        self.assertEqual(u.validate_discovery(raw),["first",u.OTHER_CASE,u.CASE,"last"])
        for invalid in (b"first\nlast\n",raw.replace((u.OTHER_CASE+"\n").encode(),b""),raw+u.OTHER_CASE.encode()+b"\n",raw+u.CASE.encode()+b"\n",raw+b"last\n",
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
            discovery=("other\n"+u.OTHER_CASE+"\n"+u.CASE+"\n").encode()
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
class CMakeRetainedSelectorSynthetic(unittest.TestCase):
    # Reuse only the isolated synthetic parser input generator, not its test
    # cases. Old GD013 parser tests continue as separate unchanged tests.
    run_wrapper=old_tests.CMakeSelectorSynthetic.run_wrapper

    def setUp(self):
        old_tests.CMakeSelectorSynthetic.setUp(self)
        generator=self.executable.read_text()
        marker="log.write_text(raw);sys.exit(1 if mode=='failure' else 0)"
        self.assertEqual(generator.count(marker),1)
        generator=generator.replace(marker,
            "if mode in ('XFAIL','XPASS','BPASS','BFAIL','BFAIL!','BXFAIL','BXPASS','BSKIP','BSKIP!'):raw+=mode+' : Foreign::row()\\n'\n"+marker)
        self.executable.write_text(generator)

    def test_all_prior_discovered_shards_keep_members_and_order(self):
        old=[f"oldSlot{i}" for i in range(63)]
        from pinned_qt_gd120_gate import CASE as gd120_case
        old[29]=gd120_case
        from pinned_qt_gd095_prefix_gate import CASE as prefix_case
        from pinned_qt_credential_settings_gate import CASES as credential_cases
        excluded=[u.OTHER_CASE,prefix_case,"fixedTreeWorkbenchActualVersionRetiresOwnedRead",
                  "gitHelpWorkbenchActualSelectedNativeAndLateScope",
                  "gitHelpWorkbenchActualIsolatedViewerMetadataAndLateScope",*credential_cases]
        baseline=old[:17]+excluded+old[17:]
        new=baseline[:41]+[u.CASE]+baseline[41:]
        flags=("-DREQUIRE_PREFIX_DISCOVERY=ON","-DEXCLUDE_GD009=ON","-DEXCLUDE_GD017=ON",
               "-DREQUIRE_RETAINED_DISCOVERY=ON")
        for count in (12,24):
            seen=[]
            for i in range(count):
                rc,selected,raw=self.run_wrapper(new,f"-DSHARD_COUNT={count}",f"-DSHARD_INDEX={i}",*flags)
                self.assertEqual(rc,0,raw);self.assertEqual(selected,old[i::count]);seen.extend(selected)
            self.assertCountEqual(seen,old)
        for invalid in (baseline,new+[u.CASE],new+[u.OTHER_CASE],new+[old[0]],
                        *([x for x in new if x!=required] for required in excluded)):
            rc,selected,_=self.run_wrapper(invalid,"-DSHARD_COUNT=12","-DSHARD_INDEX=1",*flags)
            self.assertNotEqual(rc,0);self.assertIsNone(selected)

    def test_distinct_dedicated_rows_both_formats_and_fail_closed(self):
        names=["first",u.OTHER_CASE,u.CASE,"last"]
        for fmt in u.FORMATS:
            rc,selected,raw=self.run_wrapper(names,f"-DDEDICATED_RETAINED_FORMAT={fmt}")
            self.assertEqual(rc,0,raw);self.assertEqual(selected,[f"{u.CASE}:{fmt}"])
            rc,selected,raw=self.run_wrapper(names,f"-DDEDICATED_FORMAT={fmt}")
            self.assertEqual(rc,0,raw);self.assertEqual(selected,[f"{u.OTHER_CASE}:{fmt}"])
        for mode in ("missing","wrong","skip","foreign","failure","XFAIL","XPASS","BPASS","BFAIL","BFAIL!","BXFAIL","BXPASS","BSKIP","BSKIP!"):
            rc,_,raw=self.run_wrapper(names,"-DDEDICATED_RETAINED_FORMAT=sha1",mode=mode)
            self.assertNotEqual(rc,0,raw)
        for invalid in ([u.CASE,u.CASE,u.OTHER_CASE],["first",u.OTHER_CASE],["first",u.CASE]):
            rc,selected,_=self.run_wrapper(invalid,"-DDEDICATED_RETAINED_FORMAT=sha1")
            self.assertNotEqual(rc,0);self.assertIsNone(selected)
        for opts in (["-DDEDICATED_RETAINED_FORMAT=other"],
                     ["-DDEDICATED_RETAINED_FORMAT=sha1","-DDEDICATED_FORMAT=sha1"],
                     ["-DDEDICATED_RETAINED_FORMAT=sha1","-DDEDICATED_PREFIX_FORMAT=sha1"],
                     ["-DDEDICATED_RETAINED_FORMAT=sha1","-DSHARD_COUNT=12","-DSHARD_INDEX=1"],
                     ["-DDEDICATED_RETAINED_FORMAT=sha1","-DREQUIRE_RETAINED_DISCOVERY=ON"],
                     ["-DSHARD_COUNT=12","-DSHARD_INDEX=1","-DREQUIRE_RETAINED_DISCOVERY=OFF"]):
            rc,selected,_=self.run_wrapper(names,*opts)
            self.assertNotEqual(rc,0);self.assertIsNone(selected)


if __name__=="__main__":
    unittest.main()
