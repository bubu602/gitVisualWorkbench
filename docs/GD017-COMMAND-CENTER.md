# GD017 与命令中心（第一波）

参考 V3 PDF 物理页 58、35，SPEC GD-017/GD-234 及全局导航约束。命令中心为真实业务入口，不是设计目录或命令解释器。支持 Ctrl+K、侧栏帮助、中文意图、固定命令主题、已关联 GD 编号检索，列出操作/能力/禁用原因。选中主题后保留检索词及来源；读取内置简要帮助，复制官方文档链接而不主动启动外部程序。手册是否安装未知时明确标注；仅安装筛选不会虚构结果。没有任意命令执行或终端跳转。关闭时保留来源和选择；来源代际、树、页面、提交或暂存快照变化则禁止启动旧操作。使用原有 MainWindow 按钮及其启用、可见及请求校验，不新增 IPC。

逐屏验收：
- GD017-A 部分：内置主题选择及帮助阅读真实可用；未实现探测/打开已安装本机对应版本手册。
- GD017-B 内置回退与官方链接复制可用；不声称已探测查看器。
- GD017-C 本地同步检索即时替换结果，不发出 Git 查询；实际 Qt 回归检查未知项和取消保持来源。
- GD234 部分：结构化主题和既有固定提交上下文及可用业务入口；没有有序可编辑 argv、任意参数执行或 GD235 终端输出。GD234-A/B/C 不能标记全通过；未知输入拒绝执行。
- GD008/009 引用真实只读二分、固定提交树入口，写入/对象缺失的完整流程仍按各页单独验收。

## CI69 Windows short-help diagnostic

CI69 Windows job 163132101730 ran actual Git for Windows
2.56.1.windows.2. The selected native builtin protocol test observed
`USAGE_UNAVAILABLE` instead of `BUILTIN_USAGE_OBSERVED`; its original log
did not identify the topic, exit code, stream selection or exact parse
failure. No Windows usage support can be inferred from that log.

The read-only isolated query still requires an actual allowlisted builtin, an
allowed native exit (0 or 129), exactly one nonempty stream, exact selected
topic usage header, bounded printable UTF-8/ASCII usage and no source
repository. Both LANG and LANGUAGE are fixed to C in addition to LC_ALL.
A successful stderr-only usage is classified by the same strict rules; a
mixed stream, unexpected exit or malformed content remains unavailable.
The result adds a fixed machine-readable reason, native exit status (when
observed) and bounded stream byte counts; arbitrary diagnostic text is never
returned. The UI checks those fields and shows only observed safe usage or
an explicit unavailable reason and existing help-copy fallback.

The protocol fixture independently invokes the same installed native Git,
with the same fixed arguments and isolated no-repository configuration, on
both actual repository hash-format fixtures. A positive oracle requires
exact normalized native usage and matching exit/stream sizes. A genuinely
unavailable oracle requires matching typed reason/state/exit and no usage.
Both cases check source snapshot and no alias execution. Machine summaries
are written directly to test stderr even on a passing fixture; unavailable
is not a native-use success. The real Qt stale-selection test distinguishes
positive text from explicit unavailability and captures the corresponding
actual widget under distinct names. It cannot promote an unavailable
platform to the GD017 native help acceptance claim. Source-only correction;
a subsequent exact Windows CI run must provide the actual oracle result.
