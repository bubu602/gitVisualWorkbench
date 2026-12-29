# GitDock P0 安装、运行与读安全验收

依据架构第 05、06 节。**这是验收工具与门禁，不是 P0 全部通过的报告。** 所有测试均在独立 hosted runner 的临时合成仓库执行；不得将业务仓库传给脚本。PR 仍保持 draft，禁止开放任何写操作。

## P0-05 预览安装矩阵

常规原生 CI 只调度 Windows 和 Linux。[CI #47](https://github.com/bubu602/gitVisualWorkbench/actions/runs/52527314219) 中这两个平台的安装验收均已通过，macOS 安装任务未获得运行器即被取消。为避免队列影响日常开发，macOS 的构建、打包与安装验收移至独立入口。

集中回归时，集成者核对授权、候选提交和远端历史后，单独推进 `ci/macos`。该分支的推送只生成一个 macOS 包，随后在另一台 macOS 运行器上依次验收 20,000、100,000、1,000,000 条提交，每个规模保留一份报告。普通 `ci/native`、PR、性能标签和默认手动构建均不会申请 macOS 运行器。

| 构建 runner | 预览包 | 独立 runner 验证 | 尚未覆盖 |
| --- | --- | --- | --- |
| windows-2025 x64 | NSIS EXE | 静默安装到临时目录、实际 UI+core、本机 Git、卸载与非产品文件保留 | Windows 11/其他版本、ARM64、签名、版本间升级 |
| macos-15 runner 原生架构 | DMG | 只读挂载、复制 .app、脱离 DMG 运行、移除复制的 .app | Intel/ARM64 全组合、Developer ID/notarization、Gatekeeper 真正下载验证 |
| ubuntu-24.04 x64 | DEB | 系统包管理器安装至 /opt/gitdock-preview、私有 Qt/Protobuf 依赖路径审计、Xvfb 下真实 XCB 插件启动、dpkg 卸载 | RPM、AppImage、其他 glibc/发行版、Wayland、ARM64 |

预览包只保存为 Actions 构建产物，不自动发布。SHA-256 校验和用于核对传输完整性。macOS 仅使用 ad-hoc codesign 保持 Mach-O 修改后的加载一致性。Ubuntu 包的基础系统图形库由包管理器自动解析，应用检查 Git 版本是否达到 2.45。安装验收无需开发 SDK。托管运行器可能预置系统运行库，仍需专门的干净虚拟机复测。

## 离线汇总安装验收

将各平台的安装验收产物解压到不同目录，在开发克隆中使用 Python 3.10 或更新版本运行。工具使用仓库内 `tests/package_smoke.py` 的两个数据校验函数，只读本地 JSON，无需安装预览包或 psutil。

```sh
python3 tools/acceptance_report.py windows/report.json linux/report.json
python3 tools/acceptance_report.py --json windows/report.json linux/report.json
```

每份输入按参数顺序编号，按平台、架构和提交数排序。首次和重复运行分别展示 25 页的请求 P95（ms）、核心各阶段 P95（µs）、最大心跳间隔及全部并列阶段、草稿核对耗时和进程树抽样峰值（MiB）。最后一个不完整心跳间隔单独校验，不参与最大值归因。核心耗时不能代替真实键鼠输入延迟。

全部输入通过时退出码为 0。报告损坏、证据缺失、原始计时和摘要不符或同一平台、架构和规模出现多份报告时退出码为 1。重复项分别列出，比较不同尝试时请分次运行。缺失的指标在 JSON 中显示为 `null`，输出不包含原始路径或日志。

生产发布前必须补 SBOM、完整第三方许可/源代码提供义务、依赖版本锁定、代码签名、更新与回滚；现在的预览不得作为生产发布。Qt 及 Protobuf 的许可及版本以实际使用的 SDK 和上游分发为准，参考 <https://doc.qt.io/qt-6/licensing.html>、<https://github.com/protocolbuffers/protobuf>、<https://github.com/tokio-rs/tokio> 和 <https://github.com/tokio-rs/prost>；这些链接不是完整许可清单。

## P0-01/02/03 读安全及初步性能

默认每个 PR 生成 20,000 个线性提交，一个被跟踪文件及未跟踪、已修改文件；workflow_dispatch 可选 100,000 或 1,000,000 个提交。以 fast-import 单进程生成临时样例仓库；该过程不计入应用峰值。不同架构分别保留 JSON artifact。

实际安装程序启动 Qt 主窗口，另使用同一 CoreClient 连接已安装 sibling 核心：
1. 握手确认协议及 read_only；拒绝未信任仓库，然后显式打开临时样例。
2. 逐批加载 25 批、每批 200 条，校验 HEAD、每批内线性父子关系及全部跨批连接；将结果追加到实际历史表模型并滚动，验证 5000 行拓扑、定位与展示预算。拒绝进一步分页或请求 201 条，验证提交详情。
3. 计算仓库全部文件/目录快照（包括 .git/config、index、对象包、refs、日志以及 dirty/untracked 文件）；安装之后、两次读操作之后、卸载之后要求完全相同。
4. 应用超时 120 秒，核心测试内部 90 秒 watchdog；抽样进程树 RSS 超 1 GiB 立即失败并清理观察到的本次进程。报告首次与重复启动总耗时、各请求、模型追加与滚动调用的最大耗时、Qt 事件循环最大间隔、20ms 抽样 UI+core 与其他子进程 RSS 峰值和环境信息。抽样可能遗漏短寿命 Git 子进程；RSS 求和可能重复计共享页。

当前只读烟测不代表完整 UI 渲染、真实输入响应 P95、所有 Git 子进程全生命周期、图形帧率、500 万混合负载、100 万 tracked files、72 小时持续运行均达标。首次/重复不是经过清除 OS 文件缓存的严格冷/暖缓存实验；不能据此声称满足 2 秒或 400 MB 目标。记录后再针对指标调优。

### 初步本地百万提交基线（2026-12-25）

- 本地 Linux 环境，Git 2.56.1；合成线性历史 1,000,000 条，无预生成 commit-graph；fast-import 建样约 40.93 s。直接执行与核心相同的 `git log --topo-order --skip --max-count=201`，三个偏移分别为 0 / 200 / 4800，每次输出 31,155 字节，父子关系、完整文件树哈希检查通过。
- 单次端到端 Git CLI 时间分别为 9,254.2 ms / 9,016.7 ms / 11,107.9 ms（顺序执行，未清除 OS 缓存，单次测量，无完整应用 RSS/帧率数据）。不是 Qt/Rust 应用性能结果。
- 结论：分页限制了结果体积，却没有限制 Git 的拓扑遍历成本。百万级无 commit-graph 仓库不能标记为性能通过；25 批连续读取很可能触发验收 watchdog。下一步需评估只读外部索引/游标方案，不能通过写入用户仓库 commit-graph 或放宽等待上限来掩盖性能瓶颈。

## 执行与报告

PR/main CI 先编译及测试，再生成预览包；独立 runner 下载同运行 ID 的平台 artifact（重试失败 job 时可复用本次 run 的已生成产物） 并核验 SHA-256，再安装/烟测/卸载。若包生成失败，其平台不得声称安装通过。安装包仅供试用验收；不自动合并/打 tag。

- `GitDock-preview-<runner>`：安装产物、SHA256SUMS、验收脚本。
- `GitDock-acceptance-<runner>-<attempt>`：report.json。
- 手动 Actions 的 fixture_commits 用于扩大合成线性历史，实际资源限制及失败需如实记录。
- 安装验收脚本限制在 GitHub Actions runner 执行：Linux 会安装并卸载 `gitdock-preview`，若已有目标目录则拒绝运行；Windows/macOS 使用临时安装目录。不要在有正式安装或业务仓库的生产机执行。

## 首轮真实安装验证反馈

[CI #11](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51808379397) 三平台均通过编译和测试、生成实际 EXE/DMG/DEB。独立安装验收发现：macOS 包的 Protobuf `@rpath/libutf8_validity` 未被 Qt 部署工具闭包复制；Linux 包缺 Protobuf SONAME 和 libOpenGL（声明 OS 包依赖）；Windows 验收脚本错误地按混合大小写访问 SYSTEMROOT。新增严格 Mach-O @rpath/loader-path 依赖闭包审计、Linux SONAME 普通安装条目及 DEB 清单检查、Windows 大小写不敏感处理后重测。未通过之前不得标注安装成功。

## 后续门禁

P0-02 选区补丁生成、二进制/换行/极长行与过期快照完整测试；P0-03 跨平台进程树取消、磁盘/低内存、任务持久化与不得重放；P0-04 独立备份、变基/硬重置失败恢复（仅可丢弃副本）均仍未完成。五项 P0 不得因一次编译或安装烟测通过而宣布全部验收。

## CI #12 已验证的原始查询安装基线（2026-12-25）

[CI #12](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51809529962) 六个 job（编译/测试及独立安装各三平台）全部成功。20,000 线性提交、每次 5000 行、首次与重复执行；原仓库完整快照均相同且安装和卸载成功。

| runner | 首次/重复首批 ms | 首次/重复深页 ms | 首次/重复 UI+core RSS MiB |
| --- | --- | --- | --- |
| Windows | 96 / 89 | 88 / 96 | 100.79 / 101.70 |
| macOS | 72 / 68 | 68 / 60 | 122.86 / 114.89 |
| Ubuntu | 91 / 86 | 85 / 84 | 53.37 / 53.61 |

这是一版**原始查询**安装基线；后续私有索引版单独记录，不沿用此通过结论。参见 [P0-01 私有索引预览](P0-HistoryIndex.md)。

## CI #23 新反馈

[CI #23](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51872048036) 11/12 成功。三平台核心、编译、预览包及 8/9 独立安装任务成功；Windows 百万提交两次应用读取成功，最终首次卸载未在 30 秒内移除 executable/uninstaller。未能从原日志判断哪一个文件残留或实际 NSIS 子进程为何未成功；后续清理没有报告异常不等于首次验收成功。

新的 Windows 卸载验收记录实际安装的文件集合、独立临时目录、退出及观察到的子进程、残留文件样本、耗时，并在最多 60 秒独立卸载 watchdog 内要求**整个安装文件清单**消失、无已观察的卸载进程、无异常 launcher 退出且非产品 sentinel 保持。允许观察临时 uninstaller 子进程完成而不是仅依赖 launcher 退出。失败仍保留原报告；不手工删除产品文件以制造通过，也不把失败后清理重试当作首次成功。此变化待 Windows runner 验证，不调整 120 秒应用 watchdog 或内存安全上限。

## CI #30：额度恢复后的全量矩阵（2026-12-26，北京时间）

[CI #30](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51909770512)，PR head `bd05e1595a38c5d31c369ea06dc77f8f64af5b0c81d01c182419f8bba26a23eb`：三平台核心、桌面、打包、9 个独立安装任务全部成功（12/12）；9 项报告均确认安装/卸载及源仓库快照不变，25 批 × 2 轮/样例。Windows 20k/100k/1M 卸载分别 235/234/234 ms，报告安装文件剩余 0。

每个样例下列数据取两轮中的较大值，并非跨平台聚合或真实性能 SLA。IPC P95 为单轮 25 批最近秩 P95；全树 RSS 为 20 ms 抽样。

| 平台 | 提交数 | 私有索引 ms | 首批 IPC ms | 分页 IPC P95 ms | UI+core MiB | 全树 MiB | 最大事件循环间隔 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| Linux | 20000 | 263 | 20 | 25 | 54.25 | 60.91 | 48 |
| Linux | 100000 | 1102 | 21 | 29 | 54.34 | 92.48 | 69 |
| Linux | 1000000 | 14538 | 26 | 34 | 54.23 | 424.75 | 43 |
| Windows | 20000 | 1077 | 144 | 181 | 106.53 | 129.77 | 123 |
| Windows | 100000 | 2604 | 96 | 95 | 105.82 | 157.29 | 101 |
| Windows | 1000000 | 25531 | 97 | 116 | 106.55 | 490.82 | 137 |
| macOS | 20000 | 263 | 30 | 35 | 123.91 | 128.61 | 250 |
| macOS | 100000 | 1256 | 34 | 34 | 122.03 | 164.09 | 300 |
| macOS | 1000000 | 19499 | 51 | 62 | 123.36 | 493.86 | 437 |

Windows 百万样例分页 P95 从 #23 最差 361 ms 降至 116 ms，但仍超 100 ms 交互建议值，20k 最差 181 ms；macOS 百万样例事件循环间隔最坏 437 ms。不能以通过安装矩阵代替交互/滚动目标、其他平台架构、真实干净系统升级/签名、72 小时等验收。下一增量记录核心阶段耗时定位原因。本轮未包含后续 GD-025 文件预览 IPC/桌面改动。

## CI #31 历史差异预览、暂存摘要、分阶段查询基线（2026-12-26）

[CI #31](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51911930199)（提交 `661da35b`）全部 12/12 成功。三平台 Windows 2025、macOS 15、Ubuntu 24.04 核心测试、编译、桌面模型和打包通过；9 个 independent installed-preview job 的报告均有 `passed=true`、`repository_unchanged=true`、`install_uninstall_verified=true`，每项两轮均到 `file_preview_second`，25 个历史页有完整分阶段核心计时。实际应用已执行 HEAD→索引只读摘要、历史文件预览两页与 Qt 行锚点切换。三平台日志明确通过 `commit_file_preview_is_paged_bound_read_only_and_attribute_safe`、暂存区拆分索引、未出生引用与过期 HEAD，以及备份清单、任务账本测试。独立安装验收仍是合成线性仓库和特定 runner/架构；不能推断真实复杂仓库、生产签名或完整 P0 验收。

下表取每项两轮观测中各指标较差值（不一定同一轮）。核心分页 P95 是每轮 25 次分页请求的核心 `total_us` 最近秩 P95，换算 ms，**并非 IPC 或真实交互 P95**。预览为实际 IPC 首/第二页耗时，未包含后续展示缓存。

| 平台 | 提交数 | 索引 ms | 首批 IPC ms | 核心分页 P95 ms | 预览首/次页 ms | UI+core MiB | 全进程树 MiB | 最大心跳间隔 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Linux | 20000 | 192 | 22 | 21.726 | 102 / 102 | 55.34 | 61.12 | 83 |
| Linux | 100000 | 937 | 21 | 21.684 | 98 / 101 | 55.12 | 93.36 | 21 |
| Linux | 1000000 | 9921 | 20 | 24.740 | 102 / 100 | 55.36 | 426.07 | 39 |
| macOS | 20000 | 457 | 57 | 69.407 | 229 / 251 | 125.38 | 134.17 | 453 |
| macOS | 100000 | 1575 | 40 | 57.032 | 229 / 217 | 124.56 | 164.89 | 437 |
| macOS | 1000000 | 20161 | 69 | 56.416 | 235 / 215 | 122.70 | 493.75 | 432 |
| Windows | 20000 | 526 | 103 | 70.415 | 297 / 286 | 107.02 | 129.28 | 107 |
| Windows | 100000 | 2925 | 115 | 117.815 | 516 / 524 | 107.12 | 158.60 | 148 |
| Windows | 1000000 | 24716 | 88 | 113.308 | 399 / 397 | 107.32 | 491.22 | 137 |

- Windows 100k 两轮实际 IPC 分页 P95 均 118 ms，1M 分别 113/103 ms；仍未达到 100 ms 交互建议。所有平台的第二预览页耗时与首预览页近似，不能认为已经缓存或达到交互目标。
- macOS 20k/100k/1M 已观测到最长 453/437/432 ms 的全局定时器间隔；不能定位为某一 UI 操作、也不等同输入延迟。下一轮新增心跳分阶段归因和尾部不完整区间单列。
- 安全只读持续通过本矩阵，不等于故障、并发写锁、未暂存文件安全采集或真实恢复通过；#31 不包含后续采集及缓存改动。

## CI #32 会话展示缓存、工作区采集及心跳归因（2026-12-26）

[CI #32](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51915072685)（提交 `a7edea8b`）12/12 通过。三平台日志明确通过 worktree_capture 的三项单元测试、GD-025 缓存命中和失效回归、SHA-1/SHA-256 属性隔离独立探针，以及心跳数据校验。全部九个安装任务的 18 轮真实应用报告均 `passed=true`、仓库快照不变、安装/卸载成功；每轮 25 个完整历史分页记录并到达要求缓存命中的第二预览页。新工作区采集尚无用户 IPC，不将单元测试当作完整工作区/写事务验收。

下表取每项两轮各指标较差值（不同列可能来自不同轮）。分页为实际 IPC 最近秩 P95；两次文件预览各为 1 行分页；最大心跳间隔类别是达到全局最大值那轮中含该间隔的分组，transition 只表明跨阶段，不能归因给单个操作。

| 系统 | 提交数 | 索引 ms | 首批 IPC ms | 分页 P95 ms | 预览首/次页 ms | UI+core MiB | 全树 MiB | 最大心跳 ms / 类别 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Linux | 20000 | 263 | 21 | 26 | 101 / 14 | 55.14 | 62.64 | 40 / transition |
| Linux | 100000 | 791 | 21 | 24 | 99 / 14 | 55.41 | 93.46 | 22 / history_paging |
| Linux | 1000000 | 9249 | 22 | 24 | 100 / 13 | 55.44 | 426.14 | 105 / transition |
| macOS | 20000 | 592 | 49 | 77 | 188 / 25 | 124.30 | 133.09 | 535 / transition |
| macOS | 100000 | 1894 | 45 | 67 | 212 / 16 | 124.19 | 162.30 | 561 / transition |
| macOS | 1000000 | 20301 | 79 | 91 | 226 / 34 | 125.12 | 502.42 | 496 / transition |
| Windows | 20000 | 1097 | 170 | 152 | 542 / 70 | 107.72 | 130.39 | 174 / startup |
| Windows | 100000 | 4043 | 137 | 145 | 583 / 71 | 107.46 | 158.87 | 178 / startup |
| Windows | 1000000 | 30916 | 129 | 197 | 605 / 72 | 106.92 | 493.36 | 144 / startup |

- 与 #31 相同规模的实际第二预览页、两次较差值比较：Windows 百万 397→72 ms；macOS 215→34 ms；Linux 100→13 ms。其余规模全部第二预览页也明显下降；这是不同 runner 的实际观测，不是受控同机基准，不能估算固定加速倍率或声称首批/历史分页得到同等改善。第一批仍需完整安全校验。
- Windows 百万历史 IPC P95 为 130/197 ms（#31 为 113/103 ms），20k 最坏 152 ms；不宣称性能目标通过。Windows 最大心跳落在 startup 分组；macOS 三种规模最大间隔 535/561/496 ms 都在 transition 分组；跨阶段仍需进一步定位，不能作为真实用户输入延迟。维持原资源和完整性门禁。

## CI #33 原始工作区比较候选策略（2026-12-26）

[CI #33](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51916600009)（提交 `9a6dc365`）全部 12/12 成功；三平台 Rust 日志明确通过 `worktree_policy::tests::explicit_defaults_and_exact_full_attribute_coverage`、`rejects_ambiguous_or_transforming_config_and_bounds`，独立 SHA-1/SHA-256 raw policy 探针均通过。9 项独立安装的 18 轮报告均已核验 `passed`、`repository_unchanged`、`install_uninstall_verified`，每轮完成 25 页、历史差异预览第二页缓存。该模块仅判断受限原始字节比较候选，不是生产配置证据；本轮没有暂存文件差异 IPC 和未暂存内容读取。

取两轮各指标较差值（不同列可能来自不同轮）。历史分页为实际 IPC P95，不等同真实交互延迟。

| 系统 | 提交数 | 索引 ms | 首批 IPC ms | 分页 P95 ms | 预览首/次页 ms | UI+core MiB | 全树 MiB | 心跳峰值 ms / 类别 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Linux | 20000 | 343 | 22 | 30 | 107 / 13 | 55.24 | 62.19 | 60 / transition |
| Linux | 100000 | 1111 | 21 | 28 | 110 / 14 | 55.12 | 93.67 | 31 / transition |
| Linux | 1000000 | 9425 | 20 | 24 | 101 / 15 | 55.35 | 425.96 | 22 / history_paging |
| macOS | 20000 | 323 | 32 | 48 | 174 / 16 | 124.64 | 132.00 | 282 / transition |
| macOS | 100000 | 1620 | 39 | 50 | 166 / 16 | 123.00 | 165.12 | 351 / transition |
| macOS | 1000000 | 16655 | 47 | 58 | 202 / 20 | 122.64 | 492.62 | 268 / transition |
| Windows | 20000 | 593 | 95 | 98 | 434 / 61 | 106.86 | 129.59 | 203 / startup |
| Windows | 100000 | 2538 | 99 | 120 | 543 / 59 | 107.31 | 158.82 | 197 / startup |
| Windows | 1000000 | 29325 | 119 | 135 | 533 / 67 | 106.87 | 493.73 | 132 / startup |

Windows 百万分页 P95 135/134 ms，未达到 100 ms 建议目标；macOS 跨阶段最大心跳间隔 282/351/268 ms（20k/100k/1M），仍未定位单一操作。后续暂存差异将使用私有索引与每页完整复核，不适用不可变历史缓存；必须单独测量。原源仓库安全和资源门禁不放松。

## CI #35 暂存差异 IPC 与过滤器夹具修复（2026-12-26）

[CI #35](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51919964670) attempt 1、PR head `7a9e30fa6a591b42005924722ce78247843927021098c10096023e91c7fd83a8`，12/12 完成且成功。逐一核对三平台实际 checkout 核验步骤、Rust 测试日志（非仅 job 结论）、8 项 Python 探针、桌面 CTest、构建及打包；Windows/macOS/Linux Rust 测试分别 45/48/50 项通过、0 失败（23+14+6+2 / 24+16+6+2 / 26+16+6+2），含 SHA-1/SHA-256 的 staged preview 哨兵及过期索引回归，Python staged preview 双格式通过。三平台预览包分别为 EXE/DMG/DEB，9 个独立安装报告 artifact 均绑定该完整 head/attempt，报告 JSON 已从对应 job 日志逐项读取：18 轮 `passed=true`、每轮完成 25 个历史页、5000 展示行，完整指定提交数，全部到达 `staged_preview_second`；每项 `repository_unchanged=true`、`install_uninstall_verified=true`。验收实际执行 HEAD→索引文件差异的两页 IPC，确认未读取 dirty worktree、无缓存冒充及稳定分页；尚未覆盖下一提交的普通工作区导航。

各列取同一规模的两轮较差值（可能来自不同轮）。历史 IPC P95 由每轮 25 个请求（first_page 加 24 个后续页）最近秩计算后取较大值；首批发生于索引完成后。历史/暂存预览为实际单行 IPC 请求，不是用户输入延迟。RSS 为 20ms 采样峰值，不是硬限额；心跳类别来自最大间隔所属分组，transition 不归因给单一操作。

| 系统 | 提交数 | 索引 ms | 首批 IPC ms | 分页 P95 ms | 历史预览首/次页 ms | 暂存预览首/次页 ms | UI+core MiB | 全树 MiB | 心跳峰值 ms / 类别 | 验收 artifact |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| Linux | 20000 | 199 | 19 | 24 | 102 / 13 | 139 / 179 | 55.61 | 60.90 | 88 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51919964670/artifacts/17901002662) |
| Linux | 100000 | 794 | 21 | 24 | 100 / 14 | 135 / 168 | 55.71 | 93.47 | 82 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51919964670/artifacts/17900803281) |
| Linux | 1000000 | 14346 | 21 | 33 | 103 / 13 | 143 / 140 | 55.52 | 425.69 | 33 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51919964670/artifacts/17901222825) |
| macOS | 20000 | 473 | 65 | 65 | 252 / 32 | 302 / 517 | 123.50 | 131.55 | 490 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51919964670/artifacts/17900469858) |
| macOS | 100000 | 2277 | 53 | 59 | 246 / 23 | 273 / 252 | 127.88 | 166.67 | 405 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51919964670/artifacts/17902130332) |
| macOS | 1000000 | 18889 | 78 | 87 | 200 / 31 | 313 / 302 | 125.91 | 495.08 | 438 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51919964670/artifacts/17901570824) |
| Windows | 20000 | 819 | 113 | 145 | 478 / 60 | 627 / 624 | 107.41 | 130.24 | 136 / startup | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51919964670/artifacts/17900468695) |
| Windows | 100000 | 3800 | 163 | 202 | 714 / 73 | 782 / 762 | 107.34 | 158.94 | 176 / startup | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51919964670/artifacts/17901960200) |
| Windows | 1000000 | 33243 | 118 | 131 | 491 / 60 | 635 / 639 | 107.16 | 493.05 | 135 / startup | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51919964670/artifacts/17901213250) |

