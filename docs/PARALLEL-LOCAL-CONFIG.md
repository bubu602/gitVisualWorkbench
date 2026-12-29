# GD-047、GD-014/015：直接仓库配置脱敏概览

侧栏入口「仓库配置与身份（只读）」与「本地远端配置（脱敏）」均使用固定仓库上下文。读取普通仓库的固定直接 config 文件，复用受控文件观察、防符号链接、锁及并发重检机制；在应用私有目录以 stdin 执行固定的 Git config --file - --no-includes --null --list，输入输出各 64 KiB，最多 1024 条，远端最多 100 个。配置锁、NUL、超预算、读取变化、linked worktree 或独立 config.worktree 文件拒绝，不回退到其他值或作用域。

- 身份名/邮箱仅显示直接配置条目数量、单条非空或空值、重复不确定；签名设置/密钥/程序（含信任文件）、hooksPath、include、worktreeConfig 仅数量提示，不执行签名或 hooks，不读取指向的文件。
- 远端按直接配置的区分大小写名称分组；不安全名称遮罩。分别显示 URL 和独立 pushURL 数量、可保守识别的传输类别、抓取/推送 refspec 数量，URL rewrite 和 include 警告。无独立 pushURL 不推断真实生效地址。SCP 风格及其他地址可能为 other/unknown，不解析主机、路径、令牌或凭据。
- 本页不是有效配置链或远端状态。没有任何配置写入、连接服务器、改写地址、删除、保存身份的行为；GD-014/015/047 完整的写操作仍未开放。
- 验证用例：Rust `direct_local_config_metadata_never_returns_values_or_expands_includes`（SHA-1/SHA-256、重复、include、URL 重写、凭据哨兵、锁、源文件字节不变）；Qt `localConfigOverviewAndRemoteMetadataRealDialogs`（真实按钮→子进程→脱敏对话框）。

本地 Debian 13 / Git 2.56.1 / Rust 1.101.0 / Qt 6.8.2：真实双格式协议用例 1 passed；Qt offscreen 本页与前两波的真实流程回归 5 passed（含 init/cleanup）。未运行远程 Windows/Linux CI 或安装验收。
