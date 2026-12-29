# GD-024 · 修订 HEAD 草稿复核

工作区「修订 HEAD 草稿（只读）」输入完整的新提交说明。仅对当前已打开、非 unborn 的 HEAD 和明确暂存快照复核；存在暂存变更时草稿包含这些变更，无暂存变更则只拟替换说明。固定 HEAD 和暂存快照前后校验，沿用提交复核的冲突、未结束操作序列、特殊模式、敏感文件名/文本、说明、身份/签名/钩子配置提示。报告是风险提示，不是安全证明。摘要与普通提交复核隔离，并绑定报告观察结果。

真实 amend 会改写提交标识，可能影响共享历史、签名和后续提交；不查询远端传播情况，也不提供真实执行按钮，不读取实时工作树内容、不写索引/工作树/引用、不执行钩子签名。未设置本地姓名邮箱不代表有效身份一定缺失。

验收：`cargo test --locked --manifest-path core/Cargo.toml --test protocol amend_draft`（SHA-1/SHA-256 真实仓库）、`workspace_flow_test amendDraftReviewsFrozenHeadAndNeverWrites`（Qt 实际入口）。
