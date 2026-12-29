# GD-006 · 交互式变基草稿

从「分支历史对照 → 变基草稿（右到左）」进入。左侧是目标提交，右侧是源提交。列表自上而下展示源分支独有的完整线性序列，可上移、下移，并用「设置动作」指定 pick、drop、reword、squash 或 fixup。复核显示预期保留组数、丢弃数和绑定具体步骤的摘要。

- 仅接受已打开仓库快照中明确的完整分支端点或 HEAD。用私有只读对象视图计算唯一共同祖先和完整提交链；拒绝浅仓库、无共同祖先、多共同祖先、合并提交、空集及超过 100 个提交的范围，不截断为可复核草稿。
- 复核须绑定当前计划；每个完整 OID 必须恰好出现一次。合并动作前须已有保留组，reword 说明须通过现有 4096 字节及控制字符校验，其他动作不得携带说明。导航或新计划令旧草稿失效。
- 不运行 rebase，不生成改写后的对象，不修改项目的索引、工作树或引用，不触发编辑器、钩子或网络。草稿不是冲突检查、实际执行许可或操作结果；不支持合并历史重排、签名保留或续作。
- 本地复验：Rust 协议夹具 `cargo test --locked --manifest-path core/Cargo.toml --test protocol rebase_draft`；核心调度栈预算 `cargo test --locked --manifest-path core/Cargo.toml --bin gitdock-core`；Qt 流程 `workspace_flow_test branchComparisonReordersAndReviewsDraftWithoutWrites`。Windows / 发布包由集中 CI 验收。
