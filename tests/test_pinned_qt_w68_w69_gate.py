"""Synthetic parser/identity tests only; never actual product execution evidence."""
import json
import struct
import zlib
from pathlib import Path
import sys
import tempfile
import unittest
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tools"))
import pinned_qt_w68_w69_gate as u
import pinned_qt_w62_w65_gate as previous
import pinned_qt_w66_w67_gate as previous_workbench
import v3_release_gate as g
import source_visual_manifest as visual


class W68W69GateTest(unittest.TestCase):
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
        self.images=self.out/"visual"
        for serial,(name,(scope,surface,dims)) in enumerate(sorted(u.REQUIRED_SCOPES.items()),1):
            self.image(name,scope,surface,dims,dims,serial)
        self.bind()

    def image(self,name,scope,surface,logical,pixel,serial=1):
        # Valid synthetic PNG bytes with distinct actual pixels for structural
        # parser checks. Never execution or real visual evidence.
        p=self.images/name;w,h=pixel
        def chunk(kind,data):return struct.pack(">I",len(data))+kind+data+struct.pack(">I",zlib.crc32(kind+data))
        p.write_bytes(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",w,h,8,2,0,0,0))+
                      chunk(b"IDAT",zlib.compress((b"\0"+bytes([serial])*(w*3))*h))+chunk(b"IEND",b""))
        q=p.with_name(p.name+".scope.json")
        data={"schema":"gitdock-source-capture-scope-v1","file":name,"candidate":g.BASE,
              "runner":"ubuntu-24.04","run_id":"123","scope":scope,"surface":surface,
              "logical_width":logical[0],"logical_height":logical[1],"pixel_width":w,"pixel_height":h,"sha256":g.file_sha(p)}
        q.write_text(json.dumps(data));return p,q,data

    def bind(self,code=0,visual_bound=True,**changes):
        manifest=self.images/"source-visual-manifest.json";manifest.unlink(missing_ok=True)
        count=None;sha=None
        if visual_bound:
            actual=visual.manifest(self.images,g.BASE,"ubuntu-24.04","123","success" if code==0 else "failure")
            manifest.write_text(json.dumps(actual));count=len(actual["captures"]);sha=g.file_sha(manifest)
        data={"schema":"gitdock-source-only-pinned-qt-"+u.LANE+"-v1","candidate":g.BASE,
              "platform":"ubuntu-24.04","run_id":"123","run_attempt":"1",
              "source_only":True,"installed_acceptance":False,"production_package":False,
              "test_status":"passed" if code==0 else "failed","exit_code":code,
              "core_sha256":g.file_sha(self.core),"workspace_flow_test_sha256":g.file_sha(self.qt),
              "fixture_git_sha256":g.file_sha(self.git),"log_sha256":g.file_sha(self.log),
              "capture_count":count,"source_visual_manifest_sha256":sha,"hook_interpreter_required":False}
        data.update(changes)
        (self.out/"manifest.json").write_text(json.dumps(data))

    def validate(self,code=0,**changes):
        args=dict(out=self.out,candidate=g.BASE,platform="ubuntu-24.04",run_id="123",attempt="1",
                  exit_code=code,visual_bound=True,source_core=self.core,source_qt=self.qt,git_exe=self.git,work=self.work)
        args.update(changes)
        return u.validate(**args)

    def test_exact_named_contract(self):
        self.assertEqual(len(u.ROWS),4)
        self.assertEqual(len(set(u.ROWS)),4)
        self.assertFalse(set(u.ROWS)&(set(previous.ROWS)|set(previous_workbench.ROWS)))
        self.assertEqual(set(u.FUNCTIONS),{"treeCompareWorkbenchActualImmutableDirectionsAndLateScope","packIndexWorkbenchActualPairsAndLateScope"})
        self.assertEqual(u.REQUIRED_SCOPES,{
            "GD-108-unified-selected-patch-full-workbench--treeCompareWorkbenchActualImmutableDirectionsAndLateScope--sha1.png":("workbench_wide","tree_compare_unified_selected_patch_page",(1600,900)),
            "GD-108-unified-selected-patch-narrow-workbench--treeCompareWorkbenchActualImmutableDirectionsAndLateScope--sha1.png":("workbench_narrow","tree_compare_unified_selected_patch_page",(1100,650)),
            "GD-133-verified-index-full-workbench--packIndexWorkbenchActualPairsAndLateScope--sha1.png":("workbench_wide","verified_pack_index_page",(1600,900)),
            "GD-133-verified-index-narrow-workbench--packIndexWorkbenchActualPairsAndLateScope--sha1.png":("workbench_narrow","verified_pack_index_page",(1100,650)),
            "GD-108-split-selected-patch-full-workbench--treeCompareWorkbenchActualImmutableDirectionsAndLateScope--sha1.png":("workbench_wide","tree_compare_split_selected_patch_page",(1600,900)),
        })
        self.assertEqual(self.validate(),{"diagnostics_bound":"true","visual_bound":"true"})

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

    def test_exact_scopes_missing_unknown_foreign_and_wrong_identity(self):
        name=sorted(u.REQUIRED_SCOPES)[0];p=self.images/name;q=p.with_name(p.name+".scope.json")
        image=p.read_bytes();side=q.read_text();data=json.loads(side)
        p.unlink();q.unlink();self.bind()
        with self.assertRaises(g.GateError):self.validate()
        self.bind(1);self.assertEqual(self.validate(1)["visual_bound"],"true")
        p.write_bytes(image);q.write_text(side);self.bind()
        for field,value in (("scope","modal_dialog"),("surface","foreign_surface"),("logical_width",900),
                            ("candidate","f"*64),("runner","foreign"),("run_id","124"),("pixel_width",1000)):
            q.write_text(json.dumps(dict(data,**{field:value})))
            with self.assertRaises(g.GateError):self.validate()
            q.write_text(side)
        q.unlink();self.bind()
        with self.assertRaises(g.GateError):self.validate()
        q.write_text(side);self.bind()
        foreign=self.images/"GD-065-legacy--olderFixture--sha1.png";foreign.write_bytes(image);self.bind(1)
        with self.assertRaises(g.GateError):self.validate(1)
        self.bind(1,False);self.assertEqual(self.validate(1,visual_bound=False),{"diagnostics_bound":"true","visual_bound":"false"})
        self.bind(0,False)
        with self.assertRaises(g.GateError):self.validate(visual_bound=False)
        foreign.unlink()
        wrong=self.images/name.replace("--sha1.png","--sha256.png");wrong.write_bytes(image)
        self.bind(1)
        with self.assertRaises(g.GateError):self.validate(1)
        wrong.unlink()
        q.write_text(side);self.bind()
        extra=self.out/"extra.png";extra.write_bytes(image)
        with self.assertRaises(g.GateError):self.validate()

    def test_each_old_scope_and_new_split_scope_remain_mandatory(self):
        split="GD-108-split-selected-patch-full-workbench--treeCompareWorkbenchActualImmutableDirectionsAndLateScope--sha1.png"
        old="GD-108-unified-selected-patch-full-workbench--treeCompareWorkbenchActualImmutableDirectionsAndLateScope--sha1.png"
        for name in sorted(u.REQUIRED_SCOPES):
            with self.subTest(missing=name):
                p=self.images/name;q=p.with_name(p.name+".scope.json")
                raw=p.read_bytes();metadata=q.read_bytes();p.unlink();q.unlink();self.bind()
                with self.assertRaises(g.GateError):self.validate()
                p.write_bytes(raw);q.write_bytes(metadata);self.bind()
                self.assertEqual(self.validate()["visual_bound"],"true")
        p=self.images/split;q=p.with_name(p.name+".scope.json")
        meta=json.loads(q.read_text());original=p.read_bytes()
        # A unified screenshot cannot masquerade as split even with exact
        # expected identity and a newly bound digest; old wide remains present.
        p.write_bytes((self.images/old).read_bytes());q.write_text(json.dumps(dict(meta,sha256=g.file_sha(p))));self.bind()
        with self.assertRaises(g.GateError):self.validate()
        p.write_bytes(original);q.write_text(json.dumps(meta));self.bind()
        for field,value in (("surface","tree_compare_unified_selected_patch_page"),("scope","workbench_narrow"),("logical_width",1100),("logical_height",650),("file",old)):
            q.write_text(json.dumps(dict(meta,**{field:value})))
            with self.assertRaises(g.GateError):self.validate()
            q.write_text(json.dumps(meta))
        q.unlink();self.bind()
        with self.assertRaises(g.GateError):self.validate()
        q.write_text(json.dumps(meta));self.bind();self.assertEqual(self.validate()["visual_bound"],"true")

    def test_crc_pixel_scale_and_duplicate_capture_rejected(self):
        name=sorted(u.REQUIRED_SCOPES)[0];scope,surface,dims=u.REQUIRED_SCOPES[name]
        p=self.images/name;q=p.with_name(p.name+".scope.json")
        # Coherent scaled source dimensions are allowed; anisotropic not.
        self.image(name,scope,surface,dims,(dims[0]*2,dims[1]*2),19);self.bind()
        self.assertEqual(self.validate()["visual_bound"],"true")
        self.image(name,scope,surface,dims,(dims[0]*2,dims[1]),19);self.bind()
        with self.assertRaises(g.GateError):self.validate()
        self.image(name,scope,surface,dims,dims,19)
        raw=bytearray(p.read_bytes());raw[-1]^=1;p.write_bytes(raw)
        data=json.loads(q.read_text());data["sha256"]=g.file_sha(p);q.write_text(json.dumps(data));self.bind()
        with self.assertRaises(g.GateError):self.validate()
        self.image(name,scope,surface,dims,dims,19)
        other=next(x for x,v in u.REQUIRED_SCOPES.items() if x!=name and v[2]==dims)
        q2=self.images/(other+".scope.json");(self.images/other).write_bytes(p.read_bytes())
        data=json.loads(q2.read_text());data["sha256"]=g.file_sha(p);q2.write_text(json.dumps(data));self.bind()
        with self.assertRaises(g.GateError):self.validate()

    def test_decode_stream_strict_valid_rgb_rgba_and_invalid_chunks(self):
        def chunk(kind,data):return struct.pack(">I",len(data))+kind+data+struct.pack(">I",zlib.crc32(kind+data))
        sig=b"\x89PNG\r\n\x1a\n"
        def hdr(depth=8,color=2,comp=0,fil=0,inter=0,w=2,h=2):
            return chunk(b"IHDR",struct.pack(">IIBBBBB",w,h,depth,color,comp,fil,inter))
        iend=chunk(b"IEND",b"")
        def png(compressed,header=None):
            return sig+(header or hdr())+chunk(b"IDAT",compressed)+iend
        rgb=(b"\0"+bytes(6))*2;rgba=(b"\4"+bytes(8))*2
        good=zlib.compress(rgb)
        u.validate_png_stream(png(good),2,2)
        u.validate_png_stream(png(zlib.compress(rgba),hdr(color=6)),2,2)
        # Split across many native compressed-chunk boundaries, no alternate
        # data stream; optional exact pHYs metadata.
        u.validate_png_stream(sig+hdr()+chunk(b"pHYs",struct.pack(">IIB",3780,3780,1))+
                              b"".join(chunk(b"IDAT",bytes([x])) for x in good)+iend,2,2)
        for bad in (png(b""),png(b"not a zlib stream"),png(good[:-1]),png(good+b"x"),
                    png(good+zlib.compress(rgb)),png(zlib.compress(rgb+b"x")),png(zlib.compress(rgb[:-1])),
                    png(zlib.compress(b"\5"+rgb[1:])),png(good,hdr(depth=16)),png(good,hdr(color=0)),
                    png(good,hdr(comp=1)),png(good,hdr(fil=1)),png(good,hdr(inter=1)),png(good,hdr(w=3)),
                    sig+hdr()+chunk(b"IDAT",good[:2])+chunk(b"pHYs",struct.pack(">IIB",1,1,1))+chunk(b"IDAT",good[2:])+iend,
                    sig+hdr()+chunk(b"IDAT",good)+chunk(b"IDAT",b"x")+iend,
                    sig+hdr()+chunk(b"IDAT",good)+chunk(b"tEXt",b"note\0value")+iend,
                    sig+hdr()+chunk(b"IDAT",good),png(good)+b"x"):
            with self.assertRaises(g.GateError):u.validate_png_stream(bad,2,2)
        # Bound checked before allocation, even a CRC-correct IHDR.
        with self.assertRaises(g.GateError):
            u.validate_png_stream(png(good,hdr(color=6,w=8192,h=8192)),8192,8192)

    def test_bound_manifest_digest_and_exact_source_changes(self):
        manifest=self.images/"source-visual-manifest.json";d=json.loads(manifest.read_text())
        d["source_test_status"]="failure";manifest.write_text(json.dumps(d))
        with self.assertRaises(g.GateError):self.validate()
        self.bind();name=sorted(u.REQUIRED_SCOPES)[0];p=self.images/name
        p.write_bytes(p.read_bytes()+b"tamper")
        with self.assertRaises(g.GateError):self.validate()

    def test_failure_diagnostics_never_success(self):
        # Actual failed-run shape may retain only a bounded prefix and zero
        # selected PASS, but must have authentic ordered known invocation.
        head,init,selected,cleanup,total,exit_row=self.blocks[0].splitlines(keepends=True)
        self.log.write_bytes(head+init+b"FAIL! : WorkspaceFlowTest::fixture failure\n"+
                             cleanup+total.replace(b"3 passed, 0 failed",b"2 passed, 1 failed")+exit_row.replace(b"exit=0",b"exit=1"))
        self.bind(1)
        self.assertEqual(self.validate(1),{"diagnostics_bound":"true","visual_bound":"true"})
        self.bind(0)
        with self.assertRaises(g.GateError):self.validate()
        self.log.write_bytes(self.log.read_bytes()+b"PASS : ForeignSuite::bad()\n");self.bind(1)
        with self.assertRaises(g.GateError):self.validate(1)

if __name__=="__main__":unittest.main()
