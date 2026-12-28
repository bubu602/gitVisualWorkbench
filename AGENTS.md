# GitDock 开发入口

用户的最新任务和授权优先。多人或跨会话开发时，默认按[协作说明](docs/agents/README.md)接力。云端首次接手可直接读 [gork 接手说明](docs/agents/GORK.md)。

## 开始前

- GitHub 的默认分支是 `main`，**开发基线是 `origin/dev`**。本仓库使用 SHA-256。先看 `git status -sb`、`git rev-parse --show-object-format`，保留其他人未提交的内容。
- 在当前 `dev` 版本上运行 `python3 tools/tasks.py list --fetch` 和 `python3 tools/tasks.py show <任务号>`。优先接用户指定的任务或已移交的 `handoff`。新任务选满足环境的 `ready`。没有网络时只能看到缓存，不能据此抢占。
- 每个任务独用一个克隆或工作树、一个 `task/<任务号>` 分支和一份 `docs/agents/progress/<任务号>.json`。先用 `start` 准备认领，按输出提交并推送认领记录，确认远端接受后再编辑。推送被拒时先核对远端，禁止强推、覆盖或把两个认领合并。
- `active` 表示有人执行。用户确认旧会话已停且指明接管时，才能用相应任务分支的完整提交号接管。未推送的本地改动云端看不到。

## 依据与边界

1. [当前进度](docs/LOCAL-HANDOFF.md)和[五项 P0](docs/P0.md)说明已做与未做。[架构](docs/Architecture.md)规定安全、进程与验收边界。[V3 规范](docs/design/SPEC.md)、[页面](docs/design/data/pages.csv)、[用例](docs/design/qa/acceptance.csv)和[跨页场景](docs/design/qa/flows.md)用 GD / FLOW 编号定位。旧记录中的“下一步”以当前代码及任务清单为准。
2. Qt 6 Widgets / C++17 负责界面，Rust / Tokio 负责受控 Git 查询，Protobuf 传递有类型的消息。保留原始路径、完整对象 ID、快照代际、预算、取消和过期保护。不要引入通用 Shell、自动删除锁或自动重放写请求。
3. 应用仍处于 P0 只读阶段。普通安装不读取实时工作树内容。写入、备份恢复与模拟远端只能在测试新建的可丢弃仓库中演练。禁止用开发仓或用户仓库作写测试，不提交凭据、个人路径、构建物或原始业务数据。
4. 只改清单 `write` 中的交付文件和本任务的交接记录。涉及协议、依赖、共享入口或其他任务文件时，先协调接口及范围。新增范围由集成者更新 `dev` 的清单，避免并行冲突。

## 交付

- 先开发，再按功能模块集中验证。执行任务指定的命令，如实记录环境、成功、失败和未测项。`tools/tasks.py check` 只检查协作范围，不能代替功能测试。
- 每个可接续的节点更新 `active` 记录并推送到任务分支。额度将尽时更新为 `handoff`，注明已做、已测、下一处代码与剩余风险。依赖缺失用 `blocked`，完成待整合用 `review`。交接以推送成功的提交为准。
- 普通任务分支推送不会触发当前构建。由集成者核对分支后统一整合到 `dev`，完整模块按需推进 `ci/native` 一次。同仓 PR 的创建和更新也会触发 CI。不要为每个检查点开 PR 或重复触发构建，未经授权不合并、不改 `main`、不发布。
