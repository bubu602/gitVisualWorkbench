// GD174 selected direct FTPS configuration/catalog only. No FTPS session verification, credentials, network, or parent-session claim.
void MainWindow::buildFtpsRemoteWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("FTPS 兼容助手"),QStringLiteral("remote-ftps · direct configuration / read only"));ftpsRemotePage_=f.page;f.page->setObjectName("ftpsRemoteWorkbench");
    // Reserve the full native status/capability text at compact heights.
    // Reclaim local vertical layout padding, never reduce the text or row minimum.
    f.outer->setContentsMargins(8,6,8,6);f.outer->setSpacing(3);
    for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,4,6,4);pane->setSpacing(3);}
    f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({440,460});
    f.page->setStyleSheet(QStringLiteral(
        "QWidget#ftpsRemoteWorkbench QLabel#section {font-size:15px;}"
        "QWidget#ftpsRemoteWorkbench QLabel#info, QWidget#ftpsRemoteWorkbench QLabel#ftpsRemotePolicy, QWidget#ftpsRemoteWorkbench QLabel#ftpsRemoteCatalog, QWidget#ftpsRemoteWorkbench QLabel#ftpsRemoteCapability, QWidget#ftpsRemoteWorkbench QLabel#ftpsRemoteStatus {padding:3px 4px;}"
        "QWidget#ftpsRemoteWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;}"
        "QWidget#ftpsRemoteWorkbench QPushButton {padding:4px 8px;}"
        "QWidget#ftpsRemoteWorkbench QLineEdit {padding:3px 6px;}"
        "QWidget#ftpsRemoteWorkbench QHeaderView::section {padding:3px 4px;}"
        "QWidget#ftpsRemoteWorkbench QTableView::item {padding:2px;}"));
    f.conditions->addWidget(label(tr("调用信息 · 本仓库直接配置"),"section"));
    f.conditions->addWidget(label(tr("明确选择远端名称（不是 URL）")));
    ftpsRemoteRemote_=new QLineEdit;ftpsRemoteRemote_->setMaxLength(64);ftpsRemoteRemote_->setObjectName("ftpsRemoteRemote");f.conditions->addWidget(ftpsRemoteRemote_);
    ftpsRemotePolicy_=label(tr("直接策略未观察；有效配置未知。"),"info");ftpsRemotePolicy_->setTextFormat(Qt::PlainText);ftpsRemotePolicy_->setWordWrap(true);ftpsRemotePolicy_->setObjectName("ftpsRemotePolicy");f.conditions->addWidget(ftpsRemotePolicy_);
    ftpsRemoteCatalog_=label(tr("组件清单未观察。"),"info");ftpsRemoteCatalog_->setTextFormat(Qt::PlainText);ftpsRemoteCatalog_->setWordWrap(true);ftpsRemoteCatalog_->setObjectName("ftpsRemoteCatalog");f.conditions->addWidget(ftpsRemoteCatalog_);
    f.conditions->addWidget(label(tr("组件关系：remote-ftps · 传输能力（仅本地目录观察，不运行助手）。"),"info"));f.conditions->addStretch();
    f.results->addWidget(label(tr("兼容性观察 · 实际脱敏远端地址"),"section"));
    ftpsRemoteRows_=new QTableWidget(0,3,f.results->parentWidget());ftpsRemoteRows_->setObjectName("ftpsRemoteRows");ftpsRemoteRows_->setHorizontalHeaderLabels({tr("方向"),tr("协议"),tr("脱敏主机")});ftpsRemoteRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);ftpsRemoteRows_->setSelectionMode(QAbstractItemView::NoSelection);ftpsRemoteRows_->verticalHeader()->hide();ftpsRemoteRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);ftpsRemoteRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);ftpsRemoteRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);ftpsRemoteRows_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);ftpsRemoteRows_->setWordWrap(true);ftpsRemoteRows_->setTextElideMode(Qt::ElideNone);ftpsRemoteRows_->ensurePolished();ftpsRemoteRows_->horizontalHeader()->ensurePolished();f.results->addWidget(ftpsRemoteRows_,1);
    connect(ftpsRemoteRows_->horizontalHeader(),&QHeaderView::sectionResized,ftpsRemoteRows_,[table=ftpsRemoteRows_]{QTimer::singleShot(0,table,[table]{fitLegacyHttpPushRows(table);});});
    ftpsRemoteCapability_=label(tr("服务端能力及认证：未知（未连接）；没有已验证会话。地址身份字段已隐藏，未调用凭据助手。"),"info");ftpsRemoteCapability_->setTextFormat(Qt::PlainText);ftpsRemoteCapability_->setWordWrap(true);ftpsRemoteCapability_->setObjectName("ftpsRemoteCapability");f.results->addWidget(ftpsRemoteCapability_);
    ftpsRemoteStatus_=label(tr("请明确选择并读取远端。"),"info");ftpsRemoteStatus_->setTextFormat(Qt::PlainText);ftpsRemoteStatus_->setWordWrap(true);ftpsRemoteStatus_->setObjectName("ftpsRemoteStatus");f.results->addWidget(ftpsRemoteStatus_);
    ftpsRemoteLog_=button(tr("操作日志（本次查询）"));ftpsRemoteLog_->setObjectName("ftpsRemoteLog");f.resultActions->addWidget(ftpsRemoteLog_);f.resultActions->addStretch();
    ftpsRemoteWrite_=button(tr("抓取执行（未授权）"));ftpsRemoteWrite_->setObjectName("ftpsRemoteWriteBlocked");ftpsRemoteWrite_->setEnabled(false);f.resultActions->addWidget(ftpsRemoteWrite_);
    ftpsRemoteOpen_=button(tr("查看远程配置（不连接）"));ftpsRemoteOpen_->setObjectName("ftpsRemoteOpen");f.resultActions->addWidget(ftpsRemoteOpen_);
    connect(ftpsRemoteOpen_,&QPushButton::clicked,this,[this]{if(ftpsRemoteCurrent()){const auto selected=qs(ftpsRemoteResult_->remote_name());openRemoteConfigPageForRemote(selected);}});
    auto *command=commandPreviewLabel(tr("直接配置／组件目录 · 只读 · 不发起传输"),"ftpsRemoteCommand");command->setWordWrap(false);
    auto *commandScroll=commandPreviewPane(command,"ftpsRemoteCommandScroll");f.actions->addWidget(commandScroll,1);commandScroll->ensurePolished();command->ensurePolished();commandScroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);
    commandScroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+commandScroll->horizontalScrollBar()->sizeHint().height()+2);
    ftpsRemoteClose_=button(tr("返回历史"));ftpsRemoteClose_->setObjectName("ftpsRemoteClose");f.actions->addWidget(ftpsRemoteClose_);
    ftpsRemoteRun_=button(tr("核对 FTPS 配置"),true);ftpsRemoteRun_->setObjectName("ftpsRemoteRun");f.actions->addWidget(ftpsRemoteRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,ftpsRemoteNav_,pages_,f.page);
    connect(ftpsRemoteRemote_,&QLineEdit::textChanged,this,[this]{invalidateFtpsRemoteWorkbench();updateFtpsRemoteWorkbench();});
    connect(ftpsRemoteRun_,&QPushButton::clicked,this,&MainWindow::submitFtpsRemoteWorkbench);
    connect(ftpsRemoteClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(ftpsRemoteLog_,&QPushButton::clicked,this,[this]{const auto exact=ftpsRemoteRecord();if(exact)core_.taskAudit().showDialog(this,{}, {},&*exact,[this,selected=*exact]{const auto now=ftpsRemoteRecord();return now&&now->id==selected.id&&now->repository==selected.repository&&now->tree==selected.tree&&now->request==selected.request&&now->generation==selected.generation&&now->action==selected.action&&now->state==selected.state&&now->started==selected.started&&now->finished==selected.finished&&now->error==selected.error;});});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==ftpsRemotePage_;if(ftpsRemoteVisible_&&!now)invalidateFtpsRemoteWorkbench();ftpsRemoteVisible_=now;updateFtpsRemoteWorkbench();});updateFtpsRemoteWorkbench();
}
void MainWindow::openFtpsRemoteWorkbench(const QString &remote){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready())return;
    const auto selected=remote.isEmpty()?(ftpsRemoteTree_==repo_.tree_id()&&ftpsRemoteRepo_==repo_.repo_id()&&ftpsRemoteHead_==repo_.head_oid()&&legacyHttpPushName(ftpsRemoteRemote_->text())?ftpsRemoteRemote_->text():QStringLiteral("origin")):remote;
    if(!legacyHttpPushName(selected))return;
    leavePreview();invalidateFtpsRemoteWorkbench();ftpsRemoteTree_=repo_.tree_id();ftpsRemoteRepo_=repo_.repo_id();ftpsRemoteHead_=repo_.head_oid();
    {QSignalBlocker b(ftpsRemoteRemote_);ftpsRemoteRemote_->setText(selected);}
    pages_->setCurrentWidget(ftpsRemotePage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(ftpsRemoteNav_,0,6);updateFtpsRemoteWorkbench();
}
std::optional<gitdock::v1::TransportSecurityQuery> MainWindow::ftpsRemoteQuery() const{
    if(!hasRepo_||!handshaken_||!core_.ready()||pages_->currentWidget()!=ftpsRemotePage_||ftpsRemoteTree_!=repo_.tree_id()||ftpsRemoteRepo_!=repo_.repo_id()||ftpsRemoteHead_!=repo_.head_oid()||!legacyHttpPushName(ftpsRemoteRemote_->text()))return {};
    gitdock::v1::TransportSecurityQuery q;q.set_tree_id(ftpsRemoteTree_);q.set_remote_name(utf8(ftpsRemoteRemote_->text()));q.set_kind(6);return q;
}
void MainWindow::invalidateFtpsRemoteWorkbench(){
    if(!ftpsRemotePage_)return;
    const bool own=ftpsRemotePending_&&ftpsRemoteSubmitted_&&active_&&!pending_&&active_->kind==Kind::FtpsRemoteWorkbench&&active_->request.request_id()==ftpsRemoteRequest_&&active_->request.generation()==ftpsRemoteGeneration_&&generation_==ftpsRemoteGeneration_&&active_->request.transport_security().SerializeAsString()==ftpsRemoteSubmitted_->SerializeAsString();
    ++ftpsRemoteEpoch_;ftpsRemotePending_=false;ftpsRemoteSubmitted_.reset();ftpsRemoteResult_.reset();ftpsRemoteAudit_.reset();ftpsRemoteRequest_=ftpsRemoteGeneration_=ftpsRemoteSubmittedEpoch_=0;
    ftpsRemoteRows_->setRowCount(0);fitLegacyHttpPushRows(ftpsRemoteRows_);ftpsRemotePolicy_->setText(tr("直接策略未观察；有效配置未知。"));ftpsRemoteCatalog_->setText(tr("组件清单未观察。"));ftpsRemoteStatus_->setText(tr("旧观察已失效；需要明确重新核对。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::ftpsRemoteCurrent() const{
    const auto q=ftpsRemoteQuery();return q&&!active_&&!pending_&&!ftpsRemotePending_&&ftpsRemoteResult_&&ftpsRemoteSubmitted_&&ftpsRemoteGeneration_==generation_&&ftpsRemoteSubmittedEpoch_==ftpsRemoteEpoch_&&q->SerializeAsString()==ftpsRemoteSubmitted_->SerializeAsString()&&ftpsRemoteResult_->kind()==6&&ftpsRemoteResult_->tree_id()==q->tree_id()&&ftpsRemoteResult_->remote_name()==q->remote_name()&&!ftpsRemoteResult_->write_allowed()&&!ftpsRemoteResult_->session_verified();
}
std::optional<TaskAudit::Record> MainWindow::ftpsRemoteRecord(){
    if(!ftpsRemoteCurrent()||!ftpsRemoteAudit_)return {};
    const auto &old=*ftpsRemoteAudit_;auto &audit=core_.taskAudit();if(!audit.fetchScopeMatches(ftpsRemoteTree_)||old.repository!=audit.currentRepository()||old.tree!=audit.currentTree())return {};
    int matches=0;std::optional<TaskAudit::Record> found;for(const auto &r:audit.records())if(r.repository==old.repository&&r.tree==old.tree&&r.request==old.request&&r.generation==old.generation&&r.action==old.action){++matches;if(r.id==old.id&&r.state==old.state&&r.error==old.error&&r.started==old.started&&r.finished==old.finished)found=r;}
    return matches==1?found:std::nullopt;
}
void MainWindow::updateFtpsRemoteWorkbench(){
    if(!ftpsRemotePage_)return;const bool visible=pages_->currentWidget()==ftpsRemotePage_;const auto q=ftpsRemoteQuery();
    if((ftpsRemoteSubmitted_||ftpsRemoteResult_)&&(!q||ftpsRemoteGeneration_!=generation_||ftpsRemoteSubmittedEpoch_!=ftpsRemoteEpoch_||q->SerializeAsString()!=ftpsRemoteSubmitted_->SerializeAsString()))invalidateFtpsRemoteWorkbench();
    ftpsRemoteNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());ftpsRemoteRemote_->setEnabled(visible&&hasRepo_);ftpsRemoteRun_->setEnabled(q&&!active_&&!pending_);ftpsRemoteClose_->setEnabled(visible);ftpsRemoteLog_->setEnabled(ftpsRemoteRecord().has_value());ftpsRemoteOpen_->setEnabled(ftpsRemoteCurrent());ftpsRemoteWrite_->setEnabled(false);
    if(visible&&!active_&&!pending_)setStatus(ftpsRemoteStatus_->text());
}
void MainWindow::submitFtpsRemoteWorkbench(){
    const auto q=ftpsRemoteQuery();if(!q||active_||pending_)return;invalidateFtpsRemoteWorkbench();ftpsRemoteSubmitted_=q;ftpsRemotePending_=true;ftpsRemoteGeneration_=generation_+1;ftpsRemoteRequest_=id_+1;ftpsRemoteSubmittedEpoch_=ftpsRemoteEpoch_;
    ftpsRemoteStatus_->setText(tr("正在只读核对直接远端配置；不建立连接。"));gitdock::v1::Request r;*r.mutable_transport_security()=*q;queue({Kind::FtpsRemoteWorkbench,std::move(r)});
}
void MainWindow::completeFtpsRemoteWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!ftpsRemotePending_||job.request.request_id()!=ftpsRemoteRequest_||job.request.generation()!=ftpsRemoteGeneration_)return;const auto q=ftpsRemoteQuery();
    if(!current||!q||!ftpsRemoteSubmitted_||ftpsRemoteGeneration_!=generation_||ftpsRemoteSubmittedEpoch_!=ftpsRemoteEpoch_||job.request.transport_security().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=ftpsRemoteSubmitted_->SerializeAsString()||!r.has_transport_security()){
        invalidateFtpsRemoteWorkbench();ftpsRemoteStatus_->setText(tr("观察未完成或已过期；传输能力未知。"));updateFtpsRemoteWorkbench();return;
    }
    const auto &v=r.transport_security();const QStringList policy{"always","never","user","unknown"},tls{"true","false","unknown"};
    bool ok=v.kind()==6&&v.component()=="remote-ftps"&&v.tree_id()==q->tree_id()&&v.remote_name()==q->remote_name()&&!v.write_allowed()&&!v.session_verified()&&v.endpoints_size()<=64&&v.includes()<=65536&&v.scoped_tls_count()<=65536&&legacyHttpPushValue(v.global_policy(),v.global_policy_count(),policy)&&legacyHttpPushValue(v.protocol_policy(),v.protocol_policy_count(),policy)&&legacyHttpPushValue(v.tls_verify(),v.tls_verify_count(),tls)&&v.policy_blocked()==(v.global_policy()=="never"||v.protocol_policy()=="never"||v.tls_verify()=="false");
    for(const auto &e:v.endpoints())ok=ok&&legacyHttpPushEndpoint(e);
    if(!ok){invalidateFtpsRemoteWorkbench();ftpsRemoteStatus_->setText(tr("脱敏配置回应不一致；未开放传输。"));updateFtpsRemoteWorkbench();return;}
    ftpsRemotePending_=false;ftpsRemoteResult_=v;
    ftpsRemoteRows_->setRowCount(v.endpoints_size());for(int i=0;i<v.endpoints_size();++i){const auto &e=v.endpoints(i);const QStringList cells{e.push()?tr("独立推送"):tr("抓取"),qs(e.protocol()),qs(e.host())};for(int j=0;j<3;++j){auto *cell=new QTableWidgetItem(cells.at(j));cell->setData(Qt::AccessibleTextRole,cells.at(j));cell->setToolTip(cells.at(j).toHtmlEscaped());ftpsRemoteRows_->setItem(i,j,cell);}}fitLegacyHttpPushRows(ftpsRemoteRows_);
    ftpsRemotePolicy_->setText(tr("直接策略（不是有效配置）\nprotocol.allow：%1（%2 项）\nprotocol.ftps.allow：%3（%4 项）\nHTTP TLS 设置（不代表 FTPS）：%5（%6 项）\n限定 HTTP TLS 记录：%7；include：%8；重写：%9。").arg(qs(v.global_policy())).arg(v.global_policy_count()).arg(qs(v.protocol_policy())).arg(v.protocol_policy_count()).arg(qs(v.tls_verify())).arg(v.tls_verify_count()).arg(v.scoped_tls_count()).arg(v.includes()).arg(v.rewrites()?tr("存在"):tr("未观察到")));
    ftpsRemoteCatalog_->setText(v.catalog_observed()?(v.component_listed()?tr("本地命令目录列出 remote-ftps；运行能力未知。"):tr("本地目录未列出 remote-ftps；不代表服务端不可用。")):tr("本地组件目录未知。"));
    auto &audit=core_.taskAudit();int matches=0;
    if(audit.fetchScopeMatches(ftpsRemoteTree_))for(const auto &record:audit.records())if(record.request==ftpsRemoteRequest_&&record.generation==ftpsRemoteGeneration_&&record.action==gitdock::v1::Request::kTransportSecurity&&record.repository==audit.currentRepository()&&record.tree==audit.currentTree()){++matches;if(!record.id.isEmpty()&&record.state==TaskAudit::Completed&&record.finished>=record.started)ftpsRemoteAudit_=record;}
    if(matches!=1)ftpsRemoteAudit_.reset();const bool directBlock=v.global_policy()=="never"||v.protocol_policy()=="never";ftpsRemoteStatus_->setText(directBlock?tr("已观察直接协议禁止条件；未连接，不开放传输。"):v.policy_blocked()?tr("原生诊断报告阻止条件；HTTP TLS 不代表 FTPS 有效策略。未连接，不开放传输。"):tr("未观察直接协议禁止条件；有效策略及传输能力仍未知，不开放传输。"));updateFtpsRemoteWorkbench();
}
