// GD208: source risk capture and externally aborted terminal readback.
// Explicit external draft backup only; no source abort button.
void MainWindow::queryRebaseAbort(){
    if(!hasRepo_||active_||repo_.bare())return;const auto gen=generation_;const auto tree=repo_.tree_id();
    const bool retained=rebaseAbortReceipt_.has_query()&&rebaseAbortReceipt_.query().tree_id()==tree&&rebaseAbortReceipt_.receipt_id().size()==32;
    bool capture=!retained;
    if(retained){QMessageBox choose(QMessageBox::Question,tr("变基中止风险与回读"),tr("原分支：%1\n原尖端：%2\n记录用于外部中止核对。备份是否已核验以单独回执为准；不能从这里执行中止。").arg(qs(rebaseAbortReceipt_.original_branch()),qs(rebaseAbortReceipt_.original_oid())),QMessageBox::Cancel,this);
        auto *review=choose.addButton(tr("核对外部中止结果"),QMessageBox::ActionRole);review->setObjectName("rebaseAbortReviewNow");auto *again=choose.addButton(tr("重新记录风险"),QMessageBox::ActionRole);again->setObjectName("rebaseAbortReviewAgain");choose.setDefaultButton(QMessageBox::Cancel);choose.setTextFormat(Qt::PlainText);choose.exec();if(choose.clickedButton()!=review&&choose.clickedButton()!=again)return;capture=choose.clickedButton()==again;}
    if(!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id())return;
    if(capture){
        if(repo_.sequence()!="rebase"||!repo_.head_ref().empty()){QMessageBox::information(this,tr("没有活动中止回执"),tr("仅能在真实变基中断时先记录原位置、实际草稿风险和未跟踪文件。不能从当前旧尖端猜测中止是否成功。"));return;}
        rebaseAbortReceipt_.Clear();rebaseCompletionReceipt_.Clear();gitdock::v1::Request r;r.mutable_rebase_abort_capture()->set_tree_id(tree);queue({Kind::RebaseAbortCapture,std::move(r)});
    }else{gitdock::v1::Request r;auto *q=r.mutable_rebase_abort_review();q->set_tree_id(tree);q->set_receipt_id(rebaseAbortReceipt_.receipt_id());queue({Kind::RebaseAbortReview,std::move(r)});}
}
void MainWindow::showRebaseAbortReceipt(const gitdock::v1::RebaseAbortCaptureQuery &q,const gitdock::v1::RebaseAbortReceipt &v){
    const auto oid=[](const std::string &s){return (s.size()==40||s.size()==64)&&s.find_first_not_of("0123456789abcdef")==std::string::npos;};
    if(!v.has_query()||v.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||v.receipt_id().size()!=32||v.original_branch().rfind("refs/heads/",0)!=0||!oid(v.original_oid())||v.observed_detached_oid()!=repo_.head_oid()||!v.no_autostash_verified()||!v.original_tree_verified()||!v.raw_worktree_observed()||v.draft_backup_created()||v.write_allowed()){offline(tr("实际中止风险回执不一致；不执行操作"));return;}
    rebaseAbortReceipt_=v;
    QDialog d(this);d.setObjectName("rebaseAbortRiskDialog");d.resize(850,570);d.setWindowTitle(tr("变基中止 · 实际草稿风险"));auto *l=column(&d,16);
    l->addWidget(label(tr("原分支：%1\n原尖端：%2\n当前分离提交：%3\n已核对没有自动贮藏。中止可能丢失当前重放和人工修改。").arg(qs(v.original_branch()),qs(v.original_oid()),qs(v.observed_detached_oid())),"rebaseAbortRiskHeader"));
    auto *risk=new QListWidget(&d);risk->setObjectName("rebaseAbortRiskPaths");for(const auto &path:v.draft_risk_paths())risk->addItem(qs(path));l->addWidget(label(tr("当前与原提交不同、存在丢失风险的文件")));l->addWidget(risk);
    auto *untracked=new QListWidget(&d);untracked->setObjectName("rebaseAbortUntracked");for(const auto &path:v.untracked_paths())untracked->addItem(qs(path));l->addWidget(label(tr("已经观察的未跟踪文件（未另存）")));l->addWidget(untracked);
    l->addWidget(label(tr("仅记录本次会话的只读回执。没有另存草稿、没有备份目录、不会中止变基。请在执行任何外部破坏性操作前自行完整保存需要的草稿。"),"rebaseAbortRiskNotice"));
    auto *vault=new QLineEdit;vault->setObjectName("rebaseAbortDraftVault");vault->setPlaceholderText(tr("项目外空的 0700 私有备份目录"));l->addWidget(vault);auto *browse=button(tr("选择备份目录"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&d,[&]{auto p=QFileDialog::getExistingDirectory(&d,tr("选择外部空目录"));if(!p.isEmpty())vault->setText(p);});
    for(int i=0;i<untracked->count();++i){auto *item=untracked->item(i);item->setFlags(item->flags()|Qt::ItemIsUserCheckable);item->setCheckState(Qt::Unchecked);}
    auto *consent=new QCheckBox(tr("明确授权另存原始冲突索引、原阶段对象、全部已跟踪路径及勾选的未跟踪文件（不执行中止）"));consent->setObjectName("rebaseAbortDraftConsent");l->addWidget(consent);
    auto *run=button(tr("独立核验并另存草稿"));run->setObjectName("rebaseAbortDraftBackupRun");l->addWidget(run);run->setEnabled(false);
    auto update=[&]{run->setEnabled(v.draft_backup_challenge().size()==32&&consent->isChecked()&&!vault->text().isEmpty());};connect(consent,&QCheckBox::toggled,&d,[&]{update();});connect(vault,&QLineEdit::textChanged,&d,[&]{update();});
    bool clicked=false;connect(run,&QPushButton::clicked,&d,[&]{if(run->isEnabled()){clicked=true;d.accept();}});
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);buttons->button(QDialogButtonBox::Cancel)->setObjectName("rebaseAbortRiskCancel");buttons->button(QDialogButtonBox::Cancel)->setDefault(true);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(buttons);
    const auto gen=generation_;if(d.exec()!=QDialog::Accepted||!clicked||active_||!hasRepo_||gen!=generation_||q.tree_id()!=repo_.tree_id()||(pages_->currentWidget()!=historyPage_&&pages_->currentWidget()!=recoveryPage_))return;
    gitdock::v1::Request req;auto *x=req.mutable_rebase_abort_draft_backup();x->set_tree_id(q.tree_id());x->set_receipt_id(v.receipt_id());x->set_challenge(v.draft_backup_challenge());x->set_vault_directory(utf8(vault->text()));x->set_explicitly_create_backup(true);
    for(int i=0;i<untracked->count();++i)if(untracked->item(i)->checkState()==Qt::Checked)x->add_selected_untracked_paths(utf8(untracked->item(i)->text()));queue({Kind::RebaseAbortDraftBackup,std::move(req)});
}
void MainWindow::showRebaseAbortReview(const gitdock::v1::RebaseAbortReviewQuery &q,const gitdock::v1::RebaseAbortReview &v){
    const auto &p=rebaseAbortReceipt_;const bool done=v.status()=="aborted_observed";
    if(!v.has_query()||v.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||p.receipt_id()!=q.receipt_id()||v.original_branch()!=p.original_branch()||v.original_oid()!=p.original_oid()||(!done&&v.status()!="not_aborted")||v.native_abort_verified()!=done||v.all_refs_unchanged()!=done||v.index_matches_original()!=done||v.tracked_worktree_matches_original()!=done||v.pre_untracked_retained()!=done||v.no_autostash_verified()!=done||(v.draft_backup_created()?(v.draft_backup_digest().size()!=32):!v.draft_backup_digest().empty())||v.write_allowed()||(done?(v.observed_restored_oid()!=p.original_oid()):(!v.observed_restored_oid().empty()||v.remaining_untracked_paths_size()!=0))){offline(tr("无法验证中止终态；不会报告成功"));return;}
    if(!done){
        // This observation is not a terminal abort receipt. The typed native
        // reader can independently reread the saved archive AND receipt even
        // while the actual sequence is still active. Never infer source
        // restoration, future durability, or permission to execute abort.
        const QString digest=QString::fromLatin1(QByteArray(v.draft_backup_digest().data(),qsizetype(v.draft_backup_digest().size())).toHex());
        if(v.draft_backup_created()){
            // A native compact QMessageBox is insufficient for a selected
            // receipt with two full identities and cancellation explanation.
            // Use the same real review result in an explicitly sized, passive
            // dialog; never provide an abort/accept/replay action.
            QDialog retained(this);retained.setObjectName("rebaseAbortRetainedBackupDialog");retained.setWindowTitle(tr("尚未证实中止"));retained.setMinimumSize(720,400);retained.resize(850,460);
            auto *layout=column(&retained,16);layout->addWidget(label(tr("本次已重新核验保留的备份及回执"),"title"));
            auto *status=label(tr("当前序列仍在活动，或实际尖端不等于原提交。没有中止成功结论。无写入。"),"info");status->setObjectName("rebaseAbortRetainedStatus");layout->addWidget(status);
            auto *proof=new QPlainTextEdit(tr("原分支：%1\n原尖端：%2\n备份 SHA-256：\n%3").arg(qs(v.original_branch()),qs(v.original_oid()),digest));
            proof->setObjectName("rebaseAbortRetainedProof");proof->setAccessibleName(tr("已重新核验的原位置及备份完整摘要"));proof->setReadOnly(true);proof->setWordWrapMode(QTextOption::WrapAnywhere);proof->setMinimumHeight(140);layout->addWidget(proof,1);
            auto *notice=label(tr("本次核对不代表未来备份持久性。放弃计划只关闭核对，不执行中止、不删除备份。"),"info");notice->setObjectName("rebaseAbortRetainedNotice");layout->addWidget(notice);
            auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&retained);auto *keep=buttons->button(QDialogButtonBox::Close);keep->setText(tr("放弃中止计划，保留现场"));keep->setObjectName("rebaseAbortKeepSource");keep->setDefault(true);keep->setFocus();connect(buttons,&QDialogButtonBox::rejected,&retained,&QDialog::reject);layout->addWidget(buttons);
            retained.exec();return;
        }
        const QString backup=tr("本次没有已核验的备份；旧记录不能作为成功证明。");
        QMessageBox pending(QMessageBox::Information,tr("尚未证实中止"),tr("原分支：%1\n原尖端：%2\n当前序列仍在活动，或实际尖端不等于原提交。没有中止成功结论。无写入。\n%3\n放弃计划只关闭核对，不执行中止、不删除备份。").arg(qs(v.original_branch()),qs(v.original_oid()),backup),QMessageBox::Close,this);
        pending.setObjectName("rebaseAbortNotYet");pending.setTextFormat(Qt::PlainText);
        auto *cancel=pending.button(QMessageBox::Close);cancel->setText(tr("放弃中止计划，保留现场"));cancel->setObjectName("rebaseAbortKeepSource");pending.setDefaultButton(qobject_cast<QPushButton*>(cancel));
        pending.exec();return;
    }
    const auto gen=generation_;
    QDialog result(this);result.setObjectName("rebaseAbortResultDialog");result.resize(850,460);result.setWindowTitle(tr("实际外部中止 · 已核对"));auto *l=column(&result,16);
    l->addWidget(label(tr("实际外部中止 · 原始位置已核对"),"title"));
    l->addWidget(label(tr("原分支：%1\n恢复提交：%2").arg(qs(v.original_branch()),qs(v.observed_restored_oid())),"rebaseAbortResultHead"));
    l->addWidget(label(tr("实际 Git 中止日志、其余引用、索引与跟踪文件均核对；先前未跟踪文件逐项保持。"),"rebaseAbortResultStatus"));
    l->addWidget(label(tr("剩余未跟踪文件")));
    auto *remaining=new QListWidget(&result);remaining->setObjectName("rebaseAbortRemainingPaths");for(const auto &path:v.remaining_untracked_paths())remaining->addItem(qs(path));l->addWidget(remaining);
    if(!remaining->count())l->addWidget(label(tr("无剩余未跟踪文件"),"info"));
    l->addWidget(label(v.draft_backup_created()?tr("另存草稿记录已重新核验；没有自动执行中止。"):tr("没有已核验的另存草稿；没有自动执行中止。"),"rebaseAbortResultNotice"));
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&result);auto *close=buttons->button(QDialogButtonBox::Close);close->setObjectName("rebaseAbortResultClose");close->setDefault(true);
    auto *refresh=buttons->addButton(tr("刷新实际日志"),QDialogButtonBox::ActionRole);refresh->setObjectName("rebaseAbortResultRefresh");connect(refresh,&QPushButton::clicked,&result,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&result,&QDialog::reject);l->addWidget(buttons);
    if(result.exec()==QDialog::Accepted&&hasRepo_&&!active_&&gen==generation_&&q.tree_id()==repo_.tree_id())openTrusted(authorizedPath_);
}

