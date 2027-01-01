"""Exact pinned credential settings / GD196 selected return behavior; no visual/installed/formal credit."""
import argparse
import json
import os
from pathlib import Path
import re
import sys

import source_visual_manifest as visual
import v3_release_gate as gate
from pinned_qt_upload_gate import regular_read, digest, HEX, qt_log_text
from pinned_qt_w62_w65_gate import binary_digest

LANE = "pinned-qt-credential-settings"
CASES = ("credentialSelectedDraftCancelAndAlternateHelperActual", "componentCacheReturnActualSelectedSettingsAndAudit")
FORMATS = ("sha1", "sha256")
ROWS = tuple(f"{case}:{fmt}" for case in CASES for fmt in FORMATS)
CATALOG = "repositoryStructureCatalogActualAppendAndLateScope"
RAW_NAMES = {name for case in CASES for fmt in FORMATS
             for name in (f"qt-{case}-{fmt}.log", f"qt-{case}-{fmt}.log.functions")} | {"row-exits.tsv"}
SOURCE_PATHS = ("desktop/tests/WorkspaceFlowTest.cpp",
                "desktop/src/ConnectionSecurity.cpp",
                "desktop/src/MainWindow.cpp",
                "desktop/src/MainWindow.h",
                "core/src/git/connection_security.rs",
                "core/src/git/internal_components.rs",
                "core/tests/protocol/connection_security.rs",
                "protocol/gitdock.proto")
# Exact Qt 6.8.3 native terminal kinds, with defensive malformed aliases.
TERMINAL = re.compile(r"^[ \t]*((?:PASS!?|FAIL!?|SKIP!?|QFATAL!?|XFAIL!?|XPASS!?|BPASS!?|BFAIL!?|BXFAIL!?|BXPASS!?|BSKIP!?)[ \t]*:[^\n]*|Totals:[^\n]*)$", re.MULTILINE)


def validate_row(raw, case, fmt):
    gate.require(case in CASES and fmt in FORMATS and b"\0" not in raw and raw.endswith(b"\n"),
                 "invalid credential settings row identity or bytes")
    text = qt_log_text(raw)
    # Use the entire match rather than the capture group: leading whitespace
    # on a terminal-looking line must not disguise a malformed success.
    terminals = [match.group(0) for match in TERMINAL.finditer(text)]
    gate.require(len(terminals) == 4, "credential settings exact lifecycle count differs")
    expected = ("WorkspaceFlowTest::initTestCase()", f"WorkspaceFlowTest::{case}({fmt})",
                "WorkspaceFlowTest::cleanupTestCase()")
    for line, want in zip(terminals[:3], expected):
        gate.require(re.fullmatch(r"PASS[ \t]*:[ \t]*" + re.escape(want), line) is not None,
                     "credential settings exact PASS or row order differs")
    total = re.fullmatch(r"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, ([0-9]+)ms", terminals[3])
    gate.require(total is not None and len(total.group(1)) <= 6 and int(total.group(1)) <= 160000,
                 "credential settings exact terminal or time differs")
    return int(total.group(1))


def validate_discovery(raw):
    gate.require(b"\0" not in raw and raw.endswith(b"\n"), "invalid credential settings discovery bytes")
    names = qt_log_text(raw).split("\n")[:-1]
    gate.require(bool(names) and len(names) == len(set(names)) and
                 all(names.count(case) == 1 for case in (*CASES, CATALOG)) and
                 all(re.fullmatch(r"[A-Za-z][A-Za-z0-9_]*", name) for name in names),
                 "required credential or existing catalog slot absent, duplicate or malformed")
    return names


def validate_exits(raw):
    # This is the real shell-observed wrapper exit, not a value derived from a
    # PASS marker. No missing, reordered, duplicate or nonzero row can bind.
    expected = "".join(f"{row}\t0\n" for row in ROWS).encode("ascii")
    gate.require(raw == expected, "actual wrapper exit ledger differs")


