"""Structural unit tests only; synthetic PNGs here are not runtime screenshots."""
import struct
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
