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

### CI 制品与安装报告证据

同一 Actions run 的 native build job 在核对 checkout 完整 SHA 后，与安装包共同提交 PROVENANCE.json。它绑定完整候选 SHA、run ID、runner OS、包名及 SHA-256、验收脚本 SHA-256；独立无 SDK 安装 job 在执行安装前重新计算两份摘要、核对当前 run ID 及候选 SHA（PR 使用已核验的 head SHA，而非合并 SHA）。保留原 SHA256SUMS 检查。Linux 卸载须同时移除 UI 与核心程序。

成功报告携带该身份和原生安装/卸载核验、实际要求的显示后端、四次完整夹具快照检查计数；Windows 必须另有 NSIS 实际退出及 payload 移除证据。私有缓存清理和源快照检查使用显式失败门禁。旧报告仍可独立分析，但不能用于严格候选验收；例如：

```
python3 tools/acceptance_report.py --json --native-20k --expected-sha FULL_SHA --expected-run RUN_ID linux/report.json windows/report.json
```

--native-20k 要求 Windows/Linux x86_64 各一份 20k 报告（无重复、无缺失）；不自动查询 Actions。未指定矩阵时逐份报告核验。合入前仍应从同一候选 run 下载和核对完整 Windows/Linux 20k 矩阵。这是同一受信 CI run 内的制品一致性校验，不是签名/外部真实性证明，不能保护恶意改写整个受信制品及清单的情况。故障注入覆盖错误候选、run、runner、包/脚本字节篡改、报告 digest 不一致、offscreen 冒充 XCB、未卸载、缺少快照或 NSIS 证据。

独立 QA 验证：Python 全量 20/20 通过，包括新增的身份生成/校验及报告负例；YAML 可解析且四个既有 job 保留。对此前实际构建 DEB 的临时副本生成测试清单、复核摘要后追加字节，确认拒绝篡改（模拟 run ID，并非真实 CI 溯源结果）。未启动 CI、未安装或卸载系统软件。


### 第三轮原生 CI 审查

- PR 同仓 head ref 及其完整 SHA 与 `ci/native` push 的 SHA 检测、checkout 后核实、制品构建后 HEAD 再核实均一致。未改 workflow 触发规则。
- Windows Git Bash 的 Python 参数采用相对路径并引用 fixture size，Python 将路径作为 argv 元素交给子进程，NSIS /D= 仍是最后参数；卸载仍等待观察到的 NSIS 进程结束、完整 payload 移除、无关 sentinel 不变；Windows runner 的 os/arch 归一化接受 Windows/AMD64。
- Linux 用 xvfb-run、独立无 SDK runner 及 apt/dpkg 原生安装与卸载；Git fixture 固定 SHA-1，不影响 SHA-256 项目 checkout。独立验收读取的是同一候选 run 的 artifact 而非本地 checkout。
- 补强实际 Qt 后端：验收应用通过 QApplication.platformName() 返回真实后端，每轮分别核对；本机显式 offscreen 仍可执行开发验收，但无法冒充 XCB 或原生安装报告。--native-20k 同时绑定预期候选 SHA/run 并强制完整两平台矩阵。

第三轮验证：Release 重新构建和 DEB 打包成功，实际包解包双轮均报告真实 offscreen、20,000 条提交、5,000 行及原末阶段；源快照不变。Python 全量 22/22（含缺平台、重复、混 run、后端错配负例），git diff --check 通过。Windows/XCB/真实安装卸载仍待 CI。
