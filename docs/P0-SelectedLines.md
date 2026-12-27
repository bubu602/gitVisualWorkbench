# P0-02 选行暂存／撤销暂存的纯计算门禁

对应 SPEC GD-022/025/219 和架构 P0-02。**本阶段只生成内容计划，不改写用户仓库，不新增 IPC 写请求，不启用界面暂存按钮。** 所有测试写操作在独立临时 fixture 上执行；不能以本阶段通过替代任务去重、锁、恢复及事务验收。

## 只接受可核验的原始输入

- 暂存方向：索引 → 工作树；取消暂存方向：索引 → HEAD（未出生时为缺失对象）。两者使用各自快照和选行，不反转 UI 的选行 ID。缺失与存在的空文件是不同状态。
- 原始路径字节、仓库、代次、方向和快照标识绑定；不以显示路径、折行、忽略空白或敏感信息遮盖后的文本作为输入。选区 ID = (hunk, 原始增/删方向, 该方向行序号)。再次比较真实两层完整字节、模式及绑定；任一变化明确报 stale，不升级为全文件写入。
- 接受从固定名 old/new 原始字节快照生成的 Git 零上下文文本差异；不从差异头提取执行路径。验证每个区间、每条加删字节、所有未变区间及尾部，拒绝非法位置、重叠、未知操作、无效 ID、重复 ID。
- 只支持相同常规文件模式（100644/100755）和有文本内容的创建/删除。缺失变为空文件、仅模式变化、二进制、符号链接、子模块等不是选行操作；后续应给独立整文件确认，不自动扩大范围。真实 Git 属性标记二进制、过滤器、编码或行尾转换等状态必须在采集阶段保守拒绝，当前纯计算层不声称识别所有工作区语义。
- 以原始字节处理 CRLF、非 UTF-8 文本及末尾无换行。只应用选中删除和新增，其余原样保留；如果保留／选择无末尾换行的行会与下一行粘连，拒绝而非插入换行。所有删除都被选择且目标缺失才产生缺失结果，不混淆空文件。
- 单层 4 MiB、差异 512 KiB、单行 64 KiB、单层 10 万行、选行编辑 2 万条，结果亦不超过 4 MiB。NUL、超限、不支持均停止，原数据无变化。此限制不是所有文件的总内存上限。后续采集、调度与取消亦需统一预算。

## 可执行证据

- 本地实际 Git 2.56.1 临时仓库实验：未出生文件 7 行只暂存 5 行、CRLF、末尾无 LF、删除行四组，均以 Git 自身生成补丁，在独立样例的 index 上先 `git apply --cached --check` 再 apply，核对输出字节和工作区不变。是可行性证据，不是 Rust/桌面实现完成证据。
- 新增 Rust 纯计算 `core/src/selection.rs`，集成测试在独立 TempDir 内为 SHA-1/SHA-256 创建真实仓库；核验上述场景、整文件删除、部分删除、取消暂存时工作区另有改动、中文空格路径、Unix 换行/Tab 路径。无写接口，只对 fixture 用 Git 自身生成补丁并核验应用结果。另测试过期绑定和字节、错误选区、二进制、预算、模式及损坏差异。
- 当前执行环境无 Rust/Qt 工具链，Rust 测试及三平台验收由下一次 CI 执行。不得预填通过结果。

## 尚未接入

1. 安全工作区采集：HEAD/索引/工作树三层真实快照、原始路径和 Git 真实属性，排除冲突、过滤器/编码、CRLF 转换、符号链接/子模块、特殊对象库、非普通文件、超预算、权限或 TOCTOU 不确定性。
2. 在私有快照中使用受限 Git 子进程，生成固定名对比并验证退出码和预算；向桌面仅暴露绑定快照的只读选区和降级原因。
3. 事务需 P0-03/04：持久任务 ID、索引锁协调、在锁内重检现场、不会改工作区、确认写后现场、失败/结果未知不自动重放、独立恢复备份。全部门禁及人工验收前禁止真实仓库写入口。

