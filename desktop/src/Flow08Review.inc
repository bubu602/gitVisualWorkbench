// FLOW-08 read-only detached containment and registered branch occupancy route.
void MainWindow::requestFlow08Review(){
    if(!hasRepo_||active_||repo_.bare()||repo_.head_oid().empty()||repo_.shallow())return;
    leavePreview();pages_->setCurrentWidget(historyPage_);const auto tree=repo_.tree_id(),head=repo_.head_oid();
    QDialog d(this);d.setWindowTitle(tr("分支保护 · 完整固定尖端复核"));d.resize(820,410);auto *l=column(&d);
    l->addWidget(label(tr("只读：列出不包含在本地分支中的 HEAD 提交，并区分标签、远程跟踪引用和其他工作树尖端覆盖。查询不会创建、检出或删除分支。")));
    auto *name=new QLineEdit;name->setObjectName("flow08PreserveName");name->setPlaceholderText(tr("可选：分离尖端保留分支名"));name->setVisible(repo_.head_ref().empty());l->addWidget(name);
    auto *branch=new QComboBox;branch->setObjectName("flow08InspectBranch");branch->addItem(tr("不检查分支占用"),QString());
    for(const auto &ref:repo_.branches())if(ref.name().rfind("refs/heads/",0)==0)branch->addItem(qs(ref.name()),qs(ref.oid()));l->addWidget(branch);
    auto *run=button(tr("复核尖端与分支占用"));run->setObjectName("flow08ReviewRun");l->addWidget(run);connect(run,&QPushButton::clicked,&d,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||repo_.head_oid()!=head)return;
    gitdock::v1::Request req;auto *q=req.mutable_flow08_review();q->set_tree_id(tree);q->set_expected_head_oid(head);
    if(repo_.head_ref().empty())q->set_preserve_branch(utf8(name->text()));
    if(branch->currentIndex()>0){q->set_inspect_branch(utf8(branch->currentText().mid(11)));q->set_expected_branch_oid(utf8(branch->currentData().toString()));}
    queue({Kind::Flow08Review,std::move(req)});
}
void MainWindow::showFlow08Review(const gitdock::v1::Flow08ReviewQuery &q,const gitdock::v1::Flow08Review &v){
    const auto n=repo_.object_format()=="sha256"?64u:40u;
    auto valid=[n](const std::string &x){return x.size()==n&&x.find_first_not_of("0123456789abcdef")==std::string::npos&&x.find_first_not_of('0')!=std::string::npos;};
    if(!v.has_query()||v.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||q.expected_head_oid()!=repo_.head_oid()||v.current_head_oid()!=repo_.head_oid()||
        v.current_branch()!=repo_.head_ref()||v.detached()!=repo_.head_ref().empty()||!v.complete()||v.write_allowed()||v.local_uncontained_count()!=uint32_t(v.commits_size())||v.commits_size()>500||
        v.uncontained_observed_count()>v.local_uncontained_count()||v.occupied_worktrees_size()>200||(!q.inspect_branch().empty()&&q.expected_branch_oid()!=v.branch_tip_oid())){
        offline(tr("分支保护只读复核范围不一致"));return;}
    if(v.preserve_status()!="not_requested"&&v.preserve_status()!="name_available"&&v.preserve_status()!="name_collision"){offline(tr("保留名称状态无效"));return;}
    if(v.branch_status()!="not_requested"&&v.branch_status()!="occupied"&&v.branch_status()!="merged_unoccupied"&&v.branch_status()!="unmerged"){offline(tr("分支占用状态无效"));return;}
    QSet<QString> ids;uint32_t uncovered=0;for(const auto &r:v.commits()){
        if(!valid(r.oid())||ids.contains(qs(r.oid()))){offline(tr("不归属提交身份重复或无效"));return;}ids.insert(qs(r.oid()));
        if(!r.remote_tracking_contains()&&!r.tag_contains()&&!r.other_worktree_contains())++uncovered;
    }
    if(uncovered!=v.uncontained_observed_count()||(!v.detached()&&v.commits_size())){offline(tr("完整提交计数不一致"));return;}
    if(pages_->currentWidget()!=historyPage_)return;const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("分离提交及工作树占用 · 只读结果"));d.resize(1100,760);auto *l=column(&d);
    QString status=tr("固定 HEAD：%1\n%2；不被本地分支包含 %3 个提交，且未被本次观察的标签/远程跟踪引用/其他工作树尖端覆盖 %4 个。\n本地分支 %5；远程跟踪引用 %6；标签 %7。")
        .arg(qs(v.current_head_oid()),v.detached()?tr("分离 HEAD"):qs(v.current_branch())).arg(v.local_uncontained_count()).arg(v.uncontained_observed_count()).arg(v.local_branch_count()).arg(v.remote_tracking_ref_count()).arg(v.tag_ref_count());
    auto *info=label(status);info->setObjectName("flow08ReviewStatus");l->addWidget(info);
    l->addWidget(label(v.preserve_status()=="name_available"?tr("保留分支名称未见冲突；这不是创建授权，请单独进入分离提交保护事务。"):v.preserve_status()=="name_collision"?tr("保留分支名称冲突；不会离开或写入。"):tr("未检查保留分支名称。")));
    auto *commits=new QTableWidget(v.commits_size(),4);commits->setObjectName("flow08CommitRows");commits->setEditTriggers(QAbstractItemView::NoEditTriggers);
    commits->setHorizontalHeaderLabels({tr("不被本地分支包含的完整提交"),tr("标签包含"),tr("本地远程跟踪包含"),tr("其他工作树包含")});commits->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);
    for(int i=0;i<v.commits_size();++i){const auto &r=v.commits(i);commits->setItem(i,0,new QTableWidgetItem(qs(r.oid())));commits->setItem(i,1,new QTableWidgetItem(r.tag_contains()?tr("是"):tr("否")));commits->setItem(i,2,new QTableWidgetItem(r.remote_tracking_contains()?tr("是"):tr("否")));commits->setItem(i,3,new QTableWidgetItem(r.other_worktree_contains()?tr("是"):tr("否")));}
    l->addWidget(commits,1);
    auto *branch=label(v.branch_status()=="occupied"?tr("所查分支被工作树占用，禁止删除；固定尖端 %1。").arg(qs(v.branch_tip_oid())):
        v.branch_status()=="unmerged"?tr("所查分支未被当前 HEAD 合并，禁止默认删除。"):v.branch_status()=="merged_unoccupied"?tr("所查分支已合并，当前登记未见占用；仍需独立删除预检和授权。"):tr("未检查删除目标。"));
    branch->setObjectName("flow08BranchState");l->addWidget(branch);
    auto *table=new QTableWidget(v.occupied_worktrees_size(),4);table->setObjectName("flow08OccupiedRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->setHorizontalHeaderLabels({tr("登记路径（脱敏）"),tr("分支"),tr("固定 HEAD"),tr("状态")});table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);l->addWidget(table,1);
    QSet<QByteArray> seen;
    for(int i=0;i<v.occupied_worktrees_size();++i){const auto &r=v.occupied_worktrees(i);const QByteArray key=QByteArray::fromStdString(r.path_key());
        if(key.isEmpty()||key.size()>8192||key.contains('\0')||seen.contains(key)||r.branch().empty()||!valid(r.head_oid())){offline(tr("占用工作树身份无效"));return;}
        seen.insert(key);table->setItem(i,0,new QTableWidgetItem(qs(r.display_path())));table->setItem(i,1,new QTableWidgetItem(qs(r.branch())));table->setItem(i,2,new QTableWidgetItem(qs(r.head_oid())));table->setItem(i,3,new QTableWidgetItem(r.locked()?tr("已锁定"):r.prunable()?tr("可能失效"):r.current_path()?tr("当前路径"):tr("已登记")));
    }
    l->addWidget(label(tr("以上不是全部可恢复性判断：未检查其他引用类别、引用日志、外部仓库或服务器。无创建、切换、删除执行权。")));
    auto *open=button(tr("打开所选登记工作树（只读）"));open->setObjectName("flow08OpenOccupied");open->setEnabled(false);l->addWidget(open);
    auto canOpen=[&]{int row=table->currentRow();if(row<0||row>=v.occupied_worktrees_size()||table->selectedItems().isEmpty())return false;const auto &r=v.occupied_worktrees(row);return !r.bare()&&!r.locked()&&!r.prunable()&&!r.current_path();};
    connect(table,&QTableWidget::itemSelectionChanged,&d,[&]{open->setEnabled(canOpen());});connect(open,&QPushButton::clicked,&d,&QDialog::accept);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||repo_.tree_id()!=q.tree_id()||!canOpen())return;
    const auto key=v.occupied_worktrees(table->currentRow()).path_key();const auto path=qs(key);
    if(utf8(path)!=key||!QDir::isAbsolutePath(path)){setStatus(tr("登记路径无法无损转换，请从工作树列表重查。"));return;}
    QMessageBox trust(QMessageBox::Warning,tr("确认可信关联工作树"),tr("只打开明确选中的登记路径 %1；不会切换分支、删除或改变文件。").arg(visiblePath(path)),QMessageBox::Yes|QMessageBox::Cancel,this);
    trust.setTextFormat(Qt::PlainText);trust.setDefaultButton(QMessageBox::Cancel);
    if(trust.exec()!=QMessageBox::Yes||active_||!hasRepo_||repo_.tree_id()!=q.tree_id()||gen!=generation_)return;
    gitdock::v1::Request req;auto *openq=req.mutable_worktree_open();openq->set_tree_id(q.tree_id());openq->set_path_key(key);openq->set_trusted(true);queue({Kind::OpenRelatedWorktree,std::move(req)});
}
