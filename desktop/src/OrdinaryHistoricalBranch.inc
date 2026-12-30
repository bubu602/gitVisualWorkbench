// Exact prior HEAD-log row -> new local recovery branch. No checkout or reset.
void MainWindow::prepareOrdinaryHistoricalBranch(const gitdock::v1::BranchDraft &draft,quint32 row,const std::string &digest){
    if(!hasRepo_||active_||draft.tree_id()!=repo_.tree_id()||draft.target_oid()==repo_.head_oid()||digest.size()!=32||row==0||draft.status()!=gitdock::v1::BRANCH_DRAFT_NO_KNOWN_COLLISION)return;
    const auto gen=generation_;const auto head=repo_.head_oid();QDialog d(this);d.resize(860,430);d.setWindowTitle(tr("历史恢复分支 · 独立备份"));
    auto *l=column(&d,16);l->addWidget(label(tr("固定当前 main：%1\n选中 HEAD 日志第 %2 条：%3\n新建分支：%4\n只创建引用，不切换、不重置、不推送。").arg(qs(head)).arg(row+1).arg(qs(draft.target_oid()),qs(draft.name())),"info"));
    l->addWidget(label(tr("仅支持当前 main 可达的较旧祖先、完整且精确的 HEAD 日志、当前完整 GDA 和安装绑定的 Git。原有日志会保留，并独立备份。"),"info"));
    auto *form=new QFormLayout;auto *backup=new QLineEdit;backup->setReadOnly(true);auto *pick=new QPushButton(tr("选择 GDA"));auto *br=new QWidget;auto *bl=new QHBoxLayout(br);bl->setContentsMargins(0,0,0,0);bl->addWidget(backup,1);bl->addWidget(pick);form->addRow(tr("当前 HEAD 已核验备份"),br);
    auto *manifest=new QLineEdit;form->addRow(tr("备份清单 SHA-256"),manifest);auto *sha=new QLineEdit;form->addRow(tr("归档 SHA-256"),sha);
    auto *vault=new QLineEdit;vault->setReadOnly(true);auto *choose=new QPushButton(tr("选择空私有目录"));auto *vr=new QWidget;auto *vl=new QHBoxLayout(vr);vl->setContentsMargins(0,0,0,0);vl->addWidget(vault,1);vl->addWidget(choose);form->addRow(tr("仓库外空 0700 保管目录"),vr);l->addLayout(form);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *plan=buttons->addButton(tr("独立恢复与旧提交复核"),QDialogButtonBox::AcceptRole);plan->setObjectName("ordinaryHistoricalBranchPrepare");buttons->button(QDialogButtonBox::Cancel)->setDefault(true);l->addWidget(buttons);
    auto hash=[](const QString &s){auto v=utf8(s);return v.size()==64&&v.find_first_not_of("0123456789abcdef")==std::string::npos;};
    auto valid=[&]{plan->setEnabled(!backup->text().isEmpty()&&!vault->text().isEmpty()&&hash(manifest->text())&&hash(sha->text()));};
    connect(manifest,&QLineEdit::textChanged,&d,valid);connect(sha,&QLineEdit::textChanged,&d,valid);
    connect(pick,&QPushButton::clicked,&d,[&]{const auto p=QFileDialog::getOpenFileName(&d,tr("选择当前 HEAD 持久备份"),{},tr("GitDock 备份 (*.gda)"));if(!p.isEmpty())backup->setText(p);valid();});
    connect(choose,&QPushButton::clicked,&d,[&]{const auto p=QFileDialog::getExistingDirectory(&d,tr("选择仓库外的现有空 0700 私有目录"));if(!p.isEmpty())vault->setText(p);valid();});
    connect(plan,&QPushButton::clicked,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);valid();
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=draft.tree_id()||repo_.head_oid()!=head||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_ordinary_historical_branch_prepare();q->set_tree_id(draft.tree_id());q->set_current_head_oid(head);q->set_target_oid(draft.target_oid());q->set_name(draft.name());q->set_selected_row(row);q->set_head_reflog_sha256(digest);q->set_backup_path(utf8(backup->text()));q->set_manifest_digest(utf8(manifest->text()));q->set_archive_sha256(utf8(sha->text()));q->set_vault_path(utf8(vault->text()));q->set_explicitly_selected_reflog(true);q->set_explicit_backup_and_vault(true);queue({Kind::OrdinaryHistoricalBranchPrepare,std::move(r)});
}
void MainWindow::showOrdinaryHistoricalBranchPlan(const gitdock::v1::OrdinaryHistoricalBranchPrepare &q,const gitdock::v1::OrdinaryHistoricalBranchPlan &p){
    if(p.tree_id()!=q.tree_id()||p.tree_id()!=repo_.tree_id()||p.name()!=q.name()||p.current_head_oid()!=q.current_head_oid()||p.current_head_oid()!=repo_.head_oid()||p.target_oid()!=q.target_oid()||p.selected_row()!=q.selected_row()||p.head_reflog_sha256()!=q.head_reflog_sha256()||!p.independently_restored()||!p.older_ancestor_verified()||!p.source_unchanged()||p.plan_id().size()!=32||p.receipt_digest().size()!=32||p.challenge().size()!=32){
        offline(tr("历史恢复计划绑定不一致；不要重试。"));return;}
    const auto gen=generation_;QMessageBox dialog(QMessageBox::Question,tr("确认仅新建历史恢复分支"),tr("独立恢复和精确日志行已核验。仅创建 refs/heads/%1 → %2。\n当前 main %3、索引、工作区和原有日志保持原位。\n不切换、不重置、不推送。状态未知不自动重试。").arg(qs(p.name()),qs(p.target_oid()),qs(p.current_head_oid())),QMessageBox::Yes|QMessageBox::No,this);dialog.setTextFormat(Qt::PlainText);dialog.setDefaultButton(QMessageBox::No);
    if(dialog.exec()!=QMessageBox::Yes||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=q.tree_id()||repo_.head_oid()!=q.current_head_oid()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *a=r.mutable_ordinary_historical_branch_confirm();a->set_tree_id(p.tree_id());a->set_current_head_oid(p.current_head_oid());a->set_target_oid(p.target_oid());a->set_name(p.name());a->set_selected_row(p.selected_row());a->set_head_reflog_sha256(p.head_reflog_sha256());a->set_plan_id(p.plan_id());a->set_receipt_digest(p.receipt_digest());a->set_challenge(p.challenge());a->set_explicitly_confirmed(true);queue({Kind::OrdinaryHistoricalBranchConfirm,std::move(r)});
}
void MainWindow::showOrdinaryHistoricalBranchResult(const gitdock::v1::OrdinaryHistoricalBranchConfirm &q,const gitdock::v1::OrdinaryHistoricalBranchResult &p){
    const bool done=p.state()=="completed";if(!p.has_query()||p.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||p.task_id()<=0||(!done&&p.state()!="unknown")||p.index_head_worktree_reflogs_unchanged()!=done||p.independently_restored()!=done||
        (done?(p.verified_ref()!="refs/heads/"+q.name()||p.verified_oid()!=q.target_oid()):(!p.verified_ref().empty()||!p.verified_oid().empty()))){offline(tr("恢复分支结果不明；核对实际引用，不要重复执行。"));return;}
    QMessageBox dialog(done?QMessageBox::Information:QMessageBox::Warning,tr("历史恢复分支 · 实际回读"),done?tr("已创建 %1 → %2。当前 main、索引、工作区及原日志保持原位。任务 %3。").arg(qs(p.verified_ref()),qs(p.verified_oid())).arg(p.task_id()):tr("任务 %1 状态未知。保留备份并检查实际引用，不要自动重试。").arg(p.task_id()),QMessageBox::Close,this);dialog.setTextFormat(Qt::PlainText);dialog.exec();
    if(done&&hasRepo_&&!active_&&repo_.tree_id()==q.tree_id())openTrusted(authorizedPath_);
}
