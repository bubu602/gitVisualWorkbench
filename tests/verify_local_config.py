"""Private local-config parsing contract; disposable fixtures only.

No real repository is accepted. This tests the isolated CLI grammar and
include handling, not the Rust acquisition primitive or effective config.
"""
from pathlib import Path
import tempfile

from verify_object_preview import git
from verify_staged_isolation import file_snapshot

MAX_BYTES = 64 * 1024


def parse(scratch, data, *, check=True):
    # Stream observed bytes from memory; source paths and credentials never
    # become command arguments or persist in a scratch copy. Neither --local
    # nor --includes is used; the common helper also isolates ambient config.
    assert len(data) <= MAX_BYTES
    result = git(scratch, "config", "--file", "-", "--no-includes",
                 "--null", "--list", input=data, check=check)
    if not check:
        return result
    assert not result.stderr
    assert len(result.stdout) <= MAX_BYTES
    assert result.stdout.endswith(b"\0")
    return [tuple(record.split(b"\n", 1))
            for record in result.stdout[:-1].split(b"\0")]


def verify(fmt):
    with tempfile.TemporaryDirectory(prefix="gitdock-config-src-") as source, \
         tempfile.TemporaryDirectory(prefix="gitdock-config-copy-") as private:
        src, scratch = Path(source), Path(private)
        git(src, "init", "-q", "--template=", "-b", "main", f"--object-format={fmt}")
        git(src, "config", "--local", "core.autocrlf", "false")
        # The include target is deliberately malformed. Reading it would
        # make parsing fail. The directive itself has to remain visible to
        # the conservative policy; the observed config is data, not effective
        # config and its values must never authorize filters or writes.
        target = src / "fixture-include.cfg"
        target.write_bytes(b"[invalid section\n")
        git(src, "config", "--local", "include.path", target.resolve().as_posix())
        cfg = src / ".git/config"
        original = cfg.read_bytes()
        assert len(original) <= MAX_BYTES
        before = file_snapshot(src)
        entries = parse(scratch, original)
        assert (b"core.autocrlf", b"false") in entries
        assert any(row[0] == b"include.path" for row in entries)
        # --file does not load the command wrapper's -c values.
        assert not any(row[0] in (b"core.attributesfile", b"core.fsmonitor",
                                 b"maintenance.auto") for row in entries)
        if fmt == "sha256":
            assert (b"extensions.objectformat", b"sha256") in entries
        assert file_snapshot(src) == before
        # A source replacement does not change the in-memory observation; it is
        # stale and requires reacquisition, even though parsing remains safe.
        cfg.write_bytes(original + b"\n[core]\n autocrlf = true\n")
        changed = file_snapshot(src)
        assert parse(scratch, original) == entries
        assert cfg.read_bytes() != original
        assert file_snapshot(src) == changed
        # Preserve duplicate values and bare-key grammar, not last-value
        # guessing. Malformed data must return nonzero, not partial success.
        records = parse(scratch, b"[core]\n autocrlf = false\n autocrlf = false\n bareflag\n")
        assert records.count((b"core.autocrlf", b"false")) == 2
        assert (b"core.bareflag",) in records
        assert parse(scratch, b"[core\n invalid", check=False).returncode != 0
        assert file_snapshot(src) == changed
        print(f"PASS {fmt}: private stdin --file config, no includes, duplicate/bare keys preserved, "
              "malformed rejected, source snapshot unchanged, changed source remains stale")


if __name__ == "__main__":
    for fmt in ("sha1", "sha256"):
        verify(fmt)
