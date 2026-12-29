# P0 本地标签事务独立 fixture 演练

本轮仅增加 `core/tests/tag_receipt.rs` 和本文，无生产模块、IPC、UI、权限、标签写命令入口、远程或任务模式变更。真实 Git 变更均在自建可丢弃的 SHA-1/SHA-256 仓内。

- 固定已有 born commit，完整暂存区/物理 index、未暂存及未跟踪文件、HEAD 和已有引用；创建独立 Git bundle 并在另一仓验证、unbundle 和重建 HEAD、index、暂存 blob、工作树与未跟踪文件。核对完整 fixture 层。备份还绑定 SHA-256 指纹。
- 轻量标签直接固定 commit ID；附注标签使用固定无签名字节，通过独立仓 `mktag` 生成并核对候选 tag ID，不启用或调用签名程序，不让候选阶段写源仓。一次性私有账本的 plan/dedup、候选、备份、摘要和固定目标绑定，持久化 receipt 字节并检查篡改与恢复仓层变化。已确认的 fixture 在实际发布前才将注释对象写入源 fixture 对象库，验证 ID，使用 `update-ref --no-deref <ref> <candidate> <zero>`，从不 force。
- 发布成功而回执丢失时账本记录 Unknown；关账本重新打开，重复提交不给 ticket；仅从实际 ref、peel、完整附注字节、层与引用精确比对来完成 reconcile。失败也不给重放 ticket。单独 positive control 再次调用 expected-zero 命令，证明不覆盖已有标签，不是通过账本重放。
- 竞争进程在预检后抢先创建同名标签，原始 expected-zero CAS 拒绝且保留赢家。正常与悬空 symbolic ref 均显式拒绝；后者不能依赖 show-ref 检测。Linux Git 2.56.1 实测两种格式 raw zero-CAS 同样拒绝 dangling symref，但其他版本/后端不能据此获得真正原子性保证。
- 已有生产备份 Manifest 只接受 refs/heads，Ledger 没有 Tag intent。fixture 的 Intent::Branch、资源键只是一次性账本/引用协调模型的独立演练，不能作为生产标签授权或篡改现有 ledger schema 依据。备份只针对该可控 fixture，不是通用持久化恢复证明；真实标签需要专属类型、全引用 namespace 和物理别名探测、真实共同仓协调、抗竞态/断电恢复及真实确认门槛。未实现签名标签、远程或应用标签执行器。

本地验证：`cargo test --locked --manifest-path core/Cargo.toml --test tag_receipt -- --nocapture`：2 passed / 0 failed（两种对象格式，轻量与附注各自候选/备份/丢回执/反重放、竞争、正常/悬空符号引用、receipt/独立备份篡改拒绝）。未跑 Windows 真实机或远程 CI。
