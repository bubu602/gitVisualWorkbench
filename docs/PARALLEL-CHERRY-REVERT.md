# GD-041 / GD-042 单提交模拟

提交详情提供「拣选提交模拟（只读）」和「还原提交模拟（只读）」。固定当前打开时的 HEAD 完整对象 ID；拣选以所选提交的唯一父级为基准、所选提交为来源；还原则交换基准和来源。两种操作均用隔离临时对象视图和断网 Git `merge-tree --merge-base` 显式三树模拟，显示相对 HEAD 的变更路径或冲突路径。无临时对象 ID、执行凭证或写入入口。

拒绝无 HEAD、根提交、合并提交、浅仓库、超预算、链接及子模块；Git 不提供显式 merge-base 时明确拒绝。复用普通文件合并预览预算（2,000 路径/树、2 MiB/文件、32 MiB 输入、128 MiB 临时对象、512 MiB 可用磁盘、200 展示项）。对 HEAD 和仓库边界进行前后验证。不读取真实索引、工作区或自定义合并驱动，不创建引用、提交或运行 sequencer。结果只能作为当前默认策略下的只读参考。

验证：`cargo test --locked --manifest-path core/Cargo.toml --test protocol commit_replay`，Windows 与安装包由集中 CI 验收。
