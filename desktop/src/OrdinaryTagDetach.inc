// GD038 strict same-commit direct lightweight tag only.
void MainWindow::openOrdinaryTagDetach(const gitdock::v1::RefEntry &row){
    if(!hasRepo_||active_||repo_.head_ref()!="refs/heads/main"||repo_.branches_size()!=1||repo_.branches_truncated()||row.object_type()!="commit"||row.oid()!=repo_.head_oid()||row.commit_oid()!=repo_.head_oid()||row.exact_tag_ref().rfind("refs/tags/",0)!=0)return;
    const auto tag=qs(row.exact_tag_ref()).mid(10);const auto tree=repo_.tree_id(),target=repo_.head_oid();if(tag.isEmpty()||tag.contains('/'))return;const auto gen=generation_;
    QDialog d(this);d.resize(880,510);d.setWindowTitle(tr("检出指定轻量标签 · 同一提交分离 HEAD"));auto *l=column(&d,16);
    auto *notice=label(tr("当前：refs/heads/main\n目标标签：%1\n完整提交：%2\n仅修改 HEAD 为同一提交的分离状态，保留 main、标签、原文件及原始索引。不会检出不同树、贮藏、新建分支或访问远程。").arg(tag,qs(target)),"title");notice->setTextFormat(Qt::PlainText);notice->setWordWrap(true);l->addWidget(notice);
    auto *form=new QFormLayout;
    auto *backup=new QLineEdit;backup->setObjectName("ordinaryTagDetachBackup");backup->setReadOnly(true);auto *pick=new QPushButton(tr("选择已有 GDA"));auto *br=new QWidget;auto *bl=new QHBoxLayout(br);bl->setContentsMargins(0,0,0,0);bl->addWidget(backup,1);bl->addWidget(pick);form->addRow(tr("当前 main/索引/工作文件备份"),br);
    auto *manifest=new QLineEdit;manifest->setObjectName("ordinaryTagDetachManifest");form->addRow(tr("备份清单 SHA-256"),manifest);auto *sha=new QLineEdit;sha->setObjectName("ordinaryTagDetachArchive");form->addRow(tr("归档 SHA-256"),sha);
    auto *vault=new QLineEdit;vault->setObjectName("ordinaryTagDetachVault");vault->setReadOnly(true);auto *choose=new QPushButton(tr("选择空私有目录"));auto *vr=new QWidget;auto *vl=new QHBoxLayout(vr);vl->setContentsMargins(0,0,0,0);vl->addWidget(vault,1);vl->addWidget(choose);form->addRow(tr("仓库外空 0700 保管目录"),vr);l->addLayout(form);
    l->addWidget(label(tr("真实 GDA 恢复 main、索引及工作文件；另存精确标签引用独立备份，前后再次恢复核对。既有日志、关联工作树、非轻量标签或不同尖端一律拒绝。"),"info"));
    auto *scope=new QCheckBox(tr("明确授权同一提交的分离 HEAD，仅备份及复核，尚未执行"),&d);scope->setObjectName("ordinaryTagDetachConsent");l->addWidget(scope);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *plan=buttons->addButton(tr("独立备份与检出复核（尚未执行）"),QDialogButtonBox::AcceptRole);plan->setObjectName("ordinaryTagDetachPrepare");buttons->button(QDialogButtonBox::Cancel)->setDefault(true);l->addWidget(buttons);
    auto digest=[](const QString &s){const auto v=utf8(s);return v.size()==64&&v.find_first_not_of("0123456789abcdef")==std::string::npos;};
    auto valid=[&]{plan->setEnabled(scope->isChecked()&&!backup->text().isEmpty()&&!vault->text().isEmpty()&&digest(manifest->text())&&digest(sha->text()));};
    for(auto *f:{backup,vault,manifest,sha})connect(f,&QLineEdit::textChanged,&d,valid);connect(scope,&QCheckBox::toggled,&d,[&]{valid();});valid();
    connect(pick,&QPushButton::clicked,&d,[&]{const auto p=QFileDialog::getOpenFileName(&d,tr("选择已有持久备份"),{},tr("GitDock 备份 (*.gda)"));if(!p.isEmpty())backup->setText(p);});
    connect(choose,&QPushButton::clicked,&d,[&]{const auto p=QFileDialog::getExistingDirectory(&d,tr("选择仓库外现有空 0700 私有目录"));if(!p.isEmpty())vault->setText(p);});
    connect(plan,&QPushButton::clicked,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!plan->isEnabled()||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||repo_.head_ref()!="refs/heads/main"||repo_.head_oid()!=target)return;
    gitdock::v1::Request r;auto *q=r.mutable_ordinary_tag_detach_prepare();q->set_tree_id(tree);q->set_tag_name(utf8(tag));q->set_target_oid(target);q->set_backup_path(utf8(backup->text()));q->set_manifest_digest(utf8(manifest->text()));q->set_archive_sha256(utf8(sha->text()));q->set_vault_path(utf8(vault->text()));q->set_explicitly_same_commit_detach(true);q->set_explicit_backup_and_vault(true);queue({Kind::OrdinaryTagDetachPrepare,std::move(r)});
}
void MainWindow::showOrdinaryTagDetachPlan(const gitdock::v1::OrdinaryTagDetachPrepare &q,const gitdock::v1::OrdinaryTagDetachPlan &p){
    if(!p.has_query()||p.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||q.target_oid()!=repo_.head_oid()||repo_.head_ref()!="refs/heads/main"||p.plan_id().size()!=32||p.receipt_digest().size()!=32||p.challenge().size()!=32||p.tag_backup_digest().size()!=32||!p.independent_main_tag_restore()||!p.source_match_verified()||!p.native_prepare_abort_verified()){offline(tr("标签检出复核不一致；不要重试"));return;}
    const auto gen=generation_;QMessageBox confirm(QMessageBox::Question,tr("最终确认 · 同一提交分离 HEAD"),tr("当前 main 与标签 refs/tags/%1 指向同一提交：%2。\nGDA + 标签引用备份、独立恢复、源状态及私有原生准备/取消已核验。\n仅将 HEAD 分离；原文件、索引、对象和两个引用保持不变。选择否保留备份，不检出。").arg(qs(q.tag_name()),qs(q.target_oid())),QMessageBox::Yes|QMessageBox::No,this);confirm.setObjectName("ordinaryTagDetachFinalConfirm");confirm.setTextFormat(Qt::PlainText);confirm.setDefaultButton(QMessageBox::No);
    if(confirm.exec()!=QMessageBox::Yes||!hasRepo_||active_||generation_!=gen||q.tree_id()!=repo_.tree_id()||q.target_oid()!=repo_.head_oid()||repo_.head_ref()!="refs/heads/main")return;
    gitdock::v1::Request r;auto *x=r.mutable_ordinary_tag_detach_confirm();x->set_tree_id(q.tree_id());x->set_tag_name(q.tag_name());x->set_target_oid(q.target_oid());x->set_plan_id(p.plan_id());x->set_receipt_digest(p.receipt_digest());x->set_challenge(p.challenge());x->set_tag_backup_digest(p.tag_backup_digest());x->set_explicitly_confirmed(true);x->set_explicitly_same_commit_detach(true);queue({Kind::OrdinaryTagDetachConfirm,std::move(r)});
}
void MainWindow::showOrdinaryTagDetachResult(const gitdock::v1::OrdinaryTagDetachConfirm &q,const gitdock::v1::OrdinaryTagDetachResult &p){
    const bool done=p.state()=="completed";
    if(!p.has_query()||p.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||p.task_id()<=0||(!done&&p.state()!="unknown")||p.confirmed_detached()!=done||p.main_tag_index_worktree_objects_unchanged()!=done||p.post_detach_independent_restore()!=done||(done&&!p.outcome_recorded())||(done?p.verified_detached_oid()!=q.target_oid():!p.verified_detached_oid().empty())){offline(tr("标签检出结果不明；检查 HEAD 和备份，不要重试"));return;}
    QMessageBox result(done?QMessageBox::Information:QMessageBox::Warning,tr("标签检出 · 实际回读"),done?tr("已分离 HEAD：%1\nmain、标签、索引、工作文件及对象不变；切换后双层备份独立恢复已核验。任务 %2。").arg(qs(p.verified_detached_oid())).arg(p.task_id()):tr("任务 %1 状态未知；可能已分离 HEAD。%2 检查原标签、实际 HEAD 和备份，不自动重试。").arg(p.task_id()).arg(p.outcome_recorded()?tr("已记录未知状态。"):tr("终态持久记录未确认，保留原任务与备份。")),QMessageBox::Close,this);result.setObjectName("ordinaryTagDetachResult");result.setTextFormat(Qt::PlainText);result.exec();
    if(done&&hasRepo_&&!active_&&q.tree_id()==repo_.tree_id())openTrusted(authorizedPath_);
}
