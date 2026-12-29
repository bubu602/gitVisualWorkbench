"""Summarize local GitDock installed-preview reports without running an installer.

    python3 tools/acceptance_report.py first/report.json second/report.json
    python3 tools/acceptance_report.py --json report.json

Each input is a package_smoke.py report containing the first and repeat runs.
Source numbers refer to argument order. Repeated platform/architecture/size
combinations are listed separately and marked ambiguous. Exit 0 requires
complete, consistent evidence for all inputs. No UI latency target is inferred.
"""

import argparse
import importlib.util
import json
import math
import re
import sys
from collections import Counter
from pathlib import Path


def _load_checks():
    # Import only the repository's harness, never code relative to an input
    # file. Its installer and psutil imports are confined to the live test.
    path = Path(__file__).resolve().parents[1] / "tests" / "package_smoke.py"
    spec = importlib.util.spec_from_file_location("gitdock_package_smoke", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.history_phase_summary, module.validate_heartbeat, module.IMMUTABLE_PROBES_V1, module.IMMUTABLE_PROBES


history_phase_summary, validate_heartbeat, IMMUTABLE_PROBES_V1, IMMUTABLE_PROBES = _load_checks()
SYSTEMS = {"windows": "Windows", "linux": "Linux", "macos": "macOS", "darwin": "macOS"}
ARCHES = {"amd64": "x86_64", "x86_64": "x86_64", "x64": "x86_64", "arm64": "arm64", "aarch64": "arm64"}
ROUNDS = ("first", "repeat")
DRAFT = ("unstage_preview", "unstage_partial", "unstage_full")
WORKSPACE = ("staged_preview_first", "staged_preview_second", "staged_workspace_entry",
             "staged_workspace_stale", "workspace_tracked", "workspace_inspect", "workspace_restore")
PAGES = ("first_page", *(f"page_{i}" for i in range(200, 5000, 200)))
MAX_BYTES = 4 * 1024 * 1024


def _unique(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate key")
        result[key] = value
    return result


def _finite(value):
    number = float(value)
    if not math.isfinite(number):
        raise ValueError("non-finite number")
    return number


def read_report(path):
    """Do not pass file names, diagnostics or arbitrary JSON strings to the renderer."""
    if str(path).startswith(("//", "\\\\")) or not path.is_file():
        raise OSError("local file required")
    with path.open("rb") as stream:
        raw = stream.read(MAX_BYTES + 1)
    if len(raw) > MAX_BYTES:
        raise ValueError("report too large")
    data = json.loads(raw.decode("utf-8-sig"), object_pairs_hook=_unique,
                      parse_float=_finite, parse_constant=_finite)
    if not isinstance(data, dict):
        raise ValueError("report object required")
    return data


def _integer(value):
    return type(value) is int and value >= 0


def _millis(value):
    return type(value) in (int, float) and 0 <= value <= 120_000 and int(value) == value


def _consistent_summary(saved, computed):
    # True == 1 in Python. Equality alone would accept malformed evidence.
    return saved == computed and all(
        type(value) in (int, float) for row in saved.values() for value in row.values()
    )


def summarize_run(run, label, count, issues, probe_keys):
    if not isinstance(run, dict):
        issues.append(label + ".missing_run")
        return None

    def check(condition, field):
        if not condition:
            issues.append(f"{label}.{field}")
        return condition

    check(run.get("passed") is True and "error" not in run, "passed")
    check(run.get("phase") == "staged_workspace_stale", "phase")
    checked = run.get("index_commit_count")
    check(_integer(checked) and checked == count, "index_commit_count")
    check(_integer(run.get("model_rows")) and run["model_rows"] == 5000, "model_rows")

    p95 = None
    try:
        computed = history_phase_summary(run.get("history_phase_us"))
    except RuntimeError:
        issues.append(label + ".history_phase_us")
    else:
        p95 = {phase: row["p95"] for phase, row in computed.items()}
        if "history_phase_summary_us" in run:
            check(_consistent_summary(run["history_phase_summary_us"], computed), "history_phase_summary_us")

    maximum = phases = None
    try:
        validate_heartbeat(run)
    except RuntimeError:
        issues.append(label + ".heartbeat")
    else:
        maximum = run["event_loop_gap_max_ms"]
        phases = sorted(phase for phase, bucket in run["event_loop_gap_by_phase"].items()
                        if bucket["max_ms"] == maximum)

    requests = run.get("request_ms")
    if not isinstance(requests, dict):
        requests = {}
    check(all(_millis(v) for v in requests.values()), "request_ms")
    draft = {}
    for key in DRAFT + WORKSPACE:
        value = requests.get(key)
        valid = check(_millis(value), "request_ms." + key)
        if key in DRAFT:
            draft[key] = value if valid else None
    # Older reports did not exercise these probes. Keep that distinct from a
    # complete run and from malformed partial evidence. Current package_smoke
    # separately requires every probe on each installed run.
    probes = None
    if any(key in requests for key in IMMUTABLE_PROBES):
        probes = {}
        for key in probe_keys:
            value = requests.get(key)
            probes[key] = value if check(_millis(value), "request_ms." + key) else None
    # These are end-to-end requests in ms. Keep them separate from the nine
    # core phases measured in µs, even on hosts where the values look similar.
    request_p95 = None
    if check(all(_millis(requests.get(key)) for key in PAGES), "page_requests"):
        values = sorted(requests[key] for key in PAGES)
        request_p95 = values[(95 * len(values) + 99) // 100 - 1]

    wall = run.get("elapsed_wall_ms")
    if not check(_integer(wall), "elapsed_wall_ms"):
        wall = None
    for key in ("elapsed_ms", "model_append_scroll_max_ms", "index_cache_bytes", "index_id"):
        if key in run:
            check(_integer(run[key]), key)
    check(_integer(run.get("sample_interval_ms")) and run["sample_interval_ms"] > 0, "sample_interval_ms")
    peak = run.get("peak_sampled_tree_mib")
    if not check(type(peak) in (int, float) and 0 <= peak <= 1024, "peak_sampled_tree_mib"):
        peak = None
    for key in ("peak_sampled_ui_core_mib", "peak_sampled_other_children_mib"):
        value = run.get(key)
        check(type(value) in (int, float) and 0 <= value <= 1024 and (peak is None or value <= peak), key)
    return {
        "round": label, "elapsed_wall_ms": wall, "history_p95_us": p95,
        "page_request_p95_ms": request_p95, "heartbeat_max_ms": maximum,
        "heartbeat_phases": phases, "draft_ms": draft, "immutable_probe_ms": probes, "peak_sampled_tree_mib": peak,
    }


def _evidence(data, key):
    # Absent or malformed evidence is unknown, distinct from an explicit failure.
    value = data.get(key)
    return value if type(value) is bool else None


def _uninstalled(cleanup):
    # NSIS additionally reports the launcher and any remaining product files.
    # Never copy sample names or process data into the output.
    return (isinstance(cleanup, dict)
            and all(_integer(cleanup.get(k)) and cleanup[k] == 0
                    for k in ("launcher_exit", "active_observed", "remaining_count"))
            and _integer(cleanup.get("observed_children"))
            and _integer(cleanup.get("elapsed_ms"))
            and cleanup.get("remaining_sample") == [])


def _hex(value, sizes):
    return isinstance(value, str) and len(value) in sizes and re.fullmatch(r"[0-9a-f]+", value) is not None


def validate_provenance(data, system, issues, expected_sha=None, expected_run=None):
    # Legacy reports remain readable unless strict candidate matching is requested.
    if "artifact_identity" not in data and "native_evidence" not in data and expected_sha is None and expected_run is None:
        return None
    identity = data.get("artifact_identity")
    native = data.get("native_evidence")
    expected_runner = {"Linux":"Linux", "Windows":"Windows", "macOS":"macOS"}.get(system)
    suffix = {"Linux":".deb", "Windows":".exe", "macOS":".dmg"}.get(system)
    valid = isinstance(identity, dict) and (
        set(identity) == {"version", "candidate_sha", "run_id", "runner", "package", "package_sha256", "harness_sha256"} and
        type(identity["version"]) is int and identity["version"] == 1 and
        _hex(identity["candidate_sha"], (40, 64)) and _hex(identity["package_sha256"], (64,)) and
        _hex(identity["harness_sha256"], (64,)) and
        isinstance(identity["run_id"], str) and re.fullmatch(r"[1-9][0-9]*", identity["run_id"]) is not None and
        expected_runner is not None and identity["runner"] == expected_runner and
        isinstance(identity["package"], str) and suffix is not None and identity["package"].endswith(suffix) and
        re.fullmatch(r"[A-Za-z0-9_.-]{1,200}", identity["package"]) is not None and
        identity["package"] == data.get("package") and identity["package_sha256"] == data.get("package_sha256") and
        (expected_sha is None or identity["candidate_sha"] == expected_sha) and
        (expected_run is None or identity["run_id"] == expected_run))
    if not valid:
        issues.append("artifact_identity")
    expected_display = {"Linux":"xcb", "Windows":"windows", "macOS":"cocoa"}.get(system)
    if not (isinstance(native, dict) and set(native) == {"installed", "uninstalled", "display_backend", "repository_snapshot_rounds"}
            and native["installed"] is True and native["uninstalled"] is True and
            expected_display is not None and native["display_backend"] == expected_display and
            type(native["repository_snapshot_rounds"]) is int and native["repository_snapshot_rounds"] == 4):
        issues.append("native_evidence")
    if isinstance(data.get("runs"), list):
        for label, run in zip(ROUNDS, data["runs"]):
            if not isinstance(run, dict) or run.get("display_backend") != expected_display:
                issues.append(label + ".display_backend")
    if system == "Windows" and not _uninstalled(data.get("uninstall")):
        if "uninstall" not in issues:
            issues.append("uninstall")
    if type(data.get("read_only_probe_version")) is not int or data["read_only_probe_version"] not in (1, 2):
        issues.append("read_only_probe_version")
    return ({key:identity[key] for key in ("candidate_sha", "run_id", "package_sha256", "harness_sha256")}
            if valid else None)


def summarize(data, source, expected_sha=None, expected_run=None, strict_v2=False):
    issues = []
    system, arch, count = data.get("os"), data.get("arch"), data.get("commits")
    system = SYSTEMS.get(system.partition("-")[0].lower()) if isinstance(system, str) else None
    arch = ARCHES.get(arch.lower()) if isinstance(arch, str) else None
    if not system:
        issues.append("os")
    if not arch:
        issues.append("arch")
    if not _integer(count) or count <= 5000:
        issues.append("commits")
        count = None
    for key in ("passed", "repository_unchanged", "install_uninstall_verified"):
        if data.get(key) is not True:
            issues.append(key)
    for key in ("error", "cleanup_error"):
        if key in data:
            issues.append(key)
    verified = _evidence(data, "install_uninstall_verified")
    if "uninstall" in data and not _uninstalled(data["uninstall"]):
        issues.append("uninstall")
        verified = False
    if "cleanup_error" in data:
        verified = False
    runs = data.get("runs")
    if not isinstance(runs, list):
        runs = []
    if len(runs) != 2:
        issues.append("runs")
    version = data.get("read_only_probe_version")
    probe_keys = IMMUTABLE_PROBES if strict_v2 or version == 2 else IMMUTABLE_PROBES_V1
    samples = [summarize_run(runs[i] if i < len(runs) else None, label, count, issues, probe_keys)
               for i, label in enumerate(ROUNDS)]
    versioned = "read_only_probe_version" in data
    if strict_v2 and (type(version) is not int or version != 2):
        issues.append("native_20k_probe_version")
    if versioned and (type(data["read_only_probe_version"]) is not int or data["read_only_probe_version"] not in (1, 2)):
        issues.append("read_only_probe_version")
    if versioned or any(run and run["immutable_probe_ms"] is not None for run in samples):
        for label, run in zip(ROUNDS, samples):
            if run is not None and run["immutable_probe_ms"] is None:
                issues.append(label + ".immutable_probe_ms")
    provenance = validate_provenance(data, system, issues, expected_sha, expected_run)
    if "native_evidence" in issues or "uninstall" in issues:
        verified = False
    return {
        "artifact_identity": provenance,
        "source": source, "platform": system, "arch": arch, "commits": count,
        "repository_unchanged": _evidence(data, "repository_unchanged"),
        "install_uninstall_verified": verified,
        "runs": samples, "issues": issues,
    }


def collect(paths, expected_sha=None, expected_run=None, native_20k=False):
    reports = []
    groups = []
    for number, path in enumerate(paths, 1):
        try:
            data = read_report(path)
        except (OSError, ValueError, RecursionError, OverflowError):
            row = {"source": number, "platform": None, "arch": None, "commits": None,
                   "repository_unchanged": None, "install_uninstall_verified": None,
                   "runs": [], "issues": ["unreadable_report"]}
        else:
            row = summarize(data, number, expected_sha, expected_run, native_20k)
        reports.append(row)
        groups.append((row["platform"], row["arch"], row["commits"]))
    counts = Counter(groups)
    for key, row in zip(groups, reports):
        if all(key) and counts[key] > 1:
            row["issues"].append("duplicate_report")
        row["passed"] = not row["issues"]
    reports.sort(key=lambda r: (r["platform"] is None, r["platform"], r["arch"] or "",
                                r["commits"] or 0, r["source"]))
    matrix_issues = []
    if native_20k:
        expected = Counter({("Linux", "x86_64", 20000): 1, ("Windows", "x86_64", 20000): 1})
        if counts != expected:
            matrix_issues.append("native_20k_matrix")
        if not expected_sha or not expected_run:
            matrix_issues.append("candidate_and_run_required")
    return {"passed": bool(reports) and not matrix_issues and all(row["passed"] for row in reports),
            "matrix_issues": matrix_issues, "reports": reports}


def display(result):
    def value(number):
        return "缺失" if number is None else str(number)

    if result["matrix_issues"]:
        print("矩阵需核对  " + ", ".join(result["matrix_issues"]))
    for item in result["reports"]:
        state = "通过" if item["passed"] else "未通过"
        print(f'#{item["source"]}  {value(item["platform"])} / {value(item["arch"])}  '
              f'{value(item["commits"])} 条提交  {state}')
        repository = {True: "未变", False: "未通过", None: "缺失"}[item["repository_unchanged"]]
        removal = {True: "通过", False: "未通过", None: "缺失"}[item["install_uninstall_verified"]]
        print(f"  仓库完整性 {repository}    安装与卸载 {removal}")
        for label, run in zip(("首次", "重复"), item["runs"]):
            if run is None:
                print(f"  {label}  缺失")
                continue
            phases = ", ".join(run["heartbeat_phases"] or []) or "缺失"
            print(f'  {label}  总耗时 {value(run["elapsed_wall_ms"])} ms    '
                  f'进程树抽样峰值 {value(run["peak_sampled_tree_mib"])} MiB')
            print(f'    分页请求 P95 {value(run["page_request_p95_ms"])} ms    '
                  f'最大心跳间隔 {value(run["heartbeat_max_ms"])} ms  ({phases})')
            timing = run["history_p95_us"] or {}
            print("    核心分页 P95 (µs)  " + ("  ".join(f"{k}={v}" for k, v in timing.items()) or "缺失"))
            print("    取消暂存草稿 (ms)  " + "  ".join(
                f"{name}={value(run['draft_ms'][key])}"
                for name, key in zip(("预览", "部分核对", "整块核对"), DRAFT)))
            probes = run["immutable_probe_ms"]
            coverage = "未记录" if probes is None else f"{sum(v is not None for v in probes.values())}/{len(probes)}"
            print(f"    固定提交和本地元数据核验  {coverage}")
        if item["issues"]:
            print("  需核对  " + ", ".join(item["issues"]))


class _Arguments(argparse.ArgumentParser):
    def error(self, message):
        # argparse's default diagnostic can echo file names or other input.
        self.print_usage(sys.stderr)
        self.exit(2, "请提供本地 JSON 文件。文件名以减号开头时请先加 --。\n")


def main(argv=None):
    parser = _Arguments(prog="acceptance_report.py", description=__doc__,
                        formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("reports", type=Path, nargs="+", help="本地安装验收 report.json 文件")
    parser.add_argument("--json", action="store_true", help="输出脱敏 JSON，缺失指标使用 null")
    parser.add_argument("--expected-sha", help="要求每份报告绑定指定完整候选 SHA")
    parser.add_argument("--expected-run", help="要求每份报告绑定指定 Actions run ID")
    parser.add_argument("--native-20k", action="store_true", help="要求恰好 Linux / Windows x86_64 各一份 20k 报告")
    args = parser.parse_args(argv)
    if args.native_20k and (not args.expected_sha or not args.expected_run):
        parser.error("native matrix requires candidate SHA and Actions run ID")
    if args.expected_sha is not None and not _hex(args.expected_sha, (40, 64)):
        parser.error("invalid SHA")
    if args.expected_run is not None and re.fullmatch(r"[1-9][0-9]*", args.expected_run) is None:
        parser.error("invalid run ID")
    result = collect(args.reports, args.expected_sha, args.expected_run, args.native_20k)
    if args.json:
        print(json.dumps(result, ensure_ascii=False, allow_nan=False, indent=2))
    else:
        display(result)
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.exit(main())
