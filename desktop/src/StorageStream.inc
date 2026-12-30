// GD-140/141 restricted compatible streams. Source data stays local;
// explicit output includes selected history/file content unless anonymized.
namespace {
constexpr qsizetype storageStreamLimit=384*1024;
QByteArray readStorageStreamFile(const QString &input){
    if(input.isEmpty()||!QDir::isAbsolutePath(input)||!input.endsWith(".stream",Qt::CaseSensitive))return {};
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
void MainWindow::showStorageStream(const gitdock::v1::StorageStreamResult &stream,quint64 receiptRequest){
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
    status->setObjectName("storageStreamStatus");status->setWordWrap(true);r->addWidget(status);
    auto *write=button(tr("保存历史流（新文件）"));write->setObjectName("storageStreamWrite");r->addWidget(write);write->setEnabled(ok);
#ifdef Q_OS_LINUX
    const auto gen=generation_;
    auto *consent=new QCheckBox(tr("确认仅向所选本机目录新建此已核验历史流"));consent->setObjectName("storageStreamPublishConsent");r->insertWidget(r->count()-1,consent);
    const bool ready=ok&&stream.export_plan_id().size()==32;
    auto update=[&]{write->setEnabled(ready&&consent->isChecked()&&QDir::isAbsolutePath(dir->text())&&QRegularExpression("^[A-Za-z0-9][A-Za-z0-9_-]{0,47}$").match(id->text()).hasMatch());};
    connect(dir,&QLineEdit::textChanged,&dialog,[&]{consent->setChecked(false);update();});connect(id,&QLineEdit::textChanged,&dialog,[&]{consent->setChecked(false);update();});connect(consent,&QCheckBox::toggled,&dialog,[&]{update();});update();
    if(!ready)status->setText(tr("缺少受保护本机输出计划；不允许保存。"));
    connect(write,&QPushButton::clicked,&dialog,[&]{if(write->isEnabled())dialog.accept();});
#else
    Q_UNUSED(receiptRequest);
    connect(write,&QPushButton::clicked,&dialog,[&]{if(!ok||!hasRepo_||repo_.tree_id()!=stream.tree_id())return;
        const auto result=publishMaintenanceFile(dir->text(),id->text(),"gitdock-stream-",".stream",bytes,{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())},storageStreamLimit);
        status->setText(result.message+(result.complete?QString():tr("\n不完整或未核验的产物不得作为有效迁移源；不要自动重试。")));});
#endif
    auto *close=button(tr("关闭"));outer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    const auto answer=dialog.exec();
#ifdef Q_OS_LINUX
    if(answer==QDialog::Accepted&&ready&&consent->isChecked()&&write->isEnabled()&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==stream.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request q;auto *v=q.mutable_storage_stream_publish();v->set_tree_id(stream.tree_id());v->set_export_plan_id(stream.export_plan_id());v->set_destination_path(utf8(QDir(dir->text()).filePath("gitdock-stream-"+id->text()+".stream")));v->set_expected_sha256(stream.sha256());v->set_expected_bytes(bytes.size());v->set_explicitly_publish_local(true);queue({Kind::StorageStreamPublish,std::move(q)});
    }else if(stream.export_plan_id().size()==32)retireScopedReadReceipt(receiptRequest);
#else
    Q_UNUSED(answer);
#endif

}
void MainWindow::prepareStorageStreamImport(){
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();
    QDialog dialog(this);dialog.setWindowTitle(tr("核对历史流（仅独立目标预检）"));auto *l=column(&dialog);
    l->addWidget(label(tr("选择明确可信的本机历史流。仅接受有限单一替代分支的兼容命令子集，最大 384 KiB；不会导入当前仓库。")));
    auto *path=new QLineEdit;path->setObjectName("storageStreamInputPath");l->addWidget(path);
    auto *browse=button(tr("选择历史流…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{auto s=QFileDialog::getOpenFileName(&dialog,tr("选择兼容历史流"),{},tr("历史流 (*.stream)"));if(!s.isEmpty())path->setText(s);});
    auto *target=new QLineEdit;target->setObjectName("storageStreamSelectedTarget");l->addWidget(label(tr("可选：明确选择一个实际空目录，只读核验（不会向该目录导入）")));l->addWidget(target);
    auto *chooseTarget=button(tr("选择迁移目标目录…"));chooseTarget->setObjectName("storageStreamChooseTarget");l->addWidget(chooseTarget);
    connect(chooseTarget,&QPushButton::clicked,&dialog,[&]{const auto selected=QFileDialog::getExistingDirectory(&dialog,tr("选择空迁移目标（只读观察）"));if(!selected.isEmpty())target->setText(selected);});
    auto *readConsent=new QCheckBox(tr("同意读取所选本机流的完整有限字节，并核验实际目标目录；不导入该目录"));readConsent->setObjectName("storageStreamTargetConsent");l->addWidget(readConsent);
    auto *selectedReview=button(tr("核对所选实际目标（只读）"));selectedReview->setObjectName("storageStreamTargetReview");selectedReview->setEnabled(false);l->addWidget(selectedReview);
#ifdef Q_OS_LINUX
    auto update=[&]{selectedReview->setEnabled(readConsent->isChecked()&&!target->text().isEmpty()&&!path->text().isEmpty());};
    connect(path,&QLineEdit::textChanged,&dialog,[&]{readConsent->setChecked(false);update();});connect(target,&QLineEdit::textChanged,&dialog,[&]{readConsent->setChecked(false);update();});connect(readConsent,&QCheckBox::toggled,&dialog,[&]{update();});
#else
    target->setEnabled(false);chooseTarget->setEnabled(false);readConsent->setEnabled(false);l->addWidget(label(tr("当前平台未验证实际目标的无链接物理身份；仍可使用独立生成的空目标预检。")));
#endif
    connect(selectedReview,&QPushButton::clicked,&dialog,[&]{if(selectedReview->isEnabled())dialog.done(2);});
    auto *ok=button(tr("仅核对独立生成的空目标"));ok->setObjectName("storageStreamImportConfirm");l->addWidget(ok);connect(ok,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);
    const auto chosen=dialog.exec();if(!hasRepo_||active_||repo_.tree_id()!=tree)return;
    if(chosen==2&&readConsent->isChecked()&&selectedReview->isEnabled()){
        leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;auto *v=q.mutable_selected_stream_target();v->set_tree_id(tree);v->set_stream_path(utf8(path->text()));v->set_target_directory(utf8(target->text()));v->set_explicitly_read_selected(true);queue({Kind::SelectedStreamTarget,std::move(q)});return;
    }
    if(chosen!=QDialog::Accepted)return;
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
    l->addWidget(label(tr("本次仅核对独立生成的空仓库；真实目录可另行明确选择只读核对，不提供强制分支覆盖。更换输入须重新预检。")));
    auto *again=button(tr("重选历史流"));l->addWidget(again);connect(again,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&repo_.tree_id()==result.tree_id())prepareStorageStreamImport();
}

void MainWindow::showSelectedStreamTarget(const gitdock::v1::SelectedStreamTargetReview &review){
    using namespace gitdock::v1;const auto &q=review.selection();const auto target=review.target_state();
    const bool ready=q.explicitly_read_selected()&&target==MIGRATION_PATH_STATE_EMPTY&&review.independently_verified()&&review.selected_target_rechecked()&&!review.execution_allowed()&&QRegularExpression("^[0-9a-f]{64}$").match(qs(review.observation_id())).hasMatch()&&QRegularExpression("^[0-9a-f]{64}$").match(qs(review.stream_sha256())).hasMatch()&&review.stream_bytes()>0&&review.stream_bytes()<=384*1024&&review.commits()>0&&fullStorageOid(qs(review.private_tip()),repo_.object_format()=="sha256"?64:40);
    QDialog d(this);d.setWindowTitle(tr("GD-141 · 所选实际迁移目标核对（只读）"));d.resize(880,540);auto *l=column(&d);
    l->addWidget(label(tr("存储与传输 / 所选文件与实际空目录"),"section"));
    for(const auto &line:{tr("所选输入：%1").arg(visiblePath(qs(q.stream_path()))),tr("所选目标：%1").arg(visiblePath(qs(q.target_directory())))}){auto *text=label(line);text->setTextFormat(Qt::PlainText);text->setToolTip(line);l->addWidget(text);}
    QString state=tr("未通过安全核验；不可依赖");switch(target){case MIGRATION_PATH_STATE_NONEMPTY:state=tr("实际目录非空；禁止覆盖");break;case MIGRATION_PATH_STATE_OVERLAP:state=tr("与当前仓库或输入重叠；禁止使用");break;case MIGRATION_PATH_STATE_MISSING:state=tr("目录不存在；不会创建");break;case MIGRATION_PATH_STATE_INACCESSIBLE:state=tr("目录不可访问；不能判断为空");break;case MIGRATION_PATH_STATE_UNSAFE:state=tr("目录链接、挂载或仓库边界不安全；未核验");break;default:break;}
    auto *status=label(ready?tr("所选目录确认为空且身份再次核验；输入在独立私有空仓库实际读回通过。没有导入所选目录；不代表写入授权。\nSHA-256: %1 · %2 字节").arg(qs(review.stream_sha256())).arg(review.stream_bytes()):state);status->setObjectName("storageSelectedTargetStatus");status->setTextFormat(Qt::PlainText);l->addWidget(status);
    if(ready){auto *details=label(tr("私有预计引用：%1\n实际私有读回：%2\n提交数 %3，blob 记录 %4\n预检标识：%5").arg(qs(review.synthetic_ref()),qs(review.private_tip())).arg(review.commits()).arg(review.blobs()).arg(qs(review.observation_id())));details->setTextFormat(Qt::PlainText);details->setObjectName("storageSelectedTargetDetails");l->addWidget(details);}
    l->addWidget(label(tr("任何输入、所选目录身份或状态变化均使原预检失效。仅重新核对，不启动正式导入或覆盖分支。")));l->addStretch();
    auto *recheck=button(tr("重新核对原选择（不导入）"));recheck->setObjectName("storageSelectedTargetRecheck");recheck->setEnabled(ready);l->addWidget(recheck);connect(recheck,&QPushButton::clicked,&d,[&]{if(recheck->isEnabled())d.done(2);});
    auto *choose=button(tr("重新选择输入和目标…"));choose->setObjectName("storageSelectedTargetChoose");l->addWidget(choose);connect(choose,&QPushButton::clicked,&d,[&]{d.done(3);});auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;const auto answer=d.exec();if(!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=q.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(answer==2&&ready){Request request;*request.mutable_selected_stream_target()=q;request.mutable_selected_stream_target()->set_expected_observation_id(review.observation_id());queue({Kind::SelectedStreamTarget,std::move(request)});}
    if(answer==3)prepareStorageStreamImport();
}

void MainWindow::showSelectedStreamTargetStale(const gitdock::v1::SelectedStreamTargetQuery &q){
    const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("GD-141 · 原迁移预检已失效"));d.resize(880,500);auto *l=column(&d);
    auto *status=label(tr("旧预检已失效：所选输入或目标无法再次核验，可能已变化或不可读取。禁止沿用原预检；没有导入对象、更新引用或自动重试。"));
    status->setObjectName("storageSelectedTargetStaleStatus");status->setTextFormat(Qt::PlainText);status->setWordWrap(true);l->addWidget(status);
    for(const auto &line:{tr("原输入：%1").arg(visiblePath(qs(q.stream_path()))),tr("原目标：%1").arg(visiblePath(qs(q.target_directory())))}){auto *path=label(line);path->setTextFormat(Qt::PlainText);path->setWordWrap(true);path->setToolTip(line);l->addWidget(path);}
    auto *old=button(tr("继续使用旧预检（禁止）"));old->setObjectName("storageSelectedTargetStaleBlocked");old->setEnabled(false);l->addWidget(old);l->addStretch();
    auto *choose=button(tr("重新选择输入和目标…"));choose->setObjectName("storageSelectedTargetStaleChoose");l->addWidget(choose);connect(choose,&QPushButton::clicked,&d,&QDialog::accept);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()==QDialog::Accepted&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==q.tree_id()&&pages_->currentWidget()==historyPage_)prepareStorageStreamImport();
}
