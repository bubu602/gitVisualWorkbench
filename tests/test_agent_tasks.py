"""Exercise separate Agent clones against a private, disposable bare remote."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

SOURCE = Path(__file__).resolve().parents[1]
KEY = "p0-02-ignore"
BRANCH = "task/" + KEY
NOTE = "docs/agents/progress/" + KEY + ".json"


class HandoffTest(unittest.TestCase):
    def command(self, cwd, *args, ok=True):
        result = subprocess.run(args, cwd=cwd, env=self.env, stdin=subprocess.DEVNULL,
                                capture_output=True, encoding="utf-8", errors="replace", timeout=40)
        output = result.stdout + result.stderr
        self.assertEqual(result.returncode == 0, ok, f"{args!r}\n{output}")
        return output.strip()

    def git(self, cwd, *args, ok=True):
        return self.command(cwd, "git", *args, ok=ok)

    def cli(self, cwd, *args, ok=True):
        return self.command(cwd, sys.executable, "tools/tasks.py", *args, ok=ok)

    def clone(self, name):
        folder = self.root / name
        self.git(self.root, "clone", "--branch", "dev", "--single-branch",
                 self.remote.as_uri(), str(folder))
        return folder

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="gitdock agents ")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
        self.env.update(HOME=str(self.root), XDG_CONFIG_HOME=str(self.root), PYTHONUTF8="1",
                        GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_ATTR_NOSYSTEM="1",
                        GIT_AUTHOR_NAME="Fixture", GIT_AUTHOR_EMAIL="fixture@example.invalid",
                        GIT_COMMITTER_NAME="Fixture", GIT_COMMITTER_EMAIL="fixture@example.invalid",
                        GIT_ALLOW_PROTOCOL="file", GIT_TERMINAL_PROMPT="0", GIT_DEFAULT_HASH="sha256")
        self.remote = self.root / "remote.git"
        seed = self.root / "seed"
        self.git(self.root, "init", "--bare", "-b", "dev", "--template=", str(self.remote))
        self.git(self.root, "init", "-b", "dev", "--template=", str(seed))
        for rel in ["tools/tasks.py", "docs/agents/tasks.json"]:
            dest = seed / rel
            dest.parent.mkdir(exist_ok=True, parents=True)
            shutil.copyfile(SOURCE / rel, dest)
        tasks = json.loads((seed / "docs/agents/tasks.json").read_text(encoding="utf-8"))
        for task in tasks:
            for path in task["read"]:
                (seed / path).parent.mkdir(exist_ok=True, parents=True)
                (seed / path).touch()
        self.target = next(t["write"][0] for t in tasks if t["id"] == KEY)
        (seed / self.target).parent.mkdir(exist_ok=True, parents=True)
        (seed / self.target).write_text("base\n", encoding="utf-8")
        self.git(seed, "add", ".")
        self.git(seed, "commit", "-m", "seed")
        self.git(seed, "push", str(self.remote), "dev")
        self.a = self.clone("local")
        self.b = self.clone("cloud")
        self.assertEqual(self.git(self.a, "rev-parse", "--show-object-format"), "sha256")

    def publish(self, cwd):
        self.git(cwd, "add", "--", NOTE, self.target)
        self.git(cwd, "commit", "-m", "checkpoint")
        self.git(cwd, "push", "-u", "origin", "HEAD:refs/heads/" + BRANCH)

    def update(self, cwd, state, ok=True):
        return self.cli(cwd, "update", state, "--done", "加入路径用例", "--tested", "未跑，待集中验证",
                        "--next", "检查尾随空格", ok=ok)

    def test_two_claims_handoff_resume_and_dependency(self):
        self.assertIn("waiting", self.cli(self.b, "show", "p0-02-attested", "--fetch"))
        self.cli(self.a, "start", KEY, "codex")
        self.cli(self.b, "start", KEY, "gork")
        # Both agents prepared independent claims. Only one can fast-forward the same ref.
        self.assertEqual(self.git(self.remote, "branch", "--list", BRANCH), "")
        self.publish(self.a)
        self.git(self.b, "add", NOTE)
        self.git(self.b, "commit", "-m", "competing claim")
        self.git(self.b, "push", "origin", "HEAD:refs/heads/" + BRANCH, ok=False)
        self.assertIn("远端已有新提交", self.cli(self.b, "check", "--fetch", ok=False))
        self.assertIn("codex", self.cli(self.b, "show", KEY))
        self.assertIn("不能标记 review", self.update(self.a, "review", ok=False))
        (self.a / self.target).write_text("checkpoint\n", encoding="utf-8")
        self.update(self.a, "handoff")
        self.publish(self.a)
        new = self.clone("fresh cloud")
        self.assertIn("检查尾随空格", self.cli(new, "start", KEY, "gork"))
        self.assertEqual((new / self.target).read_text(encoding="utf-8"), "checkpoint\n")
        self.publish(new)
        self.assertIn("远端已有新提交", self.cli(self.a, "check", "--fetch", ok=False))
        self.update(new, "review")
        self.publish(new)
        self.assertIn("waiting", self.cli(new, "show", "p0-02-attested", "--fetch"))
        self.git(new, "switch", "dev")
        self.git(new, "merge", "--no-ff", "--no-edit", BRANCH)
        self.git(new, "push", "origin", "dev")
        self.assertIn("done", self.cli(self.a, "show", KEY, "--fetch"))
        self.assertIn("ready", self.cli(self.a, "show", "p0-02-attested"))

    def test_interrupted_owner_and_scope_protection(self):
        self.cli(self.a, "start", KEY, "codex")
        self.publish(self.a)
        self.cli(self.b, "start", KEY, "gork", ok=False)
        self.cli(self.b, "start", KEY, "gork", "--takeover", "0" * 64, ok=False)
        stopped = self.git(self.a, "rev-parse", "HEAD")
        self.cli(self.b, "start", KEY, "gork", "--takeover", stopped)
        self.publish(self.b)
        self.assertIn("gork", self.cli(self.a, "show", KEY, "--fetch"))
        other = self.b / "unrelated.txt"
        other.write_text("private", encoding="utf-8")
        self.assertIn("超出任务范围", self.cli(self.b, "check", ok=False))
        self.git(self.b, "add", other.name)
        other.unlink()
        self.assertIn("超出任务范围", self.cli(self.b, "check", ok=False))
        self.assertEqual(self.git(self.b, "branch", "--show-current"), BRANCH)
        self.cli(self.b, "start", "p0-03-receipt", "second", ok=False)

    def test_parallel_work_and_incomplete_remote(self):
        other = "p0-03-receipt"
        self.cli(self.a, "start", KEY, "codex")
        self.publish(self.a)
        self.cli(self.b, "start", other, "gork")
        self.git(self.b, "add", f"docs/agents/progress/{other}.json")
        self.git(self.b, "commit", "-m", "second task")
        self.git(self.b, "push", "-u", "origin", "HEAD:refs/heads/task/" + other)
        self.assertIn("gork", self.cli(self.a, "show", other, "--fetch"))
        (self.a / self.target).write_text("done\n", encoding="utf-8")
        self.update(self.a, "review")
        self.publish(self.a)
        self.assertIn("重新认领", self.update(self.a, "active", ok=False))
        self.git(self.a, "push", "origin", "HEAD:refs/heads/dev")
        # A stray branch without a handoff must not be treated as free.
        self.git(self.a, "push", "origin", "HEAD:refs/heads/task/p0-04-restore")
        self.assertIn("inspect", self.cli(self.b, "show", "p0-04-restore", "--fetch"))
        self.assertIn("done", self.cli(self.b, "show", KEY))
        self.assertIn("active", self.cli(self.b, "show", other))
        (self.b / "core/tests").mkdir(parents=True, exist_ok=True)
        (self.b / "core/tests/push_receipt.rs").write_text("fixture\n", encoding="utf-8")
        self.update(self.b, "review")
        self.cli(self.b, "check", "--fetch")
        self.git(self.b, "add", f"docs/agents/progress/{other}.json", "core/tests/push_receipt.rs")
        self.git(self.b, "commit", "-m", "finish parallel task")
        self.git(self.b, "push", "origin", "HEAD:refs/heads/task/" + other)
        self.assertIn("review", self.cli(self.a, "show", other, "--fetch"))

    def test_catalog_rejects_overlaps_and_cycles(self):
        self.cli(self.a, "check")
        path = self.a / "docs/agents/tasks.json"
        tasks = json.loads(path.read_text(encoding="utf-8"))
        # Select the intended independent tasks by stable ID. A later task
        # inserted in the catalog may already own this path or depend on it.
        first = next(t for t in tasks if t["id"] == KEY)
        second = next(t for t in tasks if t["id"] == "p0-03-receipt")
        self.assertNotIn(first["write"][0], second["write"])
        second["write"].append(first["write"][0])
        path.write_text(json.dumps(tasks), encoding="utf-8")
        self.assertIn("并行写入", self.cli(self.a, "check", ok=False))
        second["needs"] = [first["id"]]
        first["needs"] = [second["id"]]
        path.write_text(json.dumps(tasks), encoding="utf-8")
        self.assertIn("循环依赖", self.cli(self.a, "check", ok=False))


if __name__ == "__main__":
    unittest.main()
