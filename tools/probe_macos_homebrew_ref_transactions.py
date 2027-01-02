#!/usr/bin/env python3
"""Separate macOS Homebrew Git diagnostic; never production writer authority.

Reuses the exact disposable native transaction oracles. No repository path,
arbitrary executable, fallback, dependency enrollment, or installation is accepted.
The old xcrun-native runner and report contract are not modified.
"""
import argparse
import contextlib
import hashlib
import json
import os
import pathlib
import platform
import re
import shutil
import secrets
import stat
import subprocess
import sys
import threading

sys.dont_write_bytecode = True
import probe_native_ref_transactions as probe

LOCATOR = pathlib.Path("/opt/homebrew/bin/git")
CELLAR = pathlib.Path("/opt/homebrew/Cellar/git")
ROLE = "darwin_homebrew_native"
CAP = 4096
HEX = re.compile(r"[0-9a-f]{64}")
CANDIDATE = re.compile(r"[0-9a-f]{40}|[0-9a-f]{64}")
RUN = re.compile(r"[1-9][0-9]{0,19}")
VERSION_DIR = re.compile(r"[0-9][A-Za-z0-9._-]{0,79}")


def demand(condition, why):
    if not condition:
        raise probe.ProbeError(why)


def fixed_shape(path):
    """Pure fixed Homebrew Cellar path policy, not a discovery search."""
    try:
        in_cellar = path.relative_to(CELLAR)
    except ValueError:
        return False
    return (path.is_absolute() and len(in_cellar.parts) == 3
            and VERSION_DIR.fullmatch(in_cellar.parts[0]) is not None
            and in_cellar.parts[1:] == ("bin", "git")
            and ".." not in path.parts)


def stamp(metadata):
    return (metadata.st_dev, metadata.st_ino, metadata.st_mode, metadata.st_uid,
            metadata.st_gid, metadata.st_nlink, metadata.st_size,
            metadata.st_mtime_ns, metadata.st_ctime_ns)


def hash_held(fd, expected, prefix=b""):
    demand(stamp(os.fstat(fd)) == expected, "homebrew_held_binary_identity_changed")
    h = hashlib.sha256(prefix)
    remaining = expected[6] - len(prefix)
    demand(0 <= remaining <= 128 * 1024 * 1024, "homebrew_held_binary_bound")
    while remaining:
        part = os.read(fd, min(1024 * 1024, remaining))
        demand(0 < len(part) <= remaining, "homebrew_held_binary_short_read")
        remaining -= len(part)
        h.update(part)
    demand(not os.read(fd, 1) and stamp(os.fstat(fd)) == expected,
           "homebrew_held_binary_identity_changed")
    return h.hexdigest()


