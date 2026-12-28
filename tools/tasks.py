"""GitDock handoff board. Git fetch/switch are explicit. Never stage, commit or push."""
import argparse
import json
from pathlib import Path, PurePosixPath
import re
import secrets
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
CATALOG = "docs/agents/tasks.json"
PROGRESS = "docs/agents/progress"
DEV = "refs/remotes/origin/dev"
REMOTE = "refs/remotes/origin/task/"
STATES = ("active", "handoff", "blocked", "review")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def git(*args, optional=False):
    p = subprocess.run(["git", *args], cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if p.returncode:
        if optional and p.returncode == 1:
            return None
        raise ValueError(p.stderr.decode("utf-8", "replace").strip() or f"git {args[0]} 失败")
    return p.stdout.decode("utf-8", "surrogateescape").rstrip("\n")


def fetch():
    # Explicit refspecs also work after a single-branch clone. No tags or other branches.
    git("fetch", "--no-tags", "--no-recurse-submodules", "--prune", "origin",
        "refs/heads/dev:" + DEV, "refs/heads/task/*:" + REMOTE + "*")


def tip(ref):
    return git("rev-parse", "--verify", "--quiet", ref, optional=True)


def ancestor(old, new):
    return git("merge-base", "--is-ancestor", old, new, optional=True) is not None


def note_path(key):
    return f"{PROGRESS}/{key}.json"


def read_json(path, ref=None):
    if ref:
        return json.loads(git("cat-file", "blob", f"{ref}:{path}"))
    return json.loads((ROOT / path).read_text(encoding="utf-8"))


def line(s):
    return isinstance(s, str) and s.strip() and s.isprintable()


def catalog(ref=None):
    tasks = {}
    rows = read_json(CATALOG, ref)
    files = set(git("ls-tree", "-r", "-z", "--name-only", ref).split("\0")) if ref else set()
    require(isinstance(rows, list) and rows, "任务清单不能为空")
    for item in rows:
        key = item["id"]
        require(re.fullmatch(r"[a-z0-9]+(-[a-z0-9]+)+", key) and key not in tasks,
                f"非法或重复任务编号 {key!r}")
        require(line(item["title"]) and line(item["next"]), f"{key} 缺少目标或起步说明")
        for field in ("needs", "write", "read", "accept", "test"):
            data = item[field]
            require(isinstance(data, list) and (field == "needs" or data)
                    and all(line(v) for v in data) and len(data) == len(set(data)),
                    f"{key} 的 {field} 为空、重复或格式不正确")
        for path in item["read"] + item["write"]:
            p = PurePosixPath(path)
            require(not p.is_absolute() and p.parts and p.as_posix() == path
                    and ".." not in p.parts and ".git" not in p.parts
                    and not any(c in path for c in "\\:*?[]"), f"{key} 路径无效 {path!r}")
        for path in item["read"]:
            exists = path in files if ref else (ROOT / path).is_file()
            require(exists, f"{key} 引用文件不存在 {path}")
        tasks[key] = item

    # Overlapping files require an explicit dependency, including transitive ones.
    deps = {}

    def visit(key, stack):
        require(key in tasks, f"依赖不存在 {key}")
        require(key not in stack, f"循环依赖 {key}")
        if key not in deps:
            parents = set(tasks[key]["needs"])
            deps[key] = parents.union(*(visit(k, stack | {key}) for k in parents))
        return deps[key]

    writers = {}
    for key, item in tasks.items():
        visit(key, set())
        for path in item["write"]:
            owners = writers.setdefault(path.casefold(), [])
            for other in owners:
                require(other in deps[key] or key in deps[other],
                        f"{key} 和 {other} 并行写入同一路径 {path}")
            owners.append(key)
    return tasks


def validate_note(note, key, length):
    require(isinstance(note, dict)
            and set(note) == {"state", "owner", "base", "claim", "done", "tested", "next"}
            and all(line(v) for v in note.values()), f"{key} 交接字段不完整")
    require(note["state"] in STATES and re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.-]{0,47}", note["owner"])
            and re.fullmatch("[0-9a-f]{%d}" % length, note["base"])
            and re.fullmatch("[0-9a-f]{16}", note["claim"]), f"{key} 状态、负责人或提交标识错误")
    return note


