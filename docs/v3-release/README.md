# GitDock 正式 V3 发行验收账本

以 V3 图册（235 个设计屏）和规范（705 个 A/B/C 用例、15 条 FLOW）为不可变研发输入；**不是上一轮只读预览的追认**。本目录不修改原 CSV 的待执行状态，也不把 #51 的包/只读探针结论扩展为 V3。

`ledger.json` 含全部 955 个稳定 ID 和原始 CSV 行的规范化 SHA-256；原文、物理图册页、原图路径和 SHA、模块、完整用例条件与可观察结果及流程阻塞条件由固定原 CSV 行重建，不在账本重复储存。每行依次为 kind、reference_sha256、level、gap_key、source_evidence；列名和缺口说明词典在文件头部。状态是基线证据等级：

- `unimplemented`：未索引可匹配的生产实现证据，或精确用例无可审查执行证据；不是断言整个代码库无相关功能。
- `partial`：源文件与既有记录支持有限真实只读/草稿切片；不可将其视作设计屏完成。
- `fixture-only`：实验性写入/恢复证据只适用于隔离夹具。
- `verified`：保留给精确正式界面与三原生平台验收；当前没有任何该等级条目。

基线统计：58 partial、10 fixture-only、167 unimplemented 屏；705 个逐屏案例和 15 个流程均未获正式精确验收。一条记录的等级不会自动传播到邻近屏、测试及流程。后续开发以具体代码路径及经审查证据独立更新，不得批量通过。

## 放行门禁

```sh
python tools/v3_release_gate.py --check-ledger
python tools/v3_release_gate.py --references /authorized/originals \
  --candidate <exact-commit-sha> --evidence /local/trusted-ci-export/manifest.json \
  --attested-sha256 <independently-verified-manifest-sha256>
```

第一条只是账本完整性检查，不代表发布。第二条默认阻塞，绑定仓库中的原始三张 CSV、授权的原版 PDF/全文 SHA-256、完整候选提交和外部可信 CI 输出。可信 SHA 须由独立验收负责人从具有可信出处的原生 CI artifact 获取、核验工作流和运行身份后提供，**不可现场对候选自己的 manifest 做 hash 后自我背书**。本离线程序验证结构、绑定、哈希和覆盖，不能证明截图真实性、CI 身份或实际运行语义；放行仍须验收负责人审查运行原始证据。

证据目录中的 manifest 格式：
- 顶层 `candidate` 和 `platforms` 三项：windows-x64、linux-x64、macos-arm64。
- 每个平台必须有 `candidate`、`native_installed:true`、`run_id`、`job_id`、`runner_id`、`package_sha256`、`package:{path,sha256}`（实际签名安装包）、`native_report:{path,sha256}`、`independent_review:{path,sha256}` 和 `results`。实际文件 SHA 必须等于该平台声明包 SHA。报告与审核均绑定 candidate/platform/run_id/job_id/runner_id/package_sha256。
- native_report 的 checks 必须恰含 installation、launch、upgrade、uninstallation、signature、architecture、runtime_dependencies；每项有 result:"pass"、非空 observed、独立 `log:{path,sha256}`。signature 还需非空 signer、对应平台 scheme（authenticode / detached-openpgp / codesign-notarized）；Linux 需 detached_signature 文件，macOS 需 notarized 和 staple_verified 均为 true。审核文件须 result:"pass"、非空 reviewer、source_run_verified 和 package_signature_verified 均为 true。审核人仍必须从可信 CI 来源核验实际日志、签名和安装包，不得把这些 JSON 字段自身作为签名真实性证明。
- results 的键必须精确覆盖全部 955 个 ID。单项为 `reference_sha256`（账本原行摘要）、`result:"pass"`、`fixture_only:false`、`observations:{path,sha256}`，page 另要求 `screenshot:{path,sha256}`（独立本平台正式已安装应用截图）。真正的页面按设计物理页逐项核验，不以路由数、组件数或图稿复制替代。
- observations 是独立 JSON，字段 `id,candidate,platform,run_id,job_id,runner_id,package_sha256,reference_sha256,result` 与当前证据一致；`assertions` 列表每项包含 `expected,actual,pass:true`，`side_effects` 含 `before,after,expected,observed`，记录真实 Git 对象、引用、索引、工作树或服务端回读。page 额外包含 `visual_reference_page`（原 CSV 字符串）、`visual_review:"pass"`。证据不得跨 case 或跨平台复用同一文件哈希。
- 原图哈希不能充当截图、不能用 mock/静态 UI；不可用能力屏应按规范实际探测，并完成其失败/阻塞/诊断场景。允许真实安装包使用可控可丢弃仓库、远端、故障注入；禁止把未接通的 fixture-only 实现称为生产路径。
- 独立 CI 还须检查 Windows/Linux/macOS 的真实安装/卸载、包签名与升级、真实字体/键盘/窄窗布局、SHA-1/SHA-256、索引与引用并发、故障恢复、隔离与脱敏。远程场景必须使用可控服务端并验证真实回执与未知结果。保留测试环境、日志、截图、真值及不匹配说明。禁止在用户仓库验收危险动作。

门禁不接受跳过、未运行、fixture-only、设计文件、摘要总数、仅本机离屏运行、未绑定候选或无外部证据来源的“通过”。正式发行前还要核对发布签名、许可证、软件物料清单和回滚计划；本门禁不代替这些审核。
