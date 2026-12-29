# GitDock 多 Agent 协作

[仓库开发入口](../../AGENTS.md) · [给 gork 的接手指令](GORK.md) · [开发基线](../LOCAL-HANDOFF.md) · [P0 进度](../P0.md)

GitHub 保存协作状态。`origin/dev` 提供任务定义和已整合的代码，`origin/task/<任务号>` 保存一个任务的代码、负责人和交接点。一个任务同一时间只由一个会话写。各分支不需要共同维护一份动态待办表。

## 今天可以分给谁

在开发克隆里运行以下命令。只需要 Python 3.10+ 标准库和 Git。Windows 可把 `python3` 换成 `py -3`。

```sh
python3 tools/tasks.py list --fetch
python3 tools/tasks.py show p0-02-ignore
```

`--fetch` 只刷新 `origin/dev` 与 `origin/task/*` 的远端跟踪引用，包括清除这两个范围内已从远端删除的跟踪引用。它不切换当前分支。省略时读取本地缓存，未推送的内容不会出现在其他人的清单里。`show` 列出任务目标、改动范围、资料、验收命令和最近的交接信息。

以下是第一批分工建议。**实时状态以命令输出为准**，不预先占用任何任务。云端能编译 Rust 且没有指定任务时，优先接第一项。

| 任务号 | 交付内容 | 适合环境 | 依赖 |
| --- | --- | --- | --- |
| `p0-02-ignore` | 扩展已受控的忽略规则转义，对照真实 Git | Linux、Rust、Git | 可并行 |
| `p0-03-receipt` | 用临时本地远端模拟发布丢回执，证明重启不重推 | Rust、Git | 可并行 |
| `p0-04-restore` | 目标目录身份改变时中止独立恢复 | Rust、Git | 可并行 |
| `p0-02-keys` | 文件状态表的键盘操作和焦点恢复 | Qt 开发环境 | 可并行 |
| `p0-01-graph` | 复杂提交图跨页连线和降级恢复 | Qt 开发环境 | 可并行 |
| `p0-05-report` | 从安装验收 JSON 归纳分页与心跳问题 | 只需 Python | 可并行 |
| `p0-02-attested` | 固定来源 Git 的 Linux 核心正向验收 | Linux、可验证的 Git 2.56.1 源码与静态构建环境 | `p0-02-ignore` |
| `p0-02-flow` | 真实主窗口中的键盘、索引锁和返回导航 | Qt、Rust、Git | `p0-02-keys` |

任务使用 [tasks.json](tasks.json) 中的稳定编号，`write` 列出可修改的确切文件，`read` 仅列起步资料。交接文件 `docs/agents/progress/<任务号>.json` 自动纳入范围。不同 ID 包含相同交付文件时必须用 `needs` 指明先后。新增任务由集成者在 `dev` 上更新定义，先执行 `python3 tools/tasks.py check`。同一个任务号不循环使用。如果一项工作中途需要修改另一条任务已占用的文件，先交接现状并协调拆分。

## 一次认领到交付

| 状态 | 含义和下一步 |
| --- | --- |
| `ready` | 依赖已满足，远端没有该任务分支。可以认领 |
| `waiting` | 前置任务还没有整合到 `dev`。先做其他可用任务 |
| `active` | 负责人正在处理。其他人不在这个分支上开发 |
| `handoff` | 原负责人已推送检查点并停止，接手者可运行 `start` |
| `blocked` | 缺材料、环境或接口。先看 `next` 中的解除条件 |
| `review` | 已推送，等待审查和整合。尚未解锁下游 |
| `done` | `dev` 已包含该任务的交付记录及分支历史。无需再改原分支 |
| `inspect` | 分支、范围或记录存在问题。先查提示与 Git 历史，保留现场 |

### 开工

1. 每个 Agent 用独立克隆，或同一仓库的独立 Git worktree。不要共用一个工作目录、索引或构建目录。先读 [gork 接手说明](GORK.md) 中的克隆命令，使用完整的 `dev` 历史。
2. 选择任务，运行 `python3 tools/tasks.py start p0-02-ignore gork`。`start` 会刷新引用，在干净目录切到 `task/p0-02-ignore` 并准备本地认领文件。任务已移交时从任务分支的远端最新提交开始，保留前一位的下一步和验证记录。
3. 按工具输出依次执行 `git add`、`git commit`、`git push`。各次认领有独立标识。两人同时认领同一提交时，后推的一方会遇到非快进拒绝。只有成功推送认领后才能开始改代码。不得强推、自动合并两次认领或删除对方分支。
4. `python3 tools/tasks.py check --fetch` 会核对远端是否前进，并检查已提交、已暂存、未暂存及未跟踪的交付路径。工具不会替代权限控制或审查，也不会执行清单中的命令。评审外部提交时用可信 `dev` 上的工具查看清单，先读差异再运行任务代码。

