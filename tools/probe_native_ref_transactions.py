#!/usr/bin/env python3
"""Actual, disposable native Git files-backend protocol probe.

This is NOT a production writer, installed acceptance, executable enrollment,
ACL/volume identity certificate, or runtime enable switch. It accepts no repo
path. Each transaction only addresses a newly created temporary fixture.
"""
import argparse
import hashlib
import json
import os
import pathlib
import platform
import queue
import re
import stat
import subprocess
import tempfile
import threading

WAIT = 12
OID = re.compile(r"^(?:[0-9a-f]{40}|[0-9a-f]{64})$")
SHA = re.compile(r"^[0-9a-f]{64}$")


class ProbeError(RuntimeError):
    pass


def demand(condition, why):
    if not condition:
        raise ProbeError(why)


def regular_stamp(path, single_link=True):
    s = path.lstat()
    demand(stat.S_ISREG(s.st_mode) and not path.is_symlink()
           and not getattr(s, "st_file_attributes", 0) & 0x400
           and (s.st_nlink == 1 if single_link else s.st_nlink >= 1) and s.st_ino != 0, "non-regular, linked or reparse file")
    return s.st_dev, s.st_ino, s.st_size, s.st_mtime_ns


def digest_file(path, expected=None, single_link=True):
    before = regular_stamp(path, single_link)
    demand(before[2] <= 128 * 1024 * 1024, "file exceeds probe limit")
    h = hashlib.sha256()
    with path.open("rb") as f:
        actual = os.fstat(f.fileno())
        demand((actual.st_dev, actual.st_ino, actual.st_size, actual.st_mtime_ns) == before,
               "opened identity differs")
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    demand(regular_stamp(path, single_link) == before, "file changed during observation")
    sha = h.hexdigest()
    if expected is not None:
        demand(sha == expected, "explicit Git executable digest mismatch")
    return sha


def image(root, excluded=()):
    excluded = set(excluded)
    result = {}
    for path in sorted(root.rglob("*"), key=lambda p: p.relative_to(root).as_posix()):
        key = path.relative_to(root).as_posix()
        if key in excluded:
            continue
        md = path.lstat()
        demand(not path.is_symlink() and not getattr(md, "st_file_attributes", 0) & 0x400
               and md.st_ino != 0, "fixture link/reparse or missing identity")
        if stat.S_ISDIR(md.st_mode):
            # Native lock publication changes directory times normally.
            result[key] = ("dir", md.st_dev, md.st_ino, stat.S_IMODE(md.st_mode))
        else:
            result[key] = ("file", regular_stamp(path), stat.S_IMODE(md.st_mode), digest_file(path))
    return result


def exact_image(root, baseline, excluded=()):
    demand(image(root, excluded) == baseline, "unexpected exact fixture image delta")


