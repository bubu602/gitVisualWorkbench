"""Independent CLI feasibility and read-only regression, disposable fixtures only.

Does not execute GitDock or prove the compiled Rust/Qt implementation.
"""
import hashlib
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

OPTIONS = (
    "diff", "--cached", "--raw", "-z", "--no-abbrev", "--no-renames",
    "--no-ext-diff", "--no-textconv", "--no-color", "--ita-invisible-in-index",
    "--ignore-submodules=dirty",
)
FIXED_MTIME = 1_600_000_000_000_000_000


def git(root, *args, check=True):
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
               GIT_OPTIONAL_LOCKS="0", GIT_NO_LAZY_FETCH="1", GIT_ALLOW_PROTOCOL="",
               GIT_TERMINAL_PROMPT="0")
    return subprocess.run(
        ["git", "-c", "core.fsmonitor=false", "-c", "maintenance.auto=false",
         "-c", "gc.auto=0", "-C", str(root), *args],
        env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=check, timeout=15,
    )


def file_snapshot(root):
    # Test-only ordinary fixture: hashes plus mtimes, not access times.
    return {str(p.relative_to(root)): (hashlib.sha256(p.read_bytes()).digest(),
                                       p.stat().st_mtime_ns)
            for p in root.rglob("*") if p.is_file()}


def verify(object_format):
    with tempfile.TemporaryDirectory(prefix="gitdock-stage-src-") as source, \
         tempfile.TemporaryDirectory(prefix="gitdock-stage-copy-") as private:
        src, scratch = Path(source), Path(private)
        git(src, "init", "-q", "-b", "main", f"--object-format={object_format}")
        git(src, "config", "user.name", "Fixture")
        git(src, "config", "user.email", "fixture@example.invalid")
        git(src, "config", "core.autocrlf", "false")
        git(src, "config", "commit.gpgsign", "false")
        git(scratch, "init", "--bare", "--template=", "--initial-branch=main",
            f"--object-format={object_format}", "-q")
        (scratch / "objects/info/alternates").write_text(
            (src / ".git/objects").resolve().as_posix() + "\n", encoding="utf-8", newline="\n")

        def compare(*base):
            shutil.copyfile(src / ".git/index", scratch / "index")
            before = file_snapshot(src)
            original = git(src, *OPTIONS, *base, "--").stdout
            actual = git(scratch, *OPTIONS, *base, "--").stdout
            assert actual == original
            assert file_snapshot(src) == before

        (src / "file").write_bytes(b"unborn\r\n")
        git(src, "add", "file")
        compare()
        git(src, "commit", "-qm", "first")
        head = git(src, "rev-parse", "HEAD").stdout.decode("ascii").strip()
        (src / "file").write_bytes(b"staged\n")
        git(src, "add", "file")
        (src / "file").write_bytes(b"dirty without newline")
        (src / "intent").write_bytes(b"intent")
        git(src, "add", "-N", "intent")
        (src / ".gitattributes").write_bytes(b"* filter=forbidden\n")
        git(src, "config", "filter.forbidden.clean", "echo unexpected > forbidden-filter-ran")
        git(src, "config", "filter.forbidden.required", "true")
        compare(head)
        assert not (src / "forbidden-filter-ran").exists()
        git(src, "config", "--unset", "filter.forbidden.clean")
        git(src, "config", "--unset", "filter.forbidden.required")

        # A normal cached query may freshen a split-index shared file in the
        # source (even with GIT_OPTIONAL_LOCKS=0). Never run it on user data;
        # this specimen is a disposable repo created above.
        git(src, "update-index", "--split-index")
        shared = list((src / ".git").glob("sharedindex.*"))
        assert shared
        for p in shared:
            os.utime(p, ns=(FIXED_MTIME, FIXED_MTIME))
        original_times = {p: p.stat().st_mtime_ns for p in shared}
        git(src, *OPTIONS, head, "--")
        freshened = any(p.stat().st_mtime_ns != original_times[p] for p in shared)
        print(f"{object_format}: direct split-index query freshened source mtime: {freshened}")
        for p in shared:
            os.utime(p, ns=(FIXED_MTIME, FIXED_MTIME))
        shutil.copyfile(src / ".git/index", scratch / "index")
        before = file_snapshot(src)
        for args in (("rev-parse", "--absolute-git-dir"), ("symbolic-ref", "--quiet", "HEAD"),
                     ("rev-parse", "--verify", "--quiet", "HEAD^{commit}"),
                     ("rev-parse", "--path-format=absolute", "--git-path", "objects"),
                     ("for-each-ref", "--format=%(objectname)%00%(refname)", "refs/heads")):
            git(src, *args)
        rejected = git(scratch, *OPTIONS, head, "--", check=False)
        assert rejected.returncode != 0, "missing private shared index must fail closed"
        assert file_snapshot(src) == before, "isolated query changed source bytes or mtime"
        print(f"PASS {object_format}: unborn/born staged raw equivalence, filter not executed, "
              "split-index fails closed, source bytes and mtimes unchanged")


if __name__ == "__main__":
    for fmt in ("sha1", "sha256"):
        verify(fmt)