[CI #23](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51872048036)：Windows、macOS、Linux 核心测试全部成功；本模块三组测试通过（真实临时 SHA-1/SHA-256 Git 索引验证、过期/错误选区及 EOF 拼接拒绝、二进制/预算/模式/损坏差异拒绝）。这不是交互选区或真实用户仓库写事务验收；写入口仍禁止。

## 工作区第一阶段：实际 HEAD → 索引只读摘要（待后续 CI）

新增受限 IPC `StagedQuery/StagedList`，桌面“工作区”显示真正的暂存变更路径、状态和模式，支持显式刷新；裸库禁用。明确提示未暂存/未跟踪层尚未读取，不能据此表示工作区干净，更不开放选行、暂存、取消暂存或提交。切换上下文时清空旧结果，仍使用已有请求代次与取消机制。没有执行用户传入的路径或命令。

- 采用 `git diff --cached --raw -z --no-abbrev --no-renames --no-ext-diff --no-textconv --ita-invisible-in-index --ignore-submodules=dirty`，以已打开的完整 HEAD OID（未出生时空树）为基准。仅比较索引，不调用 `git status` 或工作区 diff；避免因读取工作区触发 clean filter。未出生、SHA-1/SHA-256、添加/修改/删除/类型/未合并摘要、原始路径字节，显示文本单独转义。未暂存、意图新增、重命名检测与完整冲突阶段仍不在本视图。
- 查询前后核验工作树路径、真实 HEAD 分支/提交及 index.lock，源索引完整字节摘要必须一致。锁存在明确 busy，不删除锁；HEAD/差异不一致提示刷新。返回快照摘要仅为观察身份，不是锁内一致性保证或写入证书，无法排除外部 ABA 变化。
- 单次 Git stdout 512 KiB、1000 项路径、每路径 4096 字节、既有 1 MiB IPC cap 与子进程资源/取消约束。超预算时整体拒绝，不能把部分清单误显示为完整暂存区。真实大型文件数、多个工作树状态、过滤器/属性及锁内完整字节核对待验证。
- 本地 Git 2.56.1 fixture 小样：未出生实际 staged raw、intent-to-add 不列入、配置 clean filter 未执行、提交后空暂存、取消暂存目标为 staged 删除，均通过。新 Rust IPC 测试包含两种对象格式、外部 index.lock、过期 HEAD、过滤器哨兵、1001 路径预算及源仓库全文件快照；安装烟测新增实际读取一个暂存修改、工作区另有 dirty 和 untracked。Rust/Qt/安装验收待 CI，不提前标注通过。

### 私有 Git 目录隔离索引解析（新增安全修订，待 CI）

Git 2.56.1 实际 fixture 复现：即使禁用 optional locks，直接 `git diff --cached` 会刷新 split-index 的源 `sharedindex.*` mtime；`core.splitIndex=false`、`splitIndex.sharedIndexExpire=never` 以及仅指定私有 `GIT_INDEX_FILE` 都不能可靠避免访问源共享索引。该行为不符合只读目标。

因此现在通过目录能力和 nofollow 常规文件句柄复制源索引（至多 32 MiB、32 KiB 块），校验身份、长度、mtime、关闭前完整 SHA-256，然后仅在新建、权限隔离的私有 bare Git 目录解释索引，源对象目录作为只读 alternate。以已观察完整 HEAD OID 为基准，差异进程不读取源工作区配置、过滤器或源共享索引。私有 Git 目录不复制 sharedindex 文件，拆分索引若需要它则明确拒绝，不回退原库。索引不存在单独表示，不将损坏文件误当空索引。结束前重新采集源索引完整摘要及 HEAD/锁，差异拒绝。源对象库可信、外部并发与 ABA 风险仍未完全排除；不是写许可。索引复制仅在用户临时目录、源工作树/元数据外创建，复用已验证的私有 ACL 与 BUSY 租约，正常退出清理；异常崩溃可能保留私有快照，不按名字自动删除。32 MiB/请求不是所有缓存累计磁盘上限，待补安全留存策略；索引文件读取在阻塞线程中执行、块间检查取消；单个 OS 文件读阻塞不能保证及时中断，网络文件系统与大型索引延迟亦待验收。

本地可复现脚本 `python tests/verify_staged_isolation.py` 已通过：真实 Git 测试已证明私有 bare 目录配合对象 alternate 在 SHA-1/SHA-256 的未出生、已出生索引上给出相同 raw 差异；拆分索引明确失败且源 sharedindex mtime 不变。新增 Rust IPC fixture 对 SHA-1/SHA-256 的拆分索引真实操作及源 mtime/文件树不变执行回归，另测不跟随链接、读取预算、缺失、复制与取消；编译及平台验证仍待 CI。

### 历史提交差异与分页视图（新增，待 Rust/Qt 验收）

真实 Git 2.56.1 临时 SHA-1/SHA-256 仓库进一步证实，直接运行 `git diff-tree --raw` / `--numstat` 也会刷新源 split-index 共享文件 mtime；即使显式指定 `--attr-source=<commit>` 仍存在该行为。历史提交差异因此与暂存摘要共用应用创建、权限隔离的私有 bare 对象视图，不复制源索引或工作树，不将源配置交给差异子进程。源对象作为只读 alternate；比较端使用已验证的完整提交对象 ID。差异属性明确绑定右侧目标提交，禁用系统/用户属性文件，仍不运行 textconv 或外部 diff。正反方向允许随目标提交属性产生不同二进制分类；浅克隆边界无法确定父提交时停止，不伪装为根提交。未证明所有 Git 版本、特殊对象存储或 TOCTOU 安全；不回退源库执行差异。

新增 `tests/verify_object_preview.py` 可重复执行的独立 fixture：基于实际 Git raw NUL 路径记录及完整对象 ID，读取前取得 blob 类型/尺寸、验证内容的 Git 对象哈希；区分缺失与空对象，拒绝符号链接/子模块/冲突类型，超大对象不读取，遇 NUL、超长行或超预算补丁只返回明确降级类别。通过固定私有 old/new 字节文件生成零上下文 diff，不将展示路径拼为命令参数。证明源工作区直接 diff 可能触发 clean filter，但隔离对象查询不触发。实际 SHA-1、SHA-256 两组通过（本地 Git 2.56.1）；源文件字节和 mtime 对比不变。该脚本是 CLI 合约与样例证据，尚非生产流式读取器、真实属性/过滤器授权或任何写事务验收。

`core/src/selection.rs` 在已验证的纯选行解析层增加每页最多 200 个改动行、稳定 hunk/side/ordinal 锚点、原始行号及 LF/CRLF/无末尾换行标识。等长且忽略 ASCII 空白等价的块仅标记供展示过滤；底层选择、顺序、原始字节保持不变。单行预览最多 240 Unicode 字符，Tab/控制字符显式转义，非 UTF-8 降级，疑似敏感行先遮盖再截断；私钥头存在时保守遮盖两侧。Debug 输出不包含源字节、原始路径或预览文本。遮盖仅启发式（有误报/漏报），不是完整秘密扫描器。新增真实 Git 生成补丁的 Rust 单元/集成验收；尚未接入实际桌面差异页、选行 IPC 或生产写入，等待 CI。

## GD-025 独立只读历史文件预览（下一增量）

- `FilePreviewQuery` 必须绑定工作树、完整目标与比较基准提交、实际 raw 比较记录的原始路径字节；核心不接受客户端指定的 blob ID、命令或路径参数。分页 token 绑定版本、路径、对象 ID 与模式；非首批必须回传匹配 token。
- 私有 bare 目录使用源对象的只读 alternate；`check-attr --source=<目标> -z --stdin diff` 检查提交属性。二进制属性、命名 diff 驱动、子模块、符号链接、模式变化、空文件存在性变化及超预算对象均保守降级元数据。禁止外部 diff/textconv/网络；不读取工作区属性或源索引。
- 明确检查 blob 类型/大小（每个 4 MiB）后，以声明长度为流式 stdout 硬上限捕获，使用同对象格式的 `hash-object --stdin` 校验；比较完整 blob ID，只有不存在的一边才在私有对象库生成空 blob。无需落盘复制源文件或补丁。验证完整对象差异头，再传给现有字节级解析器；补丁 512 KiB、单行 64 KiB、最多 100,000 源行/20,000 编辑行、每批 200 条展示。仅输出展示行，ReadOnly intent 明确拒绝生成写计划。
- Qt 新增文件列表与虚拟差异表；统一/并排视图、隐藏纯空白 hunk 共用稳定 `(hunk, side, ordinal)`，并排按 hunk 内序号配对，批次追加后尽量恢复当前行与滚动锚点。回退、切换工作树或选择新文件阻止旧响应覆盖。无原始输出、完整未变上下文和写操作；空白过滤不是 Git 完整的忽略空白比较。遮盖启发式不保证识别全部秘密。
- 上一版核心采用无状态分页：每一批重新在有界私有对象上下文计算差异；避免长寿命原始内容缓存但增加 Git 子进程次数。下一步需按测量优化呈现结果缓存/去重，不能声称大型单文件已达延迟目标。独立 CLI 探针已通过 SHA-1/SHA-256（对象差异头、提交属性、空 blob、源字节/mtime 不变）；Rust IPC、Qt 锚点、实际安装包差异烟测新增，等待三平台 CI。

### 工作树原始文件观察器（安全基础，不接入用户 IPC）

- 新增 `core/src/worktree_capture.rs`。仅供后续可信核心从真实索引记录选中路径之后调用；不接受界面任意路径读取，不执行 Git、clean filter、编码转换或写入。调用前仍必须验证当前 HEAD、索引、路径成员身份及真实属性/配置。禁止把此观察器用于生产写规划授权。
- 绑定规范化工作树及 Git/Common metadata 根目录的文件身份；逐段目录能力 + `open_dir_nofollow`，需要原始名称确实存在于目录项（拒绝短名/大小写/归一化别名），拒绝 Git 元数据身份、符号链接、Windows reparse point、跨设备路径、硬链接、FIFO/其他特殊文件。Linux 使用 `statx` mount ID 拒绝同设备 bind mount，缺失 mount ID 不回退。非 Linux 仅使用该平台可用的设备/链接/重解析点检查；尚需额外挂载和网络文件系统风险评估。
- 每份最多 4 MiB、32 KiB 读取块、路径最多 64 层及 50,000 个目录项扫描预算（每次观察）；缺失与零字节常规文件区分。两次从根能力重读，比较完整字节、SHA-256、实际模式（Unix）及目录/文件身份和原始路径；与旧观察不符为 stale。Windows 不猜测 Git 可执行位。检查取消，但阻塞 I/O 延迟仍需外层受监督采集；读取可能更新 OS atime，不能排除外部 ABA。观察不等于事务锁或备份证明。
- 单元测试使用专用临时目录：中文空格路径、CRLF/非 UTF-8 文件内容、缺失与空文件、相同长度且恢复 mtime 的修改、范围/预算、取消、硬链接、特殊文件、Unix 链接/FIFO、Linux 原始非 UTF-8 文件名、Windows 路径别名、父目录与根替换。Linux 本地独立临时 fixture 的 `O_NOFOLLOW` 与 `statx` mount ID 探针通过；Rust 单元测试须在下一轮三平台 CI 验证。

### 属性采集先行实验（Git fixture）

`tests/verify_worktree_attributes.py` 在 SHA-1/SHA-256 临时源库与独立私有工作树验证：只复制有界 fixture 的 index 和相关 `.gitattributes`、`info/attributes`，对象目录只读 alternate；`git check-attr -z --stdin` 分别验证目标提交、索引、当前文件层属性，缺失工作区属性时索引回退，info 属性优先。路径含空格/方括号，已配置恶意 clean filter 哨兵未执行；无源文件内容复制、源文件字节/mtime 不变。`filter/text/eol/working-tree-encoding/ident/crlf` 非默认及 diff 二进制/驱动均保守降级；即使属性通过，`core.autocrlf` 等真实有效配置仍需单独核验。此实验不采集生产配置或给出写授权；需接入上面的能力采集、预算与 index/HEAD 复核后，才能开放工作区内容差异。

### 会话内有界展示缓存（后续增量）

- 首批仅一次在私有 Git 目录捕获并核验原始对象、解析补丁；消费 ReadOnly 快照生成展示行后丢弃原始 blob 和补丁，单会话只保留一个呈现快照。最多 20,000 条编辑，序列化行总量另限 2 MiB（不等于 Rust 分配器 RSS），每个 IPC 响应仍最多 200 条。敏感遮盖为保守启发式，不保证未知秘密，缓存不落盘、不用于写规划。
- token 绑定完整提交比较、原始路径、对象/模式，并加入私有目录随机 nonce；重新读取同文件也产生新 token，切换详情/暂存查询/索引/仓库时失效。后续批次验证上下文、规范化工作树/Git/Common 目录的 OS 身份与 token，再从有界展示快照切片，不再次读取源 blob 或生成 Git 补丁。缺失/过期 token 明确拒绝，不偷偷重新计算或混页。取消的新首批不发布缓存。
- Rust IPC fixture 增加缓存命中、重新读取 token 变化、切换详情失效及稳定分页；安装烟测第二批要求真正命中缓存。仍需三平台编译及实际延迟测量，不能先宣称性能改善幅度。

### 工作区原始字节比较候选策略（新增，未接入 IPC）

- 独立 fixture `tests/verify_worktree_raw_policy.py`（本地 Git 2.56.1，SHA-1/SHA-256 通过）用新建的受控仓库验证：属性全默认且显式 `core.autocrlf=false` 时，样例的 CRLF、LF、单 CR、UTF-8 和含 NUL 字节内容在 raw 与 built-in per-path 计算时一致；`autocrlf=true/input` 即使属性缺省也可能改写 CRLF；`text/eol`、`ident`、`working-tree-encoding` 即使 autocrlf=false 仍可改写内容。仅在受控 fixture 执行不写对象的 `hash-object --path`，未配置或运行外部 filter；文件哈希和 mtime 对比不变。生产不得把源配置交给 hash-object 执行转换。
- 新增纯解析模块 `worktree_policy.rs`：限长、限记录数，精确 NUL 格式和原始路径，七项属性完整且无重复，diff 仅允许 set/unspecified，其余要求 unspecified。config 仅允许单一显式 autocrlf=false，拒绝缺失、重复、include/conditional include、filter、替代 attributes、worktree config、core.eol/safecrlf/worktree 等，不接受不明确语义。未知或非默认转换不尝试执行，必须降级。该模块仅判断候选子集，不证明有效源配置；尚需安全采集及前后复核、工作区归属、索引成员身份、模式、权限和用户/系统属性隔离策略。不得用作 Git 写授权，也不以此代替真实工作树变化判定。独立 Python 测试本机通过，Rust 编译与三平台测试待下一 CI；当前 #32 不含此新增模块。

### CI #32 证据

[CI #32](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51915072685) 的三平台实际 Rust 日志均通过 `worktree_capture::tests::{exact_bytes_missing_and_stale_recheck,rejects_protected_links_types_and_budget,replaced_parent_and_root_are_not_same_observation}` 与 `commit_file_preview_is_paged_bound_read_only_and_attribute_safe`。独立属性隔离 SHA-1/SHA-256 fixture 在三系统均成功；18 轮真实安装应用全通过缓存命中、仓库快照和卸载核验。工作区采集对已有安全限制仍只做内部观察，未接入 IPC；新的原始比较候选策略不在本次 CI，不能以这些结果推断完整工作区差异或生产写入通过。缓存延迟见 [P0-Acceptance](P0-Acceptance.md)。

### HEAD→索引文件差异 IPC（下一增量，尚未接入常规界面）

- 新增独立的 `StagedPreviewQuery/StagedPreview`，必须提交当前暂存摘要完整 token 和其中原始路径；不接受对象 ID、命令参数或任意工作区路径。page.base_oid=HEAD（未出生为空），page.oid 为空表示索引目标而非虚构提交。查询前在新建私有 bare 目录解释不超过 32 MiB 的源索引副本；路径和完整 blob ID 只来自该私有视图，源库对象只读 alternate。每页重新采集源 HEAD、索引、锁和工作树/Git/Common OS 目录身份，读取对象后再次复核，不复用历史展示缓存、不读取未暂存工作区数据、不执行 clean filter/textconv；切换该查询失效历史预览缓存。已有锁拒绝，不删除；拆分索引不回退。源 info/attributes 存在或 info 目录为链接/重解析点则保守拒绝。仅按目标索引中已暂存 .gitattributes 的 diff 属性判断二进制/自定义驱动降级，未知配置与系统/用户属性不称为已完整支持。
- 共享既有对象差异渲染：4 MiB 单对象、512 KiB stdout、20,000 编辑行、2 MiB 展示编码预算和 200 行/页不放宽；不保留原始 blob、补丁或 staged presentation cache。索引摘要 + 原始路径生成独立预览 token，改变源索引或路径拒绝继续。它是无状态只读观察，不是锁/写许可；不能排除外部 ABA、源对象库异常、阻塞 IO 等风险，不保证真实工作区变化已识别。只读历史缓存原规则保持。
- 新增真实 Rust IPC fixture（SHA-1/SHA-256、精确分页、不同 live 内容/属性、路径/摘要/预览 token 拒绝、未出生 HEAD、删除/新增、空文件/二进制/命名驱动降级、锁和 info 属性拒绝、索引变化拒绝）；安装烟测要求真实桌面模型载入两页，必须看到 HEAD 的 two 和 staged layer 而非 dirty worktree，明确检查非缓存。正常工作区的文件预览按钮/导航尚未接入，待此增量 CI 验证后单独实现。
- 独立 `tests/verify_staged_preview.py` 本地 SHA-1/SHA-256 均通过，验证私有 bare --cached 属性、完整对象 ID 差异头、添加/删除、源快照字节/mtime 不变、索引摘要变化和过滤器哨兵未触发；未执行本机 Rust/Qt 编译。本次 #33 并不含这些修改，待下一 CI。

### CI #33 证据

[CI #33](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51916600009) 三平台均通过 `worktree_policy` 两项单元测试和 SHA-1/SHA-256 原始比较策略独立 fixture（默认 raw 子集、autocrlf、text/eol、ident、encoding、重复/包含/config 拒绝；观察期间源字节及 mtime 不变）。此结果不代表真实有效配置已安全采集，也不授权生产写入。#33 不含上文 HEAD→索引文件预览 IPC 和新增安装烟测，须等待下一轮独立结果。

### CI #34 测试夹具修正

[CI #34](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51918981623) Ubuntu 和 macOS 实际 Rust 日志均显示 staged preview fixture 最后在 `protocol.rs:708` 的 filter-ran 哨兵断言失败；前面的完整源快照和哨兵断言通过，最终 `assert_unchanged(&modified, dir)` 也通过，说明该哨兵已存在于最后一次快照前。此时 fixture 自己在恶意 live filter 配置下执行了 `git update-index --force-remove`，引入了不能归因于 core 查询的 Git 副作用。使用与 CI 相同版本的本地 Git 2.56.1、相同 fixture 配置和命令，独立重现实验中 SHA-1 与 SHA-256 都在该命令前无哨兵、命令后有哨兵，确认是 fixture 自身触发。修正为先在无 filter 时准备原始及删除后的两套真实 Git index 字节，恢复原始 index 后才安装恶意配置；变化场景仅在临时 fixture 中替换预制 index，且替换前后哨兵均必须不存在。原有 lock/属性拒绝、stale token、删除预览、最后的快照和哨兵断言全部保留。独立探针采用相同约束，本地 Git 2.56.1 SHA-1/SHA-256 已通过；待三平台 Rust、Qt 与安装验收确认，不能据此将 #34 标绿。

### 常规工作区的只读暂存文件预览（待独立 CI）

- 工作区选中/双击真实暂存表项进入 GD-025 只读差异页，原始 path_key 在 QByteArray UserRole 保留，HEAD 与索引目标方向明确，仍只允许独立 StagedPreviewQuery 与摘要 token；通过摘要的路径、模式、对象 ID 和返回 token 核验，继续使用有界虚拟模型和显示过滤，不读未暂存字节、不授权写入。
- 正常返回工作区清除预览，切换导航取消旧查询；过期或 Busy 响应清除暂存摘要、已展示行和分页 token，禁止继续/重试，要求显式刷新。历史预览仍与该模式分离。
- 安装验收继承前两页 IPC 检验，并利用已明确授权的临时 fixture 的同一核心会话，通过常规按钮进入真实响应处理/模型验证、点击返回，然后仅在测试状态构造 stale token 验证核心拒绝和 UI 清除/刷新控件。验收专用 friend 编译标志对 UI 库、MOC 与应用一致，正常构建不包含该入口。对每个安装报告新增两个必需时序字段；不放宽既有安全、完整性或性能门槛。Python 验收诊断与语法检查本机通过；Rust/Qt 编译及三系统安装尚待验证。

### CI #35 验证证据（HEAD→索引 IPC）

[CI #35](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51919964670) attempt 1（`7a9e30fa`）全量 12/12 成功。三平台实际 Rust 日志均明确通过 `staged_file_preview_requires_exact_index_snapshot_and_never_reads_live_bytes`，包含 SHA-1/SHA-256、恶意 live filter 哨兵、源快照、锁/属性拒绝、预制临时索引变化和过期 token；未出生 HEAD 测试及 Python 双格式独立 probe 亦通过。9 项安装的 18 轮报告均真实执行到 staged_preview_second，原仓库快照不变，安装/卸载通过；不是尚未接入的未暂存工作区比较或生产写操作证明。普通导航候选在此之后，独立 CI 仍待验证。性能见 [验收报告](P0-Acceptance.md)。


### CI #36 验证证据（正常工作区导航）

[CI #36](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51926682081) attempt 2（`02e6a014`）12/12 成功：三平台实际核心及 Qt 模型测试、9 个独立安装共 18 轮通过普通工作区真实暂存预览入口和 stale 响应清除/显式刷新门禁；源快照不变且安装卸载成功。仅补跑 attempt 1 中取消且无步骤、日志或验收报告的 macOS 20k，保留其他同提交的成功证据。参见 [P0-Acceptance](P0-Acceptance.md)。不等同未暂存层或写入/恢复门禁已实现。

### 私有索引的精确成员候选（下一增量，尚未接入）

- 先在独立临时 SHA-1/SHA-256 fixture 观察实际 Git `ls-files --stage --debug --sparse -z`：intent-to-add 和真实暂存空文件拥有相同空 blob ID，不能仅凭 mode、OID 或 stage 0 推断成员可用；assume-unchanged、skip-worktree 同样须排除。只查询复制到私有 bare 目录的索引，源对象只读 alternate；使用 literal pathspec，检查完整原始路径；真实冲突有多条记录。恶意 live filter 哨兵未执行，源文件字节及 mtime 不变。独立 `tests/verify_worktree_member.py` 本机双格式通过并进入三平台 CI。
- 新增纯解析 `core/src/worktree_member.rs`，仅接受已成功取得、完整且有界的单条精确路径记录：40/64 位小写十六进制非零 OID、常规 100644/100755、stage 0、五行已知 debug 结构、flags 精确为 0。拒绝 ITA、skip-worktree、assume-unchanged、任何未知 flags、冲突、多记录、缺失、特殊模式、路径不符及格式变化。不从空 blob 或缓存 stat 推断当前文件。debug 格式不是稳定 Git 协议，未知版本/格式必须降级而非猜测。单次原始路径 4096 B、响应 16 KiB；单元测试覆盖原始 Tab/LF/非 UTF-8 名、两种 OID 长度、截断、重复、非零 flags 与错误模式。
- 这只是内部纯解析门禁：调用方仍必须先完成私有索引归属/状态、锁及 HEAD 前后复核，受监督的有界子进程取得精确成功输出；确保稀疏/拆分索引、权限/配置/属性、对象存在性/类型和工作树模式安全，且将路径来源绑定真实清单。缺失不等于工作区删除，成功不等于工作区字节安全或写授权。没有加入任何 IPC、读取实际工作区文件或生产写入；本机未安装 Rust/Qt 工具链，等待下一轮完整 CI。


### CI #37 验证证据（私有索引精确成员解析）

[CI #37](https://github.com/bubu602/gitVisualWorkbench/actions/runs/51943909352)（`30632bb4`、attempt 1）12/12 成功，三平台实际 Rust 日志两项成员解析测试与 SHA-1/SHA-256 独立 Git 探针均明确通过；9 组安装 18 轮继续通过正常暂存工作区导航、过期清除、快照不变及卸载。完整实测见 [P0-Acceptance](P0-Acceptance.md)。这仍不是完整工作树策略或生产写入验收。

### 将精确成员门禁连接到私有暂存快照（待 CI）

- 新增内部 `Git::observe_staged_member`，只接受同一次 `StagedCapture` 的真实普通新增/修改行、32 MiB 有界私有索引副本及完整原始 key；初始跨平台 argv 子集仅无损 UTF-8、无空/点/点点/.git 成分及反斜杠、冒号。不是通用已跟踪文件清单；缺失行、未改变文件、特殊类型或非 UTF-8 路径拒绝，不把缺失当删除。命令用固定 argv 和 literal pathspec，私有目录运行，不将源索引交给 Git；16 KiB stdout、15 秒受监督取消及错误/警告拒绝。成员 mode/OID 与真实行必须精确匹配，再复用既有对象类型、4 MiB 长度及 SHA-1/SHA-256 对象哈希验证。前后复核 index digest、HEAD、目录身份和锁；只返回短期内部对象字节，不读 live worktree、不缓存/序列化，不开放 IPC 或写入。
- 新增 Rust 测试使用独立临时 SHA-1/SHA-256 未出生仓库：带前导短横和 literal 特殊字符的中文路径、真实空文件、ITA/assume-unchanged/skip-worktree、恶意 live filter、不同的有效 OID 替换、锁保留、预制 index 改变后 stale、完整文件字节/mtime 不变。仍缺工作树捕获与实际有效配置/属性连接、一般已跟踪文件清单、对象与工作树联合复核、授权和事务恢复。本地没有 Rust/Qt 工具链，编译与新 Rust 测试待 CI。
- 独立 `verify_worktree_member.py` 延伸：实际私有 diff 行 OID/mode 与精确成员匹配、取 blob 验证类型及无过滤哈希、真实空字节和不同 live 字节不混淆；Git 2.56.1 本地 SHA-1/SHA-256 均通过，源快照字节/mtime 不变及 filter 哨兵未执行。保留原有冲突、flags 和 ITA 测试。下一步须先实现受限的实际配置/属性采集与全路径安全验证，再组合原始工作区比较，始终禁写。


### 固定本地配置文件的保守观察（下一增量候选，未接入 IPC）

- 在既有不跟随链接的 capability reader 内增加 `LocalConfigObservation`，仅开放已解析且相同的 Git/Common metadata root 内固定 `config` 文件；独立 64 KiB 源字节预算，固定名称、单链接普通文件、根/文件身份、同设备与 Linux mount、两次完整字节观察及显式复核沿用现有读取门禁。拒绝不存在/空配置、链接、特殊或超预算文件、不同 Git/Common root、`config.worktree`、`commondir`，已有 `config.lock` 只返回 Busy、不删除。观察原始内容只在内存中，不能输出到日志、IPC 或当作有效配置/写许可。仍可能存在 ABA、atime 及阻塞 IO 等既有边界。
- 新增 Rust 临时目录回归：固定路径、实际字节、mtime 保持、同 mtime 更改导致 stale、lock 及可选配置文件拒绝且不删除、64 KiB 限制、硬链接/Unix symlink 拒绝、取消。原 4 MiB 工作树文件限制及已有测试不变。
- Git 2.56.1 本地独立 SHA-1/SHA-256 probe `verify_local_config.py` 验证下一阶段可用 `git config --file - --no-includes --null --list` 从内存 stdin 解析固定观察字节：不复制敏感配置到磁盘，不传源路径，不加载 include 目标；保留 include 指令、重复值、无值记录，拒绝 malformed，源文件字节/mtime 不变，源修改使观察仍为旧数据。此 probe 不证明 Rust/Qt 实现或有效全局/系统配置；Rust 采集候选与三平台测试待 CI。尚未连接实际属性采集、工作树 IPC 或任何写入。

### 本地配置 stdin 策略门禁（后继草稿，需先验证采集基线）

- 内部 `Git::check_observed_local_config` 只接收已固定的 `LocalConfigObservation` 及应用私有 cache，在既有受监督的 Git 子进程上用固定 `config --file - --no-includes --null --list` 命令解析内存字节，拒绝警告/非成功、超时/资源异常；独立 64 KiB 输入和输出门禁，不传 source 路径、不加载 include 目标或源有效配置、不将内容写入私有文件、报告或 IPC。通过纯 `check_config` 才返回不可序列化、短期内部观察，前后在 blocking worker 完整复核文件/根身份、锁及字节，取消不降级。它不证明整体有效配置、属性、index 与工作树一致性；未接入任何生产 IPC 或写操作。
- 本机 Git 2.56.1 独立实测发现原始 `autocrlf = false\0true` 输入成功退出和 `autocrlf = false` 产生相同 `--null` 记录，因此在执行 Git 之前拒绝全部原始 NUL。另有长 subsection 名重复放大，SHA-1 1883 B -> 92633 B、SHA-256 1919 B -> 92664 B；仅限制源文件大小不足。新增独立双格式 Python probe 和 Rust 临时 fixture 测试（正常、含 NUL、include、重复/无值、filter、语法错误、输出超限、过期及取消），原源仓库快照和私有目录无变更。Python 本机两种对象格式通过；没有 Rust/Qt 工具链，未编译 Rust 或执行安装验收。等当前配置采集候选通过完整 CI 后，再按实际 head 验证/重建后继草稿，单独运行下一轮 CI，不能提前开放未暂存读取或生产写入。

### 私有索引属性候选与源属性缺失证明（开发草稿，待补测）

- `AttributeAbsence` 仅观察实际索引路径对应的根至父目录各层 `.gitattributes` 和固定 Git metadata `info/attributes`、`commondir` 的缺失状态。16 层路径上限、每次完整观察共享 50,000 目录项预算；复用既有 capability/no-follow、身份、同设备/挂载、取消、两次完整观察及复核。任何实际存在的 live 属性文件（包括空文件、链接/目录）均拒绝，绝不打开、读取或复制。特殊元数据布局不支持；缺失不是永久保证，变化/替换须重新采集。
- `Git::observe_worktree_candidate_attributes` 先在私有 cache 核验固定 local config 策略与真实暂存行/精确 index member、完整对象哈希和长度，之后才观察该真实路径的源属性。每个可能回退到私有 index 的属性文件须是精确普通 stage-0、flags=0 的成员，拒绝冲突/ITA/skip/assume/特殊模式；以已复用的类型/长度/hash 校验读 blob，所有属性源字节合计 64 KiB，拒绝 NUL。固定 `check-attr --cached -z --stdin` 查询七项准确属性，独立 64 KiB 输出、受监督限时及警告拒绝；私有 info/attributes 不允许存在。对私有 index 副本及源 index hash、HEAD、目录身份和 source config/属性观察前后复核。仅返回内存中的内部候选及其已核验 index blob，不读 live 目标文件，也不接入 IPC/写接口。
- 双格式独立 CLI 实测：live 属性缺失时普通 Git 回退 index，私有 `--cached` 结果相同；live 空文件会覆盖回退，本地 info/attributes 可覆盖私有属性，故必须保守拒绝二者；回退转换属性、非零 flags、64 KiB 对象超限及 filter 属性均安全降级，未执行 filter，源 fixture 全量文件 hash/mtime 不变。新增 Rust 临时样例回归覆盖缺失/路径替换/层数、真实字节/成员、私有 index 篡改、上述属性优先级和预算。Git 2.56.1 本机 Python SHA-1/SHA-256 probe 通过，三平台 Rust/Qt 与安装 CI 待补测。
- 此证据只证明隔离配置下的保守候选，仍不等价于实际用户环境的 global/system config 及属性（当前 Git wrapper 显式屏蔽它们）或事务锁/写权限。尚需联合 worktree 字节与文件模式复核、真实变更清单、完整有效策略与安全恢复门禁；生产未暂存读取及写操作继续关闭。

### Index → Worktree 单文件原始字节比较（开发草稿，尚未开放）

- `Git::observe_worktree_raw_comparison` 消耗前一层内部候选，仅当真实暂存行 path/OID/mode、capture token、源及私有索引、HEAD 与三个根身份仍匹配才继续。固定已批准路径的 capability reader 必须绑定同一 worktree 与 Git metadata ID；在 blocking worker 捕获实际文件（最多 4 MiB、普通单链接、no-follow、同设备/mount、双观测），前后复核该观察、config/属性缺失、源/私有 index 与 HEAD。禁止把 live 字节传给 Git，不落明文文件或新对象，不执行 filter、不生成可写选择计划、不接入 IPC。观察仍不具备原子事务/排除 ABA 的能力。
- 初始 profile：只接受有真实普通暂存成员的单文件；要求明确无重复的本地 `core.filemode=true/false`。Unix 仅接受普通实际模式与索引 executable 位一致，拒绝特殊权限及模式不明；Windows 只有显式 false 且索引 100644 才支持 **字节比较**，不合成 live Git mode、不可授权写。缺失（含缺失祖先）仅返回不支持/元数据分类，不当作删除或空 blob；空文件为独立实际普通文件。相同字节只说明 byte-equal，不宣称 Git 状态 clean；NUL 二进制、单行超过 64 KiB 或超过 100,000 行仅元数据。仅真正文本变化暂存内存短期原始 pair 以供后续纯差异开发，不输出 raw 内容或落盘。
- 双格式独立 probe 实测 CRLF、末尾无 LF、空/缺失、相同/不同、binary、长行与 mode 分类所需事实，完整 source/private 文件 hash/mtime 快照不变；private `hash-object --no-filters --stdin` 无 `-w`，仅 fixture 验证完整哈希，不代表生产需要对 live 数据执行 Git。新增 Rust 回归覆盖真实内部调用、字节与模式判断、过期/源快照不变；Python Git 2.56.1 SHA-1/SHA-256 通过，Rust/Qt/三平台安装仍待后续集中 CI。这不是全局/system 有效策略证明、真实未暂存工作区列表/预览 IPC、写权限或 P0 完整验收。

### Index → Worktree 内存差异与分页展示

- 候选对使用有界最长公共子序列逐行比较。先剥离共同前缀和后缀，再限制矩阵为 100 万单元，并对矩阵填充及回溯合计限制 32 MiB 的逐字节比较量。超预算返回资源限制，取消退出时丢弃中间结果。
- 每页最多 200 行，沿用原始侧别、行号、行尾、控制字符转义和敏感内容启发式遮盖。展示最多 20,000 行，行结构加文本容量合计限制 2 MiB。相同输入使用固定的平局规则，重复行也能得到稳定锚点。原始字节仅在比较和复核期间保留于内存。
- 返回展示行之前，重新核验暂存快照、私有索引、源索引、HEAD、根身份、实际文件、配置及属性。临时仓库测试验证了过期文件会使预览失败，且比较前后源文件哈希和 mtime 一致。当前使用内部入口，生产未暂存预览和写入门禁沿用原设计。
- 修复上一候选中 `Body::Regular` 模式遗漏 `digest` 和 `identity` 导致的 E0027 编译错误。2026-12-26 在 Linux x86_64、Rust 1.101.0、Git 2.56.1 上，`cargo test --offline --manifest-path core/Cargo.toml --all-targets` 通过 65 项。配置、属性和原始字节四个独立 Python 探针分别通过 SHA-1/SHA-256。Qt 编译、Windows/macOS 及三平台安装矩阵待集中补测。

### Index → Worktree 内部预览会话与失效模型（开发草稿）

- 初始分页必须从 offset 0 开始，并提供当前暂存摘要、原始 path_key、tree_id 和受信调用方的 generation。会话只保留不可序列化的短期比较 seal：源根、索引成员 OID、模式、实际文件内容摘要/文件与祖先身份、挂载身份、本地配置摘要/身份及属性缺失观察。源配置值、原始文件字节、私有 Git 目录、文件句柄与展示行均不保存在会话中。seal 不可作为写权限或事务证明，不能发送到 IPC 或日志。
- 每次翻页重新采集有界私有索引，先校验暂存摘要；重新取得精确成员、配置/属性、文件观察，逐项比较 seal，并重新生成有界内存展示及执行原有源/私有索引、HEAD、文件和策略最终复核。200 行/页及原 20,000 行、2 MiB、LCS 等预算不变。内部页仅返回行及 offset/next_offset/total_rows。初始保守 TTL 60 秒，从首次请求开始以单调时钟计时，分页不续期，末尾再次核验；时间限制并非阻塞文件 I/O 强制中止保证。
- 后续请求在首次 await 前消耗会话；只有整个分页成功且未过期才恢复。错误/取消/代际或路径不符、索引锁、源文件/配置/属性变更、非文本降级或超预算会使会话不可复用，要求重新从摘要读取。相同字节但替换文件身份、无害配置注释变化也会失效。没有排除外部 ABA 或完全同值、同身份的瞬间变化。真实 ambient global/system 配置及属性的有效策略尚未证明，此候选仍无生产 IPC、写操作、跨平台安装或性能验收。
- 新增实际 Git 双对象格式的临时 fixture 回归：正常分页及 CRLF/无末尾换行、末页、不可续期、内容改变/恢复后永久失效、相同字节替换、配置注释、live 属性文件出现、错误代际/路径/树/摘要/页参数、TTL、取消、索引锁保留及真实源索引变化；每个观测场景检查源文件完整字节与 mtime 不变。首次 Linux debug 测试暴露嵌套异步 Future 的栈溢出，改为在固定顺序的内部调用边界使用 Box::pin，未提高线程栈或放宽预算；针对性复测通过。
- 2026-12-27 本机 Linux x86_64、Rust 1.101.0、Git 2.56.1：完整 `cargo test --offline --manifest-path core/Cargo.toml --all-targets` 66 项通过（42 + 16 + 6 + 2，0 失败）；四个此前独立 Python 探针（local config、config policy、private attribute、raw worktree pair）SHA-1/SHA-256 共 8 例通过。Windows/macOS、Qt 与完整安装/性能验收仍待集中 CI，未改验收门禁，与 CI #38 的现有 11/12 结果严格区分。

### 用户级 Git 配置与属性来源的缺失检查

- 新增内部 POSIX 检查，接收调用方已批准的 HOME 和环境快照，对该目录内固定的 ~/.gitconfig、~/.config/git/config 与 ~/.config/git/attributes 做两遍无跟随链接的缺失观察。允许默认 XDG 路径（未设、空值或精确 HOME/.config）。自定义 XDG、重复环境条目、HOME 不匹配或任何 GIT_* 变量均保守拒绝。不会按环境值读取其他目录。保留目录身份、挂载和每个缺失位置，重新核验时要求传入新环境快照。任何配置或属性条目存在即停止，文件内容不打开。
- Git 2.56.1 的临时仓库实验覆盖 SHA-1 和 SHA-256。默认 XDG attributes 可在无用户配置文件时影响 Git。用户 config 的 include、XDG config、系统配置和命令作用域环境参数也能选择属性文件。实际试验中 git var GIT_CONFIG_GLOBAL 和 GIT_ATTR_GLOBAL 会解析 include，git var GIT_CONFIG_SYSTEM 会解析系统配置，三者遇到对应 fixture 内的损坏配置均报错。本检查因此不在用户环境中执行 git var。所有只读 CLI 探针前后 fixture 的文件内容摘要和 mtime 一致。
- 此内部检查覆盖 POSIX 默认用户级来源。Git 安装前缀对应的系统配置及系统属性来源、Windows 用户目录规则、受信环境采集和联合复核仍待实现。未接工作区预览调用链或生产 IPC，生产写门禁保持禁用。缺失双观测不提供事务锁或排除瞬时 ABA。
- 2026-12-27 Linux x86_64 / Rust 1.101.0 / Git 2.56.1 的完整 core 测试 67 项通过（43 + 16 + 6 + 2），新增独立 CLI 探针双对象格式通过。Qt、Windows/macOS、安装及性能矩阵仍待集中 CI。

### Git 安装级系统配置／属性来源的独立缺失证据

- Git 构建系统分别定义 ETC_GITCONFIG 与 ETC_GITATTRIBUTES，均可由打包者覆盖；system_path 对绝对路径直接使用，对相对路径基于静态或运行时前缀（后者可能回退）。因此不能仅凭 `git --version`、`--exec-path`、固定 /etc 或可执行文件 basename 推导真实安装的两个来源。依据：[Git 构建选项](https://github.com/git/git/blob/master/Makefile)、[路径解析实现](https://github.com/git/git/blob/master/exec-cmd.c)、[配置作用域](https://git-scm.com/docs/git-config)及[属性来源](https://git-scm.com/docs/gitattributes)。此前 Git 2.56.1 临时 fixture 也证明直接使用 `git var GIT_CONFIG_SYSTEM` 会解析实际系统配置；本候选不执行该命令。
- 新增 POSIX 内部 AttestedSystemLayout / SystemSourceAbsence。只有受信安装清单独立证明的精确可执行文件绝对路径、SHA-256 及Git 前缀展开后的两个字面查找路径（分别为批准目录能力和有界相对路径，不能将别名替换为链接目标）才能提供证据。可重定位构建也须绑定已验真的实际安装位置，不依据当前路径自动重算。未知安装、路径不符、重复来源、越界路径、目录链接及实际二进制摘要不一致拒绝。当前仅保留私有字段，无用户输入、环境变量或 IPC 构造入口，尚无已验真的生产安装清单注册器。
- 可执行文件采用 32 KiB 流式 SHA-256、64 MiB 独立输入上限，要求普通单链接文件、有效执行位、无特殊权限位、目录、设备及 Linux 挂载 ID 匹配，前后核验元数据和实际路径身份；不执行或保留二进制内容。系统配置和系统属性各自做缺失观测，任何存在（包括空文件、链接）停止，不打开内容；两轮共享各自的目录项预算并绑定目录、文件及缺失位置，重新核验还要求同一布局和可执行文件。文件或目录替换、内容／权限变化、超限、取消保守失败。此层沿用之前的双观测能力与 ABA 边界，不推断 Git 启动环境、动态加载依赖或真实有效配置，不接生产 IPC 或写操作。
- Rust 回归只用临时 fixture 和不可执行调用的测试字节，覆盖两个分离目录、未知／搬迁安装、清单及路径变化、空配置、空属性、dangling link、目录及二进制替换、同长度内容修改、硬链接、权限、超限、取消及原始字节／mtime 不变。此测试验证采集与身份绑定，尚未证明任何现实 Git 发行包的路径映射。后继增量须建立可信安装清单来源及实际启动环境／用户来源联合门禁；Windows 尚未覆盖。
- 2026-12-27 本机 Linux x86_64 / Rust 1.101.0 / Git 2.56.1：完整 `cargo test --offline --manifest-path core/Cargo.toml --all-targets` 68 项通过（44 + 16 + 6 + 2），此前五个独立 Python 探针 SHA-1/SHA-256 共 10 例再验通过。真实生产安装清单、运行时环境与联合核验、Windows/macOS/Qt、完整安装和性能矩阵仍待后续；没有变更任何验收门禁。

### 系统级与用户级来源的联合复核

- 内部 POSIX 观察要求已批准的 HOME 和与当前可执行路径匹配的受信安装清单。采集用户级来源、系统级来源和可执行文件身份后，再复核用户级来源。每次联合复核都在文件系统观察前后重新取得环境快照。只保留默认 XDG 的选择状态，无需持有环境内容。
- 初始支持范围拒绝任何 GIT_*、常见 POSIX 动态加载器覆盖和 GLIBC_TUNABLES，包括空值。HOME、XDG 选择、布局或两个作用域的证据一旦变化，复核即失败。环境检查与多轮文件观察仍可能漏过瞬时 ABA。实际发行包和可信加载依赖需要独立验证。
- 本轮 Linux x86_64 Rust 1.101.0、Git 2.56.1 完整 core 测试 69 项通过（45 + 16 + 6 + 2）。新增 fixture 覆盖两个作用域、环境在末次采样时变化、空值覆盖、取消以及字节和 mtime 不变。既有 Python 用户级 Git 探针 SHA-1、SHA-256 均通过。联合证据目前仅供内部开发，客户端 IPC 尚未接入。

### 未暂存预览内部入口绑定联合证据

- Unix 内部首屏入口使用当前 Git 可执行路径和进程环境，要求调用方提供已批准 HOME 和当前受信安装清单。读取私有索引及工作区候选前先采集联合缺失证据，生成展示页后再次复核，期间证据失效则丢弃结果。60 秒单调期限从首次请求开始，包含环境及系统文件观察的开销。
- 翻页先取走原有会话，并在读取前后重新核对相同安装清单、环境及系统和用户来源。任何错误、取消、超时或任务中途放弃都使会话不可复用。原索引摘要、文件身份、路径、代际和分页预算继续参与校验。会话仅保留内部观察证据及摘要。
- 完整 Linux core 69 项通过，其中 SHA-1 和 SHA-256 的实际临时仓库测试检查缺少受信清单时，内部入口即使收到有效的工作区候选也会拒绝。隔离预览及证据采集分别有正向 fixture 测试。真实安装清单尚未注册，携带真实清单的端到端预览、平台安装及性能待验证。本入口没有客户端 IPC 调用者。

### 私有索引中的普通跟踪文件候选

- 固定 `ls-files --stage --debug --sparse -z` 仅针对已验证的私有索引副本执行。输出上限 512 KiB、最多 4,096 条记录，超限、截断、未识别格式、重复阶段或混合阶段会使整个观察失败。源索引、私有索引和仓库身份均在调用前后复核。
- 清单保留当前快照标识及普通 stage 0、flags 为 0 的候选路径、对象 ID 和模式。只在工作区改动的已跟踪文件可以入列。冲突、稀疏目录、符号链接、子模块、intent-to-add、assume-unchanged 和 skip-worktree 排除。清单只供内部使用，后续仍须验证精确成员、对象、文件路径及配置/属性。
- Linux core 70 项通过（46 + 16 + 6 + 2）。真实 SHA-1 和 SHA-256 临时仓库验证只含未暂存变更的文件可列出、源和私有索引可变更时会失效。测试中源文件字节与 mtime 一致，工作区 filter 哨兵未触发。Windows/macOS、Qt、安装及性能矩阵待补。未接生产 IPC。

### 普通跟踪文件的内部未暂存预览

- 仅有工作区改动的文件可从同一源索引摘要对应的私有副本中按原始路径精确查得。读取目标前要求匹配唯一普通 stage 0、flags 为 0 的记录，校验完整对象 ID、对象类型与内容，同时前后复核私有和源索引。已选路径只做有界精确查询。已有暂存变更的路径继续与暂存行独立匹配。
- 普通跟踪来源加入快照和分页证据。在读取工作区前再次要求同一私有记录与 blob 模式和 ID 相符，随后沿用本地配置、属性、目录身份、文件能力、渲染预算和过期检查。
- Linux core 70 项通过。SHA-1/SHA-256 临时仓库的提交后索引相对 HEAD 为空差异，内部预览能展示未暂存行，未跟踪路径拒绝。页中源索引或文件证据变化失效，完整源快照字节及 mtime 不变。受信环境的真实安装清单与生产入口仍待就绪，三平台验收尚待补测。

### 限定大小写敏感的属性匹配

- Git 2.56.1 的 SHA-1 和 SHA-256 临时仓库中，`FOO.TXT text` 在 `core.ignorecase=true` 时会匹配 `foo.txt`。实际 `hash-object --path` 在 fixture 中将 CRLF 按 text 规则转换为 LF。关闭折叠后属性为 unspecified，原始 CRLF 的对象摘要保持一致。测试仅调用 Git 内置转换，未写对象，源及私有 fixture 的摘要和 mtime 一致。
- 当前保守配置策略允许缺省或单一显式 `core.ignorecase=false`。true、其他真值拼法或重复赋值拒绝，并在私有属性查询中显式固定 false，以避免私有仓库的文件系统默认值与已核对的模式有差异。大小写折叠模式的安全支持尚待单独验证。
- Linux core 71 项通过（47 + 16 + 6 + 2）。新增双格式 Python 探针可单独执行，也由已有私有属性探针调用。五个既有探针和新增探针的两种对象格式共 12 例通过。Windows/macOS、Qt、安装及性能未补测，工作区对应的生产 IPC 与写入口仍未启用。

### 在源仓库元数据查询前验证本地配置

- Git 2.56.1 的 SHA-1 和 SHA-256 临时仓库实测中，源 cwd 下的 `rev-parse --git-path objects` 与 `symbolic-ref` 均跟随本地 include。给定语法损坏的 fixture include 时，两个命令都返回 128。以显式私有 GIT_DIR 和 `config --file - --no-includes` 解析同一原始配置时返回 include 指令，因此可以先拒绝。
- 内部未暂存预览在首次执行源元数据命令前，通过固定文件能力读取、验证本地配置。配置只经私有目录与有界 stdin 解析。随后将原观察传递给成员、属性及工作区检查，并继续复核该观察。此门禁覆盖预览调用顺序，仓库初始打开及既有独立暂存查询仍走原路径，观察间的并发修改仍可能造成瞬时竞态。
- 双格式 Rust fixture 验证恶劣 include 在预览入口即被拒绝，源文件字节及 mtime 不变。首轮 Linux 完整测试有一项既有缓存租约回收测试返回 WouldBlock，未确定原因。单项复跑及同配置完整复跑均通过（71 项），未调整资源、等待阈值或测试逻辑。既有独立配置探针的两个对象格式通过。实际三平台验收仍待补。

### 单页复用同一私有目录

- 本地配置预检创建的私有目录，在通过验证后直接用于该页的 bare 对象视图和索引副本。沿用同一个私有租约，在初始化前重新确认目录处于源工作区、元数据和对象目录之外。每页仍重新采集证据，页之间不保留私有目录。
- Linux core 71 项通过。SHA-1/SHA-256 临时仓库验证 stdin 配置查询未增改私有目录内容，随后用同一路径生成索引快照且源文件字节和 mtime 不变。未降低现有观测预算或超时，尚未测量实际三平台延迟。

### 可复现的受控 Git 构建与系统路径探针

- 从 kernel.org 下载 Git 2.56.1 发布源码及分离签名。本轮用已明确固定的主密钥指纹 `96E07AF25771955980DAD10020D04E5A713660A7` 与签名子密钥 `E1F036B1FEE7221FC778ECEFB0B5E88696AFE6CB` 核对未压缩源码归档。GnuPG 的签名结果与两个指纹一致，本机没有为该公钥建立信任网络。
- `tests/verify_attested_git_fixture.py` 将源码归档复制到新临时目录并验证大小及 SHA-256 `8e444d00f44965089dacdbac48a3768a8bf19850d198270f46559dc0309fc9ce` 后才解包和构建。Linux 构建关闭运行时前缀、使用静态链接和独立的系统配置及属性字面路径。验证单链接、ELF 无 INTERP 或 NEEDED，并记录本次二进制摘要。该检查不证明 glibc NSS 等运行时模块永不加载。
- 本机受控构建实测成功。只有该构建才在空用户主目录和临时仓库中执行 `git var` 并验证两个系统路径。临时配置与属性确实分别生效，移除后恢复缺省，查询不改变 fixture 的文件字节和 mtime。改动或截断的源码归档在构建前拒绝。命令 `python tests/verify_attested_git_fixture.py /path/to/git-2.56.1.tar`。真实发布安装的准入仍需独立验证，此构建不注册到生产环境，也不替代跨平台验收。

### 受控真实 Git 的内部预览端到端回归

- 上述探针可用 `--core-test <cargo test --lib --no-run 生成的测试程序>` 调用仅 Linux 测试编译的安装清单构造器。它使用受控构建路径及启动前核验的可执行文件 SHA-256。启动子测试只传入新的 fixture HOME 和临时目录。构造器在生产构建中不存在。
- SHA-1 和 SHA-256 仓库各验证工作区独立修改的首屏与第二页、CRLF 和未终止行、撤销清单后的永久退役，以及系统配置或系统属性文件各自出现时拒绝。源仓库、受控安装的文件摘要与 mtime 在观测中保持一致。包装器直接验证 Rust 测试程序恰好执行目标测试。
- Linux core 常规套件 71 项通过，一个需要固定版本源码及工具链的独立测试默认标记 ignored。本轮使用上述签名源码构建真实 Git，实际运行正向入口、系统配置拒绝、系统属性拒绝三次子测试，每次覆盖 SHA-1 和 SHA-256，全部通过。仍需匹配真实发布安装的独立凭证及三平台验收。

- 追加受控构建的会话中途变化用例。子测试正常取得首屏和续页后发出同步信号。夹具父进程分别在 SHA-1 会话中创建系统配置、在 SHA-256 会话中创建系统属性文件，然后让子测试继续。两种情形均返回 StaleContext 并清除旧会话，重复请求继续拒绝。父进程限定等待和启动输出预算，系统文件写入只发生在其私有临时安装中。Linux 常规 core 71 项通过，五次独立真实构建子测试均通过，源及安装文件快照复核一致。

### 缓存租约夹具的确定性释放

- 单独的 Linux 临时文件实验复现了 fork 至 exec 的继承窗口：父进程关闭租约后，仍持有同一打开文件描述符的子进程使另一个打开者收到 WouldBlock，直到子进程 exec 并执行 close-on-exec。此前间歇失败没有捕获具体子进程，本实验只证明这类竞态。
- 修正测试夹具的“已释放且保留目录”辅助函数，显式解锁之后关闭。新回归持有同一描述符的副本，验证活动租约仍阻止回收，模拟释放后可以回收。用原辅助函数复验，新回归确定性报 WouldBlock；改后通过。实际崩溃恢复测试和完整 Linux core 72 项通过，独立构建夹具仍单独运行。生产租约代码、回收条件、等待阈值与实际崩溃验收保持原样。

- 新增 `--relocatable` 对照探针。仍从同一签名源码构建静态 Git，开启 RUNTIME_PREFIX，配置使用绝对路径，属性使用相对前缀路径。在 fixture 内移动安装后，按实测二进制摘要及文件 mtime 相同，绝对系统配置未移动，相对系统属性只从新前缀读取。在旧目录创建相反属性不会改变新安装的查询结果，移除新属性后得到 unspecified。源仓库和固定系统配置快照一致。这为“必须绑定精确安装路径和两个实际查找位置”提供真实行为证据。常规静态构建的五次 Rust 端到端子测试也重跑通过。

- 将搬迁后的真实 Git 构建也接入内部 Rust 预览。调用 `--relocatable --core-test <测试程序>`，分别使用新可执行位置、新相对属性地址及未变的绝对配置地址，以及搬迁前的旧清单。二进制 SHA-256 相同。新清单通过 SHA-1/SHA-256 首屏和续页，旧清单在两种对象格式均拒绝。清单来自夹具构建和实际路径复核，仅注入 test 构建，无生产准入构造器。最终常规 Linux core 72 项、既有双格式 Python 探针 12 例及受控构建两种模式的七次端到端 Rust 子测试均通过，包含 12 个对象格式场景。真实发布安装来源与三平台 Qt、安装和性能仍待补。

### Debian 签名发行包的离线审计

- `tests/verify_debian_git_package.py` 用 Debian trixie 稳定版发布密钥与主持机 Debian archive keyring 验证固定的 2026-11-21 InRelease。先确认解出的 Release 摘要，再按其有界大小和 SHA-256 核验 amd64 Packages.xz，最后核验索引中 Git `1:2.47.3-0+deb13u1` 的 .deb、包内版本和架构。包只解压至临时目录，不运行 Git 或 maintainer scripts。手工篡改 InRelease、截断索引和截断包的三个反例都被拒绝。
- 实际归档包 SHA-256 为 `3e35662fd5c46add561703e54031a1d8ad9df45811927689f0a51122b13be722`。其中 `/usr/bin/git` SHA-256 为 `356db14e102d68a1a37d8a1ac577dfd678d45d46e92f468bef8b7154e7bfdc60`，单链接，ELF 解释器为 `/lib64/ld-linux-x86-64.so.2`，直接依赖 libpcre2-8.so.0、libz.so.1 和 libc.so.6，无 RPATH/RUNPATH。此处只记录签名快照中的包身份及解包后的 ELF 元数据，系统查找路径与动态库闭包需另外核验，没有注册生产安装。探针可用 `python tests/verify_debian_git_package.py InRelease Packages.xz git.deb` 复验。

- 可选 `--dependencies <目录>` 从同一签名索引核验 base-files、libc6、libpcre2-8-0 和 zlib1g，再解包到临时根目录。Linux 用户、网络、挂载和 PID 命名空间隔离真实 Git 查询，只绑定 /dev/null，使用空 HOME，不运行包脚本。实测解释器与三个库的字面路径、解析路径和 SHA-256 均可记录，库未超出该临时安装目录。
- 在该临时根目录实测系统配置 `/etc/gitconfig` 和系统属性 `/etc/gitattributes`，分别放入已知值再移除，得到预期配置及属性结果，临时仓库字节与 mtime 一致。默认静态审计和隔离运行两模式均通过，截断的 libc6 包在执行前被拒绝。加载器列表仅记录这次受控启动观察的依赖。实时安装与运行时额外加载源仍待独立验证。

### 真实 Debian Git 的内部预览回归

- 隔离探针可选 `--core-test <本机编译的 core 单元测试程序>`。同一签名索引另外核验 libgcc-s1，仅供 Rust 测试程序使用。首轮实际 Git 写入临时仓库时因缺少 /dev/urandom 失败。临时命名空间现显式绑定该设备和 /dev/null，仍只在临时仓库执行夹具写入。测试日志保留 Git 失败的实际 stderr。
- Debian trixie 的 Git 2.47.3 在此环境中通过内部预览端到端回归。系统来源均缺失时，SHA-1/SHA-256 分别取得首屏、续页并验证会话退役。分别提供系统配置或系统属性时，两个对象格式均拒绝。三次子测试各运行目标测试一次，临时仓库、系统文件的字节及 mtime 保持一致。使用的清单构造器仅编入测试构建，实际安装准入与跨平台验收待补。

### 同一签名快照的 Debian 源码配方

- 可选 `--source-inputs <Sources.xz> <上游源码归档> <Debian 打包归档>`。从同一已验签 Release 核验 Sources.xz，按签名二进制索引中的源码包名与版本匹配唯一源码记录，再按该记录核验两个归档。仅在归档内读取对应 Makefile 和 debian/rules，未执行配方或重建二进制。
- Debian 打包配方调用 make 并传入 `prefix=/usr`。该前缀的源码默认配置和属性路径分别为 `/etc/gitconfig` 和 `/etc/gitattributes`，两者均与所验证二进制的隔离运行观测一致。单独源码审计、源码加运行时和源码加 Rust 双格式端到端组合均通过。截断 Sources.xz、上游归档或打包归档均被拒绝。源包关联和行为一致性只覆盖此签名快照；尚无可复现的二进制构建证明或对运行中安装的独立核验。

### Debian 临时安装的动态加载器输入

- 在隔离安装内执行 Git 前，要求 `/etc/ld.so.preload` 和 `/etc/ld.so.cache` 都不存在。使用 lstat，因此存在的空文件或悬空链接均拒绝。真实包的普通加载和 `--inhibit-cache` 加载在本次临时根中解析到相同路径及 SHA-256。Git 系统来源查询后复核该结果，Rust 预览前后复核两个文件仍缺失。
- 无缓存和预加载文件时，签名源码、已签名包及双格式预览的组合探针通过。临时目录中针对两个名字分别放入空文件和悬空链接，四个反例均被拒绝。此结果适用于此次隔离安装。实时安装的加载器缓存、搜索目录及其他运行时模块仍需独立证据。

- 将加载器解释器、libc、PCRE2 和 zlib 各自绑定到签名索引所核验包中的普通文件。单独解包其所有者，核验字面解析后的文件路径及 SHA-256，再与组装后隔离安装的运行观测比较。真实 Rust 预览子测试结束后，再复核 Git 可执行文件摘要和加载结果。四项包成员证据和双格式六个预览场景均通过。以实际观测为基线，改变 zlib 解析路径、改变摘要或移除依赖项的三个反例均被拒绝。

### Git 启动后加载的字符转换模块

- 用本机 Git 2.47.3 对两个临时对象格式仓库读取 ISO-8859-1 提交信息并输出 UTF-8。glibc 加载器日志显示，即使 Git 的启动依赖列表不变，Git 仍会在转换时从 `GCONV_PATH` 指向的临时目录加载系统自带字符转换模块的副本。两种对象格式均得到预期 UTF-8 文本。
- 内部受信预览的环境证据因此拒绝任何 `GCONV_PATH`（含空值和 ASCII 大小写变体），取样之间该变量出现则返回 StaleContext。回归覆盖首次拒绝、续验拒绝和第二次取样才出现。此改动作用于内部预览的证据门禁。启动依赖记录仍只覆盖隔离运行所观测的依赖，现有一般 Git 命令路径与实际系统组件的完整准入需独立验证。

### 内部未暂存预览流程

- 内部流程绑定仓库上下文、经批准的 HOME 和一个单调递增的选择代际。切换选择立即退役上一会话。每页仅接受当前代际和预期游标，过时请求无法推进新会话。完成最后一页、取消本代际或当前页失败后释放会话。底层仍在每页两端复核受信安装、源索引、属性及所读文件，并由原绝对 TTL 控制过期。
- 使用签名 Debian Git 2.47.3 临时安装测试 SHA-1 和 SHA-256 的首屏、续页、换选、过时选择与游标、传入已取消信号、显式取消，以及配置与属性存在拒绝。三个子测试通过，临时仓库快照不变。增量编译约五秒，包含签名验证及解包的组合验证约十秒（本机实测）。流程仍为内部 Rust 入口，Qt 与生产 IPC 尚未接入。

### 内部 Qt 未暂存预览模型

- 新增只读 `WorktreePreviewModel`，独立于现有 HEAD 到 index 展示模型。模型接收展示行、选择代际与分页游标，保留行号、添加/删除侧和行结束类型。换选或当前代际失效时清行，迟到的旧页与重放游标不改变当前模型。
- 模型检验总行数、每页行数、累计文本字节和隐藏行载荷。当前页格式错误后清除该代际，禁止重新应用。测试仅用 Qt Core 和合成页面，不调用 Git 或通过生产协议发送请求。Linux Qt 6.8.2 从已核验 Debian 包解出后直接编译并运行模型回归；应用级 CMake、Qt 与 Rust 联动、生产 IPC 和三平台验收尚未完成。

- 隔离发行包探针新增可选 `--qt-model-test`。该开关仅使指定 Rust 测试输出已知临时仓库的两页展示数据，并交给本机编译的 Qt 测试程序核验游标、原始行号、添加侧、CRLF 及末尾无换行。SHA-1 和 SHA-256 均从真实 Git 2.47.3 走到 Qt 模型。配置或属性存在仍拒绝，源文件摘要及 mtime 复核一致。组合探针本机约十秒；测试驱动使用受限夹具输出，未增加任何生产传输通道。

### Linux 桌面源码构建验证

- 从已验签 Debian 包解出 CMake 3.31.6、Qt 6.8.2 Widgets 及测试工具、Protobuf 3.21.12 至隔离目录。本机以 Rust 1.101.0 完整构建 GitDock 与 release core，首次约 92 秒，CTest 两项均通过。CMake release 构建和正式 CI 的 Cargo 测试现使用 `--locked`。应用增量重建与两个 CTest 再次通过，CI 变更仅作静态验证。
- Linux 源码构建的应用以前台 offscreen 模式读取同一临时 20k 仓库两次，均走到暂存工作区过期验证。两轮约 2.03 / 1.99 秒，采样进程树峰值约 56.01 / 56.09 MiB，源文件内容和 mtime 不变。这组记录覆盖源码构建和应用冒烟，安装包、卸载和原生显示链路仍待正式矩阵验证。

- 同一 Linux 源码构建继续在独立 100k、1M 临时仓库各运行两轮。每轮索引计数精确匹配生成规模，正常退出后私有索引目录已清除，原仓库的目录项、文件摘要和 mtime 均一致。20 ms 采样与既有 1 GiB 进程树上限沿用原探针。

| 临时提交数 | 两轮耗时 | 两轮采样进程树峰值 | 两轮最大事件循环间隔 |
| ---: | --- | --- | --- |
| 100,000 | 2.97 / 2.83 s | 87.71 / 87.62 MiB | 32 / 32 ms |
| 1,000,000 | 16.33 / 13.85 s | 420.21 / 420.23 MiB | 64 / 50 ms |

- 100k、1M 原始报告 SHA-256 分别为 `e3434ac4e6ab63a4ef2ae39f09ff87de59b27a95ba28a7738b6de8496ecc7a45`、`559fbae622ef3d980496457b2476adbf0fbaaac8abec96434651a877c0d725c9`。这两组数据来自 Qt offscreen 下的源码构建，正式 Linux 安装包 X11、Windows、macOS 和安装卸载仍须分别验收。

### Linux 安装包的 X11 插件门禁

- 用同一源码和隔离 Debian Qt 6.8.2 工具链实际生成 DEB。该 SDK 的 Qt 部署生成清单为空，虽然 SDK 中有 `libqxcb.so`，产出的 DEB 仍遗漏该插件。Qt Widgets、Gui、Core 和 Protobuf 可从临时解包目录解析，Qt DBus 则解析到了宿主。同一包在独立 dpkg 根目录解包和清除成功，宿主未安装。
- Linux 预览打包立即拒绝缺失的 xcb 插件。安装后审计检查该插件确实位于安装目录内，并将其运行依赖纳入与 UI、core 相同的校验，拒绝缺库或从宿主借用 Qt/Protobuf。前述不完整包在改动后复现 CPack 明确失败，CTest 两项及新增审计回归通过。隔离环境的 Xvfb 本地套接字未能建立，真实 X11 启动与完整安装验收仍需正式 runner。当前已验证范围保留为本地打包拒绝路径与隔离 dpkg 解包和清除。

### 工作区预览页面与会话

- 工作区新增「未暂存差异」页面和返回入口。未注册可信查询来源时页面明确显示未启用。页面只持有展示模型和由可信调用方绑定的读取及取消回调，应用不会从此页发出生产 IPC。
- 页请求绑定选择代际与期待游标，同一时刻只等一页。导航离开、显式取消或当前请求过期时清空展示和取消旧请求，忽略迟到的页及错误。Qt Widgets 回归覆盖分页按钮、换选后的旧响应、过时错误、主动取消和隐藏后的迟到响应。Linux 增量应用编译与 CTest 2/2 通过。

- 双对象格式端到端夹具现将真实 Rust 分页输出交给 Qt 工作区页面。验证先取消一代，再为新一代加载首屏、点击下一批并显示续页。注入旧代际的真实页面时表格保持一致，最终仍核验行锚、CRLF 和无末尾换行。复用已按 SHA-256 核验的 Rust 测试程序，仅增量构建 Qt；两种对象格式和 CTest 2/2 均通过。

- 工作区导航将当前选中文件的原始路径键与当前仓库的树标识、暂存快照一同绑定。用户看到的文件名仅用于显示。Qt 测试覆盖相同显示名下的不同字节路径、拒绝空选择与含 NUL 路径、换选取消及迟到响应。真实 Debian Git 临时夹具从受验证的 tracked 清单取得文件键，再经 Rust 预览会话与 Qt 首屏及续页请求核对同一选择。Linux 应用增量编译、CTest 2/2 和 SHA-1/SHA-256 夹具均通过，源仓库的摘要与修改时间保持一致。组合报告 SHA-256 为 `f366e86d3853dffee21dda97854f13a0683149e23da2474632e0c4b7887ece4e`。生产读取回调仍未注册。
