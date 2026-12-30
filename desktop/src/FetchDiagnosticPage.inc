// GD142/144: existing task observations, never a transport command.
// The workbench page has no request submission or fetch authority.
void MainWindow::buildFetchDiagnosticPage(){
    fetchDiagnosticPage_=new QWidget(pages_);fetchDiagnosticPage_->setObjectName("fetchDiagnosticPage");
    auto *outer=column(fetchDiagnosticPage_,14);outer->setSpacing(8);
    fetchDiagnosticHeading_=label(tr("抓取服务端 · GD-144"),"title");outer->addWidget(fetchDiagnosticHeading_);
    auto *boundary=label(tr("仅展示上层已采集的本地任务记录；不启动服务、不重新连接。服务端统计未提供，来源与分支不保留。"),"info");
    boundary->setObjectName("fetchDiagnosticBoundary");boundary->setTextFormat(Qt::PlainText);boundary->setWordWrap(true);outer->addWidget(boundary);
    auto *split=new QSplitter(Qt::Horizontal,fetchDiagnosticPage_);split->setChildrenCollapsible(false);outer->addWidget(split,1);
    auto *left=new QWidget;auto *l=column(left,8);l->addWidget(label(tr("调用记录 · 当前仓库 / 工作树"),"section"));
    fetchDiagnosticRows_=new QTableWidget(0,3);fetchDiagnosticRows_->setObjectName("fetchDiagnosticPageRows");
    fetchDiagnosticRows_->setHorizontalHeaderLabels({tr("任务标识"),tr("上次状态"),tr("时间")});
    fetchDiagnosticRows_->setSelectionBehavior(QAbstractItemView::SelectRows);fetchDiagnosticRows_->setSelectionMode(QAbstractItemView::SingleSelection);
    fetchDiagnosticRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);fetchDiagnosticRows_->verticalHeader()->hide();
    fetchDiagnosticRows_->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);fetchDiagnosticRows_->horizontalHeader()->setStretchLastSection(true);
    l->addWidget(fetchDiagnosticRows_,1);split->addWidget(left);
    auto *right=new QWidget;auto *r=column(right,8);r->addWidget(label(tr("环境及检查结论"),"section"));
    fetchDiagnosticDetail_=label({});fetchDiagnosticDetail_->setObjectName("fetchDiagnosticPageDetail");fetchDiagnosticDetail_->setTextFormat(Qt::PlainText);fetchDiagnosticDetail_->setWordWrap(true);
    fetchDiagnosticDetail_->setTextInteractionFlags(Qt::TextSelectableByMouse);r->addWidget(fetchDiagnosticDetail_);
    fetchDiagnosticFacts_=new QTableWidget(0,2);fetchDiagnosticFacts_->setObjectName("fetchDiagnosticPageFacts");
    fetchDiagnosticFacts_->setHorizontalHeaderLabels({tr("观察项目"),tr("状态 / 来源")});fetchDiagnosticFacts_->setEditTriggers(QAbstractItemView::NoEditTriggers);
    fetchDiagnosticFacts_->setSelectionMode(QAbstractItemView::NoSelection);fetchDiagnosticFacts_->verticalHeader()->hide();
    fetchDiagnosticFacts_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);fetchDiagnosticFacts_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);
    fetchDiagnosticFacts_->setWordWrap(true);r->addWidget(fetchDiagnosticFacts_,1);split->addWidget(right);split->setSizes({600,500});
    // Scrolling stays inside the data tables; action footer remains reachable.
    outer->addWidget(line());outer->addWidget(label(tr("组件关系（说明）：fetch → fetch-pack → index-pack；upload-pack → pack-objects"),"info"));
    auto *actions=new QHBoxLayout;outer->addLayout(actions);
    fetchDiagnosticClose_=button(tr("返回历史"));fetchDiagnosticClose_->setObjectName("fetchDiagnosticPageClose");actions->addWidget(fetchDiagnosticClose_);
    fetchDiagnosticLog_=button(tr("操作日志"));fetchDiagnosticLog_->setObjectName("fetchDiagnosticPageLog");actions->addWidget(fetchDiagnosticLog_);actions->addStretch();
    fetchDiagnosticServer_=button(tr("服务端记录"));fetchDiagnosticServer_->setObjectName("fetchDiagnosticPageServer");actions->addWidget(fetchDiagnosticServer_);
    fetchDiagnosticLocal_=button(tr("查看同一任务接收记录"),true);fetchDiagnosticLocal_->setObjectName("fetchDiagnosticPageLocal");actions->addWidget(fetchDiagnosticLocal_);
    pages_->addWidget(fetchDiagnosticPage_);
    connect(fetchDiagnosticRows_,&QTableWidget::itemSelectionChanged,this,[this]{fetchDiagnosticLocalTask_.clear();updateFetchDiagnosticPage();});
    connect(fetchDiagnosticRows_,&QTableWidget::currentCellChanged,this,[this]{updateFetchDiagnosticPage();});
    connect(fetchDiagnosticLocal_,&QPushButton::clicked,this,[this]{
        updateFetchDiagnosticPage();if(!fetchDiagnosticLocal_->isEnabled())return;
        fetchDiagnosticLocalTask_=fetchDiagnosticRecords_[fetchDiagnosticRows_->currentRow()].id;updateFetchDiagnosticPage();
    });
    connect(fetchDiagnosticServer_,&QPushButton::clicked,this,[this]{fetchDiagnosticLocalTask_.clear();updateFetchDiagnosticPage();});
    connect(fetchDiagnosticClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(fetchDiagnosticLog_,&QPushButton::clicked,this,[this]{
        updateFetchDiagnosticPage();if(!fetchDiagnosticLog_->isEnabled())return;
        const auto record=fetchDiagnosticRecords_[fetchDiagnosticRows_->currentRow()];
        const auto tree=fetchDiagnosticTreeId_;const auto gen=fetchDiagnosticGeneration_;
        core_.taskAudit().showDialog(this,{}, {},&record,[this,tree,gen,record]{
            auto &audit=core_.taskAudit();const auto selected=fetchDiagnosticRows_->selectionModel()->selectedRows(0);
            const int row=fetchDiagnosticRows_->currentRow();QString detail;QStringList facts;
            return hasRepo_&&!active_&&core_.ready()&&pages_->currentWidget()==fetchDiagnosticPage_&&repo_.tree_id()==tree&&generation_==gen&&
                audit.fetchScopeMatches(tree)&&audit.currentTree()==fetchDiagnosticTree_&&audit.currentRepository()==fetchDiagnosticRepository_&&
                selected.size()==1&&selected.front().row()==row&&row>=0&&row<fetchDiagnosticRecords_.size()&&fetchDiagnosticRows_->item(row,0)&&
                fetchDiagnosticRows_->item(row,0)->data(Qt::UserRole).toString()==record.id&&fetchDiagnosticRecords_[row].id==record.id&&
                audit.fetchTaskDetails(record,false,detail,facts);
        });
        updateFetchDiagnosticPage();
    });
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=fetchDiagnosticPage_)clearFetchDiagnosticPage();updateFetchDiagnosticPage();});
    updateFetchDiagnosticPage();
}
void MainWindow::clearFetchDiagnosticPage(){
    if(!fetchDiagnosticPage_)return;
    fetchDiagnosticTreeId_.clear();fetchDiagnosticRepository_.clear();fetchDiagnosticTree_.clear();fetchDiagnosticLocalTask_.clear();fetchDiagnosticRecords_.clear();
    fetchDiagnosticGeneration_=0;
    QSignalBlocker scoped(fetchDiagnosticRows_);fetchDiagnosticRows_->setRowCount(0);fetchDiagnosticFacts_->setRowCount(0);fetchDiagnosticDetail_->clear();
}
void MainWindow::openFetchDiagnosticPage(){
    if(!hasRepo_||active_||!fetchDiagnosticPage_||pages_->currentWidget()==fetchDiagnosticPage_)return;
    leavePreview();clearFetchDiagnosticPage();
    auto &audit=core_.taskAudit();fetchDiagnosticTreeId_=repo_.tree_id();fetchDiagnosticGeneration_=generation_;
    fetchDiagnosticRepository_=audit.currentRepository();fetchDiagnosticTree_=audit.currentTree();if(audit.fetchScopeMatches(fetchDiagnosticTreeId_))fetchDiagnosticRecords_=audit.fetchTaskRecords();
    {QSignalBlocker scoped(fetchDiagnosticRows_);fetchDiagnosticRows_->setRowCount(fetchDiagnosticRecords_.size());
    for(int i=0;i<fetchDiagnosticRecords_.size();++i){const auto &v=fetchDiagnosticRecords_[i];
        auto *id=new QTableWidgetItem(v.id);id->setData(Qt::UserRole,v.id);id->setToolTip(v.id);fetchDiagnosticRows_->setItem(i,0,id);
        fetchDiagnosticRows_->setItem(i,1,new QTableWidgetItem(TaskAudit::stateName(v.state)));fetchDiagnosticRows_->setItem(i,2,new QTableWidgetItem(QDateTime::fromMSecsSinceEpoch(v.started).toString(Qt::ISODate)));}
    if(!fetchDiagnosticRecords_.isEmpty())fetchDiagnosticRows_->selectRow(0);}
    pages_->setCurrentWidget(fetchDiagnosticPage_);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(fetchDiagnosticNav_,0,6);
    updateFetchDiagnosticPage();
}
void MainWindow::updateFetchDiagnosticPage(){
    if(!fetchDiagnosticPage_||fetchDiagnosticUpdating_)return;
    QScopedValueRollback<bool> updating(fetchDiagnosticUpdating_,true);
    fetchDiagnosticNav_->setEnabled(hasRepo_&&!active_);
    const bool visible=pages_->currentWidget()==fetchDiagnosticPage_;
    if(!visible)return;
    auto &audit=core_.taskAudit();
    const bool scope=hasRepo_&&!active_&&!fetchDiagnosticTreeId_.empty()&&repo_.tree_id()==fetchDiagnosticTreeId_&&generation_==fetchDiagnosticGeneration_&&
        audit.fetchScopeMatches(fetchDiagnosticTreeId_)&&!fetchDiagnosticTree_.isEmpty()&&audit.currentTree()==fetchDiagnosticTree_&&audit.currentRepository()==fetchDiagnosticRepository_;
    if(!scope)clearFetchDiagnosticPage();
    const int i=fetchDiagnosticRows_->currentRow();
    const auto selectedRows=fetchDiagnosticRows_->selectionModel()->selectedRows(0);
    const bool selected=scope&&selectedRows.size()==1&&selectedRows.front().row()==i&&i>=0&&i<fetchDiagnosticRecords_.size()&&fetchDiagnosticRows_->item(i,0)&&fetchDiagnosticRows_->item(i,0)->data(Qt::UserRole).toString()==fetchDiagnosticRecords_[i].id;
    QString detail;QStringList facts;
    bool local=selected&&fetchDiagnosticLocalTask_==fetchDiagnosticRecords_[i].id;
    const bool valid=selected&&audit.fetchTaskDetails(fetchDiagnosticRecords_[i],local,detail,facts);
    if(!valid){local=false;fetchDiagnosticLocalTask_.clear();detail=scope?tr("没有所选真实接收任务记录。"):tr("仓库或查询范围变化；旧记录选择失效。请返回后重新打开。");facts.clear();}
    fetchDiagnosticHeading_->setText(local?tr("接收远程对象 · GD-142"):tr("抓取服务端 · GD-144"));
    fetchDiagnosticDetail_->setText(detail);fetchDiagnosticFacts_->setRowCount(facts.size());
    for(int j=0;j<facts.size();++j){auto *item=new QTableWidgetItem(facts[j]);item->setToolTip(facts[j]);fetchDiagnosticFacts_->setItem(j,0,item);
        fetchDiagnosticFacts_->setItem(j,1,new QTableWidgetItem(tr("既有记录 / 范围提示")));}
    fetchDiagnosticFacts_->resizeRowsToContents();
    fetchDiagnosticLocal_->setEnabled(valid&&!local);fetchDiagnosticServer_->setEnabled(valid&&local);fetchDiagnosticLog_->setEnabled(valid);
}
