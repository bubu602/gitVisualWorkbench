"""Synthetic strict gate/parser inputs only; never native product evidence."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import pinned_qt_credential_settings_gate as u
import v3_release_gate as gate

MARKERS = ("XFAIL", "XPASS", "BPASS", "BFAIL", "BXFAIL", "BXPASS", "BFAIL!", "BSKIP", "BSKIP!")


def log(case, fmt, elapsed=42):
    return (f"PASS   : WorkspaceFlowTest::initTestCase()\n"
            f"PASS   : WorkspaceFlowTest::{case}({fmt})\n"
            f"PASS   : WorkspaceFlowTest::cleanupTestCase()\n"
            f"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, {elapsed}ms\n").encode()


def listing(names):
    return ("\n".join(names) + "\n").encode()


def exits():
    return "".join(f"{row}\t0\n" for row in u.ROWS).encode()


class CredentialSettingsGate(unittest.TestCase):
    def test_exact_rows_and_no_visual_double_credit(self):
        self.assertEqual(len(u.ROWS), 4)
        self.assertEqual(len(set(u.ROWS)), 4)
        from pinned_qt_gd013_catalog_gate import ROWS as old_catalog
        from pinned_qt_gd013_gate import ROWS as old_structure
        from pinned_qt_gd095_prefix_gate import ROWS as old_prefix
        self.assertFalse(set(u.ROWS) & (set(old_catalog) | set(old_structure) | set(old_prefix)))
        for case in u.CASES:
            for fmt in u.FORMATS:
                self.assertEqual(u.validate_row(log(case, fmt), case, fmt), 42)
                self.assertEqual(u.validate_row(log(case, fmt).replace(b"\n", b"\r\n"), case, fmt), 42)
                self.assertEqual(u.validate_row(log(case, fmt).replace(b"\n", b"\r\n", 1), case, fmt), 42)
                self.assertEqual(u.validate_row(log(case, fmt, 160000), case, fmt), 160000)

    def test_all_nine_extra_marker_forms_never_bind(self):
        for case in u.CASES:
            for fmt in u.FORMATS:
                lines = log(case, fmt).splitlines(keepends=True)
                for marker in MARKERS:
                    for target in (f"WorkspaceFlowTest::{case}({fmt})", "Foreign::unrelated()"):
                        for pos in range(5):
                            raw = b"".join(lines[:pos]) + f"{marker} : {target}\n".encode() + b"".join(lines[pos:])
                            with self.subTest(case=case, fmt=fmt, marker=marker, target=target, pos=pos):
                                with self.assertRaises(gate.GateError):
                                    u.validate_row(raw, case, fmt)

    def test_incomplete_foreign_wrong_order_skip_failure_and_budget(self):
        case, fmt = u.CASES[0], "sha1"
        raw = log(case, fmt); a, b, c, d = raw.splitlines(keepends=True)
        for invalid in (a+c+d, a+b+b+c+d, b+a+c+d, a+c+b+d, a+b+d+c,
                        a+b+c+d+d, raw.replace(b"(sha1)", b"(sha256)"), log(u.CASES[1], fmt),
                        raw.replace(b"3 passed", b"0 passed"), raw.replace(b"0 skipped", b"1 skipped"),
                        raw+b"SKIP : foreign\n", raw+b"FAIL! : foreign\n", raw+b"QFATAL : foreign\n",
                        raw+b"PASS : foreign\n", raw+b"  BFAIL! : foreign\n", raw+b"\0",
                        raw.replace(b"\n", b"\r", 1), raw+b"\xff", raw[:-1],
                        log(case, fmt, 160001), log(case, fmt, 999999999999999999)):
            with self.subTest(invalid=invalid[:70]):
                with self.assertRaises((gate.GateError, UnicodeError)):
                    u.validate_row(invalid, case, fmt)

    def test_actual_discovery_and_exit_ledger_fail_closed(self):
        names = ["other", u.CATALOG, *u.CASES, "last"]
        raw = listing(names)
        self.assertEqual(u.validate_discovery(raw), names)
        self.assertEqual(u.validate_discovery(raw.replace(b"\n", b"\r\n")), names)
        for missing in (u.CATALOG, *u.CASES):
            with self.assertRaises(gate.GateError): u.validate_discovery(listing([n for n in names if n != missing]))
            with self.assertRaises(gate.GateError): u.validate_discovery(raw + missing.encode() + b"\n")
        for invalid in (raw+b"last\n", raw+b"bad-name\n", raw+b"\n", raw[:-1], raw+b"\0", raw.replace(b"\n", b"\x0b", 1)):
            with self.assertRaises(gate.GateError): u.validate_discovery(invalid)
        u.validate_exits(exits())
        rows = exits().splitlines(keepends=True)
        for invalid in (b"".join(rows[:-1]), b"".join(rows[::-1]), exits()+rows[0], exits().replace(b"\t0\n", b"\t1\n", 1), exits().replace(b"\t0\n", b"\t\n", 1)):
            with self.assertRaises(gate.GateError): u.validate_exits(invalid)

    def test_exact_manifest_raw_source_and_binary_pins(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve(); out = root / "acceptance" / u.LANE; out.mkdir(parents=True)
            work = root / "work"; work.mkdir(); checkout = root / "checkout"; checkout.mkdir()
            paths = [root / "core", root / "qt", root / "git"]
            for path, copy in zip(paths, (work / "gitdock-core", work / "workspace_flow_test", None)):
                path.write_bytes(path.name.encode())
                if copy is not None: copy.write_bytes(path.read_bytes())
            pins = tuple(u.binary_digest(p) for p in paths)
            source_files = [checkout / rel for rel in u.SOURCE_PATHS]
            for path in source_files:
                path.parent.mkdir(parents=True, exist_ok=True); path.write_bytes(path.name.encode())
            source_pins = tuple(u.binary_digest(p) for p in source_files)
            discovery = listing(["other", u.CATALOG, *u.CASES])
            for case in u.CASES:
                for fmt in u.FORMATS:
                    name = f"qt-{case}-{fmt}.log"
                    (out / name).write_bytes(log(case, fmt)); (out / (name+".functions")).write_bytes(discovery)
            (out / "row-exits.tsv").write_bytes(exits())
            ctx = dict(candidate="a"*64, platform="ubuntu-24.04", run_id="123", attempt="1", source_core=paths[0], source_qt=paths[1], git_exe=paths[2], work=work, checkout=checkout, expected_pins=pins, expected_source_pins=source_pins)
            actual = u.bind(out, **ctx)
            self.assertEqual(tuple(row["row"] for row in actual["rows"]), u.ROWS)
            self.assertEqual(len(list(out.iterdir())), 10)
            self.assertTrue(actual["source_only"])
            self.assertFalse(actual["visual_credit"] or actual["installed_acceptance"] or actual["production_package"] or actual["formal_credit"])
            self.assertEqual(actual, u.evidence(out, with_manifest=True, **ctx))
            for key, value in (("platform", "foreign"), ("candidate", "bad"), ("run_id", "0"), ("attempt", "0"), ("expected_pins", ("b"*64, *pins[1:])), ("expected_source_pins", source_pins[:-1])):
                with self.assertRaises(gate.GateError): u.evidence(out, with_manifest=True, **dict(ctx, **{key:value}))
            for path in (*paths, work/"gitdock-core", work/"workspace_flow_test", *source_files):
                prior = path.read_bytes(); path.write_bytes(prior+b"x")
                with self.assertRaises(gate.GateError): u.evidence(out, with_manifest=True, **ctx)
                path.write_bytes(prior)
            row = out / f"qt-{u.CASES[0]}-sha256.log"
            row.write_bytes(log(u.CASES[0], "sha1"))
            with self.assertRaises(gate.GateError): u.evidence(out, with_manifest=True, **ctx)
            row.write_bytes(log(u.CASES[0], "sha256")); row.unlink()
            with self.assertRaises(gate.GateError): u.evidence(out, with_manifest=True, **ctx)
            row.write_bytes(log(u.CASES[0], "sha256"))
            row = out / (row.name + ".functions"); row.write_bytes(discovery + b"extra\n")
            with self.assertRaises(gate.GateError): u.evidence(out, with_manifest=True, **ctx)
            row.write_bytes(discovery)
            (out / "row-exits.tsv").write_bytes(exits().replace(b"\t0\n", b"\t1\n", 1))
            with self.assertRaises(gate.GateError): u.evidence(out, with_manifest=True, **ctx)
            (out / "row-exits.tsv").write_bytes(exits()); (out / "foreign.png").write_bytes(b"not a capture")
            with self.assertRaises(gate.GateError): u.evidence(out, with_manifest=True, **ctx)


@unittest.skipUnless(sys.platform.startswith("linux") and all(shutil.which(name) for name in ("git", "bash", "timeout", "sha256sum", "install", "readlink")), "synthetic shell fixture tools unavailable")
class ShellBindingSynthetic(unittest.TestCase):
    def test_shell_actual_exit_ledger_is_not_derived_from_pass_text(self):
        # Synthetic shell/parser test only: no product executable is run and
        # no hosted artifact is available. Even valid-looking PASS text with
        # one observed wrapper exit 7 must refuse to bind a manifest.
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve(); checkout = root / "checkout"; checkout.mkdir(); runner = root / "runner"; runner.mkdir()
            fake_tools = root / "synthetic-tools"; fake_tools.mkdir(); home = root / "home"; home.mkdir()
            output = root / "synthetic-github-output"; hooks = root / "empty-hooks"; hooks.mkdir()
            env = {key:value for key,value in os.environ.items() if not key.startswith("GIT_")}
            env.update(HOME=str(home), GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_TERMINAL_PROMPT="0", PYTHONDONTWRITEBYTECODE="1")
            def git(*args):
                return subprocess.check_output([shutil.which("git"), "-c", f"core.hooksPath={hooks}", "-c", "commit.gpgsign=false", *args], cwd=checkout, env=env)
            git("init", "-q", "--object-format=sha256")
            for rel in u.SOURCE_PATHS:
                path = checkout / rel; path.parent.mkdir(parents=True, exist_ok=True); path.write_text("Synthetic source hash input only: " + rel + "\n")
            (checkout / "tools").mkdir(); (checkout / "cmake").mkdir()
            for name in ("pinned_qt_credential_settings.sh", "pinned_qt_credential_settings_gate.py", "pinned_qt_upload_gate.py", "pinned_qt_w62_w65_gate.py", "source_visual_manifest.py", "v3_release_gate.py"):
                shutil.copyfile(ROOT / "tools" / name, checkout / "tools" / name)
            shutil.copyfile(ROOT / "cmake/RunCredentialSettings.cmake", checkout / "cmake/RunCredentialSettings.cmake")
            git("add", "."); git("-c", "user.name=Synthetic", "-c", "user.email=fixture@example.invalid", "commit", "-qm", "synthetic parser input only")
            commit = git("rev-parse", "HEAD").decode().strip()
            core = runner / "gitdock-owned-runtime-target/debug/gitdock-core"; core.parent.mkdir(parents=True); core.write_bytes(b"synthetic core pin only"); core.chmod(0o700)
            qt = checkout / "build/workspace_flow_test"; qt.parent.mkdir(); qt.write_bytes(b"synthetic Qt pin only"); qt.chmod(0o700)
            tool = fake_tools / "cmake"
            tool.write_text("#!" + sys.executable + "\n" +
                "import os,pathlib,sys\nopts=dict(a[2:].split('=',1) for a in sys.argv[1:] if a.startswith('-D'))\n"
                "path=pathlib.Path(opts['TEST_LOG']);case=opts['CREDENTIAL_CASE'];fmt=opts['CREDENTIAL_FORMAT']\n"
                "path.write_text(f'PASS   : WorkspaceFlowTest::initTestCase()\\nPASS   : WorkspaceFlowTest::{case}({fmt})\\nPASS   : WorkspaceFlowTest::cleanupTestCase()\\nTotals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, 42ms\\n')\n"
                "pathlib.Path(str(path)+'.functions').write_text(" + repr(listing(["first",u.CATALOG,*u.CASES]).decode()) + ")\n"
                "sys.exit(7 if os.environ.get('SYNTHETIC_FAIL_ROW')==case+':'+fmt else 0)\n")
            tool.chmod(0o700)
            env.update(PATH=str(fake_tools)+os.pathsep+env["PATH"], EXPECTED_COMMIT=commit, PINNED_QT_FIXTURE_PLATFORM="ubuntu-24.04", GITHUB_RUN_ID="123", GITHUB_RUN_ATTEMPT="1", GITHUB_OUTPUT=str(output), RUNNER_TEMP=str(runner), EXPECTED_BUILD_CORE_PIN=u.binary_digest(core), EXPECTED_BUILD_QT_PIN=u.binary_digest(qt), EXPECTED_BUILD_GIT_PIN=u.binary_digest(Path(shutil.which("git")).resolve()))
            out = checkout / "acceptance" / u.LANE
            def invoke(fail=""):
                return subprocess.run([shutil.which("bash"), "tools/pinned_qt_credential_settings.sh"], cwd=checkout, env=dict(env, SYNTHETIC_FAIL_ROW=fail), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=30)
            positive = invoke(); self.assertEqual(positive.returncode, 0, positive.stdout)
            self.assertEqual((out / "row-exits.tsv").read_bytes(), exits())
            self.assertEqual(output.read_text(), "diagnostics_bound=true\n")
            self.assertEqual(len(list(out.iterdir())), 10)
            shutil.rmtree(out); output.unlink()
            failure = u.ROWS[1]; negative = invoke(failure)
            self.assertNotEqual(negative.returncode, 0, negative.stdout)
            expected = exits().replace(f"{failure}\t0\n".encode(), f"{failure}\t7\n".encode())
            self.assertEqual((out/"row-exits.tsv").read_bytes(), expected)
            self.assertIn(f"actual credential settings row {failure} exit=7".encode(), negative.stdout)
            self.assertFalse((out/"manifest.json").exists() or output.exists())


@unittest.skipUnless(shutil.which("cmake") and os.name == "posix", "actual CMake parser runtime unavailable")
class CMakeGateSynthetic(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(); self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name); self.executable = self.root / "synthetic-parser-input"
        self.calls = self.root / "args.json"; self.discovery = self.root / "discovery.txt"; self.raw = self.root / "synthetic-raw.txt"
        self.executable.write_text("#!/usr/bin/env python3\n"
            "import json,os,pathlib,sys\nargs=sys.argv[1:]\n"
            "if args[0]=='--gitdock-list-tests':\n"
            " pathlib.Path(args[1]).write_bytes(pathlib.Path(os.environ['SYNTHETIC_DISCOVERY']).read_bytes());sys.exit(0)\n"
            "pathlib.Path(os.environ['SYNTHETIC_CALLS']).write_text(json.dumps(args[3:]))\n"
            "mode=os.environ['SYNTHETIC_MODE']\n"
            "if mode=='missing':sys.exit(0)\n"
            "pathlib.Path(args[1].rsplit(',',1)[0]).write_bytes(pathlib.Path(os.environ['SYNTHETIC_RAW']).read_bytes());sys.exit(1 if mode=='failure' else 0)\n")
        self.executable.chmod(0o700)
        self.env = dict(os.environ, SYNTHETIC_DISCOVERY=str(self.discovery), SYNTHETIC_CALLS=str(self.calls), SYNTHETIC_RAW=str(self.raw))

    def wrapper(self, names, raw, script, *options, mode="good"):
        self.discovery.write_bytes(listing(names) if not isinstance(names, bytes) else names)
        self.raw.write_bytes(raw); self.calls.unlink(missing_ok=True)
        result = subprocess.run([shutil.which("cmake"), f"-DTEST_EXECUTABLE={self.executable}", f"-DTEST_LOG={self.root/'test.log'}", *options, "-P", str(ROOT/"cmake"/script)], env=dict(self.env, SYNTHETIC_MODE=mode), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=20)
        return result.returncode, json.loads(self.calls.read_text()) if self.calls.exists() else None, result.stdout

    def test_actual_old_modulo_groups_and_exact_two_required_discovery_slots(self):
        old = [f"oldSlot{i}" for i in range(63)]
        from pinned_qt_gd095_prefix_gate import CASE as prefix_case
        from pinned_qt_gd009_gate import CASE as gd009_case
        from pinned_qt_gd017_gate import CASES as gd017_cases
        names = old[:7]+[u.CASES[0],gd017_cases["workbench"]]+old[7:11]+[u.CATALOG]+old[11:17]+[u.CASES[1],gd009_case]+old[17:41]+[prefix_case,gd017_cases["viewer"]]+old[41:]
        flags = ("-DREQUIRE_PREFIX_DISCOVERY=ON", "-DEXCLUDE_GD009=ON", "-DEXCLUDE_GD017=ON")
        for count in (12,24):
            actual = []
            for i in range(count):
                rc, selected, raw = self.wrapper(names, b"Synthetic ordinary parser input\n", "RunWorkspaceFlow.cmake", f"-DSHARD_COUNT={count}", f"-DSHARD_INDEX={i}", *flags)
                self.assertEqual(rc, 0, raw); self.assertEqual(selected, old[i::count]); actual.extend(selected)
            self.assertCountEqual(actual, old)
        for required in (u.CATALOG, prefix_case, gd009_case, *gd017_cases.values(), *u.CASES):
            for invalid in ([n for n in names if n != required], names+[required]):
                rc, selected, raw = self.wrapper(invalid, b"Synthetic ordinary parser input\n", "RunWorkspaceFlow.cmake", "-DSHARD_COUNT=12", "-DSHARD_INDEX=0", *flags)
                self.assertNotEqual(rc, 0, raw); self.assertIsNone(selected)

    def test_actual_dedicated_case_format_and_strict_lifecycle(self):
        names = ["first", u.CATALOG, *u.CASES, "last"]
        for case in u.CASES:
            for fmt in u.FORMATS:
                rc, selected, raw = self.wrapper(names, log(case, fmt), "RunCredentialSettings.cmake", f"-DCREDENTIAL_CASE={case}", f"-DCREDENTIAL_FORMAT={fmt}")
                self.assertEqual(rc, 0, raw); self.assertEqual(selected, [f"{case}:{fmt}"])
        case, fmt = u.CASES[0], "sha1"; opts = (f"-DCREDENTIAL_CASE={case}", f"-DCREDENTIAL_FORMAT={fmt}")
        # CMake's Windows non-HEX read uses text mode. Exercise exactly the
        # same CRLF and mixed complete terminators as the raw byte parser,
        # including CRLF crossing the 8192-byte binary chunk boundary.
        for discovery, raw_input in ((listing(names).replace(b"\n", b"\r\n"),log(case,fmt).replace(b"\n",b"\r\n")),
                                     (listing(names).replace(b"\n",b"\r\n",1),log(case,fmt).replace(b"\n",b"\r\n",1)),
                                     (listing(names),b"QINFO : "+b"x"*(8191-len(b"QINFO : "))+b"\r\n"+log(case,fmt))):
            rc, selected, raw = self.wrapper(discovery, raw_input, "RunCredentialSettings.cmake", *opts)
            self.assertEqual(rc, 0, raw); self.assertEqual(selected, [f"{case}:{fmt}"])
        for invalid in (listing(names)+b"\0", listing(names).replace(b"\n",b"\r",1), listing(names)[:-1]):
            rc, selected, raw = self.wrapper(invalid, log(case,fmt), "RunCredentialSettings.cmake", *opts)
            self.assertNotEqual(rc, 0, raw); self.assertIsNone(selected)
        for mode in ("missing", "failure"):
            rc, _, raw = self.wrapper(names, log(case, fmt), "RunCredentialSettings.cmake", *opts, mode=mode)
            self.assertNotEqual(rc, 0, raw)
        lines = log(case, fmt).splitlines(keepends=True)
        for marker in MARKERS:
            for pos in range(5):
                for target in (f"WorkspaceFlowTest::{case}({fmt})", "Foreign::unrelated()"):
                    raw_input = b"".join(lines[:pos])+f"{marker} : {target}\n".encode()+b"".join(lines[pos:])
                    rc, _, raw = self.wrapper(names, raw_input, "RunCredentialSettings.cmake", *opts)
                    self.assertNotEqual(rc, 0, raw)
        for raw_input in (log(u.CASES[1], fmt), log(case, "sha256"), log(case, fmt, 160001), log(case, fmt)+b"\0", log(case, fmt)+b"SKIP : foreign\n"):
            rc, _, raw = self.wrapper(names, raw_input, "RunCredentialSettings.cmake", *opts)
            self.assertNotEqual(rc, 0, raw)
        for required in (u.CATALOG, *u.CASES):
            for invalid in ([n for n in names if n != required], names+[required]):
                rc, selected, raw = self.wrapper(invalid, log(case, fmt), "RunCredentialSettings.cmake", *opts)
                self.assertNotEqual(rc, 0, raw); self.assertIsNone(selected)
        for opts in (("-DCREDENTIAL_CASE=other", "-DCREDENTIAL_FORMAT=sha1"), (f"-DCREDENTIAL_CASE={case}", "-DCREDENTIAL_FORMAT=other"), (f"-DCREDENTIAL_CASE={case}", "-DCREDENTIAL_FORMAT=sha1", "-DSHARD_INDEX=0")):
            rc, selected, raw = self.wrapper(names, log(case, fmt), "RunCredentialSettings.cmake", *opts)
            self.assertNotEqual(rc, 0, raw); self.assertIsNone(selected)


if __name__ == "__main__":
    unittest.main()
