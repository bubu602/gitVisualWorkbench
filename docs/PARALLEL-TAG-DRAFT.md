# GD-040 标签草稿（P0）

历史提交详情的「创建标签草稿（只读）」允许选择附注或轻量标签。完整 commit OID 与打开树标识绑定；附注说明非空、限制 4096 UTF-8 字节并拒绝危险控制符，轻量标签不接受说明。核心检查 Git 命名格式，使用有预算的本地 ref 枚举和第二次观察比对精确、层级及大小写冲突。现存引用仅返回对象 ID（附注标签对象不等于其 peeled commit）。大小写判断是保守提示而非全部文件系统规则的保证；超预算或不明字节编码拒绝。仅固定 local no-includes 配置键存在性作为签名及相关配置提示，不返回内容、不加载有效签名策略或调用签名程序。

协议 Request 57 / Response 58；没有写入、签名、Hook、远程、强制覆盖或执行令牌。Qt 只有关闭，未来写阶段的原子 CAS、重复写请求与签名取消仍待独立实现，当前 P0 不属于执行验收。

真实 SHA-1 / SHA-256 仓库协议验证入口 `tag_draft_fixed_commit_and_collision_checks_are_read_only`；Qt 按钮入口 `tagDraftDialogNeverCreatesTag`。
