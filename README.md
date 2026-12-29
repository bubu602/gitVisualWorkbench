# GitDock / Git Visual Workbench

基于 V3 高保真设计（235 屏）与开发 SPEC 的跨平台本地 Git 桌面客户端。工程架构采用 Qt 6 Widgets / C++、独立 Rust / Tokio 核心、Protobuf 私有本地管道、用户本机 Git CLI。已确认的完整架构见 [Architecture](docs/Architecture.md)，开发基线见 [SPEC](docs/design/SPEC.md)。

## 协作开发

使用 **`dev` 分支**。初次接手读 [AGENTS.md](AGENTS.md) 和[当前开发进度](docs/LOCAL-HANDOFF.md)。[云端接手指令](docs/agents/GORK.md)可直接交给 gork。[多 Agent 协作说明](docs/agents/README.md)包含任务分工、认领、交接和集成流程。

```sh
python3 tools/tasks.py list --fetch
python3 tools/tasks.py show p0-02-ignore
```

每个任务使用独立的 `task/<任务号>` 分支，交接记录与代码一起推送。整合完整模块后集中验证。[工作区基线 `5485519` 的 CI #45](https://github.com/bubu602/gitVisualWorkbench/actions/runs/52491925517) 已通过三平台安装验收。当前各平台的触发方式见[验收记录](docs/P0-Acceptance.md)。

## 目前：0.1.0 P0 只读纵向切片

仓库概览显示打开时的根目录、Git/公共目录、对象格式、HEAD、分支数量和操作序列；刷新后重新检测。顶部「贮藏记录」「合并预览」提供只读入口，侧栏可滚动。

- GD-010：选择本地目录、明确确认 Git 可执行文件和仓库信任、最近记录；核心识别工作树、裸库、对象格式、HEAD、浅历史与未完成序列。
- GD-001：固定打开时的提交对象范围（HEAD / 本地分支），分批历史模型与拓扑连线、定位已加载记录、切换范围取消旧查询。可按提交说明在打开时固定的当前分支范围内字面搜索（不限已加载条目，最多展示 100 条），独立结果表可打开提交详情，不改变拓扑。侧栏可查看本地标签与远程跟踪引用（各最多 200 条，不联网），可查看本地 HEAD 引用日志及贮藏日志（各最多 200 条）、常规贮藏的基准/索引/未跟踪父级只读详情；关联工作树列表展示注册路径、分支、HEAD、锁和可能失效状态（不打开或移除路径）；比较打开时固定的本地分支尖端的双向独有提交与共同祖先，并跳转到完整提交对象详情；从分支对照可在隔离临时对象库中模拟右侧到左侧的合并，区分冲突、无冲突、可快进及已包含，显示有限路径影响，不更新源仓库或执行合并（仅支持有限普通文件树、完整历史及单一共同祖先）；冲突路径可查看共同祖先、目标、来源三方原始历史文本及缺失/二进制/超限提示，逐段翻阅但不等于冲突自动对齐或解决；可在详情中复核本地新建/恢复分支短名称及已知精确/层级冲突，所有这些操作均为只读。提交详情还支持在固定提交文本内字面搜索，并按原始路径与命中行查看有界上下文，不读取当前工作树。可从提交详情浏览该提交的完整目录级文件树（每页 100 项，超预算拒绝），进入子目录、查看普通 UTF-8 文本文件及空文件、逐段翻阅并返回目录；符号链接和子模块仅显示对象元数据。文件树普通文件可追溯固定提交的单路径历史（含 Git 改名启发式，前 100 条，不依赖当前工作树）。侧栏可查看固定 HEAD 的 gitlink 目录和记录的对象标识，不读取子模块 URL 或当前检出状态。历史文本还可查看本段行归属（最多 101 行），展示来源提交、原始行范围、作者与时间，可跳转来源提交详情；浅克隆不提供不完整的归属结果。
- GD-060：完整对象标识、作者/提交者、父级、方向性变化统计、双选比较和反向比较；超大或不可用对象降级为路径摘要。
- 工作区（GD-021/022/025/219/233）支持按路径和状态筛选、查看暂存差异、按行或按完整变更块核对取消暂存草稿。遇到索引锁时可保留选区并手动重查。
- 「查看文件状态」合并暂存摘要和索引清单，显示普通文件、精确改名、冲突阶段、特殊索引项、模式及对象 ID。普通安装不读取工作树内容，未核对的状态显示为「未检查」。
- 核心握手、版本拒绝、请求标识与代次、单查询执行、取消受理和实际结果、帧与输出上限、核心离线状态。
- 无通用 Shell、无网络命令、无写操作；不自动重试、不修改安全设置、不传输代码。所有写功能在工程验证完成前保持关闭。

- 并行冲刺增量：支持固定本地分支和提交边界的交互式变基草稿、线性二分定位与候选查看、重置影响草稿、提交的稳定补丁标识/两提交等价比较、最多 100 条历史范围的贡献者抽样与本地版本描述。均为有限只读观察或草稿，不执行实际变基、二分定位、重置或修改仓库；详细边界见 [变基草稿](docs/PARALLEL-REBASE.md)、[二分定位](docs/PARALLEL-BISECT.md)、[重置](docs/PARALLEL-RESET.md)、[补丁](docs/PARALLEL-PATCH.md)、[历史统计](docs/PARALLEL-STATS.md)。

- 第二、三批并行增量：固定提交的属性与对象元数据、提交中大文件逻辑尺寸、精确本地引用、签名标记存在性（非验签）、直接仓库/远端配置脱敏概览；有限的拣选与还原模拟、轻量/附注标签草稿、两轮最多各 8 条第一父链补丁比较、修订 HEAD 与检出/切换风险草稿。界面将次要工具集中在可滚动的提交详情中，保持文件差异原入口。均不访问远端，不执行真实操作；详细限制见 [冲刺交接](docs/SPRINT-BUBU.md)及各模块文档。

这不是全部 235 屏的完成版。尚未提供实际提交、暂存、推送、重置、恢复、真实 Git 执行事务、完整补丁编辑或正式安装包。详见 [P0 验证矩阵](docs/P0.md)。

### 试用工作区

1. 打开可信仓库，进入「工作区」，选择一个已有暂存变更的文本文件，点击「查看已暂存差异」。
2. 勾选「按行预演取消暂存」。新视图按索引 → HEAD 排列，左侧勾选要移除的索引行，右侧勾选要从 HEAD 恢复的行。也可先定位一行，再点击「选择本块」。跨页块需要先加载完整。
3. 用「只看已选」复核所有选中行，点击「核对草稿」查看预计的行数、字节数和对象 ID。切换文件或方向会清空选择。若索引已变化，返回工作区刷新后重新选行。
4. 如核对草稿或加载后续页时索引被占用，等其他操作结束后点击「重新检查索引」。重查通过会保留勾选和分页位置。核对草稿需再次点击，应用不会移除外部锁。
5. 返回工作区，打开「查看文件状态」。即使没有暂存变更也可以查看索引清单。选择一项已暂存文件，可从此处查看其差异。返回时会重新核对清单，并恢复原来的路径筛选和定位。
6. 在其他程序里修改暂存区后，点击「刷新文件状态」。刷新会重新获取暂存摘要和索引，保留筛选条件及仍然可见的原选项。遇到索引锁时，等其他操作结束后再手动刷新。显示「未检查」时，无法据此判断工作树是否干净。
7. 点击「提交前复核（只读）」输入拟提交的说明，重新核对暂存快照及可能敏感的文件名、有限小文本标记、未检查内容、冲突与特殊模式。此功能不执行提交、不运行钩子；最多尝试 32 个文件、单个 128 KiB、合计 1 MiB，不证明提交身份或内容安全；仅提示仓库直接配置中的姓名/邮箱是否设置、签名配置与钩子路径状态，不回传原值、不读取包含文件或执行钩子。

## 开发构建

开发机需要 Qt 6.5+（Widgets、Test）、CMake 3.21+、C++17 编译器、Protobuf 编译器和 C++ 库、Rust/Cargo（CI 锁定 Rust 1.101.0 开发工具链；最终用户不需要），以及 Git 2.45+。这些是开发依赖，不是最终用户的额外运行时要求。P0-05 的预览包验收验证 Qt / Protobuf / 核心及运行库随包部署。正式发布仍需通过完整验收。

```sh
cargo test --locked --manifest-path core/Cargo.toml --all-targets
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTING=ON
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
```

Linux 单配置构建启动 `build/GitDock`，macOS 为 `build/GitDock.app`，Windows 多配置构建为 `build/Release/GitDock.exe`。CMake 会在增量构建时同步同目录的核心程序。Windows 如使用 vcpkg 安装 protobuf，配置时传入 vcpkg toolchain。Rust 构建默认使用锁定依赖中的 protoc。如果该程序无法在本机启动，可将环境变量 `PROTOC` 指向开发环境中可用的 protoc 绝对路径。Git 可执行文件位置需经用户确认。

Windows CI 使用 Release 专用的 `cmake/triplets/x64-windows-gitdock-release.cmake` 和 vcpkg 二进制缓存。Debug 构建可使用标准 `x64-windows` triplet。

| 入口 | 构建与验收范围 |
| --- | --- |
| `ci/native`、同仓 PR、包含此工作流的 `main` | Windows 和 Linux。默认使用 20,000 条提交，PR 的 `p0-performance-gate` 标签启用三个规模 |
| `ci/linux-fast` | 仅 Linux 核心与探针 |
| `ci/macos` | 仅在安排集中回归时单独推进。构建 macOS DMG，在另一台运行器上按 20,000、100,000、1,000,000 条提交顺序验收 |
| `dev`、`task/*` | 普通推送不触发构建 |

完成模块后按[集成步骤](docs/agents/README.md)推进 `ci/native`。可用 `python3 tools/acceptance_report.py report.json` 离线查看[两轮安装验收结果](docs/P0-Acceptance.md#离线汇总安装验收)。

```sh
cmake --install build --config Release --prefix out
python tests/verify_git_formats.py
```

第二条命令是独立 Git CLI 格式烟测，不能代替 Rust / Qt 测试。三平台 CI #9 已完成核心/桌面构建与测试。

## P0 验收安装包（内部预览）

CI 在同一已验证提交上生成 Windows NSIS EXE、macOS DMG、Ubuntu 24.04 DEB，保存为 Actions artifact（附 SHA-256），并在独立 hosted runner 安装、启动、读取临时仓库、卸载。没有自动发布 GitHub Release；预览包未进行生产签名、macOS notarization 或发行版全覆盖。Linux 包使用私有 `/opt/gitdock-preview`，正常发行版系统库由包管理器解析；不需要 Qt、Rust、Protobuf SDK。预览版本在 Ubuntu 的启动路径为 `/opt/gitdock-preview/bin/GitDock`。

验收默认使用 20,000 条合成提交，手动运行 Actions 可选 100,000 / 1,000,000 条。每次分别测量首次启动及重复启动、IPC 查询时间、抽样 RSS、Qt 事件循环停顿代理指标；哈希比对仓库完整文件树。测试入口仅在 CI 预览构建开启，不是正式应用功能。

开发机可用：
```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTING=ON -DGITDOCK_ENABLE_ACCEPTANCE_SMOKE=ON -DGITDOCK_ENABLE_PREVIEW_PACKAGING=ON
cmake --build build --config Release
cpack --config build/CPackConfig.cmake -C Release -B dist
```

平台打包工具需另外准备（例如 NSIS、Xcode 命令行工具或 Linux 的 dpkg 与 patchelf）。Linux 开发机可用 `python3 tools/verify_linux_preview.py dist/GitDock-0.1.0-preview-Linux-x86_64.deb` 进行无 sudo 的独立解包、运行库检查及 Xvfb 试运行（需 Xvfb 和 Python psutil；不代替独立安装/卸载矩阵）。受限环境无法创建 X11 套接字时可显式追加 `--offscreen`，只证明无头运行，不计作真实 XCB 显示或安装验收。详细口径、安装命令与尚未验收的边界见 [P0 验收计划](docs/P0-Acceptance.md)。[CI #12](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51809529962) 的三个预览包已通过独立安装、只读查询和卸载；后续版本必须重新验收。

新增实验性 [私有历史索引](docs/P0-HistoryIndex.md)：提交历史页可主动建立独立临时索引、加速固定范围的分页，不改原仓库。CI #18 已在三平台通过百万样例安装/读/卸载矩阵，后续安全强化版本仍待完整重验。

[选行计划](docs/P0-SelectedLines.md)、[SQLite 任务账本](docs/P0-TaskLedger.md)和[独立备份恢复](docs/P0-BackupRestore.md)已在临时仓事务中串联。核心可生成并校验单文件备份、在独立目录重建仓库、按回执核对中断任务。只有测试程序提供写入适配器，正常桌面和私有管道保持只读。

## 文档与组件

- `protocol/`：有类型、版本化的 IPC；禁止任意命令接口。
- `core/`：仓库探测、Git 查询、输入输出预算、取消、结构化结果。
- `desktop/`：Qt 界面、分页模型与绘制、会话状态。
- `docs/design/`：原始交付包的共用规范、页面清单、设计参数、验收表和当前三屏 SPEC 摘录。完整高保真 PNG/SVG 和其他逐屏文档保留于原 GitDock-Handoff.zip，未重复提交。
- `tests/`：可丢弃仓库验证。任何测试不得指向业务仓库。

**GD-032：提交注释（只读）** 在历史详情选择完整提交，点击“查看提交注释（只读）”。只观察此刻的默认本地 `refs/notes/commits`，不读取其他 notes 引用、外部配置或工作树文件。支持常规文件引用（loose / packed）及平铺、两位目录分片的注释树。单条 UTF-8 注释上限 64 KiB；敏感注释整体隐藏且不可复制。歧义、超限、符号引用和不支持的存储不会作为“无注释”处理。没有新增、覆盖、推送或写引用动作。

**GD-046：对象替换诊断（只读）** “对象替换映射”直接观察当前 loose/packed 的 `refs/replace/<完整 OID>`，展示原始和目标的实际对象类型、缺失和类型不匹配；不会应用或创建替换。最多检查 2048 个映射，按原始 ID 排序，仅显示前 100 个。遇到符号引用、外部配置、借用对象库或未支持的引用布局时拒绝返回。

## 冲刺断点恢复

[冲刺恢复与交付说明](docs/SPRINT-RECOVERY.md)（真实功能切片、测试证据、未完成边界）。
