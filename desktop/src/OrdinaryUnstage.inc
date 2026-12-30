// GD002 actual narrowly authorized ordinary index-only transaction.
void MainWindow::queryOrdinaryUnstage(bool fresh){
    if(!hasRepo_||active_||repo_.bare())return;
    if(!fresh&&ordinaryUnstageReview_.tree_id()==repo_.tree_id()&&!ordinaryUnstageReview_.plan_id().empty()){
        if(ordinaryUnstageConfirmed_){queryOrdinaryUnstageStatus();return;}
        if(ordinaryUnstageBackup_.independently_verified()){showOrdinaryUnstageBackup(ordinaryUnstageBackup_);return;}
        showOrdinaryUnstageReview(ordinaryUnstageReview_);return;
    }
    const auto tree=repo_.tree_id();QDialog dialog(this);dialog.setWindowTitle(tr("取消暂存 · 受限普通仓库事务"));dialog.resize(750,360);auto *l=column(&dialog);
    auto *path=new QLineEdit;path->setObjectName("ordinaryUnstagePath");path->setPlaceholderText(tr("精确普通跟踪文件相对路径，例如 src/Task.java"));l->addWidget(label(tr("只选择一个已有 HEAD 的已暂存普通文件；不会改变工作文件。")));l->addWidget(path);
    auto *consent=new QCheckBox(tr("明确允许读取此精确路径的有上限原始字节以核对固定 HEAD、索引和独立工作文件"));consent->setObjectName("ordinaryUnstageRawConsent");l->addWidget(consent);
    l->addWidget(label(tr("仅受支持 Linux 安装、构建固定的 Git、直接普通仓库、严格配置/属性与现有常规 HEAD/索引文件模式。不是通用 Git 状态结论。候选仅在私有索引构建；还须另选持久备份并最终确认才可写入索引。")));
    auto *run=button(tr("只读复核并构建私有候选"));run->setObjectName("ordinaryUnstageReviewRun");run->setEnabled(false);l->addWidget(run);
    auto update=[&]{run->setEnabled(consent->isChecked()&&!path->text().isEmpty());};
    connect(consent,&QCheckBox::toggled,&dialog,[&](bool){update();});connect(path,&QLineEdit::textChanged,&dialog,[&](const QString &){update();});connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||!consent->isChecked())return;
    ordinaryUnstageReview_.Clear();ordinaryUnstageBackup_.Clear();ordinaryUnstageConfirmed_=false;
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;auto *v=q.mutable_ordinary_unstage_review();v->set_tree_id(tree);auto b=path->text().toUtf8();v->set_path_key(b.constData(),size_t(b.size()));v->set_explicitly_read_selected(true);queue({Kind::OrdinaryUnstageReview,std::move(q)});
}
void MainWindow::showOrdinaryUnstageReview(const gitdock::v1::OrdinaryUnstageReview &review){
    QDialog dialog(this);dialog.setWindowTitle(tr("取消暂存 · 实际私有索引候选"));dialog.resize(860,430);auto *l=column(&dialog);
    auto *status=label(tr("路径：%1\n固定 HEAD：%2\n当前暂存 blob：%3\n目标 HEAD blob：%4\n实际索引项：%5 → %6；其余原始索引记录已核对。\n独立工作编辑：%7；尚未执行。")
      .arg(qs(review.display_path()),qs(review.head_oid()),qs(review.index_oid()),qs(review.candidate_oid())).arg(review.entries_before()).arg(review.entries_after()).arg(review.independent_working_edits()?tr("有，保留"):tr("与旧暂存字节相同")));
    status->setObjectName("ordinaryUnstageReviewStatus");l->addWidget(status);
    l->addWidget(label(tr("实际 Git update-index 仅在独立私有索引运行，选定项指向已存在且已核对的 HEAD blob。仅一个完整文件，不支持任意逐行/全体取消暂存。普通项目尚未写入。")));
    auto *vault=new QLineEdit;vault->setObjectName("ordinaryUnstageVault");vault->setPlaceholderText(tr("另选空的 0700 私有备份目录（持久存储，项目外部）"));l->addWidget(vault);
    auto *browse=button(tr("选择备份目录…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{auto p=QFileDialog::getExistingDirectory(&dialog,tr("选择空的私有持久备份目录"));if(!p.isEmpty())vault->setText(p);});
    auto *consent=new QCheckBox(tr("授权再次只读核对所选文件并在此目录创建独立持久备份"));consent->setObjectName("ordinaryUnstageBackupConsent");l->addWidget(consent);
    QString action;
    auto *backup=button(tr("创建并独立核验备份"));backup->setObjectName("ordinaryUnstageBackupRun");backup->setEnabled(false);l->addWidget(backup);
    auto update=[&]{backup->setEnabled(consent->isChecked()&&!vault->text().isEmpty());};
    connect(vault,&QLineEdit::textChanged,&dialog,[&](const QString &){update();});connect(consent,&QCheckBox::toggled,&dialog,[&](bool){update();});connect(backup,&QPushButton::clicked,&dialog,[&]{action="backup";dialog.accept();});
    auto *newReview=button(tr("更换所选路径"));l->addWidget(newReview);connect(newReview,&QPushButton::clicked,&dialog,[&]{action="new";dialog.accept();});
    auto *close=button(tr("取消/返回"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=review.tree_id())return;
    if(action=="new"){queryOrdinaryUnstage(true);return;}
    if(action=="backup"&&consent->isChecked()){
        gitdock::v1::Request q;auto *v=q.mutable_ordinary_unstage_backup();v->set_tree_id(review.tree_id());v->set_plan_id(review.plan_id());v->set_vault_directory(utf8(vault->text()));v->set_explicitly_create_backup(true);v->set_explicitly_recheck_selected(true);queue({Kind::OrdinaryUnstageBackup,std::move(q)});
    }
}
void MainWindow::showOrdinaryUnstageBackup(const gitdock::v1::OrdinaryUnstageBackup &backup){
    QDialog dialog(this);dialog.setWindowTitle(tr("取消暂存 · 持久备份核验与最终确认"));dialog.resize(890,470);auto *l=column(&dialog);
    auto *status=label(tr("目标：%1\n备份目录：%2\n完整原始索引、旧暂存 blob 与所选工作文件备份：%3\n事务收据：%4\n独立原始索引解析与文件读回：已验证")
      .arg(qs(ordinaryUnstageReview_.display_path()),visiblePath(qs(backup.vault_directory())),qs(backup.backup_relative_path()),qs(backup.receipt_relative_path())));
    status->setObjectName("ordinaryUnstageBackupStatus");l->addWidget(status);
    l->addWidget(label(tr("最终确认才会在持有索引锁和原生 HEAD/分支验证锁时，以完整已验证候选替换索引。所选工作文件保持；无强制、无提交、无网络、无其他路径变化。若证据变化或结果未知，不重试。")));
    auto *consent=new QCheckBox(tr("确认只取消暂存该文件，并再次授权原始字节/索引核对"));consent->setObjectName("ordinaryUnstageFinalConsent");l->addWidget(consent);
    auto *run=button(tr("最终确认取消暂存"));run->setObjectName("ordinaryUnstageConfirmRun");run->setEnabled(false);l->addWidget(run);
    connect(consent,&QCheckBox::toggled,run,&QPushButton::setEnabled);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("取消（保留已创建备份）"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=backup.tree_id()||!consent->isChecked()||ordinaryUnstageConfirmed_)return;
    QMessageBox final(QMessageBox::Warning,tr("确认实际索引修改"),tr("只将所选普通仓库索引项的内容恢复为已核对的固定 HEAD blob，保留本地工作文件和其他暂存项。取消不写入。"),QMessageBox::Yes|QMessageBox::Cancel,this);
    final.setObjectName("ordinaryUnstageFinalConfirm");final.setDefaultButton(QMessageBox::Cancel);
    if(final.exec()!=QMessageBox::Yes||!hasRepo_||active_||repo_.tree_id()!=backup.tree_id())return;
    ordinaryUnstageConfirmed_=true;gitdock::v1::Request q;auto *v=q.mutable_ordinary_unstage_confirm();v->set_tree_id(backup.tree_id());v->set_plan_id(backup.plan_id());
    v->set_receipt_digest(backup.receipt_digest());v->set_challenge(backup.challenge());v->set_explicitly_confirmed(true);v->set_explicitly_recheck_selected(true);queue({Kind::OrdinaryUnstageConfirm,std::move(q)});
}
void MainWindow::queryOrdinaryUnstageStatus(){
    if(!hasRepo_||active_||ordinaryUnstageReview_.tree_id()!=repo_.tree_id()||ordinaryUnstageReview_.plan_id().empty())return;
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;auto *v=q.mutable_ordinary_unstage_status();v->set_tree_id(repo_.tree_id());v->set_plan_id(ordinaryUnstageReview_.plan_id());queue({Kind::OrdinaryUnstageStatus,std::move(q)});
}
void MainWindow::showOrdinaryUnstageStatus(const gitdock::v1::OrdinaryUnstageStatus &status){
    using namespace gitdock::v1;
    QDialog dialog(this);dialog.setWindowTitle(tr("取消暂存 · 事务结果"));dialog.resize(760,350);auto *l=column(&dialog);
    auto *result=label(tr("%1\n持久备份：%2；发布读回：%3；工作文件保留：%4")
        .arg(qs(status.message()),status.durable_backup_verified()?tr("已核验"):tr("未核验"),status.readback_verified()?tr("已核验"):tr("未证实"),
             status.working_file_retained()?tr("已核验"):tr("未证实")));
    result->setObjectName("ordinaryUnstageResult");l->addWidget(result);
    if(status.phase()==ORDINARY_UNSTAGE_PHASE_COMPLETED&&status.readback_verified())l->addWidget(label(tr("实际所选索引项已回到固定 HEAD blob；工作内容不变，未自动提交。")));
    else l->addWidget(label(tr("如果结果未证实，须人工核对当前仓库和持久备份；没有重放入口。")));
    QString action;
    auto *refresh=button(tr("核对已记录结果"));l->addWidget(refresh);connect(refresh,&QPushButton::clicked,&dialog,[&]{action="status";dialog.accept();});
    auto *newReview=button(tr("新的独立只读复核"));l->addWidget(newReview);connect(newReview,&QPushButton::clicked,&dialog,[&]{action="new";dialog.accept();});
    auto *close=button(tr("关闭"));close->setObjectName("ordinaryUnstageClose");l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=status.tree_id())return;
    if(action=="status")queryOrdinaryUnstageStatus();else if(action=="new")queryOrdinaryUnstage(true);
}
