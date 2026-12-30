// Actual private deletion proof only. No source delete permission.
void MainWindow::queryOrdinaryFileDelete(){
    if(!hasRepo_||active_||repo_.bare())return;
    if(ordinaryFileDeleteBackup_.tree_id()==repo_.tree_id()&&ordinaryFileDeleteBackup_.independently_verified()){showOrdinaryFileDeleteBackup(ordinaryFileDeleteBackup_);return;}
    const auto tree=repo_.tree_id();const auto gen=generation_;QDialog d(this);d.setWindowTitle(tr("删除已跟踪工作文件 · 仅私有预演"));d.resize(850,420);auto *l=column(&d);
    l->addWidget(label(tr("只选择一个当前索引中存在的普通工作文件；原始工作字节和模式必须完全等于当前暂存对象。索引、HEAD、其他路径均不修改。")));
    auto *path=new QLineEdit;path->setObjectName("ordinaryFileDeletePath");path->setPlaceholderText(tr("精确相对路径，例如 src/Task.java"));l->addWidget(path);
    auto *consent=new QCheckBox(tr("明确允许读取所选文件与当前暂存对象的有上限原始字节，以独立重建并验证私人删除预演。"));consent->setObjectName("ordinaryFileDeleteReadConsent");l->addWidget(consent);
    l->addWidget(label(tr("Linux 未提供可验证旧文件身份的原子条件删除能力；为防止外部替换竞争，真实删除未开放。只能独立预演、持久备份和最终复核/取消。")));
    auto *b=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *run=b->addButton(tr("核验并独立预演删除"),QDialogButtonBox::AcceptRole);run->setObjectName("ordinaryFileDeleteReviewRun");run->setEnabled(false);b->button(QDialogButtonBox::Cancel)->setDefault(true);l->addWidget(b);
    auto update=[&]{run->setEnabled(consent->isChecked()&&!path->text().isEmpty());};connect(consent,&QCheckBox::toggled,&d,[&](bool){update();});connect(path,&QLineEdit::textChanged,&d,[&](const QString&){update();});connect(run,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!consent->isChecked()||!hasRepo_||active_||repo_.tree_id()!=tree||generation_!=gen)return;
    ordinaryFileDeleteReview_.Clear();ordinaryFileDeleteBackup_.Clear();leavePreview();pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request req;auto *q=req.mutable_ordinary_file_delete_review();q->set_tree_id(tree);q->set_path_key(utf8(path->text()));q->set_explicitly_read_selected(true);queue({Kind::OrdinaryFileDeleteReview,std::move(req)});
}
void MainWindow::showOrdinaryFileDeleteReview(const gitdock::v1::OrdinaryFileDeleteReview &v){
    const auto width=repo_.object_format()=="sha256"?64u:40u;
    auto valid=[width](const std::string&id){return id.size()==width&&id.find_first_not_of("0123456789abcdef")==std::string::npos;};
    if(!valid(v.index_oid())||!valid(v.head_oid())||v.sha256().size()!=32||v.bytes()>4*1024*1024||(v.mode()!=0644&&v.mode()!=0755)){offline(tr("所选文件预演响应无效"));return;}
    const auto tree=v.query().tree_id();const auto gen=generation_;
    QDialog d(this);d.resize(880,500);d.setWindowTitle(tr("实际私有删除预演通过"));auto *l=column(&d);
    auto *status=label(tr("所选路径：%1\n固定 HEAD：%2\n当前索引对象：%3\n字节：%4，模式：%5\n实际私有文件已删除并由 Git 读回 D；原始索引完整保持，真实工作文件未删除。")
        .arg(qs(v.display_path()),qs(v.head_oid()),qs(v.index_oid())).arg(qulonglong(v.bytes())).arg(QString::number(v.mode(),8)));status->setObjectName("ordinaryFileDeleteReviewStatus");l->addWidget(status);
    auto *vault=new QLineEdit;vault->setObjectName("ordinaryFileDeleteVault");vault->setPlaceholderText(tr("项目外空的 0700 私有持久备份目录"));l->addWidget(vault);
    auto *browse=button(tr("选择备份目录…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&d,[&]{auto p=QFileDialog::getExistingDirectory(&d,tr("选择私有持久备份目录"));if(!p.isEmpty())vault->setText(QFileInfo(p).canonicalFilePath());});
    auto *consent=new QCheckBox(tr("另行授权保存完整原始索引、所选文件原始字节及对象标识；仅用于独立备份读回，不授予真实删除权限。"));consent->setObjectName("ordinaryFileDeleteBackupConsent");l->addWidget(consent);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *run=b->addButton(tr("创建并独立核验备份"),QDialogButtonBox::AcceptRole);run->setObjectName("ordinaryFileDeleteBackupRun");run->setEnabled(false);b->button(QDialogButtonBox::Cancel)->setDefault(true);l->addWidget(b);
    auto update=[&]{run->setEnabled(consent->isChecked()&&!vault->text().isEmpty());};connect(consent,&QCheckBox::toggled,&d,[&](bool){update();});connect(vault,&QLineEdit::textChanged,&d,[&](const QString &){update();});connect(run,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!consent->isChecked()||!hasRepo_||active_||repo_.tree_id()!=tree||generation_!=gen)return;
    gitdock::v1::Request req;auto *q=req.mutable_ordinary_file_delete_backup();q->set_tree_id(tree);q->set_plan_id(v.plan_id());q->set_vault_directory(utf8(vault->text()));q->set_explicitly_create_backup(true);queue({Kind::OrdinaryFileDeleteBackup,std::move(req)});
}
void MainWindow::cancelOrdinaryFileDelete(){
    if(!hasRepo_||active_||ordinaryFileDeleteBackup_.tree_id()!=repo_.tree_id()||!ordinaryFileDeleteBackup_.independently_verified())return;
    gitdock::v1::Request req;auto *q=req.mutable_ordinary_file_delete_cancel();q->set_tree_id(ordinaryFileDeleteBackup_.tree_id());q->set_plan_id(ordinaryFileDeleteBackup_.plan_id());q->set_receipt_digest(ordinaryFileDeleteBackup_.receipt_digest());q->set_explicitly_cancel(true);queue({Kind::OrdinaryFileDeleteCancel,std::move(req)});
}
void MainWindow::showOrdinaryFileDeleteBackup(const gitdock::v1::OrdinaryFileDeleteBackup &v){
    const auto gen=generation_;QDialog d(this);d.resize(860,400);d.setWindowTitle(tr("文件备份与独立删除预演已核验"));auto *l=column(&d);
    auto *status=label(tr("备份目录：%1\n原始索引和文件：%2\n独立核验收据：%3\n从持久备份实际重建暂存对象和普通文件，再删除私人副本并验证 Git D；真实文件始终未删除。")
      .arg(visiblePath(qs(v.vault_directory())),qs(v.backup_relative_path()),qs(v.receipt_relative_path())));status->setObjectName("ordinaryFileDeleteBackupStatus");l->addWidget(status);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *run=b->addButton(tr("重新核对真实所选文件"),QDialogButtonBox::AcceptRole);run->setObjectName("ordinaryFileDeleteRecheckRun");b->button(QDialogButtonBox::Cancel)->setDefault(true);l->addWidget(b);
    connect(run,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    auto accepted=d.exec()==QDialog::Accepted;if(!hasRepo_||active_||repo_.tree_id()!=v.tree_id()||generation_!=gen)return;
    if(!accepted){cancelOrdinaryFileDelete();return;}
    gitdock::v1::Request req;auto *q=req.mutable_ordinary_file_delete_recheck();q->set_tree_id(v.tree_id());q->set_plan_id(v.plan_id());q->set_receipt_digest(v.receipt_digest());q->set_explicitly_recheck(true);queue({Kind::OrdinaryFileDeleteRecheck,std::move(req)});
}
void MainWindow::showOrdinaryFileDeleteRecheck(const gitdock::v1::OrdinaryFileDeleteRecheck &v){
    const auto gen=generation_;QDialog d(this);d.resize(760,350);d.setWindowTitle(tr("最终文件复核 · 无真实删除权限"));auto *l=column(&d);
    auto *status=label(v.source_match()?tr("原始索引、当前所选文件字节、模式和身份均一致。原备份已核验；实际删除仍未开放。"):
        tr("所选文件身份、字节、模式或索引发生变化，原复核失效；保留备份，没有删除步骤。"));status->setObjectName("ordinaryFileDeleteRecheckStatus");l->addWidget(status);
    auto *cancel=button(tr("取消，保留备份"));cancel->setObjectName("ordinaryFileDeleteFinalCancel");cancel->setDefault(true);l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&d,&QDialog::reject);
    d.exec();if(!hasRepo_||active_||repo_.tree_id()!=v.tree_id()||generation_!=gen)return;cancelOrdinaryFileDelete();
}
void MainWindow::showOrdinaryFileDeleteCanceled(const gitdock::v1::OrdinaryFileDeleteCanceled &v){
    ordinaryFileDeleteReview_.Clear();ordinaryFileDeleteBackup_.Clear();
    QMessageBox d(QMessageBox::Information,tr("文件删除预演已取消"),tr("真实工作文件未删除；原备份保留。取消记录：%1").arg(qs(v.cancel_relative_path())),QMessageBox::Close,this);d.setObjectName("ordinaryFileDeleteCanceled");d.setTextFormat(Qt::PlainText);d.exec();
}
