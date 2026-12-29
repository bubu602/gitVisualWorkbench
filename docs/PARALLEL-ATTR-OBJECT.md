# GD-034 / GD-095：固定提交文件属性和对象元数据

- 提交树选中普通文件后可查看该提交所记录的全部有效属性；只接受原始路径和完整的固定提交 ID。先在私有对象视图验证 commit 类型、literal ls-tree 结果与普通 blob，随后用 `check-attr --source=<OID> --all -z --stdin` 读取提交中的属性。不会采集源仓工作树、索引、本地 info/attributes 或配置的属性文件。
- 输出严格检查 NUL 三元组、原始路径、唯一合法属性名：最多 256 项 / 64 KiB；值按现有敏感内容检测与显示清洗，属性名提示敏感类型时隐藏值。没有属性来源行号或模式解释，不修改属性。
- 提交树的「对象元数据」可查看完整对象 ID、严格类型（commit/tree/blob/tag）及未压缩字节数，可复制完整标识；不显示对象正文，不进行 revspec 解析。未知对象（例如未获取的 gitlink 目标）返回失败。属性结果可以继续打开对应 blob 的对象元数据。
- 两类查询仅在私有 bare 对象视图执行，取消、15 秒超时、资源监测、上下文复核；不使用网络，不改源仓。需要支持 `check-attr --source` 的 Git，旧版本明确拒绝。
- 使用 Request 49/50、Response 50/51。无生产写入、无 CI 触发。

Linux 本地验证：Rust `fixed_attributes_and_object_metadata_dual_format` 通过（SHA-1/SHA-256、特殊路径、源工作树与 info/attributes 干扰拒绝、敏感值隐藏、四种对象类型、非法/不存在对象和路径、源目录完整快照不变）。Qt 6.8.2 offscreen 实际窗口 `committedAttributesOpenObjectMetadata` 及既有 `bisectDraftNarrowsLinearRangeAndOpensDetail` 均通过（共 4 pass 含初始化/清理；真实本地调试核心）。未验证安装包或远程 CI。