- 百万线性图均为 60,001,112 B，Windows 百万分页 P95 两轮 131/131 ms，100k 最坏 202 ms；仍未达 100 ms 交互建议。暂存差异每页重新复核，Windows 百万两页最坏 635/639 ms，不能以历史缓存优化推断其性能；macOS 最大心跳为 490 ms（20k、跨阶段）。
- Windows runner 为 x64/Git 2.56.1.windows.2（4 CPU、16379 MiB RAM），macOS 为 arm64/Git 2.56.1（3 CPU、7168 MiB），Linux 为 x64/Git 2.56.1（4 CPU、15702–15984 MiB）；不同 runner 数据并非受控同机对比。仍缺真实复杂 DAG、真实交互及生产签名、写事务和恢复验证。
- CI #34 的 Windows job 虽标 success，但实际 Rust 日志与其他平台一样在 `protocol.rs:708` 失败，默认 PowerShell 执行多条 native 命令时后续 Python 成功掩盖了 Cargo 失败。#35 已逐行确认 Windows Cargo 各 target 均 0 failed，不能把 #34 认作通过；后续 CI 使用显式 Bash + `set -euo pipefail`，保持所有原有测试、预算和三平台矩阵。对修改后的真实 workflow step 本地注入假的 Cargo 或中间 Python 命令退出 23，均立即退出 23 且不执行后续命令；成功路径全部八个 Python 探针执行。真实 Windows runner 的新 workflow 脚本待下轮。