def physical_provider():
    # Locate exactly one approved role. No PATH executable is ever substituted.
    # PATH is checked only to correlate the current main-step locator; this
    # cannot retrospectively certify the prior Git/core process.
    demand(platform.system() == "Darwin" and platform.machine().lower() == "arm64",
           "unsupported_actual_platform")
    md = LOCATOR.lstat()
    demand(stat.S_ISLNK(md.st_mode) and md.st_ino != 0,
           "homebrew_locator_not_symlink")
    target = LOCATOR.resolve(strict=True)
    link = os.readlink(LOCATOR)
    literal_target = pathlib.Path(os.path.normpath(os.path.join(str(LOCATOR.parent), link)))
    demand(fixed_shape(target) and target.resolve(strict=True) == target and literal_target == target,
           "homebrew_canonical_layout_unsupported")
    demand(link in (str(target), "../Cellar/git/" + str(target.relative_to(CELLAR))),
           "homebrew_locator_not_direct")
    current_locator = shutil.which("git")
    demand(current_locator is not None and pathlib.Path(current_locator) in (LOCATOR, target)
           and pathlib.Path(current_locator).resolve(strict=True) == target,
           "current_main_locator_mismatch")
    # All complete literal ancestors must be physical directories. Homebrew
    # may be runner-owned; this is a diagnostic identity, never trust enrollment.
    parents = sorted(set(LOCATOR.parents) | set(target.parents), key=str)
    identities = []
    for parent in parents:
        pmd = parent.lstat()
        demand(stat.S_ISDIR(pmd.st_mode) and pmd.st_ino != 0 and not parent.is_symlink()
               and pmd.st_uid in (0, os.getuid()) and not pmd.st_mode & 0o022,
               "homebrew_ancestor_unsafe")
        identities.append((str(parent), pmd.st_dev, pmd.st_ino, pmd.st_mode,
                           pmd.st_uid, pmd.st_gid))
    f = target.lstat()
    f_stamp, alias_stamp = stamp(f), stamp(md)
    demand(stat.S_ISREG(f.st_mode) and f.st_ino != 0 and f.st_uid in (0, os.getuid())
           and not f.st_mode & 0o022 and bool(f.st_mode & 0o111)
           and 32 <= f.st_size <= 128 * 1024 * 1024,
           "homebrew_binary_unsafe")
    # Mach-O 64-bit ARM, not shell, Python, universal shim, or launcher.
    # Open nofollow and read exact header from the same physical identity.
    fd = os.open(target, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    try:
        demand(stamp(os.fstat(fd)) == f_stamp, "homebrew_opened_identity_changed")
        header = os.read(fd, 32)
        demand(len(header) == 32 and header[:8] == b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01"
               and int.from_bytes(header[12:16], "little") == 2,
               "homebrew_not_native_arm64_executable")
        digest = hash_held(fd, f_stamp, header)
        demand(stamp(target.lstat()) == f_stamp, "homebrew_held_path_changed")
        # Independently reopen nofollow and hash the exact same full stamped
        # physical identity while the header/hash descriptor is still held.
        # No claim of loader attestation or atomic execution lifetime.
        second = os.open(target, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
        try:
            demand(hash_held(second, f_stamp) == digest
                   and stamp(os.fstat(fd)) == f_stamp,
                   "homebrew_reopened_digest_mismatch")
        finally:
            os.close(second)
    finally:
        os.close(fd)
    demand(stamp(target.lstat()) == f_stamp and stamp(LOCATOR.lstat()) == alias_stamp
           and LOCATOR.resolve(strict=True) == target and os.readlink(LOCATOR) == link,
           "homebrew_selection_changed")
    for parent, expected in zip(parents, identities):
        pmd = parent.lstat()
        demand((str(parent), pmd.st_dev, pmd.st_ino, pmd.st_mode, pmd.st_uid, pmd.st_gid) == expected,
               "homebrew_ancestor_changed")
    return dict(path=target, digest=digest, file_stamp=f_stamp,
                alias_stamp=alias_stamp, alias_target=link,
                ancestors=tuple(identities))


ORIGIN_DIR = "gitdock-native-ref-diagnostic"
REPORT_NAME = "gitdock-homebrew-ref-primitives.json"


def directory_stamp(md):
    demand(stat.S_ISDIR(md.st_mode) and md.st_ino != 0
           and not getattr(md, "st_file_attributes", 0) & 0x400
           and md.st_uid in (0, os.getuid()) and not md.st_mode & 0o022,
           "runner_temp_directory_unsafe")
    return md.st_dev, md.st_ino, md.st_mode, md.st_uid, md.st_gid


class HeldRunnerTemp:
    """Fixed hosted runner temp only; hold root descriptor through all work."""
    def __init__(self, path):
        self.path = pathlib.Path(path)
        demand(self.path.is_absolute() and self.path != pathlib.Path("/")
               and self.path.resolve(strict=True) == self.path,
               "runner_temp_not_canonical")
        self.chain = self.observe_chain()
        self.fd = os.open(self.path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC)
        try:
            self.verify()
        except BaseException:
            os.close(self.fd)
            raise
    def observe_chain(self):
        return tuple((str(p), directory_stamp(p.lstat()))
                     for p in (*self.path.parents, self.path))
    def verify(self):
        demand(self.observe_chain() == self.chain
               and directory_stamp(os.fstat(self.fd)) == self.chain[-1][1],
               "runner_temp_identity_changed")
    def open_origin(self):
        self.verify()
        before = directory_stamp(os.stat(ORIGIN_DIR, dir_fd=self.fd, follow_symlinks=False))
        fd = os.open(ORIGIN_DIR, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC,
                     dir_fd=self.fd)
        try:
            self.verify_origin(fd, before)
        except BaseException:
            os.close(fd)
            raise
        return fd, before
    def verify_origin(self, fd, expected):
        self.verify()
        demand(directory_stamp(os.fstat(fd)) == expected
               and directory_stamp(os.stat(ORIGIN_DIR, dir_fd=self.fd, follow_symlinks=False)) == expected,
               "origin_directory_identity_changed")
    @contextlib.contextmanager
    def fixture_root(self):
        # Own fresh generated private child under the physically held root.
        # Never delete a possibly replaced pathname: the dedicated hosted
        # runner disposes this tiny inert fixture after the diagnostic.
        self.verify()
        name = "gitdock-homebrew-ref-probe-" + secrets.token_hex(16)
        demand(re.fullmatch(r"gitdock-homebrew-ref-probe-[0-9a-f]{32}", name),
               "fixture_name_invalid")
        os.mkdir(name, mode=0o700, dir_fd=self.fd)
        meta = os.stat(name, dir_fd=self.fd, follow_symlinks=False)
        expected = directory_stamp(meta)
        demand(meta.st_uid == os.getuid() and stat.S_IMODE(meta.st_mode) == 0o700,
               "fixture_directory_not_private")
        held = os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC,
                       dir_fd=self.fd)
        try:
            def verify():
                self.verify()
                demand(directory_stamp(os.fstat(held)) == expected
                       and directory_stamp(os.stat(name, dir_fd=self.fd, follow_symlinks=False)) == expected,
                       "fixture_root_identity_changed")
            verify()
            try:
                yield self.path / name, verify
            finally:
                verify()
        finally:
            os.close(held)
    def require_new_report(self):
        self.verify()
        try:
            os.stat(REPORT_NAME, dir_fd=self.fd, follow_symlinks=False)
        except FileNotFoundError:
            return
        raise probe.ProbeError("report_already_exists")
    def write_report(self, report):
        self.require_new_report()
        # No caller-supplied paths; create only the exact fixed artifact name.
        fd = os.open(REPORT_NAME, os.O_RDWR | os.O_CREAT | os.O_EXCL |
                     os.O_NOFOLLOW | os.O_CLOEXEC, 0o600, dir_fd=self.fd)
        try:
            first = os.fstat(fd)
            demand(stat.S_ISREG(first.st_mode) and first.st_nlink == 1
                   and first.st_ino != 0 and first.st_uid == os.getuid(),
                   "report_file_identity")
            payload = (json.dumps(report, sort_keys=True, indent=2) + "\n").encode("utf-8")
            demand(len(payload) <= 65536, "report_size_bound")
            with os.fdopen(os.dup(fd), "wb") as stream:
                stream.write(payload)
            after = os.fstat(fd)
            expected = stamp(after)
            demand((first.st_dev, first.st_ino) == (after.st_dev, after.st_ino)
                   and after.st_size == len(payload)
                   and expected == stamp(os.stat(REPORT_NAME, dir_fd=self.fd, follow_symlinks=False)),
                   "report_file_identity_changed")
            os.lseek(fd, 0, os.SEEK_SET)
            with os.fdopen(os.dup(fd), "rb") as stream:
                demand(stream.read(len(payload)+1) == payload, "report_held_readback_mismatch")
            demand(stamp(os.fstat(fd)) == expected, "report_held_identity_changed")
            reopened = os.open(REPORT_NAME, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC,
                               dir_fd=self.fd)
            try:
                demand(stamp(os.fstat(reopened)) == expected, "report_reopened_identity_changed")
                with os.fdopen(os.dup(reopened), "rb") as stream:
                    demand(stream.read(len(payload)+1) == payload, "report_reopened_readback_mismatch")
                demand(stamp(os.fstat(reopened)) == expected and stamp(os.fstat(fd)) == expected,
                       "report_reopened_identity_changed")
            finally:
                os.close(reopened)
            demand(stamp(os.stat(REPORT_NAME, dir_fd=self.fd, follow_symlinks=False)) == expected,
                   "report_final_identity_changed")
            self.verify()
        finally:
            os.close(fd)
    def __enter__(self):
        return self
    def __exit__(self, *_):
        os.close(self.fd)


def read_small_json(fd, name):
    demand(name in ("context.json", "primitives.json"), "origin_report_name")
    initial = os.stat(name, dir_fd=fd, follow_symlinks=False)
    demand(stat.S_ISREG(initial.st_mode) and initial.st_nlink == 1 and initial.st_ino != 0
           and not getattr(initial, "st_file_attributes", 0) & 0x400
           and initial.st_uid in (0, os.getuid()) and not initial.st_mode & 0o022
           and 0 < initial.st_size <= 16384, "origin_report_bound")
    held = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC, dir_fd=fd)
    try:
        demand(stamp(os.fstat(held)) == stamp(initial), "origin_report_identity")
        with os.fdopen(os.dup(held), "rb") as stream:
            raw = stream.read(16385)
        demand(len(raw) == initial.st_size and stamp(os.fstat(held)) == stamp(initial),
               "origin_report_drift")
        demand(stamp(os.stat(name, dir_fd=fd, follow_symlinks=False)) == stamp(initial),
               "origin_report_drift")
    finally:
        os.close(held)
    def unique(pairs):
        out = {}
        for k, v in pairs:
            demand(k not in out, "origin_report_duplicate_key")
            out[k] = v
        return out
    return json.loads(raw, object_pairs_hook=unique), hashlib.sha256(raw).hexdigest(), stamp(initial)


