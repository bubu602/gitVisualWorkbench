"""Build a disposable Linux Git with independently pinned system paths.

Input is the *uncompressed* Git 2.56.1 release tar verified against the
release signature. The expected source digest is pinned below. The resulting
binary and its installation paths are only test evidence for this build.
"""

import argparse
from dataclasses import dataclass
import hashlib
import os
from pathlib import Path
import selectors
import shutil
import subprocess
import tarfile
import tempfile
import time

from verify_staged_isolation import file_snapshot

SOURCE_SHA256 = "8e444d00f44965089dacdbac48a3768a8bf19850d198270f46559dc0309fc9ce"
SOURCE_BYTES = 54_364_160


def extract_verified_source(archive, root):
    # Verify the fixture-owned copy so extraction never reopens mutable input.
    verified = root / "git-source.tar"
    digest = hashlib.sha256()
    total = 0
    with archive.open("rb") as source, verified.open("xb") as destination:
        while block := source.read(64 * 1024):
            total += len(block)
            if total > SOURCE_BYTES:
                raise ValueError("unexpected Git source archive size")
            digest.update(block)
            destination.write(block)
    if total != SOURCE_BYTES or digest.hexdigest() != SOURCE_SHA256:
        raise ValueError("Git source archive does not match the pinned release")
    with tarfile.open(verified, "r:") as tar:
        tar.extractall(root, filter="data")


def build_fixture(archive, root, *, relocatable=False):
    extract_verified_source(archive, root)
    build = root / "git-2.56.1"
    install = root / "install"
    binary = install / "bin/git"
    config_dir = root / "fixed-system-config" if relocatable else install / "system-config"
    config = config_dir / "gitconfig"
    attributes = install / "system-attributes/gitattributes"
    runtime_flags = (["RUNTIME_PREFIX=1", "PROCFS_EXECUTABLE_PATH=/proc/self/exe", "NO_PERL=1"]
                     if relocatable else ["RUNTIME_PREFIX="])
    attributes_argument = attributes.relative_to(install) if relocatable else attributes
    home = root / "home"
    repo = root / "repo"
    scratch = root / "scratch"
    for directory in (binary.parent, config.parent, attributes.parent, home, repo, scratch):
        directory.mkdir(parents=True)
    env = {"HOME": str(home), "PATH": os.defpath, "LC_ALL": "C", "TMPDIR": str(scratch)}
    with (root / "build.log").open("w+") as log:
        try:
            subprocess.run(
                ["make", f"-j{min(os.cpu_count() or 1, 6)}", f"prefix={install}",
                 f"ETC_GITCONFIG={config}", f"ETC_GITATTRIBUTES={attributes_argument}", *runtime_flags,
                 "NO_RUST=1", "NO_GETTEXT=1", "NO_CURL=1", "NO_EXPAT=1", "NO_OPENSSL=1",
                 "NO_ICONV=1", "CFLAGS=-O0", "LDFLAGS=-static", "git"],
                cwd=build, env=env, stdout=log, stderr=subprocess.STDOUT, check=True, timeout=240,
            )
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
            log.flush()
            log.seek(max(0, log.tell() - 12_000))
            print(log.read())
            raise

    shutil.copyfile(build / "git", binary)
    binary.chmod(0o555)
    assert binary.stat().st_nlink == 1
    for flag, forbidden in (("-lW", b"INTERP"), ("-dW", b"NEEDED")):
        metadata = subprocess.run(
            ["readelf", flag, str(binary)], env=env, capture_output=True, check=True, timeout=10
        ).stdout
        assert forbidden not in metadata
    with binary.open("rb") as stream:
        fingerprint = hashlib.file_digest(stream, "sha256").hexdigest()
    return binary, config, attributes, repo, env, fingerprint


