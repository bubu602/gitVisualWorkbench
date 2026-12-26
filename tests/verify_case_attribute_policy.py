"""Verify case-folded attributes and byte conversion with disposable Git fixtures."""

import hashlib
from pathlib import Path
import shutil
import tempfile

from verify_object_preview import git, private_repo
from verify_staged_isolation import file_snapshot


def oid(body, fmt):
    return hashlib.new(fmt, b"blob " + str(len(body)).encode() + b"\0" + body).hexdigest().encode()


def verify(fmt):
    with tempfile.TemporaryDirectory(prefix="gitdock-case-attributes-") as directory:
        root = Path(directory)
        source, private = root / "source", root / "private"
        source.mkdir()
        private.mkdir()
        git(source, "init", "-q", "--template=", f"--object-format={fmt}")
        git(source, "config", "--local", "--replace-all", "core.autocrlf", "false")
        git(source, "config", "--local", "--replace-all", "core.ignorecase", "true")
        (source / ".gitattributes").write_bytes(b"FOO.TXT text\n")
        git(source, "add", "--", ".gitattributes")
        private_repo(private, fmt, source)
        shutil.copyfile(source / ".git/index", private / "index")
        before = file_snapshot(root)
        args = ("check-attr", "--cached", "-z", "text", "--", "foo.txt")
        assert git(source, *args).stdout == b"foo.txt\0text\0set\0"
        assert git(private, "-c", "core.ignorecase=false", *args).stdout == b"foo.txt\0text\0unspecified\0"
        assert git(private, "-c", "core.ignorecase=true", *args).stdout == b"foo.txt\0text\0set\0"

        # Exercise the actual built-in conversion in a fixture with no
        # external filter configuration. No object is written.
        live = b"same\r\nbytes\r\n"
        hash_args = ("hash-object", "--path=foo.txt", "--stdin")
        assert git(source, *hash_args, input=live).stdout.strip() == oid(b"same\nbytes\n", fmt)
        assert git(source, "-c", "core.ignorecase=false", *hash_args, input=live).stdout.strip() == oid(live, fmt)
        assert file_snapshot(root) == before
        print(f"PASS {fmt}: ignorecase changes attributes and CRLF conversion, fixture unchanged")


if __name__ == "__main__":
    for fmt in ("sha1", "sha256"):
        verify(fmt)
