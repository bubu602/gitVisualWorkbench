"""Private-index attribute fallback and conservative absence profile.

Only disposable repositories; tests the Git CLI contract independently,
not Rust capability acquisition, ambient configuration or a write gate.
No command interprets a real repository or executes a configured filter.
"""
from pathlib import Path
import hashlib
import os
import shutil
import tempfile

from verify_object_preview import git, private_repo, blob_metadata
from verify_staged_isolation import file_snapshot

KEY = "nested/-[literal] 中文.txt"
KEY_BYTES = KEY.encode("utf-8")
NAMES = ("diff", "filter", "text", "eol", "working-tree-encoding", "ident", "crlf")
ATTR_PATHS = (".gitattributes", "nested/.gitattributes")
LIMIT = 64 * 1024


def attributes(root, cached):
    cmd = ["check-attr"] + (["--cached"] if cached else []) + ["-z", "--stdin", *NAMES]
    result = git(root, *cmd, input=KEY_BYTES + b"\0")
    assert not result.stderr and len(result.stdout) <= LIMIT
    assert result.stdout.endswith(b"\0")
    items = result.stdout[:-1].split(b"\0")
    assert len(items) == 3 * len(NAMES)
    out = {}
    for path, name, value in zip(items[::3], items[1::3], items[2::3]):
        assert path == KEY_BYTES and name.decode("ascii") in NAMES and name not in out
        out[name] = value
    return out


def eligible(values):
    return all(value in ((b"set", b"unspecified") if name == b"diff" else (b"unspecified",))
               for name, value in values.items())


def source_absent(root):
    # This fixture-only check is NOT a capability/symlink/race-proof reader.
    return not any(os.path.lexists(root / p)
                   for p in (*ATTR_PATHS, ".git/info/attributes", ".git/commondir"))


def member(root, name, fmt):
    out = git(root, "--literal-pathspecs", "ls-files", "--stage", "--debug", "--sparse", "-z",
              "--", name).stdout
    if not out:
        return None
    header, rest = out.split(b"\0", 1)
    record, raw_path = header.split(b"\t", 1)
    mode, oid, stage = record.split(b" ")
    assert raw_path == name.encode() and len(oid) == (40 if fmt == "sha1" else 64)
    if stage != b"0" or mode not in (b"100644", b"100755") or not rest.endswith(b"\tflags: 0\n"):
        return "unsupported"
    return oid


def verify(fmt):
    with tempfile.TemporaryDirectory(prefix="gitdock-attr-source-") as a, \
         tempfile.TemporaryDirectory(prefix="gitdock-attr-private-") as b:
        src, private = Path(a), Path(b)
        git(src, "init", "-q", "--template=", "-b", "main", f"--object-format={fmt}")
        git(src, "config", "--local", "--replace-all", "core.autocrlf", "false")
        (src / "nested").mkdir()
        (src / KEY).write_bytes(b"index bytes\n")
        root_attr, nested_attr = (src / path for path in ATTR_PATHS)
        root_attr.write_bytes(b"*.txt diff\n")
        nested_attr.write_bytes(b"*.other text\n")
        git(src, "--literal-pathspecs", "add", "--", KEY, *ATTR_PATHS)
        root_attr.unlink()
        nested_attr.unlink()
        (src / KEY).write_bytes(b"dirty live bytes\n")
        private_repo(private, fmt, src)

        def refresh():
            shutil.copyfile(src / ".git/index", private / "index")

        refresh()
        before = file_snapshot(src)
        assert source_absent(src)
        expected = attributes(src, False)  # native lookup, disposable fixture only
        actual = attributes(private, True)
        assert expected == actual and actual[b"diff"] == b"set" and eligible(actual)
        for name in ATTR_PATHS:
            oid = member(private, name, fmt)
            assert isinstance(oid, bytes)
            size = blob_metadata(private, oid)
            body = git(private, "cat-file", "blob", oid.decode()).stdout
            assert len(body) == size and size <= LIMIT
            h = hashlib.new(fmt, b"blob " + str(size).encode() + b"\0" + body).hexdigest()
            assert h.encode() == oid
        assert file_snapshot(src) == before

        # Live empty files suppress fallback, and local info attrs override it.
        root_attr.write_bytes(b"")
        before = file_snapshot(src)
        assert not source_absent(src) and attributes(src, False)[b"diff"] == b"unspecified"
        assert attributes(private, True) == actual and file_snapshot(src) == before
        root_attr.unlink()
        info = src / ".git/info/attributes"
        info.parent.mkdir(exist_ok=True)
        info.write_bytes(b"*.txt text eol=lf\n")
        before = file_snapshot(src)
        assert not source_absent(src) and not eligible(attributes(src, False))
        assert attributes(private, True) == actual and file_snapshot(src) == before
        info.unlink()

        # Staged conversion rule is relevant even when its worktree file is absent.
        root_attr.write_bytes(b"*.txt text eol=lf\n")
        git(src, "--literal-pathspecs", "add", "--", ".gitattributes")
        root_attr.unlink()
        refresh()
        before = file_snapshot(src)
        assert source_absent(src)
        values = attributes(private, True)
        assert values == attributes(src, False) and not eligible(values)
        assert file_snapshot(src) == before

        # All flags, and oversized inputs, fail closed before evaluation.
        root_attr.write_bytes(b"*.txt diff\n")
        git(src, "add", "--", ".gitattributes")
        git(src, "update-index", "--skip-worktree", "--", ".gitattributes")
        root_attr.unlink()
        refresh()
        before = file_snapshot(src)
        assert member(private, ".gitattributes", fmt) == "unsupported"
        assert file_snapshot(src) == before
        git(src, "update-index", "--no-skip-worktree", "--", ".gitattributes")
        root_attr.write_bytes(b"#" * (LIMIT + 1))
        git(src, "add", "--", ".gitattributes")
        root_attr.unlink()
        refresh()
        before = file_snapshot(src)
        oid = member(private, ".gitattributes", fmt)
        assert isinstance(oid, bytes) and blob_metadata(private, oid) > LIMIT
        assert file_snapshot(src) == before

        # No fixture-side Git operation that could invoke a filter after
        # hostile config is set. Only private member and attribute queries.
        root_attr.write_bytes(b"*.txt filter=forbidden\n")
        git(src, "add", "--", ".gitattributes")
        root_attr.unlink()
        git(src, "config", "filter.forbidden.clean", "echo unexpected > forbidden-filter-ran")
        git(src, "config", "filter.forbidden.required", "true")
        refresh()
        before = file_snapshot(src)
        assert attributes(private, True)[b"filter"] == b"forbidden"
        assert not eligible(attributes(private, True))
        assert file_snapshot(src) == before
        assert not (src / "forbidden-filter-ran").exists()
        assert not (private / "forbidden-filter-ran").exists()
        print(f"PASS {fmt}: private staged fallback vs live/info precedence, exact attrs, "
              "flags/64 KiB/filter rejection, source hashes/mtimes unchanged")


if __name__ == "__main__":
    from verify_case_attribute_policy import verify as verify_case_policy

    for fmt in ("sha1", "sha256"):
        verify(fmt)
        verify_case_policy(fmt)