## CI #36 常规工作区暂存预览与过期清除（2026-12-26）

[CI #36](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51926682081) PR head `02e6a014c2c942483e7ffe337ee8f9a2c2e61ab3d2d2f89ca29a89ab3c991b7d`，attempt 1 为 11/12（macOS 20k 取消，API 无步骤、日志 BlobNotFound、无验收报告；无证据表明应用失败）。仅重跑该 job；attempt 2 全部 12/12 success，保留原三平台构建及八组成功报告，补齐 macOS 20k（job 160598399835、artifact 17909802941），同一完整 head、同一 macOS DMG SHA-256。实际三平台 Rust 日志分别 Windows 45、macOS 48、Linux 50 项通过、0 失败，CTest 1/1 各自通过，显式 Bash fail-fast 的 Git/core 测试步成功；9 项独立安装均已逐项解析 job 中的报告 JSON。18 轮皆 `passed=true`、25 页实际请求、5000 展示行、指定完整 index_commit_count，最终 phase 为 `staged_workspace_stale`，两个普通工作区验收时序存在；9/9 `repository_unchanged=true`、`install_uninstall_verified=true`。真实普通界面入口/返回与 stale token 清除/刷新门禁由此验收，未读取未暂存内容且不开放生产写入。

以下各列为两轮较差值，可来自不同轮。分页 P95 为 25 个实际 IPC 请求的最近秩；UI entry/stale 为安装烟测驱动的工作区导航及过期处理时序，非真实用户输入延迟。RSS 为采样峰值，心跳类别仅说明阶段/跨阶段，不作具体归因。

| 系统 | 提交数 | 索引 ms | 首批 IPC ms | 分页 P95 ms | 历史预览首/次页 ms | 暂存预览首/次页 ms | 常规入口/过期 ms | UI+core MiB | 全树 MiB | 心跳峰值 ms / 类别 | 验收 artifact |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| Linux | 20000 | 299 | 22 | 32 | 107 / 14 | 148 / 148 | 150 / 74 | 55.54 | 62.29 | 28 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51926682081/artifacts/17904356417) |
| Linux | 100000 | 829 | 21 | 24 | 102 / 13 | 138 / 168 | 141 / 66 | 56.10 | 93.50 | 85 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51926682081/artifacts/17903828624) |
| Linux | 1000000 | 12505 | 22 | 32 | 105 / 14 | 143 / 143 | 148 / 71 | 55.98 | 426.30 | 38 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51926682081/artifacts/17904485843) |
| macOS | 20000 | 363 | 47 | 53 | 211 / 29 | 359 / 247 | 553 / 141 | 129.11 | 133.47 | 593 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51926682081/artifacts/17909802941) |
| macOS | 100000 | 1218 | 31 | 50 | 208 / 22 | 257 / 271 | 275 / 152 | 129.52 | 164.00 | 297 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51926682081/artifacts/17903534349) |
| macOS | 1000000 | 28070 | 363 | 147 | 290 / 43 | 388 / 410 | 378 / 200 | 128.61 | 493.45 | 511 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51926682081/artifacts/17904259061) |
| Windows | 20000 | 1805 | 227 | 217 | 513 / 63 | 820 / 936 | 749 / 436 | 108.00 | 130.12 | 241 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51926682081/artifacts/17903547846) |
| Windows | 100000 | 2921 | 115 | 143 | 583 / 62 | 641 / 635 | 656 / 294 | 108.06 | 158.71 | 247 / startup | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51926682081/artifacts/17904461011) |
| Windows | 1000000 | 28135 | 101 | 119 | 1098 / 58 | 607 / 771 | 623 / 406 | 107.86 | 493.64 | 131 / startup | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51926682081/artifacts/17903644722) |