def origin_identity(candidate, run, runner):
    fd, origin_stamp = runner.open_origin()
    try:
        context, ch, cs = read_small_json(fd, "context.json")
        runner.verify_origin(fd, origin_stamp)
        old, oh, ps = read_small_json(fd, "primitives.json")
        runner.verify_origin(fd, origin_stamp)
    finally:
        os.close(fd)
    demand(context == dict(candidate=candidate, run_id=run, runner_os="macOS",
                           runner_arch="ARM64", release_eligible=False), "origin_context_mismatch")
    demand(old.get("actual_os") == "Darwin" and old.get("actual_arch") == "arm64"
           and old.get("runner_layout") == "darwin_xcrun_native"
           and isinstance(old.get("git_executable_sha256"), str)
           and HEX.fullmatch(old["git_executable_sha256"]) is not None,
           "origin_apple_role_unavailable")
    flags = ("production_writes_authorized", "platform_writer_verified",
             "dependency_trust_closure_verified", "private_durable_store_verified",
             "installed_package_verified")
    demand(all(old.get(k) is False for k in flags), "origin_scope_mismatch")
    rows = old.get("results")
    expected = [(f, p) for f in ("sha1", "sha256")
                for p in ("create", "rename", "switch", "existing_logs_abort_only")]
    demand(isinstance(rows, list) and len(rows) == 8
           and all(isinstance(r, dict) and r.get("status") in ("passed", "failed") for r in rows)
           and [(r.get("format"), r.get("primitive")) for r in rows] == expected
           and old.get("all_native_primitives_observed") is all(r["status"] == "passed" for r in rows),
           "origin_row_inventory_mismatch")
    return dict(context_sha256=ch, primitives_sha256=oh,
                context_stamp=list(cs), primitives_stamp=list(ps),
                origin_directory_stamp=list(origin_stamp),
                apple_git_sha256=old["git_executable_sha256"])


