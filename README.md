# GitDock / Git Visual Workbench

基于 V3 高保真设计（235 屏）与开发 SPEC 的跨平台本地 Git 桌面客户端。工程架构采用 Qt 6 Widgets / C++、独立 Rust / Tokio 核心、Protobuf 私有本地管道、用户本机 Git CLI。已确认的完整架构见 [Architecture](docs/Architecture.md)，开发基线见 [SPEC](docs/design/SPEC.md)。

## 目前：0.1.0 P0 只读纵向切片

- GD-010：选择本地目录、明确确认 Git 可执行文件和仓库信任、最近记录；核心识别工作树、裸库、对象格式、HEAD、浅历史与未完成序列。
- GD-001：固定打开时的提交对象范围（HEAD / 本地分支），分批历史模型与拓扑连线、定位已加载记录、切换范围取消旧查询。
- GD-060：完整对象标识、作者/提交者、父级、方向性变化统计、双选比较和反向比较；超大或不可用对象降级为路径摘要。
- 核心握手、版本拒绝、请求标识与代次、单查询执行、取消受理和实际结果、帧与输出上限、核心离线状态。
- 无通用 Shell、无网络命令、无写操作；不自动重试、不修改安全设置、不传输代码。所有写功能在工程验证完成前保持关闭。

这不是全部 235 屏的完成版。尚未提供实际提交、暂存、推送、重置、恢复、SQLite 任务记录、完整补丁编辑或正式安装包。详见 [P0 验证矩阵](docs/P0.md)。

## 开发构建

开发机需要 Qt 6.5+（Widgets、Test）、CMake 3.21+、C++17 编译器、Protobuf 编译器和 C++ 库、Rust/Cargo（使用当前稳定版），以及 Git 2.45+。这些是开发依赖，不是最终用户的额外运行时要求。正式安装包必须在 P0-05 中另行验证 Qt / Protobuf / 核心及运行库随包部署。

```sh
cargo test --manifest-path core/Cargo.toml --all-targets
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTING=ON
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure
```

Linux 单配置构建启动 `build/GitDock`；macOS 为 `build/GitDock.app`；Windows 多配置构建为 `build/Release/GitDock.exe`。CMake 将核心复制为应用同目录程序。Windows 如使用 vcpkg 安装 protobuf，配置时传入 vcpkg toolchain。Git 可执行文件位置需经用户确认。

Windows CI 采用 `cmake/triplets/x64-windows-gitdock-release.cmake`，仅构建 Release 依赖，通过 vcpkg 二进制缓存跨运行复用；不改变应用本身的 Protobuf 协议或最终用户运行依赖。如需 Debug，请使用标准 `x64-windows` triplet。CI 在 PR 和 main 分支运行，避免同一次提交同时触发 push 和 PR 两套构建。

```sh
cmake --install build --config Release --prefix out
python tests/verify_git_formats.py
```

第二条命令是独立 Git CLI 格式烟测，不能代替 Rust / Qt 测试。CI 按 Windows、macOS、Linux 构建及测试。当前尚未完成干净系统安装、签名和架构性能验收。

## 文档与组件

- `protocol/`：有类型、版本化的 IPC；禁止任意命令接口。
- `core/`：仓库探测、Git 查询、输入输出预算、取消、结构化结果。
- `desktop/`：Qt 界面、分页模型与绘制、会话状态。
- `docs/design/`：原始交付包的共用规范、页面清单、设计参数、验收表和当前三屏 SPEC 摘录。完整高保真 PNG/SVG 和其他逐屏文档保留于原 GitDock-Handoff.zip，未重复提交。
- `tests/`：可丢弃仓库验证。任何测试不得指向业务仓库。
