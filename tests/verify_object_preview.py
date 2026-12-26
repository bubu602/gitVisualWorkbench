"""Real, disposable Git fixtures for GD-025 object/difference isolation.

This independent probe validates a CLI contract, not Rust/Qt or production
filesystem acquisition. No argument accepts a real repository.
"""
from dataclasses import dataclass
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from verify_staged_isolation import file_snapshot, FIXED_MTIME

BLOB_LIMIT = 4 * 1024 * 1024
DIFF_LIMIT = 512 * 1024
LINE_LIMIT = 64 * 1024
OPTIONS = ("--raw", "-z", "--no-abbrev", "--no-renames",
           "--no-ext-diff", "--no-textconv", "--no-color")
PATCH_OPTIONS = ("--no-index", "--no-ext-diff", "--no-textconv", "--no-color",
                 "--no-renames", "--unified=0", "--src-prefix=a/", "--dst-prefix=b/")


def git(root, *args, input=None, check=True):
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
               GIT_ATTR_NOSYSTEM="1", GIT_OPTIONAL_LOCKS="0",
               GIT_NO_LAZY_FETCH="1", GIT_ALLOW_PROTOCOL="", GIT_TERMINAL_PROMPT="0",
               LC_ALL="C")
    return subprocess.run(
        ["git", "--no-pager", "--no-replace-objects", "-c", f"core.attributesFile={os.devnull}",
         "-c", "core.fsmonitor=false", "-c", "maintenance.auto=false", "-c", "gc.auto=0",
         "-c", "diff.algorithm=myers", "-c", "diff.indentHeuristic=false",
         "-C", str(root), *args], env=env, input=input, stdout=subprocess.PIPE,
        stderr=subprocess.PIPE, check=check, timeout=15)


def private_repo(root, fmt, source=None):
    git(root, "init", "--bare", "--template=", "--initial-branch=main",
        f"--object-format={fmt}", "-q")
    if source is not None:
        (root / "objects/info/alternates").write_text(
            (source / ".git/objects").resolve().as_posix() + "\n", encoding="utf-8", newline="\n")


@dataclass(frozen=True)
class Change:
    old_mode: int
    new_mode: int
    old_oid: bytes
    new_oid: bytes
    status: bytes


def parse_raw(data, oid_len):
    if data == b"":
        return {}
    assert len(data) <= DIFF_LIMIT and data.endswith(b"\0")
    fields = data[:-1].split(b"\0")
    assert len(fields) % 2 == 0 and len(fields) // 2 <= 1000
    changes = {}
    for header, path in zip(fields[::2], fields[1::2]):
        assert header.startswith(b":") and 0 < len(path) <= 4096 and path not in changes
        mode1, mode2, old_oid, new_oid, status = header[1:].split()
        assert status in (b"A", b"D", b"M", b"T", b"U")
        assert all(len(v) == oid_len and all(c in b"0123456789abcdef" for c in v)
                   for v in (old_oid, new_oid))
        changes[path] = Change(int(mode1, 8), int(mode2, 8), old_oid, new_oid, status)
    return changes


def blob_metadata(root, oid):
    out = git(root, "cat-file", "--batch-check=%(objecttype) %(objectsize)",
              input=oid + b"\n").stdout
    kind, size = out.strip().split()
    assert kind == b"blob" and size.isdigit()
    return int(size)


def capture_change(root, comparison, fmt, change, reads):
    """Use only actual raw-record OIDs, never the displayed path as an arg."""
    if change.status == b"U" or any(mode not in (0, 0o100644, 0o100755)
                                    for mode in (change.old_mode, change.new_mode)):
        return "unsupported-type", None
    if change.old_mode and change.new_mode and change.old_mode != change.new_mode:
        return "unsupported-mode", None
    items = ((change.old_mode, change.old_oid), (change.new_mode, change.new_oid))
    sizes = []
    for mode, oid in items:
        if mode == 0:
            assert oid == b"0" * len(oid)
            sizes.append(None)  # missing, not an empty blob
        else:
            sizes.append(blob_metadata(root, oid))
    if any(size is not None and size > BLOB_LIMIT for size in sizes):
        return "oversized-object", None
    values = []
    for (mode, oid), size in zip(items, sizes):
        if not mode:
            values.append(None)
            continue
        # Only known, bounded fixture objects. Production must also enforce
        # this size on streaming stdout; this fixture's Popen is not that API.
        reads.add(oid)
        raw = git(root, "cat-file", "blob", oid.decode("ascii")).stdout
        assert len(raw) == size
        actual = hashlib.new(fmt, b"blob " + str(size).encode("ascii") + b"\0" + raw).hexdigest()
        assert actual.encode("ascii") == oid, "object bytes do not match full OID"
        values.append(raw)
    old, new = values
    if (old or b"") == (new or b""):
        return "presence-or-mode-only", values
    if any(b"\0" in v for v in values if v is not None):
        return "binary", None
    if any(len(line) > LINE_LIMIT for v in values if v is not None for line in v.splitlines(keepends=True)):
        return "oversized-line", None
    for name, body in zip(("old", "new"), values):
        (comparison / name).write_bytes(body or b"")
    result = git(comparison, "diff", *PATCH_OPTIONS, "--", "old", "new", check=False)
    assert result.returncode == 1, "private diff must report a real difference"
    if len(result.stdout) > DIFF_LIMIT:
        return "oversized-diff", None
    assert result.stdout.startswith(b"diff --git a/old b/new\n")
    assert b"@@ " in result.stdout
    return "text", values


