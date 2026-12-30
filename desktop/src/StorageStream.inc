// GD-140/141 restricted compatible streams. Source data stays local;
// explicit output includes selected history/file content unless anonymized.
namespace {
constexpr qsizetype storageStreamLimit=384*1024;
QByteArray readStorageStreamFile(const QString &input){
    if(input.isEmpty()||!QDir::isAbsolutePath(input))return {};
    QFileInfo info(input);if(!info.isFile()||info.isSymLink()||info.size()<13||info.size()>storageStreamLimit)return {};
    const auto canonical=info.canonicalFilePath();if(canonical.isEmpty())return {};
    QFile file(canonical);if(!file.open(QIODevice::ReadOnly)||file.read(13)!="feature done\n"||!file.seek(0))return {};
    const auto bytes=file.read(storageStreamLimit+1);
    if(bytes.size()!=info.size()||bytes.size()>storageStreamLimit||QFileInfo(input).canonicalFilePath()!=canonical||QFileInfo(input).size()!=info.size())return {};
    return bytes;
}
}
void MainWindow::prepareStorageStream(){
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();
    QDialog dialog(this);dialog.setWindowTitle(tr("导出单一提交历史流（本地）"));auto *l=column(&dialog);
    l->addWidget(label(tr("明确选择完整提交标识，导出该提交可达历史与文件内容。未提交工作区编辑不在流中。使用独立副本中的安全替代分支名。")));
    auto *oid=new QLineEdit(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_);oid->setObjectName("storageStreamOid");l->addWidget(oid);
    auto *anonymous=new QCheckBox(tr("匿名化导出（Git 匿名化，不代表可直接安全分享）"));anonymous->setObjectName("storageStreamAnonymous");l->addWidget(anonymous);
    l->addWidget(label(tr("未匿名化的流可能包含实际文件内容、作者及提交消息；仅在明确选择本机输出时保存，不上传或分享。")));
    auto *run=button(tr("生成并独立校验"));run->setObjectName("storageStreamGenerate");l->addWidget(run);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree)return;
    const int len=repo_.object_format()=="sha256"?64:40;
    if(!fullStorageOid(oid->text(),len)){setStatus(tr("请提供完整小写提交对象标识"));return;}
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;auto *v=q.mutable_storage_stream();v->set_tree_id(tree);v->set_commit_oid(utf8(oid->text()));v->set_anonymize(anonymous->isChecked());queue({Kind::StorageStream,std::move(q)});
}
void MainWindow::showStorageStream(const gitdock::v1::StorageStreamResult &stream){
    const QByteArray bytes(stream.stream().data(),qsizetype(stream.stream().size()));
    const bool ok=!bytes.isEmpty()&&bytes.size()<=storageStreamLimit&&maintenanceDigest(bytes)==qs(stream.sha256());
    QDialog dialog(this);dialog.setWindowTitle(tr("导出历史流（本地）"));dialog.resize(920,490);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("存储与传输 / GD-140"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,2);auto *l=column(left);
    l->addWidget(label(tr("目标提交：%1").arg(qs(stream.commit_oid()))));
    l->addWidget(label(stream.anonymize()?tr("匿名化模式（不保证消除所有敏感元数据）"):tr("保留实际历史、作者、文件内容；请勿无审查分享。")));
    l->addWidget(label(tr("输出目录")));auto *dir=new QLineEdit;dir->setObjectName("storageStreamDirectory");l->addWidget(dir);
    auto *browse=button(tr("选择目录…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{auto s=QFileDialog::getExistingDirectory(&dialog,tr("选择历史流输出目录"));if(!s.isEmpty())dir->setText(s);});
    l->addWidget(label(tr("文件标识")));auto *id=new QLineEdit("history");id->setObjectName("storageStreamId");l->addWidget(id);l->addStretch();
    auto *right=new QWidget;body->addWidget(right,3);auto *r=column(right);r->addWidget(label(tr("独立导入读回 / 内容"),"section"));
    r->addWidget(label(tr("替代分支：%1\n私有读回提交：%2\n实际提交数：%3；blob 记录：%4；原始流 %5 字节").arg(qs(stream.synthetic_ref()),qs(stream.private_tip())).arg(stream.commits()).arg(stream.blobs()).arg(bytes.size())));
    auto *status=label(ok?tr("已在独立空目标完成格式受限与实际读回校验；尚未公布本机文件。"):tr("流摘要校验失败，禁止输出。"));
    status->setObjectName("storageStreamStatus");r->addWidget(status);
    auto *write=button(tr("保存历史流（新文件）"));write->setObjectName("storageStreamWrite");r->addWidget(write);write->setEnabled(ok);
    connect(write,&QPushButton::clicked,&dialog,[&]{if(!ok||!hasRepo_||repo_.tree_id()!=stream.tree_id())return;
        status->setText(publishMaintenanceFile(dir->text(),id->text(),"gitdock-stream-",".stream",bytes,{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())},storageStreamLimit).message);});
    auto *close=button(tr("关闭"));outer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
}
void MainWindow::prepareStorageStreamImport(){
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();
    QDialog dialog(this);dialog.setWindowTitle(tr("核对历史流（仅独立目标预检）"));auto *l=column(&dialog);
    l->addWidget(label(tr("选择明确可信的本机历史流。仅接受有限单一替代分支的兼容命令子集，最大 384 KiB；不会导入当前仓库。")));
    auto *path=new QLineEdit;path->setObjectName("storageStreamInputPath");l->addWidget(path);
    auto *browse=button(tr("选择历史流…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{auto s=QFileDialog::getOpenFileName(&dialog,tr("选择兼容历史流"),{},tr("历史流 (*.stream)"));if(!s.isEmpty())path->setText(s);});
    auto *ok=button(tr("核对独立空目标"));ok->setObjectName("storageStreamImportConfirm");l->addWidget(ok);connect(ok,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree)return;
    auto bytes=readStorageStreamFile(path->text());if(bytes.isEmpty()){setStatus(tr("输入文件不可读、超限、发生变化或不是兼容历史流；未启动预检。"));return;}
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;auto *v=q.mutable_storage_stream_import();v->set_tree_id(tree);v->set_stream(bytes.constData(),size_t(bytes.size()));queue({Kind::StorageStreamImport,std::move(q)});
}
void MainWindow::showStorageStreamImport(const gitdock::v1::StorageStreamImportResult &result,const gitdock::v1::StorageStreamInput &input){
    const QByteArray bytes(input.stream().data(),qsizetype(input.stream().size()));const bool valid=result.verified()&&maintenanceDigest(bytes)==qs(result.sha256());
    QDialog dialog(this);dialog.setWindowTitle(tr("导入历史流（仅独立目标预检）"));dialog.resize(800,450);auto *l=column(&dialog);
    l->addWidget(label(tr("存储与传输 / GD-141"),"section"));
    auto *status=label(valid?tr("受限语法与实际独立空目标读回校验通过；没有导入当前仓库或覆盖引用。"):tr("预检失败；不允许正式导入。"));status->setObjectName("storageStreamImportStatus");l->addWidget(status);
    l->addWidget(label(tr("输入摘要：%1").arg(qs(result.sha256()))));
    l->addWidget(label(tr("私有目标分支：%1\n私有读回提交：%2\n实际提交数：%3；blob 记录：%4").arg(qs(result.synthetic_ref()),qs(result.private_tip())).arg(result.commits()).arg(result.blobs())));
    l->addWidget(label(tr("目标始终为独立空仓库，不提供真实目标目录或强制分支覆盖选项。更换输入须重新预检。")));
    auto *again=button(tr("重选历史流"));l->addWidget(again);connect(again,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&repo_.tree_id()==result.tree_id())prepareStorageStreamImport();
}
