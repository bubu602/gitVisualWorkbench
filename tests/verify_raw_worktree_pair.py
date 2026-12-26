"""Independent, disposable-fixture proof of a raw index -> live byte pair.

The Rust implementation additionally observes identities, rechecks source
config/index/attrs and classifies metadata-only cases. This probe does not
prove the capability implementation, ambient Git behavior, or a write plan.
"""
import hashlib
import os
from pathlib import Path
import shutil
import stat
import tempfile

from verify_object_preview import git, private_repo, blob_metadata
from verify_staged_isolation import file_snapshot

KEY = "nested/-[literal] 中文.txt"
LIMIT = 4 * 1024 * 1024


def raw_oid(fmt, body):
    return hashlib.new(fmt, b"blob " + str(len(body)).encode() + b"\0" + body).hexdigest().encode()


def verify(fmt):
    with tempfile.TemporaryDirectory(prefix="gitdock-raw-pair-src-") as a, \
         tempfile.TemporaryDirectory(prefix="gitdock-raw-pair-private-") as b:
        src, private = Path(a), Path(b)
        git(src, "init", "-q", "--template=", "-b", "main", f"--object-format={fmt}")
        git(src, "config", "--local", "--replace-all", "core.autocrlf", "false")
        git(src, "config", "--local", "--replace-all", "core.filemode",
            "false" if os.name == "nt" else "true")
        (src / "nested").mkdir()
        target = src / KEY
        indexed = b"old\r\nlast\n"
        target.write_bytes(indexed)
        git(src, "--literal-pathspecs", "add", "--", KEY)
        private_repo(private, fmt, src)
        shutil.copyfile(src / ".git/index", private / "index")
        private_before = file_snapshot(private)
        # Exact staged member object; never use live bytes through source Git.
        record = git(private, "--literal-pathspecs", "ls-files", "--stage", "-z", "--", KEY).stdout
        head, path = record[:-1].split(b"\t")
        mode, oid, stage = head.split(b" ")
        assert record.endswith(b"\0") and path == KEY.encode() and mode == b"100644" and stage == b"0"
        assert blob_metadata(private, oid) == len(indexed)
        old = git(private, "cat-file", "blob", oid.decode()).stdout
        assert old == indexed and raw_oid(fmt, old) == oid
        assert not any(os.path.lexists(src / path) for path in
                       (".gitattributes", "nested/.gitattributes", ".git/info/attributes"))
        assert file_snapshot(private) == private_before

        for payload, category in [(b"new\r\nlast", "text"), (indexed, "equal"),
                                  (b"", "text"), (b"binary\0bytes", "binary"),
                                  (b"x" * (64 * 1024 + 1), "longline")]:
            target.write_bytes(payload)  # fixture only
            before = file_snapshot(src)
            live = target.read_bytes()  # test-only, not a capability reader
            assert len(live) <= LIMIT and live == payload
            actual = "equal" if live == old else "binary" if b"\0" in live else \
                "longline" if any(len(line) > 64 * 1024 for line in live.splitlines(keepends=True)) else "text"
            assert actual == category
            # No -w, no path/filters; same raw bytes and no new object.
            expected_oid = raw_oid(fmt, live)
            assert git(private, "hash-object", "--no-filters", "--stdin", input=live).stdout.strip() == expected_oid
            assert file_snapshot(src) == before and file_snapshot(private) == private_before

        target.unlink()
        before = file_snapshot(src)
        assert not target.exists()  # absent is not a present empty blob
        assert file_snapshot(src) == before and file_snapshot(private) == private_before
        if os.name != "nt":
            target.write_bytes(indexed)
            target.chmod(0o755)
            before = file_snapshot(src)
            assert stat.S_IMODE(target.stat().st_mode) & stat.S_IXUSR and mode == b"100644"
            assert file_snapshot(src) == before
        else:
            records = git(private, "config", "--file", "-", "--no-includes", "--null", "--list",
                          input=(src / ".git/config").read_bytes()).stdout
            assert b"core.filemode\nfalse\0" in records
        print(f"PASS {fmt}: raw CRLF/no-final-LF bytes, equal/empty/missing/binary/long-line, "
              "mode profile and no source/private object mutation")


if __name__ == "__main__":
    for fmt in ("sha1", "sha256"):
        verify(fmt)
