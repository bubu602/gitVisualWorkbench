void MainWindow::showResetRehearsal(const gitdock::v1::ResetRehearsalQuery &q,const gitdock::v1::ResetRehearsalResult &r){
    const auto width=repo_.object_format()=="sha256"?64u:40u;auto hex=[](const std::string &id,unsigned len){return id.size()==len&&id.find_first_not_of("0123456789abcdef")==std::string::npos;};
    if(!r.has_query()||r.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||q.head_oid()!=repo_.head_oid()||!hex(r.lease(),64)||!hex(r.manifest_digest(),64)||!r.archive_verified()||!r.independent_restore_verified()||r.private_reset_verified()!=q.rehearse()||r.second_restore_verified()!=q.rehearse()||r.paths_size()>64||r.index_entries()>64||r.worktree_entries()>64||(q.rehearse()&&r.lease()!=q.expected_lease())){offline(tr("备份预演结果与固定请求不一致"));return;}
    QSet<QString> seen;for(const auto &p:r.paths()){
        if(p.path_key().empty()||p.path_key().size()>100||seen.contains(qs(p.path_key()))||(!p.before_index_oid().empty()&&!hex(p.before_index_oid(),width))||(!p.target_index_oid().empty()&&!hex(p.target_index_oid(),width))||(!p.before_worktree_digest().empty()&&!hex(p.before_worktree_digest(),64))||(!p.after_worktree_digest().empty()&&!hex(p.after_worktree_digest(),64))){offline(tr("备份路径或摘要响应不一致"));return;}seen.insert(qs(p.path_key()));
    }
    if(pages_->currentWidget()!=historyPage_||detailOid_!=qs(q.target_oid()))return;const auto gen=generation_;
    QDialog d(this);d.resize(1040,660);d.setWindowTitle(q.rehearse()?tr("私有重置与再次恢复核对"):tr("私有备份独立核验"));auto *l=column(&d);
    l->addWidget(label(tr("源 HEAD：%1\n目标：%2\n备份清单：%3\n校验：归档内容与独立恢复通过；%4。").arg(qs(q.head_oid()),qs(q.target_oid()),qs(r.manifest_digest()),q.rehearse()?tr("私有硬重置和再次独立恢复通过"):tr("尚未执行硬重置预演"))));
    l->addWidget(label(tr("仅支持有限的普通 Unix 根目录文件，不覆盖复杂目录、链接、Windows 模式或应用过滤器。当前预演归档和恢复目录为临时私有副本，退出后不保留；如需保留已校验新备份，另选“持久化新备份”。两者均不授予生产重置权限。")));
    auto *t=new QTableWidget(r.paths_size(),5,&d);t->setObjectName("resetRehearsalRows");t->setHorizontalHeaderLabels({tr("文件"),tr("旧暂存对象"),tr("旧工作区 SHA256"),tr("目标暂存对象"),tr("预演后工作区 SHA256")});t->setEditTriggers(QAbstractItemView::NoEditTriggers);t->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);l->addWidget(t,1);
    for(int i=0;i<r.paths_size();++i){const auto &p=r.paths(i);const QStringList row={qs(p.path_key()),qs(p.before_index_oid()),qs(p.before_worktree_digest()),qs(p.target_index_oid()),qs(p.after_worktree_digest())};for(int j=0;j<5;++j)t->setItem(i,j,new QTableWidgetItem(row[j]));}
    int action=0;auto *b=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *run=b->addButton(tr("确认在私有副本硬重置并再次恢复"),QDialogButtonBox::AcceptRole);run->setEnabled(!q.rehearse());auto *save=b->addButton(tr("持久化新备份"),QDialogButtonBox::ActionRole);save->setEnabled(!q.rehearse());b->button(QDialogButtonBox::Cancel)->setDefault(true);l->addWidget(b);connect(run,&QPushButton::clicked,&d,[&]{action=1;d.accept();});connect(save,&QPushButton::clicked,&d,[&]{action=2;d.accept();});connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    auto validContext=[&]{return hasRepo_&&!active_&&gen==generation_&&q.tree_id()==repo_.tree_id()&&q.head_oid()==repo_.head_oid()&&detailOid_==qs(q.target_oid())&&pages_->currentWidget()==historyPage_;};
    if(d.exec()!=QDialog::Accepted||q.rehearse()||!validContext())return;
    if(action==2){
        const auto file=QFileDialog::getSaveFileName(this,tr("选择新的 GitDock 备份（不覆盖）"),QStringLiteral("gitdock-backup.gda"),tr("GitDock 备份 (*.gda)"),nullptr,QFileDialog::DontConfirmOverwrite);
        if(file.isEmpty()||!validContext())return;
        const QFileInfo info(file);if(info.exists()||info.isSymLink()){QMessageBox::warning(this,tr("备份目标已存在"),tr("不会覆盖任何文件。请选择新名称。"));return;}
        QMessageBox confirm(QMessageBox::Question,tr("确认持久化本地备份"),tr("备份包含所选仓库源码、历史、暂存对象、工作区内容与原始索引元数据。仅发布到此显式选定的源仓库之外的新文件，不自动上传或重置：\n%1").arg(visiblePath(file)),QMessageBox::Yes|QMessageBox::No,this);confirm.setTextFormat(Qt::PlainText);confirm.setDefaultButton(QMessageBox::No);
        if(confirm.exec()!=QMessageBox::Yes||!validContext())return;
        gitdock::v1::Request req;auto *e=req.mutable_durable_backup_export();e->set_tree_id(q.tree_id());e->set_head_oid(q.head_oid());e->set_target_oid(q.target_oid());e->set_expected_lease(r.lease());e->set_destination_path(utf8(info.absoluteFilePath()));e->set_explicitly_selected(true);queue({Kind::DurableBackupExport,std::move(req)});return;
    }
    if(action==1){gitdock::v1::Request req;*req.mutable_reset_rehearsal()=q;req.mutable_reset_rehearsal()->set_rehearse(true);req.mutable_reset_rehearsal()->set_expected_lease(r.lease());queue({Kind::ResetRehearsal,std::move(req)});}
}