- 同平台三个规模的报告包 SHA-256 一致：Linux `bce61f6e98e2cc20f609da11b603072f48093910823b3fa448910f29e70b0911`，macOS `0dfecb83276827d0b00c3cb660fd874e41efef9bca2fc60415df14ac4ac6ab17`，Windows `c7a947b9943022edd3771136724d00fffea5771f515b65dd465ba97d5ff0db33`。报告属于特定 runner 架构（Linux/Windows x64、macOS arm64）。
- Windows 百万 IPC P95 119 ms，20k 217 ms；macOS 百万 147 ms、最长心跳 593 ms（20k transition）。仍未达 100 ms 交互建议值；不能宣称真实输入、复杂 DAG、正式签名、升级回滚、完整 P0 性能/恢复或写事务通过。


## CI #37 私有索引精确成员解析门禁（2026-12-26）

[CI #37](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51943909352) PR head `30632bb4bca034f20852037ff747076e2eebbcb00cdf8cc83d34bd25d83211de`，attempt 1 全量 12/12 success。逐项读实际 job 日志核对 checkout 目标、Rust 各 target、Python 探针、Qt/CTest、打包与独立安装；Windows/macOS/Linux Rust 分别 47/50/52 项通过、0 失败（25+14+6+2 / 26+16+6+2 / 28+16+6+2），三平台 CTest 均 1/1 通过。新增 `worktree_member::tests::raw_key_regular_stage_zero_and_full_object_format` 与 `rejects_missing_flags_conflicts_modes_and_ambiguous_output` 均实际通过；独立 SHA-1/SHA-256 CLI probe 在每平台均输出 PASS（真实空 blob、ITA、flags、冲突、字节/mtime 不变及 filter 哨兵）。该门禁是纯解析及独立 fixture 的证明，尚未接入实际工作区读取。

9 个独立安装均有同一完整 head、attempt 1 的未过期报告 artifact，逐一解析安装 job 实际输出的报告 JSON：18 轮全部 `passed=true`，指定完整 commit count、25 实际历史页请求、5000 展示行、正常工作区入口/过期时序并达到 `staged_workspace_stale`；9/9 `repository_unchanged=true`、`install_uninstall_verified=true`。三个预览包 artifact 均存在，同平台三个规模报告的实际包 SHA-256 相同。

以下为同一规模两轮各指标最差值；分页 P95 为 25 次实际 IPC 最近秩后取两轮较大者。RSS 是采样峰值，心跳类别仅作区分，不推断单一原因。UI entry/stale 是安装烟测驱动时序，不等同真实用户输入延迟。

| 系统 | 提交数 | 索引 ms | 首批 IPC ms | 分页 P95 ms | 历史预览首/次页 ms | 暂存预览首/次页 ms | 常规入口/过期 ms | UI+core MiB | 全树 MiB | 心跳峰值 ms / 类别 | 验收 artifact |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| Linux | 20000 | 198 | 21 | 25 | 100 / 14 | 135 / 139 | 143 / 67 | 55.68 | 61.84 | 25 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51943909352/artifacts/17910672199) |
| Linux | 100000 | 783 | 22 | 24 | 99 / 13 | 133 / 138 | 136 / 67 | 55.90 | 93.56 | 72 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51943909352/artifacts/17911390170) |
| Linux | 1000000 | 9377 | 20 | 28 | 100 / 14 | 139 / 171 | 140 / 68 | 55.74 | 425.99 | 89 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51943909352/artifacts/17910458798) |
| macOS | 20000 | 348 | 39 | 88 | 226 / 30 | 297 / 279 | 332 / 144 | 128.05 | 130.38 | 362 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51943909352/artifacts/17911021658) |
| macOS | 100000 | 1294 | 31 | 58 | 196 / 14 | 202 / 181 | 205 / 115 | 127.62 | 164.59 | 360 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51943909352/artifacts/17910683206) |
| macOS | 1000000 | 21842 | 101 | 101 | 254 / 35 | 337 / 303 | 289 / 138 | 126.88 | 505.98 | 536 / transition | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51943909352/artifacts/17911201733) |
| Windows | 20000 | 1012 | 267 | 173 | 600 / 73 | 766 / 772 | 748 / 352 | 107.76 | 129.75 | 177 / startup | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51943909352/artifacts/17909869520) |
| Windows | 100000 | 3459 | 120 | 125 | 542 / 71 | 1113 / 683 | 691 / 329 | 107.64 | 159.40 | 210 / startup | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51943909352/artifacts/17910588287) |
| Windows | 1000000 | 35510 | 116 | 132 | 476 / 62 | 637 / 648 | 642 / 305 | 107.27 | 492.20 | 160 / startup | [报告](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51943909352/artifacts/17911246531) |

