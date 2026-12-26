"""Build a disposable Linux Git with independently pinned system paths.

Input is the *uncompressed* Git 2.56.1 release tar verified against the
release signature. The expected source digest is pinned below. The resulting
binary and its installation paths are only test evidence for this build.
"""

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile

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


def build_fixture(archive, root):
    extract_verified_source(archive, root)
    build = root / "git-2.56.1"
    install = root / "install"
    binary = install / "bin/git"
    config = install / "system-config/gitconfig"
    attributes = install / "system-attributes/gitattributes"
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
                 f"ETC_GITCONFIG={config}", f"ETC_GITATTRIBUTES={attributes}", "RUNTIME_PREFIX=",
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


def verify(archive, root):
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
    print(f"PASS static Git {git('--version').decode().strip()}: separate literal system sources")
    print(f"Fixture executable SHA-256 {fingerprint}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source_tar", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="gitdock-build-fixture-", dir="/tmp") as temporary:
        verify(args.source_tar, Path(temporary))
