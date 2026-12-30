// GD035 persistent local branches. This view mirrors the existing canonical
// quick list, never owns a separate selection authority or a write request.
void MainWindow::buildBranchManagementPage(){
    branchManagementPage_=new QWidget;branchManagementPage_->setObjectName("branchManagementPage");branchManagementPage_->setAccessibleName(tr("本地分支管理"));
    auto *outer=column(branchManagementPage_,16);outer->setSpacing(10);
    auto *heading=new QHBoxLayout;heading->addWidget(label(tr("本地分支"),"title"));heading->addStretch();
    auto *back=button(tr("返回历史"));heading->addWidget(back);connect(back,&QPushButton::clicked,historyNav_,&QPushButton::click);outer->addLayout(heading);
    auto *intro=label(tr("查看仓库本地引用、所选上游与工作树占用。选择和比较不改变工作树；不查询服务器。"),"info");intro->setTextFormat(Qt::PlainText);outer->addWidget(intro);outer->addWidget(line());
    auto *split=new QSplitter(Qt::Horizontal);split->setObjectName("branchManagementSplit");split->setChildrenCollapsible(false);
    auto *left=new QWidget;left->setMinimumWidth(220);auto *list=column(left,8);list->addWidget(label(tr("本地引用列表"),"section"));
    branchManagementFilter_=new QLineEdit;branchManagementFilter_->setObjectName("branchManagementFilter");branchManagementFilter_->setPlaceholderText(tr("筛选本地分支"));list->addWidget(branchManagementFilter_);
    branchManagementSummary_=label({},"info");branchManagementSummary_->setObjectName("branchManagementSummary");branchManagementSummary_->setWordWrap(true);list->addWidget(branchManagementSummary_);
    branchManagementRows_=new QTableWidget(0,3);auto *rows=branchManagementRows_;rows->setObjectName("branchManagementRows");rows->setSelectionBehavior(QAbstractItemView::SelectRows);rows->setSelectionMode(QAbstractItemView::SingleSelection);rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->verticalHeader()->hide();rows->horizontalHeader()->setMinimumSectionSize(55);
    rows->setHorizontalHeaderLabels({tr("分支"),tr("上游状态"),tr("相对当前")});rows->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);rows->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Interactive);rows->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Interactive);rows->setColumnWidth(1,110);rows->setColumnWidth(2,100);list->addWidget(rows,1);split->addWidget(left);
    auto *right=new QWidget;auto *detail=column(right,10);detail->addWidget(label(tr("所选分支详情"),"section"));
    branchManagementDetails_=label({},"info");branchManagementDetails_->setObjectName("branchManagementDetails");branchManagementDetails_->setTextFormat(Qt::PlainText);branchManagementDetails_->setWordWrap(true);branchManagementDetails_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Preferred);detail->addWidget(branchManagementDetails_);
    detail->addWidget(label(tr("完整尖端对象")));
    branchManagementOid_=new QLineEdit;branchManagementOid_->setObjectName("branchManagementOid");branchManagementOid_->setReadOnly(true);detail->addWidget(branchManagementOid_);
    auto makeAction=[&](const QString &title,const char *name,bool primary=false){auto *b=button(title,primary);b->setObjectName(name);detail->addWidget(b);return b;};
    branchManagementCopy_=makeAction(tr("复制完整尖端对象"),"branchManagementCopy");
    branchManagementRefCopy_=makeAction(tr("复制完整分支引用"),"branchManagementRefCopy");
    branchManagementRefresh_=makeAction(tr("复核所选详情"),"branchManagementRefresh");
    branchManagementCompare_=makeAction(tr("与当前分支比较"),"branchManagementCompare",true);
    branchManagementOpen_=makeAction(tr("打开占用工作树"),"branchManagementOpen");
    branchManagementSwitch_=makeAction(tr("同尖端切换"),"branchManagementSwitch");branchManagementSwitch_->setToolTip(tr("仅现有受限同尖端流程：先备份，再独立确认。"));
    branchManagementDelete_=makeAction(tr("删除已合并分支"),"branchManagementDelete");branchManagementDelete_->setToolTip(tr("仅现有受限删除流程：先备份，再独立确认。"));
    detail->addWidget(label(tr("不同树切换、服务器同步状态及其他未开放的写入不在此页执行。"),"info"));detail->addStretch();
    auto *scroll=new QScrollArea;scroll->setObjectName("branchManagementDetailsScroll");scroll->setWidget(right);scroll->setWidgetResizable(true);scroll->setFrameShape(QFrame::NoFrame);scroll->setMinimumWidth(210);split->addWidget(scroll);split->setStretchFactor(0,3);split->setStretchFactor(1,2);split->setSizes({580,420});outer->addWidget(split,1);pages_->addWidget(branchManagementPage_);
    connect(branchManagementFilter_,&QLineEdit::textChanged,this,&MainWindow::updateBranchManagementPage);
    const auto synchronizeSelection=[this]{
        if(pages_->currentWidget()!=branchManagementPage_)return;
        const int row=branchManagementRows_->currentRow();const auto *selected=row>=0?branchManagementRows_->item(row,0):nullptr;
        const auto picked=branchManagementRows_->selectionModel()->selectedRows(0);
        if(!selected||picked.size()!=1||picked.front().row()!=row||branchManagementRows_->isRowHidden(row)){
            branchManagementOid_->clear();branchManagementDetails_->setText(tr("选择与当前行不一致，请重新选择。"));
            for(auto *action:{branchManagementRefresh_,branchManagementCopy_,branchManagementRefCopy_,branchManagementCompare_,branchManagementOpen_,branchManagementSwitch_,branchManagementDelete_})action->setEnabled(false);
            return;
        }
        const auto ref=selected->data(Qt::UserRole+1).toString(),oid=selected->data(Qt::UserRole).toString();
        for(int i=0;i<branches_->count();++i){auto *item=branches_->item(i);if(item->data(Qt::UserRole+1).toString()==ref&&item->data(Qt::UserRole).toString()==oid){
            if(branches_->currentItem()!=item)branches_->setCurrentItem(item);
            else if(branchManagementCurrent())updateBranchManagementPage();
            else if(!active_)queryBranchSelection();
            break;
        }}
    };
    connect(rows,&QTableWidget::itemSelectionChanged,this,synchronizeSelection);
    connect(rows,&QTableWidget::currentCellChanged,this,synchronizeSelection);
    connect(branchManagementRefresh_,&QPushButton::clicked,this,[this]{
        const auto picked=branchManagementRows_->selectionModel()->selectedRows(0);
        const auto row=branchManagementRows_->currentRow();const auto *item=branches_->currentItem();const auto *selected=row>=0?branchManagementRows_->item(row,0):nullptr;
        if(branchManagementRefresh_->isEnabled()&&picked.size()==1&&picked.front().row()==row&&item&&selected&&!branchManagementRows_->isRowHidden(row)&&selected->data(Qt::UserRole)==item->data(Qt::UserRole)&&selected->data(Qt::UserRole+1)==item->data(Qt::UserRole+1))queryBranchSelection();
    });
    connect(branchManagementCopy_,&QPushButton::clicked,this,[this]{if(branchManagementCurrent())QApplication::clipboard()->setText(qs(branchSelection_.selection().expected_tip_oid()));});
    connect(branchManagementRefCopy_,&QPushButton::clicked,this,[this]{if(branchManagementCurrent())QApplication::clipboard()->setText(qs(branchSelection_.selection().selected_ref()));});
    connect(branchManagementCompare_,&QPushButton::clicked,this,[this]{if(branchManagementCurrent()&&branchSelectionCompare_->isEnabled())branchSelectionCompare_->click();});
    connect(branchManagementOpen_,&QPushButton::clicked,this,[this]{if(branchManagementCurrent()&&branchSelectionOpen_->isEnabled())branchSelectionOpen_->click();});
    auto guarded=[this](const char *name){if(branchManagementCurrent())if(auto *action=findChild<QPushButton*>(name))if(action->isEnabled())action->click();};
    connect(branchManagementSwitch_,&QPushButton::clicked,this,[guarded]{guarded("ordinarySameTipSwitchSelected");});
    connect(branchManagementDelete_,&QPushButton::clicked,this,[guarded]{guarded("ordinaryDeleteSelected");});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=branchManagementPage_)branchManagementGeneration_=0;updateBranchManagementPage();});
    updateBranchManagementPage();
}
bool MainWindow::branchManagementCurrent() const{
    if(!hasRepo_||active_||pages_->currentWidget()!=branchManagementPage_||branchManagementGeneration_!=generation_||!branchSelection_.has_selection()||!branchSelection_.source_unchanged()||!branchSelection_.local_only()||branchSelection_.last_fetch_known())return false;
    const auto *item=branches_->currentItem();const auto row=branchManagementRows_->currentRow();const auto *selected=row>=0?branchManagementRows_->item(row,0):nullptr;const auto &q=branchSelection_.selection();
    const auto picked=branchManagementRows_->selectionModel()->selectedRows(0);
    return item&&selected&&picked.size()==1&&picked.front().row()==row&&!branchManagementRows_->isRowHidden(row)&&q.tree_id()==repo_.tree_id()&&q.expected_head_oid()==repo_.head_oid()&&qs(q.selected_ref())==item->data(Qt::UserRole+1).toString()&&qs(q.expected_tip_oid())==item->data(Qt::UserRole).toString()&&selected->data(Qt::UserRole+1)==item->data(Qt::UserRole+1)&&selected->data(Qt::UserRole)==item->data(Qt::UserRole);
}
void MainWindow::openBranchManagementPage(){
    if(!hasRepo_||active_||pages_->currentWidget()==branchManagementPage_)return;
    leavePreview();branchManagementGeneration_=0;branchManagementFilter_->clear();pages_->setCurrentWidget(branchManagementPage_);updateBranchManagementPage();
    if(branches_->currentItem())queryBranchSelection();
    branchManagementFilter_->setFocus();
}
void MainWindow::updateBranchManagementPage(){
    if(!branchManagementPage_)return;
    branchManagementNav_->setEnabled(hasRepo_&&!active_);
    auto *rows=branchManagementRows_;const bool current=pages_->currentWidget()==branchManagementPage_;
    const auto inventory=hasRepo_?repo_.SerializeAsString():std::string();
    const QSignalBlocker blocked(rows);
    if(inventory!=branchManagementInventory_){
        branchManagementInventory_=inventory;rows->setRowCount(0);
        if(hasRepo_)for(const auto &b:repo_.branches()){
            const int n=rows->rowCount();rows->insertRow(n);const auto full=qs(b.name()),oid=qs(b.oid());auto *item=new QTableWidgetItem(full.startsWith("refs/heads/")?full.mid(11):full);
            item->setData(Qt::UserRole,oid);item->setData(Qt::UserRole+1,full);item->setToolTip(QStringLiteral("<qt>%1<br>%2</qt>").arg(full.toHtmlEscaped(),oid.toHtmlEscaped()));item->setData(Qt::AccessibleTextRole,full);
            if(b.name()==repo_.head_ref()){auto font=item->font();font.setBold(true);item->setFont(font);}
            rows->setItem(n,0,item);rows->setItem(n,1,new QTableWidgetItem);rows->setItem(n,2,new QTableWidgetItem);
        }
    }
    const auto *quick=branches_->currentItem();int selectedRow=-1,visible=0;
    for(int i=0;i<rows->rowCount();++i){
        auto *item=rows->item(i,0);const auto full=item->data(Qt::UserRole+1).toString();const bool visibleRow=full.contains(branchManagementFilter_->text().trimmed(),Qt::CaseInsensitive);rows->setRowHidden(i,!visibleRow);visible+=visibleRow;
        if(visibleRow&&quick&&quick->data(Qt::UserRole+1)==item->data(Qt::UserRole+1)&&quick->data(Qt::UserRole)==item->data(Qt::UserRole))selectedRow=i;
        rows->item(i,1)->setText(tr("未复核"));rows->item(i,1)->setToolTip({});rows->item(i,1)->setData(Qt::AccessibleTextRole,QString());rows->item(i,2)->setText(full==qs(repo_.head_ref())?tr("当前"):tr("未复核"));rows->item(i,2)->setToolTip({});
    }
    if(selectedRow>=0){rows->selectRow(selectedRow);rows->setCurrentCell(selectedRow,0,QItemSelectionModel::NoUpdate);}else{rows->clearSelection();rows->setCurrentCell(-1,-1);}
    branchManagementSummary_->setText(tr("显示 %1 / 已读取 %2 个本地分支%3").arg(visible).arg(rows->rowCount()).arg(repo_.branches_truncated()?tr("（列表有限）"):QString()));
    const bool ready=branchManagementCurrent();branchManagementOid_->setText(ready?qs(branchSelection_.selection().expected_tip_oid()):QString());
    branchManagementDetails_->setText(ready?branchSelectionStatus_->text():selectedRow<0?tr("选择列表中的本地分支，查看实际详情。"):active_?tr("正在复核；旧详情和操作不可用。"):tr("详情未复核或已失效，请重新复核。"));
    if(ready&&selectedRow>=0){
        const auto &v=branchSelection_;rows->item(selectedRow,1)->setText(v.upstream_counts_known()?tr("领先 %1 / 落后 %2").arg(v.ahead()).arg(v.behind()):v.upstream_state()=="none"?tr("无配置"):v.upstream_state()=="missing"?tr("缺失"):tr("不可用"));
        rows->item(selectedRow,2)->setText(v.selected_is_current()?tr("当前"):tr("+%1 / -%2").arg(v.selected_ahead_current()).arg(v.selected_behind_current()));
        const auto upstream=qs(v.upstream_ref());rows->item(selectedRow,1)->setToolTip(QStringLiteral("<qt>%1</qt>").arg(upstream.toHtmlEscaped()));rows->item(selectedRow,1)->setData(Qt::AccessibleTextRole,upstream);rows->item(selectedRow,2)->setToolTip(tr("相对当前本地尖端"));
    }
    branchManagementFilter_->setEnabled(current&&hasRepo_);rows->setEnabled(current&&hasRepo_&&(!active_||active_->kind==Kind::BranchSelection));
    branchManagementRefresh_->setEnabled(current&&hasRepo_&&selectedRow>=0&&!active_&&!repo_.head_oid().empty()&&!repo_.bare()&&repo_.sequence().empty());
    branchManagementCopy_->setEnabled(ready);branchManagementRefCopy_->setEnabled(ready);branchManagementCompare_->setEnabled(ready&&branchSelectionCompare_->isEnabled());branchManagementOpen_->setEnabled(ready&&branchSelectionOpen_->isEnabled());
    auto *sw=findChild<QPushButton*>("ordinarySameTipSwitchSelected");auto *del=findChild<QPushButton*>("ordinaryDeleteSelected");
    branchManagementSwitch_->setEnabled(ready&&sw&&sw->isEnabled());branchManagementDelete_->setEnabled(ready&&del&&del->isEnabled());
}