- 实际安装包 SHA-256：Linux `0e409247bd35a43d08557b1eb593885ec4eba24b11186c2037e092eae68bd915`，macOS `2825d36cf9664af090be599386e3eb8c10a1c43510d7c39da0331d56cd6358d7`，Windows `81a229d387d576324422d02f1de2a81c01ba89df4adf153923c1d51aff96ab0e`。Git 2.56.1（Windows 2.56.1.windows.2）、Linux/Windows x64、macOS arm64。
- Windows 20k/100k/1M 分页 P95 分别 173/125/132 ms，macOS 1M 为 101 ms，仍超过 100 ms 交互建议；macOS 1M 最大心跳 536 ms，跨阶段。真实复杂 DAG、实际交互、写事务/恢复、生产签名均未验收。本轮不更改任何现有预算或安全门槛。

## 2026-12-27 工作区模块本地回归

Windows x64，Qt 6.12.1、MinGW、Rust 1.101.0、Git 2.55.0.windows.2。使用带验收入口的 Release 源码构建和 Qt offscreen 平台，复用 `tests/package_smoke.py` 的隔离环境、合成仓库、采样与报告检查。两次在同一个有 20,000 次提交、暂存改动、额外的工作树修改及中文未跟踪文件的临时仓库启动应用。测试通过原生控件切换差异方向、核对单侧选行及整块、筛选索引清单、返回并处理旧快照。

