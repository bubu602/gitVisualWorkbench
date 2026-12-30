// GD143/145 · existing independent generated local transfer records.
// No request creation, mutation, transport or remote process detection here.
void MainWindow::buildPushDiagnosticPage(){
    pushDiagnosticPage_=new QWidget(pages_);pushDiagnosticPage_->setObjectName("pushDiagnosticPage");pushDiagnosticPage_->setAccessibleName(tr("推送诊断"));
    auto *outer=column(pushDiagnosticPage_,14);outer->setSpacing(8);
    pushDiagnosticHeading_=label(tr("发送对象包 · GD-143"),"title");outer->addWidget(pushDiagnosticHeading_);
    auto *note=label(tr("只读 · 此处仅展示应用自有生成工作区的既有独立任务，不表示当前打开仓库曾推送。发送历史与当前目标读回分别保留，真实外部服务状态未知。"),"info");
    note->setTextFormat(Qt::PlainText);note->setWordWrap(true);outer->addWidget(note);
    auto *split=new QSplitter(Qt::Horizontal,pushDiagnosticPage_);split->setObjectName("pushDiagnosticPageSplit");split->setChildrenCollapsible(false);outer->addWidget(split,1);
    auto *left=new QWidget;auto *l=column(left,8);l->addWidget(label(tr("调用记录 · 生成本地任务"),"section"));
    pushDiagnosticRows_=new QTableWidget(0,4);pushDiagnosticRows_->setObjectName("pushDiagnosticPageRows");pushDiagnosticRows_->setHorizontalHeaderLabels({tr("工作区"),tr("任务"),tr("上次回执"),tr("开始时间")});
    pushDiagnosticRows_->setSelectionBehavior(QAbstractItemView::SelectRows);pushDiagnosticRows_->setSelectionMode(QAbstractItemView::SingleSelection);pushDiagnosticRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);
    pushDiagnosticRows_->verticalHeader()->hide();pushDiagnosticRows_->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);pushDiagnosticRows_->horizontalHeader()->setStretchLastSection(true);
    pushDiagnosticRows_->setColumnWidth(0,145);pushDiagnosticRows_->setColumnWidth(1,100);pushDiagnosticRows_->setColumnWidth(2,140);
    l->addWidget(pushDiagnosticRows_,1);
    pushDiagnosticStatus_=label({},"info");pushDiagnosticStatus_->setObjectName("pushDiagnosticPageStatus");pushDiagnosticStatus_->setTextFormat(Qt::PlainText);pushDiagnosticStatus_->setWordWrap(true);l->addWidget(pushDiagnosticStatus_);split->addWidget(left);
    auto *right=new QWidget;auto *r=column(right,8);r->addWidget(label(tr("环境及检查结论 · 所选原任务"),"section"));
    pushDiagnosticFacts_=new QTableWidget(0,2);pushDiagnosticFacts_->setObjectName("pushDiagnosticPageFacts");pushDiagnosticFacts_->setHorizontalHeaderLabels({tr("阶段 / 来源"),tr("内容与状态")});pushDiagnosticFacts_->setEditTriggers(QAbstractItemView::NoEditTriggers);pushDiagnosticFacts_->setSelectionMode(QAbstractItemView::NoSelection);
    pushDiagnosticFacts_->verticalHeader()->hide();pushDiagnosticFacts_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Interactive);pushDiagnosticFacts_->setColumnWidth(0,125);pushDiagnosticFacts_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);pushDiagnosticFacts_->setWordWrap(true);
    r->addWidget(pushDiagnosticFacts_,1);split->addWidget(right);split->setSizes({600,500});
    connect(split,&QSplitter::splitterMoved,this,[this]{pushDiagnosticFacts_->resizeRowsToContents();});
    outer->addWidget(line());pushDiagnosticRelation_=label(tr("组件关系（说明，不执行）：push → send-pack → receive-pack"),"info");pushDiagnosticRelation_->setWordWrap(true);outer->addWidget(pushDiagnosticRelation_);
    auto *actions=new QHBoxLayout;outer->addLayout(actions);
    pushDiagnosticClose_=button(tr("返回历史"));pushDiagnosticClose_->setObjectName("pushDiagnosticPageClose");actions->addWidget(pushDiagnosticClose_);
    pushDiagnosticLog_=button(tr("操作记录"));pushDiagnosticLog_->setObjectName("pushDiagnosticPageLog");actions->addWidget(pushDiagnosticLog_);
    pushDiagnosticSend_=button(tr("发送详情"));pushDiagnosticSend_->setObjectName("pushDiagnosticPageSend");actions->addWidget(pushDiagnosticSend_);
    pushDiagnosticReceive_=button(tr("接收 / 拒绝详情"));pushDiagnosticReceive_->setObjectName("pushDiagnosticPageReceive");actions->addWidget(pushDiagnosticReceive_);
    actions->addStretch();pushDiagnosticRecover_=button(tr("GD-226 · 只读核验"),true);pushDiagnosticRecover_->setObjectName("pushDiagnosticPageRecover");actions->addWidget(pushDiagnosticRecover_);
    pages_->addWidget(pushDiagnosticPage_);
    connect(pushDiagnosticRows_,&QTableWidget::itemSelectionChanged,this,&MainWindow::updatePushDiagnosticPage);
    connect(pushDiagnosticRows_,&QTableWidget::currentCellChanged,this,&MainWindow::updatePushDiagnosticPage);
    connect(pushDiagnosticFacts_->horizontalHeader(),&QHeaderView::sectionResized,this,[this]{pushDiagnosticFacts_->resizeRowsToContents();});
    connect(pushDiagnosticSend_,&QPushButton::clicked,this,[this]{updatePushDiagnosticPage();if(!pushDiagnosticSend_->isEnabled())return;pushDiagnosticReceiver_=false;updatePushDiagnosticPage();});
    connect(pushDiagnosticReceive_,&QPushButton::clicked,this,[this]{updatePushDiagnosticPage();if(!pushDiagnosticReceive_->isEnabled())return;pushDiagnosticReceiver_=true;updatePushDiagnosticPage();});
    connect(pushDiagnosticClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(pushDiagnosticLog_,&QPushButton::clicked,this,[this]{
        updatePushDiagnosticPage();if(!pushDiagnosticLog_->isEnabled())return;
        const auto record=pushDiagnosticRecords_[pushDiagnosticRows_->currentRow()];
        const auto tree=pushDiagnosticTree_;const auto gen=pushDiagnosticGeneration_;
        core_.taskAudit().showSelectedOwnedLog(this,record,[this,tree,gen,record]{const auto selected=pushDiagnosticRows_->selectionModel()->selectedRows(0);const int row=pushDiagnosticRows_->currentRow();QStringList facts;
            return hasRepo_&&!active_&&core_.ready()&&repo_.tree_id()==tree&&generation_==gen&&pages_->currentWidget()==pushDiagnosticPage_&&core_.taskAudit().currentTree()==pushDiagnosticAuditTree_&&core_.taskAudit().currentRepository()==pushDiagnosticAuditRepo_&&selected.size()==1&&selected.front().row()==row&&row>=0&&row<pushDiagnosticRecords_.size()&&pushDiagnosticRows_->item(row,0)&&pushDiagnosticRows_->item(row,0)->data(Qt::UserRole).toString()==record.workspace+"-"+record.plan&&core_.taskAudit().ownedDiagnosticDetails(record,facts);});
        updatePushDiagnosticPage();
    });
    connect(pushDiagnosticRecover_,&QPushButton::clicked,this,[this]{
        updatePushDiagnosticPage();if(!pushDiagnosticRecover_->isEnabled())return;
        const auto selected=pushDiagnosticRecords_[pushDiagnosticRows_->currentRow()];QStringList facts;
        if(!core_.taskAudit().ownedDiagnosticDetails(selected,facts))return;
        // Explicit separately opted readback only; no confirmation credentials,
        // no new task, no send. This existing route checks enrollment itself.
        showOwnedRemoteDialog(this,gitPath_,&core_.taskAudit(),selected.workspace,selected.plan,true);
        updatePushDiagnosticPage();
    });
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=pushDiagnosticPage_)clearPushDiagnosticPage();updatePushDiagnosticPage();});
    // UI-only local observation refresh; retires stale record/selection and
    // current inspection facts even when a separate dialog updates the audit.
    auto *timer=new QTimer(pushDiagnosticPage_);timer->setInterval(500);connect(timer,&QTimer::timeout,this,[this]{if(pages_->currentWidget()==pushDiagnosticPage_)updatePushDiagnosticPage();});timer->start();
    updatePushDiagnosticPage();
}
void MainWindow::clearPushDiagnosticPage(){
    if(!pushDiagnosticPage_)return;
    pushDiagnosticTree_.clear();pushDiagnosticAuditTree_.clear();pushDiagnosticAuditRepo_.clear();pushDiagnosticGeneration_=0;pushDiagnosticRecords_.clear();pushDiagnosticReceiver_=false;
    const QSignalBlocker block(pushDiagnosticRows_);pushDiagnosticRows_->setRowCount(0);pushDiagnosticFacts_->setRowCount(0);pushDiagnosticStatus_->clear();
}
void MainWindow::openPushDiagnosticPage(){
    if(!hasRepo_||active_||!pushDiagnosticPage_||pages_->currentWidget()==pushDiagnosticPage_)return;
    leavePreview();clearPushDiagnosticPage();
    pushDiagnosticTree_=repo_.tree_id();pushDiagnosticGeneration_=generation_;pushDiagnosticAuditTree_=core_.taskAudit().currentTree();pushDiagnosticAuditRepo_=core_.taskAudit().currentRepository();
    pushDiagnosticRecords_=core_.taskAudit().ownedRemoteRecords();
    {const QSignalBlocker block(pushDiagnosticRows_);pushDiagnosticRows_->setRowCount(pushDiagnosticRecords_.size());
        for(int i=0;i<pushDiagnosticRecords_.size();++i){const auto &r=pushDiagnosticRecords_[i];auto *item=new QTableWidgetItem(r.workspace);item->setData(Qt::UserRole,r.workspace+"-"+r.plan);item->setToolTip(r.workspace+" / "+r.plan);pushDiagnosticRows_->setItem(i,0,item);
            pushDiagnosticRows_->setItem(i,1,new QTableWidgetItem(r.task?QString::number(r.task):tr("未返回回执")));
            pushDiagnosticRows_->setItem(i,2,new QTableWidgetItem(r.verified?tr("上次读回通过"):tr("结果未知")));
            pushDiagnosticRows_->setItem(i,3,new QTableWidgetItem(QDateTime::fromMSecsSinceEpoch(r.started).toUTC().toString(Qt::ISODate)));}}
    pages_->setCurrentWidget(pushDiagnosticPage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(pushDiagnosticNav_,0,6);updatePushDiagnosticPage();
}
void MainWindow::updatePushDiagnosticPage(){
    if(!pushDiagnosticPage_||pushDiagnosticUpdating_)return;
    QScopedValueRollback<bool> updating(pushDiagnosticUpdating_,true);
    pushDiagnosticNav_->setEnabled(hasRepo_&&!active_);
    const bool visible=pages_->currentWidget()==pushDiagnosticPage_;
    if(!visible){pushDiagnosticSend_->setEnabled(false);pushDiagnosticReceive_->setEnabled(false);pushDiagnosticRecover_->setEnabled(false);pushDiagnosticLog_->setEnabled(false);return;}
    const bool scoped=hasRepo_&&!active_&&core_.ready()&&!pushDiagnosticAuditTree_.isEmpty()&&core_.taskAudit().currentTree()==pushDiagnosticAuditTree_&&core_.taskAudit().currentRepository()==pushDiagnosticAuditRepo_&&!pushDiagnosticTree_.empty()&&repo_.tree_id()==pushDiagnosticTree_&&generation_==pushDiagnosticGeneration_;
    if(!scoped)clearPushDiagnosticPage();
    const auto selected=pushDiagnosticRows_->selectionModel()->selectedRows(0);const int i=pushDiagnosticRows_->currentRow();
    QStringList facts;
    const bool valid=scoped&&selected.size()==1&&selected.front().row()==i&&i>=0&&i<pushDiagnosticRecords_.size()&&pushDiagnosticRows_->item(i,0)&&
        pushDiagnosticRows_->item(i,0)->data(Qt::UserRole).toString()==pushDiagnosticRecords_[i].workspace+"-"+pushDiagnosticRecords_[i].plan&&
        core_.taskAudit().ownedDiagnosticDetails(pushDiagnosticRecords_[i],facts)&&facts.size()==10;
    pushDiagnosticHeading_->setText(pushDiagnosticReceiver_?tr("推送接收端 · GD-145"):tr("发送对象包 · GD-143"));
    pushDiagnosticRelation_->setText(pushDiagnosticReceiver_?tr("组件关系（说明，不执行）：send-pack → receive-pack → reference checks"):tr("组件关系（说明，不执行）：push → send-pack → receive-pack"));
    pushDiagnosticStatus_->setText(!scoped?tr("工作台范围已变化；旧选择失效，请重新打开。"):valid?tr("仅保留上次已观察状态。没有上传阶段计数或服务端日志，不重复发送。"):tr("请选择真实生成任务；若原记录已变化，请返回后重新打开。"));
    pushDiagnosticSend_->setEnabled(valid&&pushDiagnosticReceiver_);pushDiagnosticReceive_->setEnabled(valid&&!pushDiagnosticReceiver_);pushDiagnosticRecover_->setEnabled(valid);pushDiagnosticLog_->setEnabled(valid);
    if(!valid){pushDiagnosticFacts_->setRowCount(0);return;}
    // Render exact identity and actual observation values; no fabricated
    // upload progress or per-reference remote statistics.
    const QStringList names{tr("工作区"),tr("原计划"),tr("固定对象"),tr("本地接收端"),tr("原发送"),tr("原回执对象"),tr("独立只读观测"),tr("观测标识 / 时间"),tr("接收策略"),tr("服务端范围")};
    const QList<int> order=pushDiagnosticReceiver_?QList<int>{0,1,3,2,8,6,7,4,5,9}:QList<int>{0,1,2,3,4,5,6,7,8,9};
    // Keep scroll and selection stable during routine timer refresh.
    if(pushDiagnosticFacts_->rowCount()==order.size()){bool equal=true;for(int j=0;j<order.size();++j){auto *a=pushDiagnosticFacts_->item(j,0),*b=pushDiagnosticFacts_->item(j,1);if(!a||!b||a->text()!=names[order[j]]||b->text()!=facts[order[j]]){equal=false;break;}}if(equal)return;}
    pushDiagnosticFacts_->setRowCount(order.size());
    for(int j=0;j<order.size();++j){const int n=order[j];auto *a=new QTableWidgetItem(names[n]),*b=new QTableWidgetItem(facts[n]);b->setToolTip(facts[n]);pushDiagnosticFacts_->setItem(j,0,a);pushDiagnosticFacts_->setItem(j,1,b);}
    pushDiagnosticFacts_->resizeRowsToContents();
}