class Native:
    def __init__(self, executable, digest, outer):
        self.exe = executable
        self.digest = digest
        self.outer = outer
        self.home = outer / "isolated home"
        self.home.mkdir()
        self.hooks = outer / "empty hooks"
        self.hooks.mkdir()
        self.tmp = outer / "isolated tmp"
        self.tmp.mkdir()
        self.verify()

    def verify(self):
        demand(self.exe.is_absolute() and self.exe.resolve(strict=True) == self.exe,
               "Git path must be canonical exact file")
        # Some actual Git distributions hard-link the native executable to
        # built-in command names. This fixture reports that count and hashes
        # the explicit binary before/after each use. This is NOT an enrolled
        # immutable dependency closure or production permission.
        digest_file(self.exe, self.digest, single_link=False)

    def environment(self):
        # Only this fixture's private HOME/config/temp and fixed local native
        # runtime directories. This is not dependency-loader attestation.
        env = {
            "HOME": str(self.home), "USERPROFILE": str(self.home),
            "XDG_CONFIG_HOME": str(self.home), "TMP": str(self.tmp),
            "TEMP": str(self.tmp), "TMPDIR": str(self.tmp),
            "LC_ALL": "C", "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_CONFIG_GLOBAL": "NUL" if os.name == "nt" else "/dev/null",
            "GIT_CONFIG_SYSTEM": "NUL" if os.name == "nt" else "/dev/null",
            "GIT_ATTR_NOSYSTEM": "1", "GIT_TERMINAL_PROMPT": "0",
            "GIT_OPTIONAL_LOCKS": "0", "GIT_ALLOW_PROTOCOL": "",
            "GIT_NO_LAZY_FETCH": "1", "GIT_PROTOCOL_FROM_USER": "0",
        }
        if os.name == "nt":
            # Git for Windows built-ins need the native runtime location, not
            # the ambient user's PATH. This probe does not attest any DLL.
            for name in ("SystemRoot", "WINDIR", "COMSPEC", "PATHEXT"):
                if name in os.environ:
                    env[name] = os.environ[name]
            system = pathlib.Path(env.get("SystemRoot", r"C:\Windows")) / "System32"
            paths = [self.exe.parent, system]
            if self.exe.parent.name.lower() == "bin" and self.exe.parent.parent.name.lower() in ("mingw64", "mingw32", "ucrt64", "clangarm64"):
                paths.insert(1, self.exe.parent.parent.parent / "usr" / "bin")
        else:
            paths = [self.exe.parent, pathlib.Path("/usr/bin"), pathlib.Path("/bin")]
        env["PATH"] = os.pathsep.join(str(p) for p in paths)
        return env

    def command(self, args):
        self.verify()
        return [
            str(self.exe), "--no-pager", "--no-replace-objects",
            "-c", "maintenance.auto=false", "-c", "gc.auto=0",
            "-c", "core.logAllRefUpdates=false", "-c", "core.autocrlf=false",
            "-c", "core.fsmonitor=false", "-c", "commit.gpgsign=false",
            "-c", "core.filesRefLockTimeout=100",
            "-c", f"core.hooksPath={self.hooks}",
            "-c", "user.name=Portable Fixture", "-c", "user.email=fixture@example.invalid",
            *args,
        ]

    def run(self, root, *args, input=None, expect_failure=False):
        out = subprocess.run(self.command(args), cwd=root, env=self.environment(),
                             input=input, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                             timeout=WAIT, check=False)
        self.verify()
        demand((out.returncode != 0) == expect_failure,
               f"unexpected native exit for {args[0]}: {out.returncode}")
        return out.stdout

    def transaction(self, root):
        return Transaction(self, root)