| 测量项 | 第一轮 | 第二轮 |
| --- | ---: | ---: |
| 桌面全流程墙钟时间 | 26.635 s | 26.499 s |
| 进程树抽样峰值 | 94.74 MiB | 95.20 MiB |
| 事件循环最大心跳间隔 | 55 ms | 70 ms |
| 反向差异首批 | 1,624 ms | 1,663 ms |
| 单侧选行核对 | 2,237 ms | 2,240 ms |
| 完整块核对 | 2,150 ms | 2,216 ms |
| 浏览普通索引文件 | 1,246 ms | 1,284 ms |

两轮均通过仓库文件树和逐文件修改时间比对，未残留私有索引目录。这里的心跳间隔只反映事件循环响应。草稿核对仍需多次启动 Git 并重新采集索引，约 2.2 秒的等待时间仍有优化空间。生产安装来源没有注册，未检查工作树内容和未跟踪路径。真实桌面交互、生产签名、安装卸载和三平台矩阵均未在本轮执行。

## 2026-12-28 工作区、选行事务与备份恢复

Windows x64 源码构建，Qt 6.12.1、MinGW、Rust 1.101.0、Git 2.55.0.windows.2。写操作限定在测试创建的临时仓库内。

- Rust 全目标测试 90 项通过，包括单元 53 项、索引事务 7 项、管道 22 项、选行 6 项、账本 2 项。收尾修改后另对归档、清单、账本和事务复测 18 项，不重复计数。SHA-1 和 SHA-256 仓库均从单份归档在源仓库消失后独立重建，通过 `git fsck --full --strict`。子进程在替换索引后退出，恢复过程没有再次发布索引。
- Qt CTest 4/4 通过。`workspace_flow` 用真实主窗口与核心管道验证外部锁占用、手动重查、选区保留和失效、刷新清单后按原始键恢复多选、离开时取消请求，以及保留外部锁和仓库原始内容。
- 14 个 Python 探针通过，包含 `verify_git_formats.py` 和三平台构建共有的 13 个脚本。`verify_object_preview.py` 首轮受本机沙箱内 MSYS 进程限制影响，单独复测通过两种对象格式。Linux x86_64 全目标 `cargo check` 通过。受信安装的正向用例需另备固定来源的 Git 运行 `tests/verify_attested_git_fixture.py`。

