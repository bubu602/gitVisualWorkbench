"""Audit one pinned Debian Git package offline.

Inputs are the signed trixie InRelease, its amd64 Packages.xz, and the Git
.deb identified in that index. Use the Debian archive keyring installed by
the audit host. All extraction is into a disposable audit directory.
Optionally run the verified Git with verified libraries in a fresh Linux fixture.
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
import tarfile
import tempfile

from verify_staged_isolation import file_snapshot

RELEASE_KEY = "41587F7DB8C774BCCF131416762F67A0B2C39DE4"
RELEASE_SHA256 = "4a04448a82727a76452dbe2473b50f3d1f9ec5421fe7f3457b2b03b8673b1e8d"
RELEASE_DATE = "Sat, 21 Nov 2026 09:15:44 UTC"
INDEX_PATH = "main/binary-amd64/Packages.xz"
SOURCE_INDEX_PATH = "main/source/Sources.xz"
SOURCE_ARCHIVES = ("git_2.47.3.orig.tar.xz", "git_2.47.3-0+deb13u1.debian.tar.xz")
RUNTIME_PACKAGES = ("base-files", "libc6", "libpcre2-8-0", "zlib1g")
LOADER = "/lib64/ld-linux-x86-64.so.2"
GIT_EXECUTABLE = "/usr/bin/git"
RUNTIME_MEMBERS = {
    LOADER: ("libc6", "usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2"),
    "libc.so.6": ("libc6", "usr/lib/x86_64-linux-gnu/libc.so.6"),
    "libpcre2-8.so.0": ("libpcre2-8-0", "usr/lib/x86_64-linux-gnu/libpcre2-8.so.0.14.0"),
    "libz.so.1": ("zlib1g", "usr/lib/x86_64-linux-gnu/libz.so.1.3.1"),
}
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


def read_package_records(index, names, *, architecture=None, multiline=()):
    total, paragraph, matches = 0, [], {}
    wanted = {f"Package: {name}\n".encode(): name for name in names}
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
            for raw in (line for line in paragraph if line.startswith(b"Package: ")):
                name = wanted.get(raw)
                if name is None:
                    continue
                if name in matches:
                    raise ValueError("duplicate signed package record")
                fields = {}
                key = None
                for data in paragraph:
                    if data.startswith((b" ", b"\t")):
                        if key in multiline:
                            fields[key] += "\n" + data.decode("utf-8").strip()
                        continue
                    key, delimiter, value = data.decode("utf-8").rstrip("\n").partition(":")
                    if not delimiter or key in fields or (value and not value.startswith(" ")):
                        raise ValueError("malformed package metadata")
                    fields[key] = value.removeprefix(" ")
                if architecture is not None and fields["Architecture"] != architecture:
                    raise ValueError("unexpected binary architecture")
                matches[name] = fields
            paragraph.clear()
    if paragraph or matches.keys() != set(names):
        raise ValueError("missing expected package record")
    return matches


def archive_recipe(archive, path):
    with tarfile.open(archive, "r:xz") as tar:
        matches = [member for member in tar if member.name == path]
        if len(matches) != 1 or not matches[0].isfile() or not 0 < matches[0].size <= 512 * 1024:
            raise ValueError("unexpected source recipe member")
        with tar.extractfile(matches[0]) as member:
            return member.read().decode("utf-8")


def verify_source_inputs(inputs, root, release, binary):
    index = root / "Sources.xz"
    verified_copy(inputs[0], index, *index_entry(release, SOURCE_INDEX_PATH))
    source = read_package_records(index, ("git",), multiline=("Checksums-Sha256",))["git"]
    if (binary.get("Source", "git") != "git" or source["Version"] != binary["Version"] or
            source["Directory"] != "pool/main/g/git"):
        raise ValueError("source does not match the signed binary index")
    archives = {}
    for name, input_path in zip(SOURCE_ARCHIVES, inputs[1:], strict=True):
        entries = [line.split() for line in source["Checksums-Sha256"].splitlines() if line.endswith(" " + name)]
        if len(entries) != 1 or len(entries[0]) != 3 or entries[0][2] != name:
            raise ValueError("missing or ambiguous source archive checksum")
        digest, size, _ = entries[0]
        verified_copy(input_path, root / name, digest, int(size))
        archives[name] = {"sha256": digest, "bytes": int(size)}

    makefile = archive_recipe(root / SOURCE_ARCHIVES[0], "git-2.47.3/Makefile")
    rules = archive_recipe(root / SOURCE_ARCHIVES[1], "debian/rules")
    if ("OPTS =NO_OPENSSL=1 prefix=/usr gitexecdir=/usr/lib/git-core \\" not in rules.splitlines() or
            "\t$(MAKE) all $(OPTS)" not in rules.splitlines() or
            "ifeq ($(prefix),/usr)\nsysconfdir = /etc\n" not in makefile or
            not {"ETC_GITCONFIG = $(sysconfdir)/gitconfig",
                 "ETC_GITATTRIBUTES = $(sysconfdir)/gitattributes"}.issubset(makefile.splitlines())):
        raise ValueError("packaged source recipes differ from the audited layout")
    return {
        "version": source["Version"],
        "archives": archives,
        "recipe_prefix": "/usr",
        "recipe_defaults": {"config": "/etc/gitconfig", "attributes": "/etc/gitattributes"},
    }


def command_output(args, env):
    return subprocess.run(args, env=env, capture_output=True, text=True, check=True, timeout=30).stdout


def extract_package(package, verified, record, extracted, env):
    verified_copy(package, verified, record["SHA256"], int(record["Size"]))
    for key in ("Package", "Version", "Architecture"):
        if command_output(["dpkg-deb", "--field", str(verified), key], env).strip() != record[key]:
            raise ValueError("binary package identity does not match signed index")
    subprocess.run(["dpkg-deb", "--extract", str(verified), str(extracted)],
                   env=env, check=True, timeout=30)


def run_in_fixture(root, env, *args, test_env=None):
    # Enter a separate user/network/mount/PID namespace. The fixture sees no
    # host paths other than the two character devices mounted in its own namespace.
    return command_output([
        "/usr/bin/unshare", "--user", "--map-root-user", "--net", "--mount", "--pid",
        "--fork", "--kill-child", "--propagation", "private", "/bin/sh", "-c",
        'root=$1; shift; /usr/bin/mount --bind /dev/null "$root/dev/null" '
        '&& /usr/bin/mount --bind /dev/urandom "$root/dev/urandom" '
        '&& exec /usr/sbin/chroot "$root" "$@"',
        "sh", str(root), *args,
    ], {**env, "HOME": "/tmp/home", **(test_env or {})})


def check_loader_inputs(root):
    for path in ("etc/ld.so.preload", "etc/ld.so.cache"):
        try:
            (root / path).lstat()
        except FileNotFoundError:
            continue
        raise ValueError(f"unexpected loader input: /{path}")


def observe_loader(extracted, env, needed, *options):
    listed = run_in_fixture(extracted, env, LOADER, *options, "--list", GIT_EXECUTABLE)
    resolved = {}
    for line in listed.splitlines():
        line = line.strip()
        if line.startswith("linux-vdso.so.1 "):
            continue
        match = re.fullmatch(r"(?:(\S+) => )?(/\S*) \(0x[0-9a-f]+\)", line)
        if match is None:
            raise ValueError("unrecognized loader dependency listing")
        name, literal = match.groups()
        label = name or literal
        if label in resolved:
            raise ValueError("ambiguous loader dependency")
        file = (extracted / literal.removeprefix("/")).resolve(strict=True)
        if not file.is_relative_to(extracted) or not file.is_file():
            raise ValueError("loader path outside verified fixture")
        resolved[label] = {
            "literal_path": literal,
            "resolved_path": "/" + file.relative_to(extracted).as_posix(),
            "sha256": file_digest(file),
        }
    if resolved.keys() != {LOADER, *needed}:
        raise ValueError("loader opened an unexpected library")
    return resolved


def read_signed_runtime_members(root, env):
    members = {}
    for package in sorted({package for package, _ in RUNTIME_MEMBERS.values()}):
        archive = root / (package + ".deb")
        isolated_package = root / ("members-" + package)
        command_output(["dpkg-deb", "--extract", str(archive), str(isolated_package)], env)
        for label, (owner, path) in RUNTIME_MEMBERS.items():
            if owner != package:
                continue
            member = isolated_package / path
            if member.resolve(strict=True) != member or not stat.S_ISREG(member.lstat().st_mode):
                raise ValueError("expected a regular member from the signed runtime package")
            members[label] = {"package": owner, "resolved_path": "/" + path, "sha256": file_digest(member)}
    return members


def confirm_runtime_members(observed, members):
    if observed.keys() != members.keys():
        raise ValueError("loader dependencies do not match the signed package members")
    for label, expected in members.items():
        for field in ("resolved_path", "sha256"):
            if observed[label][field] != expected[field]:
                raise ValueError(f"loader dependency differs from its signed package member: {label}")


def verify_runtime(extracted, env, expected, members):
    temp = extracted / "tmp"
    home, repo = (temp / name for name in ("home", "repo"))
    dev = extracted / "dev"
    for path in (home, repo, dev):
        path.mkdir(parents=True, exist_ok=True)
    (dev / "null").touch(exist_ok=False)
    (dev / "urandom").touch(exist_ok=False)
    if (expected["interpreters"] != [LOADER] or expected["search_paths"] or
            expected["executable_nlink"] != 1):
        raise ValueError("unexpected Git runtime layout")
    check_loader_inputs(extracted)
    resolved = observe_loader(extracted, env, expected["needed"])
    confirm_runtime_members(resolved, members)
    if resolved != observe_loader(extracted, env, expected["needed"], "--inhibit-cache"):
        raise ValueError("loader paths differ when the cache is inhibited")

    def git(*args):
        return run_in_fixture(extracted, env, GIT_EXECUTABLE, "-C", "/tmp/repo", *args)

    git("init", "-q", "--template=", "-b", "main")
    before = file_snapshot(repo)
    literals = dict(config="/etc/gitconfig", attributes="/etc/gitattributes")
    config, attributes = (extracted / p.removeprefix("/") for p in literals.values())
    if (git("var", "GIT_CONFIG_SYSTEM").strip() != literals["config"] or
            git("var", "GIT_ATTR_SYSTEM").strip() != literals["attributes"]):
        raise ValueError("unexpected packaged Git system source paths")
    with config.open("xb") as file:
        file.write(b"[fixture]\n probe=enabled\n")
    with attributes.open("xb") as file:
        file.write(b"tracked.txt text\n")
    files = (config, attributes)
    observations = [(file_digest(p), p.stat().st_mtime_ns) for p in files]
    if (git("config", "--system", "--get", "fixture.probe") != "enabled\n" or
            git("check-attr", "-z", "text", "--", "tracked.txt") != "tracked.txt\0text\0set\0"):
        raise ValueError("confirmed system sources did not take effect")
    if observations != [(file_digest(p), p.stat().st_mtime_ns) for p in files]:
        raise ValueError("system fixture changed during read")
    for path in files:
        path.unlink()
    try:
        git("config", "--get", "fixture.probe")
    except subprocess.CalledProcessError as error:
        if error.returncode != 1 or error.stdout or error.stderr:
            raise
    else:
        raise ValueError("system config value survived removal")
    if (git("check-attr", "-z", "text", "--", "tracked.txt") != "tracked.txt\0text\0unspecified\0" or
            before != file_snapshot(repo)):
        raise ValueError("unexpected change in the repository or attribute fallback")
    check_loader_inputs(extracted)
    if resolved != observe_loader(extracted, env, expected["needed"]):
        raise ValueError("loader paths changed during the runtime probe")
    return {"loader_closure": resolved, "literal_system_sources": literals,
            "loader_cache_and_preload": "absent", "inhibit_cache_matches": True}


def verify_core_preview(root, env, core_test, evidence, qt_model_test=None):
    binary = root / "tmp/core-preview-tests"
    digest, _ = copy_input(core_test, binary, 64 * 1024 * 1024)
    binary.chmod(0o500)
    test = "git::tests::attested_worktree_preview_from_static_build"
    sources = evidence["fixture_runtime"]["literal_system_sources"]
    git = evidence["executable"]
    test_env = {
        "GITDOCK_FIXTURE_EXECUTABLE": git,
        "GITDOCK_FIXTURE_ATTESTED_PATH": git,
        "GITDOCK_FIXTURE_DIGEST": evidence["executable_sha256"],
        "GITDOCK_FIXTURE_SYSTEM_CONFIG": sources["config"],
        "GITDOCK_FIXTURE_SYSTEM_ATTRIBUTES": sources["attributes"],
    }
    observations = {}
    if qt_model_test is not None:
        test_env["GITDOCK_FIXTURE_QT_PAGES"] = "1"
    check_loader_inputs(root)
    for scope in ("absent", "config", "attributes"):
        source = None
        if scope != "absent":
            source = root / sources[scope].removeprefix("/")
            with source.open("xb") as file:
                file.write(b"[fixture]\n probe=enabled\n" if scope == "config" else b"tracked.txt text\n")
        before = file_snapshot(root / "etc")
        try:
            output = run_in_fixture(
                root, env, "/tmp/core-preview-tests", "--ignored", "--show-output", "--exact", test,
                test_env={**test_env, "GITDOCK_FIXTURE_MODE": "absent" if source is None else "source-present"},
            )
            if f"test {test} ... ok" not in output.splitlines() or "running 1 test" not in output.splitlines():
                raise ValueError("expected core preview test was not executed")
            if before != file_snapshot(root / "etc"):
                raise ValueError("preview modified the fixture system files")
            check_loader_inputs(root)
            observations[scope] = "passed for SHA-1 and SHA-256"
            if qt_model_test is not None and scope == "absent":
                pages = {}
                for frame in output.splitlines():
                    if frame.startswith("GITDOCK_QT_PAGE\t"):
                        _, object_format, row = frame.split("\t", 2)
                        pages.setdefault(object_format, []).append(row)
                if set(pages) != {"sha1", "sha256"} or any(len(rows) != 2 for rows in pages.values()):
                    raise ValueError("missing or unexpected Qt fixture pages")
                for rows in pages.values():
                    subprocess.run([str(qt_model_test.resolve(strict=True)), "--fixture-pages", *rows],
                                   check=True, timeout=10)
                observations["qt_model"] = "passed for SHA-1 and SHA-256"
        except subprocess.CalledProcessError as error:
            raise ValueError(f"core preview failed for {scope}:\n{error.stdout}{error.stderr}") from error
        finally:
            if source is not None:
                source.unlink()
    return {"test_binary_sha256": digest, "results": observations}


def audit(in_release, packages_index, package, root, dependencies=None, core_test=None, source_inputs=None,
          qt_model_test=None):
    if qt_model_test is not None and core_test is None:
        raise ValueError("the Qt model test requires --core-test")
    env = {"PATH": os.defpath, "HOME": str(root), "LC_ALL": "C"}
    release = verify_release(in_release, root, env)
    packages = root / "Packages.xz"
    verified_copy(packages_index, packages, *index_entry(release, INDEX_PATH))
    runtime_packages = RUNTIME_PACKAGES if dependencies is not None else ()
    if core_test is not None:
        if dependencies is None:
            raise ValueError("the core preview requires verified runtime packages")
        runtime_packages += ("libgcc-s1",)
    names = ("git", *runtime_packages)
    records = read_package_records(packages, names, architecture="amd64")
    record = records["git"]
    if (record["Version"], record["Filename"]) != (GIT_VERSION, GIT_PATH):
        raise ValueError("unexpected git release package")
    extracted = root / "extracted"
    if dependencies is not None:
        for name in runtime_packages:
            extract_package(dependencies / (name + ".deb"), root / (name + ".deb"),
                            records[name], extracted, env)
    extract_package(package, root / "git.deb", record, extracted, env)
    executable = extracted / "usr/bin/git"
    metadata = executable.lstat()
    if not stat.S_ISREG(metadata.st_mode) or not executable.resolve().is_relative_to(extracted):
        raise ValueError("package Git executable is not an ordinary contained file")
    program = command_output(["readelf", "-lW", str(executable)], env)
    dynamic = command_output(["readelf", "-dW", str(executable)], env)
    notes = command_output(["readelf", "-nW", str(executable)], env)
    evidence = {
        "release_date": RELEASE_DATE,
        "package": record["Filename"],
        "version": record["Version"],
        "package_sha256": record["SHA256"],
        "executable": GIT_EXECUTABLE,
        "executable_sha256": file_digest(executable),
        "executable_nlink": metadata.st_nlink,
        "build_ids": re.findall(r"Build ID: ([0-9a-f]+)", notes),
        "interpreters": re.findall(r"Requesting program interpreter: ([^\]]+)\]", program),
        "needed": re.findall(r"Shared library: \[([^\]]+)\]", dynamic),
        "search_paths": [line.strip() for line in dynamic.splitlines()
                         if "(RPATH)" in line or "(RUNPATH)" in line],
    }
    if dependencies is not None:
        members = read_signed_runtime_members(root, env)
        evidence["fixture_runtime"] = verify_runtime(extracted, env, evidence, members)
        evidence["fixture_runtime"]["signed_members"] = members
        evidence["runtime_packages"] = {
            name: {"version": records[name]["Version"], "sha256": records[name]["SHA256"]}
            for name in runtime_packages
        }
    if core_test is not None:
        evidence["core_preview"] = verify_core_preview(extracted, env, core_test, evidence, qt_model_test)
        check_loader_inputs(extracted)
        if (file_digest(executable) != evidence["executable_sha256"] or
                observe_loader(extracted, env, evidence["needed"]) != evidence["fixture_runtime"]["loader_closure"]):
            raise ValueError("packaged Git runtime changed during core preview")
    if source_inputs is not None:
        evidence["source_recipes"] = verify_source_inputs(source_inputs, root, release, record)
        if (dependencies is not None and evidence["source_recipes"]["recipe_defaults"] !=
                evidence["fixture_runtime"]["literal_system_sources"]):
            raise ValueError("source recipe defaults disagree with observed runtime paths")
    return evidence


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("in_release", type=Path)
    parser.add_argument("packages_index", type=Path)
    parser.add_argument("package", type=Path)
    parser.add_argument("--dependencies", type=Path,
                        help="verify runtime inside a fresh namespace using signed-index dependency archives")
    parser.add_argument("--core-test", type=Path,
                        help="run a trusted locally compiled core test binary in the audit namespace")
    parser.add_argument("--qt-model-test", type=Path,
                        help="feed fixture-only core pages to the locally compiled Qt model test")
    parser.add_argument("--source-inputs", type=Path, nargs=3, metavar=("SOURCES_XZ", "ORIG_TAR_XZ", "DEBIAN_TAR_XZ"),
                        help="verify signed source archives and inspect their build recipes")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="gitdock-debian-package-audit-", dir="/tmp") as temporary:
        evidence = audit(args.in_release, args.packages_index, args.package, Path(temporary),
                         args.dependencies, args.core_test, args.source_inputs, args.qt_model_test)
    print(json.dumps(evidence, indent=2, sort_keys=True))
