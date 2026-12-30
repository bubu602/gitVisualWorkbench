// A real editable query form stays open while its selected read-only native
// revision request is pending. No result is retained across any scope edit.
void MainWindow::openRevisionQueryInput(Kind kind){
    const bool range=kind==Kind::RevisionRange,symbolic=kind==Kind::SymbolicQuery;
    if(!range&&!symbolic&&kind!=Kind::RevisionResolve)return;
    if(!hasRepo_||active_||pending_||revisionQueryInput_)return;
    leavePreview();pages_->setCurrentWidget(historyPage_);
    const auto tree=repo_.tree_id();
    QDialog dlg(this);dlg.setWindowTitle(range?tr("提交遍历"):symbolic?tr("符号引用"):tr("解析修订表达式"));
    dlg.setObjectName("revisionEditableQuery");dlg.resize(660,380);auto *l=column(&dlg);
    QLineEdit *first=new QLineEdit(symbolic?"HEAD":"HEAD~1");first->setObjectName(range?"revisionRangeStart":symbolic?"symbolicName":"revisionExpression");l->addWidget(first);
    QLineEdit *end=nullptr;QCheckBox *merges=nullptr,*recursive=nullptr;QComboBox *type=nullptr;
    if(range){
        end=new QLineEdit("HEAD");end->setObjectName("revisionRangeEnd");l->addWidget(end);
        merges=new QCheckBox(tr("仅显示合并提交"));merges->setObjectName("revisionRangeMerges");l->addWidget(merges);
        l->addWidget(label(tr("修订范围：排除端 .. 包含端；固定拓扑顺序，显示父对象。")));
    }else if(symbolic){
        recursive=new QCheckBox(tr("递归解析"));recursive->setChecked(true);recursive->setObjectName("symbolicRecursive");l->addWidget(recursive);
        l->addWidget(label(tr("显示完整路径和短名称；分离 HEAD 显示实际对象，不修改引用。")));
    }else{
        type=new QComboBox;type->setObjectName("revisionExpectedType");for(auto t:{"commit","tree","blob","tag","object"})type->addItem(QString::fromLatin1(t));l->addWidget(type);
        l->addWidget(label(tr("只解析单一修订；有界父级表达式与对象类型校验，不执行命令参数或路径表达式。")));
    }
    auto *state=label(tr("选择参数后显式运行；查询中仍可更改选择。"),"info");state->setObjectName("revisionQueryInputStatus");l->addWidget(state);
    auto *run=button(range?tr("在提交图中查看"):symbolic?tr("查看目标"):tr("解析完整标识"));run->setObjectName("revisionQueryRun");l->addWidget(run);
    auto *close=button(tr("取消 / 关闭"));close->setObjectName("revisionQueryClose");l->addWidget(close);
    QSet<quint64> owned;
    revisionQueryInput_=&dlg;revisionQueryGeneration_=0;revisionQuerySelection_.Clear();
    auto isOwned=[&](const std::optional<Job> &job){return job&&job->kind==kind&&owned.contains(job->request.generation());};
    // An unrelated queued task owns its own generation. Never cancel or
    // delete that task merely because this dialog is no longer selected.
    auto retire=[&]{
        const bool ownActive=isOwned(active_),ownPending=isOwned(pending_);
        if(ownPending)pending_.reset();
        if(revisionQueryGeneration_!=0&&revisionQueryGeneration_==generation_&&!pending_)++generation_;
        revisionQueryGeneration_=0;revisionQuerySelection_.Clear();
        if(ownActive&&!pending_)cancelActive();
    };
    auto changed=[&]{
        retire();state->setText(tr("选择已变化，旧查询结果不会显示。请显式重新运行。"));run->setEnabled(true);
    };
    connect(first,&QLineEdit::textChanged,&dlg,[&](const QString &){changed();});
    if(end)connect(end,&QLineEdit::textChanged,&dlg,[&](const QString &){changed();});
    if(merges)connect(merges,&QCheckBox::toggled,&dlg,[&](bool){changed();});
    if(recursive)connect(recursive,&QCheckBox::toggled,&dlg,[&](bool){changed();});
    if(type)connect(type,&QComboBox::currentTextChanged,&dlg,[&](const QString &){changed();});
    connect(run,&QPushButton::clicked,&dlg,[&]{
        if(!hasRepo_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_||revisionQueryInput_!=&dlg||
            (active_&&!isOwned(active_))||(pending_&&!isOwned(pending_)))return;
        gitdock::v1::Request r;
        if(range){auto *q=r.mutable_revision_range();q->set_tree_id(tree);q->set_start(utf8(first->text()));q->set_end(utf8(end->text()));q->set_merges_only(merges->isChecked());q->set_limit(100);}
        else if(symbolic){auto *q=r.mutable_symbolic_query();q->set_tree_id(tree);q->set_name(utf8(first->text()));q->set_recursive(recursive->isChecked());}
        else{auto *q=r.mutable_revision_resolve();q->set_tree_id(tree);q->set_expression(utf8(first->text()));q->set_expected_type(utf8(type->currentText()));}
        // Bounded ownership history: at most one active and one pending
        // request exist. Trim obsolete generations before a new request.
        QSet<quint64> stillOwned;if(isOwned(active_))stillOwned.insert(active_->request.generation());if(isOwned(pending_))stillOwned.insert(pending_->request.generation());owned=std::move(stillOwned);
        revisionQueryGeneration_=generation_+1;owned.insert(revisionQueryGeneration_);revisionQuerySelection_=r;
        state->setText(tr("正在读取当前选择；更改参数会使旧结果失效。"));run->setEnabled(false);
        queue({kind,std::move(r)});
    });
    connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
    connect(&dlg,&QDialog::rejected,&dlg,[&]{if(revisionQueryInput_==&dlg){revisionQueryInput_=nullptr;retire();updateControls();}});
    connect(pages_,&QStackedWidget::currentChanged,&dlg,[&]{if(pages_->currentWidget()!=historyPage_)dlg.reject();});
    dlg.exec();
    if(revisionQueryInput_==&dlg){revisionQueryInput_=nullptr;retire();updateControls();}
}
bool MainWindow::completeRevisionQueryInput(const Job &job,bool canceled,const QString &failure){
    // Subsequent pages are issued by the verified result dialog, not this
    // input form. A canceled read must never open either result dialog.
    if(!revisionQueryInput_)return !canceled&&failure.isEmpty();
    auto *dlg=revisionQueryInput_;
    auto *state=dlg->findChild<QLabel*>("revisionQueryInputStatus");auto *run=dlg->findChild<QPushButton*>("revisionQueryRun");
    if(!state||!run)return false;
    const auto &q=job.request;
    if(revisionQueryGeneration_==0||q.generation()!=revisionQueryGeneration_||generation_!=revisionQueryGeneration_)return false;
    const bool range=job.kind==Kind::RevisionRange;
    bool same=false;
    if(range&&revisionQuerySelection_.has_revision_range()){
        auto *first=dlg->findChild<QLineEdit*>("revisionRangeStart");auto *end=dlg->findChild<QLineEdit*>("revisionRangeEnd");auto *merges=dlg->findChild<QCheckBox*>("revisionRangeMerges");
        const auto &v=q.revision_range();
        same=first&&end&&merges&&v.SerializeAsString()==revisionQuerySelection_.revision_range().SerializeAsString()&&
            v.tree_id()==repo_.tree_id()&&v.start()==utf8(first->text())&&v.end()==utf8(end->text())&&v.merges_only()==merges->isChecked();
    }else if(job.kind==Kind::SymbolicQuery&&revisionQuerySelection_.has_symbolic_query()){
        auto *name=dlg->findChild<QLineEdit*>("symbolicName");auto *recursive=dlg->findChild<QCheckBox*>("symbolicRecursive");const auto &v=q.symbolic_query();
        same=name&&recursive&&v.SerializeAsString()==revisionQuerySelection_.symbolic_query().SerializeAsString()&&
            v.tree_id()==repo_.tree_id()&&v.name()==utf8(name->text())&&v.recursive()==recursive->isChecked();
    }else if(!range&&job.kind==Kind::RevisionResolve&&revisionQuerySelection_.has_revision_resolve()){
        auto *expr=dlg->findChild<QLineEdit*>("revisionExpression");auto *type=dlg->findChild<QComboBox*>("revisionExpectedType");
        const auto &v=q.revision_resolve();
        same=expr&&type&&v.SerializeAsString()==revisionQuerySelection_.revision_resolve().SerializeAsString()&&
            v.tree_id()==repo_.tree_id()&&v.expression()==utf8(expr->text())&&v.expected_type()==utf8(type->currentText());
    }
    revisionQueryGeneration_=0;revisionQuerySelection_.Clear();
    if(!same||!hasRepo_||active_||pending_||pages_->currentWidget()!=historyPage_||canceled||!failure.isEmpty()){
        state->setText(!failure.isEmpty()?failure:tr("查询已取消或选择已变化，请重新运行。"));run->setEnabled(true);return false;
    }
    revisionQueryInput_=nullptr;dlg->accept();return true;
}
