// FLOW-10 selected real stash OID and exact fixed target; private simulation only.
void MainWindow::requestFlow10StashChoices(){
    if(!hasRepo_||active_||repo_.bare()||repo_.shallow()||repo_.head_oid().empty()||repo_.git_dir()!=repo_.common_dir())return;
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request req;req.mutable_ordinary_stash_choices()->set_tree_id(repo_.tree_id());queue({Kind::Flow10StashChoices,std::move(req)});
}
void MainWindow::showFlow10StashChoices(const gitdock::v1::OrdinaryStashChoices &v){
    const auto tree=repo_.tree_id(),head=repo_.head_oid();QDialog d(this);d.setWindowTitle(tr("选择现有贮藏与固定目标分支"));d.resize(890,480);auto *l=column(&d);
    l->addWidget(label(tr("从实际本地贮藏记录选择完整对象。仅在独立清洁目标工作树模拟 stash apply，不 pop、不恢复原暂存层、不切换源分支、不修改当前工作文件。只支持有限同路径同模式常规两父提交。")));
    if(v.truncated())l->addWidget(label(tr("贮藏列表不完整，禁止预演；请在明确完整范围后重新检查。")));
    auto *stash=new QComboBox;stash->setObjectName("flow10StashChoices");stash->addItem(tr("选择贮藏"),QString());
    const unsigned len=repo_.object_format()=="sha256"?64u:40u;
    auto valid=[len](const std::string &id){return id.size()==len&&id.find_first_not_of("0123456789abcdef")==std::string::npos&&id.find_first_not_of('0')!=std::string::npos;};
    QSet<QString> seen;for(const auto &s:v.choices()){
        if(!valid(s.oid())||seen.contains(qs(s.oid()))||(s.parents_size()!=2&&s.parents_size()!=3)){offline(tr("贮藏记录身份无效"));return;}seen.insert(qs(s.oid()));
        for(const auto &p:s.parents())if(!valid(p)){offline(tr("贮藏父提交身份无效"));return;}
        stash->addItem(qs(s.oid())+(s.parents_size()==3?tr(" · 额外未跟踪父提交，不支持"):tr(" · 常规两父提交")),qs(s.oid()));stash->setItemData(stash->count()-1,s.parents_size(),Qt::UserRole+1);
    }l->addWidget(stash);
    auto *branch=new QComboBox;branch->setObjectName("flow10TargetBranch");branch->addItem(tr("选择固定目标本地分支"),QString());
    for(const auto &b:repo_.branches())if(b.name().rfind("refs/heads/",0)==0)branch->addItem(qs(b.name()),qs(b.oid()));l->addWidget(branch);
    auto *consent=new QCheckBox(tr("明确授权读取所选贮藏和目标的有限对象，并仅在私有目录执行原生预演"));consent->setObjectName("flow10PrivateConsent");l->addWidget(consent);
    auto *run=button(tr("实际私有贮藏应用预演"));run->setObjectName("flow10PreviewRun");run->setEnabled(false);l->addWidget(run);
    auto update=[&]{run->setEnabled(!v.truncated()&&stash->currentIndex()>0&&stash->currentData(Qt::UserRole+1).toInt()==2&&branch->currentIndex()>0&&consent->isChecked());};
    connect(stash,&QComboBox::currentIndexChanged,&d,[&](int){update();});connect(branch,&QComboBox::currentIndexChanged,&d,[&](int){update();});connect(consent,&QCheckBox::toggled,&d,[&](bool){update();});connect(run,&QPushButton::clicked,&d,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||repo_.head_oid()!=head||!run->isEnabled())return;
    gitdock::v1::Request req;auto *q=req.mutable_flow10_stash_preview();q->set_tree_id(tree);q->set_expected_head_oid(head);q->set_stash_oid(utf8(stash->currentData().toString()));q->set_target_ref(utf8(branch->currentText()));q->set_target_oid(utf8(branch->currentData().toString()));q->set_confirm_private_simulation(true);queue({Kind::Flow10StashPreview,std::move(req)});
}
void MainWindow::showFlow10StashPreview(const gitdock::v1::Flow10StashPreviewQuery &q,const gitdock::v1::Flow10StashPreview &v){
    const unsigned len=repo_.object_format()=="sha256"?64u:40u;
    auto valid=[len](const std::string &id){return id.size()==len&&id.find_first_not_of("0123456789abcdef")==std::string::npos&&id.find_first_not_of('0')!=std::string::npos;};
    const bool conflict=v.status()=="conflict_private",clean=v.status()=="clean_private";
    if(!v.has_query()||v.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||q.expected_head_oid()!=repo_.head_oid()||
        v.target_oid()!=q.target_oid()||!valid(v.target_oid())||v.stash_parents_size()!=2||!valid(v.stash_parents(0))||!valid(v.stash_parents(1))||
        (!conflict&&!clean)||(conflict!=bool(v.conflicts_size()))||v.stash_paths_size()<1||v.stash_paths_size()>16||v.conflicts_size()>v.stash_paths_size()||
        !v.private_head_verified()||!v.private_stash_ref_absent()||!v.source_stash_retained()||!v.source_metadata_rechecked()||!v.source_worktree_not_read()||
        v.merge_abort_applicable()||v.execution_allowed()){offline(tr("私有贮藏预演结果范围不一致"));return;}
    QSet<QByteArray> scope,seen;for(const auto &p:v.stash_paths()){auto k=QByteArray::fromStdString(p.path_key());if(k.isEmpty()||k.size()>512||k.contains(char(0))||scope.contains(k)){offline(tr("贮藏路径范围无效"));return;}scope.insert(k);}
    for(const auto &r:v.conflicts()){auto k=QByteArray::fromStdString(r.path_key());if(!scope.contains(k)||seen.contains(k)||!valid(r.base_oid())||!valid(r.target_oid())||!valid(r.stash_oid())||
        (r.mode()!=0100644&&r.mode()!=0100755)||r.base_oid()==r.target_oid()||r.base_oid()==r.stash_oid()||r.target_oid()==r.stash_oid()){offline(tr("实际冲突三方对象无效"));return;}seen.insert(k);}
    if(pages_->currentWidget()!=historyPage_)return;
    QDialog d(this);d.resize(1120,720);d.setWindowTitle(tr("固定目标贮藏应用 · 私有预演结果"));auto *l=column(&d);
    auto *state=label(tr("贮藏：%1\n固定目标：%2\n%3 · 贮藏内容范围 %4 个路径；冲突 %5 个。\n实际本地贮藏仍在；源 HEAD/索引/引用元数据已重核，未读取或改变工作文件。")
        .arg(qs(q.stash_oid()),qs(v.target_oid()),conflict?tr("原生私有应用出现冲突"):tr("原生私有应用未见冲突")).arg(v.stash_paths_size()).arg(v.conflicts_size()));
    state->setObjectName("flow10PreviewStatus");l->addWidget(state);
    auto *table=new QTableWidget(v.conflicts_size(),4);table->setObjectName("flow10ConflictRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setHorizontalHeaderLabels({tr("精确路径"),tr("阶段 1 · 贮藏基底"),tr("阶段 2 · 固定目标"),tr("阶段 3 · 贮藏内容")});table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);
    for(int i=0;i<v.conflicts_size();++i){const auto &r=v.conflicts(i);table->setItem(i,0,new QTableWidgetItem(qs(r.display_path())));table->setItem(i,1,new QTableWidgetItem(qs(r.base_oid())));table->setItem(i,2,new QTableWidgetItem(qs(r.target_oid())));table->setItem(i,3,new QTableWidgetItem(qs(r.stash_oid())));}l->addWidget(table,1);
    auto *scopeTable=new QTableWidget(v.stash_paths_size(),1);scopeTable->setObjectName("flow10StashPathRows");scopeTable->setEditTriggers(QAbstractItemView::NoEditTriggers);scopeTable->setHorizontalHeaderLabels({tr("完整贮藏工作内容差异范围")});scopeTable->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);
    for(int i=0;i<v.stash_paths_size();++i)scopeTable->setItem(i,0,new QTableWidgetItem(qs(v.stash_paths(i).display_path())));l->addWidget(scopeTable,1);
    l->addWidget(label(tr("此结果仅对清洁的固定目标私有工作树有效；不预测当前脏工作区、不恢复原暂存层，不写入源仓库。私有目录已结束，不是正在执行的合并或实际贮藏会话；没有合并中止、自动解决、提交、丢弃或重放入口。")));
    auto *close=button(tr("关闭（保留原贮藏）"));close->setObjectName("flow10PreviewClose");l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);d.exec();
}
