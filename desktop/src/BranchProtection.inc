void MainWindow::openBranchProtection(){
    if(!hasRepo_||active_||repo_.head_oid().empty()||repo_.bare()||repo_.shallow())return;
    leavePreview();pages_->setCurrentWidget(historyPage_);const auto tree=repo_.tree_id();const auto head=repo_.head_oid();const auto gen=generation_;const bool detached=repo_.head_ref().empty();
    QDialog d(this);d.setWindowTitle(detached?tr("保留分离状态提交预演"):tr("删除本地分支预演"));auto *l=column(&d);
    l->addWidget(label(tr("固定 HEAD：%1。真实源仓库不执行删除、切换或创建；仅在私有引用副本上核对。").arg(qs(head))));
    auto *name=new QLineEdit(&d);name->setObjectName("branchProtectionName");name->setVisible(detached);name->setPlaceholderText(tr("保留分支名称"));l->addWidget(name);
    auto *branch=new QComboBox(&d);branch->setObjectName("branchProtectionSelection");branch->setVisible(!detached);for(const auto &v:repo_.branches())if(v.name()!=repo_.head_ref()){branch->addItem(qs(v.name()),qs(v.oid()));}l->addWidget(branch);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *check=b->addButton(tr("检查分支保护条件"),QDialogButtonBox::AcceptRole);check->setEnabled(detached||branch->count());l->addWidget(b);connect(check,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);b->button(QDialogButtonBox::Cancel)->setDefault(true);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id()||head!=repo_.head_oid()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_branch_protection();q->set_tree_id(tree);q->set_expected_head_oid(head);q->set_preserve_detached(detached);q->set_branch_name(utf8(detached?name->text():branch->currentText().mid(11)));q->set_expected_tip_oid(detached?head:utf8(branch->currentData().toString()));queue({Kind::BranchProtection,std::move(r)});
}
void MainWindow::showBranchProtection(const gitdock::v1::BranchProtectionQuery &q,const gitdock::v1::BranchProtectionResult &r){
    const bool ready=r.status()=="ready",rehearsed=r.status()=="rehearsed";
    if(!r.has_query()||r.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||q.expected_head_oid()!=repo_.head_oid()||r.observed_tip_oid()!=q.expected_tip_oid()||r.lease().size()!=64||r.private_ref_readback()!=rehearsed||(rehearsed&&!q.rehearse())||(!ready&&!rehearsed&&r.status()!="name_collision"&&r.status()!="occupied"&&r.status()!="unmerged")){offline(tr("分支保护结果与固定输入不一致"));return;}
    if(pages_->currentWidget()!=historyPage_)return;const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("分支保护条件与结果"));auto *l=column(&d);
    auto *context=label(tr("分支：%1\n固定尖端：%2\nHEAD：%3").arg(qs(q.branch_name()),qs(q.expected_tip_oid()),qs(q.expected_head_oid())));context->setTextFormat(Qt::PlainText);l->addWidget(context);
    auto *state=label(ready?tr("检查通过；还未执行预演。"):rehearsed?tr("私有引用回读通过；保留 %1 个远程跟踪引用。真实仓库未改变。").arg(r.remote_refs_preserved()):r.status()=="name_collision"?tr("名称冲突；保留当前分离状态。"):r.status()=="occupied"?tr("分支正在被工作树占用，禁止删除。"):tr("存在未合并提交，禁止强制删除。"));state->setObjectName("branchProtectionStatus");l->addWidget(state);
    for(const auto &p:r.occupied_paths()){auto *row=label(qs(p));row->setTextFormat(Qt::PlainText);l->addWidget(row);}
    l->addWidget(label(tr("只读租约：%1。外部引用或占用变化必须重新检查；预演不会写源分支、索引、工作树或服务器。").arg(qs(r.lease()))));
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *run=buttons->addButton(tr("确认私有引用预演"),QDialogButtonBox::AcceptRole);run->setEnabled(ready&&!q.rehearse());buttons->button(QDialogButtonBox::Cancel)->setDefault(true);connect(run,&QPushButton::clicked,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(buttons);
    if(d.exec()!=QDialog::Accepted||!ready||q.rehearse()||!hasRepo_||active_||gen!=generation_||q.tree_id()!=repo_.tree_id()||q.expected_head_oid()!=repo_.head_oid()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request req;*req.mutable_branch_protection()=q;req.mutable_branch_protection()->set_rehearse(true);req.mutable_branch_protection()->set_expected_lease(r.lease());queue({Kind::BranchProtection,std::move(req)});
}
