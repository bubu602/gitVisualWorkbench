"""External GD010-C diagnostic, no in-process preview hooks or release authority.

Run only in an empty, disposable logged-in macOS arm64 GUI account/VM.
Requires Python 3.11+, PyObjC Quartz and Cocoa; see docs/macos-native-ui-pilot.md.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import plistlib
import re
import stat
import struct
import subprocess
import tempfile
import time
import uuid


class PilotError(RuntimeError):
    pass


def require(condition, message):
    if not condition:
        raise PilotError(message)


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def canonical(path, *, directory=False):
    require(path.is_absolute() and not path.is_symlink()
            and path.resolve(strict=True) == path
            and (path.is_dir() if directory else path.is_file()),
            "Expected exact canonical directory or regular file")
    return path


def manifest(root, *, allow_internal_links=False):
    """Bounded raw content and file-type/mode snapshot, no external link following."""
    root = canonical(root, directory=True)
    records = {}
    total = 0
    for base, dirs, files in os.walk(root, followlinks=False):
        for name in sorted(dirs + files):
            p = Path(base) / name
            key = p.relative_to(root).as_posix()
            md = p.lstat()
            require(len(records) < 50000, "Inventory exceeds bounded evidence budget")
            mode = stat.S_IMODE(md.st_mode)
            if stat.S_ISLNK(md.st_mode):
                require(allow_internal_links and p.resolve(strict=True).is_relative_to(root),
                        "External or unexpected symbolic link")
                records[key] = ["link", os.readlink(p)]
                if name in dirs:
                    dirs.remove(name)
            elif stat.S_ISDIR(md.st_mode):
                records[key] = ["dir", mode]
            elif stat.S_ISREG(md.st_mode):
                total += md.st_size
                require(total < 2 * 1024**3, "Inventory exceeds byte budget")
                records[key] = ["file", mode, md.st_size, sha(p)]
            else:
                raise PilotError("Special file in snapshot")
    return records


def manifest_digest(records):
    return hashlib.sha256(json.dumps(records, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def run(args, *, env=None, cwd=None, timeout=90):
    out = subprocess.run([str(a) for a in args], env=env, cwd=cwd,
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)
    require(out.returncode == 0, f"Native operation failed: {Path(args[0]).name}")
    return out.stdout


def provenance(app, expected):
    canonical(app, directory=True)
    require(app.name == "GitDock.app", "Unexpected bundle name")
    info = plistlib.loads(canonical(app / "Contents/Info.plist").read_bytes())
    require(info.get("CFBundleIdentifier") == "com.gitdock.workbench"
            and info.get("CFBundleExecutable") == "GitDock", "Wrong production bundle identity")
    record = json.loads(canonical(app / "Contents/Resources/candidate-provenance.json").read_bytes())
    require(record.get("schema") == "gitdock-native-candidate-build-v1"
            and record.get("candidate") == expected and record.get("native_system") == "Darwin"
            and record.get("native_processor") in ("arm64", "aarch64")
            and record.get("formal_release_approved_at_packaging") is False
            and record.get("requires_independent_native_signature_and_v3_acceptance") is True,
            "Missing or mismatched formal-candidate build provenance")
    canonical(app / "Contents/MacOS/GitDock")
    canonical(app / "Contents/MacOS/gitdock-core")
    return record


def compare_package(dmg, app, expected):
    """Mount read-only and prove the actual installed bundle matches package bytes."""
    canonical(dmg)
    require(dmg.suffix == ".dmg", "Expected native DMG")
    mount = Path(tempfile.mkdtemp(prefix="gitdock-ui-dmg-")).resolve()
    attached = False
    try:
        run(["/usr/bin/hdiutil", "attach", "-readonly", "-nobrowse", "-noautoopen",
             "-mountpoint", mount, dmg])
        attached = True
        mounted = mount / "GitDock.app"
        provenance(mounted, expected)
        a = manifest(mounted, allow_internal_links=True)
        b = manifest(app, allow_internal_links=True)
        require(a == b, "Installed bundle content differs from exact DMG")
        return manifest_digest(b)
    finally:
        if attached:
            run(["/usr/bin/hdiutil", "detach", mount])
        # Never recursively delete a mount or uncertain directory.
        mount.rmdir()


def clean_account():
    """Acknowledge and independently check known app preference/cache locations."""
    home = Path.home()
    for rel in ("Library/Preferences/com.gitdock.workbench.plist",
                "Library/Preferences/com.GitDock.GitDock.plist",
                "Library/Preferences/com.gitdock.gitdock.plist",
                "Library/Application Support/GitDock",
                "Library/Caches/GitDock", "Library/Saved Application State/com.gitdock.workbench.savedState"):
        require(not os.path.lexists(home / rel), "Existing GitDock account state; use a fresh disposable runner")
    for domain in ("com.gitdock.workbench", "com.GitDock.GitDock", "com.gitdock.gitdock"):
        result = subprocess.run(["/usr/bin/defaults", "read", domain], stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL, timeout=5)
        require(result.returncode != 0, "Existing GitDock preferences; refuse pilot")


def environment(git, home):
    # No arbitrary inherited Qt/Git/loader/preview options; ordinary app identity,
    # not a redirected QSettings profile.
    import pwd  # Unix-only; non-Darwin source tests remain importable.
    login = pwd.getpwuid(os.getuid()).pw_name
    return {"HOME": str(home), "USER": login, "LOGNAME": login,
            "PATH": str(git.parent) + ":/usr/bin:/bin:/usr/sbin:/sbin",
            "TMPDIR": os.environ.get("TMPDIR", "/tmp"), "LANG": "en_US.UTF-8",
            "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null",
            "GIT_OPTIONAL_LOCKS": "0"}


def make_fixture(root, git, env):
    repo = root / ("GD010-native-" + uuid.uuid4().hex[:12])
    repo.mkdir(mode=0o700)
    run([git, "init", "-q", "-b", "gd010-pilot"], env=env, cwd=repo)
    (repo / "fixture.txt").write_bytes(b"GD010 native selection fixture\n")
    run([git, "add", "fixture.txt"], env=env, cwd=repo)
    run([git, "-c", "user.name=GitDock Pilot", "-c", "user.email=pilot@example.invalid",
         "-c", "commit.gpgsign=false", "commit", "-qm", "GD010 native pilot"], env=env, cwd=repo)
    return repo


class Ax:
    def __init__(self, app):
        # Deferred imports: cross-platform unit tests do not require PyObjC.
        import AppKit as A
        import Quartz as Q
        import ApplicationServices as S
        self.A, self.Q, self.S = A, Q, S
        require(S.AXIsProcessTrusted(), "Accessibility permission missing; no pilot action")
        require(hasattr(Q, "CGPreflightScreenCaptureAccess") and Q.CGPreflightScreenCaptureAccess(),
                "Screen Recording permission missing; no pilot action")
        require(os.stat("/dev/console").st_uid == os.getuid()
                and A.NSWorkspace.sharedWorkspace().frontmostApplication() is not None,
                "No active visible GUI console for this disposable account")
        require(not A.NSRunningApplication.runningApplicationsWithBundleIdentifier_("com.gitdock.workbench"),
                "GitDock is already running; use a fresh isolated session")
        self.app = app
        self.running = None

    def attach(self, pid):
        self.pid = pid
        self.running = self.A.NSRunningApplication.runningApplicationWithProcessIdentifier_(pid)
        require(self.running is not None, "Candidate GUI process not found")
        require(self.running.bundleIdentifier() == "com.gitdock.workbench"
                and Path(str(self.running.bundleURL().path())).resolve() == self.app
                and Path(str(self.running.executableURL().path())).resolve() == self.app / "Contents/MacOS/GitDock",
                "Running process is not exact installed candidate")
        self.root = self.S.AXUIElementCreateApplication(pid)
        self.running.activateWithOptions_(self.A.NSApplicationActivateIgnoringOtherApps)

    def attr(self, el, name):
        err, value = self.S.AXUIElementCopyAttributeValue(el, name, None)
        return value if err == self.S.kAXErrorSuccess else None

    def front(self):
        require(self.S.AXIsProcessTrusted() and self.Q.CGPreflightScreenCaptureAccess(),
                "Required native permission revoked")
        app = self.A.NSWorkspace.sharedWorkspace().frontmostApplication()
        require(app is not None and app.processIdentifier() == self.pid,
                "Candidate not frontmost; refusing keyboard/UI action")

    def tree(self, root=None):
        # Never enumerate another application or global UI.
        stack = [(root if root is not None else self.root, 0)]
        rows = []
        while stack:
            el, depth = stack.pop()
            require(depth <= 40 and len(rows) < 10000, "Native AX tree exceeded bound")
            if self.attr(el, "AXHidden") is True:
                continue
            role = self.attr(el, "AXRole")
            fields = [self.attr(el, n) for n in ("AXTitle", "AXDescription", "AXValue")]
            rows.append((el, role, [x for x in fields if isinstance(x, str)]))
            children = self.attr(el, "AXChildren") or []
            stack.extend((child, depth + 1) for child in reversed(children))
        return rows

    def wait(self, condition, label, timeout=20):
        until = time.monotonic() + timeout
        while time.monotonic() < until:
            self.front()
            value = condition()
            if value:
                return value
            time.sleep(.2)
        raise PilotError("Native UI state not observed: " + label)

    def button(self, names, root=None):
        matches = []
        for el, role, texts in self.tree(root):
            if role == "AXButton" and any(text in names for text in texts) and self.attr(el, "AXEnabled") is True:
                matches.append(el)
        require(len(matches) <= 1, "Ambiguous native AX control")
        return matches[0] if matches else None

    def press(self, names, root=None):
        el = self.wait(lambda: self.button(names, root), "exact enabled button")
        self.front()
        require(self.S.AXUIElementPerformAction(el, "AXPress") == self.S.kAXErrorSuccess,
                "Native AXPress refused")

    def has(self, text, root=None):
        return any(text in field for _, _, fields in self.tree(root) for field in fields)

    def exact_trust(self, repo, git):
        expected = f"仓库：{repo}\nGit：{git}"
        return self.has("确认可信仓库与程序") and any(
            expected in field for _, _, fields in self.tree() for field in fields)

    def key(self, code, flags=0, text=None):
        self.front()
        for down in (True, False):
            event = self.Q.CGEventCreateKeyboardEvent(None, code, down)
            require(event is not None, "Keyboard event allocation failed")
            self.Q.CGEventSetFlags(event, flags)
            if text is not None:
                self.Q.CGEventKeyboardSetUnicodeString(event, len(text.encode("utf-16-le")) // 2, text)
            # Target this verified candidate PID, not the global keyboard queue.
            self.Q.CGEventPostToPid(self.pid, event)

    def choose(self, repo):
        self.press({"打开仓库…"})
        self.wait(lambda: self.button({"Choose", "Open", "选择", "打开"}), "native directory chooser")
        self.key(5, self.Q.kCGEventFlagMaskCommand | self.Q.kCGEventFlagMaskShift)  # Cmd+Shift+G
        self.wait(lambda: any(role in ("AXTextField", "AXComboBox") for _, role, _ in self.tree()),
                  "native Go to Folder field")
        self.key(0, text=str(repo))
        self.key(36)  # Return accepts Go to Folder, not candidate trust
        self.wait(lambda: self.button({"Choose", "Open", "选择", "打开"}), "directory chooser ready")
        self.press({"Choose", "Open", "选择", "打开"})
        self.wait(lambda: self.has("确认可信仓库与程序") and self.has(str(repo)),
                  "exact selected repository trust confirmation")

    def screenshot(self, path):
        self.front()
        windows = self.Q.CGWindowListCopyWindowInfo(self.Q.kCGWindowListOptionOnScreenOnly,
                                                    self.Q.kCGNullWindowID)
        exact = [w for w in windows if w.get("kCGWindowOwnerPID") == self.pid
                 and w.get("kCGWindowLayer") == 0 and w.get("kCGWindowIsOnscreen")
                 and w.get("kCGWindowBounds", {}).get("Width", 0) > 100
                 and w.get("kCGWindowBounds", {}).get("Height", 0) > 100
                 and w.get("kCGWindowName") == "GitDock — Git Visual Workbench"]
        require(len(exact) == 1, "Exact visible candidate window could not be identified")
        wid = exact[0]["kCGWindowNumber"]
        run(["/usr/sbin/screencapture", "-x", "-l", str(wid), str(path)], timeout=15)
        content = path.read_bytes()
        require(content.startswith(b"\x89PNG\r\n\x1a\n") and len(content) > 10000,
                "Window capture missing or invalid")
        width, height = struct.unpack(">II", content[16:24])
        require(width >= 500 and height >= 300, "Unexpected window dimensions")
        return {"file": path.name, "sha256": sha(path), "width": width, "height": height,
                "window_id": int(wid), "owner_pid": self.pid}


def pilot(args, report):
    require(platform.system() == "Darwin" and platform.machine() == "arm64",
            "Native macOS arm64 GUI runner required")
    require(args.isolated_runner, "Explicit disposable empty GUI-account acknowledgment required")
    require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", args.candidate), "Exact candidate commit required")
    require(re.fullmatch(r"[0-9a-f]{64}", args.package_sha256)
            and re.fullmatch(r"[0-9a-f]{64}", args.git_sha256), "Explicit expected SHA256 required")
    app = canonical(args.app, directory=True)
    require(app == Path("/Applications/GitDock.app"), "Select actual installed production application")
    canonical(args.package)
    git = canonical(args.git)
    require(git.name == "git" and sha(git) == args.git_sha256, "Native Git executable SHA256 mismatch")
    require(sha(args.package) == args.package_sha256, "Candidate package digest mismatch")
    report["candidate"] = args.candidate
    report["candidate_package_sha256"] = args.package_sha256
    report["native_git_sha256"] = args.git_sha256
    report["candidate_provenance"] = provenance(app, args.candidate)
    # Permissions before mount, process launch or fixture creation.
    ax = Ax(app)
    clean_account()
    report["installed_bundle_manifest_sha256"] = compare_package(args.package, app, args.candidate)
    report["app_binary_sha256"] = sha(app / "Contents/MacOS/GitDock")
    report["core_binary_sha256"] = sha(app / "Contents/MacOS/gitdock-core")
    report["driver_sha256"] = sha(Path(__file__).resolve())
    report["macos_version"] = platform.mac_ver()[0]
    env = environment(git, Path.home())
    report["git_version"] = run([git, "--version"], env=env).decode("utf-8").strip()
    require(report["git_version"].startswith("git version "), "Native Git identity not observed")
    with tempfile.TemporaryDirectory(prefix="gitdock-native-gd010-") as temp:
        fixture = make_fixture(Path(temp).resolve(), git, env)
        before = manifest(fixture)
        report["fixture_before_sha256"] = manifest_digest(before)
        proc = subprocess.Popen([str(app / "Contents/MacOS/GitDock")], cwd=temp, env=env,
                                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            deadline = time.monotonic() + 15
            while time.monotonic() < deadline:
                require(proc.poll() is None, "Candidate GUI process exited")
                if ax.A.NSRunningApplication.runningApplicationWithProcessIdentifier_(proc.pid) is not None:
                    break
                time.sleep(.2)
            ax.attach(proc.pid)
            ax.wait(lambda: ax.has("未打开仓库") and ax.has("最近仓库"), "GD010 initial")
            report["screenshots"].append(ax.screenshot(args.output / "GD010-initial.png"))
            # Actual native chooser and explicit trust prompt; Cancel first.
            ax.choose(fixture)
            require(ax.exact_trust(fixture, git), "Trust dialog did not show exact approved repository and Git paths")
            ax.press({"Cancel", "取消"})
            ax.wait(lambda: ax.has("未打开仓库") and not ax.has("确认可信仓库与程序"),
                    "trust cancellation returns without opening")
            require(manifest(fixture) == before, "Source changed during canceled open")
            report["observations"].append("cancelled_trust_source_unchanged")
            report["screenshots"].append(ax.screenshot(args.output / "GD010-cancelled.png"))
            # Explicitly repeat same selected fixture; no user source is accepted.
            ax.choose(fixture)
            require(ax.exact_trust(fixture, git), "Trust dialog did not show exact approved repository and Git paths")
            ax.press({"Yes", "是"})
            ax.wait(lambda: ax.has(fixture.name) and ax.has("gd010-pilot")
                    and not ax.has("确认可信仓库与程序") and not ax.has("未打开仓库"),
                    "actual repository and branch observed")
            ax.press({"▱  最近仓库"})
            ax.wait(lambda: ax.has("最近打开") and ax.has(fixture.name), "recent repository row observed")
            require(manifest(fixture) == before, "Source changed during actual open")
            report["observations"].append("verified_fixture_open_recent_row_observed_source_unchanged")
            report["screenshots"].append(ax.screenshot(args.output / "GD010-verified-recent.png"))
            report["fixture_after_sha256"] = manifest_digest(manifest(fixture))
        finally:
            # Only the exact process we launched, not any user process.
            if proc.poll() is None:
                if ax.running is not None:
                    ax.running.terminate()
                else:
                    proc.terminate()
                try:
                    proc.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    proc.terminate()
                    try:
                        proc.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        proc.kill()
                        proc.wait(timeout=5)
            require(manifest(fixture) == before, "Source changed after candidate termination")
    require(sha(args.package) == args.package_sha256 and sha(git) == args.git_sha256
            and manifest_digest(manifest(app, allow_internal_links=True)) == report["installed_bundle_manifest_sha256"],
            "Candidate package, installed bundle or approved Git changed during pilot")
    report["result"] = "diagnostic_pass"


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--package", required=True, type=Path)
    p.add_argument("--package-sha256", required=True)
    p.add_argument("--candidate", required=True)
    p.add_argument("--app", type=Path, default=Path("/Applications/GitDock.app"))
    p.add_argument("--git", required=True, type=Path)
    p.add_argument("--git-sha256", required=True)
    p.add_argument("--output", required=True, type=Path)
    p.add_argument("--isolated-runner", action="store_true")
    args = p.parse_args()
    canonical(args.output, directory=True)
    require(not any(args.output.iterdir()), "Output must be a new empty directory")
    report = {"schema": "gitdock-macos-native-ui-pilot-v1", "scope": "GD010-C partial native diagnostic",
              "platform": platform.system(), "architecture": platform.machine(),
              "result": "blocked_or_failed", "formal_release_approved": False, "release_eligible": False,
              "signature_verified": False, "screenshots": [], "observations": []}
    try:
        pilot(args, report)
    except (PilotError, OSError, ValueError, ImportError, subprocess.SubprocessError) as err:
        # Controlled messages only; do not expose arbitrary environment or UI data.
        report["failure"] = str(err) if isinstance(err, PilotError) else type(err).__name__
    finally:
        with (args.output / "pilot-report.json").open("x", encoding="utf-8") as stream:
            json.dump(report, stream, ensure_ascii=False, indent=2)
    return 0 if report["result"] == "diagnostic_pass" else 1


if __name__ == "__main__":
    raise SystemExit(main())