同一 20,000 提交临时仓库使用 Release 验收入口与 Qt offscreen 连续启动两轮。应用读取历史、逐行与整块核对取消暂存草稿，从清单跳转至暂存差异后返回。每轮核验原始文件摘要与修改时间，均未改变，临时索引已清除。

| 测量项 | 第一轮 | 第二轮 |
| --- | ---: | ---: |
| 桌面流程总耗时 | 28.318 s | 27.895 s |
| 进程树抽样峰值 | 95.45 MiB | 94.86 MiB |
| 事件循环最大心跳间隔 | 66 ms | 68 ms |
| 反向差异首批 | 1,634 ms | 1,614 ms |
| 单侧选行核对 | 2,149 ms | 2,106 ms |
| 完整块核对 | 2,144 ms | 2,144 ms |
| 文件清单 | 1,224 ms | 1,225 ms |
| 从清单查看暂存差异 | 1,533 ms | 1,517 ms |
| 返回清单并恢复选择 | 1,249 ms | 1,236 ms |

本轮较早的构建曾在单侧选行核对阶段观察到一次 1,083 ms 的心跳间隔，同组第二次运行最大间隔为 47 ms。上表两轮未复现，原因尚未确定。草稿核对仍需两秒左右，以上数据不代表真实键鼠交互、签名安装或全量性能门槛已通过。

