"""Experimental byte-preserving worktree policy checks; disposable fixtures.

All conversion comparisons run only in a fresh Git repository whose config
and attributes are controlled by this fixture. No filter is configured or
run in the conversion probe. No actual user repo/config is accepted. The
conservative policy is not a production authorization or an index recheck.
"""
import tempfile
from pathlib import Path

from verify_object_preview import git
from verify_staged_isolation import file_snapshot
from verify_worktree_attributes import PATH, attrs, raw_eligible


def local_entries(root):
    # --no-includes deliberately does NOT load include targets. Inspect the
    # directive itself and reject it instead of treating omitted values as
    # defaults. --null emits key LF value NUL; a bare key has no value.
    result = git(root, "config", "--local", "--no-includes", "--null", "--list").stdout
    assert result.endswith(b"\0")
    pairs = []
    for item in result[:-1].split(b"\0"):
        key, sep, value = item.partition(b"\n")
        assert key and b"\n" not in key
        pairs.append((key.lower(), value if sep else None))
    return pairs


def eligible_config(entries):
    # Deliberately small initial subset. No default inferred from an absent
    # value, no duplicate or contradictory values, no includes, no conversion
    # driver, no alternate attribute file or worktree-local config. A real
    # core must acquire the actual effective source config securely and recheck
    # it; this function receives only fixture-local records, not that evidence.
    if [value for key, value in entries if key == b"core.autocrlf"] != [b"false"]:
        return False
    forbidden = {b"core.attributesfile", b"core.eol", b"core.safecrlf",
                 b"extensions.worktreeconfig", b"core.worktree"}
    return not any(key in forbidden or key.startswith(
        (b"include.", b"includeif.", b"filter.")) for key, _ in entries)


def hashes(root, content):
    # --path gives Git normal per-path built-in normalization semantics.
    # No -w: neither command writes an object. The only content is synthetic;
    # never use this lookup against arbitrary repo config or filter drivers.
    raw = git(root, "hash-object", "--no-filters", "--stdin", input=content).stdout.strip()
    normalized = git(root, "hash-object", "--stdin", "--path=" + PATH.decode(),
                     input=content).stdout.strip()
    return raw, normalized


def verify(fmt):
    with tempfile.TemporaryDirectory(prefix="gitdock-raw-policy-") as path:
        root = Path(path)
        git(root, "init", "-q", "--template=", "-b", "main", f"--object-format={fmt}")
        (root / "nested").mkdir()
        attribute = root / "nested/.gitattributes"
        payload = b"first\r\nsecond\r\n"
        git(root, "config", "--local", "core.autocrlf", "false")
        assert eligible_config(local_entries(root)) and raw_eligible(attrs(root))
        before = file_snapshot(root)
        for data in (payload, b"first\nsecond\n", b"only\rcarriage",
                     b"binary\x00\r\n", "中文\r\n".encode()):
            raw, normalized = hashes(root, data)
            assert raw == normalized
        assert file_snapshot(root) == before

        # Even with every attribute unspecified, autocrlf true/input changes
        # content, so a raw digest comparison cannot be interpreted as Git's
        # normalized working-tree comparison under these settings.
        for value in ("true", "input"):
            git(root, "config", "--local", "core.autocrlf", value)
            assert raw_eligible(attrs(root)) and not eligible_config(local_entries(root))
            before = file_snapshot(root)
            raw, normalized = hashes(root, payload)
            assert raw != normalized
            assert file_snapshot(root) == before
        git(root, "config", "--local", "core.autocrlf", "false")

        # Built-in attributes also change raw bytes while autocrlf is false.
        for profile, data in (
            (b"*.txt text eol=lf\n", payload),
            (b"*.txt ident\n", b"before $Id: aabbcc $ after\n"),
            (b"*.txt working-tree-encoding=UTF-16LE\n", "text\r\n".encode("utf-16le")),
        ):
            attribute.write_bytes(profile)
            assert eligible_config(local_entries(root)) and not raw_eligible(attrs(root))
            before = file_snapshot(root)
            raw, normalized = hashes(root, data)
            assert raw != normalized
            assert file_snapshot(root) == before
        # Detect custom filters as unsupported. Don't exercise hash-object
        # with any custom filter specified, not even in this fixture.
        attribute.write_bytes(b"*.txt filter=unknown\n")
        assert not raw_eligible(attrs(root))
        attribute.unlink()

        # Repeated values are ambiguous for the deliberately restricted policy;
        # a config include must be refused even though --no-includes omits its
        # contents. The include target stays inside the disposable fixture.
        git(root, "config", "--local", "--add", "core.autocrlf", "false")
        assert not eligible_config(local_entries(root))
        git(root, "config", "--local", "--unset-all", "core.autocrlf")
        assert not eligible_config(local_entries(root))
        git(root, "config", "--local", "core.autocrlf", "false")
        included = root / "fixture-included.cfg"
        included.write_text("[core]\n\tautocrlf = true\n", encoding="utf-8")
        git(root, "config", "--local", "include.path", included.as_posix())
        entries = local_entries(root)
        assert [v for k, v in entries if k == b"core.autocrlf"] == [b"false"]
        assert not eligible_config(entries)
        git(root, "config", "--local", "--unset", "include.path")
        for key, value in (("core.attributesFile", "fixture.attrs"),
                           ("core.eol", "lf"), ("core.safecrlf", "warn"),
                           ("extensions.worktreeConfig", "true"),
                           ("filter.unknown.clean", "unused")):
            git(root, "config", "--local", key, value)
            assert not eligible_config(local_entries(root))
            git(root, "config", "--local", "--unset", key)
        assert eligible_config(local_entries(root))
        print(f"PASS {fmt}: default raw subset, autocrlf, text/eol, ident, encoding, "
              "duplicate/include/config rejection; fixture hashes/mtimes unchanged on lookup")


if __name__ == "__main__":
    for fmt in ("sha1", "sha256"):
        verify(fmt)
