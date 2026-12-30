"""Install a CI preview on a fresh runner, exercise the real app and verify repository immutability.

Only generated temp fixtures are used. Never accepts an existing repository path.
Python/psutil are test-harness dependencies, not GitDock runtime dependencies.
"""
import argparse
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

PACKAGE_SUFFIX = {"Windows": ".exe", "Darwin": ".dmg", "Linux": ".deb"}
MIB = 1024 * 1024
IMMUTABLE_PROBES_V1 = ("commit_tree", "commit_search", "commit_context", "commit_blame",
                    "fixture_tag", "root_file_history", "fixture_stash", "worktree_list", "merge_preview")

IMMUTABLE_PROBES = IMMUTABLE_PROBES_V1 + ("exact_refs", "object_metadata", "large_files",
                                         "patch_identity", "local_config", "tag_draft")

def execute(args, *, timeout=120, env=None, cwd=None, capture=False):
    return subprocess.run([str(x) for x in args], check=True, timeout=timeout, env=env, cwd=cwd,
                          stdout=subprocess.PIPE if capture else None, stderr=subprocess.PIPE if capture else None)

def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for b in iter(lambda: f.read(MIB), b""):
            h.update(b)
    return h.hexdigest()

def snapshot(root):
    # Hash all regular files, including refs, object packs, reflogs, index, hooks/config,
    # untracked/dirty files; include directories/symlinks so additions/deletions are detected.
    result = {}
    for p in sorted(root.rglob("*")):
        key = p.relative_to(root).as_posix()
        if p.is_symlink():
            result[key] = "link:" + os.readlink(p)
        elif p.is_file():
            result[key] = "file:" + digest(p)
        elif p.is_dir():
            result[key] = "dir"
    return result

def isolated_env(git, state):
    env = {k: v for k, v in os.environ.items()
           if not k.upper().startswith(("GIT_", "QT_", "QML_", "DYLD_", "LD_", "VCPKG_", "CMAKE_", "CARGO_", "RUST"))}
    if platform.system() == "Windows":
        # CPython on Windows uppercases os.environ keys; Git Bash's casing
        # is not an API contract either.
        system_root = next((v for k,v in env.items() if k.upper()=="SYSTEMROOT"),None)
        if not system_root:
            raise RuntimeError("SYSTEMROOT missing from hosted Windows runner")
        windows = Path(system_root)
        env["PATH"] = os.pathsep.join(map(str, (git.parent, windows / "System32", windows)))
        env["APPDATA"] = str(state / "appdata")
        env["LOCALAPPDATA"] = str(state / "localappdata")
    else:
        env["PATH"] = os.pathsep.join((str(git.parent), "/usr/bin", "/bin"))
    env["XDG_CONFIG_HOME"] = str(state / "config")
    env["XDG_CACHE_HOME"] = str(state / "cache")
    env["GIT_CONFIG_NOSYSTEM"] = "1"
    env["GIT_CONFIG_GLOBAL"] = os.devnull
    env["GIT_OPTIONAL_LOCKS"] = "0"
    env["GIT_TERMINAL_PROMPT"] = "0"
    env["GIT_ALLOW_PROTOCOL"] = ""
    # Confine the app's private temporary indexes to the disposable harness state.
    for key in ("TEMP", "TMP", "TMPDIR"):
        env[key] = str(state / "temp")
    for p in ("config", "cache", "appdata", "localappdata", "temp"):
        (state / p).mkdir(parents=True, exist_ok=True)
    return env