## 2026-12-28 工作区模块三平台 CI #40

[GitHub Actions #40](https://github.com/bubu602/gitVisualWorkbench/actions/runs/52203201811) 核对的提交为 [`14997da78a0a5fdec2394491eddf6235ed439a10f113513db60b904231278c73`](https://github.com/bubu602/gitVisualWorkbench/commit/14997da78a0a5fdec2394491eddf6235ed439a10f113513db60b904231278c73)。使用 Qt 6.8.3、Rust 1.101.0、Git 2.56.1（Windows 2.56.1.windows.2）。三平台在独立安装作业中各运行两轮，均读到完整的 20,000 条提交，工作区草稿核对、清单跳转及过期检查通过，原仓内容不变，临时索引已清除，卸载成功。

| 平台 | Rust 通过 | Qt CTest | 两轮总耗时（秒） | 核心分页 P95（毫秒） | 最大心跳间隔（毫秒） | 进程树抽样峰值（MiB） |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Ubuntu 24.04 x64](https://github.com/bubu602/gitVisualWorkbench/actions/runs/52203201811/job/161446676633) | 98，另跳过 1 | 4/4 | 3.093 / 5.033 | 27.7 / 27.5 | 44 / 30 | 65.12 / 65.32 |
| [Windows 2025 x64](https://github.com/bubu602/gitVisualWorkbench/actions/runs/52203201811/job/161446676645) | 90 | 4/4 | 16.328 / 15.484 | 126.2 / 165.2 | 217 / 68 | 132.04 / 131.62 |
| [macOS 15 ARM64](https://github.com/bubu602/gitVisualWorkbench/actions/runs/52203201811/job/161453446863) | 96 | 4/4 | 6.742 / 4.852 | 56.8 / 50.1 | 434 / 223 | 132.72 / 135.30 |

- 本轮只触发一条工作流。macOS ARM64 两次因托管运行器容量不足未分配到机器，分别影响首轮构建和第二轮安装。首轮安装因此找不到 DMG。第三次尝试补齐安装，三次使用同一提交。这里采用各平台最后一次有效验收。
- Linux 预览包通过 xcb 依赖审计和 X11 启动。需要指定 Git 源码的 `attested_worktree_preview_from_static_build` 仍按配置跳过，后续任务见 `p0-02-attested`。Windows 核心分页 P95 仍超过 100 ms 的交互建议值，macOS 的最大心跳间隔出现在阶段切换期间。此次未跑 100,000 或 1,000,000 提交规模。
- 安装包 SHA-256 为 Linux `2796c802e25fccd4fe8987b48e441b9769b4e651907a174f24c7ff3e13ccbf58`、Windows `93fe0adea3270db0365f7281648246e62d57c834dcd851a0b32aaf1d5a5a1c23`、macOS `0b013b14254ea66695477ad32c362c657f4c5eb6c55b6dabdded712ed3a5c79f`。这些摘要对应安装文件，外层 GitHub ZIP 另有摘要。
