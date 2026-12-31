// GD172 selected direct HTTPS configuration/catalog only. No certificate verification, credentials, network, or parent-session claim.
void MainWindow::buildHttpsRemoteWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("HTTPS 远程助手"),QStringLiteral("remote-https · direct configuration / read only"));httpsRemotePage_=f.page;f.page->setObjectName("httpsRemoteWorkbench");
    // Reserve the full native status/capability text at compact heights.
    // Reclaim local vertical layout padding, never reduce the text or row minimum.
    f.outer->setContentsMargins(8,6,8,6);f.outer->setSpacing(3);
    for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,4,6,4);pane->setSpacing(3);}
    f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({440,460});
    f.page->setStyleSheet(QStringLiteral(
        "QWidget#httpsRemoteWorkbench QLabel#section {font-size:15px;}"
        "QWidget#httpsRemoteWorkbench QLabel#info, QWidget#httpsRemoteWorkbench QLabel#httpsRemotePolicy, QWidget#httpsRemoteWorkbench QLabel#httpsRemoteCatalog, QWidget#httpsRemoteWorkbench QLabel#httpsRemoteCapability, QWidget#httpsRemoteWorkbench QLabel#httpsRemoteStatus {padding:3px 4px;}"
        "QWidget#httpsRemoteWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;}"
        "QWidget#httpsRemoteWorkbench QPushButton {padding:4px 8px;}"
        "QWidget#httpsRemoteWorkbench QLineEdit {padding:3px 6px;}"
        "QWidget#httpsRemoteWorkbench QHeaderView::section {padding:3px 4px;}"
        "QWidget#httpsRemoteWorkbench QTableView::item {padding:2px;}"));
    f.conditions->addWidget(label(tr("调用信息 · 本仓库直接配置"),"section"));
    f.conditions->addWidget(label(tr("明确选择远端名称（不是 URL）")));
    httpsRemoteRemote_=new QLineEdit;httpsRemoteRemote_->setMaxLength(64);httpsRemoteRemote_->setObjectName("httpsRemoteRemote");f.conditions->addWidget(httpsRemoteRemote_);
    httpsRemotePolicy_=label(tr("直接策略未观察；有效配置未知。"),"info");httpsRemotePolicy_->setTextFormat(Qt::PlainText);httpsRemotePolicy_->setWordWrap(true);httpsRemotePolicy_->setObjectName("httpsRemotePolicy");f.conditions->addWidget(httpsRemotePolicy_);
    httpsRemoteCatalog_=label(tr("组件清单未观察。"),"info");httpsRemoteCatalog_->setTextFormat(Qt::PlainText);httpsRemoteCatalog_->setWordWrap(true);httpsRemoteCatalog_->setObjectName("httpsRemoteCatalog");f.conditions->addWidget(httpsRemoteCatalog_);
    f.conditions->addWidget(label(tr("组件关系：fetch → remote-https → refs（关系说明；上层会话未采集，不连接）。"),"info"));f.conditions->addStretch();
    f.results->addWidget(label(tr("兼容性观察 · 实际脱敏远端地址"),"section"));
    httpsRemoteRows_=new QTableWidget(0,3,f.results->parentWidget());httpsRemoteRows_->setObjectName("httpsRemoteRows");httpsRemoteRows_->setHorizontalHeaderLabels({tr("方向"),tr("协议"),tr("脱敏主机")});httpsRemoteRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);httpsRemoteRows_->setSelectionMode(QAbstractItemView::NoSelection);httpsRemoteRows_->verticalHeader()->hide();httpsRemoteRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);httpsRemoteRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);httpsRemoteRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);httpsRemoteRows_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);httpsRemoteRows_->setWordWrap(true);httpsRemoteRows_->setTextElideMode(Qt::ElideNone);httpsRemoteRows_->ensurePolished();httpsRemoteRows_->horizontalHeader()->ensurePolished();f.results->addWidget(httpsRemoteRows_,1);
    connect(httpsRemoteRows_->horizontalHeader(),&QHeaderView::sectionResized,httpsRemoteRows_,[table=httpsRemoteRows_]{QTimer::singleShot(0,table,[table]{fitLegacyHttpPushRows(table);});});
    httpsRemoteCapability_=label(tr("上层会话、证书验证结果及认证：未知（未连接）；地址身份字段已隐藏，未调用凭据助手。"),"info");httpsRemoteCapability_->setTextFormat(Qt::PlainText);httpsRemoteCapability_->setWordWrap(true);httpsRemoteCapability_->setObjectName("httpsRemoteCapability");f.results->addWidget(httpsRemoteCapability_);
    httpsRemoteStatus_=label(tr("请明确选择并读取远端。"),"info");httpsRemoteStatus_->setTextFormat(Qt::PlainText);httpsRemoteStatus_->setWordWrap(true);httpsRemoteStatus_->setObjectName("httpsRemoteStatus");f.results->addWidget(httpsRemoteStatus_);
    httpsRemoteLog_=button(tr("操作日志（本次查询）"));httpsRemoteLog_->setObjectName("httpsRemoteLog");f.resultActions->addWidget(httpsRemoteLog_);f.resultActions->addStretch();
    httpsRemoteWrite_=button(tr("抓取执行（未授权）"));httpsRemoteWrite_->setObjectName("httpsRemoteWriteBlocked");httpsRemoteWrite_->setEnabled(false);f.resultActions->addWidget(httpsRemoteWrite_);
    httpsRemoteOpen_=button(tr("查看本地跟踪引用（不连接）"));httpsRemoteOpen_->setObjectName("httpsRemoteOpen");f.resultActions->addWidget(httpsRemoteOpen_);
    connect(httpsRemoteOpen_,&QPushButton::clicked,this,[this]{if(httpsRemoteCurrent()){const auto selected=qs(httpsRemoteResult_->remote_name());openFetchReviewPageForRemote(selected);}});
    auto *command=commandPreviewLabel(tr("直接配置／组件目录 · 只读 · 不发起传输"),"httpsRemoteCommand");command->setWordWrap(false);
    auto *commandScroll=commandPreviewPane(command,"httpsRemoteCommandScroll");f.actions->addWidget(commandScroll,1);commandScroll->ensurePolished();command->ensurePolished();commandScroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);
    commandScroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+commandScroll->horizontalScrollBar()->sizeHint().height()+2);
    httpsRemoteClose_=button(tr("返回历史"));httpsRemoteClose_->setObjectName("httpsRemoteClose");f.actions->addWidget(httpsRemoteClose_);
    httpsRemoteRun_=button(tr("核对 HTTPS 配置"),true);httpsRemoteRun_->setObjectName("httpsRemoteRun");f.actions->addWidget(httpsRemoteRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,httpsRemoteNav_,pages_,f.page);
    connect(httpsRemoteRemote_,&QLineEdit::textChanged,this,[this]{invalidateHttpsRemoteWorkbench();updateHttpsRemoteWorkbench();});
    connect(httpsRemoteRun_,&QPushButton::clicked,this,&MainWindow::submitHttpsRemoteWorkbench);
    connect(httpsRemoteClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(httpsRemoteLog_,&QPushButton::clicked,this,[this]{const auto exact=httpsRemoteRecord();if(exact)core_.taskAudit().showDialog(this,{}, {},&*exact,[this,selected=*exact]{const auto now=httpsRemoteRecord();return now&&now->id==selected.id&&now->repository==selected.repository&&now->tree==selected.tree&&now->request==selected.request&&now->generation==selected.generation&&now->action==selected.action&&now->state==selected.state&&now->started==selected.started&&now->finished==selected.finished&&now->error==selected.error;});});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==httpsRemotePage_;if(httpsRemoteVisible_&&!now)invalidateHttpsRemoteWorkbench();httpsRemoteVisible_=now;updateHttpsRemoteWorkbench();});updateHttpsRemoteWorkbench();
}
void MainWindow::openHttpsRemoteWorkbench(const QString &remote){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready())return;
    const auto selected=remote.isEmpty()?(httpsRemoteTree_==repo_.tree_id()&&httpsRemoteRepo_==repo_.repo_id()&&httpsRemoteHead_==repo_.head_oid()&&legacyHttpPushName(httpsRemoteRemote_->text())?httpsRemoteRemote_->text():QStringLiteral("origin")):remote;
    if(!legacyHttpPushName(selected))return;
    leavePreview();invalidateHttpsRemoteWorkbench();httpsRemoteTree_=repo_.tree_id();httpsRemoteRepo_=repo_.repo_id();httpsRemoteHead_=repo_.head_oid();
    {QSignalBlocker b(httpsRemoteRemote_);httpsRemoteRemote_->setText(selected);}
    pages_->setCurrentWidget(httpsRemotePage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(httpsRemoteNav_,0,6);updateHttpsRemoteWorkbench();
}
std::optional<gitdock::v1::TransportSecurityQuery> MainWindow::httpsRemoteQuery() const{
    if(!hasRepo_||!handshaken_||!core_.ready()||pages_->currentWidget()!=httpsRemotePage_||httpsRemoteTree_!=repo_.tree_id()||httpsRemoteRepo_!=repo_.repo_id()||httpsRemoteHead_!=repo_.head_oid()||!legacyHttpPushName(httpsRemoteRemote_->text()))return {};
    gitdock::v1::TransportSecurityQuery q;q.set_tree_id(httpsRemoteTree_);q.set_remote_name(utf8(httpsRemoteRemote_->text()));q.set_kind(4);return q;
}
void MainWindow::invalidateHttpsRemoteWorkbench(){
    if(!httpsRemotePage_)return;
    const bool own=httpsRemotePending_&&httpsRemoteSubmitted_&&active_&&!pending_&&active_->kind==Kind::HttpsRemoteWorkbench&&active_->request.request_id()==httpsRemoteRequest_&&active_->request.generation()==httpsRemoteGeneration_&&generation_==httpsRemoteGeneration_&&active_->request.transport_security().SerializeAsString()==httpsRemoteSubmitted_->SerializeAsString();
    ++httpsRemoteEpoch_;httpsRemotePending_=false;httpsRemoteSubmitted_.reset();httpsRemoteResult_.reset();httpsRemoteAudit_.reset();httpsRemoteRequest_=httpsRemoteGeneration_=httpsRemoteSubmittedEpoch_=0;
    httpsRemoteRows_->setRowCount(0);fitLegacyHttpPushRows(httpsRemoteRows_);httpsRemotePolicy_->setText(tr("直接策略未观察；有效配置未知。"));httpsRemoteCatalog_->setText(tr("组件清单未观察。"));httpsRemoteStatus_->setText(tr("旧观察已失效；需要明确重新核对。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::httpsRemoteCurrent() const{
    const auto q=httpsRemoteQuery();return q&&!active_&&!pending_&&!httpsRemotePending_&&httpsRemoteResult_&&httpsRemoteSubmitted_&&httpsRemoteGeneration_==generation_&&httpsRemoteSubmittedEpoch_==httpsRemoteEpoch_&&q->SerializeAsString()==httpsRemoteSubmitted_->SerializeAsString()&&httpsRemoteResult_->kind()==4&&httpsRemoteResult_->tree_id()==q->tree_id()&&httpsRemoteResult_->remote_name()==q->remote_name()&&!httpsRemoteResult_->write_allowed()&&!httpsRemoteResult_->session_verified();
}
std::optional<TaskAudit::Record> MainWindow::httpsRemoteRecord(){
    if(!httpsRemoteCurrent()||!httpsRemoteAudit_)return {};
    const auto &old=*httpsRemoteAudit_;auto &audit=core_.taskAudit();if(!audit.fetchScopeMatches(httpsRemoteTree_)||old.repository!=audit.currentRepository()||old.tree!=audit.currentTree())return {};
    int matches=0;std::optional<TaskAudit::Record> found;for(const auto &r:audit.records())if(r.repository==old.repository&&r.tree==old.tree&&r.request==old.request&&r.generation==old.generation&&r.action==old.action){++matches;if(r.id==old.id&&r.state==old.state&&r.error==old.error&&r.started==old.started&&r.finished==old.finished)found=r;}
    return matches==1?found:std::nullopt;
}
void MainWindow::updateHttpsRemoteWorkbench(){
    if(!httpsRemotePage_)return;const bool visible=pages_->currentWidget()==httpsRemotePage_;const auto q=httpsRemoteQuery();
    if((httpsRemoteSubmitted_||httpsRemoteResult_)&&(!q||httpsRemoteGeneration_!=generation_||httpsRemoteSubmittedEpoch_!=httpsRemoteEpoch_||q->SerializeAsString()!=httpsRemoteSubmitted_->SerializeAsString()))invalidateHttpsRemoteWorkbench();
    httpsRemoteNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());httpsRemoteRemote_->setEnabled(visible&&hasRepo_);httpsRemoteRun_->setEnabled(q&&!active_&&!pending_);httpsRemoteClose_->setEnabled(visible);httpsRemoteLog_->setEnabled(httpsRemoteRecord().has_value());httpsRemoteOpen_->setEnabled(httpsRemoteCurrent());httpsRemoteWrite_->setEnabled(false);
    if(visible&&!active_&&!pending_)setStatus(httpsRemoteStatus_->text());
}
void MainWindow::submitHttpsRemoteWorkbench(){
    const auto q=httpsRemoteQuery();if(!q||active_||pending_)return;invalidateHttpsRemoteWorkbench();httpsRemoteSubmitted_=q;httpsRemotePending_=true;httpsRemoteGeneration_=generation_+1;httpsRemoteRequest_=id_+1;httpsRemoteSubmittedEpoch_=httpsRemoteEpoch_;
    httpsRemoteStatus_->setText(tr("正在只读核对直接远端配置；不建立连接。"));gitdock::v1::Request r;*r.mutable_transport_security()=*q;queue({Kind::HttpsRemoteWorkbench,std::move(r)});
}
void MainWindow::completeHttpsRemoteWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!httpsRemotePending_||job.request.request_id()!=httpsRemoteRequest_||job.request.generation()!=httpsRemoteGeneration_)return;const auto q=httpsRemoteQuery();
    if(!current||!q||!httpsRemoteSubmitted_||httpsRemoteGeneration_!=generation_||httpsRemoteSubmittedEpoch_!=httpsRemoteEpoch_||job.request.transport_security().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=httpsRemoteSubmitted_->SerializeAsString()||!r.has_transport_security()){
        invalidateHttpsRemoteWorkbench();httpsRemoteStatus_->setText(tr("观察未完成或已过期；传输能力未知。"));updateHttpsRemoteWorkbench();return;
    }
    const auto &v=r.transport_security();const QStringList policy{"always","never","user","unknown"},tls{"true","false","unknown"};
    bool ok=v.kind()==4&&v.component()=="remote-https"&&v.tree_id()==q->tree_id()&&v.remote_name()==q->remote_name()&&!v.write_allowed()&&!v.session_verified()&&v.endpoints_size()<=64&&v.includes()<=65536&&v.scoped_tls_count()<=65536&&legacyHttpPushValue(v.global_policy(),v.global_policy_count(),policy)&&legacyHttpPushValue(v.protocol_policy(),v.protocol_policy_count(),policy)&&legacyHttpPushValue(v.tls_verify(),v.tls_verify_count(),tls)&&v.policy_blocked()==(v.global_policy()=="never"||v.protocol_policy()=="never"||v.tls_verify()=="false");
    for(const auto &e:v.endpoints())ok=ok&&legacyHttpPushEndpoint(e);
    if(!ok){invalidateHttpsRemoteWorkbench();httpsRemoteStatus_->setText(tr("脱敏配置回应不一致；未开放传输。"));updateHttpsRemoteWorkbench();return;}
    httpsRemotePending_=false;httpsRemoteResult_=v;
    httpsRemoteRows_->setRowCount(v.endpoints_size());for(int i=0;i<v.endpoints_size();++i){const auto &e=v.endpoints(i);const QStringList cells{e.push()?tr("独立推送"):tr("抓取"),qs(e.protocol()),qs(e.host())};for(int j=0;j<3;++j){auto *cell=new QTableWidgetItem(cells.at(j));cell->setData(Qt::AccessibleTextRole,cells.at(j));cell->setToolTip(cells.at(j).toHtmlEscaped());httpsRemoteRows_->setItem(i,j,cell);}}fitLegacyHttpPushRows(httpsRemoteRows_);
    httpsRemotePolicy_->setText(tr("直接策略（不是有效配置）\nprotocol.allow：%1（%2 项）\nprotocol.https.allow：%3（%4 项）\n直接 TLS 校验设置：%5（%6 项）\n限定 TLS：%7；include：%8；重写：%9。").arg(qs(v.global_policy())).arg(v.global_policy_count()).arg(qs(v.protocol_policy())).arg(v.protocol_policy_count()).arg(qs(v.tls_verify())).arg(v.tls_verify_count()).arg(v.scoped_tls_count()).arg(v.includes()).arg(v.rewrites()?tr("存在"):tr("未观察到")));
    httpsRemoteCatalog_->setText(v.catalog_observed()?(v.component_listed()?tr("本地命令目录列出 remote-https；运行能力未知。"):tr("本地目录未列出 remote-https；不代表服务端不可用。")):tr("本地组件目录未知。"));
    auto &audit=core_.taskAudit();int matches=0;
    if(audit.fetchScopeMatches(httpsRemoteTree_))for(const auto &record:audit.records())if(record.request==httpsRemoteRequest_&&record.generation==httpsRemoteGeneration_&&record.action==gitdock::v1::Request::kTransportSecurity&&record.repository==audit.currentRepository()&&record.tree==audit.currentTree()){++matches;if(!record.id.isEmpty()&&record.state==TaskAudit::Completed&&record.finished>=record.started)httpsRemoteAudit_=record;}
    if(matches!=1)httpsRemoteAudit_.reset();httpsRemoteStatus_->setText(v.policy_blocked()?tr("已观察直接阻止条件；未连接，不开放传输。"):tr("未观察直接阻止条件；有效策略及传输能力仍未知，不开放传输。"));updateHttpsRemoteWorkbench();
}
