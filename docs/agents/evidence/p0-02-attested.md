# p0-02-attested 证据

Linux x86_64 上用已核验的 Git 2.56.1 源码构建固定与可重定位两种静态测试安装，核对工作区读取门禁。测试安装只注入 `cfg(test)` 夹具，没有写入生产注册表，也没有改固定摘要。

## 构建来源

- 下载：`https://www.kernel.org/pub/software/scm/git/git-2.56.1.tar.xz` 与分离签名 `git-2.56.1.tar.sign`
- 未压缩归档：54,364,160 字节，SHA-256 `8e444d00f44965089dacdbac48a3768a8bf19850d198270f46559dc0309fc9ce`，与 `tests/verify_attested_git_fixture.py` 固定值一致
- GnuPG：主密钥 `96E07AF25771955980DAD10020D04E5A713660A7`，签名子密钥 `E1F036B1FEE7221FC778ECEFB0B5E88696AFE6CB`，`VALIDSIG` 成立。本机没有为该公钥建立信任网络
- 源码 tar 只放在仓库外的临时目录，未提交

## 环境

- Linux 6.12.120+ x86_64
- Rust 1.101.0，`cargo test --locked --manifest-path core/Cargo.toml --lib --no-run`
- 系统 Git 2.43.0 仅用于仓库协作命令；夹具与核心库测试使用本次构建的 Git 2.56.1
- gcc 13.3.0，静态链接依赖 `libc.a`、`libm.a`、`libz.a`

## 命令与结果

```sh
cargo test --locked --manifest-path core/Cargo.toml --lib --no-run
python3 tests/verify_attested_git_fixture.py "$GIT_SOURCE_TAR" --core-test "$CORE_TEST"
python3 tests/verify_attested_git_fixture.py "$GIT_SOURCE_TAR" --core-test "$CORE_TEST" --relocatable
PATH="<本次构建的 git 2.56.1>:$PATH" cargo test --locked --manifest-path core/Cargo.toml --lib -- --skip attested_worktree_preview_from_static_build
```

固定安装：

- `PASS static Git git version 2.56.1: separate literal system sources`
- 本次二进制 SHA-256 `ee1c463488c9b83f5dbc1d2ca157e90383eb11eabdb230756650ea0d7719e465`
- 子测试 `absent`、系统配置出现、系统属性出现、SHA-1 会话中途写入系统配置、SHA-256 会话中途写入系统属性，全部 `ok`

可重定位安装：

- `PASS relocated Git: binary digest unchanged, absolute config fixed, relative attributes moved`
- 搬迁后的清单通过 `absent`、固定绝对系统配置出现、搬迁后相对属性出现、两种对象格式的会话中途来源变化
- 搬迁前旧清单在实际二进制已移动后拒绝

两种安装的 SHA-1 与 SHA-256 仓库都覆盖：未注册探测只返回索引清单并拒绝未跟踪枚举、预览和批量状态；缺清单或摘要不符拒绝；受信布局下的暂存清单绑定、按需枚举、批量读取、分页和旧代际拒绝。观测前后仓库与安装文件快照保持不变。

补充：同一 Git 2.56.1 下，`cargo test --locked --manifest-path core/Cargo.toml --lib -- --skip attested_worktree_preview_from_static_build` 为 60 通过、0 失败。系统自带 Git 2.43.0 不能满足 P0 的 2.45 下限，未把它当作本任务通过证据。

## 剩余限制

- 这是测试夹具构建，不是发行包或生产安装清单。`Git::probe` 仍不注册任何安装
- 未验证 glibc NSS 等运行时模块永不加载
- 未跑 Qt、Windows、macOS、真实桌面流程或安装包验收
- 客户端查询参数仍不能代替安装信任
