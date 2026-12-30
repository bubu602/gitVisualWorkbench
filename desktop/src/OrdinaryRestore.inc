// GD026 missing-only recovery, never overwrite existing working files.
void MainWindow::queryOrdinaryRestore(bool fresh){
    if(!hasRepo_||active_||repo_.bare())return;
    if(!fresh&&ordinaryRestoreReview_.tree_id()==repo_.tree_id()&&!ordinaryRestoreReview_.plan_id().empty()){
        if(ordinaryRestoreConfirmed_){queryOrdinaryRestoreStatus();return;}
        if(ordinaryRestoreBackup_.independently_verified()){showOrdinaryRestoreBackup(ordinaryRestoreBackup_);return;}
        showOrdinaryRestoreReview(ordinaryRestoreReview_);return;
    }
    const auto tree=repo_.tree_id();QDialog dialog(this);dialog.setWindowTitle(tr("恢复缺失文件 · 受限普通仓库事务"));dialog.resize(750,360);auto *l=column(&dialog);
    auto *path=new QLineEdit;path->setObjectName("ordinaryRestorePath");path->setPlaceholderText(tr("精确普通跟踪文件相对路径，例如 src/Task.java"));l->addWidget(label(tr("只选择一个缺失的已跟踪文件；不覆盖任何已有路径。")));l->addWidget(path);
    auto *consent=new QCheckBox(tr("明确允许核对此精确路径缺失及当前索引中的原始对象"));consent->setObjectName("ordinaryRestoreRawConsent");l->addWidget(consent);
    l->addWidget(label(tr("仅受支持 Linux 安装、构建固定的 Git、直接普通仓库、严格配置/属性且仅缺失路径。不是通用 Git 状态结论。候选仅在私有仓库构建；还须另选持久备份并最终确认才可原子创建缺失文件。")));
    auto *run=button(tr("只读复核并构建私有候选"));run->setObjectName("ordinaryRestoreReviewRun");run->setEnabled(false);l->addWidget(run);
    auto update=[&]{run->setEnabled(consent->isChecked()&&!path->text().isEmpty());};
    connect(consent,&QCheckBox::toggled,&dialog,[&](bool){update();});connect(path,&QLineEdit::textChanged,&dialog,[&](const QString &){update();});connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||!consent->isChecked())return;
    ordinaryRestoreReview_.Clear();ordinaryRestoreBackup_.Clear();ordinaryRestoreConfirmed_=false;
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;auto *v=q.mutable_ordinary_restore_review();v->set_tree_id(tree);auto b=path->text().toUtf8();v->set_path_key(b.constData(),size_t(b.size()));v->set_explicitly_read_selected(true);queue({Kind::OrdinaryRestoreReview,std::move(q)});
}
void MainWindow::showOrdinaryRestoreReview(const gitdock::v1::OrdinaryRestoreReview &review){
    QDialog dialog(this);dialog.setWindowTitle(tr("恢复缺失文件 · 实际私有恢复候选"));dialog.resize(860,430);auto *l=column(&dialog);
    auto *status=label(tr("路径：%1\n固定 HEAD：%2\n索引对象：%3\n实际索引项：%4 → %5；完整原始索引保持。\n目标缺失；恢复字节来自当前索引对象。未执行。")
      .arg(qs(review.display_path()),qs(review.head_oid()),qs(review.index_oid())).arg(review.entries_before()).arg(review.entries_after()));
    status->setObjectName("ordinaryRestoreReviewStatus");l->addWidget(status);
    l->addWidget(label(tr("实际选中索引对象已经独立核验。普通项目尚未写入；已有工作文件、索引、引用和对象不修改。")));
    auto *vault=new QLineEdit;vault->setObjectName("ordinaryRestoreVault");vault->setPlaceholderText(tr("另选空的 0700 私有备份目录（持久存储，项目外部）"));l->addWidget(vault);
    auto *browse=button(tr("选择备份目录…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{auto p=QFileDialog::getExistingDirectory(&dialog,tr("选择空的私有持久备份目录"));if(!p.isEmpty())vault->setText(p);});
    auto *consent=new QCheckBox(tr("授权再次只读核对所选文件并在此目录创建独立持久备份"));consent->setObjectName("ordinaryRestoreBackupConsent");l->addWidget(consent);
    QString action;
    auto *backup=button(tr("创建并独立核验备份"));backup->setObjectName("ordinaryRestoreBackupRun");backup->setEnabled(false);l->addWidget(backup);
    auto update=[&]{backup->setEnabled(consent->isChecked()&&!vault->text().isEmpty());};
    connect(vault,&QLineEdit::textChanged,&dialog,[&](const QString &){update();});connect(consent,&QCheckBox::toggled,&dialog,[&](bool){update();});connect(backup,&QPushButton::clicked,&dialog,[&]{action="backup";dialog.accept();});
    auto *newReview=button(tr("更换所选路径"));l->addWidget(newReview);connect(newReview,&QPushButton::clicked,&dialog,[&]{action="new";dialog.accept();});
    auto *close=button(tr("取消/返回"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=review.tree_id())return;
    if(action=="new"){queryOrdinaryRestore(true);return;}
    if(action=="backup"&&consent->isChecked()){
        gitdock::v1::Request q;auto *v=q.mutable_ordinary_restore_backup();v->set_tree_id(review.tree_id());v->set_plan_id(review.plan_id());v->set_vault_directory(utf8(vault->text()));v->set_explicitly_create_backup(true);v->set_explicitly_recheck_selected(true);queue({Kind::OrdinaryRestoreBackup,std::move(q)});
    }
}
void MainWindow::showOrdinaryRestoreBackup(const gitdock::v1::OrdinaryRestoreBackup &backup){
    QDialog dialog(this);dialog.setWindowTitle(tr("恢复缺失文件 · 持久备份核验与最终确认"));dialog.resize(890,470);auto *l=column(&dialog);
    auto *status=label(tr("目标：%1\n备份目录：%2\n完整原始索引、目标缺失和恢复对象备份：%3\n事务收据：%4\n独立原始索引解析与文件读回：已验证")
      .arg(qs(ordinaryRestoreReview_.display_path()),visiblePath(qs(backup.vault_directory())),qs(backup.backup_relative_path()),qs(backup.receipt_relative_path())));
    status->setObjectName("ordinaryRestoreBackupStatus");l->addWidget(status);
    l->addWidget(label(tr("最终确认才会在持有索引和原生 HEAD/分支验证锁时，原子创建唯一缺失路径，已有目标绝不替换。完整索引保持；无强制、无提交、无网络、无其他路径变化。若证据变化或结果未知，不重试。")));
    auto *consent=new QCheckBox(tr("确认只恢复此缺失文件，并再次授权缺失状态与索引核对"));consent->setObjectName("ordinaryRestoreFinalConsent");l->addWidget(consent);
    auto *run=button(tr("最终确认恢复缺失文件"));run->setObjectName("ordinaryRestoreConfirmRun");run->setEnabled(false);l->addWidget(run);
    connect(consent,&QCheckBox::toggled,run,&QPushButton::setEnabled);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("取消（保留已创建备份）"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=backup.tree_id()||!consent->isChecked()||ordinaryRestoreConfirmed_)return;
    QMessageBox final(QMessageBox::Warning,tr("确认实际创建缺失文件"),tr("仅由当前索引对象创建所选缺失工作文件。绝不覆盖现有路径；取消不写入。"),QMessageBox::Yes|QMessageBox::Cancel,this);
    final.setObjectName("ordinaryRestoreFinalConfirm");final.setDefaultButton(QMessageBox::Cancel);
    if(final.exec()!=QMessageBox::Yes||!hasRepo_||active_||repo_.tree_id()!=backup.tree_id())return;
    ordinaryRestoreConfirmed_=true;gitdock::v1::Request q;auto *v=q.mutable_ordinary_restore_confirm();v->set_tree_id(backup.tree_id());v->set_plan_id(backup.plan_id());
    v->set_receipt_digest(backup.receipt_digest());v->set_challenge(backup.challenge());v->set_explicitly_confirmed(true);v->set_explicitly_recheck_selected(true);queue({Kind::OrdinaryRestoreConfirm,std::move(q)});
}
void MainWindow::queryOrdinaryRestoreStatus(){
    if(!hasRepo_||active_||ordinaryRestoreReview_.tree_id()!=repo_.tree_id()||ordinaryRestoreReview_.plan_id().empty())return;
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;auto *v=q.mutable_ordinary_restore_status();v->set_tree_id(repo_.tree_id());v->set_plan_id(ordinaryRestoreReview_.plan_id());queue({Kind::OrdinaryRestoreStatus,std::move(q)});
}
void MainWindow::showOrdinaryRestoreStatus(const gitdock::v1::OrdinaryRestoreStatus &status){
    using namespace gitdock::v1;
    QDialog dialog(this);dialog.setWindowTitle(tr("恢复缺失文件 · 事务结果"));dialog.resize(760,350);auto *l=column(&dialog);
    auto *result=label(tr("%1\n持久备份：%2；发布读回：%3；缺失文件恢复：%4")
        .arg(qs(status.message()),status.durable_backup_verified()?tr("已核验"):tr("未核验"),status.readback_verified()?tr("已核验"):tr("未证实"),
             status.working_file_restored()?tr("已核验"):tr("未证实")));
    result->setObjectName("ordinaryRestoreResult");l->addWidget(result);
    if(status.phase()==ORDINARY_RESTORE_PHASE_COMPLETED&&status.readback_verified())l->addWidget(label(tr("实际文件已恢复且原始索引未变；刷新普通仓库工作区查看结果。未自动提交。")));
    else l->addWidget(label(tr("如果结果未证实，须人工核对当前仓库和持久备份；没有重放入口。")));
    QString action;
    auto *refresh=button(tr("核对已记录结果"));l->addWidget(refresh);connect(refresh,&QPushButton::clicked,&dialog,[&]{action="status";dialog.accept();});
    auto *newReview=button(tr("新的独立只读复核"));l->addWidget(newReview);connect(newReview,&QPushButton::clicked,&dialog,[&]{action="new";dialog.accept();});
    auto *close=button(tr("关闭"));close->setObjectName("ordinaryRestoreClose");l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=status.tree_id())return;
    if(action=="status")queryOrdinaryRestoreStatus();else if(action=="new")queryOrdinaryRestore(true);
}
