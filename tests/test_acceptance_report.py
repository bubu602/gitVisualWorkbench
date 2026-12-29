"""Synthetic installed-preview reports only. No installer, network or Git calls."""

import contextlib
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from tools import acceptance_report as report


def sample(commits, bias):
    phases = {}
    requests = {}
    for i in range(25):
        # The 24th sample, not the maximum, is the nearest-rank P95.
        phases[str(i * 200)] = dict(
            context_before=i, index_verify_before=0, lease_begin=0, git_query=2 * i + bias,
            index_verify_after=0, context_after=0, lease_finish=0, decode=1, total=3 * i + 2 + bias,
        )
        requests[f"page_{i * 200}" if i else "first_page"] = i + 1
    requests.update(window_show_ms=7, window_event_loop_ms=31, core_start_call_ms=2,
                    staged_preview_first=2, staged_preview_second=3, staged_workspace_entry=5,
                    staged_workspace_stale=12, unstage_preview=8, unstage_partial=400 + bias,
                    unstage_full=500 + bias, workspace_tracked=9, workspace_inspect=10,
                    workspace_restore=11)
    return dict(
        passed=True, phase="staged_workspace_stale", index_commit_count=commits, model_rows=5000,
        history_phase_us=phases, request_ms=requests, event_loop_gap_max_ms=81,
        event_loop_gap_by_phase={"startup": {"samples": 2, "max_ms": 45},
                                 "history_paging": {"samples": 20, "max_ms": 81},
                                 "transition": {"samples": 3, "max_ms": 81}},
        event_loop_tail_ms=95, elapsed_ms=2300, elapsed_wall_ms=2400,
        peak_sampled_tree_mib=150.25 + bias, peak_sampled_ui_core_mib=70,
        peak_sampled_other_children_mib=90, sample_interval_ms=20,
    )


def fixture(system="Linux-6.8-x86_64", arch="x86_64", commits=20_000):
    return dict(os=system, arch=arch, commits=commits, passed=True, repository_unchanged=True,
                install_uninstall_verified=True, runs=[sample(commits, 0), sample(commits, 10)])


