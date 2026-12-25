"""Run only against fresh temporary fixture repositories. No application runtime deps."""
import subprocess
import tempfile
from pathlib import Path

FORMAT = "--format=tformat:%H%x00%P%x00%an%x00%aI%x00%s%x00%cn%x00%cI"

def run():
    with tempfile.TemporaryDirectory(prefix="gitdock-fixture-") as directory:
        root = Path(directory)
        def git(*args, input=None, check=True):
            return subprocess.run(["git", "-C", directory, *args], input=input,
                                  capture_output=True, check=check)
        git("init", "-q", "-b", "main")
        git("config", "user.email", "fixture@example.invalid")
        git("config", "user.name", "测试")
        git("config", "commit.gpgsign", "false")
        git("config", "core.autocrlf", "false")
        assert git("show-ref", "--exists", "refs/heads/main", check=False).returncode == 2
        name = "中文 - space.txt"
        (root / name).write_bytes(b"one\n")
        git("add", "--", ".")
        git("commit", "-qm", "first")
        (root / name).write_bytes(b"one\ntwo\n")
        git("commit", "-qam", "second")
        (root / name).write_bytes(b"one\ntwo\nworktree\n")
        before = (root / ".git/index").read_bytes()
        history = git("log", "-z", "--topo-order", "--no-show-signature", "--no-notes",
                      "--no-decorate", FORMAT, "HEAD", "--").stdout
        assert history.endswith(b"\0")
        fields = history[:-1].split(b"\0")
        assert len(fields) == 14 and fields[4] == b"second" and fields[11] == b"first"
        args = ["diff-tree", "-r", "--no-commit-id", "-z", "--no-renames",
                "--no-ext-diff", "--no-textconv", "--no-color"]
        raw = git(*args, "--raw", "--no-abbrev", "HEAD~", "HEAD", "--").stdout
        header, path, end = raw.split(b"\0")
        assert path == name.encode() and not end
        ids = header.split()[2:4]
        assert all(len(i) in (40, 64) for i in ids)
        sizes = git("cat-file", "--batch-check=%(objecttype) %(objectsize)",
                    input=b"\n".join(ids) + b"\n").stdout
        assert sizes.splitlines() == [b"blob 4", b"blob 8"]
        forward = git(*args, "--numstat", "HEAD~", "HEAD", "--").stdout
        reverse = git(*args, "--numstat", "HEAD", "HEAD~", "--").stdout
        assert forward == b"1\t0\t" + name.encode() + b"\0"
        assert reverse == b"0\t1\t" + name.encode() + b"\0"
        assert before == (root / ".git/index").read_bytes()
        assert (root / name).read_bytes() == b"one\ntwo\nworktree\n"
        print("PASS: unborn ref, NUL history, raw blob sizes, directional numstat, index/worktree untouched")
if __name__ == "__main__":
    run()