def verify_source_transition(command, cwd, env, source, data):
    """Install a fixture-owned source only after a Rust continuation succeeds."""
    ready = b"GITDOCK_FIXTURE_READY_FOR_SOURCE_CHANGE"
    deadline = time.monotonic() + 75
    before = bytearray()
    # Stderr goes to a file so verbose failure output cannot block the barrier.
    with tempfile.TemporaryFile(dir=env["TMPDIR"]) as errors, subprocess.Popen(
        command, cwd=cwd, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=errors,
    ) as child:
        try:
            with selectors.DefaultSelector() as selector:
                selector.register(child.stdout, selectors.EVENT_READ)
                while ready not in before:
                    if not selector.select(max(0, deadline - time.monotonic())):
                        raise TimeoutError("attested preview never reached its ready phase")
                    block = os.read(child.stdout.fileno(), 4096)
                    if not block:
                        raise RuntimeError(f"attested fixture exited before ready: {before!r}")
                    before.extend(block)
                    if len(before) > 65536:
                        raise RuntimeError("attested fixture startup output exceeded its budget")
            with source.open("xb") as control:
                control.write(data)
            try:
                output, _ = child.communicate(b"source changed\n", timeout=max(0.1, deadline - time.monotonic()))
            finally:
                source.unlink()
            errors.seek(0)
            return subprocess.CompletedProcess(command, child.returncode, bytes(before) + output, errors.read())
        finally:
            if child.poll() is None:
                child.kill()
                child.wait()


@dataclass(frozen=True)
class FixtureLayout:
    executable: Path
    digest: str
    config: Path
    attributes: Path


def run_core_case(core_test, repo, env, layout, mode, *, actual_binary=None, transition=None):
    executable = actual_binary or layout.executable
    # Observe the repository, actual installation and both literal source
    # directories. No path from the machine's Git configuration enters here.
    scopes = {repo, executable.parents[1], layout.config.parent, layout.attributes.parent}
    before = {path: file_snapshot(path) for path in scopes}
    command = [str(core_test), "--ignored", "--exact", "--nocapture",
               "git::tests::attested_worktree_preview_from_static_build"]
    test_env = {**env, "GITDOCK_FIXTURE_EXECUTABLE": str(executable),
                "GITDOCK_FIXTURE_ATTESTED_PATH": str(layout.executable),
                "GITDOCK_FIXTURE_DIGEST": layout.digest,
                "GITDOCK_FIXTURE_SYSTEM_CONFIG": str(layout.config),
                "GITDOCK_FIXTURE_SYSTEM_ATTRIBUTES": str(layout.attributes),
                "GITDOCK_FIXTURE_MODE": mode}
    if transition is None:
        result = subprocess.run(command, cwd=repo, env=test_env, capture_output=True, timeout=75)
    else:
        result = verify_source_transition(command, repo, test_env, *transition)
    print(result.stdout.decode(), end="")
    if result.returncode:
        print(result.stderr.decode(errors="replace"), end="")
        result.check_returncode()
    assert (b"running 1 test" in result.stdout
            and b"attested_worktree_preview_from_static_build ... ok" in result.stdout)
    assert {path: file_snapshot(path) for path in scopes} == before


def verify(archive, root, core_test=None):
    binary, config, attributes, repo, env, fingerprint = build_fixture(archive, root)

    def git(*args):
        return subprocess.run(
            [str(binary), "--no-pager", *args], cwd=repo, env=env,
            capture_output=True, check=True, timeout=15,
        ).stdout

    git("init", "--quiet", "--template=")
    # These queries are confined to the just-built fixture with independent
    # config and attribute paths plus an empty user home.
    assert git("var", "GIT_CONFIG_SYSTEM") == os.fsencode(config) + b"\n"
    assert git("var", "GIT_ATTR_SYSTEM") == os.fsencode(attributes) + b"\n"
    assert not config.exists() and not attributes.exists()
    config.write_text("[fixture]\n probe = enabled\n", encoding="ascii")
    attributes.write_text("tracked.txt text\n", encoding="ascii")
    before = file_snapshot(repo)
    installed_before = file_snapshot(config.parents[1])
    assert git("config", "--system", "--get", "fixture.probe") == b"enabled\n"
    assert git("check-attr", "-z", "text", "--", "tracked.txt") == b"tracked.txt\0text\0set\0"
    assert file_snapshot(repo) == before and file_snapshot(config.parents[1]) == installed_before
    config.unlink()
    attributes.unlink()
    assert git("check-attr", "-z", "text", "--", "tracked.txt") == b"tracked.txt\0text\0unspecified\0"
    assert file_snapshot(repo) == before
    if core_test is not None:
        layout = FixtureLayout(binary, fingerprint, config, attributes)
        run_core_case(core_test, repo, env, layout, "absent")
        for source, data in [(config, b"[fixture]\n probe=enabled\n"),
                             (attributes, b"tracked.txt text\n")]:
            source.write_bytes(data)
            try:
                run_core_case(core_test, repo, env, layout, "source-present")
            finally:
                source.unlink()
        run_core_case(core_test, repo, env, layout, "transition-sha1",
                      transition=(config, b"[fixture]\n probe=enabled\n"))
        run_core_case(core_test, repo, env, layout, "transition-sha256",
                      transition=(attributes, b"tracked.txt text\n"))
    print(f"PASS static Git {git('--version').decode().strip()}: separate literal system sources")
    print(f"Fixture executable SHA-256 {fingerprint}")


