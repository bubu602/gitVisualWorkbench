// GD149/150: retained, previously consented native loopback client evidence.
// A client diagnostic is never an observed server or restricted-login session.
void MainWindow::buildAuthDiagnosticPage(){
    authDiagnosticPage_=new QWidget(pages_);authDiagnosticPage_->setObjectName("authDiagnosticPage");authDiagnosticPage_->setAccessibleName(tr("HTTP / 受限登录诊断"));
    auto *outer=column(authDiagnosticPage_,14);outer->setSpacing(8);
    auto *title=new QHBoxLayout;authDiagnosticHeading_=label(tr("HTTP 服务适配 · GD-149"),"title");title->addWidget(authDiagnosticHeading_);title->addStretch();
    authDiagnosticHttp_=button(tr("HTTP 服务适配"));authDiagnosticHttp_->setObjectName("authDiagnosticPageHttp");title->addWidget(authDiagnosticHttp_);
    authDiagnosticRestricted_=button(tr("受限登录说明"));authDiagnosticRestricted_->setObjectName("authDiagnosticPageRestricted");title->addWidget(authDiagnosticRestricted_);outer->addLayout(title);
    authDiagnosticBoundary_=label({},"info");authDiagnosticBoundary_->setObjectName("authDiagnosticPageBoundary");authDiagnosticBoundary_->setTextFormat(Qt::PlainText);authDiagnosticBoundary_->setWordWrap(true);outer->addWidget(authDiagnosticBoundary_);
    auto *split=new QSplitter(Qt::Horizontal,authDiagnosticPage_);split->setChildrenCollapsible(false);outer->addWidget(split,1);
    auto *left=new QWidget;auto *l=column(left,8);l->addWidget(label(tr("调用记录 · 当前仓库 / 工作树"),"section"));
    authDiagnosticRows_=new QTableWidget(0,3);authDiagnosticRows_->setObjectName("authDiagnosticPageRows");authDiagnosticRows_->setHorizontalHeaderLabels({tr("脱敏任务标识"),tr("上次诊断状态"),tr("时间")});authDiagnosticRows_->setSelectionBehavior(QAbstractItemView::SelectRows);authDiagnosticRows_->setSelectionMode(QAbstractItemView::SingleSelection);authDiagnosticRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);authDiagnosticRows_->verticalHeader()->hide();authDiagnosticRows_->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);authDiagnosticRows_->horizontalHeader()->setStretchLastSection(true);authDiagnosticRows_->setColumnWidth(0,170);authDiagnosticRows_->setColumnWidth(1,125);l->addWidget(authDiagnosticRows_,1);split->addWidget(left);
    auto *right=new QWidget;auto *r=column(right,8);r->addWidget(label(tr("环境及检查结论 · 所选原任务"),"section"));
    authDiagnosticDetail_=new QPlainTextEdit;authDiagnosticDetail_->setObjectName("authDiagnosticPageDetail");authDiagnosticDetail_->setReadOnly(true);authDiagnosticDetail_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);authDiagnosticDetail_->setFixedHeight(authDiagnosticDetail_->fontMetrics().lineSpacing()*5+12);r->addWidget(authDiagnosticDetail_);
    authDiagnosticStages_=new QTableWidget(0,3);authDiagnosticStages_->setObjectName("authDiagnosticPageStages");authDiagnosticStages_->setHorizontalHeaderLabels({tr("阶段 / 检查项"),tr("结果"),tr("来源")});authDiagnosticStages_->setEditTriggers(QAbstractItemView::NoEditTriggers);authDiagnosticStages_->setSelectionMode(QAbstractItemView::NoSelection);authDiagnosticStages_->verticalHeader()->hide();authDiagnosticStages_->setWordWrap(true);authDiagnosticStages_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Interactive);authDiagnosticStages_->setColumnWidth(0,120);authDiagnosticStages_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);authDiagnosticStages_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Interactive);authDiagnosticStages_->setColumnWidth(2,125);r->addWidget(authDiagnosticStages_,1);split->addWidget(right);split->setSizes({600,520});
    connect(split,&QSplitter::splitterMoved,this,[this]{authDiagnosticStages_->resizeRowsToContents();});
    outer->addWidget(line());authDiagnosticRelation_=label({},"info");authDiagnosticRelation_->setWordWrap(true);outer->addWidget(authDiagnosticRelation_);
    auto *actions=new QHBoxLayout;outer->addLayout(actions);authDiagnosticClose_=button(tr("返回历史"));authDiagnosticClose_->setObjectName("authDiagnosticPageClose");actions->addWidget(authDiagnosticClose_);
    authDiagnosticCopy_=button(tr("复制任务标识"));authDiagnosticCopy_->setObjectName("authDiagnosticPageCopy");actions->addWidget(authDiagnosticCopy_);
    authDiagnosticLog_=button(tr("操作日志"));authDiagnosticLog_->setObjectName("authDiagnosticPageLog");actions->addWidget(authDiagnosticLog_);actions->addStretch();
    authDiagnosticSettings_=button(tr("认证配置检查…"));authDiagnosticSettings_->setObjectName("authDiagnosticPageSettings");actions->addWidget(authDiagnosticSettings_);
    pages_->addWidget(authDiagnosticPage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,authDiagnosticNav_,pages_,authDiagnosticPage_);
    connect(authDiagnosticRows_,&QTableWidget::itemSelectionChanged,this,&MainWindow::updateAuthDiagnosticPage);connect(authDiagnosticRows_,&QTableWidget::currentCellChanged,this,&MainWindow::updateAuthDiagnosticPage);
    connect(authDiagnosticHttp_,&QPushButton::clicked,this,[this]{if(authDiagnosticPageScope()){authDiagnosticRestrictedMode_=false;updateAuthDiagnosticPage();}});
    connect(authDiagnosticRestricted_,&QPushButton::clicked,this,[this]{if(authDiagnosticPageScope()){authDiagnosticRestrictedMode_=true;updateAuthDiagnosticPage();}});
    connect(authDiagnosticCopy_,&QPushButton::clicked,this,[this]{if(auto r=authDiagnosticPageSelected())QApplication::clipboard()->setText(r->id);});
    connect(authDiagnosticLog_,&QPushButton::clicked,this,[this]{
        const auto record=authDiagnosticPageSelected();if(!record)return;
        const auto scope=authDiagnosticTree_;const auto gen=authDiagnosticGeneration_;
        core_.taskAudit().showDialog(this,{}, {},&*record,[this,scope,gen,record]{
            const auto current=authDiagnosticPageSelected();return current&&authDiagnosticTree_==scope&&authDiagnosticGeneration_==gen&&current->id==record->id&&current->request==record->request&&current->generation==record->generation&&current->started==record->started&&current->tree==record->tree&&current->repository==record->repository;});
        updateAuthDiagnosticPage();
    });
    // Existing local config form re-enters its own action/consent flow;
    // no previous observation is reused as credential or transport authority.
    connect(authDiagnosticSettings_,&QPushButton::clicked,this,[this]{if(authDiagnosticPageScope())openConnectionSecurity();});
    connect(authDiagnosticClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=authDiagnosticPage_)clearAuthDiagnosticPage();updateAuthDiagnosticPage();});
    auto *timer=new QTimer(authDiagnosticPage_);timer->setInterval(500);connect(timer,&QTimer::timeout,this,[this]{if(pages_->currentWidget()==authDiagnosticPage_)updateAuthDiagnosticPage();});timer->start();updateAuthDiagnosticPage();
}
bool MainWindow::authDiagnosticPageScope(){
    const auto &audit=core_.taskAudit();
    return authDiagnosticPage_&&pages_->currentWidget()==authDiagnosticPage_&&hasRepo_&&!active_&&core_.ready()&&!authDiagnosticTree_.empty()&&repo_.tree_id()==authDiagnosticTree_&&generation_==authDiagnosticGeneration_&&audit.authScopeMatches(authDiagnosticTree_)&&!authDiagnosticAuditTree_.isEmpty()&&audit.currentTree()==authDiagnosticAuditTree_&&audit.currentRepository()==authDiagnosticAuditRepo_;
}
std::optional<TaskAudit::Record> MainWindow::authDiagnosticPageSelected(){
    if(!authDiagnosticPageScope())return std::nullopt;
    const auto chosen=authDiagnosticRows_->selectionModel()->selectedRows(0);const int row=authDiagnosticRows_->currentRow();
    if(chosen.size()!=1||chosen.front().row()!=row||row<0||row>=authDiagnosticRecords_.size()||!authDiagnosticRows_->item(row,0)||authDiagnosticRows_->item(row,0)->data(Qt::UserRole).toString()!=authDiagnosticRecords_[row].id)return std::nullopt;
    const auto record=authDiagnosticRecords_[row];QString detail;QVector<QStringList> stages;
    return core_.taskAudit().authTaskDetails(record,authDiagnosticRestrictedMode_,detail,stages)?std::optional<TaskAudit::Record>(record):std::nullopt;
}
void MainWindow::clearAuthDiagnosticPage(){
    if(!authDiagnosticPage_)return;
    authDiagnosticTree_.clear();authDiagnosticAuditTree_.clear();authDiagnosticAuditRepo_.clear();authDiagnosticGeneration_=0;authDiagnosticRecords_.clear();authDiagnosticRestrictedMode_=false;
    const QSignalBlocker block(authDiagnosticRows_);authDiagnosticRows_->setRowCount(0);authDiagnosticStages_->setRowCount(0);authDiagnosticDetail_->clear();
}
void MainWindow::openAuthDiagnosticPage(){
    if(!hasRepo_||active_||!authDiagnosticPage_||pages_->currentWidget()==authDiagnosticPage_)return;
    leavePreview();clearAuthDiagnosticPage();auto &audit=core_.taskAudit();authDiagnosticTree_=repo_.tree_id();authDiagnosticGeneration_=generation_;authDiagnosticAuditTree_=audit.currentTree();authDiagnosticAuditRepo_=audit.currentRepository();
    if(audit.authScopeMatches(authDiagnosticTree_))authDiagnosticRecords_=audit.authTaskRecords();
    {const QSignalBlocker block(authDiagnosticRows_);authDiagnosticRows_->setRowCount(authDiagnosticRecords_.size());
        for(int i=0;i<authDiagnosticRecords_.size();++i){const auto &r=authDiagnosticRecords_[i];auto *id=new QTableWidgetItem(r.id);id->setData(Qt::UserRole,r.id);id->setToolTip(r.id);authDiagnosticRows_->setItem(i,0,id);authDiagnosticRows_->setItem(i,1,new QTableWidgetItem(TaskAudit::stateName(r.state)));authDiagnosticRows_->setItem(i,2,new QTableWidgetItem(QDateTime::fromMSecsSinceEpoch(r.started).toUTC().toString(Qt::ISODate)));}}
    pages_->setCurrentWidget(authDiagnosticPage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(authDiagnosticNav_,0,6);updateAuthDiagnosticPage();
}
void MainWindow::updateAuthDiagnosticPage(){
    if(!authDiagnosticPage_||authDiagnosticUpdating_)return;QScopedValueRollback<bool> updating(authDiagnosticUpdating_,true);
    authDiagnosticNav_->setEnabled(hasRepo_&&!active_);if(pages_->currentWidget()!=authDiagnosticPage_){for(auto *b:{authDiagnosticHttp_,authDiagnosticRestricted_,authDiagnosticCopy_,authDiagnosticLog_,authDiagnosticSettings_})b->setEnabled(false);return;}
    const bool scoped=authDiagnosticPageScope();if(!scoped)clearAuthDiagnosticPage();
    authDiagnosticHeading_->setText(authDiagnosticRestrictedMode_?tr("受限登录环境 · GD-150"):tr("HTTP 服务适配 · GD-149"));
    authDiagnosticBoundary_->setText(authDiagnosticRestrictedMode_?tr("没有受限登录 / SSH / git-shell 会话记录；无法判断服务、登录或退出状态。本机 HTTP 认证诊断不是登录会话；不会重新连接或读取凭据。"):tr("服务器日志及 HTTP 服务端不可观测。仅显示当前工作树已有的受控本机 HTTP 客户端诊断，实际外部服务器、阶段及认证均未知。"));
    authDiagnosticRelation_->setText(authDiagnosticRestrictedMode_?tr("组件关系（说明，不执行）：SSH → git-shell → Git service"):tr("组件关系（说明，不执行）：HTTP → http-backend → upload-pack"));
    const auto record=authDiagnosticPageSelected();QString detail;QVector<QStringList> stages;const bool valid=record&&core_.taskAudit().authTaskDetails(*record,authDiagnosticRestrictedMode_,detail,stages);
    if(!valid){detail=scoped?tr("没有当前工作树所选的真实客户端诊断记录。"):tr("仓库或查询范围已变化；旧选择失效。请重新打开。");stages={QStringList{authDiagnosticRestrictedMode_?tr("受限登录服务 / 退出"):tr("HTTP 服务端 / 客户端"),tr("未知 / 未采集"),tr("没有所选记录")}};}
    if(authDiagnosticDetail_->toPlainText()!=detail)authDiagnosticDetail_->setPlainText(detail);
    bool same=authDiagnosticStages_->rowCount()==stages.size();for(int i=0;same&&i<stages.size();++i){for(int j=0;j<3;++j)if(!authDiagnosticStages_->item(i,j)||authDiagnosticStages_->item(i,j)->text()!=stages[i][j])same=false;}
    if(!same){authDiagnosticStages_->setRowCount(stages.size());for(int i=0;i<stages.size();++i)for(int j=0;j<3;++j){auto *item=new QTableWidgetItem(stages[i][j]);item->setToolTip(stages[i][j]);authDiagnosticStages_->setItem(i,j,item);}authDiagnosticStages_->resizeRowsToContents();}
    authDiagnosticHttp_->setEnabled(scoped&&authDiagnosticRestrictedMode_);authDiagnosticRestricted_->setEnabled(scoped&&!authDiagnosticRestrictedMode_);authDiagnosticCopy_->setEnabled(valid);authDiagnosticLog_->setEnabled(valid);authDiagnosticSettings_->setEnabled(scoped);
    if(hasRepo_&&!active_&&!pending_)setStatus(scoped?tr("既有客户端诊断 · 外部服务状态未知"):tr("旧诊断选择已失效"));
}
