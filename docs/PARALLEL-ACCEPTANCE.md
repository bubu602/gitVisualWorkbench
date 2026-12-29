# 安装包验收：固定提交与本地元数据

在原有 20,000 条线性提交的临时夹具中，创建指向根提交的轻量标签、指向 HEAD 前一提交的本地分支，以及一个含工作区和索引父层的真实 stash。然后恢复原验收使用的 staged / dirty / untracked 三层状态。完整目录快照在准备完成后、启动应用前记录。

启用验收的实际 Qt 应用复用窗口自身的私有核心会话。新增九项为真实 IPC 请求，并不冒充对应页面的点击测试：

| 阶段 | 必须核对的观察 |
| --- | --- |
| commit_tree | 唯一普通文件的 blob 与独立获得的 HEAD/index 差异旧 OID 相同 |
| commit_search → commit_context → commit_blame | 用命中返回的原始路径、行号查 “two”；不显示暂存或脏文件文本；该行归属 HEAD |
| fixture_tag → root_file_history | 通过标签返回的固定 OID 查原始路径，只见无父提交的 fixture 0；不扫描百万条历史 |
| fixture_stash | 观察一个 stash，分辨 HEAD 基线与独立索引父提交，不 pop/apply |
| worktree_list | 唯一注册的非裸工作树有非空路径，绑定 main 和固定 HEAD；非 Windows 还须标识为当前路径（Windows 路径别名可不同） |
| merge_preview | 在隔离对象视图中预览从父分支前进到 HEAD，得到单个 tracked.txt 修改；不应用 |

每项均须在首次及重复运行的 request_ms 中留下响应时间。保留原有 5,000 行分页、预算、事件循环、窗口导航、过期保护、进程结束、源仓库完整性、真实安装与卸载等门禁；最后一阶段仍为 staged_workspace_stale。历史报告若没有新增指标，摘要标明“未记录”，不把缺测说成通过。当前安装包测试不接受缺少其中任一项。

本地 DEB 解包 + Qt offscreen 只能证明本机包内程序可运行，不等同于 XCB 图形会话、实际安装/卸载、Windows 或 CI。

### 本次独立分支验证

- Linux Release 构建与 CPack DEB 成功；Python 单测 18/18。
- 两次启动独立构建的解包 DEB（Qt offscreen）：各覆盖 20,000 个固定历史提交、5,000 行历史模型、9/9 新探针；退出阶段均为 staged_workspace_stale。两轮结束后分别核对完整仓库快照，均未改变。
- 首次 / 重复墙钟 11,800 / 9,691 ms；25 次分页请求的最近秩 P95 为 194 / 157 ms，最大采样心跳间隔 223 / 291 ms，采样进程树峰值 61.02 / 61.46 MiB。数字来自并行构建负载下的一台开发机，不推断界面性能已达标。
- 此处没有触发 CI，也没有执行系统安装、卸载、XCB 或 Windows 验收；这些仍需集成提交上的原生 CI。