def verify(fmt):
    with tempfile.TemporaryDirectory(prefix="gitdock-object-src-") as src_dir, \
         tempfile.TemporaryDirectory(prefix="gitdock-object-read-") as view_dir, \
         tempfile.TemporaryDirectory(prefix="gitdock-patch-") as comparison_dir:
        src, view, comparison = map(Path, (src_dir, view_dir, comparison_dir))
        git(src, "init", "-q", "-b", "main", f"--object-format={fmt}")
        for key, value in (("user.name", "Fixture"), ("user.email", "fixture@example.invalid"),
                           ("core.autocrlf", "false"), ("commit.gpgsign", "false")):
            git(src, "config", key, value)
        name = "中文 - space.txt"
        (src / name).write_bytes(b"old\r\n")
        (src / "attrs.txt").write_bytes(b"old\n")
        (src / "deleted.txt").write_bytes(b"delete me\n")
        (src / "widepatch.txt").write_bytes(b"old:" + b"x" * 100 + b"\n" + (b"x" * 100 + b"\n") * 3000)
        git(src, "add", "--", ".")
        git(src, "commit", "-qm", "first")
        first = git(src, "rev-parse", "HEAD").stdout.decode("ascii").strip()
        (src / "attrs.txt").write_bytes(b"new\n")
        (src / ".gitattributes").write_bytes(b"attrs.txt -diff\n")
        git(src, "add", "--", ".")
        git(src, "commit", "-qm", "second")
        second = git(src, "rev-parse", "HEAD").stdout.decode("ascii").strip()
        (src / ".gitattributes").write_bytes(b"attrs.txt diff\n")
        git(src, "update-index", "--split-index")
        shared = list((src / ".git").glob("sharedindex.*"))
        assert shared
        for p in shared:
            os.utime(p, ns=(FIXED_MTIME, FIXED_MTIME))
        times = {p: p.stat().st_mtime_ns for p in shared}
        raw_direct = git(src, f"--attr-source={second}", "diff-tree", "-r", "--no-commit-id",
                         *OPTIONS, first, second, "--").stdout
        freshened = any(p.stat().st_mtime_ns != before for p, before in times.items())
        print(f"{fmt}: direct commit raw diff freshened split-index mtime: {freshened}")
        for p in shared:
            os.utime(p, ns=(FIXED_MTIME, FIXED_MTIME))
        private_repo(view, fmt, src)
        private_repo(comparison, fmt)
        before = file_snapshot(src)
        raw = git(view, f"--attr-source={second}", "diff-tree", "-r", "--no-commit-id",
                  *OPTIONS, first, second, "--").stdout
        assert raw == raw_direct
        forward = git(view, f"--attr-source={second}", "diff-tree", "-r", "--no-commit-id",
                      "--numstat", "-z", "--no-renames", "--no-ext-diff", "--no-textconv",
                      first, second, "--").stdout
        reverse = git(view, f"--attr-source={first}", "diff-tree", "-r", "--no-commit-id",
                      "--numstat", "-z", "--no-renames", "--no-ext-diff", "--no-textconv",
                      second, first, "--").stdout
        assert b"-\t-\tattrs.txt\0" in forward
        assert b"1\t1\tattrs.txt\0" in reverse
        # Production file preview uses immutable blob IDs, avoiding any
        # plaintext old/new scratch files. Check committed attributes via NUL
        # stdin and validate the exact four-line object-diff header.
        paths = parse_raw(raw, 40 if fmt == "sha1" else 64)
        record = paths[b"attrs.txt"]
        for rev, expected in [(first, b"unspecified"), (second, b"unset")]:
            attr = git(view, "check-attr", f"--source={rev}", "-z", "--stdin", "diff", input=b"attrs.txt\0").stdout
            assert attr == b"attrs.txt\0diff\0" + expected + b"\0"
        empty = git(view, "hash-object", "-w", "--stdin", input=b"").stdout.strip()
        for old, new in [(record.old_oid, record.new_oid), (empty, record.new_oid), (record.old_oid, empty)]:
            a,b=old.decode(),new.decode()
            patch=git(view,"diff","--exit-code","--full-index","--no-ext-diff","--no-textconv",
                      "--no-color","--no-renames","--unified=0","--src-prefix=a/","--dst-prefix=b/",
                      "--diff-algorithm=myers","--no-indent-heuristic",a,b,"--",check=False)
            header=f"diff --git a/{a} b/{b}\nindex {a}..{b} 100644\n--- a/{a}\n+++ b/{b}\n".encode()
            assert patch.returncode==1 and patch.stdout.startswith(header), (fmt,patch.returncode)
        assert not (view / "old").exists() and not (view / "new").exists()
        assert file_snapshot(src) == before, "private commit detail touched source files"

        # The remaining writes below only construct the disposable fixture.
        git(src, "update-index", "--no-split-index")
        (src / name).write_bytes(b"staged\r\n")
        (src / "deleted.txt").unlink()
        (src / "empty.txt").write_bytes(b"")
        (src / "binary.bin").write_bytes(b"binary\0payload")
        (src / "large.bin").write_bytes(b"x" * (BLOB_LIMIT + 1))
        (src / "long.txt").write_bytes(b"x" * (LINE_LIMIT + 1) + b"\n")
        (src / "widepatch.txt").write_bytes(b"new:" + b"y" * 100 + b"\n" + (b"y" * 100 + b"\n") * 3000)
        (src / "literal[brackets].txt").write_bytes(b"literal\n")
        git(src, "add", "--", ".")
        target = git(src, "hash-object", "-w", "--stdin", input=b"../synthetic").stdout.strip()
        git(src, "update-index", "--add", "--cacheinfo", f"120000,{target.decode()},fixture-link")
        git(src, "update-index", "--add", "--cacheinfo", f"160000,{second},fixture-gitlink")
        # Real unmerged index with all three stage entries; no merge or
        # checkout is executed against any non-fixture repository.
        conflict_oids = [git(src, "hash-object", "-w", "--stdin", input=data).stdout.strip()
                         for data in (b"base\n", b"ours\n", b"theirs\n")]
        git(src, "update-index", "--index-info",
            input=b"".join(b"100644 " + oid + b" " + str(i).encode("ascii") +
                           b"\tfixture-conflict\n" for i, oid in enumerate(conflict_oids, 1)))
        # A live worktree diff can execute a clean filter despite no-ext-diff
        # and no-textconv; demonstrate on this fixture only, not a user repo.
        (src / name).write_bytes(b"dirty worktree\n")
        (src / ".gitattributes").write_bytes(b"*.txt filter=forbidden\n")
        git(src, "config", "filter.forbidden.clean", "echo fixture > forbidden-filter-ran")
        git(src, "config", "filter.forbidden.required", "true")
        git(src, "diff", "--no-ext-diff", "--no-textconv", "--", name)
        sentinel = src / "forbidden-filter-ran"
        assert sentinel.is_file(), "fixture must demonstrate worktree filter execution"
        sentinel.unlink()
        shutil.copyfile(src / ".git/index", view / "index")
        before = file_snapshot(src)
        raw = git(view, "diff", "--cached", *OPTIONS, "--ita-invisible-in-index",
                  "--ignore-submodules=dirty", second, "--").stdout
        changes = parse_raw(raw, 40 if fmt == "sha1" else 64)
        reads = set()

        def check(path, expected):
            result, raw_bytes = capture_change(view, comparison, fmt, changes[path], reads)
            assert result == expected, (path, result, expected)
            return raw_bytes

        assert check(name.encode(), "text") == [b"old\r\n", b"staged\r\n"]
        assert check(b"literal[brackets].txt", "text") == [None, b"literal\n"]
        assert check(b"deleted.txt", "text") == [b"delete me\n", None]
        assert check(b"empty.txt", "presence-or-mode-only") == [None, b""]
        assert check(b"binary.bin", "binary") is None
        assert check(b"large.bin", "oversized-object") is None
        assert changes[b"large.bin"].new_oid not in reads, "oversized object must not be materialized"
        assert check(b"long.txt", "oversized-line") is None
        assert check(b"widepatch.txt", "oversized-diff") is None
        assert check(b"fixture-link", "unsupported-type") is None
        assert check(b"fixture-gitlink", "unsupported-type") is None
        assert check(b"fixture-conflict", "unsupported-type") is None
        assert not sentinel.exists(), "isolated object comparison executed a worktree filter"
        assert file_snapshot(src) == before, "source bytes or mtimes changed during isolated comparison"
        print(f"PASS {fmt}: immutable destination attributes, exact OID bytes, literal paths, "
              "size/type/line/diff degradation, filter not executed, source bytes/mtimes unchanged")


if __name__ == "__main__":
    for object_format in ("sha1", "sha256"):
        verify(object_format)
