# GitDock P0 安装、运行与读安全验收

依据架构第 05、06 节。**这是验收工具与门禁，不是 P0 全部通过的报告。** 所有测试均在独立 hosted runner 的临时合成仓库执行；不得将业务仓库传给脚本。PR 仍保持 draft，禁止开放任何写操作。

## P0-05 预览安装矩阵

| 构建 runner | 预览包 | 独立 runner 验证 | 尚未覆盖 |
| --- | --- | --- | --- |
| windows-2025 x64 | NSIS EXE | 静默安装到临时目录、实际 UI+core、本机 Git、卸载与非产品文件保留 | Windows 11/其他版本、ARM64、签名、版本间升级 |
| macos-15 runner 原生架构 | DMG | 只读挂载、复制 .app、脱离 DMG 运行、移除复制的 .app | Intel/ARM64 全组合、Developer ID/notarization、Gatekeeper 真正下载验证 |
| ubuntu-24.04 x64 | DEB | 系统包管理器安装至 /opt/gitdock-preview、私有 Qt/Protobuf 依赖路径审计、Xvfb 下真实 XCB 插件启动、dpkg 卸载 | RPM、AppImage、其他 glibc/发行版、Wayland、ARM64 |

包不自动发布，只有 PR Actions artifacts；SHA-256 校验和仅用于传输完整性，不等于发布签名。macOS 仅 ad-hoc codesign 用于 Mach-O 修改后的 loader 一致性。Ubuntu 包的基础系统图形库由包管理器自动解析，Git 仍需 >=2.45，应用自身检查；不要求安装开发 SDK。Hosted runner != 真实干净桌面系统，可能预置系统运行库；尚需专门干净 VM 重测。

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