void MainWindow::showDurableBackupExport(const gitdock::v1::DurableBackupExportQuery &q,const gitdock::v1::DurableBackupExportResult &r){
    const bool verified=r.status()=="published_verified";auto valid=[](const std::string &v){return v.size()==64&&v.find_first_not_of("0123456789abcdef")==std::string::npos;};
    if(!r.has_query()||r.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||(!verified&&r.status()!="published_unverified")||!valid(r.manifest_digest())||!valid(r.archive_sha256())||!valid(r.raw_index_digest())||r.raw_index_verified()!=verified||r.logical_restore_verified()!=verified||(!verified&&r.source_match_at_readback())||r.archive_bytes()==0){offline(tr("持久备份响应与固定输入不一致；检查已选目录，不要自动重试"));return;}
    const auto text=verified?(r.source_match_at_readback()?tr("新备份已原子发布、同步并回读；独立逻辑恢复及原始索引核验通过。"):tr("新备份已发布并回读，但源状态在最终复核时无法确认。保留旧快照，不能作为当前状态凭据。")):tr("文件发布步骤可能已完成，但最终持久性或回读未确认。请核查目标文件，不要覆盖或自动重试。");
    QMessageBox box(verified?QMessageBox::Information:QMessageBox::Warning,tr("持久备份结果"),text+tr("\n路径：%1\n清单：%2\n归档 SHA-256：%3\n原始索引 SHA-256：%4\n真实源仓库未执行重置。").arg(visiblePath(qs(q.destination_path())),qs(r.manifest_digest()),qs(r.archive_sha256()),qs(r.raw_index_digest())),QMessageBox::Close,this);box.setTextFormat(Qt::PlainText);box.exec();
}
void MainWindow::showDurableBackupRestore(const gitdock::v1::DurableBackupRestoreQuery &q,const gitdock::v1::DurableBackupRestoreResult &r){
    const auto expected=QByteArray::fromStdString(q.expected_manifest_digest()).toHex();
    if(!r.has_query()||r.query().SerializeAsString()!=q.SerializeAsString()||!q.has_backup()||q.backup().tree_id()!=repo_.tree_id()||QByteArray::fromStdString(r.manifest_digest())!=expected||!r.raw_index_verified()||!r.logical_restore_verified()||r.raw_index_digest().size()!=64){offline(tr("独立恢复核验响应不一致"));return;}
    QMessageBox box(QMessageBox::Information,tr("持久备份独立恢复核验"),tr("历史、HEAD/当前分支、逻辑索引和工作区已在全新私有仓库独立恢复并核验；归档原始索引字节与逻辑阶段一致。\nHEAD：%1\n索引 %2 项 · 工作区 %3 项\n原始索引 SHA-256：%4\n持久备份保持不变，私有临时恢复已结束，不创建用户工作树、不执行源重置。").arg(qs(r.head_oid())).arg(r.index_entries()).arg(r.worktree_entries()).arg(qs(r.raw_index_digest())),QMessageBox::Close,this);box.setTextFormat(Qt::PlainText);box.exec();
}

