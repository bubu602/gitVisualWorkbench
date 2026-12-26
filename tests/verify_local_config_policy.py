"""Hostile config grammar/expansion probe; only disposable fixtures.

This is independent CLI evidence, not a Rust build or an effective-config
evaluation. The production candidate uses a streaming 64 KiB stdout limit;
the intentionally small synthetic probe captures its known ~93 KiB output
to demonstrate why the independent limit is required.
"""
from pathlib import Path
import tempfile

from verify_object_preview import git
from verify_staged_isolation import file_snapshot

LIMIT = 64 * 1024


def isolated_parse(scratch, data):
    return git(scratch, f"--git-dir={scratch}", "config", "--file", "-", "--no-includes",
               "--null", "--list", input=data, check=False)


def verify(fmt):
    with tempfile.TemporaryDirectory(prefix="gitdock-cfg-policy-src-") as source, \
         tempfile.TemporaryDirectory(prefix="gitdock-cfg-policy-private-") as private:
        src, scratch = Path(source), Path(private)
        git(src, "init", "-q", "--template=", "-b", "main",
            f"--object-format={fmt}")
        git(src, "config", "--local", "--replace-all", "core.autocrlf", "false")
        cfg = src / ".git/config"
        good = cfg.read_bytes()
        baseline = file_snapshot(src)
        result = isolated_parse(scratch, good)
        assert result.returncode == 0 and not result.stderr
        assert b"core.autocrlf\nfalse\0" in result.stdout
        assert len(result.stdout) <= LIMIT
        assert file_snapshot(src) == baseline

        # A source metadata query can parse a local include. The explicit
        # private Git directory and stdin configuration query still return
        # the directive alone, allowing the core to reject it beforehand.
        (src / "malformed-include.cfg").write_bytes(b"[broken\n")
        included = good + b"\n[include]\n path = ../malformed-include.cfg\n"
        cfg.write_bytes(included)
        before = file_snapshot(src)
        metadata_statuses = []
        for args in (("rev-parse", "--path-format=absolute", "--git-path", "objects"),
                     ("symbolic-ref", "--quiet", "HEAD")):
            query = git(src, *args, check=False)
            if query.returncode != 0:
                assert query.returncode == 128 and b"malformed-include.cfg" in query.stderr
            metadata_statuses.append(query.returncode)
        observed = isolated_parse(scratch, included)
        assert observed.returncode == 0 and not observed.stderr
        assert b"include.path\n../malformed-include.cfg\0" in observed.stdout
        assert file_snapshot(src) == before

        # Git can accept malformed embedded NUL and return the same record
        # as the valid value. Reject raw NUL before invoking the parser;
        # a future Git that itself rejects the input is also safe.
        nul = b"[core]\n autocrlf = false\0true\n"
        cfg.write_bytes(nul)
        before = file_snapshot(src)
        raw = isolated_parse(scratch, nul)
        if raw.returncode == 0:
            assert raw.stdout == b"core.autocrlf\nfalse\0"
        assert b"\0" in nul
        assert file_snapshot(src) == before

        # Long subsection names are repeated in every expanded record.
        # Bound source bytes AND output, never trust input size alone.
        amplified = good + b'\n[remote "' + b"x" * 500 + b'"]\n' + b" url=x\n" * 180
        assert len(amplified) < LIMIT
        cfg.write_bytes(amplified)
        before = file_snapshot(src)
        expanded = isolated_parse(scratch, amplified)
        assert expanded.returncode != 0 or len(expanded.stdout) > LIMIT
        assert file_snapshot(src) == before
        assert not list(scratch.iterdir())
        print(f"PASS {fmt}: raw-NUL Git status={raw.returncode}; "
              f"expansion {len(amplified)}B -> {len(expanded.stdout)}B; "
              f"source include statuses={metadata_statuses}; "
              "fixture snapshots and private directory unchanged")


if __name__ == "__main__":
    for fmt in ("sha1", "sha256"):
        verify(fmt)