def verify_relocation(archive, root, core_test=None):
    binary, config, attributes, repo, env, fingerprint = build_fixture(archive, root, relocatable=True)
    installed = binary.parents[1]
    moved = root / "relocated"
    moved_binary = moved / binary.relative_to(installed)
    moved_attributes = moved / attributes.relative_to(installed)

    def git(executable, *args):
        return subprocess.run(
            [str(executable), "--no-pager", *args], cwd=repo, env=env,
            capture_output=True, check=True, timeout=15,
        ).stdout

    git(binary, "init", "--quiet", "--template=")
    before = file_snapshot(repo)
    assert git(binary, "var", "GIT_CONFIG_SYSTEM") == os.fsencode(config) + b"\n"
    assert git(binary, "var", "GIT_ATTR_SYSTEM") == os.fsencode(attributes) + b"\n"
    config.write_bytes(b"[fixture]\n probe = literal\n")
    attributes.write_bytes(b"tracked.txt text\n")
    config_before = file_snapshot(config.parent)
    install_before = file_snapshot(installed)
    installed.rename(moved)
    assert not binary.exists()
    assert file_snapshot(moved) == install_before
    with moved_binary.open("rb") as stream:
        assert hashlib.file_digest(stream, "sha256").hexdigest() == fingerprint

    # The absolute config path remains fixed. The same executable bytes now
    # resolve relative system attributes from the new runtime prefix.
    assert git(moved_binary, "var", "GIT_CONFIG_SYSTEM") == os.fsencode(config) + b"\n"
    assert git(moved_binary, "var", "GIT_ATTR_SYSTEM") == os.fsencode(moved_attributes) + b"\n"
    assert git(moved_binary, "config", "--system", "--get", "fixture.probe") == b"literal\n"
    attributes.parent.mkdir(parents=True)
    attributes.write_bytes(b"tracked.txt -text\n")
    assert git(moved_binary, "check-attr", "-z", "text", "--", "tracked.txt") == b"tracked.txt\0text\0set\0"
    moved_attributes.unlink()
    assert git(moved_binary, "check-attr", "-z", "text", "--", "tracked.txt") == b"tracked.txt\0text\0unspecified\0"
    assert file_snapshot(repo) == before and file_snapshot(config.parent) == config_before
    assert attributes.read_bytes() == b"tracked.txt -text\n"
    print("PASS relocated Git: binary digest unchanged, absolute config fixed, relative attributes moved")
    if core_test is not None:
        config.unlink()
        moved_layout = FixtureLayout(moved_binary, fingerprint, config, moved_attributes)
        old_layout = FixtureLayout(binary, fingerprint, config, attributes)
        run_core_case(core_test, repo, env, moved_layout, "absent")
        for source, data in [(config, b"[fixture]\n probe=enabled\n"),
                             (moved_attributes, b"tracked.txt text\n")]:
            source.write_bytes(data)
            try:
                run_core_case(core_test, repo, env, moved_layout, "source-present")
            finally:
                source.unlink()
        run_core_case(core_test, repo, env, moved_layout, "transition-sha1",
                      transition=(config, b"[fixture]\n probe=enabled\n"))
        run_core_case(core_test, repo, env, moved_layout, "transition-sha256",
                      transition=(moved_attributes, b"tracked.txt text\n"))
        run_core_case(core_test, repo, env, old_layout, "layout-mismatch", actual_binary=moved_binary)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source_tar", type=Path)
    parser.add_argument("--core-test", type=Path, help="compiled gitdock-core library test executable")
    parser.add_argument("--relocatable", action="store_true", help="verify mixed system paths across relocation")
    args = parser.parse_args()
    executable = args.core_test.resolve(strict=True) if args.core_test else None
    with tempfile.TemporaryDirectory(prefix="gitdock-build-fixture-", dir="/tmp") as temporary:
        check = verify_relocation if args.relocatable else verify
        check(args.source_tar, Path(temporary), executable)