def make_fixture(root, git, count, env):
    if not 5001 < count <= 1_000_000:
        raise ValueError("fixture size must be within 5002..1000000")
    root.mkdir()
    def call(*args, capture=False):
        return execute([git, "-c", "maintenance.auto=false", "-c", "gc.auto=0", "-C", root, *args], env=env, capture=capture)
    call("init", "-q", "-b", "main", "--object-format=sha1")
    call("config", "core.autocrlf", "false")
    call("config", "commit.gpgsign", "false")
    call("config", "user.name", "gitdock-redaction-canary-name")
    call("config", "user.email", "gitdock-redaction-canary-email@example.invalid")
    # Fast-import streams the synthetic linear history without spawning one Git process per commit.
    # The fixture is disposable and created under the harness-owned TemporaryDirectory.
    with tempfile.TemporaryFile() as log, tempfile.TemporaryFile() as stream:
        stream.write(b"blob\nmark :1\ndata 4\none\n\nblob\nmark :2\ndata 4\ntwo\n\n")
        for i in range(count):
            msg = f"fixture {i}".encode()
            stream.write(b"commit refs/heads/main\n")
            if i == 0:
                stream.write(b"mark :3\n")
            stream.write(f"committer Fixture <fixture@example.invalid> {1700000000+i} +0000\n".encode())
            stream.write(f"data {len(msg)}\n".encode() + msg + b"\n")
            if i == 0:
                stream.write(b"M 100644 :1 tracked.txt\n")
            elif i == count - 1:
                stream.write(b"M 100644 :2 tracked.txt\n")
            stream.write(b"\n")
        stream.write(b"reset refs/tags/fixture-root\nfrom :3\n\ndone\n")
        stream.seek(0)
        p = subprocess.run([str(git), "-c", "maintenance.auto=false", "-c", "gc.auto=0", "-C", str(root), "fast-import", "--quiet", "--done"],
                           stdin=stream, stdout=log, stderr=log, env=env, timeout=300)
        if p.returncode:
            log.seek(0)
            raise RuntimeError(f"fast-import failed: {log.read(4096).decode(errors='replace')}")
    call("checkout", "-q", "main")
    # Create known read-only drilldown targets before snapshotting this disposable repo.
    # Parent branch and root tag both point into the existing linear history.
    call("branch", "fixture-parent", "HEAD^")
    (root / "tracked.txt").write_bytes(b"fixture stash payload\n")
    call("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
         "stash", "push", "-q", "-m", "fixture stash")
    (root / "tracked.txt").write_bytes(b"staged layer\n")
    call("add", "--", "tracked.txt")
    (root / "tracked.txt").write_bytes(b"dirty worktree\n")
    (root / "中文 untracked.txt").write_bytes(b"must survive\n")
    assert int(call("rev-list", "--count", "HEAD", capture=True).stdout) == count

def audit_linux(exe, env, install_root=None, extra_plugins=()):
    install_root = (install_root if install_root is not None else Path("/opt/gitdock-preview")).resolve()
    xcb = install_root / "plugins/platforms/libqxcb.so"
    if not xcb.is_file() or not xcb.resolve().is_relative_to(install_root):
        raise RuntimeError("missing bundled Qt xcb platform plugin")
    for plugin in extra_plugins:
        if not plugin.is_file() or not plugin.resolve().is_relative_to(install_root):
            raise RuntimeError("missing bundled requested platform plugin")
    for binary in (exe, exe.with_name("gitdock-core"), xcb, *extra_plugins):
        deps = execute(["ldd", binary], capture=True, env=env).stdout.decode()
        if "not found" in deps:
            raise RuntimeError(f"missing runtime library: {deps}")
        # A bundled plugin can otherwise silently link against the runner SDK.
        for line in deps.splitlines():
            if re.search(r"lib(?:Qt6|protobuf)[^ ]*\s+=>\s+", line):
                resolved = Path(line.split("=>", 1)[1].strip().split()[0]).resolve()
                if not resolved.is_relative_to(install_root):
                    raise RuntimeError(f"private dependency resolved outside package: {line}")
        if binary == exe and "libQt6Core" not in deps:
            raise RuntimeError("Qt runtime not detected")
    # Actual xcb plugin is exercised by the QApplication smoke under Xvfb.

def find_one(root, pattern):
    paths = list(root.glob(pattern))
    if len(paths) != 1:
        raise RuntimeError(f"expected exactly one {pattern} in {root}, got {len(paths)}")
    return paths[0]

