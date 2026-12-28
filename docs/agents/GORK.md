# gork 云端接手

本页可以直接发给云端 Agent。`gork` 是任务负责人代号，其他 Agent 换成自己的简短代号即可。无需本地对话、Windows 工具目录或 GitHub CLI。

## 可直接复制的任务指令

> 你负责在 GitHub 的 `bubu602/gitVisualWorkbench` 上继续开发 GitDock。使用 `dev` 分支，先读根目录 `AGENTS.md`、`docs/agents/GORK.md` 和指定任务。运行 `python3 tools/tasks.py list --fetch`。优先接明确移交给你的任务。没有移交时，在 Linux 上优先做 `p0-02-ignore`，若已被认领或环境不合适，选择另一项可做的 `ready`。先推送认领记录，再在同一个 `task/<任务号>` 分支开发。完成一个功能单元后集中验证，按步骤写入交接记录，推送代码到 GitHub。不要强推、覆盖其他 Agent、直接改 dev/main、开 PR 或触发 CI。最后报告任务号、分支、完整提交号、实际测试、风险和下一步。真实用户仓库写入保持关闭。

若原 Agent 因额度突然用完而没来得及移交，可补充一句。将任务号换成实际编号。

> Codex 已停止处理 `p0-02-ignore`，请接管该任务。刷新后核对远端负责人、最后一次提交和进度，使用 `--takeover` 加当前完整任务提交号接续。不要从头新建另一份实现。

## 1. 在干净目录取得开发代码

云端需要 Git 2.45+、Python 3.10+、项目仓库的读取和任务分支推送权限。由云端环境提供 Git 身份及 GitHub 凭据。不要把令牌写进命令、仓库或任务记录。没有写权限时不能完成认领，报告权限缺口即可。

```sh
GIT_DEFAULT_HASH=sha256 git clone --branch dev --single-branch https://github.com/bubu602/gitVisualWorkbench.git
cd gitVisualWorkbench
git status -sb
git rev-parse --show-object-format
python3 tools/tasks.py list --fetch
```

已有完整且干净的开发克隆可运行 `git fetch origin refs/heads/dev:refs/remotes/origin/dev`，然后 `git switch dev` 和 `git merge --ff-only origin/dev`。缺本地 `dev` 时从 `refs/remotes/origin/dev` 创建。若自动检出只有默认分支、浅历史、对象格式不匹配或目录有其他工作，请保留现场，在另一目录按上面命令完整克隆。不要重置他人的目录。

## 2. 准备任务

以下命令以 Linux 与 `p0-02-ignore` 为例。使用其他任务时替换 `id`，按 `show` 输出的范围和测试命令执行。云端缺少 Rust 或 Qt 时，`p0-05-report` 只需 Python。当前清单和依赖由 [tasks.json](tasks.json) 提供。

```sh
id=p0-02-ignore
python3 tools/tasks.py show "$id" --fetch
python3 tools/tasks.py start "$id" gork
```

`start` 会再次刷新、切换到对应任务分支并写入本地交接文件。**只在它成功时**执行它打印的三条 Git 命令。它们只提交本次认领。每条命令都要成功，尤其是首次推送。若另一方抢先推送则停止该认领，刷新远端并另选任务。不要拉取并合并两次认领。

接管已明确停止的 `active` 任务时，先用 `show --fetch` 和 `git log -3 --oneline "origin/task/$id"` 核对。把上面的 `start` 换成 `python3 tools/tasks.py start "$id" gork --takeover 完整任务提交号`。使用 `show` 显示的任务分支完整提交号，勿填 `dev` 提交号。若任务已经是 `handoff`，正常 `start` 就能承接。

## 3. 开发并推送

新接手时先看 `git log -5 --oneline` 和 `git diff --stat origin/dev...HEAD`。继续已有工作，保留未完成项。阅读 `show` 指出的文件和 [P0 方案](../P0.md)。开发结束按任务集中测试，测试命令只是说明文字，不会由工具执行。

示例针对 `p0-02-ignore`，实际提交时只列出本次确实修改的文件。下列命令中的说明文字要换成真实记录，使用 `review` 前确认功能已交付。

```sh
python3 tools/tasks.py update review --done "实际完成的功能及测试用例" --tested "平台、实际执行命令、结果和未测项" --next "仍需复核的边界或下一步"
python3 tools/tasks.py check --fetch
git add -- core/src/worktree_capture/names.rs core/src/worktree_capture/names/ignore.rs "docs/agents/progress/$id.json"
git diff --cached --check
git diff --cached --stat
git commit -m "feat($id): support escaped ignore patterns in bounded workspace scans"
git push origin "HEAD:refs/heads/task/$id"
git rev-parse HEAD
git ls-remote origin "refs/heads/task/$id"
```

未完成但已有可接续的工作时，将 `review` 改成 `active` 并推送检查点。准备换人时改为 `handoff`，缺依赖无法继续则标为 `blocked`。远端提交号与本地一致才算交付。推送超时先查远端，不能假定失败后强推。详见[协作与集成](README.md)。
