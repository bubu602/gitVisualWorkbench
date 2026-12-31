#!/usr/bin/env python3
"""GD013-B Linux native core IPC check. No UI/install/formal claim, no user repo.
Requires the genuine selected older Git (>= product floor, without repo builtin),
a built core and a protoc executable. All fixture paths are created here.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import select
import stat
import struct
import subprocess
import sys
import tempfile
import time

SCHEMA = Path(__file__).resolve().parents[1] / "protocol"
LIMIT = 1024 * 1024


def check(ok, msg):
    if not ok:
        raise RuntimeError(msg)


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def pinned(path, expected):
    check(path.is_absolute() and path.resolve(strict=True) == path and path.is_file()
          and os.access(path, os.X_OK) and digest(path) == expected, "Executable identity mismatch")
    return path


def run(argv, env, cwd, data=None):
    p = subprocess.run(argv, cwd=cwd, env=env, input=data if data is not None else b"",
                       stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=20)
    check(p.returncode == 0 and len(p.stdout) <= LIMIT, f"{Path(argv[0]).name}: exit {p.returncode}")
    return p.stdout


def seal(root):
    # Include raw filename bytes, targets, modes and all tracked/untracked/.git bytes.
    rows = []
    def walk(p):
        for item in sorted(p.iterdir()):
            md = item.lstat()
            rec = [os.fsencode(item.relative_to(root)).hex(), md.st_mode]
            if stat.S_ISREG(md.st_mode):
                rec.extend([md.st_size, digest(item)])
            elif stat.S_ISLNK(md.st_mode):
                check(item.resolve(strict=True).is_relative_to(root), "External link not permitted")
                rec.append(os.fsencode(os.readlink(item)).hex())
            else:
                check(stat.S_ISDIR(md.st_mode), "Unexpected special file")
            rows.append(rec)
            check(len(rows) < 1000, "Unexpected fixture size")
            if stat.S_ISDIR(md.st_mode):
                walk(item)
    walk(root)
    return hashlib.sha256(json.dumps(rows, separators=(",", ":")).encode()).hexdigest()


def read_exact(stream, count, deadline):
    buf = bytearray()
    while len(buf) < count:
        check(select.select([stream], [], [], max(0, deadline - time.monotonic()))[0], "Core reply timed out")
        chunk = os.read(stream.fileno(), count - len(buf))
        check(chunk, "Early core EOF")
        buf.extend(chunk)
    return bytes(buf)


def check_case(root, env, git, core, protoc, version, fmt, unknown):
    repo = root / (fmt + ("-unrepresentable" if unknown else "-control"))
    repo.mkdir()
    def native(*args):
        return run([git, "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                    "-c", "commit.gpgsign=false", "-c", "gc.auto=0", *args], env, repo).rstrip(b"\n")
    native("init", "-q", "--template=", "--object-format=" + fmt, "-b", "main")
    (repo / "tracked").write_bytes(b"committed\n")
    native("add", "--", "tracked")
    native("commit", "-qm", "base")
    (repo / "tracked").write_bytes(b"staged\n")
    native("add", "--", "tracked")
    (repo / "tracked").write_bytes(b"not staged\n")
    (repo / "untracked").write_bytes(b"private fixture\n")
    gd = repo / ".git"
    objects = gd / "objects"
    if unknown:
        # This entirely internal alias still refers to this fixture's actual store.
        # The native canonical path is valid Unix bytes, not a UTF-8 protocol string.
        leaf = b"fixture-objects-\xff"
        os.rename(os.fsencode(objects), os.fsencode(gd) + b"/" + leaf)
        os.symlink(leaf, os.fsencode(objects))
    before = seal(repo)
    def observe(*args):
        return native("rev-parse", *args)
    expect = {"root": observe("--show-toplevel"), "git_dir": observe("--absolute-git-dir"),
              "common_dir": observe("--path-format=absolute", "--git-common-dir"),
              "index_path": observe("--path-format=absolute", "--git-path", "index"),
              "object_format": observe("--show-object-format"), "ref_storage": observe("--show-ref-format")}
    check(list(expect.values()) == [os.fsencode(repo), os.fsencode(gd), os.fsencode(gd),
          os.fsencode(gd / "index"), fmt.encode(), b"files"], "Independent native oracle mismatch")
    obj = observe("--path-format=absolute", "--git-path", "objects")
    expected_obj = os.fsencode(gd) + b"/fixture-objects-\xff" if unknown else os.fsencode(objects)
    check(obj in (os.fsencode(objects), expected_obj) and observe("--is-bare-repository") == b"false",
          "Native object/bare mismatch: " + fmt + ("/unknown" if unknown else "/control"))
    physical = os.path.realpath(obj, strict=True)
    check(physical == expected_obj, "Canonical object store mismatch")
    head = observe("HEAD")
    check(re.fullmatch(b"[0-9a-f]{%d}" % (40 if fmt == "sha1" else 64), head)
          and native("cat-file", "-t", head) == b"commit", "Native object store not readable")
    coreproc = subprocess.Popen([core], cwd=root, env=env, stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    seq = 0
    def ipc(action, fields, result):
        nonlocal seq
        seq += 1
        base = [protoc, "-I", SCHEMA]
        msg = f"request_id: {seq} generation: 1 {action} {{ {fields} }}".encode()
        wire = run(base + ["--encode=gitdock.v1.Request", "gitdock.proto"], env, root, msg)
        coreproc.stdin.write(struct.pack(">I", len(wire)) + wire)
        coreproc.stdin.flush()
        stop = time.monotonic() + 30
        size, = struct.unpack(">I", read_exact(coreproc.stdout, 4, stop))
        check(0 < size <= LIMIT, "Invalid reply length")
        decoded = run(base + ["--decode=gitdock.v1.Response", "gitdock.proto"], env, root,
                      read_exact(coreproc.stdout, size, stop)).decode("ascii")
        check(re.search(rf"^request_id: {seq}$", decoded, re.M) and
              re.search(r"^generation: 1$", decoded, re.M), "Incorrect reply correlation")
        tag = re.findall(r"^([a-z_]+) \{$", decoded, re.M)
        if tag != [result]:
            code = re.findall(r"^  code: ([A-Z_]+)$", decoded, re.M)
            raise RuntimeError(f"{action}: expected {result}, got {tag} {code}")
        return dict(re.findall(r"^  (\w+): (.*)$", decoded, re.M))
    quote = lambda s: json.dumps(os.fspath(s))
    try:
        h = ipc("hello", f"major: 1 git_executable: {quote(git)}", "hello")
        check(h == {"major":"1", "git_version":quote(version), "read_only":"true"}, "Hello mismatch")
        op = "directory: " + quote(repo)
        check(ipc("open", op, "failure")["code"] == "TRUST_REQUIRED", "Untrusted open accepted")
        opened = ipc("open", op + " trusted:true", "repository")
        tree = opened["tree_id"]
        check(tree == quote(gd) and opened["root"] == quote(repo) and opened["head_oid"] == quote(head.decode()),
              "Opened repository identity mismatch")
        check(ipc("repository_structure", 'tree_id:"stale"', "failure")["code"] == "STALE_CONTEXT",
              "Stale context accepted")
        q = "tree_id:" + tree
        selected = q + " include_worktrees:true selected_path_key:" + quote(repo)
        check(ipc("repository_structure", selected, "failure")["code"] == "INVALID_REQUEST",
              "Missing separate selection trust accepted")
        observed = ipc("repository_structure", q, "repository_structure")
        again = ipc("repository_structure", selected + " trust_selected:true", "repository_structure")
        check(again.pop("selected_path_key") == quote(repo) and observed == again, "Selected binding mismatch")
        required = dict((k, quote(v.decode())) for k,v in expect.items())
        required.update(tree_id=tree, observed_tree_id=tree)
        if not unknown:
            required["object_dir"] = quote(physical.decode("utf-8"))
        check(observed == required, "Structure field missing, guessed, or incorrectly present")
        # Negative control after all positive observations. Only this generated fixture
        # is changed by the harness. A disappeared required identity must be an error,
        # not another partially populated structure with an optional Unknown.
        check(before == seal(repo), "Fixture changed during positive observations")
        parked = repo / ".fixture-detached-git"
        gd.rename(parked)
        try:
            detached = seal(repo)
            probe = subprocess.run([git, "rev-parse", "--absolute-git-dir"], cwd=repo, env=env,
                                   stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                   stderr=subprocess.DEVNULL, timeout=10)
            check(probe.returncode != 0, "Required native identity unexpectedly available")
            check(ipc("repository_structure", q, "failure")["code"] == "GIT_FAILED",
                  "Lost required identity not reported as a native error")
            check(detached == seal(repo), "Failed query changed disconnected fixture")
        finally:
            parked.rename(gd)
        check(ipc("repository_structure", q, "repository_structure") == observed,
              "Independent restored-context readback differs")
        coreproc.stdin.close()
        check(coreproc.wait(timeout=10) == 0, "Core exited unsuccessfully")
    finally:
        if coreproc.poll() is None:
            coreproc.kill()
            coreproc.wait()
        coreproc.stdout.close()
        if not coreproc.stdin.closed:
            coreproc.stdin.close()
    after = seal(repo)
    check(before == after, "Fixture changed during read-only queries")
    return {"format": fmt, "object_dir": "unknown-unrepresentable" if unknown else "native-canonical",
            "ref_storage": "files", "required_identity_native_failure": "GIT_FAILED", "trust_and_stale_refused": True, "selected_readback": True,
            "before_equals_after": True, "before_sha256": before, "after_sha256": after,
            "required_identity_disconnected_seal": detached, "restored_readback": True}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    for name in ("core", "git", "protoc"):
        ap.add_argument("--" + name, type=Path, required=True)
        ap.add_argument("--" + name + "-sha256", required=True)
    args = ap.parse_args()
    for name in ("core", "git", "protoc"):
        pinned(getattr(args, name), getattr(args, name + "_sha256"))
    check(sys.platform.startswith("linux"), "This byte-path proof is implemented only on Linux")
    for executable in (args.git, args.core):
        with executable.open("rb") as f:
            check(f.read(4) == b"\x7fELF", "A native Linux executable is required, not a script or shim")
    with tempfile.TemporaryDirectory(prefix="gd013-native-") as tmp:
        root = Path(tmp).resolve(strict=True)
        env = {"HOME":str(root), "TMPDIR":str(root), "PATH":"/usr/bin:/bin", "LC_ALL":"C",
               "GIT_CONFIG_GLOBAL":os.devnull, "GIT_CONFIG_NOSYSTEM":"1", "GIT_TERMINAL_PROMPT":"0",
               "GIT_OPTIONAL_LOCKS":"0", "GIT_ALLOW_PROTOCOL":"", "GIT_NO_LAZY_FETCH":"1",
               "GIT_AUTHOR_DATE":"2001-01-01T00:00:00Z", "GIT_COMMITTER_DATE":"2001-01-01T00:00:00Z"}
        commands = run([args.git, "--list-cmds=builtins"], env, root).split()
        check(b"rev-parse" in commands and b"repo" not in commands, "Requires genuine installed Git without builtin repo")
        ver = run([args.git, "--version"], env, root).decode("ascii").strip()
        results = [check_case(root, env, args.git, args.core, args.protoc, ver, fmt, unknown)
                   for fmt in ("sha1","sha256") for unknown in (False, True)]
        print(json.dumps({"scope":"GD013-B core IPC only", "git":ver, "git_sha256":args.git_sha256,
              "core_sha256":args.core_sha256, "protoc_sha256":args.protoc_sha256,
              "builtin_repo":False, "cases":results}, separators=(",", ":")))


if __name__ == "__main__":
    main()
