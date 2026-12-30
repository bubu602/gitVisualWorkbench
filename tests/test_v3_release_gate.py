import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import v3_release_gate as g
import package_smoke as smoke
import v3_progress as progress


class ReleaseGateTests(unittest.TestCase):
    def test_exact_baseline_and_original_case_status(self):
        items = g.load_ledger(ROOT)
        counts = {kind: sum(x["kind"] == kind for x in items.values()) for kind in ("page", "test", "flow")}
        self.assertEqual(counts, {"page": 235, "test": 705, "flow": 15})
        self.assertTrue(all(x["level"] in g.LEVELS for x in items.values()))
        self.assertTrue(all(x["reference"]["执行状态"] == "待执行" for x in items.values() if x["kind"] != "page"))

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        for file in g.REFERENCE:
            dest = self.root / file
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / file, dest)
        data = json.loads((ROOT / g.LEDGER).read_text(encoding="utf-8"))
        self.data = data
        for item in data["items"].values():
            for path in item[4]:
                p = self.root / path
                p.parent.mkdir(parents=True, exist_ok=True)
                p.touch()

    def save(self):
        dest = self.root / g.LEDGER
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_text(json.dumps(self.data, ensure_ascii=False), encoding="utf-8")

    def test_missing_id(self):
        self.data["items"].pop("GD-235-C")
        self.save()
        with self.assertRaisesRegex(g.GateError, "omits"):
            g.load_ledger(self.root)

    def test_modified_exact_case(self):
        self.data["items"]["GD-001-A"][1] = "0" * 64
        self.save()
        with self.assertRaisesRegex(g.GateError, "changed source"):
            g.load_ledger(self.root)

    def test_wrong_type_and_missing_gap(self):
        self.data["items"]["GD-001-A"][0] = "page"
        self.save()
        with self.assertRaisesRegex(g.GateError, "changed source"):
            g.load_ledger(self.root)
        self.data["items"]["GD-001-A"][0] = "test"
        self.data["items"]["GD-001-A"][3] = "missing"
        self.save()
        with self.assertRaisesRegex(g.GateError, "evidence level/gap"):
            g.load_ledger(self.root)

    def test_reference_tampering(self):
        self.save()
        path = self.root / next(iter(g.REFERENCE))
        path.write_bytes(path.read_bytes() + b"\n")
        with self.assertRaisesRegex(g.GateError, "reference changed"):
            g.load_ledger(self.root)

    def test_current_ledger_may_be_promoted_after_independent_review(self):
        self.data["items"]["GD-017"][2] = "verified"
        self.save()
        self.assertEqual(g.load_ledger(self.root)["GD-017"]["level"], "verified")
        with self.assertRaises((g.GateError, OSError)):
            g.verify(self.root, self.root, self.root / "manifest.json", "", g.BASE)

    def test_partial_probe_reference_binding(self):
        design = g.design(ROOT)
        self.assertEqual(set(smoke.V3_PARTIAL_REFERENCES), {"GD-001", "GD-002", "GD-010", "GD-013", "GD-017", "GD-017-B"})
        for key, sha in smoke.V3_PARTIAL_REFERENCES.items():
            self.assertEqual(design[key]["reference_sha256"], sha)
        self.assertEqual(set(smoke.V3_PRIVATE_STAGE_REFERENCES), {"GD-219", "GD-219-A"})
        for key, sha in smoke.V3_PRIVATE_STAGE_REFERENCES.items():
            self.assertEqual(design[key]["reference_sha256"], sha)

    def test_module_accounting_covers_every_exact_identifier(self):
        report = progress.summarize(ROOT)
        self.assertEqual(len(report["modules"]), 21)
        self.assertFalse(report["release_approved"])
        self.assertEqual(sum(sum(m["pages"].values()) for m in report["modules"]), 235)
        self.assertEqual(sum(sum(m["cases"].values()) for m in report["modules"]), 705)
        self.assertEqual(sum(report["totals"]["flow"].values()), 15)

    def test_blanket_claim_does_not_release(self):
        for item in self.data["items"].values():
            item[2] = "verified"
        self.save()
        with self.assertRaises((g.GateError, OSError)):
            g.verify(self.root, self.root, self.root / "manifest.json", "", g.BASE)

    def test_artifact_hash_and_duplicate(self):
        p = self.root / "a.json"
        p.write_bytes(b"{}")
        used = set()
        entry = {"path": "a.json", "sha256": g.file_sha(p)}
        g.validate_artifact(self.root, entry, used, "observation")
        with self.assertRaisesRegex(g.GateError, "reused"):
            g.validate_artifact(self.root, entry, used, "observation")
        with self.assertRaisesRegex(g.GateError, "bad"):
            g.validate_artifact(self.root, {**entry, "sha256": "0" * 64}, set(), "observation")
        with self.assertRaisesRegex(g.GateError, "relative"):
            g.safe_file(self.root, str(p))

    def native_evidence_fixture(self, platform):
        # Synthetic validator-unit-test input only; never release evidence.
        def artifact(name, payload):
            p = self.root / name
            p.write_bytes(payload if isinstance(payload, bytes) else g.canonical(payload))
            return {"path": name, "sha256": g.file_sha(p)}
        pkg = artifact("candidate.pkg", b"synthetic-package")
        identity = {
            "candidate": g.BASE, "platform": platform,
            "run_id": "fixture-run", "job_id": "fixture-job",
            "runner_id": "fixture-runner", "package_sha256": pkg["sha256"],
        }
        checks = {k: {"result": "pass", "observed": f"fixture {k}",
                      "log": artifact(k + ".log", k.encode())}
                  for k in g.NATIVE_CHECKS}
        checks["signature"].update(scheme=g.SIGNATURE_SCHEMES[platform], signer="fixture-signer")
        if platform == "linux-x64":
            checks["signature"]["detached_signature"] = artifact("candidate.sig", b"fixture-sig")
        if platform == "macos-arm64":
            checks["signature"].update(notarized=True, staple_verified=True)
        native = {**identity, "checks": checks}
        review = {**identity, "result": "pass", "reviewer": "fixture-reviewer",
                  "source_run_verified": True, "package_signature_verified": True}
        run = {**identity, "native_installed": True, "package": pkg,
               "native_report": artifact("native.json", native),
               "independent_review": artifact("review.json", review)}
        return run, native, review, artifact

    def test_native_provenance_requires_exact_package_and_all_lifecycle_checks(self):
        for platform in g.PLATFORMS:
            run, report, _, artifact = self.native_evidence_fixture(platform)
            with self.subTest(platform=platform):
                identity = g.native_provenance(self.root, platform, run, g.BASE, set())
                self.assertEqual(identity["package_sha256"], run["package_sha256"])
                for key in ("package", "native_report", "independent_review"):
                    omitted = dict(run)
                    omitted.pop(key)
                    with self.assertRaises(g.GateError):
                        g.native_provenance(self.root, platform, omitted, g.BASE, set())
                with self.assertRaisesRegex(g.GateError, "package hash"):
                    g.native_provenance(self.root, platform, {**run, "package_sha256": "0" * 64},
                                        g.BASE, set())
                report["checks"].pop("uninstallation")
                report_entry = artifact("native.json", report)
                with self.assertRaisesRegex(g.GateError, "lifecycle checks incomplete"):
                    g.native_provenance(self.root, platform, {**run, "native_report": report_entry},
                                        g.BASE, set())

    def test_native_provenance_rejects_unsigned_unreviewed_wrong_candidate_and_platform(self):
        run, report, review, artifact = self.native_evidence_fixture("macos-arm64")
        report["checks"]["signature"]["notarized"] = False
        bad = artifact("native-bad.json", report)
        with self.assertRaisesRegex(g.GateError, "notarized"):
            g.native_provenance(self.root, "macos-arm64", {**run, "native_report": bad}, g.BASE, set())
        review["package_signature_verified"] = False
        bad = artifact("review-bad.json", review)
        with self.assertRaisesRegex(g.GateError, "independent"):
            g.native_provenance(self.root, "macos-arm64", {**run, "independent_review": bad}, g.BASE, set())
        with self.assertRaisesRegex(g.GateError, "candidate"):
            g.native_provenance(self.root, "macos-arm64", run, "0" * 64, set())
        with self.assertRaisesRegex(g.GateError, "identity mismatch"):
            g.native_provenance(self.root, "linux-x64", run, g.BASE, set())

    def test_native_provenance_rejects_tampered_actual_package_bytes(self):
        run, _, _, _ = self.native_evidence_fixture("windows-x64")
        (self.root / "candidate.pkg").write_bytes(b"substituted bytes")
        with self.assertRaisesRegex(g.GateError, "bad package hash"):
            g.native_provenance(self.root, "windows-x64", run, g.BASE, set())


if __name__ == "__main__":
    unittest.main()