class Transaction:
    def __init__(self, native, root):
        self.native = native
        self.p = subprocess.Popen(native.command(["update-ref", "--stdin"]), cwd=root,
                                  env=native.environment(), stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.finished = False

    def exchange(self, command, expected):
        # Windows anonymous pipes are not select()-able. A bounded helper
        # reads exact bytes and the owning process is terminated on timeout.
        q = queue.Queue(maxsize=1)
        def reader():
            try:
                q.put(self.p.stdout.read(len(expected)))
            except Exception as exc:
                q.put(exc)
        threading.Thread(target=reader, daemon=True).start()
        self.p.stdin.write(command.encode("ascii"))
        self.p.stdin.flush()
        try:
            out = q.get(timeout=WAIT)
        except queue.Empty:
            raise ProbeError("native transaction response timeout") from None
        demand(out == expected, f"unexpected exact native protocol response for {command.splitlines()[-1]}")

    def prepare(self, actions):
        self.exchange("start\n" + actions + "prepare\n", b"start: ok\nprepare: ok\n")

    def finish(self, commit):
        action = "commit" if commit else "abort"
        self.exchange(action + "\n", (action + ": ok\n").encode("ascii"))
        self.p.stdin.close()
        demand(self.p.wait(timeout=WAIT) == 0, "transaction process did not exit successfully")
        self.finished = True
        self.native.verify()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        if not self.finished:
            self.p.kill() if self.p.poll() is None else None
            self.p.wait(timeout=WAIT)
        self.p.stdout.close()
        if not self.p.stdin.closed:
            self.p.stdin.close()


class IndexLeaseFixture:
    """Only disposable fixture lock ownership, not production Windows handle lease."""
    key = ".git/index.lock"

    def __init__(self, root):
        self.path = root / self.key
        self.f = None

    def __enter__(self):
        self.f = self.path.open("xb")
        self.stamp = regular_stamp(self.path)
        self.verify()
        return self

    def verify(self):
        demand(self.stamp == regular_stamp(self.path) and self.path.read_bytes() == b"",
               "index lease changed")
        md = os.fstat(self.f.fileno())
        demand((md.st_dev, md.st_ino, md.st_size, md.st_mtime_ns) == self.stamp,
               "index lease handle differs")

    def __exit__(self, *_):
        self.verify()
        self.f.close()
        # Closing an empty CREATE_NEW handle can finalize the OS timestamp;
        # the owned fixture lock must still be the exact empty physical file.
        demand(regular_stamp(self.path)[:3] == self.stamp[:3] and self.path.read_bytes() == b"", "index lease path replaced")
        self.path.unlink()


def lock_stamps(root, paths):
    return {path: regular_stamp(root / path) for path in paths}


def fixture(native, name, fmt, logs=False):
    root = native.outer / name
    root.mkdir()
    native.run(root, "init", "-q", "--template=", "-b", "main", f"--object-format={fmt}")
    (root / "focus.txt").write_bytes(b"original\n")
    native.run(root, "add", "--", "focus.txt")
    native.run(root, "-c", f"core.logAllRefUpdates={str(logs).lower()}", "commit", "-qm", "original")
    oid = native.run(root, "rev-parse", "HEAD").decode("ascii").strip()
    demand(OID.fullmatch(oid) is not None and len(oid) == (40 if fmt == "sha1" else 64), "unexpected object format")
    native.run(root, "-c", f"core.logAllRefUpdates={str(logs).lower()}", "update-ref",
               "refs/heads/other", oid, "0" * len(oid))
    tree = native.run(root, "rev-parse", "HEAD^{tree}").decode("ascii").strip()
    alt = native.run(root, "commit-tree", tree, "-p", oid, "-m", "alternate").decode("ascii").strip()
    demand(alt != oid and OID.fullmatch(alt), "alternate commit is invalid")
    (root / "focus.txt").write_bytes(b"staged\n")
    native.run(root, "add", "--", "focus.txt")
    (root / "focus.txt").write_bytes(b"independent live\n")
    (root / "untracked.txt").write_bytes(b"retain\n")
    if not logs:
        demand(not (root / ".git/logs/HEAD").exists()
               and not (root / ".git/logs/refs/heads/main").exists()
               and not (root / ".git/logs/refs/heads/other").exists(), "unexpected preexisting fixture logs")
    return root, oid, alt


def verify_main_guard(native, root, oid, alt, baseline, lease, guard):
    paths = [".git/HEAD.lock", ".git/refs/heads/main.lock"]
    guard.prepare(f"option no-deref\nverify refs/heads/main {oid}\n")
    stamps = lock_stamps(root, paths)
    exact_image(root, baseline, [lease.key, *paths])
    # Cooperating real native attempts must not move main or change index.
    native.run(root, "update-ref", "refs/heads/main", alt, oid, expect_failure=True)
    native.run(root, "add", "--", "focus.txt", expect_failure=True)
    demand(lock_stamps(root, paths) == stamps, "native main guard lock identities changed")
    lease.verify()
    exact_image(root, baseline, [lease.key, *paths])
    return paths, stamps


def portable_leaf_fixture(name, existing):
    # Fixture-only demonstration of policy that is REQUIRED above native
    # CAS: case aliases and Windows reserved leaves must be refused even
    # when native Git on a case-sensitive test volume would accept them.
    folded = name.lower()
    devices = {"con", "prn", "aux", "nul", *[f"com{i}" for i in range(1, 10)], *[f"lpt{i}" for i in range(1, 10)]}
    return (bool(re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9._-]{0,79}", name))
            and ".." not in name and not name.endswith(".")
            and not folded.endswith(".lock") and folded not in {"head", "main"}
            and folded.split(".", 1)[0] not in devices
            and folded not in {v.lower() for v in existing})


def foreign_lock_refused(native, root, oid, final):
    # Explicitly create only our disposable synthetic foreign lock; native
    # Git must preserve exact bytes and identity, not take over or delete it.
    for relative, command in [
        (".git/refs/heads/foreign.lock", f"create refs/heads/foreign {oid}"),
        (".git/HEAD.lock", f"verify refs/heads/main {oid}"),
    ]:
        path = root / relative
        with path.open("xb") as f:
            f.write(b"synthetic foreign lock\n")
        owned = regular_stamp(path)
        frozen = image(root)
        native.run(root, "update-ref", "--stdin",
                   input=f"start\noption no-deref\n{command}\nprepare\nabort\n".encode("ascii"),
                   expect_failure=True)
        exact_image(root, frozen)
        demand(regular_stamp(path) == owned and path.read_bytes() == b"synthetic foreign lock\n",
               "foreign lock identity/content not preserved")
        path.unlink()  # only the exact synthetic fixture lock we created
        exact_image(root, final)


def create_or_rename(native, root, oid, alt, rename):
    baseline = image(root)
    new = ".git/refs/heads/new"
    old = ".git/refs/heads/other"
    new_path = root / new
    demand(not new_path.exists() and portable_leaf_fixture("new", ("main", "other")),
           "new ref unexpectedly exists or invalid")
    for rejected in ("MAIN", "OTHER", "NUL", "CON.txt", "LPT1", "path:ads", "topic.", "topic.lock"):
        demand(not portable_leaf_fixture(rejected, ("main", "other")), "portable fixture leaf policy collision")
    # First exercise the exact same prepare and abort, then a fresh commit.
    for do_commit in (False, True):
        with IndexLeaseFixture(root) as lease, native.transaction(root) as guard:
            guard_paths, guards = verify_main_guard(native, root, oid, alt, baseline, lease, guard)
            subject_paths = [".git/refs/heads/new.lock"]
            actions = f"option no-deref\ncreate refs/heads/new {oid}\n"
            if rename:
                subject_paths += [".git/refs/heads/other.lock", ".git/packed-refs.lock"]
                actions += f"option no-deref\ndelete refs/heads/other {oid}\n"
            with native.transaction(root) as subject:
                subject.prepare(actions)
                locks = lock_stamps(root, subject_paths)
                expected_exclusions = [lease.key, *guard_paths, *subject_paths]
                exact_image(root, baseline, expected_exclusions)
                native.run(root, "update-ref", "refs/heads/new", alt, expect_failure=True)
                if rename:
                    native.run(root, "update-ref", "refs/heads/other", alt, oid, expect_failure=True)
                demand(lock_stamps(root, subject_paths) == locks and lock_stamps(root, guard_paths) == guards,
                       "prepared lock identities changed")
                exact_image(root, baseline, expected_exclusions)
                lease.verify()
                subject.finish(do_commit)
                demand(lock_stamps(root, guard_paths) == guards, "verify-main guard released early")
            guard.finish(False)  # verify-only transaction is NEVER committed
        if not do_commit:
            exact_image(root, baseline)
            continue
        after = image(root)
        expected = baseline.copy()
        if rename:
            expected.pop(old)
        demand(new_path.read_bytes() == (oid + "\n").encode("ascii"), "new ref readback differs")
        demand(regular_stamp(new_path)[:2] == locks[subject_paths[0]][:2], "new ref not published from prepared lock")
        expected[new] = after[new]
        demand(after == expected, "branch operation changed collateral source bytes/paths")
    # Actual native duplicate create and expected-old mismatch refuse, with
    # the original negative result compared against the complete final image.
    final = image(root)
    native.run(root, "update-ref", "--stdin", input=f"start\noption no-deref\ncreate refs/heads/new {alt}\nprepare\ncommit\n".encode("ascii"), expect_failure=True)
    native.run(root, "update-ref", "--stdin", input=f"start\noption no-deref\nverify refs/heads/main {alt}\nprepare\nabort\n".encode("ascii"), expect_failure=True)
    exact_image(root, final)
    foreign_lock_refused(native, root, oid, final)


def same_tip_switch(native, root, oid, alt):
    baseline = image(root)
    locks = [".git/HEAD.lock", ".git/refs/heads/other.lock"]
    actions = f"option no-deref\nverify refs/heads/other {oid}\noption no-deref\nsymref-update HEAD refs/heads/other ref refs/heads/main\n"
    for do_commit in (False, True):
        with IndexLeaseFixture(root) as lease, native.transaction(root) as tx:
            tx.prepare(actions)
            stamps = lock_stamps(root, locks)
            exact_image(root, baseline, [lease.key, *locks])
            # Exact symbolic old-target CAS plus native target lock. Verify
            # actual cooperating writers are excluded by the native HEAD lock.
            native.run(root, "update-ref", "refs/heads/main", alt, oid, expect_failure=True)
            native.run(root, "update-ref", "refs/heads/other", alt, oid, expect_failure=True)
            native.run(root, "add", "--", "focus.txt", expect_failure=True)
            demand(lock_stamps(root, locks) == stamps, "same-tip locks changed")
            lease.verify()
            exact_image(root, baseline, [lease.key, *locks])
            tx.finish(do_commit)
        if not do_commit:
            exact_image(root, baseline)
            continue
        head = root / ".git/HEAD"
        demand(head.read_bytes() == b"ref: refs/heads/other\n", "symbolic HEAD readback differs")
        demand(regular_stamp(head)[:2] == stamps[locks[0]][:2], "HEAD not published from prepared lock")
        after = image(root)
        expected = baseline.copy()
        expected[".git/HEAD"] = after[".git/HEAD"]
        demand(after == expected, "same-tip switch changed collateral source state")
    final = image(root)
    native.run(root, "update-ref", "--stdin", input=(
        f"start\noption no-deref\nverify refs/heads/main {oid}\n"
        "option no-deref\nsymref-update HEAD refs/heads/main ref refs/heads/main\nprepare\ncommit\n"
    ).encode("ascii"), expect_failure=True)
    exact_image(root, final)


def existing_logs_abort_only(native, root, oid, alt):
    demand((root / ".git/logs/HEAD").is_file() and (root / ".git/logs/refs/heads/main").is_file(),
           "diagnostic fixture must contain real existing logs")
    baseline = image(root)
    with IndexLeaseFixture(root) as lease, native.transaction(root) as guard:
        verify_main_guard(native, root, oid, alt, baseline, lease, guard)
        guard.finish(False)
    exact_image(root, baseline)
    # This is a diagnostic only: current strict ordinary product policy
    # rejects existing logs before any publication. Never commit verify-main.


def execute(args):
    executable = pathlib.Path(args.git_executable)
    digest = args.git_sha256
    demand(SHA.fullmatch(digest) is not None, "Git SHA-256 must be exact lowercase hex")
    report = {
        "scope": "native_disposable_ref_transaction_primitives_only",
        "actual_os": platform.system(), "actual_arch": platform.machine(),
        "git_executable_sha256": digest,
        "runner_layout": args.runner_layout,
        "production_writes_authorized": False,
        "platform_writer_verified": False,
        "dependency_trust_closure_verified": False,
        "private_durable_store_verified": False,
        "installed_package_verified": False,
        "results": [],
    }
    with tempfile.TemporaryDirectory(prefix="gitdock-native-ref-probe-") as directory:
        outer = pathlib.Path(directory).resolve(strict=True)
        native = Native(executable, digest, outer)
        version = native.run(outer, "--version").decode("ascii").strip()
        demand(version.startswith("git version "), "not a native Git version")
        report["git_version"] = version
        report["git_executable_hard_link_count"] = executable.lstat().st_nlink
        alias = outer / "CaseProbe"
        alias.write_bytes(b"case\n")
        report["filesystem_case_insensitive_probe"] = (outer / "caseprobe").exists()
        # Product policy must reject case aliases independent of filesystem.
        report["ordinary_casefold_collision_policy_required"] = True
        for fmt in ("sha1", "sha256"):
            for operation in ("create", "rename", "switch", "existing_logs_abort_only"):
                name = f"{fmt}-{operation}"
                try:
                    root, oid, alt = fixture(native, name, fmt, logs=operation=="existing_logs_abort_only")
                    if operation in ("create", "rename"):
                        create_or_rename(native, root, oid, alt, operation=="rename")
                    elif operation == "switch":
                        same_tip_switch(native, root, oid, alt)
                    else:
                        existing_logs_abort_only(native, root, oid, alt)
                    report["results"].append({"format": fmt, "primitive": operation, "status": "passed"})
                except Exception as exc:
                    # Only fixed generated fixtures: no original repository
                    # paths, content, reflogs, credentials or external output.
                    report["results"].append({"format": fmt, "primitive": operation,
                                              "status": "failed", "reason": str(exc) if isinstance(exc, ProbeError) else type(exc).__name__})
        native.verify()
    report["all_native_primitives_observed"] = len(report["results"]) == 8 and all(r["status"] == "passed" for r in report["results"])
    return report


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--git-executable", required=True, help="explicit canonical real native test executable")
    p.add_argument("--git-sha256", required=True, help="independently selected exact test binary digest")
    p.add_argument("--report", required=True, help="new JSON report path (never an existing file)")
    runtimes=("mingw64","mingw32","ucrt64","clangarm64")
    layouts=["linux_canonical_native","darwin_xcrun_native","explicit_exact_executable"]
    layouts += [prefix+runtime for prefix in ("windows_native_","windows_cmd_launcher_","windows_root_bin_launcher_")
                for runtime in runtimes]
    p.add_argument("--runner-layout",choices=layouts,default="explicit_exact_executable")
    args = p.parse_args()
    target = pathlib.Path(args.report)
    demand(target.is_absolute() and not target.exists() and not target.is_symlink(), "report must be new absolute path")
    try:
        result = execute(args)
    except Exception as exc:
        result = {"scope": "native_disposable_ref_transaction_primitives_only",
                  "actual_os": platform.system(), "all_native_primitives_observed": False,
                  "runner_layout": args.runner_layout,
                  "production_writes_authorized": False, "platform_writer_verified": False,
                  "dependency_trust_closure_verified": False, "private_durable_store_verified": False,
                  "installed_package_verified": False,
                  "failure": str(exc) if isinstance(exc, ProbeError) else type(exc).__name__}
    with target.open("x", encoding="utf-8") as out:
        json.dump(result, out, indent=2, sort_keys=True)
        out.write("\n")
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0 if result["all_native_primitives_observed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
