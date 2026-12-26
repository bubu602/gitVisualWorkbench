"""Audit one pinned Debian Git package offline, without executing its Git.

Inputs are the signed trixie InRelease, its amd64 Packages.xz, and the Git
.deb identified in that index. Use the Debian archive keyring installed by
the audit host. All extraction is into a disposable audit directory.
"""

import argparse
import hashlib
import json
import lzma
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tempfile

RELEASE_KEY = "41587F7DB8C774BCCF131416762F67A0B2C39DE4"
RELEASE_SHA256 = "4a04448a82727a76452dbe2473b50f3d1f9ec5421fe7f3457b2b03b8673b1e8d"
RELEASE_DATE = "Sat, 21 Nov 2026 09:15:44 UTC"
INDEX_PATH = "main/binary-amd64/Packages.xz"
GIT_VERSION = "1:2.47.3-0+deb13u1"
GIT_PATH = "pool/main/g/git/git_2.47.3-0+deb13u1_amd64.deb"
DEBIAN_KEYRING = Path("/usr/share/keyrings/debian-archive-keyring.pgp")
MAX_ARTIFACT_BYTES = 32 * 1024 * 1024
MAX_INDEX_TEXT_BYTES = 192 * 1024 * 1024
SHA256_PATTERN = re.compile(r"[a-f0-9]{64}")


def copy_input(source, destination, max_size):
    digest = hashlib.sha256()
    total = 0
    with source.open("rb") as incoming, destination.open("xb") as outgoing:
        while block := incoming.read(64 * 1024):
            total += len(block)
            if total > max_size:
                raise ValueError("audit input exceeded size budget")
            digest.update(block)
            outgoing.write(block)
    return digest.hexdigest(), total


def verified_copy(source, destination, sha256, size):
    if not SHA256_PATTERN.fullmatch(sha256) or not 0 < size <= MAX_ARTIFACT_BYTES:
        raise ValueError("unsupported signed artifact digest or size")
    if copy_input(source, destination, size) != (sha256, size):
        raise ValueError("artifact does not match its signed size and SHA-256")


def file_digest(file):
    with file.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify_release(in_release, scratch, env):
    signed, release, homedir = (scratch / name for name in ("InRelease", "Release", "gnupg"))
    homedir.mkdir(mode=0o700)
    copy_input(in_release, signed, 1024 * 1024)
    verified = subprocess.run(
        ["/usr/bin/gpg", "--no-options", "--batch", "--homedir", str(homedir),
         "--no-default-keyring", "--keyring", str(DEBIAN_KEYRING), "--no-auto-key-retrieve",
         "--status-fd", "1", "--output", str(release), "--decrypt", str(signed)],
        env=env, capture_output=True, check=True, timeout=15,
    )
    if not any(line.startswith(b"[GNUPG:] VALIDSIG ") and
               line.split()[2] == RELEASE_KEY.encode("ascii")
               for line in verified.stdout.splitlines()):
        raise ValueError("expected Debian trixie release signature missing")
    if file_digest(release) != RELEASE_SHA256:
        raise ValueError("signed Release is not the pinned audit snapshot")
    text = release.read_text(encoding="ascii")
    if not {"Origin: Debian", "Codename: trixie", f"Date: {RELEASE_DATE}"}.issubset(text.splitlines()):
        raise ValueError("unexpected signed release identity")
    return text


def index_entry(text, path):
    sha256 = text.split("\nSHA256:\n", 1)[1].splitlines()
    found = []
    for line in sha256:
        if not line.startswith(" "):
            break
        digest, size, name = line.split()
        if name == path:
            found.append((digest, int(size)))
    if len(found) != 1:
        raise ValueError("missing or ambiguous signed index entry")
    return found[0]


def read_git_record(index):
    total, paragraph, matches = 0, [], []
    with lzma.open(index, "rb") as stream:
        while line := stream.readline(1024 * 1024 + 1):
            total += len(line)
            if total > MAX_INDEX_TEXT_BYTES or len(line) > 1024 * 1024:
                raise ValueError("expanded index exceeded budget")
            if line != b"\n":
                paragraph.append(line)
                if len(paragraph) > 4096:
                    raise ValueError("index paragraph exceeded budget")
                continue
            if b"Package: git\n" in paragraph:
                fields = {}
                for data in paragraph:
                    if not data.startswith((b" ", b"\t")):
                        key, delimiter, value = data.decode("utf-8").rstrip("\n").partition(": ")
                        if not delimiter or key in fields:
                            raise ValueError("malformed package metadata")
                        fields[key] = value
                matches.append(fields)
            paragraph.clear()
    if (paragraph or len(matches) != 1 or
            any(matches[0].get(k) != v for k, v in {
                "Package": "git", "Architecture": "amd64", "Version": GIT_VERSION, "Filename": GIT_PATH,
            }.items())):
        raise ValueError("missing or unexpected git package record")
    return matches[0]


def command_output(args, env):
    return subprocess.run(args, env=env, capture_output=True, text=True, check=True, timeout=30).stdout


def audit(in_release, packages_index, package, root):
    env = {"PATH": os.defpath, "HOME": str(root), "LC_ALL": "C"}
    release = verify_release(in_release, root, env)
    packages = root / "Packages.xz"
    verified_copy(packages_index, packages, *index_entry(release, INDEX_PATH))
    record = read_git_record(packages)
    verified = root / "git.deb"
    verified_copy(package, verified, record["SHA256"], int(record["Size"]))
    for key in ("Package", "Version", "Architecture"):
        if command_output(["dpkg-deb", "--field", str(verified), key], env).strip() != record[key]:
            raise ValueError("binary package identity does not match signed index")
    extracted = root / "extracted"
    subprocess.run(["dpkg-deb", "--extract", str(verified), str(extracted)],
                   env=env, check=True, timeout=30)
    executable = extracted / "usr/bin/git"
    metadata = executable.lstat()
    if not stat.S_ISREG(metadata.st_mode) or not executable.resolve().is_relative_to(extracted):
        raise ValueError("package Git executable is not an ordinary contained file")
    program = command_output(["readelf", "-lW", str(executable)], env)
    dynamic = command_output(["readelf", "-dW", str(executable)], env)
    notes = command_output(["readelf", "-nW", str(executable)], env)
    return {
        "release_date": RELEASE_DATE,
        "package": record["Filename"],
        "version": record["Version"],
        "package_sha256": record["SHA256"],
        "executable": "/usr/bin/git",
        "executable_sha256": file_digest(executable),
        "executable_nlink": metadata.st_nlink,
        "build_ids": re.findall(r"Build ID: ([0-9a-f]+)", notes),
        "interpreters": re.findall(r"Requesting program interpreter: ([^\]]+)\]", program),
        "needed": re.findall(r"Shared library: \[([^\]]+)\]", dynamic),
        "search_paths": [line.strip() for line in dynamic.splitlines()
                         if "(RPATH)" in line or "(RUNPATH)" in line],
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("in_release", type=Path)
    parser.add_argument("packages_index", type=Path)
    parser.add_argument("package", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="gitdock-debian-package-audit-", dir="/tmp") as temporary:
        evidence = audit(args.in_release, args.packages_index, args.package, Path(temporary))
    print(json.dumps(evidence, indent=2, sort_keys=True))