def evidence(out, candidate, platform, run_id, attempt, source_core, source_qt, git_exe, work,
             checkout, expected_pins, expected_source_pins, with_manifest):
    gate.require(out.is_absolute() and out.resolve(strict=True) == out and out.is_dir() and
                 out.name == LANE and out.parent.name == "acceptance", "unexpected credential settings evidence directory")
    gate.require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", candidate) and platform == "ubuntu-24.04" and
                 re.fullmatch(r"[1-9][0-9]{0,19}", run_id) and re.fullmatch(r"[1-9][0-9]{0,5}", attempt),
                 "invalid credential settings event identity")
    gate.require({p.name for p in out.iterdir()} == RAW_NAMES | ({"manifest.json"} if with_manifest else set()),
                 "unexpected credential settings raw member")
    gate.require(work.is_absolute() and work.resolve(strict=True) == work and work.is_dir() and
                 checkout.is_absolute() and checkout.resolve(strict=True) == checkout and checkout.is_dir(),
                 "unsafe credential settings runtime/checkout directory")
    gate.require(len(expected_pins) == 3 and len(expected_source_pins) == len(SOURCE_PATHS), "missing pin")
    pins = {}
    for field, path, copy, expected in (
            ("core_sha256", source_core, work / "gitdock-core", expected_pins[0]),
            ("workspace_flow_test_sha256", source_qt, work / "workspace_flow_test", expected_pins[1]),
            ("fixture_git_sha256", git_exe, None, expected_pins[2])):
        gate.require(HEX.fullmatch(expected) is not None and binary_digest(path) == expected and
                     (copy is None or binary_digest(copy) == expected), "credential settings pinned binary digest differs")
        pins[field] = expected
    source = {}
    for rel, want in zip(SOURCE_PATHS, expected_source_pins):
        path = checkout / rel
        gate.require(path.resolve(strict=True) == path and HEX.fullmatch(want) is not None and
                     binary_digest(path) == want, "exact credential settings source digest differs")
        source[rel] = want
    exits = regular_read(out / "row-exits.tsv", 8192)
    validate_exits(exits)
    rows = []
    first = None
    for case in CASES:
        for fmt in FORMATS:
            basename = f"qt-{case}-{fmt}.log"
            log = regular_read(out / basename, 32 * 1024 * 1024)
            discovery = regular_read(out / (basename + ".functions"), 64 * 1024)
            names = validate_discovery(discovery)
            gate.require(first is None or first == discovery, "actual discovery changed between credential settings rows")
            first = discovery
            rows.append(dict(row=f"{case}:{fmt}", exit_code=0, elapsed_ms=validate_row(log, case, fmt),
                             log=basename, log_sha256=digest(log), discovery=basename + ".functions",
                             discovery_sha256=digest(discovery), discovered_functions=len(names)))
    return dict(schema="gitdock-source-only-pinned-qt-credential-settings-v1", candidate=candidate,
                platform=platform, run_id=run_id, run_attempt=attempt, source_only=True,
                installed_acceptance=False, production_package=False, visual_credit=False, formal_credit=False,
                acceptance_scope="credential_direct_draft_cancel_alternate_and_gd196_exact_return_behavior_only",
                test_status="passed", exit_code=0, rows=rows, row_exits_sha256=digest(exits),
                source_sha256=source, **pins)


def bind(out, **context):
    actual = evidence(out, with_manifest=False, **context)
    path = out / "manifest.json"
    with path.open("x", encoding="utf-8") as f:
        json.dump(actual, f, indent=2)
    saved = json.loads(regular_read(path, 32768), object_pairs_hook=visual.unique_object)
    gate.require(saved == actual == evidence(out, with_manifest=True, **context),
                 "credential settings manifest or raw evidence changed during binding")
    return saved


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("directory", "source-core", "source-qt", "git-exe", "work", "checkout"):
        p.add_argument("--" + name, type=Path, required=True)
    for name in ("candidate", "platform", "run-id", "attempt", "core-pin", "qt-pin", "git-pin"):
        p.add_argument("--" + name, required=True)
    p.add_argument("--source-pin", action="append", required=True)
    a = p.parse_args()
    try:
        bind(a.directory, candidate=a.candidate, platform=a.platform, run_id=a.run_id, attempt=a.attempt,
             source_core=a.source_core, source_qt=a.source_qt, git_exe=a.git_exe, work=a.work,
             checkout=a.checkout, expected_pins=(a.core_pin, a.qt_pin, a.git_pin),
             expected_source_pins=tuple(a.source_pin))
        if os.environ.get("GITHUB_OUTPUT"):
            with Path(os.environ["GITHUB_OUTPUT"]).open("a", encoding="utf-8") as f:
                f.write("diagnostics_bound=true\n")
        print("Pinned credential settings behavior-only rows and exact raw evidence bound; no visual or formal credit.")
        return 0
    except (OSError, ValueError, KeyError, TypeError):
        print("Pinned credential settings diagnostic binding refused.")
        return 1


if __name__ == "__main__":
    sys.exit(main())
