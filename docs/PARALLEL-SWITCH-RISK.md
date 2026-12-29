# GD-037 / GD-038 · P0 检出 / 切换风险草稿

提交详情中选择当前提交（分离 HEAD）或打开时记录的本地分支。Request 65 / Response 66，目标固定完整 OID。分支名严格限定本地短名、与打开时记录绑定并验证精确引用；两次注册工作树原始 NUL 元数据观察，提示其他工作树使用同一分支。在私有对象/index 中复用 GD-043 的固定 HEAD → 目标差异；另外核对暂存路径目录/文件前缀冲突。若 HEAD、索引、分支、操作序列或工作树注册信息发生可观察变化，拒绝旧草稿。离开分离 HEAD 时提醒保护恢复位置，不声称提交必然不可达。

本功能仅证据，不是实际 checkout/switch 安全判定。未检查实时工作树、未跟踪或忽略文件、真实文件系统碰撞、intent-to-add、有效配置、完整引用可达性、实际 Git 合并与过滤器行为；精确/前缀重合不能预测 Git 的全部冲突。观察不原子。没有 checkout/switch、stash、自动清理、新分支、确认令牌、执行模式或外部过滤器调用。仅关闭按钮。实际贮藏后切换、事务状态恢复、GD-215 写阶段仍待独立实施。

真实 SHA-1/SHA-256 IPC 测试 `switch_risk_pinned_detached_and_branch_with_staged_prefix_and_occupancy` 含注册 linked worktree、前缀冲突和不变源快照；Qt `switchRiskDialogNeverSwitches` 覆盖真实入口。