void MainWindow::showDurableRestoreTarget(const gitdock::v1::DurableRestoreTargetQuery &q,const gitdock::v1::DurableRestoreTargetResult &r){
    const bool ready=r.status()=="ready",verified=r.status()=="published_verified",partial=r.status()=="partial_staging_retained",uncertain=r.status()=="published_unverified";
    auto valid=[](const std::string &v){return v.size()==64&&v.find_first_not_of("0123456789abcdef")==std::string::npos;};
    const auto expectedPath=QDir(qs(q.target_parent())).filePath(qs(q.target_leaf()));
    if(!r.has_query()||r.query().SerializeAsString()!=q.SerializeAsString()||!q.has_backup()||q.backup().tree_id()!=repo_.tree_id()||!valid(r.lease())||!valid(r.raw_index_digest())||
       QByteArray::fromStdString(r.manifest_digest())!=QByteArray::fromStdString(q.expected_manifest_digest()).toHex()||qs(r.target_path())!=expectedPath||!r.logical_verified()||!r.raw_index_verified()||
       (!ready&&!verified&&!partial&&!uncertain)||ready==q.execute()||(q.execute()&&r.lease()!=q.expected_lease())||
       (ready&&(r.destination_created()||r.destination_verified()||!r.archive_unchanged()))||
       (verified&&(!r.destination_created()||!r.destination_verified()||!r.archive_unchanged()))||
       (partial&&(r.destination_created()||r.destination_verified()||r.staging_path().empty()))||(uncertain&&!r.destination_created())){
        offline(tr("新目录恢复响应不一致；检查选定路径，不自动重试"));return;
    }
    auto details=tr("目标：%1\n新分支：%2\nHEAD：%3\n备份清单：%4\n原始索引 SHA-256：%5").arg(visiblePath(qs(r.target_path())),qs(q.branch_name()),qs(r.head_oid()),qs(r.manifest_digest()),qs(r.raw_index_digest()));
    if(!ready){
        auto status=verified?tr("新独立仓库已不可覆盖发布并逐文件回读；工作树、逻辑索引、原始索引副本及分支已验证。新分支指向原备份 HEAD，原归档分支引用保留。真实源仓库未改变。"):partial?tr("恢复未发布到最终目录。保留新建的部分暂存目录：%1。不要自动清理或重试。").arg(visiblePath(qs(r.staging_path()))):tr("最终目录可能已创建，但最终目录或原备份回读没有全部通过；保持所有副本，不自动覆盖或重试。");
        QMessageBox box(verified?QMessageBox::Information:QMessageBox::Warning,tr("新目录恢复结果"),status+"\n"+details,QMessageBox::Close,this);box.setTextFormat(Qt::PlainText);box.exec();return;
    }
    const auto gen=generation_;
    QMessageBox confirm(QMessageBox::Question,tr("确认创建全新独立恢复仓库"),tr("备份已独立校验；源仓库和目标尚未写入。确认后将实际创建以下全新独立 Git 仓库，原始索引另存于 .git/raw-index-archive，当前可用索引按已核验逻辑阶段重建。目标目录若被占用或租约变化将停止，不覆盖现存文件。\n")+details,QMessageBox::Yes|QMessageBox::No,this);
    confirm.setTextFormat(Qt::PlainText);confirm.setDefaultButton(QMessageBox::No);
    if(confirm.exec()!=QMessageBox::Yes||!hasRepo_||active_||gen!=generation_||q.backup().tree_id()!=repo_.tree_id())return;
    gitdock::v1::Request req;*req.mutable_durable_restore_target()=q;req.mutable_durable_restore_target()->set_execute(true);req.mutable_durable_restore_target()->set_expected_lease(r.lease());queue({Kind::DurableRestoreTarget,std::move(req)});
}