def classify_stderr(raw, overflow, returncode):
    """Finite enum only; raw stderr and generated paths never leave memory."""
    if overflow:
        return "overflow"
    if not raw:
        return "empty"
    if not isinstance(returncode, int) or returncode <= 0:
        return "unknown"
    try:
        text = raw.decode("ascii")
    except UnicodeError:
        return "unknown"
    # Match only the fixed protocol command, or strict native diagnostic
    # families. Never copy a dynamic substring or treat an ambiguous message
    # as a verified causal diagnosis.
    if "\x00" in text or "\r" in text:
        return "unknown"
    lines = text.strip("\n").split("\n")
    if len(lines) != 1:
        return "unknown"
    line = lines[0]
    if re.fullmatch(r"fatal: unknown command: symref-update(?: [^\r\n]*)?", line):
        return "unknown_symref_update_command"
    if re.fullmatch(r"fatal: cannot lock ref '[^'\r\n]+': [^\r\n]*File exists[^\r\n]*", line):
        return "lock_conflict"
    if re.fullmatch(r"fatal: cannot lock ref '[^'\r\n]+': is at [0-9a-f]{40,64} but expected [0-9a-f]{40,64}", line):
        return "old_target_mismatch"
    return "unknown"


class BoundedDrain:
    def __init__(self, stream):
        self.data = bytearray()
        self.overflow = False
        self.error = False
        def drain():
            try:
                while True:
                    part = os.read(stream.fileno(), 1024)
                    if not part:
                        break
                    left = CAP-len(self.data)
                    self.data.extend(part[:left])
                    if len(part) > left:
                        self.overflow = True
            except (OSError, ValueError):
                self.error = True
        self.thread = threading.Thread(target=drain, daemon=True)
        self.thread.start()
    def finish(self):
        self.thread.join(timeout=probe.WAIT)
        return not self.thread.is_alive() and not self.error