class AcceptanceReportTests(unittest.TestCase):
    def collect(self, *items):
        with tempfile.TemporaryDirectory() as folder:
            paths = []
            for n, item in enumerate(items):
                path = Path(folder) / f"逐轮-私有目录-{n}.json"
                data = item if isinstance(item, bytes) else json.dumps(item, ensure_ascii=False).encode()
                path.write_bytes(data)
                paths.append(str(path))
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                code = report.main(["--json", *paths])
            self.assertNotIn("私有目录", output.getvalue())
            summary = json.loads(output.getvalue())
            self.assertEqual(code, 0 if summary["passed"] else 1)
            return summary

    def test_platform_size_and_rounds_stay_separate(self):
        summary = self.collect(fixture("Windows-11", "AMD64"), fixture("macOS-15", "arm64", 100_000),
                               fixture(), fixture(commits=1_000_000))
        self.assertTrue(summary["passed"])
        rows = summary["reports"]
        self.assertEqual([(r["platform"], r["arch"], r["commits"]) for r in rows], [
            ("Linux", "x86_64", 20_000), ("Linux", "x86_64", 1_000_000),
            ("Windows", "x86_64", 20_000), ("macOS", "arm64", 100_000)])
        self.assertEqual([r["source"] for r in rows], [3, 4, 1, 2])
        first, repeat = rows[0]["runs"]
        self.assertEqual([first["round"], repeat["round"]], ["first", "repeat"])
        self.assertEqual(first["history_p95_us"], dict(
            context_before=23, index_verify_before=0, lease_begin=0, git_query=46,
            index_verify_after=0, context_after=0, lease_finish=0, decode=1, total=71))
        self.assertEqual(repeat["history_p95_us"]["git_query"], 56)
        self.assertEqual(first["page_request_p95_ms"], 24)
        self.assertEqual(first["heartbeat_phases"], ["history_paging", "transition"])
        self.assertEqual(first["heartbeat_max_ms"], 81)  # The 95 ms tail is not a sample.
        self.assertEqual(first["draft_ms"]["unstage_partial"], 400)
        self.assertEqual(repeat["draft_ms"]["unstage_full"], 510)
        self.assertEqual(repeat["peak_sampled_tree_mib"], 160.25)
        self.assertTrue(rows[0]["repository_unchanged"] and rows[0]["install_uninstall_verified"])

    def test_probe_evidence_is_separate_for_historical_complete_and_partial_runs(self):
        data = fixture()
        self.assertIsNone(self.collect(data)["reports"][0]["runs"][0]["immutable_probe_ms"])
        expected = dict.fromkeys(report.IMMUTABLE_PROBES_V1, 0)
        data["read_only_probe_version"] = 1
        self.assertFalse(self.collect(data)["passed"])
        data["runs"][0]["request_ms"].update(expected)
        self.assertIn("repeat.immutable_probe_ms", self.collect(data)["reports"][0]["issues"])
        data["runs"][1]["request_ms"].update(expected)
        complete = self.collect(data)
        self.assertTrue(complete["passed"])
        self.assertEqual(complete["reports"][0]["runs"][0]["immutable_probe_ms"], expected)
        del data["runs"][0]["request_ms"]["fixture_stash"]
        partial = self.collect(data)
        self.assertFalse(partial["passed"])
        self.assertIn("first.request_ms.fixture_stash", partial["reports"][0]["issues"])

    def test_native_artifact_provenance_strict_and_fault_injections(self):
        data = fixture()
        identity = dict(version=1, candidate_sha="a"*64, run_id="123",
                        runner="Linux", package="GitDock.deb", package_sha256="b"*64,
                        harness_sha256="c"*64)
        data.update(artifact_identity=identity, package=identity["package"], package_sha256="b"*64,
                    native_evidence=dict(installed=True, uninstalled=True, display_backend="xcb",
                                         repository_snapshot_rounds=4), read_only_probe_version=2)
        for run in data["runs"]:
            run["request_ms"].update(dict.fromkeys(report.IMMUTABLE_PROBES, 0))
            run["display_backend"] = "xcb"
        self.assertFalse(report.summarize(fixture(), 1, "a"*64, "123")["issues"] == [])
        self.assertFalse(report.summarize(data, 1, "a"*64, "123")["issues"])
        self.assertIn("artifact_identity", report.summarize(data, 1, "d"*64, "123")["issues"])
        self.assertIn("artifact_identity", report.summarize(data, 1, "a"*64, "124")["issues"])
        for change in (
            lambda d: d["artifact_identity"].update(package_sha256="d"*64),
            lambda d: d["artifact_identity"].update(harness_sha256=True),
            lambda d: d["artifact_identity"].update(runner="Windows"),
            lambda d: d["native_evidence"].update(display_backend="offscreen"),
            lambda d: d["runs"][1].update(display_backend="offscreen"),
            lambda d: d["native_evidence"].update(uninstalled=False),
            lambda d: d["native_evidence"].update(repository_snapshot_rounds=3),
            lambda d: d.pop("artifact_identity"),
            lambda d: d.pop("native_evidence"),
            lambda d: d.pop("read_only_probe_version"),
        ):
            clone = json.loads(json.dumps(data)); change(clone)
            self.assertFalse(self.collect(clone)["passed"])
        data.update(os="Windows-11", arch="AMD64", package="GitDock.exe")
        identity.update(runner="Windows", package="GitDock.exe")
        data["native_evidence"]["display_backend"] = "windows"
        for run in data["runs"]:
            run["display_backend"] = "windows"
        self.assertFalse(self.collect(data)["passed"])
        data["uninstall"] = dict(launcher_exit=0, active_observed=0, observed_children=1,
                                 elapsed_ms=17, remaining_count=0, remaining_sample=[])
        self.assertTrue(self.collect(data)["passed"])

    def test_matrix_requires_both_exact_platforms_candidate_and_run(self):
        def native(system, backend, suffix):
            data = fixture(system)
            runner = system.split("-")[0]
            identity = dict(version=1, candidate_sha="a"*64, run_id="123", runner=runner,
                            package="GitDock"+suffix, package_sha256="b"*64, harness_sha256="c"*64)
            data.update(artifact_identity=identity, package=identity["package"], package_sha256="b"*64,
                        native_evidence=dict(installed=True, uninstalled=True, display_backend=backend,
                                             repository_snapshot_rounds=4), read_only_probe_version=2)
            for run in data["runs"]:
                run["request_ms"].update(dict.fromkeys(report.IMMUTABLE_PROBES, 0))
                run["display_backend"] = backend
            if runner == "Windows":
                data["uninstall"] = dict(launcher_exit=0, active_observed=0, observed_children=1,
                                         elapsed_ms=17, remaining_count=0, remaining_sample=[])
            return data
        with tempfile.TemporaryDirectory() as folder:
            linux = Path(folder)/"linux.json"
            win = Path(folder)/"win.json"
            linux.write_text(json.dumps(native("Linux-6.8", "xcb", ".deb")))
            win_data = native("Windows-11", "windows", ".exe")
            win.write_text(json.dumps(win_data))
            def collect(paths, sha="a"*64, run="123"):
                return report.collect(paths, sha, run, native_20k=True)
            self.assertTrue(collect([linux, win])["passed"])
            self.assertFalse(collect([linux])["passed"])
            self.assertFalse(collect([linux, linux])["passed"])
            self.assertFalse(collect([linux, win, win])["passed"])
            self.assertFalse(collect([linux, win], run=None)["passed"])
            for version in (1, True, 3):
                downgraded = dict(win_data, read_only_probe_version=version)
                win.write_text(json.dumps(downgraded))
                self.assertFalse(collect([linux, win])["passed"])
            for i, label in enumerate(report.ROUNDS):
                for key in report.IMMUTABLE_PROBES:
                    incomplete = json.loads(json.dumps(win_data))
                    del incomplete["runs"][i]["request_ms"][key]
                    win.write_text(json.dumps(incomplete))
                    result = collect([linux, win])
                    self.assertFalse(result["passed"])
                    self.assertTrue(any(label+".request_ms."+key in r["issues"] for r in result["reports"]))
            win_data["artifact_identity"]["run_id"] = "456"
            win.write_text(json.dumps(win_data))
            self.assertFalse(collect([linux, win])["passed"])

    def test_duplicates_never_overwrite_a_failure(self):
        failed = fixture("Darwin-24", "aarch64")
        failed["passed"] = False
        summary = self.collect(fixture("macOS-15", "arm64"), failed, fixture())
        self.assertFalse(summary["passed"])
        self.assertEqual(len(summary["reports"]), 3)
        by_input = {r["source"]: r for r in summary["reports"]}
        for index in (1, 2):
            self.assertIn("duplicate_report", by_input[index]["issues"])
            self.assertFalse(by_input[index]["passed"])
        self.assertTrue(by_input[3]["passed"])
        self.assertFalse(self.collect(fixture(), fixture())["passed"])

    def test_unsampled_values_differ_from_failure_and_zero(self):
        data = fixture()
        del data["repository_unchanged"]
        data["install_uninstall_verified"] = False
        data["runs"][0]["request_ms"]["unstage_partial"] = 0
        del data["runs"][0]["request_ms"]["unstage_full"]
        data["runs"].pop()
        result = self.collect(data)["reports"][0]
        self.assertFalse(result["passed"])
        self.assertIsNone(result["repository_unchanged"])
        self.assertIs(result["install_uninstall_verified"], False)
        self.assertEqual(result["runs"][0]["draft_ms"]["unstage_partial"], 0)
        self.assertIsNone(result["runs"][0]["draft_ms"]["unstage_full"])
        self.assertIsNone(result["runs"][1])

    def test_raw_pages_are_authoritative_even_with_a_cached_summary(self):
        data = fixture()
        first = data["runs"][0]
        cached = report.history_phase_summary(first["history_phase_us"])
        first["history_phase_summary_us"] = cached
        self.assertTrue(self.collect(data)["passed"])
        cached["decode"]["p95"] = True  # Equal to 1 numerically but not a measurement.
        self.assertFalse(self.collect(data)["passed"])
        cached["decode"]["p95"] = 1
        cached["total"]["p95"] = 700
        result = self.collect(data)["reports"][0]
        self.assertFalse(result["passed"])
        self.assertEqual(result["runs"][0]["history_p95_us"]["total"], 71)
        del first["history_phase_us"]
        result = self.collect(data)["reports"][0]
        self.assertFalse(result["passed"])
        self.assertIsNone(result["runs"][0]["history_p95_us"])

    def test_uninstaller_details_cannot_contradict_success(self):
        data = fixture("Windows-11", "AMD64")
        good = dict(launcher_exit=0, active_observed=0, observed_children=1, elapsed_ms=17,
                    remaining_count=0, remaining_sample=[])
        data["uninstall"] = good
        self.assertTrue(self.collect(data)["passed"])
        for key, value in (("launcher_exit", 1), ("active_observed", True), ("remaining_count", 2),
                           ("remaining_sample", ["私有目录"]), ("elapsed_ms", "17")):
            with self.subTest(field=key):
                data["uninstall"] = {**good, key: value}
                result = self.collect(data)["reports"][0]
                self.assertFalse(result["passed"])
                self.assertIs(result["install_uninstall_verified"], False)

    def test_incomplete_or_contradictory_evidence(self):
        for key in ("repository_unchanged", "install_uninstall_verified", "passed", "os", "arch", "commits"):
            with self.subTest(missing=key):
                data = fixture()
                del data[key]
                self.assertFalse(self.collect(data)["passed"])
        for change in (
            lambda d: d.update(passed=1), lambda d: d.update(repository_unchanged=False),
            lambda d: d.update(install_uninstall_verified="true"), lambda d: d.update(commits=True),
            lambda d: d.update(error="私有目录"), lambda d: d.update(cleanup_error="私有目录"),
            lambda d: d["runs"].pop(), lambda d: d["runs"].append(d["runs"][0]),
            lambda d: d.update(runs={}), lambda d: d["runs"].__setitem__(1, None),
            lambda d: d["runs"][1].update(index_commit_count=100_000),
            lambda d: d["runs"][1].update(passed=False), lambda d: d["runs"][0].update(model_rows=4999),
            lambda d: d["runs"][0].update(phase="workspace_restore"),
            lambda d: d.update(uninstall={"remaining_count": 1}),
        ):
            with self.subTest(line=change.__code__.co_firstlineno):
                data = fixture()
                change(data)
                self.assertFalse(self.collect(data)["passed"])

    def test_corrupt_or_missing_metrics(self):
        for change in (
            lambda r: r["history_phase_us"].pop("4800"),
            lambda r: r["history_phase_us"]["0"].update(git_query=True),
            lambda r: r["history_phase_us"]["400"].update(total=1),
            lambda r: r.update(history_phase_summary_us={"total": {"p95": 8}}),
            lambda r: r.update(event_loop_gap_max_ms=80),
            lambda r: r["event_loop_gap_by_phase"]["startup"].update(samples=False),
            lambda r: r.update(event_loop_tail_ms=-1),
            lambda r: r["request_ms"].pop("unstage_partial"),
            lambda r: r["request_ms"].pop("page_2400"),
            lambda r: r["request_ms"].update(unstage_full="12"),
            lambda r: r["request_ms"].update(unstage_preview=True),
            lambda r: r["request_ms"].update(workspace_inspect=-1),
            lambda r: r.update(peak_sampled_tree_mib=-1),
            lambda r: r.update(peak_sampled_tree_mib=True),
            lambda r: r.update(peak_sampled_tree_mib=1024.01),
            lambda r: r.update(peak_sampled_tree_mib=float("inf")),
            lambda r: r.update(peak_sampled_ui_core_mib=900),
            lambda r: r.update(elapsed_wall_ms="2400"),
        ):
            with self.subTest(line=change.__code__.co_firstlineno):
                data = fixture()
                change(data["runs"][1])
                self.assertFalse(self.collect(data)["passed"])

    def test_invalid_documents_do_not_hide_other_inputs(self):
        invalid = [b"\x90\xff", b'{"log":', b"[]", b'{"passed":true,"passed":false}', b"null",
                   b"NaN", b"[" * 1500 + b"]" * 1500]
        result = self.collect(*invalid, fixture())
        self.assertFalse(result["passed"])
        self.assertEqual(sum(r["passed"] for r in result["reports"]), 1)

    def test_cli_utf8_redaction_and_missing_values(self):
        data = fixture()
        data["runs"][1]["request_ms"].pop("unstage_partial")
        data["runs"][0]["reason"] = "逐步读取失败 /private/secret"
        data["package"] = "敏感路径/secret"
        data["error"] = "secret\n原始日志"
        data["runs"][1]["event_loop_gap_by_phase"]["secret"] = {"max_ms": 99, "samples": 1}
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "secret-中文.json"
            original = json.dumps(data, ensure_ascii=False).encode("utf-8-sig")
            path.write_bytes(original)
            result = subprocess.run([sys.executable, str(Path(report.__file__).resolve()), str(path),
                                     str(path.with_name("secret-missing.json"))],
                                    cwd=folder, capture_output=True, encoding="utf-8", timeout=10)
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertEqual(path.read_bytes(), original)
            for needle in ("secret", "原始日志", folder, "Traceback"):
                self.assertNotIn(needle, result.stdout + result.stderr)
            for needle in ("Linux", "P95", "µs", "ms", "MiB", "缺失", "首次", "重复"):
                self.assertIn(needle, result.stdout)

    def test_invalid_arguments_do_not_echo_paths(self):
        error = io.StringIO()
        with contextlib.redirect_stderr(error), self.assertRaises(SystemExit) as exit_info:
            report.main(["report.json", "--private-path"])
        self.assertEqual(exit_info.exception.code, 2)
        self.assertNotIn("private-path", error.getvalue())


if __name__ == "__main__":
    unittest.main()
