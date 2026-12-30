// GD169 existing typed local metadata/catalog only. No network, credential or parent-session claim.
void MainWindow::buildLegacyHttpFetchWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("旧式 HTTP 获取"),QStringLiteral("http-fetch · direct configuration / read only"));legacyHttpFetchPage_=f.page;f.page->setObjectName("legacyHttpFetchWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);
    for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,6,6,6);pane->setSpacing(4);}
    f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({440,460});
    f.page->setStyleSheet(QStringLiteral(
        "QWidget#legacyHttpFetchWorkbench QLabel#section {font-size:15px;}"
        "QWidget#legacyHttpFetchWorkbench QLabel#info, QWidget#legacyHttpFetchWorkbench QLabel#legacyHttpFetchPolicy, QWidget#legacyHttpFetchWorkbench QLabel#legacyHttpFetchCatalog, QWidget#legacyHttpFetchWorkbench QLabel#legacyHttpFetchCapability, QWidget#legacyHttpFetchWorkbench QLabel#legacyHttpFetchStatus {padding:3px 4px;}"
        "QWidget#legacyHttpFetchWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;}"
        "QWidget#legacyHttpFetchWorkbench QPushButton {padding:4px 8px;}"
        "QWidget#legacyHttpFetchWorkbench QLineEdit {padding:3px 6px;}"
        "QWidget#legacyHttpFetchWorkbench QHeaderView::section {padding:3px 4px;}"
        "QWidget#legacyHttpFetchWorkbench QTableView::item {padding:2px;}"));
    f.conditions->addWidget(label(tr("调用信息 · 本仓库直接配置"),"section"));
    f.conditions->addWidget(label(tr("明确选择远端名称（不是 URL）")));
    legacyHttpFetchRemote_=new QLineEdit;legacyHttpFetchRemote_->setMaxLength(64);legacyHttpFetchRemote_->setObjectName("legacyHttpFetchRemote");f.conditions->addWidget(legacyHttpFetchRemote_);
    legacyHttpFetchPolicy_=label(tr("直接策略未观察；有效配置未知。"),"info");legacyHttpFetchPolicy_->setTextFormat(Qt::PlainText);legacyHttpFetchPolicy_->setWordWrap(true);legacyHttpFetchPolicy_->setObjectName("legacyHttpFetchPolicy");f.conditions->addWidget(legacyHttpFetchPolicy_);
    legacyHttpFetchCatalog_=label(tr("组件清单未观察。"),"info");legacyHttpFetchCatalog_->setTextFormat(Qt::PlainText);legacyHttpFetchCatalog_->setWordWrap(true);legacyHttpFetchCatalog_->setObjectName("legacyHttpFetchCatalog");f.conditions->addWidget(legacyHttpFetchCatalog_);
    f.conditions->addWidget(label(tr("组件关系：fetch → 静态 HTTP → http-fetch（关系说明；上层会话未采集，不连接）。"),"info"));f.conditions->addStretch();
    f.results->addWidget(label(tr("兼容性观察 · 实际脱敏远端地址"),"section"));
    legacyHttpFetchRows_=new QTableWidget(0,3,f.results->parentWidget());legacyHttpFetchRows_->setObjectName("legacyHttpFetchRows");legacyHttpFetchRows_->setHorizontalHeaderLabels({tr("方向"),tr("协议"),tr("脱敏主机")});legacyHttpFetchRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);legacyHttpFetchRows_->setSelectionMode(QAbstractItemView::NoSelection);legacyHttpFetchRows_->verticalHeader()->hide();legacyHttpFetchRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);legacyHttpFetchRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);legacyHttpFetchRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);legacyHttpFetchRows_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);legacyHttpFetchRows_->setWordWrap(true);legacyHttpFetchRows_->setTextElideMode(Qt::ElideNone);legacyHttpFetchRows_->ensurePolished();legacyHttpFetchRows_->horizontalHeader()->ensurePolished();f.results->addWidget(legacyHttpFetchRows_,1);
    connect(legacyHttpFetchRows_->horizontalHeader(),&QHeaderView::sectionResized,legacyHttpFetchRows_,[table=legacyHttpFetchRows_]{QTimer::singleShot(0,table,[table]{fitLegacyHttpPushRows(table);});});
    legacyHttpFetchCapability_=label(tr("上层抓取、认证、服务端能力：未知（未连接）；未读取凭据。没有传输授权。"),"info");legacyHttpFetchCapability_->setTextFormat(Qt::PlainText);legacyHttpFetchCapability_->setWordWrap(true);legacyHttpFetchCapability_->setObjectName("legacyHttpFetchCapability");f.results->addWidget(legacyHttpFetchCapability_);
    legacyHttpFetchStatus_=label(tr("请明确选择并读取远端。"),"info");legacyHttpFetchStatus_->setTextFormat(Qt::PlainText);legacyHttpFetchStatus_->setWordWrap(true);legacyHttpFetchStatus_->setObjectName("legacyHttpFetchStatus");f.results->addWidget(legacyHttpFetchStatus_);
    legacyHttpFetchLog_=button(tr("操作日志（本次查询）"));legacyHttpFetchLog_->setObjectName("legacyHttpFetchLog");f.resultActions->addWidget(legacyHttpFetchLog_);f.resultActions->addStretch();
    legacyHttpFetchWrite_=button(tr("抓取执行（未授权）"));legacyHttpFetchWrite_->setObjectName("legacyHttpFetchWriteBlocked");legacyHttpFetchWrite_->setEnabled(false);f.resultActions->addWidget(legacyHttpFetchWrite_);
    legacyHttpFetchOpen_=button(tr("打开抓取页（本地复核）"));legacyHttpFetchOpen_->setObjectName("legacyHttpFetchOpen");f.resultActions->addWidget(legacyHttpFetchOpen_);
    connect(legacyHttpFetchOpen_,&QPushButton::clicked,this,[this]{if(legacyHttpFetchCurrent()){const auto selected=qs(legacyHttpFetchResult_->remote_name());openFetchReviewPageForRemote(selected);}});
    auto *command=commandPreviewLabel(tr("直接配置／组件目录 · 只读 · 不发起传输"),"legacyHttpFetchCommand");command->setWordWrap(false);
    auto *commandScroll=commandPreviewPane(command,"legacyHttpFetchCommandScroll");f.actions->addWidget(commandScroll,1);commandScroll->ensurePolished();command->ensurePolished();commandScroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);
    commandScroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+commandScroll->horizontalScrollBar()->sizeHint().height()+2);
    legacyHttpFetchClose_=button(tr("返回历史"));legacyHttpFetchClose_->setObjectName("legacyHttpFetchClose");f.actions->addWidget(legacyHttpFetchClose_);
    legacyHttpFetchRun_=button(tr("检查远程地址"),true);legacyHttpFetchRun_->setObjectName("legacyHttpFetchRun");f.actions->addWidget(legacyHttpFetchRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,legacyHttpFetchNav_,pages_,f.page);
    connect(legacyHttpFetchRemote_,&QLineEdit::textChanged,this,[this]{invalidateLegacyHttpFetchWorkbench();updateLegacyHttpFetchWorkbench();});
    connect(legacyHttpFetchRun_,&QPushButton::clicked,this,&MainWindow::submitLegacyHttpFetchWorkbench);
    connect(legacyHttpFetchClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(legacyHttpFetchLog_,&QPushButton::clicked,this,[this]{const auto exact=legacyHttpFetchRecord();if(exact)core_.taskAudit().showDialog(this,{}, {},&*exact,[this,selected=*exact]{const auto now=legacyHttpFetchRecord();return now&&now->id==selected.id&&now->repository==selected.repository&&now->tree==selected.tree&&now->request==selected.request&&now->generation==selected.generation&&now->action==selected.action&&now->state==selected.state&&now->started==selected.started&&now->finished==selected.finished&&now->error==selected.error;});});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==legacyHttpFetchPage_;if(legacyHttpFetchVisible_&&!now)invalidateLegacyHttpFetchWorkbench();legacyHttpFetchVisible_=now;updateLegacyHttpFetchWorkbench();});updateLegacyHttpFetchWorkbench();
}
void MainWindow::openLegacyHttpFetchWorkbench(const QString &remote){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready())return;
    const auto selected=remote.isEmpty()?(legacyHttpFetchTree_==repo_.tree_id()&&legacyHttpFetchRepo_==repo_.repo_id()&&legacyHttpFetchHead_==repo_.head_oid()&&legacyHttpPushName(legacyHttpFetchRemote_->text())?legacyHttpFetchRemote_->text():QStringLiteral("origin")):remote;
    if(!legacyHttpPushName(selected))return;
    leavePreview();invalidateLegacyHttpFetchWorkbench();legacyHttpFetchTree_=repo_.tree_id();legacyHttpFetchRepo_=repo_.repo_id();legacyHttpFetchHead_=repo_.head_oid();
    {QSignalBlocker b(legacyHttpFetchRemote_);legacyHttpFetchRemote_->setText(selected);}
    pages_->setCurrentWidget(legacyHttpFetchPage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(legacyHttpFetchNav_,0,6);updateLegacyHttpFetchWorkbench();
}
std::optional<gitdock::v1::TransportSecurityQuery> MainWindow::legacyHttpFetchQuery() const{
    if(!hasRepo_||!handshaken_||!core_.ready()||pages_->currentWidget()!=legacyHttpFetchPage_||legacyHttpFetchTree_!=repo_.tree_id()||legacyHttpFetchRepo_!=repo_.repo_id()||legacyHttpFetchHead_!=repo_.head_oid()||!legacyHttpPushName(legacyHttpFetchRemote_->text()))return {};
    gitdock::v1::TransportSecurityQuery q;q.set_tree_id(legacyHttpFetchTree_);q.set_remote_name(utf8(legacyHttpFetchRemote_->text()));q.set_kind(1);return q;
}
void MainWindow::invalidateLegacyHttpFetchWorkbench(){
    if(!legacyHttpFetchPage_)return;
    const bool own=legacyHttpFetchPending_&&legacyHttpFetchSubmitted_&&active_&&!pending_&&active_->kind==Kind::LegacyHttpFetchWorkbench&&active_->request.request_id()==legacyHttpFetchRequest_&&active_->request.generation()==legacyHttpFetchGeneration_&&generation_==legacyHttpFetchGeneration_&&active_->request.transport_security().SerializeAsString()==legacyHttpFetchSubmitted_->SerializeAsString();
    ++legacyHttpFetchEpoch_;legacyHttpFetchPending_=false;legacyHttpFetchSubmitted_.reset();legacyHttpFetchResult_.reset();legacyHttpFetchAudit_.reset();legacyHttpFetchRequest_=legacyHttpFetchGeneration_=legacyHttpFetchSubmittedEpoch_=0;
    legacyHttpFetchRows_->setRowCount(0);fitLegacyHttpPushRows(legacyHttpFetchRows_);legacyHttpFetchPolicy_->setText(tr("直接策略未观察；有效配置未知。"));legacyHttpFetchCatalog_->setText(tr("组件清单未观察。"));legacyHttpFetchStatus_->setText(tr("旧观察已失效；需要明确重新核对。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::legacyHttpFetchCurrent() const{
    const auto q=legacyHttpFetchQuery();return q&&!active_&&!pending_&&!legacyHttpFetchPending_&&legacyHttpFetchResult_&&legacyHttpFetchSubmitted_&&legacyHttpFetchGeneration_==generation_&&legacyHttpFetchSubmittedEpoch_==legacyHttpFetchEpoch_&&q->SerializeAsString()==legacyHttpFetchSubmitted_->SerializeAsString()&&legacyHttpFetchResult_->kind()==1&&legacyHttpFetchResult_->tree_id()==q->tree_id()&&legacyHttpFetchResult_->remote_name()==q->remote_name()&&!legacyHttpFetchResult_->write_allowed()&&!legacyHttpFetchResult_->session_verified();
}
std::optional<TaskAudit::Record> MainWindow::legacyHttpFetchRecord(){
    if(!legacyHttpFetchCurrent()||!legacyHttpFetchAudit_)return {};
    const auto &old=*legacyHttpFetchAudit_;auto &audit=core_.taskAudit();if(!audit.fetchScopeMatches(legacyHttpFetchTree_)||old.repository!=audit.currentRepository()||old.tree!=audit.currentTree())return {};
    int matches=0;std::optional<TaskAudit::Record> found;for(const auto &r:audit.records())if(r.repository==old.repository&&r.tree==old.tree&&r.request==old.request&&r.generation==old.generation&&r.action==old.action){++matches;if(r.id==old.id&&r.state==old.state&&r.error==old.error&&r.started==old.started&&r.finished==old.finished)found=r;}
    return matches==1?found:std::nullopt;
}
void MainWindow::updateLegacyHttpFetchWorkbench(){
    if(!legacyHttpFetchPage_)return;const bool visible=pages_->currentWidget()==legacyHttpFetchPage_;const auto q=legacyHttpFetchQuery();
    if((legacyHttpFetchSubmitted_||legacyHttpFetchResult_)&&(!q||legacyHttpFetchGeneration_!=generation_||legacyHttpFetchSubmittedEpoch_!=legacyHttpFetchEpoch_||q->SerializeAsString()!=legacyHttpFetchSubmitted_->SerializeAsString()))invalidateLegacyHttpFetchWorkbench();
    legacyHttpFetchNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());legacyHttpFetchRemote_->setEnabled(visible&&hasRepo_);legacyHttpFetchRun_->setEnabled(q&&!active_&&!pending_);legacyHttpFetchClose_->setEnabled(visible);legacyHttpFetchLog_->setEnabled(legacyHttpFetchRecord().has_value());legacyHttpFetchOpen_->setEnabled(legacyHttpFetchCurrent());legacyHttpFetchWrite_->setEnabled(false);
    if(visible&&!active_&&!pending_)setStatus(legacyHttpFetchStatus_->text());
}
void MainWindow::submitLegacyHttpFetchWorkbench(){
    const auto q=legacyHttpFetchQuery();if(!q||active_||pending_)return;invalidateLegacyHttpFetchWorkbench();legacyHttpFetchSubmitted_=q;legacyHttpFetchPending_=true;legacyHttpFetchGeneration_=generation_+1;legacyHttpFetchRequest_=id_+1;legacyHttpFetchSubmittedEpoch_=legacyHttpFetchEpoch_;
    legacyHttpFetchStatus_->setText(tr("正在只读核对直接远端配置；不建立连接。"));gitdock::v1::Request r;*r.mutable_transport_security()=*q;queue({Kind::LegacyHttpFetchWorkbench,std::move(r)});
}
void MainWindow::completeLegacyHttpFetchWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!legacyHttpFetchPending_||job.request.request_id()!=legacyHttpFetchRequest_||job.request.generation()!=legacyHttpFetchGeneration_)return;const auto q=legacyHttpFetchQuery();
    if(!current||!q||!legacyHttpFetchSubmitted_||legacyHttpFetchGeneration_!=generation_||legacyHttpFetchSubmittedEpoch_!=legacyHttpFetchEpoch_||job.request.transport_security().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=legacyHttpFetchSubmitted_->SerializeAsString()||!r.has_transport_security()){
        invalidateLegacyHttpFetchWorkbench();legacyHttpFetchStatus_->setText(tr("观察未完成或已过期；传输能力未知。"));updateLegacyHttpFetchWorkbench();return;
    }
    const auto &v=r.transport_security();const QStringList policy{"always","never","user","unknown"},tls{"true","false","unknown"};
    bool ok=v.kind()==1&&v.component()=="http-fetch"&&v.tree_id()==q->tree_id()&&v.remote_name()==q->remote_name()&&!v.write_allowed()&&!v.session_verified()&&v.endpoints_size()<=64&&v.includes()<=65536&&v.scoped_tls_count()<=65536&&legacyHttpPushValue(v.global_policy(),v.global_policy_count(),policy)&&legacyHttpPushValue(v.protocol_policy(),v.protocol_policy_count(),policy)&&legacyHttpPushValue(v.tls_verify(),v.tls_verify_count(),tls)&&v.policy_blocked()==(v.global_policy()=="never"||v.protocol_policy()=="never"||v.tls_verify()=="false");
    for(const auto &e:v.endpoints())ok=ok&&legacyHttpPushEndpoint(e);
    if(!ok){invalidateLegacyHttpFetchWorkbench();legacyHttpFetchStatus_->setText(tr("脱敏配置回应不一致；未开放传输。"));updateLegacyHttpFetchWorkbench();return;}
    legacyHttpFetchPending_=false;legacyHttpFetchResult_=v;
    legacyHttpFetchRows_->setRowCount(v.endpoints_size());for(int i=0;i<v.endpoints_size();++i){const auto &e=v.endpoints(i);const QStringList cells{e.push()?tr("独立推送"):tr("抓取"),qs(e.protocol()),qs(e.host())};for(int j=0;j<3;++j){auto *cell=new QTableWidgetItem(cells.at(j));cell->setData(Qt::AccessibleTextRole,cells.at(j));cell->setToolTip(cells.at(j).toHtmlEscaped());legacyHttpFetchRows_->setItem(i,j,cell);}}fitLegacyHttpPushRows(legacyHttpFetchRows_);
    legacyHttpFetchPolicy_->setText(tr("直接策略（不是有效配置）\nprotocol.allow：%1（%2 项）\nprotocol.http.allow：%3（%4 项）\nTLS 校验：%5（%6 项）\n限定 TLS：%7；include：%8；重写：%9。").arg(qs(v.global_policy())).arg(v.global_policy_count()).arg(qs(v.protocol_policy())).arg(v.protocol_policy_count()).arg(qs(v.tls_verify())).arg(v.tls_verify_count()).arg(v.scoped_tls_count()).arg(v.includes()).arg(v.rewrites()?tr("存在"):tr("未观察到")));
    legacyHttpFetchCatalog_->setText(v.catalog_observed()?(v.component_listed()?tr("本地命令目录列出 http-fetch；运行能力未知。"):tr("本地目录未列出 http-fetch；不代表服务端不可用。")):tr("本地组件目录未知。"));
    auto &audit=core_.taskAudit();int matches=0;
    if(audit.fetchScopeMatches(legacyHttpFetchTree_))for(const auto &record:audit.records())if(record.request==legacyHttpFetchRequest_&&record.generation==legacyHttpFetchGeneration_&&record.action==gitdock::v1::Request::kTransportSecurity&&record.repository==audit.currentRepository()&&record.tree==audit.currentTree()){++matches;if(!record.id.isEmpty()&&record.state==TaskAudit::Completed&&record.finished>=record.started)legacyHttpFetchAudit_=record;}
    if(matches!=1)legacyHttpFetchAudit_.reset();legacyHttpFetchStatus_->setText(v.policy_blocked()?tr("已观察直接阻止条件；未连接，不开放传输。"):tr("未观察直接阻止条件；有效策略及传输能力仍未知，不开放传输。"));updateLegacyHttpFetchWorkbench();
}