class DiagnosticTransaction(probe.Transaction):
    """Original exact exchange/prepare/finish/cleanup, extra stderr only."""
    def __init__(self, native, root):
        self.native = native
        self.p = subprocess.Popen(native.command(["update-ref", "--stdin"]), cwd=root,
                                  env=native.environment(), stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        self.finished = False
        self.phase = "prepare"
        self.stderr_drain = BoundedDrain(self.p.stderr)
    def prepare(self, actions):
        self.phase = "prepare"
        super().prepare(actions)
        self.phase = "prepared"
    def finish(self, commit):
        self.phase = "commit" if commit else "abort"
        super().finish(commit)
        if commit:
            self.native.commits += 1
        self.phase = "finished"
    def __exit__(self, exc_type, exc, tb):
        before = self.p.poll()
        if exc is not None and before is None:
            # A short bounded wait allows actual EOF/nonzero to be recorded.
            # No command sent, no retry, no other process or fixture touched.
            try:
                before = self.p.wait(timeout=0.25)
            except subprocess.TimeoutExpired:
                before = None
        try:
            super().__exit__(exc_type, exc, tb)
        finally:
            drained = self.stderr_drain.finish()
            # Closing a stream with a live draining thread may itself block.
            if drained:
                self.p.stderr.close()
            self.native.verify()
        if exc is not None and isinstance(exc, probe.ProbeError):
            raw = bytes(self.stderr_drain.data)
            code = (classify_stderr(raw, self.stderr_drain.overflow, before)
                    if drained else "unknown")
            if not hasattr(exc, "diagnostic"):
                exc.diagnostic = dict(phase=self.phase, exit_before_cleanup=before,
                                      cleanup_needed=before is None,
                                      stderr_class=code, stderr_retained_bytes=len(raw),
                                      stderr_overflow=self.stderr_drain.overflow,
                                      drain_complete=drained)
        if not drained:
            raise probe.ProbeError("diagnostic_stderr_drain_failed")


class DiagnosticNative(probe.Native):
    def __init__(self, selected, outer, verify_fixture):
        self.selected = selected
        self.verify_fixture = verify_fixture
        self.commits = 0
        super().__init__(selected["path"], selected["digest"], outer)
    def verify(self):
        self.verify_fixture()
        demand(physical_provider() == self.selected, "homebrew_provider_drift")
        super().verify()
        self.verify_fixture()
    def transaction(self, root):
        return DiagnosticTransaction(self, root)


def base_report(candidate, run, attempt):
    return dict(schema="gitdock-macos-homebrew-native-ref-diagnostic-v1",
                candidate=candidate, run_id=run, run_attempt=attempt,
                actual_os=platform.system(), actual_arch=platform.machine(), runner_layout=ROLE, scope="native_disposable_ref_transaction_primitives_only",
                diagnostic_only=True, product_acceptance=False, release_eligible=False,
                production_writes_authorized=False,
                platform_writer_verified=False, dependency_trust_closure_verified=False,
                private_durable_store_verified=False, installed_package_verified=False,
                all_native_primitives_observed=False, results=[])


def run_cases(report, selected, origin, source, runner):
    demand(selected["digest"] != origin["apple_git_sha256"], "provider_not_distinct_from_apple")
    report["original_apple_diagnostic"] = origin
    report["git_executable_sha256"] = selected["digest"]
    report["git_executable_role_path"] = str(selected["path"])
    report["git_executable_hard_link_count"] = selected["file_stamp"][5]
    report["git_executable_stamp"] = list(selected["file_stamp"])
    report["locator_stamp"] = list(selected["alias_stamp"])
    report["locator_direct"] = True
    report["current_main_locator_same_file"] = True
    report["original_fixture_script_sha256"] = source
    with runner.fixture_root() as (outer, verify_fixture):
        report["fixture_root_bound"] = True
        native = DiagnosticNative(selected, outer, verify_fixture)
        version = native.run(outer, "--version").decode("ascii").strip()
        demand(re.fullmatch(r"git version [0-9][A-Za-z0-9.() +_-]{0,80}", version) is not None,
               "invalid_native_version")
        report["git_version"] = version
        alias = outer / "CaseProbe"
        alias.write_bytes(b"case\n")
        report["filesystem_case_insensitive_probe"] = (outer / "caseprobe").exists()
        report["ordinary_casefold_collision_policy_required"] = True
        for fmt in ("sha1", "sha256"):
            for operation in ("create", "rename", "switch", "existing_logs_abort_only"):
                row = dict(format=fmt, primitive=operation, status="failed")
                native.commits = 0
                root, baseline = None, None
                try:
                    root, oid, alt = probe.fixture(native, f"{fmt}-{operation}", fmt,
                                                    logs=operation == "existing_logs_abort_only")
                    baseline = probe.image(root)
                    if operation in ("create", "rename"):
                        probe.create_or_rename(native, root, oid, alt, operation == "rename")
                    elif operation == "switch":
                        probe.same_tip_switch(native, root, oid, alt)
                    else:
                        probe.existing_logs_abort_only(native, root, oid, alt)
                    row["status"] = "passed"
                except Exception as exc:
                    # Never output arbitrary exception strings, native paths or stderr.
                    row["failure"] = "native_fixture_rejected"
                    diagnostic = getattr(exc, "diagnostic", None)
                    if isinstance(diagnostic, dict):
                        row["transaction"] = diagnostic
                        if (operation == "switch" and diagnostic["phase"] == "prepare"
                                and native.commits == 0 and root is not None and baseline is not None):
                            try:
                                probe.exact_image(root, baseline)
                            except Exception:
                                row["first_prepare_fixture_unchanged"] = False
                            else:
                                row["first_prepare_fixture_unchanged"] = True
                report["results"].append(row)
                native.verify()
    demand(physical_provider() == selected, "homebrew_provider_drift")
    report["all_native_primitives_observed"] = (len(report["results"]) == 8
                                                and all(r["status"] == "passed" for r in report["results"]))


# Fixed, non-sensitive reason tokens for the independent diagnostic only.
# Never serialize an exception, its arbitrary arguments, or an OS path.
FAILURE_GUARD_CODES = frozenset((
    "homebrew_held_binary_identity_changed", "homebrew_held_binary_bound",
    "homebrew_held_binary_short_read", "unsupported_actual_platform",
    "homebrew_locator_not_symlink", "homebrew_canonical_layout_unsupported",
    "homebrew_locator_not_direct", "current_main_locator_mismatch",
    "homebrew_ancestor_unsafe", "homebrew_binary_unsafe",
    "homebrew_opened_identity_changed", "homebrew_not_native_arm64_executable",
    "homebrew_held_path_changed", "homebrew_reopened_digest_mismatch",
    "homebrew_selection_changed", "homebrew_ancestor_changed",
    "runner_temp_directory_unsafe", "runner_temp_identity_changed",
    "origin_directory_identity_changed", "origin_report_name",
    "origin_report_bound", "origin_report_identity", "origin_report_drift",
    "origin_report_duplicate_key", "origin_context_mismatch",
    "origin_apple_role_unavailable", "origin_scope_mismatch",
    "origin_row_inventory_mismatch", "homebrew_provider_drift",
    "provider_not_distinct_from_apple", "original_fixture_script_changed",
    "fixture_name_invalid", "fixture_directory_not_private",
    "fixture_root_identity_changed", "invalid_native_version",
))


def failure_class(exc):
    if (type(exc) is probe.ProbeError and len(exc.args) == 1
            and type(exc.args[0]) is str and exc.args[0] in FAILURE_GUARD_CODES):
        return exc.args[0]
    if isinstance(exc, FileNotFoundError):
        return "filesystem_missing"
    if isinstance(exc, PermissionError):
        return "filesystem_permission_denied"
    if isinstance(exc, OSError):
        return "filesystem_or_process_error"
    if isinstance(exc, (ValueError, KeyError, TypeError)):
        return "data_or_runtime_rejected"
    if isinstance(exc, subprocess.TimeoutExpired):
        return "native_timeout"
    return "unknown_rejection"


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    p.parse_args(argv)  # no caller-supplied executable, repo, report, or temp path
    candidate = os.environ.get("VERIFIED_COMMIT", "")
    run = os.environ.get("GITHUB_RUN_ID", "")
    attempt = os.environ.get("GITHUB_RUN_ATTEMPT", "")
    if not (CANDIDATE.fullmatch(candidate) and RUN.fullmatch(run) and RUN.fullmatch(attempt)):
        print("macOS Homebrew diagnostic event identity refused", file=sys.stderr)
        return 2
    report = base_report(candidate, run, attempt)
    try:
        with HeldRunnerTemp(os.environ["RUNNER_TEMP"]) as runner:
            runner.require_new_report()
            stage = "origin_identity"
            try:
                origin = origin_identity(candidate, run, runner)
                stage = "provider_selection"
                selected = physical_provider()
                stage = "fixture_source_identity"
                source = probe.digest_file(pathlib.Path(probe.__file__).resolve(strict=True))
                demand(source == "2bc7995218580bdecedb80cdb760e2902ea4824c64af77a945319cdfbeb04519",
                       "original_fixture_script_changed")
                stage = "runner_identity_recheck"
                runner.verify()
                stage = "native_cases"
                run_cases(report, selected, origin, source, runner)
                stage = "origin_identity_recheck"
                demand(origin_identity(candidate, run, runner) == origin,
                       "origin_report_drift")
            except Exception as exc:
                # This may include a late identity failure: never retain green credit.
                report["all_native_primitives_observed"] = False
                report["diagnostic_failed"] = True
                report["diagnostic_failure_stage"] = stage
                report["diagnostic_failure_class"] = failure_class(exc)
            runner.write_report(report)
    except Exception:
        # Unsafe or changed runner temp / existing artifact: no alternate path,
        # no untrusted exception string, no retained passing outcome.
        print("macOS Homebrew diagnostic runner-temp/report identity refused", file=sys.stderr)
        return 2
    # Fixed receipt only after held/reopened CREATE_NEW file readback. No raw
    # report/path output is used as a workflow authorization token.
    rc = 0 if report["all_native_primitives_observed"] else 1
    print(f"macOS Homebrew diagnostic report bound; actual diagnostic exit={rc}; no production authority.")
    return rc


if __name__ == "__main__":
    raise SystemExit(main())