class Installer:
    def __init__(self, package, temp):
        self.package, self.temp = package, temp
        self.os = platform.system()
        self.root = temp / "Installed GitDock"
        self.installed = False
        self.payload = []
        self.uninstall_report = None
    def install(self):
        if self.os == "Windows":
            self.root.mkdir()
            self.installed = True
            # NSIS /D= must be the final argument. subprocess passes one path argument,
            # but NSIS expects an unquoted final /D= path; use a list2cmdline-free string.
            command = subprocess.list2cmdline([str(self.package), "/S"]) + " /D=" + str(self.root)
            subprocess.run(command, check=True, timeout=120)
            exe = self.root / "bin/GitDock.exe"
            # Record installed files before the unrelated sentinel is added.
            self.payload = sorted(p.relative_to(self.root) for p in self.root.rglob("*") if p.is_file() or p.is_symlink())
            if len(self.payload) > 4096:
                raise RuntimeError("unexpectedly large Windows package manifest")
            # A package uninstaller must not recursively delete unrelated user files.
            (self.root / "unrelated-sentinel.txt").write_bytes(b"not part of GitDock")
            if not exe.with_name("Qt6Core.dll").is_file():
                raise RuntimeError("missing bundled Qt6Core.dll")
            if not list(exe.parent.glob("*protobuf*.dll")):
                raise RuntimeError("missing bundled Protobuf DLL")
        elif self.os == "Darwin":
            self.root.mkdir()
            mount = self.temp / "dmg-mount"
            mount.mkdir()
            execute(["hdiutil", "attach", "-readonly", "-nobrowse", "-mountpoint", mount, self.package])
            try:
                execute(["ditto", mount / "GitDock.app", self.root / "GitDock.app"])
            finally:
                execute(["hdiutil", "detach", mount])
            self.installed = True
            exe = self.root / "GitDock.app/Contents/MacOS/GitDock"
            execute(["codesign", "--verify", "--deep", "--strict", self.root / "GitDock.app"])
        else:
            self.root = Path("/opt/gitdock-preview")
            if self.root.exists():
                raise RuntimeError("refusing to overwrite a pre-existing installation")
            self.installed = True
            execute(["sudo", "apt-get", "install", "-y", "--no-install-recommends", self.package], timeout=300)
            exe = self.root / "bin/GitDock"
        sibling = exe.with_name("gitdock-core.exe" if self.os == "Windows" else "gitdock-core")
        if not exe.is_file() or not sibling.is_file():
            raise RuntimeError("installed UI or core not found")
        return exe
    def uninstall(self):
        if not self.installed:
            return
        if self.os == "Windows":
            exe = self.root / "bin/GitDock.exe"
            # CPack NSIS uses Uninstall.exe. Leave any unrelated directory untouched.
            uninstallers = [p for p in self.root.glob("*.exe") if p.name.lower().startswith("uninstall")]
            if len(uninstallers) != 1:
                raise RuntimeError("uninstaller missing")
            # NSIS may launch a temporary uninstaller copy and return from
            # its launcher before the real uninstall completes. Use a unique
            # harness-owned TEMP for this invocation, observe the actual
            # process tree, and require removal of every installed payload
            # file, not just the UI executable. Do not manually remove files
            # or treat a second cleanup attempt as a successful first one.
            import psutil
            nsis_temp = Path(tempfile.mkdtemp(prefix="nsis-uninstall-", dir=self.temp))
            env = dict(os.environ, TEMP=str(nsis_temp), TMP=str(nsis_temp), TMPDIR=str(nsis_temp))
            began = time.monotonic()
            wall_start = time.time()
            parent = psutil.Popen([str(uninstallers[0]), "/S"], cwd=self.temp, env=env)
            observed = set()
            children = set()
            payload = set(self.payload) | {exe.relative_to(self.root), uninstallers[0].relative_to(self.root),
                                         Path("bin/gitdock-core.exe")}
            last_scan = 0.0
            remaining = sorted(payload)
            alive = []
            try:
                deadline = began + 60
                while True:
                    code = parent.poll()
                    if code is None:
                        try:
                            descendants = parent.children(recursive=True)
                            children.update(descendants)
                            observed.update(descendants)
                        except (psutil.NoSuchProcess, psutil.AccessDenied):
                            pass
                    else:
                        if code:
                            raise RuntimeError(f"NSIS uninstaller launcher exited {code}")
                    # A fast launcher can disappear before process-tree
                    # sampling catches the child. Check only binaries born
                    # during this invocation under its unique temporary path.
                    now = time.monotonic()
                    if now-last_scan >= .5:
                        last_scan = now
                        for proc in psutil.process_iter(["exe","create_time"]):
                            try:
                                image = proc.info["exe"]
                                born = proc.info["create_time"]
                                if image and born and born >= wall_start-1 and Path(image).resolve().is_relative_to(nsis_temp.resolve()):
                                    observed.add(proc)
                            except (OSError, psutil.NoSuchProcess, psutil.AccessDenied):
                                pass
                    alive = []
                    for proc in observed:
                        try:
                            if proc.is_running() and proc.status() != psutil.STATUS_ZOMBIE:
                                alive.append(proc)
                        except (psutil.NoSuchProcess, psutil.AccessDenied):
                            pass
                    remaining = sorted(p for p in payload if os.path.lexists(self.root / p))
                    if code == 0 and not alive and not remaining:
                        break
                    if now >= deadline:
                        raise RuntimeError("NSIS uninstall incomplete after 60s: "
                                           f"launcher_exit={code}, active_observed={len(alive)}, "
                                           f"remaining={len(remaining)} {', '.join(str(p) for p in remaining[:12])}")
                    time.sleep(.1)
            finally:
                self.uninstall_report = {"elapsed_ms":round((time.monotonic()-began)*1000),
                    "launcher_exit":parent.poll(), "observed_children":len(observed),
                    "active_observed":len(alive), "remaining_count":len(remaining),
                    "remaining_sample":[p.as_posix() for p in remaining[:12]]}
                # Only direct/observed descendants of the invocation may be
                # terminated at the watchdog boundary. No PID/name-wide kill.
                for proc in [parent, *children]:
                    try:
                        if proc.is_running() and proc.status() != psutil.STATUS_ZOMBIE:
                            proc.kill()
                    except (psutil.NoSuchProcess, psutil.AccessDenied):
                        pass
                try:
                    parent.wait(timeout=5)
                except (psutil.NoSuchProcess, psutil.TimeoutExpired):
                    pass
            sentinel = self.root / "unrelated-sentinel.txt"
            if sentinel.read_bytes() != b"not part of GitDock":
                raise RuntimeError("uninstall altered unrelated installation-directory data")
        elif self.os == "Darwin":
            shutil.rmtree(self.root / "GitDock.app")
        else:
            execute(["sudo", "dpkg", "-r", "gitdock-preview"])
            if any((self.root / "bin" / name).exists() for name in ("GitDock", "gitdock-core")):
                raise RuntimeError("Debian uninstall did not remove executable")
        self.installed = False

