"""Structural unit tests only; synthetic PNGs here are not runtime screenshots."""
import struct
import json
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import source_visual_manifest as v
import v3_release_gate as g


def png(width=480, height=260):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0)) + chunk(
        b"IDAT", zlib.compress((b"\0" + bytes(width)) * height)) + chunk(b"IEND", b"")


class SourceVisualManifestTest(unittest.TestCase):
    def test_bind_real_id_but_never_promote_structural_unit_fixture(self):
        with tempfile.TemporaryDirectory() as name:
            d = Path(name)
            p = d / "GD-044-native--testPrivateSplit--sha256.png"
            p.write_bytes(png())
            out = v.manifest(d, g.BASE, "fixture", "fixture-run", "success")
            self.assertFalse(out["native_installed"])
            self.assertFalse(out["release_eligible"])
            self.assertEqual(len(out["captures"]), 1)
            self.assertEqual(out["captures"][0]["id"], "GD-044")
            self.assertEqual(out["captures"][0]["visual_review"], "pending")
            self.assertEqual(out["captures"][0]["sha256"], g.file_sha(p))
            self.assertEqual(out["captures"][0]["reference_sha256"], g.design(g.ROOT)["GD-044"]["reference_sha256"])

    def test_bind_flow_capture_as_flow_not_page_or_release_acceptance(self):
        with tempfile.TemporaryDirectory() as name:
            d = Path(name)
            p = d / "FLOW-09-sha1-preview--linkedStageFlow09ActualLockSwitchAndStaleAudit--sha1.png"
            p.write_bytes(png())
            result = v.manifest(d, g.BASE, "fixture", "fixture-run", "failure")
            self.assertEqual(result["source_test_status"], "failure")
            self.assertFalse(result["native_installed"])
            self.assertFalse(result["release_eligible"])
            self.assertEqual(result["captures"][0]["reference_kind"], "flow")
            self.assertEqual(result["captures"][0]["id"], "FLOW-09")
            self.assertEqual(result["captures"][0]["reference_sha256"], g.design(g.ROOT)["FLOW-09"]["reference_sha256"])
            p.unlink()
            (d / "FLOW-99--invalid.png").write_bytes(png())
            with self.assertRaises(g.GateError):
                v.manifest(d, g.BASE, "fixture", "fixture-run", "failure")

    def test_coverage_counts_canonical_ids_not_variants_and_flags_identical_pixels(self):
        with tempfile.TemporaryDirectory() as name:
            d = Path(name)
            for image in ("GD-044-native--one--sha1.png", "GD-044-native--one--sha256.png",
                          "GD-045-native--two.png", "FLOW-09-preview--three.png"):
                (d / image).write_bytes(png())
            result = v.manifest(d, g.BASE, "fixture", "fixture-run", "failure")
            coverage = result["source_capture_coverage"]
            self.assertEqual(coverage["page"]["expected"], 235)
            self.assertEqual(coverage["page"]["distinct_captured"], 2)
            self.assertEqual(coverage["page"]["captured_ids"], ["GD-044", "GD-045"])
            self.assertEqual(len(coverage["page"]["missing_ids"]), 233)
            self.assertEqual(coverage["flow"]["expected"], 15)
            self.assertEqual(coverage["flow"]["distinct_captured"], 1)
            self.assertEqual(coverage["identical_pixels_across_ids"][0]["ids"],
                             ["FLOW-09", "GD-044", "GD-045"])
            self.assertFalse(result["release_eligible"])

    @staticmethod
    def scope_fixture(directory, image, kind, surface, logical=(1600,900), pixel=(1600,900)):
        p=directory/image
        p.write_bytes(png(*pixel))
        data={"schema":"gitdock-source-capture-scope-v1","file":p.name,"candidate":g.BASE,
              "runner":"fixture","run_id":"fixture-run","scope":kind,"surface":surface,
              "logical_width":logical[0],"logical_height":logical[1],"pixel_width":pixel[0],"pixel_height":pixel[1],
              "sha256":g.file_sha(p)}
        sidecar=p.with_name(p.name+".scope.json")
        sidecar.write_text(json.dumps(data),encoding="utf-8")
        return p,sidecar,data

    def test_scoped_capture_metadata_is_separate_from_canonical_coverage(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            wide,sidecar,_=self.scope_fixture(d,"GD-095--objectQueryPageActualShellAndSelection--sha1.png","workbench_wide","object_query_page")
            self.scope_fixture(d,"GD-095-narrow-full-page--objectQueryPageActualShellAndSelection--sha1.png","workbench_narrow","object_query_page",(1100,650),(2200,1300))
            self.scope_fixture(d,"GD-095-quick-dialog--objectInspectorNavigatesTreeAndReturns.png","modal_dialog","object_inspector_quick_dialog",(900,550),(900,550))
            # A wide image without trustworthy call-site metadata stays
            # unknown: neither dimensions nor GD label confer workbench scope.
            (d/"GD-095-older--legacyFixture.png").write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            scope=out["source_capture_scope_coverage"]
            self.assertEqual(out["source_capture_coverage"]["page"]["distinct_captured"],1)
            self.assertEqual([scope[k]["captures"] for k in v.SCOPE_KINDS],[1,1,1,0,1])
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-095"])
            item=next(x for x in out["captures"] if x["path"]==wide.name)
            self.assertEqual(item["capture_scope"]["sidecar_sha256"],g.file_sha(sidecar))
            self.assertEqual(item["capture_scope"]["sidecar_path"],sidecar.name)
            self.assertTrue(item["capture_scope"]["sidecar_verified"])
            old=next(x for x in out["captures"] if x["test_fixture"]=="GD-095-older--legacyFixture")
            self.assertEqual(old["capture_scope"],{"kind":"unknown","sidecar_verified":False})
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            self.assertEqual(out["source_test_status"],"failure")
            self.assertTrue(all(x["visual_review"]=="pending" for x in out["captures"]))

    def test_refuse_scope_mismatch_wrong_context_or_unrecognized_fixture(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            p,q,data=self.scope_fixture(d,"GD-095--objectQueryPageActualShellAndSelection--sha1.png","workbench_wide","object_query_page")
            for field,value in (("candidate","f"*64),("runner","other"),("run_id","other"),("file","different.png"),
                                ("scope","modal_dialog"),("surface","other"),("logical_width",1100),("pixel_width",1100),
                                ("logical_height",True),("sha256","0"*64),("unknown","hidden-data")):
                with self.subTest(field=field):
                    altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered),encoding="utf-8")
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","success")
            q.write_text(json.dumps(data)[:-1]+',"file":"'+p.name+'"}',encoding="utf-8")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","success")
            q.unlink();p.unlink()
            self.scope_fixture(d,"GD-095-older--legacyFixture.png","workbench_wide","object_query_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","success")

    def test_refuse_orphan_extra_and_nonregular_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            q=d/"orphan.png.scope.json";q.write_text("{}",encoding="utf-8")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            q.unlink()
            q=d/".hidden";q.write_text("hidden-data",encoding="utf-8")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            q.unlink()
            _,sidecar,_=self.scope_fixture(d,"GD-095--objectQueryPageActualShellAndSelection--sha1.png","workbench_wide","object_query_page")
            sidecar.unlink();sidecar.mkdir()
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_refuse_unknown_page_wrong_file_and_missing_success_capture(self):
        with tempfile.TemporaryDirectory() as name:
            d = Path(name)
            with self.assertRaises(g.GateError):
                v.manifest(d, g.BASE, "fixture", "fixture-run", "success")
            self.assertEqual(v.manifest(d, g.BASE, "fixture", "fixture-run", "failure")["captures"], [])
            p = d / "GD-999--testUnknown.png"
            p.write_bytes(png())
            with self.assertRaises(g.GateError):
                v.manifest(d, g.BASE, "fixture", "fixture-run", "success")
            p.unlink()
            p = d / "GD-001--testInvalid.png"
            p.write_bytes(png(20, 20))
            with self.assertRaises(g.GateError):
                v.manifest(d, g.BASE, "fixture", "fixture-run", "success")


if __name__ == "__main__":
    unittest.main()