void MainWindow::showRebaseAbortDraftBackup(const gitdock::v1::RebaseAbortDraftBackupQuery &q,const gitdock::v1::RebaseAbortDraftBackup &v){
    if(!v.has_query()||v.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||q.receipt_id()!=rebaseAbortReceipt_.receipt_id()||v.write_allowed()||v.independently_verified()==v.publication_uncertain()){offline(tr("草稿备份响应不一致；不要重放"));return;}
    if(v.independently_verified()&&(!v.source_unchanged()||v.backup_digest().size()!=32||v.receipt_digest().size()!=32||v.backup_relative_path().empty()||v.receipt_relative_path().empty()||v.selected_untracked_paths()!=unsigned(q.selected_untracked_paths_size()))){offline(tr("草稿备份响应未完整核验"));return;}
    if(pages_->currentWidget()!=historyPage_&&pages_->currentWidget()!=recoveryPage_)return;
    QMessageBox box(QMessageBox::Information,tr("实际草稿备份 · 独立核验"),v.independently_verified()?tr("独立核验成功。外部目录：%1\n记录：%2\n未执行中止或修改源。").arg(qs(q.vault_directory()),qs(v.backup_relative_path())):tr("备份可能留下部分记录，尚未核实。不要重放、覆盖或据此中止。目录：%1").arg(qs(q.vault_directory())),QMessageBox::Close,this);box.setObjectName("rebaseAbortDraftBackupResult");box.setTextFormat(Qt::PlainText);box.exec();
}
