# Sprint: 受信工作树读取正向夹具再验

Linux x86_64，Rust 1.101.0。基于第十九提交源码后的独立 acceptance-21（b41b758）运行。此次未修改核心实现、fixture 脚本、固定 digest、生产准入或用户仓库。

## 固定来源

下载 kernel.org 官方 Git 2.56.1 release tar.xz，解压至独立构建目录。未压缩 tar 精确 54,364,160 字节、SHA-256 `8e444d00f44965089dacdbac48a3768a8bf19850d198270f46559dc0309fc9ce`，与既有签名核对后 pin 一致。本次重新计算 digest 和 size；未重新建立 GPG 信任或复验签名。原脚本再复制、校验并解包，因此未放宽验证。

## 原样脚本运行

1. `cargo test --locked --offline --manifest-path core/Cargo.toml --lib --no-run` 编译通过，从 cargo JSON 取唯一 gitdock_core 测试程序。
2. `python3 tests/verify_attested_git_fixture.py SOURCE_TAR --core-test CORE_TEST`：5/5 ignored 定向测试通过。独立静态 Git 的系统配置与属性字面路径、单链接、ELF 无 INTERP/NEEDED、未注册或无匹配证据拒绝、源快照保存、两种对象格式的真实预览、配置/属性出现与会话中途来源变化。该次固定二进制 SHA-256 `f64a319789f719ed92519537163b007ccd19f415a01d493cb054e81b8f7b3094`。
3. 同命令附 `--relocatable`：6/6 通过，含搬迁后实际布局的正向验证与旧布局失配拒绝；绝对配置路径不随安装移动，运行时相对属性路径随安装移动，二进制及源快照不变。

## Qt 真实页面夹具核验

从同一 pinned tar 使用原 `build_fixture` 单独新建第三个临时静态 Git，初始化空 fixture 仓库，调用原 `run_core_case(..., "absent")`，仅额外设置既有测试专用 `GITDOCK_FIXTURE_QT_PAGES=1`。完整核心断言及源快照保持，定向 ignored 测试 1/1 通过。严格检查 stdout 恰好 SHA-1 与 SHA-256 两组，每组两个实际核心页面，通过本地 Release Qt `worktree_preview_model_test --fixture-pages` 验证（显式 offscreen）；两组均通过。没有构造伪造页面，没有开启生产注册。

## 限制

本报告仅说明此独立基线、pinned 源码构建、临时静态 Git 及 Qt 模型的实际结果。不是正式发行或 Debian Git 安装准入，不证明真实系统或动态加载器来源安全，不替代集成候选的测试与 Windows/Linux XCB 实际安装卸载 CI。未执行系统包安装、未触发 CI，所有真实 Git 写入局限于脚本新建且自动清除的可丢弃夹具。
