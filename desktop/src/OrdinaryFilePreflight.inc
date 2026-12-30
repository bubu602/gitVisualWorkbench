// GD026–031: ordinary selected-repository evidence only; no source writes.
void MainWindow::queryOrdinaryFileKeys(bool stashApply){
    if(!hasRepo_||active_||repo_.bare())return;ordinaryApplySelected_=stashApply;
    leavePreview();pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request q;q.mutable_ordinary_file_keys()->set_tree_id(repo_.tree_id());queue({Kind::OrdinaryFileKeys,std::move(q)});
}
void MainWindow::showOrdinaryFileKeys(const gitdock::v1::OrdinaryFileKeys &keys){
    using namespace gitdock::v1;
    QDialog dialog(this);dialog.resize(940,690);dialog.setWindowTitle(tr("普通文件操作 · 只读选择与预检"));auto *l=column(&dialog);
    l->addWidget(label(tr("实际私有索引快照：%1；显示 %2 个普通跟踪路径，排除 %3。%4")
        .arg(qs(keys.index_snapshot())).arg(keys.keys_size()).arg(keys.excluded()).arg(keys.truncated()?tr("列表截断；可明确输入精确路径。"):QString()),"ordinaryFileIndexStatus"));
    auto *kind=new QComboBox;kind->setObjectName("ordinaryFileKind");kind->addItems({tr("GD026 恢复文件"),tr("GD027 移动与重命名"),tr("GD028 移除跟踪"),tr("GD029 清理所选候选"),tr("GD031 新建贮藏范围"),tr("GD030 应用贮藏预检")});l->addWidget(kind);
    auto *list=new QListWidget;list->setObjectName("ordinaryFileTrackedKeys");list->setSelectionMode(QAbstractItemView::ExtendedSelection);l->addWidget(list);
    for(const auto &key:keys.keys()){
        auto *item=new QListWidgetItem(qs(key.display_path())+" · "+qs(key.index_oid()).left(12),list);
        item->setData(Qt::UserRole,QByteArray(key.path_key().data(),static_cast<qsizetype>(key.path_key().size())));
    }
    auto *explicitKeys=new QTextEdit;explicitKeys->setObjectName("ordinaryFileExplicitKeys");explicitKeys->setAcceptRichText(false);explicitKeys->setPlaceholderText(tr("也可明确输入精确相对路径，一行一个（未跟踪候选不读内容）"));explicitKeys->setMaximumHeight(80);l->addWidget(explicitKeys);
    auto *target=new QLineEdit;target->setObjectName("ordinaryFileTarget");target->setPlaceholderText(tr("重命名目标相对路径（仅核对占用）"));l->addWidget(target);
    auto *source=new QLineEdit;source->setObjectName("ordinaryFileSourceOid");source->setPlaceholderText(tr("恢复来源完整提交 ID，留空表示当前索引"));l->addWidget(source);
    auto *stash=new QLineEdit(ordinaryApplySelected_?ordinaryStashOid_:QString());stash->setObjectName("ordinaryFileStashOid");stash->setPlaceholderText(tr("明确选择的本地贮藏完整 OID"));l->addWidget(stash);
    auto *keep=new QCheckBox(tr("贮藏预检：保留暂存区"));keep->setObjectName("ordinaryFileKeepIndex");keep->setChecked(true);l->addWidget(keep);
    auto *untracked=new QCheckBox(tr("贮藏预检：包含明确选择的未跟踪路径"));untracked->setObjectName("ordinaryFileIncludeUntracked");l->addWidget(untracked);
    auto *raw=new QCheckBox(tr("另行授权所选普通跟踪文件的原始字节比较（最多 4 个；不显示内容）"));raw->setObjectName("ordinaryFileRawConsent");l->addWidget(raw);
    kind->setCurrentIndex(ordinaryApplySelected_?5:0);
    auto update=[&]{const int k=kind->currentIndex();target->setEnabled(k==1);source->setEnabled(k==0);stash->setEnabled(k==5);keep->setEnabled(k==4);untracked->setEnabled(k==4);};
    connect(kind,&QComboBox::currentIndexChanged,&dialog,[&](int){update();});update();
    l->addWidget(label(tr("索引和配置进行独立只读核对；默认不读取工作树内容。即便原始字节一致也不是有效 Git 状态。未跟踪路径只检查所选路径和索引关系，不推断完整清理清单。普通仓库写入仍未授权。")));
    auto *run=button(tr("核对实际所选路径"));run->setObjectName("ordinaryFilePlanRun");l->addWidget(run);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=keys.tree_id())return;
    QSet<QByteArray> selected;
    for(auto *item:list->selectedItems())selected.insert(item->data(Qt::UserRole).toByteArray());
    for(const auto &p:explicitKeys->toPlainText().split('\n',Qt::SkipEmptyParts))selected.insert(p.toUtf8());
    if(selected.size()>8||(raw->isChecked()&&selected.size()>4)){setStatus(tr("最多 8 个明确选择；原始字节授权最多 4 个。"));return;}
    const auto k=kind->currentIndex();if(k!=5&&selected.isEmpty()){setStatus(tr("请选择实际路径"));return;}
    if(raw->isChecked()){
        QMessageBox consent(QMessageBox::Question,tr("原始文件字节读取授权"),
            tr("仅允许对本次明确选中的普通跟踪路径进行有上限的双重只读观察。通过独立身份、索引、本地配置和属性证明才会读取；不显示原始内容或执行操作。未跟踪和目标路径仍为元数据观察。"),QMessageBox::Yes|QMessageBox::Cancel,this);
        consent.setObjectName("ordinaryFileRawConfirm");consent.setDefaultButton(QMessageBox::Cancel);
        if(consent.exec()!=QMessageBox::Yes||!hasRepo_||active_||repo_.tree_id()!=keys.tree_id())return;
    }
    Request q;auto *v=q.mutable_ordinary_file_plan();v->set_tree_id(keys.tree_id());v->set_kind(static_cast<OrdinaryFileKind>(k+1));
    QList<QByteArray> ordered=selected.values();std::sort(ordered.begin(),ordered.end());
    for(const auto &key:ordered)v->add_selected_keys(key.constData(),static_cast<size_t>(key.size()));
    if(k==1){auto b=target->text().toUtf8();v->set_target_key(b.constData(),static_cast<size_t>(b.size()));}
    if(k==0)v->set_source_oid(utf8(source->text().trimmed()));
    if(k==5)v->set_stash_oid(utf8(stash->text().trimmed()));
    v->set_explicit_raw_consent(raw->isChecked());v->set_keep_index(k==4&&keep->isChecked());v->set_include_untracked(k==4&&untracked->isChecked());
    ordinaryFileInput_=*v;queue({Kind::OrdinaryFilePlan,std::move(q)});
}
void MainWindow::showOrdinaryFilePlan(const gitdock::v1::OrdinaryFilePlan &plan){
    using namespace gitdock::v1;
    QDialog dialog(this);dialog.resize(1050,620);dialog.setWindowTitle(tr("普通文件操作 · 实际只读预检"));auto *l=column(&dialog);
    auto *status=label(tr("实际 HEAD：%1\n索引：%2；本地配置：%3；固定锁标记：%4\n普通仓库执行禁止；有效 Git 状态未知；须另有持久备份与写入授权。")
        .arg(qs(plan.head_oid()),plan.index_verified()?tr("已观察"):tr("未核验"),plan.local_config_verified()?tr("已观察"):tr("未核验"),
            plan.fixed_lock_markers_absent()?tr("观察时未发现"):tr("发现标记")));
    status->setObjectName("ordinaryFilePlanStatus");l->addWidget(status);
    const auto entry=[&](const OrdinaryFileObservation &r){
        switch(r.entry_kind()){case ORDINARY_ENTRY_KIND_MISSING:return tr("不存在");case ORDINARY_ENTRY_KIND_REGULAR:return tr("普通文件");case ORDINARY_ENTRY_KIND_DIRECTORY:return tr("目录");case ORDINARY_ENTRY_KIND_UNSAFE:return tr("链接/别名/特殊/阻塞");default:return tr("未知");}
    };
    const auto raw=[&](const OrdinaryFileObservation &r){
        switch(r.raw_evidence()){case ORDINARY_RAW_EVIDENCE_EQUAL:return tr("原始字节相同");case ORDINARY_RAW_EVIDENCE_DIFFERENT:return tr("原始字节不同");case ORDINARY_RAW_EVIDENCE_UNAVAILABLE:return tr("不可用/未读取");default:return tr("未授权读取");}
    };
    auto *rows=new QTableWidget(plan.rows_size(),7);rows->setObjectName("ordinaryFilePlanRows");l->addWidget(rows);rows->setEditTriggers(QAbstractItemView::NoEditTriggers);
    rows->setHorizontalHeaderLabels({tr("所选路径"),tr("索引记录"),tr("工作区元数据"),tr("暂存差异"),tr("原始观察"),tr("恢复来源"),tr("预检范围")});rows->horizontalHeader()->setStretchLastSection(true);
    for(int i=0;i<plan.rows_size();++i){const auto &r=plan.rows(i);
        const QString index=r.regular_index_member()?qs(r.index_oid()).left(12):r.index_occupied()?tr("存在/不支持"):tr("无匹配");
        const QString source=r.source_checked()?(r.source_present()?qs(r.source_blob_oid()).left(12):tr("缺失；可能删除")):tr("未检查");
        const QStringList cells={qs(r.display_path()),index,entry(r)+(r.entry_kind()==ORDINARY_ENTRY_KIND_REGULAR?tr(" · %1 字节").arg(r.observed_size()):QString()),
            r.staged_delta()?tr("存在"):tr("未检测到"),raw(r),source,r.selected_in_scope()?tr("纳入预检"):tr("不在范围")};
        for(int j=0;j<cells.size();++j){auto *item=new QTableWidgetItem(cells[j]);item->setToolTip(qs(r.note()));rows->setItem(i,j,item);}
    }
    if(plan.has_target()){
        const auto &t=plan.target();l->addWidget(label(tr("目标：%1；元数据：%2；索引占用：%3；路径重叠：%4")
          .arg(qs(t.display_path()),entry(t),t.index_occupied()?tr("是"):tr("否"),plan.target_overlap()?tr("是"):tr("否")),"ordinaryFileTargetStatus"));
    }
    if(!plan.stash_oid().empty()){
        QStringList paths;for(const auto &p:plan.stash_paths())paths<<qs(p.display_path());
        l->addWidget(label(tr("真实贮藏 OID：%1；首父树差异：%2；%3")
          .arg(qs(plan.stash_oid()),paths.join(", "),plan.stash_paths_complete()?tr("所示范围完整"):tr("范围有限/额外父提交未展开")),"ordinaryFileStashStatus"));
    }
    auto *hazards=new QTextEdit;hazards->setObjectName("ordinaryFileHazards");hazards->setReadOnly(true);QStringList notes;for(const auto &s:plan.hazards())notes<<qs(s);hazards->setPlainText(notes.join("\n"));hazards->setMaximumHeight(130);l->addWidget(hazards);
    QString action;
    auto *again=button(tr("重新核对实际现场"));again->setObjectName("ordinaryFileRecheck");l->addWidget(again);connect(again,&QPushButton::clicked,&dialog,[&]{action="recheck";dialog.accept();});
    auto *fresh=button(tr("修改选择并重新预检"));l->addWidget(fresh);connect(fresh,&QPushButton::clicked,&dialog,[&]{action="new";dialog.accept();});
    if(plan.kind()==ORDINARY_FILE_KIND_STASH_CREATE&&ordinaryFileInput_.keep_index()&&!ordinaryFileInput_.include_untracked()&&repo_.head_ref()=="refs/heads/main"&&!repo_.head_oid().empty()){
        auto *stashKeep=button(tr("进一步复核首次贮藏（仅已暂存修改，保留暂存区）"));stashKeep->setObjectName("ordinaryStashKeepReview");l->addWidget(stashKeep);
        connect(stashKeep,&QPushButton::clicked,&dialog,[&]{action="stashkeep";dialog.accept();});
    }
    if(plan.kind()==ORDINARY_FILE_KIND_MOVE&&ordinaryFileInput_.selected_keys_size()==1&&plan.rows_size()==1&&plan.rows(0).regular_index_member()&&plan.has_target()&&plan.target().entry_kind()==ORDINARY_ENTRY_KIND_MISSING&&!plan.target().index_occupied()&&!plan.target_overlap()){
        auto *move=button(tr("独立私有移动与持久备份复核（不执行源移动）"));move->setObjectName("ordinaryPrivateMoveReview");l->addWidget(move);connect(move,&QPushButton::clicked,&dialog,[&]{action="privatemove";dialog.accept();});
    }
    auto *close=button(tr("关闭（不执行）"));close->setObjectName("ordinaryFileClose");l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=plan.tree_id())return;
    if(action=="privatemove"){
        const auto selection=ordinaryFileInput_;const auto gen=generation_;
        QMessageBox consent(QMessageBox::Question,tr("选中文件私有移动预演"),tr("只读取本次明确所选跟踪文件，并核对空目标目录的元数据。真实 Git 移动仅在独立私有副本执行；不会移动源文件、修改源索引或覆盖目标。"),QMessageBox::Yes|QMessageBox::No,this);consent.setDefaultButton(QMessageBox::No);
        if(consent.exec()!=QMessageBox::Yes||generation_!=gen||!hasRepo_||active_||repo_.tree_id()!=selection.tree_id()||selection.selected_keys_size()!=1)return;
        Request q;auto *v=q.mutable_ordinary_move_review();v->set_tree_id(selection.tree_id());v->set_source_path(selection.selected_keys(0));v->set_destination_path(selection.target_key());v->set_explicitly_read_selected(true);queue({Kind::OrdinaryMoveReview,std::move(q)});return;
    }
    if(action=="stashkeep"){const auto root=qs(repo_.root());if(showOrdinaryBornDialog(this,gitPath_,root,{},qs(repo_.head_oid()),QString{},false,true))openTrusted(root);return;}
    if(action=="new"){queryOrdinaryFileKeys();return;}
    if(action=="recheck"&&ordinaryFileInput_.tree_id()==plan.tree_id()&&ordinaryFileInput_.kind()==plan.kind()){
        if(ordinaryFileInput_.explicit_raw_consent()){
            QMessageBox consent(QMessageBox::Question,tr("重新读取原始字节授权"),tr("仅重复观察上次明确选择且仍符合证明的普通跟踪文件，不产生任何写入。"),QMessageBox::Yes|QMessageBox::Cancel,this);
            consent.setDefaultButton(QMessageBox::Cancel);if(consent.exec()!=QMessageBox::Yes||!hasRepo_||active_||repo_.tree_id()!=plan.tree_id())return;
        }
        Request q;auto *v=q.mutable_ordinary_file_recheck();*v->mutable_input()=ordinaryFileInput_;v->set_plan_id(plan.plan_id());queue({Kind::OrdinaryFileRecheck,std::move(q)});
    }
}
void MainWindow::queryOrdinaryStashChoices(){
    if(!hasRepo_||active_||repo_.bare())return;leavePreview();pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request q;q.mutable_ordinary_stash_choices()->set_tree_id(repo_.tree_id());queue({Kind::OrdinaryStashChoices,std::move(q)});
}
void MainWindow::showOrdinaryStashChoices(const gitdock::v1::OrdinaryStashChoices &choices){
    QDialog dialog(this);dialog.resize(850,400);dialog.setWindowTitle(tr("实际本地贮藏 · 只读选择"));auto *l=column(&dialog);
    l->addWidget(label(tr("当前本地贮藏记录：%1；%2。不应用、不丢弃、不创建分支。").arg(choices.choices_size()).arg(choices.truncated()?tr("有限列表"):tr("已观察"))));
    auto *list=new QListWidget;list->setObjectName("ordinaryStashChoices");l->addWidget(list);
    for(const auto &stash:choices.choices()){
        QStringList parents;for(const auto &p:stash.parents())parents<<qs(p).left(12);
        auto *item=new QListWidgetItem(qs(stash.oid())+" · "+parents.join(", "),list);item->setData(Qt::UserRole,qs(stash.oid()));
    }
    auto *run=button(tr("按所选贮藏预检"));run->setObjectName("ordinaryStashSelect");run->setEnabled(false);l->addWidget(run);
    connect(list,&QListWidget::currentItemChanged,&dialog,[&](QListWidgetItem *item,QListWidgetItem*){run->setEnabled(item!=nullptr);});
    connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=choices.tree_id()||!list->currentItem())return;
    ordinaryStashOid_=list->currentItem()->data(Qt::UserRole).toString();queryOrdinaryFileKeys(true);
}
