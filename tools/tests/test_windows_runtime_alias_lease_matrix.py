"""Synthetic report/parser tests; standalone native test remains Windows-only."""
import copy
import contextlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest
from unittest import mock

PROBE = Path(__file__).resolve().parents[1] / "probe_windows_runtime_alias_lease_matrix.py"
sys.path.insert(0, str(PROBE.parent))
import probe_windows_runtime_alias_lease_matrix as m


def accepted():
    return dict(open_accepted=True, open_error=None, close_ok=True, close_error=None)


def denied(code=32):
    return dict(open_accepted=False, open_error=code, close_ok=None, close_error=None)


def synthetic(late=False):
    report = m.new_report()
    report.update(platform="win32", filesystem="NTFS", identity_and_bytes_rechecked=True,
                  same_volume_rechecked=True, namespace_rechecked=True,
                  independent_copy_single_link=True)
    report["late_third_link"] = dict(
        requested=True, accepted=late, denial=None if late else 32,
        before_count=2, after_count=3 if late else 2,
        held_identity_rechecked=True, all_known_names_read_back=True)
    held, release = m.matrix_labels(late)
    report["rows"] = {label: denied() for label in held}
    report["rows"].update({label: accepted() for label in release})
    return report


class MatrixParser(unittest.TestCase):
    def test_complete_positive_is_not_production_authority(self):
        report = synthetic()
        classification = m.classify(report)
        self.assertTrue(classification["observation_complete"])
        self.assertTrue(classification["strict_exclusion_observation_passed"])
        for key in m.FORBIDDEN:
            self.assertIs(report[key], False)

    def test_observed_alias_delete_acceptance_keeps_old_strict_failure(self):
        report = synthetic()
        report["rows"]["hold_original_alias_delete"] = accepted()
        report["rows"]["hold_alias_original_delete"] = accepted()
        classified = m.classify(report)
        self.assertTrue(classified["observation_complete"])
        self.assertFalse(classified["primary_all_sharing_exclusions_verified"])
        self.assertFalse(classified["held_matrix_all_sharing_exclusions_verified"])
        self.assertFalse(classified["strict_exclusion_observation_passed"])

    def test_late_third_acceptance_is_not_a_namespace_freeze(self):
        report = synthetic(late=True)
        self.assertIn("hold_both_after_late_delete", report["rows"])
        self.assertIn("hold_three_late_delete", report["rows"])
        report["rows"]["hold_both_after_late_delete"] = accepted()
        classified = m.classify(report)
        self.assertTrue(classified["primary_all_sharing_exclusions_verified"])
        self.assertTrue(classified["observation_complete"])
        self.assertFalse(classified["strict_exclusion_observation_passed"])
        # Even if every observed post-create open is denied, the successful
        # late link is itself incompatible with the stricter observation.
        report["rows"]["hold_both_after_late_delete"] = denied()
        self.assertFalse(m.classify(report)["strict_exclusion_observation_passed"])
        self.assertFalse(report["all_installed_links_frozen"])

    def test_malformed_observations_refused(self):
        source = synthetic()
        mutations = [
            lambda r: r["rows"].pop("hold_original_alias_delete"),
            lambda r: r["rows"].update({"foreign-path": denied()}),
            lambda r: r["rows"]["hold_original_alias_delete"].update(open_error=None),
            lambda r: r["rows"]["released_original_delete"].update(open_error=32),
            lambda r: r["rows"]["released_original_delete"].update(close_ok=False),
            lambda r: r["late_third_link"].update(after_count=3),
            lambda r: r["late_third_link"].update(denial=None),
            lambda r: r.update(same_volume_rechecked=False),
            lambda r: r.update(namespace_rechecked=False),
            lambda r: r.update(production_writes_authorized=True),
            lambda r: r.update(all_installed_links_frozen=True),
            lambda r: r.update(raw_path="not permitted"),
        ]
        for change in mutations:
            report = copy.deepcopy(source); change(report)
            with self.assertRaises(RuntimeError):
                m.classify(report)
        report = synthetic(late=True)
        report["rows"].pop("hold_three_late_delete")
        with self.assertRaises(RuntimeError):
            m.classify(report)

    def test_alternative_denial_not_sharing_violation(self):
        report = synthetic()
        report["rows"]["hold_original_alias_delete"] = denied(5)
        classified = m.classify(report)
        self.assertTrue(classified["observation_complete"])
        self.assertFalse(classified["strict_exclusion_observation_passed"])
        report = synthetic()
        report["late_third_link"]["denial"] = 5
        self.assertFalse(m.classify(report)["strict_exclusion_observation_passed"])

    def test_open_and_close_are_separate_observations(self):
        def error(code):
            exc = OSError("synthetic status"); exc.winerror = code
            return exc
        class Context:
            def __init__(self, enter=None, close=None):
                self.enter = enter; self.close = close
            def __enter__(self):
                if self.enter is not None: raise error(self.enter)
                return object()
            def __exit__(self, *unused):
                if self.close is not None: raise error(self.close)
        rows = {}
        m.observe_access(rows, "accepted", lambda: Context())
        m.observe_access(rows, "denied", lambda: Context(enter=32))
        self.assertEqual(rows["accepted"], accepted())
        self.assertEqual(rows["denied"], denied())
        with self.assertRaises(OSError):
            m.observe_access(rows, "close_failed", lambda: Context(close=32))
        self.assertEqual(rows["close_failed"], dict(open_accepted=True,
            open_error=None, close_ok=False, close_error=32))
        self.assertFalse(m.is_denial32(rows["close_failed"]))
        with self.assertRaises(RuntimeError):
            m.validate_row(rows["close_failed"])
        with self.assertRaises(RuntimeError):
            m.observe_access(rows, "accepted", lambda: Context())

    def test_no_report_path_or_other_argument_can_be_supplied(self):
        for args in (["--report", r"C:\existing.dat:report"],
                     ["--report", r"\\server\share\report.json"],
                     ["--report", r"\\.\device"],
                     ["--report", r"C:\unrelated\new.json"], ["/outside/report.json"]):
            out, err = io.StringIO(), io.StringIO()
            with mock.patch.object(m, "run", side_effect=AssertionError("must not run")), \
                 contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                self.assertEqual(m.main(args), 2)
            self.assertEqual(out.getvalue(), "")
            self.assertEqual(err.getvalue(),
                "This diagnostic accepts no arguments; report is written to stdout.\n")

    def test_report_stdout_encoding_is_one_bounded_deterministic_document(self):
        report = synthetic(late=True)
        report.update(m.classify(report))
        body = m.encode_report(report)
        self.assertEqual(body, m.encode_report(report))
        self.assertTrue(body.endswith(b"\n"))
        self.assertNotIn(b"\r", body)
        self.assertLessEqual(len(body), m.MAX_REPORT_BYTES)
        self.assertEqual(json.loads(body), report)
        report["unexpected"] = "x" * m.MAX_REPORT_BYTES
        with self.assertRaises(RuntimeError):
            m.encode_report(report)

    def test_main_stdout_keeps_negative_and_encoding_failure_red(self):
        # Synthetic measurement injection only; no real native result claimed.
        class BinaryStdout:
            def __init__(self):
                self.buffer = io.BytesIO()
        report = synthetic(late=True)
        report["rows"]["hold_original_alias_delete"] = accepted()
        report.update(m.classify(report))
        output = BinaryStdout()
        with mock.patch.object(m.sys, "stdout", output), \
             mock.patch.object(m, "run", side_effect=lambda r: r.update(report)):
            self.assertEqual(m.main([]), 1)
        self.assertEqual(output.buffer.getvalue(), m.encode_report(report))
        output = BinaryStdout()
        oversized = dict(report, unexpected="x" * m.MAX_REPORT_BYTES)
        with mock.patch.object(m.sys, "stdout", output), \
             mock.patch.object(m, "run", side_effect=lambda r: r.update(oversized)):
            self.assertEqual(m.main([]), 1)
        fallback = json.loads(output.buffer.getvalue())
        self.assertFalse(fallback["strict_exclusion_observation_passed"])
        self.assertEqual(fallback["failure"]["type"], "ReportEncodingFailed")
        self.assertLessEqual(len(output.buffer.getvalue()), m.MAX_REPORT_BYTES)

    @unittest.skipIf(os.name == "nt", "non-Windows refusal only")
    def test_non_windows_refuses_native_measurement(self):
        report = m.new_report()
        with self.assertRaises(RuntimeError):
            m.run(report)
        self.assertFalse(report["observation_complete"])
        self.assertFalse(report["strict_exclusion_observation_passed"])


@unittest.skipUnless(os.name == "nt", "actual native Windows diagnostic only")
class NativeInertMatrix(unittest.TestCase):
    def test_actual_native_matrix(self):
        result = subprocess.run([sys.executable, "-B", str(PROBE)],
                                capture_output=True, timeout=60)
        self.assertTrue(result.stdout.endswith(b"\n"))
        self.assertLessEqual(len(result.stdout), m.MAX_REPORT_BYTES)
        report = json.loads(result.stdout)
        self.assertEqual(result.stdout, m.encode_report(report))
        self.assertTrue(report["observation_complete"], report)
        self.assertEqual(m.classify(report), {key: report[key]
            for key in m.classify(report)})
        for key in m.FORBIDDEN:
            self.assertIs(report[key], False)
        # Remain explicitly red when a sharing exclusion is incomplete.
        self.assertEqual(result.returncode, 0, report)
        self.assertTrue(report["strict_exclusion_observation_passed"])


if __name__ == "__main__":
    unittest.main()
