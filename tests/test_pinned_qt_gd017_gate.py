"""Synthetic parser/shard inputs only: never actual Git, Qt or formal proof."""
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib

ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/"tools"))
import pinned_qt_gd017_gate as u
import v3_release_gate as g

MARKERS=("XFAIL","XPASS","BPASS","BFAIL","BFAIL!","BXFAIL","BXPASS","BSKIP","BSKIP!")
CATALOG="repositoryStructureCatalogActualAppendAndLateScope"

def log(lane,fmt,elapsed=42):
    return (f"PASS   : WorkspaceFlowTest::initTestCase()\n"
            f"PASS   : WorkspaceFlowTest::{u.CASES[lane]}({fmt})\n"
            "PASS   : WorkspaceFlowTest::cleanupTestCase()\n"
            f"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, {elapsed}ms\n").encode()

def discovery():
    return ("first\n"+CATALOG+"\n"+"\n".join(u.CASES.values())+"\nlast\n").encode()

class Gd017Gate(unittest.TestCase):
    def test_exact_lanes_terminals_and_no_duplicate_coverage(self):
        import pinned_qt_gd013_gate as old
        import pinned_qt_gd013_catalog_gate as catalog
        rows={f"{case}:{fmt}" for case in u.CASES.values() for fmt in u.FORMATS}
        self.assertEqual(len(rows),4)
        self.assertFalse(rows&(set(old.ROWS)|set(catalog.ROWS)))
        self.assertEqual(len(u.REQUIRED_SCOPES),2)
        for lane,case in u.CASES.items():
            for fmt in u.FORMATS:
                raw=log(lane,fmt)
                self.assertEqual(u.validate_row(raw,lane,fmt),42)
                self.assertEqual(u.validate_row(raw.replace(b"\n",b"\r\n"),lane,fmt),42)
                self.assertEqual(u.validate_row(log(lane,fmt,160000),lane,fmt),160000)
                a,b,c,d=raw.splitlines(keepends=True)
                for invalid in (a+c+d,a+b+b+c+d,b+a+c+d,a+c+b+d,a+b+d+c,
                                raw+d,raw.replace(fmt.encode(),b"other"),raw.replace(b"3 passed",b"0 passed"),
                                raw.replace(b"0 skipped",b"1 skipped"),raw+b"SKIP : foreign\n",
                                raw+b"FAIL! : foreign\n",raw+b"QFATAL : foreign\n",raw+b"PASS : foreign\n",
                                raw+b"\0",raw.replace(b"\n",b"\r",1),raw+b"\xff",log(lane,fmt,160001)):
                    with self.assertRaises((g.GateError,UnicodeError)):u.validate_row(invalid,lane,fmt)
                for tag in MARKERS:
                    for identity in (f"WorkspaceFlowTest::{case}({fmt})","Foreign::x()"):
                        extra=f"{tag}   : {identity}\n".encode()
                        for invalid in (extra+raw,a+b+extra+c+d,raw+extra):
                            with self.subTest(lane=lane,fmt=fmt,tag=tag,identity=identity):
                                with self.assertRaises(g.GateError):u.validate_row(invalid,lane,fmt)
                other="viewer" if lane=="workbench" else "workbench"
                with self.assertRaises(g.GateError):u.validate_row(log(other,fmt),lane,fmt)

    def test_discovery_exact(self):
        raw=discovery()
        self.assertEqual(len(u.validate_discovery(raw)),5)
        for case in u.CASES.values():
            for invalid in (raw.replace((case+"\n").encode(),b""),raw+case.encode()+b"\n",
                            raw+b"last\n",raw+b"bad-name\n",raw+b"\n",raw[:-1],raw+b"\0"):
                with self.assertRaises(g.GateError):u.validate_discovery(invalid)

    def fixture(self,root,lane):
        out=root/"acceptance"/("pinned-qt-gd017-"+lane);out.mkdir(parents=True)
        work=root/"work";work.mkdir()
        paths=[root/"core",root/"qt",root/"git"]
        for path,copy in zip(paths,(work/"gitdock-core",work/"workspace_flow_test",None)):
            path.write_bytes(path.name.encode())
            if copy is not None:copy.write_bytes(path.read_bytes())
        pins=tuple(u.binary_digest(p) for p in paths)
        for fmt in u.FORMATS:
            (out/f"qt-{fmt}.log").write_bytes(log(lane,fmt))
            (out/f"qt-{fmt}.log.functions").write_bytes(discovery())
        context=dict(lane=lane,candidate="a"*64,platform="ubuntu-24.04",run_id="123",attempt="1",
                     source_core=paths[0],source_qt=paths[1],git_exe=paths[2],work=work,expected_pins=pins)
        if lane=="workbench":
            images=out/"visual";images.mkdir()
            for serial,(name,(scope,surface,(w,h))) in enumerate(u.REQUIRED_SCOPES.items(),1):
                # Valid synthetic pixels solely for parser/CRC tests.
                p=images/name
                def chunk(kind,data):return struct.pack(">I",len(data))+kind+data+struct.pack(">I",zlib.crc32(kind+data))
                p.write_bytes(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",w,h,8,2,0,0,0))+
                    chunk(b"IDAT",zlib.compress((b"\0"+bytes([serial])*(w*3))*h))+chunk(b"IEND",b""))
                p.with_name(name+".scope.json").write_text(json.dumps(dict(schema="gitdock-source-capture-scope-v1",
                    file=name,candidate=context["candidate"],runner=context["platform"],run_id=context["run_id"],
                    scope=scope,surface=surface,logical_width=w,logical_height=h,pixel_width=w,pixel_height=h,
                    sha256=g.file_sha(p))))
        return out,context

    def test_exact_pins_raw_and_behavior_without_images(self):
        with tempfile.TemporaryDirectory() as temp:
            out,context=self.fixture(Path(temp).resolve(),"viewer")
            actual=u.bind(out,**context)
            self.assertEqual(actual,u.evidence(out,with_manifest=True,**context))
            self.assertEqual(actual["capture_count"],0)
            self.assertIsNone(actual["source_visual_manifest_sha256"])
            self.assertFalse(actual["visual_credit"] or actual["installed_acceptance"] or actual["production_package"])
            for binary in (context["source_core"],context["source_qt"],context["git_exe"],
                           context["work"]/"gitdock-core",context["work"]/"workspace_flow_test"):
                before=binary.read_bytes();binary.write_bytes(before+b"x")
                with self.assertRaises(g.GateError):u.evidence(out,with_manifest=True,**context)
                binary.write_bytes(before)
            for key,value in (("platform","foreign"),("candidate","bad"),("run_id","0"),("attempt","0"),
                              ("expected_pins",("b"*64,*context["expected_pins"][1:]))):
                with self.assertRaises(g.GateError):u.evidence(out,with_manifest=True,**dict(context,**{key:value}))
            row=out/"qt-sha256.log";row.write_bytes(log("viewer","sha1"))
            with self.assertRaises(g.GateError):u.evidence(out,with_manifest=True,**context)
            row.write_bytes(log("viewer","sha256"))
            row=out/"qt-sha256.log.functions";row.write_bytes(discovery()+b"extra\n")
            with self.assertRaises(g.GateError):u.evidence(out,with_manifest=True,**context)
            row.write_bytes(discovery())
            (out/"visual").mkdir()
            with self.assertRaises(g.GateError):u.evidence(out,with_manifest=True,**context)

    def test_exact_two_scopes_and_tamper(self):
        with tempfile.TemporaryDirectory() as temp:
            out,context=self.fixture(Path(temp).resolve(),"workbench")
            actual=u.bind(out,**context)
            self.assertEqual(actual["capture_count"],2)
            self.assertEqual(actual,u.evidence(out,with_manifest=True,**context))
            images=out/"visual";bound=images/"source-visual-manifest.json"
            saved=bound.read_bytes();bound.write_bytes(b"{}")
            with self.assertRaises(g.GateError):u.evidence(out,with_manifest=True,**context)
            bound.write_bytes(saved)
            name=next(iter(u.REQUIRED_SCOPES))
            p=images/name;q=images/(name+".scope.json");png=p.read_bytes();side=q.read_text()
            p.unlink();q.unlink()
            with self.assertRaises(g.GateError):u.evidence(out,with_manifest=True,**context)
            p.write_bytes(png);q.write_text(side)
            for key,value in (("candidate","b"*64),("scope","modal_dialog"),("surface","foreign"),("logical_width",123),("sha256","b"*64)):
                q.write_text(json.dumps(dict(json.loads(side),**{key:value})))
                with self.assertRaises(g.GateError):u.evidence(out,with_manifest=True,**context)
            q.write_text(side)
            (images/"GD-017-foreign--other--sha1.png").write_bytes(png)
            with self.assertRaises(g.GateError):u.evidence(out,with_manifest=True,**context)


