// Exact private native move evidence; no source execution control.
void MainWindow::showOrdinaryMoveReview(const gitdock::v1::OrdinaryMoveReviewQuery &q,const gitdock::v1::OrdinaryMoveReview &p){
    if(!p.has_query()||p.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||p.head_oid()!=repo_.head_oid()||p.plan_id().size()!=32||p.original_index_sha256().size()!=32||p.private_index_sha256().size()!=32||p.original_index_sha256()==p.private_index_sha256()||!p.private_native_move_verified()||!p.source_live_equal()||!p.destination_empty_parent_verified()||p.execution_allowed()){offline(tr("私有移动预演证据不一致；没有源移动。"));return;}
    const auto gen=generation_;QDialog d(this);d.resize(850,370);d.setWindowTitle(tr("实际私有移动预演 · 不执行源移动"));auto *l=column(&d,16);
    l->addWidget(label(tr("原路径：%1\n目标：%2\n所选暂存对象：%3\n独立私有 Git 已移动，并核验目标索引项及其余原始索引记录。").arg(qs(q.source_path()),qs(q.destination_path()),qs(p.index_oid()))));
    l->addWidget(label(tr("原索引和工作区未写入。当前 Linux 原生命令无法在移动时原子比较旧源 inode，且索引属于另一发布步骤；因此真实源移动未开放。可以保存独立预演备份并再次核对实际现场。"),"info"));
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *backup=buttons->addButton(tr("保存独立预演备份"),QDialogButtonBox::ActionRole);backup->setObjectName("ordinaryMoveBackup");l->addWidget(buttons);
    connect(backup,&QPushButton::clicked,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||generation_!=gen||!hasRepo_||active_||repo_.tree_id()!=q.tree_id())return;
    const auto dir=QFileDialog::getExistingDirectory(this,tr("选择仓库外的现有空 0700 私有目录"));if(dir.isEmpty()||generation_!=gen||!hasRepo_||active_||repo_.tree_id()!=q.tree_id())return;
    gitdock::v1::Request r;auto *v=r.mutable_ordinary_move_backup();v->set_tree_id(q.tree_id());v->set_plan_id(p.plan_id());v->set_vault_directory(utf8(dir));v->set_explicitly_create_backup(true);queue({Kind::OrdinaryMoveBackup,std::move(r)});
}
void MainWindow::showOrdinaryMoveBackup(const gitdock::v1::OrdinaryMoveBackupQuery &q,const gitdock::v1::OrdinaryMoveBackup &p){
    if(q.tree_id()!=repo_.tree_id()||p.tree_id()!=q.tree_id()||p.plan_id()!=q.plan_id()||p.receipt_digest().size()!=32||p.backup_digest().size()!=32||!p.independently_verified()||p.execution_allowed()){offline(tr("私有移动备份结果不一致；没有源移动。"));return;}
    const auto gen=generation_;QMessageBox d(QMessageBox::Question,tr("独立移动预演备份已核验"),tr("原始索引和所选暂存对象已独立重构并再次实际私有移动。是否重新核对原文件与目标目录？不执行源移动。"),QMessageBox::Yes|QMessageBox::No,this);d.setDefaultButton(QMessageBox::No);
    if(d.exec()!=QMessageBox::Yes||generation_!=gen||!hasRepo_||active_||repo_.tree_id()!=q.tree_id())return;
    gitdock::v1::Request r;auto *v=r.mutable_ordinary_move_recheck();v->set_tree_id(q.tree_id());v->set_plan_id(p.plan_id());v->set_receipt_digest(p.receipt_digest());v->set_explicitly_recheck(true);queue({Kind::OrdinaryMoveRecheck,std::move(r)});
}
void MainWindow::showOrdinaryMoveRecheck(const gitdock::v1::OrdinaryMoveRecheckQuery &q,const gitdock::v1::OrdinaryMoveRecheck &p){
    if(q.tree_id()!=repo_.tree_id()||p.tree_id()!=q.tree_id()||p.plan_id()!=q.plan_id()||!p.backup_verified()||p.execution_allowed()){offline(tr("私有移动只读复核证据不一致；没有源移动。"));return;}
    QMessageBox::information(this,tr("私有移动只读复核"),p.source_match()?tr("源文件、原索引及空目标目录仍匹配原预演。备份保留；真实源移动仍未开放。"):tr("源文件、原索引或目标目录已变化。原预演作废，备份保留；不会清理或覆盖任何文件。"));
}
