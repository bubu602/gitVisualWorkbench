void MainWindow::openMergeStrategy(const gitdock::v1::MergeStrategyQuery *initial){
    if(!hasRepo_||active_||repo_.head_oid().empty()||repo_.shallow()||(initial&&initial->tree_id()!=repo_.tree_id()))return;
    leavePreview();pages_->setCurrentWidget(historyPage_);const auto tree=repo_.tree_id();const auto gen=generation_;
    QDialog d(this);d.resize(900,600);d.setWindowTitle(tr("固定合并策略预演"));auto *l=column(&d);
    auto *target=new QComboBox(&d);target->setObjectName("mergeStrategyTarget");target->addItem(tr("当前打开的提交：%1").arg(qs(repo_.head_oid())),qs(repo_.head_oid()));
    QStringList available;
    for(const auto &b:repo_.branches()){target->addItem(qs(b.name())+" "+qs(b.oid()).left(12),qs(b.oid()));available<<qs(b.name())+"  "+qs(b.oid());}
    l->addWidget(label(tr("固定目标")));l->addWidget(target);
    auto *refs=new QTextEdit(&d);refs->setReadOnly(true);refs->setPlainText(available.join('\n'));refs->setMaximumHeight(120);l->addWidget(refs);
    auto *source=new QTextEdit(&d);source->setObjectName("mergeStrategySources");source->setPlaceholderText(tr("每行一个本地分支的完整提交 ID；按输入顺序，最多3项"));source->setMaximumHeight(120);l->addWidget(label(tr("来源顺序（可编辑）")));l->addWidget(source);
    auto *mode=new QComboBox(&d);mode->setObjectName("mergeStrategyMode");
    mode->addItem(tr("双分支原生 merge-tree（ort）"),gitdock::v1::MERGE_STRATEGY_ORT);mode->addItem(tr("保留目标整个树（无快进的父级预览）"),gitdock::v1::MERGE_STRATEGY_KEEP_TARGET_TREE);mode->addItem(tr("有序双父级分批模拟（不是 octopus）"),gitdock::v1::MERGE_STRATEGY_ORDERED_TWO_HEAD);mode->addItem(tr("显式子树目录映射"),gitdock::v1::MERGE_STRATEGY_SUBTREE_EXPLICIT);mode->addItem(tr("recursive 兼容性（不自动替换策略）"),gitdock::v1::MERGE_STRATEGY_RECURSIVE_COMPATIBILITY);l->addWidget(mode);
    auto *prefix=new QLineEdit(&d);prefix->setObjectName("mergeStrategyPrefix");prefix->setPlaceholderText(tr("显式目标目录（仓库内相对路径）"));l->addWidget(prefix);
    auto *policy=label(tr("每次结果只在私有对象目录预演。不更新任何分支；不声明旧 recursive 或 octopus 等同当前策略。"));l->addWidget(policy);
    if(initial){int n=target->findData(qs(initial->target_oid()));if(n<0){setStatus(tr("原目标已不在当前固定候选中，请重新开始选择。"));return;}target->setCurrentIndex(n);QStringList values;for(const auto &v:initial->source_oids())values<<qs(v);source->setPlainText(values.join('\n'));n=mode->findData(initial->mode());if(n<0)return;mode->setCurrentIndex(n);prefix->setText(qs(initial->subtree_prefix()));}
    auto *intent=label(tr("若希望引入来源的无冲突修改，保留整个目标树不符合该意图。请改选原生 ort 预演（不执行合并）。"),"info");intent->setObjectName("mergeStrategyIntentWarning");intent->setWordWrap(true);l->addWidget(intent);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *run=b->addButton(tr("开始策略预演"),QDialogButtonBox::AcceptRole);run->setObjectName("mergeStrategyRun");l->addWidget(b);connect(run,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    auto update=[&]{const auto selected=mode->currentData().toInt();intent->setVisible(selected==gitdock::v1::MERGE_STRATEGY_KEEP_TARGET_TREE);const auto n=source->toPlainText().split('\n',Qt::SkipEmptyParts).size();prefix->setEnabled(selected==gitdock::v1::MERGE_STRATEGY_SUBTREE_EXPLICIT);run->setEnabled(n>=1&&n<=3&&(selected==gitdock::v1::MERGE_STRATEGY_ORDERED_TWO_HEAD||n==1)&&(selected!=gitdock::v1::MERGE_STRATEGY_SUBTREE_EXPLICIT||!prefix->text().isEmpty()));};
    connect(mode,&QComboBox::currentIndexChanged,&d,[&]{update();});connect(source,&QTextEdit::textChanged,&d,update);connect(prefix,&QLineEdit::textChanged,&d,[&]{update();});update();
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_merge_strategy();q->set_tree_id(tree);q->set_target_oid(utf8(target->currentData().toString()));for(const auto &v:source->toPlainText().split('\n',Qt::SkipEmptyParts))q->add_source_oids(utf8(v.trimmed()));
    q->set_mode(static_cast<gitdock::v1::MergeStrategyMode>(mode->currentData().toInt()));if(prefix->isEnabled())q->set_subtree_prefix(utf8(prefix->text()));queue({Kind::MergeStrategy,std::move(r)});
}
void MainWindow::showMergeStrategy(const gitdock::v1::MergeStrategyQuery &q,const gitdock::v1::MergeStrategyResult &r){
    if(!r.has_query()||r.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||r.steps_size()>q.source_oids_size()){offline(tr("策略结果与固定输入不一致"));return;}
    const auto expected=q.mode()==gitdock::v1::MERGE_STRATEGY_ORT?"native_merge_tree_two_head":q.mode()==gitdock::v1::MERGE_STRATEGY_KEEP_TARGET_TREE?"keep_target_tree_no_ff_parent_preview":q.mode()==gitdock::v1::MERGE_STRATEGY_ORDERED_TWO_HEAD?"ordered_private_two_parent_steps_not_octopus":q.mode()==gitdock::v1::MERGE_STRATEGY_SUBTREE_EXPLICIT?"explicit_native_subtree_option":"";
    if(q.mode()==gitdock::v1::MERGE_STRATEGY_RECURSIVE_COMPATIBILITY?(r.policy()!="recursive_name_recognized_no_equivalence"&&r.policy()!="recursive_name_not_confirmed_no_substitution"):r.policy()!=expected){offline(tr("策略能力响应不一致"));return;}
    const auto width=repo_.object_format()=="sha256"?64u:40u;auto valid=[width](const std::string &v){return v.size()==width&&v.find_first_not_of("0123456789abcdef")==std::string::npos;};
    std::string current=q.target_oid();bool clean=true;
    for(int i=0;i<r.steps_size();++i){const auto &s=r.steps(i);const bool stop=s.status()=="conflict_stop",contained=s.status()=="already_contained",made=s.status()=="private_two_parent_preview";
        if(!clean||s.target_oid()!=current||s.source_oid()!=q.source_oids(i)||!valid(s.base_oid())||(!stop&&!contained&&!made)||s.entries_size()>200||uint(s.entries_size())>s.total()||
            (stop&&(!s.result_tree_oid().empty()||!s.private_commit_oid().empty()||s.parents_size()))||
            (!stop&&!valid(s.result_tree_oid()))||(contained&&(s.parents_size()||!s.private_commit_oid().empty()||s.total()))||
            (made&&(!valid(s.private_commit_oid())||s.parents_size()!=2||s.parents(0)!=current||s.parents(1)!=s.source_oid()))){offline(tr("策略步骤或父级响应不一致"));return;}
        clean=!stop;if(made)current=s.private_commit_oid();
    }
    if(r.complete()!=(clean&&r.steps_size()==q.source_oids_size())){offline(tr("策略完整性响应不一致"));return;}
    if(pages_->currentWidget()!=historyPage_)return;
    QDialog d(this);d.resize(1050,680);d.setWindowTitle(tr("固定合并策略结果"));auto *l=column(&d);
    auto *head=label(q.mode()==gitdock::v1::MERGE_STRATEGY_RECURSIVE_COMPATIBILITY?(r.policy()=="recursive_name_recognized_no_equivalence"?tr("本机 Git 策略帮助识别 recursive 名称；未证明独立旧策略实现，不自动替换为 ort。"):tr("recursive 原名保留。本机策略帮助未确认名称；未自动替换为 ort。")):q.mode()==gitdock::v1::MERGE_STRATEGY_KEEP_TARGET_TREE?tr("保留完整目标树，不引入来源非冲突修改；仅预演两父级。若需要合入修改，请改选 ort。"):q.mode()==gitdock::v1::MERGE_STRATEGY_ORDERED_TWO_HEAD?tr("按顺序逐次生成临时双父级提交；不是原生 octopus，遇冲突立即停止后续。"):q.mode()==gitdock::v1::MERGE_STRATEGY_SUBTREE_EXPLICIT?tr("指定目录：%1；仅使用原生显式子树选项及所列实际变更路径。").arg(qs(q.subtree_prefix())):tr("原生双头 merge-tree；无快进的临时父级结果。"));
    head->setObjectName("mergeStrategyResultPolicy");head->setTextFormat(Qt::PlainText);l->addWidget(head);
    auto *table=new QTableWidget(r.steps_size(),6,&d);table->setObjectName("mergeStrategySteps");table->setHorizontalHeaderLabels({tr("目标"),tr("来源"),tr("共同祖先"),tr("结果树"),tr("父级/状态"),tr("变更数量")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);l->addWidget(table,1);
    auto *paths=new QTextEdit(&d);paths->setReadOnly(true);QStringList details;
    for(int i=0;i<r.steps_size();++i){const auto &s=r.steps(i);const QStringList values={qs(s.target_oid()),qs(s.source_oid()),qs(s.base_oid()),qs(s.result_tree_oid()),s.status()=="conflict_stop"?tr("冲突，后续未执行"):s.status()=="already_contained"?tr("已包含，无新父级"):tr("临时两父级：%1").arg(qs(s.private_commit_oid())),QString::number(s.total())};for(int j=0;j<6;++j)table->setItem(i,j,new QTableWidgetItem(values[j]));details<<tr("第 %1 步").arg(i+1);for(const auto &e:s.entries()){
        if(q.mode()==gitdock::v1::MERGE_STRATEGY_SUBTREE_EXPLICIT&&s.status()!="conflict_stop"){
            const auto prefix=q.subtree_prefix()+"/";
            if(e.path_key().rfind(prefix,0)!=0){offline(tr("子树路径映射响应不一致"));return;}
            details<<tr("来源相对目录映射：%1 → %2").arg(qs(e.path_key().substr(prefix.size())),qs(e.display_path()));
        }else details<<qs(e.display_path());
    }if(uint(s.entries_size())<s.total())details<<tr("仅显示前 %1 个路径").arg(s.entries_size());}
    paths->setPlainText(details.join('\n'));l->addWidget(paths,1);l->addWidget(label(tr("真实来源仓库未写入。临时结果对象已随私有视图失效；不能打开为持久化提交，也不是执行授权。")));
    auto *b=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *back=b->addButton(tr("调整策略或来源顺序"),QDialogButtonBox::ActionRole);connect(back,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(b);
    // Changing intent is an explicit new draft, never an automatic native
    // query or execution. Keep the old exact target/source pair for review.
    bool includeIncoming=false;
    if(q.mode()==gitdock::v1::MERGE_STRATEGY_KEEP_TARGET_TREE&&q.source_oids_size()==1){
        auto *change=b->addButton(tr("希望引入来源无冲突修改：改选 ort"),QDialogButtonBox::ActionRole);
        change->setObjectName("mergeStrategyIncludeIncoming");change->setAutoDefault(false);change->setDefault(false);
        connect(change,&QPushButton::clicked,&d,[&]{includeIncoming=true;d.accept();});
    }
    const auto gen=generation_;
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||q.tree_id()!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(includeIncoming){auto revised=q;revised.set_mode(gitdock::v1::MERGE_STRATEGY_ORT);revised.clear_subtree_prefix();openMergeStrategy(&revised);}
    else openMergeStrategy(&q);
}