@unittest.skipUnless(shutil.which("cmake") and os.name=="posix","actual CMake synthetic parser runtime unavailable")
class Gd017CMakeSynthetic(unittest.TestCase):
    # Parser inputs, never a simulated product or native test success.
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name);self.exe=self.root/"synthetic-parser-input"
        self.calls=self.root/"calls.json";self.discover=self.root/"discovery";self.raw=self.root/"raw"
        self.exe.write_text("#!/usr/bin/env python3\n"
            "import json,os,pathlib,sys\nargs=sys.argv[1:]\n"
            "if args[0]=='--gitdock-list-tests':\n"
            " pathlib.Path(args[1]).write_bytes(pathlib.Path(os.environ['SYNTHETIC_DISCOVERY']).read_bytes());sys.exit(0)\n"
            "pathlib.Path(os.environ['SYNTHETIC_CALLS']).write_text(json.dumps(args[3:]))\n"
            "pathlib.Path(args[1].rsplit(',',1)[0]).write_bytes(pathlib.Path(os.environ['SYNTHETIC_RAW']).read_bytes())\n")
        self.exe.chmod(0o700)
        self.env=dict(os.environ,SYNTHETIC_DISCOVERY=str(self.discover),SYNTHETIC_CALLS=str(self.calls),SYNTHETIC_RAW=str(self.raw))

    def run_wrapper(self,names,raw,script,*options):
        self.discover.write_text("\n".join(names)+"\n");self.raw.write_bytes(raw);self.calls.unlink(missing_ok=True)
        p=subprocess.run([shutil.which("cmake"),f"-DTEST_EXECUTABLE={self.exe}",f"-DTEST_LOG={self.root/'log'}",
                          *options,"-P",str(ROOT/"cmake"/script)],env=self.env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=20)
        return p.returncode,json.loads(self.calls.read_text()) if self.calls.exists() else None,p.stdout

    def test_old_cohorts_exact_with_catalog_and_both_new_exclusions(self):
        old=[f"slot{i}" for i in range(80)]
        from pinned_qt_credential_settings_gate import CASES as credential_cases
        old_catalog=old[:20]+[CATALOG,*credential_cases]+old[20:]
        new=old_catalog[:13]+[u.CASES["workbench"]]+old_catalog[13:57]+[u.CASES["viewer"]]+old_catalog[57:]
        for count in (12,24):
            for index in range(count):
                rc,selected,raw=self.run_wrapper(new,b"synthetic ordinary\n","RunWorkspaceFlow.cmake",
                    f"-DSHARD_COUNT={count}",f"-DSHARD_INDEX={index}","-DEXCLUDE_GD017=ON")
                self.assertEqual(rc,0,raw);self.assertEqual(selected,old[index::count])
        for invalid in (old_catalog,old_catalog+[u.CASES["viewer"]],new+[u.CASES["workbench"]],new+[old[0]]):
            rc,selected,_=self.run_wrapper(invalid,b"", "RunWorkspaceFlow.cmake","-DSHARD_COUNT=12","-DSHARD_INDEX=0","-DEXCLUDE_GD017=ON")
            self.assertNotEqual(rc,0);self.assertIsNone(selected)

    def test_dedicated_actual_parser_flags_and_strict_markers(self):
        names=discovery().decode().splitlines()
        for lane,case in u.CASES.items():
            for fmt in u.FORMATS:
                opts=(f"-DGD017_LANE={lane}",f"-DGD017_FORMAT={fmt}")
                valid=log(lane,fmt)
                rc,selected,raw=self.run_wrapper(names,valid,"RunWorkspaceFlowGd017.cmake",*opts)
                self.assertEqual(rc,0,raw);self.assertEqual(selected,[f"{case}:{fmt}"])
                a,b,c,d=valid.splitlines(keepends=True)
                for token in MARKERS:
                    for identity in (f"WorkspaceFlowTest::{case}({fmt})","Foreign::x()"):
                        extra=f"{token}   : {identity}\n".encode()
                        for invalid in (extra+valid,a+b+extra+c+d,valid+extra):
                            rc,_,raw=self.run_wrapper(names,invalid,"RunWorkspaceFlowGd017.cmake",*opts)
                            self.assertNotEqual(rc,0,raw)
                for invalid in (log(lane,fmt,160001),a+c+d,valid+b"SKIP : foreign\n",valid+b"PASS : foreign\n"):
                    rc,_,raw=self.run_wrapper(names,invalid,"RunWorkspaceFlowGd017.cmake",*opts)
                    self.assertNotEqual(rc,0,raw)
                for incomplete in (names[:-2],names+[case]):
                    rc,selected,_=self.run_wrapper(incomplete,valid,"RunWorkspaceFlowGd017.cmake",*opts)
                    self.assertNotEqual(rc,0);self.assertIsNone(selected)

if __name__=="__main__":
    unittest.main()