def diagnostic_tail(path, cap=16 * 1024):
    """Read only bounded diagnostics, even for invalid UTF-8 or a missing file.

    Qt writes UTF-8 JSON and may emit locale-dependent bytes to stderr.
    Never let a diagnostic decoding error replace the actual failure.
    """
    try:
        with path.open("rb") as f:
            size = f.seek(0, os.SEEK_END)
            f.seek(max(0, size - cap))
            prefix = "[truncated] " if size > cap else ""
            return prefix + f.read(cap).decode("utf-8", errors="replace")
    except OSError as exc:
        return f"[unavailable: {type(exc).__name__}]"


def app_failure_message(returncode, report, log):
    return (f"installed preview returned {returncode}; "
            f"report: {diagnostic_tail(report)}; log: {diagnostic_tail(log, 4096)}")


def history_phase_summary(rows):
    # Exact per-page phase measurements from the installed core, not an
    # estimate of visible input/UI latency. Reject missing/malformed evidence.
    expected = {str(i) for i in range(0, 5000, 200)}
    phases = ("context_before", "index_verify_before", "lease_begin", "git_query",
              "index_verify_after", "context_after", "lease_finish", "decode", "total")
    if not isinstance(rows, dict) or set(rows) != expected:
        raise RuntimeError("history phase measurement coverage mismatch")
    for row in rows.values():
        if not isinstance(row, dict) or set(row) != set(phases) or any(
                type(v) not in (int, float) or not (0 <= v <= 10**12) or int(v) != v for v in row.values()):
            raise RuntimeError("invalid history phase measurements")
        if row["total"] < sum(row[k] for k in phases[:-1]):
            raise RuntimeError("history phase sum exceeds measured total")
    def p95(values):
        values = sorted(values)
        return values[(95 * len(values) + 99) // 100 - 1]
    return {k: {"p95": p95([r[k] for r in rows.values()]),
                "max": max(r[k] for r in rows.values())} for k in phases}


def validate_heartbeat(data):
    # Intervals with no observed timer callback have no bucket; transition
    # spans mixed phases. The final partial interval is not a timer sample.
    allowed = {"startup", "core_start", "hello", "untrusted_open", "trusted_open",
               "prepare_history_index", "history_paging", "cap_rejection",
               "oversize_page_rejection", "detail", "staged_summary",
               "file_preview_first", "file_preview_second", "staged_preview_first",
               "staged_preview_second", "staged_workspace_entry", "staged_workspace_stale",
               "unstage_preview", "unstage_partial", "unstage_full", "workspace_tracked",
               "workspace_inspect", "workspace_restore", "transition", *IMMUTABLE_PROBES}
    buckets = data.get("event_loop_gap_by_phase")
    def millis(value):
        return type(value) in (int, float) and 0 <= value <= 120_000 and int(value) == value
    if not isinstance(buckets, dict) or not buckets or not set(buckets) <= allowed:
        raise RuntimeError("event loop phase coverage invalid")
    for row in buckets.values():
        if (not isinstance(row, dict) or set(row) != {"samples", "max_ms"}
                or type(row["samples"]) is not int or not 1 <= row["samples"] <= 120_000
                or not millis(row["max_ms"])):
            raise RuntimeError("event loop phase measurements invalid")
    maximum = data.get("event_loop_gap_max_ms")
    if not millis(maximum) or maximum != max(x["max_ms"] for x in buckets.values()):
        raise RuntimeError("event loop phase maximum mismatch")
    if not millis(data.get("event_loop_tail_ms")):
        raise RuntimeError("event loop final interval invalid")
    timings = data.get("request_ms")
    if not isinstance(timings, dict) or any(not millis(timings.get(k)) for k in
            ("window_show_ms", "window_event_loop_ms", "core_start_call_ms")):
        raise RuntimeError("event loop startup measurements invalid")


def validate_display_backend(data, env):
    expected_backend = env.get("QT_QPA_PLATFORM") or {"Windows":"windows", "Darwin":"cocoa", "Linux":"xcb"}[platform.system()]
    if data.get("display_backend") != expected_backend:
        raise RuntimeError("actual Qt display backend did not match requested acceptance backend")


def sample_app(exe, git, fixture, state, env, label):
    import psutil
    report = state / f"{label}.json"
    log = state / f"{label}.log"
    args = [str(exe), "--acceptance-smoke", str(git), str(fixture), str(report)]
    began = time.monotonic()
    peak_tree = peak_ui_core = peak_git = 0
    children = set()
    with log.open("wb") as output:
        proc = psutil.Popen(args, cwd=exe.parent, env=env, stdout=output, stderr=output)
        try:
            while proc.poll() is None:
                try:
                    live = proc.children(recursive=True)
                    children.update(live)
                    ui_core = git_rss = 0
                    for p in [proc, *live]:
                        try:
                            rss = p.memory_info().rss
                            if p == proc or p.name().lower().startswith("gitdock-core"):
                                ui_core += rss
                            else:
                                git_rss += rss
                        except (psutil.NoSuchProcess, psutil.AccessDenied):
                            pass
                    peak_tree = max(peak_tree, ui_core + git_rss)
                    peak_ui_core = max(peak_ui_core, ui_core)
                    peak_git = max(peak_git, git_rss)
                except psutil.NoSuchProcess:
                    pass
                if peak_tree > 1024 * MIB:
                    raise RuntimeError("sampled process tree exceeded 1 GiB safety ceiling")
                if time.monotonic() - began > 120:
                    raise RuntimeError("application watchdog exceeded 120 seconds")
                time.sleep(.02)
            if proc.returncode:
                raise RuntimeError(app_failure_message(proc.returncode, report, log))
        finally:
            # Only kill processes observed as descendants of the harness-owned app.
            # Process objects carry creation time, so PID reuse is not blindly targeted.
            if proc.poll() is None:
                try:
                    children.update(proc.children(recursive=True))
                except psutil.NoSuchProcess:
                    pass
                proc.kill()
                proc.wait(timeout=10)
            alive = []
            for child in children:
                try:
                    if child.is_running() and child.status() != psutil.STATUS_ZOMBIE:
                        alive.append(child)
                except psutil.NoSuchProcess:
                    pass
            _, alive = psutil.wait_procs(alive, timeout=3)
            for p in alive:
                try:
                    p.kill()
                except psutil.NoSuchProcess:
                    pass
            if alive:
                raise RuntimeError("app left observed core/Git descendants running after exit")
    data = json.loads(report.read_text(encoding="utf-8"))
    if not data["passed"]:
        raise RuntimeError(f"application smoke failed: {data}")
    validate_display_backend(data, env)
    data["history_phase_summary_us"] = history_phase_summary(data.get("history_phase_us"))
    validate_heartbeat(data)
    if data.get("phase") != "staged_workspace_stale" or any(
            type(data["request_ms"].get(key)) not in (int, float) or
            not 0 <= data["request_ms"][key] <= 120_000
            for key in ("staged_preview_first", "staged_preview_second",
                        "staged_workspace_entry", "staged_workspace_stale",
                        "unstage_preview", "unstage_partial", "unstage_full", "workspace_tracked",
                        "workspace_inspect", "workspace_restore", *IMMUTABLE_PROBES)):
        raise RuntimeError("installed read-only feature or workspace navigation coverage mismatch")
    data.update(elapsed_wall_ms=round((time.monotonic()-began)*1000),
                peak_sampled_tree_mib=round(peak_tree/MIB, 2), peak_sampled_ui_core_mib=round(peak_ui_core/MIB, 2),
                peak_sampled_other_children_mib=round(peak_git/MIB, 2), sample_interval_ms=20)
    return data

# Deliberately partial evidence export, separate from release_manifest.json.
# Canonical reference digests are checked against the pinned CSVs in unit tests.
V3_PARTIAL_REFERENCES = {
    "GD-001": "bba124eb0aba5557d92baa02841914746bb4d08d2b2b9106583e0a8f46388605",
    "GD-002": "b788765a7ae4bb9267d13d4843bb29947641014c6c84bf89f3d46795a2b3d414",
    "GD-010": "2c278a2a0add4316b7e5a642597d58e8a29d3f5e32f5f6b632fc5b9c67050380",
    "GD-013": "172b65acaf35b1b2aa783dca7b9b69eb9fe5b1c03df9a202c1be43d40cd204fb",
    "GD-017": "b56aa4fa7827cfcbdb6b854da0b3c1c482aac38ce9b59ee03783eae578d52559",
    "GD-017-B": "eee5c8522517f7147311e1c5725f96420e6ed7d2a949e3384d5b01ceaac3b3b1",
}

# The actual ordinary private stage candidate is Linux-only at this checkpoint.
# Unsupported platforms must not silently report this slice as installed passed.
V3_PRIVATE_STAGE_REFERENCES = {
    "GD-219": "854a1909caf34ed343c85dcf8801af8020bd96afe127e78f6aacd3d24ade9c1e",
    "GD-219-A": "c4f068e4a8c06a5e6ae785e374ae5e1d6e33ff7fb6ab5c050938b1682cb67e92",
}

def capture_v3_partial(exe, fixture, state, env, output, identity, *, native_installed):
    """Run explicit real-app evidence probe; do not promote any ledger row."""
    probe = state / "v3-partial-probe"
    probe.mkdir()
    original = snapshot(fixture)
    execute([exe, "--v3-evidence-probe", probe], cwd=exe.parent, env=env, timeout=30)
    repo_probe = state / "v3-repository-partial-probe"
    repo_probe.mkdir()
    git = Path(shutil.which("git", path=env.get("PATH")) or "").resolve(strict=True)
    execute([exe, "--v3-repository-evidence-probe", git, fixture, repo_probe],
            cwd=exe.parent, env=env, timeout=130)
    observed = snapshot(fixture)
    if original != observed:
        raise RuntimeError("V3 probe changed repository")
    raw = json.loads((probe / "probe.json").read_text(encoding="utf-8"))
    if (raw.get("schema") != "v3-partial-probe-1" or raw.get("probe_completed") is not True
            or raw.get("release_eligible") is not False or not raw.get("assertions")
            or not all(a.get("pass") is True for a in raw["assertions"])):
        raise RuntimeError("V3 partial evidence failed")
    repo_raw = json.loads((repo_probe / "probe.json").read_text(encoding="utf-8"))
    if (repo_raw.get("schema") != "v3-repository-partial-probe-1"
            or repo_raw.get("probe_completed") is not True or repo_raw.get("release_eligible") is not False
            or set(repo_raw.get("results", {})) != {"GD-001", "GD-002", "GD-010", "GD-013"}
            or repo_raw.get("display_backend") != raw.get("display_backend")
            or any(not v.get("scope") or not v.get("assertions")
                   or not all(a.get("pass") is True for a in v["assertions"]) for v in repo_raw["results"].values())):
        raise RuntimeError("V3 repository partial evidence failed")
    private_raw = None
    if platform.system() == "Linux" and env.get("GITDOCK_V3_PRIVATE_STAGE_PROBE") == "true":
        private_probe = state / "v3-private-stage-partial-probe"
        private_probe.mkdir()
        execute([exe, "--v3-private-stage-evidence-probe", git, private_probe],
                cwd=exe.parent, env=env, timeout=130)
        private_raw = json.loads((private_probe / "probe.json").read_text(encoding="utf-8"))
        if (private_raw.get("schema") != "v3-private-stage-partial-probe-1"
                or private_raw.get("probe_completed") is not True
                or private_raw.get("release_eligible") is not False
                or set(private_raw.get("results", {})) != set(V3_PRIVATE_STAGE_REFERENCES)
                or private_raw.get("display_backend") != raw.get("display_backend")
                or not re.fullmatch(r"[0-9a-f]{64}", private_raw.get("source_before_sha256", ""))
                or private_raw["source_before_sha256"] != private_raw.get("source_after_sha256")
                or any(not v.get("scope") or not v.get("assertions")
                       or not all(a.get("pass") is True for a in v["assertions"])
                       for v in private_raw["results"].values())):
            raise RuntimeError("V3 ordinary private stage evidence failed")
    if native_installed:
        validate_display_backend(raw, env)
        validate_display_backend(repo_raw, env)
        if private_raw:
            validate_display_backend(private_raw, env)
    platform_id = {"Linux":"linux-x64","Windows":"windows-x64","Darwin":"macos-arm64"}[platform.system()]
    actual_arch = platform.machine().lower()
    if (platform_id == "macos-arm64" and actual_arch not in ("arm64","aarch64")
            or platform_id != "macos-arm64" and actual_arch not in ("amd64","x86_64")):
        raise RuntimeError("V3 probe platform architecture mismatch")
    output.mkdir(parents=True, exist_ok=False)
    before = hashlib.sha256(json.dumps(original,sort_keys=True).encode()).hexdigest()
    after = hashlib.sha256(json.dumps(observed,sort_keys=True).encode()).hexdigest()
    results = {}
    screenshot_hashes = set()
    references = dict(V3_PARTIAL_REFERENCES)
    if private_raw:
        references.update(V3_PRIVATE_STAGE_REFERENCES)
    for identifier,reference_sha in references.items():
        case_before, case_after = before, after
        if private_raw and identifier in private_raw["results"]:
            case = private_raw["results"][identifier]
            source = private_probe
            capture_method = private_raw["screenshot_method"]
            case_before, case_after = private_raw["source_before_sha256"], private_raw["source_after_sha256"]
        elif identifier in repo_raw["results"]:
            case = repo_raw["results"][identifier]
            source = repo_probe
            capture_method = repo_raw["screenshot_method"]
        else:
            case = raw
            source = probe
            capture_method = raw["screenshot_method"]
        png = source / (identifier + ".png")
        if png.stat().st_size < 32 or png.read_bytes()[:8] != b"\x89PNG\r\n\x1a\n":
            raise RuntimeError("V3 probe screenshot missing or malformed")
        png_sha = digest(png)
        if png_sha in screenshot_hashes:
            raise RuntimeError("V3 partial screenshots reused across visual slices")
        screenshot_hashes.add(png_sha)
        shutil.copyfile(png, output / png.name)
        obs = output / (identifier + ".json")
        obs.write_text(json.dumps({
            "id":identifier,"candidate":identity["candidate_sha"],"platform":platform_id,
            "reference_sha256":reference_sha,"result":"partial","release_eligible":False,
            "assertions":case["assertions"],"capture_method":capture_method,
            "scope":case["scope"],"side_effects":{"before":case_before,"after":case_after,
                "expected":"unchanged fixture","observed":"unchanged fixture"}
        },ensure_ascii=False,indent=2),encoding="utf-8")
        results[identifier] = {"reference_sha256":reference_sha,"result":"partial",
            "observations":{"path":obs.name,"sha256":digest(obs)},
            "screenshot":{"path":png.name,"sha256":png_sha}}
    supplemental = {}
    for name, scope in (
        ("GD-002-overview.png", "actual staged overview, supplemental to GD-002; no independent acceptance ID"),
        ("GD-002-staged-diff.png", "actual guarded staged diff, supplemental to GD-002; no independent acceptance ID"),
    ):
        png = repo_probe / name
        if png.stat().st_size < 32 or png.read_bytes()[:8] != b"\x89PNG\r\n\x1a\n":
            raise RuntimeError("V3 supplemental screenshot missing or malformed")
        png_sha = digest(png)
        if png_sha in screenshot_hashes:
            raise RuntimeError("V3 supplemental screenshot reuses existing pixels")
        screenshot_hashes.add(png_sha)
        shutil.copyfile(png, output / name)
        supplemental[name] = {"path":name,"sha256":png_sha,"scope":scope,"release_eligible":False}
    manifest = {
        "schema":"v3-partial-evidence-1","candidate":identity["candidate_sha"],
        "platform":platform_id,"package_sha256":identity["package_sha256"],
        "run_id":identity["run_id"],"native_installed":bool(native_installed),
        "display_backend":raw["display_backend"],"release_eligible":False,
        "results":results,"supplemental_artifacts":supplemental,"limitations":["fallback viewer absence not independently probed",
        "visual reference review and full cases not performed","no independent manifest attestation"]
    }
    (output/"partial-manifest.json").write_text(json.dumps(manifest,ensure_ascii=False,indent=2),encoding="utf-8")
    return manifest

def artifact_identity(package_dir, expected_commit, expected_run, expected_runner):
    """Bind the downloaded package and harness to the verified checkout/run.

    This is CI artifact provenance, not a cryptographic signature. The manifest
    comes from the build job in the same Actions run, before upload.
    """
    manifest = json.loads((package_dir / "PROVENANCE.json").read_text(encoding="utf-8"))
    if (not isinstance(manifest, dict) or
            set(manifest) != {"version", "candidate_sha", "run_id", "runner", "package", "package_sha256", "harness_sha256"} or
            type(manifest["version"]) is not int or manifest["version"] != 1 or
            not isinstance(expected_commit, str) or re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", expected_commit) is None or
            not isinstance(expected_run, str) or re.fullmatch(r"[1-9][0-9]*", expected_run) is None or
            expected_runner not in ("Linux", "Windows", "macOS") or
            manifest["candidate_sha"] != expected_commit or manifest["run_id"] != expected_run or
            manifest["runner"] != expected_runner):
        raise RuntimeError("preview artifact provenance mismatch")
    package = find_one(package_dir, "*" + PACKAGE_SUFFIX[platform.system()])
    if (manifest["package"] != package.name or manifest["package_sha256"] != digest(package) or
            manifest["harness_sha256"] != digest(package_dir / "package_smoke.py")):
        raise RuntimeError("preview artifact payload provenance mismatch")
    return manifest


def create_artifact_identity(package_dir, candidate_sha, run_id, runner):
    package = find_one(package_dir, "*" + PACKAGE_SUFFIX[platform.system()])
    manifest = dict(version=1, candidate_sha=candidate_sha, run_id=run_id, runner=runner,
                    package=package.name, package_sha256=digest(package),
                    harness_sha256=digest(package_dir / "package_smoke.py"))
    (package_dir / "PROVENANCE.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    artifact_identity(package_dir, candidate_sha, run_id, runner)
    return manifest


def test(package_dir, count, report):
    import psutil
    if os.environ.get("GITHUB_ACTIONS") != "true":
        raise RuntimeError("native installer smoke is restricted to dedicated GitHub Actions runners")
    os_name = platform.system()
    package = find_one(package_dir, "*" + PACKAGE_SUFFIX[os_name])
    expected = (package_dir / "SHA256SUMS").read_text(encoding="utf-8").strip().split(maxsplit=1)
    if len(expected) != 2 or expected[0] != digest(package) or expected[1].lstrip("* ") != package.name:
        raise RuntimeError("package SHA-256 mismatch")
    identity = artifact_identity(package_dir, os.environ.get("EXPECTED_COMMIT"),
                                 os.environ.get("GITHUB_RUN_ID"), os.environ.get("RUNNER_OS"))
    git = Path(shutil.which("git") or "").resolve(strict=True)
    result = {"artifact_identity":identity,"native_evidence":{},"read_only_probe_version":2,"passed":False,"os":platform.platform(),"arch":platform.machine(),
              "cpu_count":os.cpu_count(),"physical_ram_mib":round(psutil.virtual_memory().total/MIB),
              "package":package.name,"package_sha256":expected[0],"commits":count,
              "runs":[],"scope":"hosted runner; no SDK installed by acceptance job; sampled RSS, not a full UI benchmark"}
    with tempfile.TemporaryDirectory(prefix="gitdock-acceptance-") as temp:
        temp = Path(temp)
        state = temp / "state"
        env = isolated_env(git, state)
        result["git_version"] = execute([git,"--version"],env=env,capture=True).stdout.decode().strip()
        result["fixture_disk_free_mib"] = round(shutil.disk_usage(temp).free/MIB)
        fixture = temp / "fixture repo"
        installer = Installer(package.resolve(), temp)
        try:
            make_fixture(fixture, git, count, env)
            original = snapshot(fixture)
            exe = installer.install()
            if os_name == "Linux":
                env["QT_QPA_PLATFORM"] = "xcb"
                audit_linux(exe, env)
            if original != snapshot(fixture):
                raise RuntimeError("installation changed external fixture")
            result["native_evidence"]["repository_snapshot_rounds"] = 1
            result["native_evidence"]["installed"] = True
            result["native_evidence"]["display_backend"] = {"Linux":"xcb", "Windows":"windows", "Darwin":"cocoa"}[os_name]
            for label in ("first", "repeat"):
                sample=sample_app(exe,git,fixture,state,env,label)
                result["runs"].append(sample)
                if sample.get("index_commit_count") != count:
                    raise RuntimeError(f"private index coverage mismatch: {sample.get('index_commit_count')} != {count}")
                if original != snapshot(fixture):
                    raise RuntimeError("read-only app changed repository")
                result["native_evidence"]["repository_snapshot_rounds"] += 1
                if list((state / "temp").glob("gitdock-private-index-*")):
                    raise RuntimeError("private index not removed on normal exit")
            if os.environ.get("GITDOCK_V3_EVIDENCE_PROBE") == "true":
                probe = capture_v3_partial(exe,fixture,state,env,report.parent / "v3-partial",identity,native_installed=True)
                result["v3_partial_probe"] = {"release_eligible":False,"ids":list(probe["results"])}
            # Verify removal separately from normal application exit.
            # Upgrade/rollback between different signed releases is intentionally not claimed.
            installer.uninstall()
            if installer.uninstall_report is not None:
                result["uninstall"] = installer.uninstall_report
            if original != snapshot(fixture):
                raise RuntimeError("uninstall changed external fixture")
            result["native_evidence"]["repository_snapshot_rounds"] += 1
            result["native_evidence"]["uninstalled"] = True
            result["repository_unchanged"] = True
            result["install_uninstall_verified"] = True
            result["passed"] = True
        except Exception as exc:
            result["error"] = str(exc)
            if installer.uninstall_report is not None:
                result["uninstall"] = installer.uninstall_report
            raise
        finally:
            # Only the dedicated hosted runner's preview install can be removed.
            if installer.installed:
                try:
                    installer.uninstall()
                except Exception as exc:
                    result["cleanup_error"] = str(exc)
            report.parent.mkdir(parents=True,exist_ok=True)
            report.write_text(json.dumps(result,indent=2,ensure_ascii=False),encoding="utf-8")
            print(json.dumps(result,indent=2,ensure_ascii=False))

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--package-dir",required=True,type=Path)
    parser.add_argument("--commits",type=int,default=20_000)
    parser.add_argument("--report",required=True,type=Path)
    args = parser.parse_args()
    test(args.package_dir.resolve(),args.commits,args.report.resolve())
