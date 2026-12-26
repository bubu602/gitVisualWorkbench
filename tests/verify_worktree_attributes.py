"""Disposable Git probe for safe worktree-attribute acquisition.

No user repository arguments. A private worktree contains only a copied
fixture index/attribute files and an object-directory read alternate. Never
executes configured filters, never runs status/diff against source worktree,
and does not claim that production attribute or configuration capture exists.
"""
from pathlib import Path
import os
import shutil
import tempfile

from verify_object_preview import git
from verify_staged_isolation import file_snapshot

ATTRS = ("diff", "filter", "text", "eol", "working-tree-encoding", "ident", "crlf")
PATH = b"nested/[literal] file.txt"


def attrs(root, *options):
    out = git(root, "check-attr", *options, "-z", "--stdin", *ATTRS, input=PATH + b"\0").stdout
    fields = out.removesuffix(b"\0").split(b"\0")
    assert len(fields) == 3 * len(ATTRS)
    result = {}
    for name, attr, value in zip(fields[::3], fields[1::3], fields[2::3]):
        assert name == PATH and attr.decode() in ATTRS and attr not in result
        result[attr] = value
    assert set(result) == {v.encode() for v in ATTRS}
    return result


def raw_eligible(values):
    # Conservative exploratory subset: only default text semantics. Not a
    # sufficient permission: actual effective config (autocrlf, eol, filemode,
    # external includes, global/system attributes, etc.) must also be verified.
    return values[b"diff"] in (b"set", b"unspecified") and all(
        values[a.encode()] == b"unspecified" for a in ATTRS if a != "diff")


def verify(fmt):
    with tempfile.TemporaryDirectory(prefix="gitdock-attrs-source-") as source, \
         tempfile.TemporaryDirectory(prefix="gitdock-attrs-private-") as copy:
        src, view = Path(source), Path(copy)
        git(src, "init", "-q", "-b", "main", f"--object-format={fmt}")
        for key, value in (("user.name", "Fixture"), ("user.email", "fixture@example.invalid"),
                           ("core.autocrlf", "false"), ("commit.gpgsign", "false")):
            git(src, "config", key, value)
        (src / "nested").mkdir()
        (src / PATH.decode()).write_bytes(b"original\r\n")
        # Commit root (filter attribute absent) and nested attrs. The fixture
        # deliberately changes the index and live attrs after committing.
        (src / ".gitattributes").write_bytes(b"*.txt diff\n")
        (src / "nested/.gitattributes").write_bytes(b"*.txt -diff\n")
        git(src, "add", "--", ".")
        git(src, "commit", "-qm", "committed attrs")
        commit = git(src, "rev-parse", "HEAD").stdout.strip().decode()
        (src / "nested/.gitattributes").write_bytes(b"*.txt text eol=lf\n")
        git(src, "add", "--", "nested/.gitattributes")
        (src / "nested/.gitattributes").write_bytes(b"*.txt filter=fixture ident\n")
        # This executable filter would create a sentinel if actually run.
        # Never call a source worktree diff/status or add after configuring it.
        git(src, "config", "filter.fixture.clean", "echo unexpected > filter-ran")
        git(src, "config", "filter.fixture.required", "true")
        git(src, "config", "core.autocrlf", "true")
        (src / ".git/info/attributes").write_bytes(b"nested/* -diff\n")
        (src / PATH.decode()).write_bytes(b"different live bytes\r\n")
        sentinel = src / "filter-ran"
        before = file_snapshot(src)

        git(view, "init", "-q", "-b", "main", f"--object-format={fmt}")
        (view / ".git/objects/info/alternates").write_text(
            (src / ".git/objects").resolve().as_posix() + "\n", encoding="utf-8", newline="\n")
        shutil.copyfile(src / ".git/index", view / ".git/index")
        # No source config and no source file contents are needed to query
        # attribute values. Private index is interpreted only in private repo.
        assert b"filter.fixture" not in (view / ".git/config").read_bytes()
        staged = attrs(view, "--cached")
        committed = attrs(view, f"--source={commit}")
        assert staged[b"text"] == b"set" and staged[b"eol"] == b"lf"
        assert committed[b"diff"] == b"unset" and committed[b"filter"] == b"unspecified"
        assert not raw_eligible(staged) and not raw_eligible(committed)

        (view / "nested").mkdir()
        for name in (".gitattributes", "nested/.gitattributes", ".git/info/attributes"):
            shutil.copyfile(src / name, view / name)
        observed = attrs(view)
        assert observed[b"diff"] == b"unset"  # info/attributes highest priority
        assert observed[b"filter"] == b"fixture" and observed[b"ident"] == b"set"
        assert not raw_eligible(observed)
        assert not (view / PATH.decode()).exists()  # no plaintext file copied
        assert not (view / "filter-ran").exists() and not sentinel.exists()
        # Missing worktree attributes fall back to private index: a missing
        # .gitattributes file must not be interpreted as default semantics.
        (view / ".git/info/attributes").unlink()
        (view / "nested/.gitattributes").unlink()
        fallback = attrs(view)
        assert fallback[b"text"] == b"set" and fallback[b"eol"] == b"lf"
        assert not raw_eligible(fallback)
        # A fully absent/default attribute profile can pass the attribute
        # subset only; source autocrlf policy remains a separate gate.
        (view / "nested/.gitattributes").write_bytes(b"*.txt !text !eol !filter !ident\n")
        ordinary = attrs(view)
        assert raw_eligible(ordinary)
        assert b"true" in (src / ".git/config").read_bytes()
        assert file_snapshot(src) == before, "attribute observation changed source bytes/mtime"
        print(f"PASS {fmt}: committed/index/live/info precedence, absent attr fallback, "
              "literal path, filter not invoked, source bytes/mtimes unchanged")


if __name__ == "__main__":
    for fmt in ("sha1", "sha256"):
        verify(fmt)
