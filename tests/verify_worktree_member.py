"""Private-index member CLI contract. Writes only within disposable fixtures.

Git's debug output is version-sensitive; verify the exact grammar relied on
by the narrow Rust parser without feeding any source repository to Git's
query. This is not production membership acquisition or permission.
"""
import re
import shutil
import tempfile
from pathlib import Path

from verify_object_preview import git, private_repo
from verify_staged_isolation import file_snapshot


# Path NUL is parsed separately: raw tabs/newlines in the name are not
# delimiters in the debug fields.
DEBUG = re.compile(
    rb"  ctime: [0-9]+:[0-9]+\n  mtime: [0-9]+:[0-9]+\n"
    rb"  dev: [0-9]+\tino: [0-9]+\n  uid: [0-9]+\tgid: [0-9]+\n"
    rb"  size: [0-9]+\tflags: ([0-9a-f]+)\n"
)


def one_record(output, name, oid_len):
    front, zero, tail = output.partition(b"\0")
    header, tab, key = front.partition(b"\t")
    assert zero and tab and key == name.encode("utf-8")
    mode, oid, stage = header.split(b" ")
    assert len(oid) == oid_len and re.fullmatch(rb"[0-9a-f]+", oid)
    match = DEBUG.fullmatch(tail)
    assert match, repr(tail)
    return mode, oid, stage, int(match[1], 16)


def verify(fmt):
    with tempfile.TemporaryDirectory(prefix="gitdock-member-src-") as source, \
         tempfile.TemporaryDirectory(prefix="gitdock-member-copy-") as private:
        src, scratch = Path(source), Path(private)
        git(src, "init", "-q", "--template=", "-b", "main", f"--object-format={fmt}")
        git(src, "config", "core.autocrlf", "false")
        names = ["-[literal] 中文.txt", "empty", "intent", "assume", "skip", "executable"]
        for name in names:
            (src / name).write_bytes(b"" if name == "empty" else b"fixture\n")
        git(src, "add", "--", *[n for n in names if n not in ("intent", names[0])])
        git(src, "--literal-pathspecs", "add", "--", names[0])
        git(src, "add", "-N", "--", "intent")
        git(src, "update-index", "--assume-unchanged", "--", "assume")
        git(src, "update-index", "--skip-worktree", "--", "skip")
        git(src, "update-index", "--chmod=+x", "--", "executable")
        # Stage conflict records before configuring the filter sentinel.
        oid = git(src, "hash-object", "-w", "--stdin", input=b"conflict\n").stdout.strip()
        git(src, "update-index", "--index-info", input=b"100644 " + oid +
            b" 1\tconflict\n100644 " + oid + b" 2\tconflict\n100644 " + oid + b" 3\tconflict\n")
        (src / names[0]).write_bytes(b"LIVE SECRET\n")
        (src / ".gitattributes").write_bytes(b"* filter=forbidden\n")
        git(src, "config", "filter.forbidden.clean", "echo unexpected > forbidden-filter-ran")
        git(src, "config", "filter.forbidden.required", "true")
        private_repo(scratch, fmt, src)
        shutil.copyfile(src / ".git/index", scratch / "index")
        before = file_snapshot(src)

        def query(name):
            # Literal pathspec and exact byte matching in the consumer. No
            # source config, worktree, or source index is supplied to Git.
            return git(scratch, "--literal-pathspecs", "ls-files", "--stage",
                       "--debug", "--sparse", "-z", "--", name).stdout

        width = 40 if fmt == "sha1" else 64
        normal = one_record(query(names[0]), names[0], width)
        empty = one_record(query("empty"), "empty", width)
        intent = one_record(query("intent"), "intent", width)
        assert normal[0] == empty[0] == b"100644"
        assert normal[2:] == empty[2:] == (b"0", 0)
        # Match the source of the Rust caller's staged row in the same
        # private snapshot, not an arbitrary object ID or live path.
        staged = git(scratch, "diff", "--cached", "--raw", "-z", "--no-abbrev",
                     "--no-renames", "--no-ext-diff", "--no-textconv",
                     "--no-color", "--ita-invisible-in-index",
                     "--ignore-submodules=dirty", "--").stdout.split(b"\0")
        for name, member, data in ((names[0], normal, b"fixture\n"), ("empty", empty, b"")):
            key = name.encode("utf-8")
            rows = [h for h, k in zip(staged[0::2], staged[1::2]) if k == key]
            assert len(rows) == 1
            fields = rows[0].split()
            assert fields[1] == member[0] and fields[3] == member[1]
            oid_text = member[1].decode("ascii")
            assert git(scratch, "cat-file", "-t", oid_text).stdout.strip() == b"blob"
            contents = git(scratch, "cat-file", "blob", oid_text).stdout
            assert contents == data
            assert git(scratch, "hash-object", "--stdin", input=contents).stdout.strip() == member[1]

        # ITA has same empty blob as a real tracked empty file; flags matter.
        assert intent[1] == empty[1] and intent[2] == b"0" and intent[3] & 0x20000000
        assert one_record(query("assume"), "assume", width)[3] & 0x8000
        assert one_record(query("skip"), "skip", width)[3] & 0x40000000
        assert one_record(query("executable"), "executable", width)[0::2] == (b"100755", b"0")
        assert query("missing") == b""
        conflict = query("conflict")
        assert conflict.count(b"\tconflict\0") == 3
        assert file_snapshot(src) == before and not (src / "forbidden-filter-ran").exists()
        print(f"PASS {fmt}: exact private index membership, empty vs intent, flags, conflict, "
              "staged row/blob hash binding, source hashes/mtimes unchanged, filter not executed")


if __name__ == "__main__":
    for fmt in ("sha1", "sha256"):
        verify(fmt)