### 额度不足时

不要等到额度耗尽才同步。完成一个可接续的函数、测试样例或独立修复后，用 `active` 更新记录，连同相应代码一起提交并推送。无需为保存检查点重复跑完整构建。交接前用 `handoff`，写清文件和函数、已验证与未验证、首个可执行的下一步。以下是写法示例，实际记录应使用真实进度。

```sh
python3 tools/tasks.py update handoff --done "已在 names.rs 加入转义空格的对照用例" --tested "只完成样例，尚未运行模块测试" --next "从 ignore.rs 的 Rule::parse 继续，注意尾随空格及步数预算"
python3 tools/tasks.py check --fetch
```

随后只暂存当前任务的改动和交接 JSON，审阅 `git diff --cached`，提交并推送到原任务分支。核对 `git rev-parse HEAD` 与 `git ls-remote origin refs/heads/task/p0-02-ignore` 的结果一致，向用户报告分支和完整提交号，然后停止写这个分支。交接文件的 `base` 是最初开发基线，最近的代码提交由 Git 记录。不要把 `base` 当作当前进度。

### 原会话突然中断

- 原负责人已发布 `handoff` 时，下一位正常执行 `start` 即可。如果旧克隆里同名本地分支与远端不同，工具会停止。保留旧目录，优先在新的干净克隆继续。
- 记录仍为 `active` 时，先核对 `show <任务号> --fetch`、分支历史和最新提交。用户确认原会话已停、明确交接后，使用 `start <任务号> <新负责人> --takeover <任务分支完整提交号>`。远端前进后旧提交号失效。解除阻塞或评审退回时也可在协调后使用此方式。
- 旧会话恢复时先 `list --fetch`。远端换人后保留自己的未推送差异，交给当前负责人审查。不要覆盖或直接合并另一份进度。只在本机且尚未提交推送的工作无法从 GitHub 自动恢复。

## 集成者的收尾工作

1. 确认 `review` 的完整任务提交，先读 `git log --oneline origin/dev..origin/task/<任务号>` 和 `git diff --stat origin/dev...origin/task/<任务号>`，检查范围、交接说明与实际代码。若 `dev` 在任务期间已前进，检查共享接口和行为兼容性。
2. 在独立集成目录从最新 `origin/dev` 开始。获得整合授权后，按依赖顺序合并已审查的固定提交，保留任务分支历史。优先使用普通合并或快进，保留交接 JSON。不要把 `active`、`blocked` 或 `handoff` 当作成品整合。完整功能单元形成后按 [README](../../README.md) 集中跑所涉模块，记录失败与未满足条件。
3. 普通 `task/*` 和 `dev` 推送本身不会触发当前工作流。先确认需要的验证平台与合入时机。
4. 按用户授权确定推送顺序。要求先验证再整合时，先在独立目录确认候选包含最新 `dev` 和 `ci/native`，核对没有重复的 PR 构建，仅推送候选到 `ci/native`。Windows 和 Linux 的构建与安装验收通过后，再将同一完整提交快进到 `dev`。获准同时推进两个引用时，可执行 `git push --atomic origin HEAD:refs/heads/dev HEAD:refs/heads/ci/native`。遇到非快进拒绝先核对，不强推。
5. 同仓 PR 和常规原生 CI 都只调度 Windows 与 Linux。`ci/linux-fast` 只检查 Linux 核心。macOS 留到单独授权的集中回归，再把选定提交推到 `ci/macos`。该入口仅跑 macOS，详见[安装矩阵](../P0-Acceptance.md)。不要为普通模块推进该分支。
6. 按完整提交号查 [GitHub Actions](https://github.com/bubu602/gitVisualWorkbench/actions)，记录实际构建、安装与卸载的平台、规模、重跑原因和未测项。跳过的平台不能记为通过。推送整合结果至 `dev` 后，核对 `list --fetch` 显示 `done` 并解锁下游。不要改写或复用已完成分支。CI 成功不授予发布权限。产品中的模拟推送只准使用临时本地仓库，与这里将项目代码推送到 GitHub 是两件事。

修改协作工具后，可用 `python3 tests/test_agent_tasks.py -v` 集中测试认领竞争、交接与接管、越界文件、依赖解锁和清单冲突。测试自建 SHA-256 裸仓库并限制为本地文件传输，不访问 GitHub。