def record(ref, key):
    return validate_note(read_json(note_path(key), ref), key, len(ref))


def scope(paths, task, state):
    path = note_path(task["id"])
    outside = paths.difference(task["write"], [path])
    require(not outside, "超出任务范围 " + repr(sorted(outside)))
    require(state != "review" or paths - {path}, "没有交付文件，不能标记 review")


def changed(base, head):
    names = git("diff", "--name-only", "--no-renames", "-z", base, head, "--")
    return set(filter(None, names.split("\0")))


def save(key, note):
    path = ROOT / note_path(key)
    require(not path.is_symlink() and not path.parent.is_symlink()
            and path.resolve().is_relative_to(ROOT), "交接路径不能指向其他目录")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(note, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def board():
    dev = tip(DEV)
    require(dev, "缺少 origin/dev。请先执行 list --fetch")
    tasks = catalog(dev)
    merged = set(git("ls-tree", "-r", "--name-only", dev, "--", PROGRESS).splitlines())
    branches = {}
    for row in git("for-each-ref", "--format=%(refname) %(objectname)", REMOTE).splitlines():
        name, sha = row.split()
        branches[name[len(REMOTE):]] = sha

    for key, task in tasks.items():
        sha = branches.get(key)
        task.update(state="ready", head=sha, note=None)
        try:
            if note_path(key) in merged:
                note = record(dev, key)
                require(note["state"] == "review" and ancestor(note["base"], dev)
                        and (not sha or (ancestor(sha, dev) and record(sha, key) == note)),
                        "dev 中存在未结束或与远端任务分叉的记录")
                task.update(state="done", note=note)
            elif sha:
                note = record(sha, key)
                require(ancestor(note["base"], sha) and ancestor(note["base"], dev),
                        "任务基线不在 dev 或任务分支历史中，请使用完整克隆核对")
                scope(changed(note["base"], sha), task, note["state"])
                task.update(state=note["state"], note=note)
        except (ValueError, KeyError, TypeError) as exc:
            task.update(state="inspect", warning=str(exc))
    for task in tasks.values():
        missing = [key for key in task["needs"] if tasks[key]["state"] != "done"]
        if missing:
            task.update(state="waiting" if task["state"] == "ready" else "inspect",
                        warning="等待合入 " + ", ".join(missing))
    return dev, tasks


def display(dev, tasks, key=None):
    print(f"origin/dev {dev}")
    for task in ([tasks[key]] if key else tasks.values()):
        note = task["note"] or {}
        print(f'{task["id"]:20} {task["state"]:9} {note.get("owner", "-"):14} {task["title"]}')
        if task.get("warning"):
            print("  " + task["warning"])
        if key:
            print(f'  task/{key}  {task["head"] or "尚未推送"}')
            for field, title in (("write", "改动范围"), ("read", "参考"), ("accept", "验收"), ("test", "环境与命令")):
                print("  " + title)
                for value in task[field]:
                    print("    " + value)
            if note:
                print("  已做  " + note["done"])
                print("  验证  " + note["tested"])
            print("  下一步  " + note.get("next", task["next"]))


def start(args):
    key = args.id
    require(not git("status", "--porcelain", "--untracked-files=all"),
            "当前目录有未提交内容，请保留现场，使用独立克隆或工作树")
    fetch()
    dev, tasks = board()
    task = tasks[key]
    display(dev, tasks, key)
    state = task["state"]
    if args.takeover:
        require(state in ("active", "blocked", "review") and args.takeover == task["head"],
                "接管要求已确认原负责人停止，且提供与远端一致的完整任务提交")
    else:
        require(state in ("ready", "handoff"), f"当前状态 {state}，不能直接认领")
    old = task["note"] or {"base": dev, "done": "已认领，尚未修改代码", "tested": "未运行",
                           "next": task["next"]}
    note = dict(old, owner=args.owner, claim=secrets.token_hex(8), state="active")
    validate_note(note, key, len(dev))
    branch, source = "task/" + key, task["head"] or dev
    local = tip("refs/heads/" + branch)
    if local:
        require(local == source, "本地已有同名分支且进度不同。保留现场，先比较或换新克隆")
        git("switch", branch)
    else:
        git("switch", "--no-track", "-c", branch, source)
    require(tip("HEAD") == source, "切换后发现提交不一致")
    save(key, note)
    print("仅已准备本地认领记录。依次执行以下命令，首次推送成功再开始开发。")
    print(f"git add -- {note_path(key)}")
    print(f'git commit -m "chore({key}): claim for {args.owner}" -- {note_path(key)}')
    print(f"git push -u origin HEAD:refs/heads/{branch}")


def check(new_state=None):
    branch = git("branch", "--show-current")
    if not branch.startswith("task/"):
        require(not new_state, "请在对应 task/ 分支更新交接记录")
        print(f"任务清单有效，共 {len(catalog())} 项。当前分支未检查任务文件范围。")
        return None
    key = branch[5:]
    dev = tip(DEV)
    require(dev, "缺少 origin/dev。请先执行 list --fetch")
    task = catalog(dev)[key]
    path = note_path(key)
    note = validate_note(read_json(path), key, len(dev))
    if new_state:
        committed = record(tip("HEAD"), key)
        require(committed["state"] == "active" and
                all(committed[k] == note[k] for k in ("owner", "base", "claim")),
                "请先用 start 认领并推送。已交接的任务需重新认领")
    base = note["base"]
    require(ancestor(base, dev) and ancestor(base, "HEAD"), "基线已变化，需人工核对分支历史")
    remote = tip(REMOTE + key)
    if remote:
        require(ancestor(remote, "HEAD"), "远端已有新提交，先核对负责人和分支历史，不得强推")
        require(record(remote, key)["base"] == base, "不可修改已认领任务的基线")
        require(not ancestor(remote, dev), "该任务已合入 dev，后续请拆新任务")
    else:
        require(base == dev, "首次推送前 dev 已更新，请从最新基线重新认领")

    # Check committed, staged, working and untracked paths separately. A local
    # revert must not conceal already committed or staged out-of-scope changes.
    paths = changed(base, "HEAD")
    for args in (("diff", "--name-only", "--no-renames", "-z", "--cached", "--"),
                 ("diff", "--name-only", "--no-renames", "-z", "--"),
                 ("ls-files", "--others", "--exclude-standard", "-z")):
        paths.update(filter(None, git(*args).split("\0")))
    scope(paths, task, new_state or note["state"])
    require(not git("ls-files", "-u"), "存在未合并文件")
    print(f"{key} 文件范围检查通过，共 {len(paths - {path})} 个交付文件。未运行产品测试。")
    return key, note


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="cmd", required=True)
    for name in ("list", "show", "check"):
        p = commands.add_parser(name)
        if name == "show":
            p.add_argument("id")
        p.add_argument("--fetch", action="store_true", help="从 origin 刷新 dev 和 task/*")
    p = commands.add_parser("start", help="刷新、切换到任务分支并准备本地认领记录")
    p.add_argument("id")
    p.add_argument("owner", help="简短的 Agent 名或会话别名")
    p.add_argument("--takeover", metavar="FULL_TASK_COMMIT", help="经明确交接且旧会话已停止时使用")
    p = commands.add_parser("update", help="只写本分支交接记录，保留已有提交")
    p.add_argument("state", choices=STATES)
    for field in ("done", "tested", "next"):
        p.add_argument("--" + field, required=True)
    args = parser.parse_args()
    if getattr(args, "fetch", False):
        fetch()
    if args.cmd in ("list", "show"):
        if not args.fetch:
            print("本地缓存，未查询 GitHub。认领前用 --fetch。")
        display(*board(), getattr(args, "id", None))
    elif args.cmd == "start":
        start(args)
    elif args.cmd == "update":
        key, old = check(args.state)
        note = dict(old, state=args.state, done=args.done, tested=args.tested, next=args.next)
        validate_note(note, key, len(old["base"]))
        save(key, note)
        print("已更新 " + note_path(key) + "，请检查、提交并推送本任务分支。")
    else:
        check()


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, TypeError, OSError) as error:
        sys.exit(f"任务操作未完成。{error}")
