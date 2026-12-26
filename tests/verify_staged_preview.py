"""Disposable private-index preview contract (not a compiled-core test)."""
import hashlib
import shutil
import tempfile
from pathlib import Path

from verify_object_preview import git, private_repo, parse_raw, OPTIONS
from verify_staged_isolation import file_snapshot

KEY = "中文 - [literal].txt"
DIFF = ("diff", "--exit-code", "--full-index", "--no-ext-diff", "--no-textconv",
        "--no-color", "--no-renames", "--unified=0", "--src-prefix=a/", "--dst-prefix=b/",
        "--diff-algorithm=myers", "--no-indent-heuristic")


def verify(fmt):
    with tempfile.TemporaryDirectory(prefix="gitdock-staged-preview-") as tmp:
        root = Path(tmp)
        src, scratch = root / "source", root / "private"
        src.mkdir()
        scratch.mkdir()
        git(src, "init", "-q", "--template=", "-b", "main", f"--object-format={fmt}")
        for key, value in (("user.name", "Fixture"), ("user.email", "fixture@example.invalid"),
                           ("core.autocrlf", "false"), ("commit.gpgsign", "false")):
            git(src, "config", key, value)
        for name, body in ((KEY, b"head line\n"), ("binary.txt", b"head\n"), ("delete.txt", b"delete me\n")):
            (src / name).write_bytes(body)
        git(src, "add", "--", ".")
        git(src, "commit", "-qm", "head")
        head = git(src, "rev-parse", "HEAD").stdout.strip().decode("ascii")
        (src / KEY).write_bytes(b"staged line\n")
        (src / "binary.txt").write_bytes(b"staged\n")
        (src / "delete.txt").unlink()
        (src / "added.txt").write_bytes(b"added\n")
        (src / ".gitattributes").write_bytes(b"binary.txt -diff\n")
        git(src, "add", "--", ".")
        # Prebuild the replacement index before configuring any live filters.
        source_index = src / ".git/index"
        original_index = source_index.read_bytes()
        git(src, "update-index", "--force-remove", "--", KEY)
        changed_index = source_index.read_bytes()
        assert original_index != changed_index
        source_index.write_bytes(original_index)
        (src / KEY).write_bytes(b"LIVE WORKTREE SECRET\n")
        (src / ".gitattributes").write_bytes(b"* diff filter=fixture\n")
        git(src, "config", "filter.fixture.clean", "echo unexpected > filter-ran")
        git(src, "config", "filter.fixture.required", "true")
        before = file_snapshot(src)
        private_repo(scratch, fmt, src)
        index = scratch / "index"
        shutil.copyfile(src / ".git/index", index)
        digest = hashlib.sha256(index.read_bytes()).digest()
        raw = git(scratch, "diff", "--cached", *OPTIONS, "--ita-invisible-in-index",
                  "--ignore-submodules=dirty", head, "--").stdout
        changes = parse_raw(raw, 40 if fmt == "sha1" else 64)
        for key, expected in ((KEY, b"unspecified"), ("binary.txt", b"unset")):
            raw_key = key.encode()
            result = git(scratch, "check-attr", "--cached", "-z", "--stdin", "diff",
                         input=raw_key+b"\0").stdout
            assert result == raw_key + b"\0diff\0" + expected + b"\0"
        def preview(key, removed, added):
            c = changes[key.encode()]
            a,b = c.old_oid.decode("ascii"),c.new_oid.decode("ascii")
            if not c.old_mode or not c.new_mode:
                empty = git(scratch, "hash-object", "-w", "--stdin", input=b"").stdout.strip().decode("ascii")
                a = a if c.old_mode else empty
                b = b if c.new_mode else empty
            result = git(scratch, *DIFF, a, b, "--", check=False)
            assert result.returncode == 1
            header = f"diff --git a/{a} b/{b}\nindex {a}..{b} 100644\n--- a/{a}\n+++ b/{b}\n".encode()
            assert result.stdout.startswith(header)
            patch = result.stdout[len(header):]
            assert b"LIVE WORKTREE SECRET" not in patch
            if removed is not None:
                assert b"-"+removed in patch
            if added is not None:
                assert b"+"+added in patch
        preview(KEY, b"head line\n", b"staged line\n")
        preview("delete.txt", b"delete me\n", None)
        preview("added.txt", None, b"added\n")
        assert hashlib.sha256((src/".git/index").read_bytes()).digest() == digest
        assert file_snapshot(src) == before and not (src / "filter-ran").exists()
        # A new copy after the fixture index changes cannot match old digest.
        source_index.write_bytes(changed_index)
        assert not (src / "filter-ran").exists()
        assert hashlib.sha256(source_index.read_bytes()).digest() != digest
        print(f"PASS {fmt}: HEAD/index blob-only patches, cached attributes in bare view, "
              "literal path, no live content/filter, source bytes and mtime unchanged, stale index digest")


if __name__ == "__main__":
    for fmt in ("sha1","sha256"):
        verify(fmt)
