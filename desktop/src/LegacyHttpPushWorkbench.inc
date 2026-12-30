// GD170: genuine selected direct remote metadata and fixed local component
// catalog only. WebDAV/server/update-ref capability is not inferred or tested.
namespace {
bool legacyHttpPushName(const QString &name){
    static const QRegularExpression safe(QStringLiteral("^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}\\z"));
    return safe.match(name).hasMatch()&&!name.contains("..")&&!name.endsWith('.')&&!name.endsWith(".lock");
}
bool legacyHttpPushEndpoint(const gitdock::v1::TransportEndpoint &e){
    static const QRegularExpression host(QStringLiteral("^[a-z0-9:.-]{1,253}\\z"));
    const auto protocol=qs(e.protocol()),name=qs(e.host());
    const QStringList protocols{"http","https","ftp","ftps","git","ssh","local","ext","fd","custom-helper","unknown"};
    if(!e.redacted()||!protocols.contains(protocol))return false;
    if(name==QStringLiteral("[地址已隐藏]"))return true;
    return (protocol=="http"||protocol=="https"||protocol=="ftp"||protocol=="ftps"||protocol=="git"||protocol=="ssh")&&host.match(name).hasMatch();
}
bool legacyHttpPushValue(const std::string &value,uint32_t count,const QStringList &allowed){
    return count<=65536&&(count==0?value=="unobserved":allowed.contains(qs(value)));
}
void fitLegacyHttpPushRows(QTableWidget *table){
    if(!table)return;
    table->resizeRowsToContents();int rowsHeight=0;
    for(int i=0;i<table->rowCount();++i){
        const int height=std::max(30,table->rowHeight(i));
        if(table->rowHeight(i)!=height)table->setRowHeight(i,height);
        if(i<2)rowsHeight+=height; // larger real catalogs retain table scrolling
    }
    const int needed=table->horizontalHeader()->sizeHint().height()+rowsHeight+2*table->frameWidth()+table->horizontalScrollBar()->sizeHint().height()+2;
    if(table->minimumHeight()!=needed)table->setMinimumHeight(needed);
}
}
void MainWindow::buildLegacyHttpPushWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("旧式 HTTP 推送"),QStringLiteral("http-push · direct configuration / read only"));legacyHttpPushPage_=f.page;f.page->setObjectName("legacyHttpPushWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);
    for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,6,6,6);pane->setSpacing(4);}
    f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({440,460});
    f.page->setStyleSheet(QStringLiteral(
        "QWidget#legacyHttpPushWorkbench QLabel#section {font-size:15px;}"
        "QWidget#legacyHttpPushWorkbench QLabel#info, QWidget#legacyHttpPushWorkbench QLabel#legacyHttpPushPolicy, QWidget#legacyHttpPushWorkbench QLabel#legacyHttpPushCatalog, QWidget#legacyHttpPushWorkbench QLabel#legacyHttpPushCapability, QWidget#legacyHttpPushWorkbench QLabel#legacyHttpPushStatus {padding:3px 4px;}"
        "QWidget#legacyHttpPushWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;}"
        "QWidget#legacyHttpPushWorkbench QPushButton {padding:4px 8px;}"
        "QWidget#legacyHttpPushWorkbench QLineEdit {padding:3px 6px;}"
        "QWidget#legacyHttpPushWorkbench QHeaderView::section {padding:3px 4px;}"
        "QWidget#legacyHttpPushWorkbench QTableView::item {padding:2px;}"));
    f.conditions->addWidget(label(tr("调用信息 · 本仓库直接配置"),"section"));
    f.conditions->addWidget(label(tr("明确选择远端名称（不是 URL）")));
    legacyHttpPushRemote_=new QLineEdit;legacyHttpPushRemote_->setMaxLength(64);legacyHttpPushRemote_->setObjectName("legacyHttpPushRemote");f.conditions->addWidget(legacyHttpPushRemote_);
    legacyHttpPushPolicy_=label(tr("直接策略未观察；有效配置未知。"),"info");legacyHttpPushPolicy_->setTextFormat(Qt::PlainText);legacyHttpPushPolicy_->setWordWrap(true);legacyHttpPushPolicy_->setObjectName("legacyHttpPushPolicy");f.conditions->addWidget(legacyHttpPushPolicy_);
    legacyHttpPushCatalog_=label(tr("组件清单未观察。"),"info");legacyHttpPushCatalog_->setTextFormat(Qt::PlainText);legacyHttpPushCatalog_->setWordWrap(true);legacyHttpPushCatalog_->setObjectName("legacyHttpPushCatalog");f.conditions->addWidget(legacyHttpPushCatalog_);
    f.conditions->addWidget(label(tr("组件关系：push → WebDAV → http-push（关系说明；不建立连接）。"),"info"));f.conditions->addStretch();
    f.results->addWidget(label(tr("兼容性观察 · 实际脱敏远端地址"),"section"));
    legacyHttpPushRows_=new QTableWidget(0,3,f.results->parentWidget());legacyHttpPushRows_->setObjectName("legacyHttpPushRows");legacyHttpPushRows_->setHorizontalHeaderLabels({tr("方向"),tr("协议"),tr("脱敏主机")});legacyHttpPushRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);legacyHttpPushRows_->setSelectionMode(QAbstractItemView::NoSelection);legacyHttpPushRows_->verticalHeader()->hide();legacyHttpPushRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);legacyHttpPushRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);legacyHttpPushRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);legacyHttpPushRows_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);legacyHttpPushRows_->setWordWrap(true);legacyHttpPushRows_->setTextElideMode(Qt::ElideNone);legacyHttpPushRows_->ensurePolished();legacyHttpPushRows_->horizontalHeader()->ensurePolished();f.results->addWidget(legacyHttpPushRows_,1);
    connect(legacyHttpPushRows_->horizontalHeader(),&QHeaderView::sectionResized,legacyHttpPushRows_,[table=legacyHttpPushRows_]{QTimer::singleShot(0,table,[table]{fitLegacyHttpPushRows(table);});});
    legacyHttpPushCapability_=label(tr("WebDAV 写入／服务端认证与能力：未知（未连接）；更新引用：未执行。无写入授权。"),"info");legacyHttpPushCapability_->setTextFormat(Qt::PlainText);legacyHttpPushCapability_->setWordWrap(true);legacyHttpPushCapability_->setObjectName("legacyHttpPushCapability");f.results->addWidget(legacyHttpPushCapability_);
    legacyHttpPushStatus_=label(tr("请明确选择并读取远端。"),"info");legacyHttpPushStatus_->setTextFormat(Qt::PlainText);legacyHttpPushStatus_->setWordWrap(true);legacyHttpPushStatus_->setObjectName("legacyHttpPushStatus");f.results->addWidget(legacyHttpPushStatus_);
    legacyHttpPushLog_=button(tr("操作日志（本次查询）"));legacyHttpPushLog_->setObjectName("legacyHttpPushLog");f.resultActions->addWidget(legacyHttpPushLog_);f.resultActions->addStretch();
    legacyHttpPushWrite_=button(tr("推送／试写（未授权）"));legacyHttpPushWrite_->setObjectName("legacyHttpPushWriteBlocked");legacyHttpPushWrite_->setEnabled(false);f.resultActions->addWidget(legacyHttpPushWrite_);
    auto *command=commandPreviewLabel(tr("直接配置／组件目录 · 只读 · 不发起传输或试写"),"legacyHttpPushCommand");command->setWordWrap(false);
    auto *commandScroll=commandPreviewPane(command,"legacyHttpPushCommandScroll");f.actions->addWidget(commandScroll,1);commandScroll->ensurePolished();command->ensurePolished();commandScroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);
    commandScroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+commandScroll->horizontalScrollBar()->sizeHint().height()+2);
    legacyHttpPushClose_=button(tr("返回历史"));legacyHttpPushClose_->setObjectName("legacyHttpPushClose");f.actions->addWidget(legacyHttpPushClose_);
    legacyHttpPushRun_=button(tr("检查远程地址"),true);legacyHttpPushRun_->setObjectName("legacyHttpPushRun");f.actions->addWidget(legacyHttpPushRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,legacyHttpPushNav_,pages_,f.page);
    connect(legacyHttpPushRemote_,&QLineEdit::textChanged,this,[this]{invalidateLegacyHttpPushWorkbench();updateLegacyHttpPushWorkbench();});
    connect(legacyHttpPushRun_,&QPushButton::clicked,this,&MainWindow::submitLegacyHttpPushWorkbench);
    connect(legacyHttpPushClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(legacyHttpPushLog_,&QPushButton::clicked,this,[this]{const auto exact=legacyHttpPushRecord();if(exact)core_.taskAudit().showDialog(this,{}, {},&*exact,[this,selected=*exact]{const auto now=legacyHttpPushRecord();return now&&now->id==selected.id&&now->repository==selected.repository&&now->tree==selected.tree&&now->request==selected.request&&now->generation==selected.generation&&now->action==selected.action&&now->state==selected.state&&now->started==selected.started&&now->finished==selected.finished&&now->error==selected.error;});});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==legacyHttpPushPage_;if(legacyHttpPushVisible_&&!now)invalidateLegacyHttpPushWorkbench();legacyHttpPushVisible_=now;updateLegacyHttpPushWorkbench();});updateLegacyHttpPushWorkbench();
}
void MainWindow::openLegacyHttpPushWorkbench(const QString &remote){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||!legacyHttpPushName(remote))return;
    leavePreview();invalidateLegacyHttpPushWorkbench();legacyHttpPushTree_=repo_.tree_id();legacyHttpPushRepo_=repo_.repo_id();legacyHttpPushHead_=repo_.head_oid();
    {QSignalBlocker b(legacyHttpPushRemote_);legacyHttpPushRemote_->setText(remote);}
    pages_->setCurrentWidget(legacyHttpPushPage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(legacyHttpPushNav_,0,6);updateLegacyHttpPushWorkbench();
}
std::optional<gitdock::v1::TransportSecurityQuery> MainWindow::legacyHttpPushQuery() const{
    if(!hasRepo_||!handshaken_||!core_.ready()||pages_->currentWidget()!=legacyHttpPushPage_||legacyHttpPushTree_!=repo_.tree_id()||legacyHttpPushRepo_!=repo_.repo_id()||legacyHttpPushHead_!=repo_.head_oid()||!legacyHttpPushName(legacyHttpPushRemote_->text()))return {};
    gitdock::v1::TransportSecurityQuery q;q.set_tree_id(legacyHttpPushTree_);q.set_remote_name(utf8(legacyHttpPushRemote_->text()));q.set_kind(2);return q;
}
void MainWindow::invalidateLegacyHttpPushWorkbench(){
    if(!legacyHttpPushPage_)return;
    const bool own=legacyHttpPushPending_&&legacyHttpPushSubmitted_&&active_&&!pending_&&active_->kind==Kind::LegacyHttpPushWorkbench&&active_->request.request_id()==legacyHttpPushRequest_&&active_->request.generation()==legacyHttpPushGeneration_&&generation_==legacyHttpPushGeneration_&&active_->request.transport_security().SerializeAsString()==legacyHttpPushSubmitted_->SerializeAsString();
    ++legacyHttpPushEpoch_;legacyHttpPushPending_=false;legacyHttpPushSubmitted_.reset();legacyHttpPushResult_.reset();legacyHttpPushAudit_.reset();legacyHttpPushRequest_=legacyHttpPushGeneration_=legacyHttpPushSubmittedEpoch_=0;
    legacyHttpPushRows_->setRowCount(0);fitLegacyHttpPushRows(legacyHttpPushRows_);legacyHttpPushPolicy_->setText(tr("直接策略未观察；有效配置未知。"));legacyHttpPushCatalog_->setText(tr("组件清单未观察。"));legacyHttpPushStatus_->setText(tr("旧观察已失效；需要明确重新核对。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::legacyHttpPushCurrent() const{
    const auto q=legacyHttpPushQuery();return q&&!active_&&!pending_&&!legacyHttpPushPending_&&legacyHttpPushResult_&&legacyHttpPushSubmitted_&&legacyHttpPushGeneration_==generation_&&legacyHttpPushSubmittedEpoch_==legacyHttpPushEpoch_&&q->SerializeAsString()==legacyHttpPushSubmitted_->SerializeAsString()&&legacyHttpPushResult_->kind()==2&&legacyHttpPushResult_->tree_id()==q->tree_id()&&legacyHttpPushResult_->remote_name()==q->remote_name()&&!legacyHttpPushResult_->write_allowed()&&!legacyHttpPushResult_->session_verified();
}
std::optional<TaskAudit::Record> MainWindow::legacyHttpPushRecord(){
    if(!legacyHttpPushCurrent()||!legacyHttpPushAudit_)return {};
    const auto &old=*legacyHttpPushAudit_;auto &audit=core_.taskAudit();if(!audit.fetchScopeMatches(legacyHttpPushTree_)||old.repository!=audit.currentRepository()||old.tree!=audit.currentTree())return {};
    int matches=0;std::optional<TaskAudit::Record> found;for(const auto &r:audit.records())if(r.repository==old.repository&&r.tree==old.tree&&r.request==old.request&&r.generation==old.generation&&r.action==old.action){++matches;if(r.id==old.id&&r.state==old.state&&r.error==old.error&&r.started==old.started&&r.finished==old.finished)found=r;}
    return matches==1?found:std::nullopt;
}
void MainWindow::updateLegacyHttpPushWorkbench(){
    if(!legacyHttpPushPage_)return;const bool visible=pages_->currentWidget()==legacyHttpPushPage_;const auto q=legacyHttpPushQuery();
    if((legacyHttpPushSubmitted_||legacyHttpPushResult_)&&(!q||legacyHttpPushGeneration_!=generation_||legacyHttpPushSubmittedEpoch_!=legacyHttpPushEpoch_||q->SerializeAsString()!=legacyHttpPushSubmitted_->SerializeAsString()))invalidateLegacyHttpPushWorkbench();
    legacyHttpPushNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());legacyHttpPushRemote_->setEnabled(visible&&hasRepo_);legacyHttpPushRun_->setEnabled(q&&!active_&&!pending_);legacyHttpPushClose_->setEnabled(visible);legacyHttpPushLog_->setEnabled(legacyHttpPushRecord().has_value());legacyHttpPushWrite_->setEnabled(false);
    if(visible&&!active_&&!pending_)setStatus(legacyHttpPushStatus_->text());
}
void MainWindow::submitLegacyHttpPushWorkbench(){
    const auto q=legacyHttpPushQuery();if(!q||active_||pending_)return;invalidateLegacyHttpPushWorkbench();legacyHttpPushSubmitted_=q;legacyHttpPushPending_=true;legacyHttpPushGeneration_=generation_+1;legacyHttpPushRequest_=id_+1;legacyHttpPushSubmittedEpoch_=legacyHttpPushEpoch_;
    legacyHttpPushStatus_->setText(tr("正在只读核对直接远端配置；不建立连接。"));gitdock::v1::Request r;*r.mutable_transport_security()=*q;queue({Kind::LegacyHttpPushWorkbench,std::move(r)});
}
void MainWindow::completeLegacyHttpPushWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!legacyHttpPushPending_||job.request.request_id()!=legacyHttpPushRequest_||job.request.generation()!=legacyHttpPushGeneration_)return;const auto q=legacyHttpPushQuery();
    if(!current||!q||!legacyHttpPushSubmitted_||legacyHttpPushGeneration_!=generation_||legacyHttpPushSubmittedEpoch_!=legacyHttpPushEpoch_||job.request.transport_security().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=legacyHttpPushSubmitted_->SerializeAsString()||!r.has_transport_security()){
        invalidateLegacyHttpPushWorkbench();legacyHttpPushStatus_->setText(tr("观察未完成或已过期；写入能力未知。"));updateLegacyHttpPushWorkbench();return;
    }
    const auto &v=r.transport_security();const QStringList policy{"always","never","user","unknown"},tls{"true","false","unknown"};
    bool ok=v.kind()==2&&v.component()=="http-push"&&v.tree_id()==q->tree_id()&&v.remote_name()==q->remote_name()&&!v.write_allowed()&&!v.session_verified()&&v.endpoints_size()<=64&&v.includes()<=65536&&v.scoped_tls_count()<=65536&&legacyHttpPushValue(v.global_policy(),v.global_policy_count(),policy)&&legacyHttpPushValue(v.protocol_policy(),v.protocol_policy_count(),policy)&&legacyHttpPushValue(v.tls_verify(),v.tls_verify_count(),tls)&&v.policy_blocked()==(v.global_policy()=="never"||v.protocol_policy()=="never"||v.tls_verify()=="false");
    for(const auto &e:v.endpoints())ok=ok&&legacyHttpPushEndpoint(e);
    if(!ok){invalidateLegacyHttpPushWorkbench();legacyHttpPushStatus_->setText(tr("脱敏配置回应不一致；未开放写入。"));updateLegacyHttpPushWorkbench();return;}
    legacyHttpPushPending_=false;legacyHttpPushResult_=v;
    legacyHttpPushRows_->setRowCount(v.endpoints_size());for(int i=0;i<v.endpoints_size();++i){const auto &e=v.endpoints(i);const QStringList cells{e.push()?tr("独立推送"):tr("抓取"),qs(e.protocol()),qs(e.host())};for(int j=0;j<3;++j){auto *cell=new QTableWidgetItem(cells.at(j));cell->setData(Qt::AccessibleTextRole,cells.at(j));cell->setToolTip(cells.at(j).toHtmlEscaped());legacyHttpPushRows_->setItem(i,j,cell);}}fitLegacyHttpPushRows(legacyHttpPushRows_);
    legacyHttpPushPolicy_->setText(tr("直接策略（不是有效配置）\nprotocol.allow：%1（%2 项）\nprotocol.http.allow：%3（%4 项）\nTLS 校验：%5（%6 项）\n限定 TLS：%7；include：%8；重写：%9。").arg(qs(v.global_policy())).arg(v.global_policy_count()).arg(qs(v.protocol_policy())).arg(v.protocol_policy_count()).arg(qs(v.tls_verify())).arg(v.tls_verify_count()).arg(v.scoped_tls_count()).arg(v.includes()).arg(v.rewrites()?tr("存在"):tr("未观察到")));
    legacyHttpPushCatalog_->setText(v.catalog_observed()?(v.component_listed()?tr("本地命令目录列出 http-push；运行能力未知。"):tr("本地目录未列出 http-push；不代表服务端不可用。")):tr("本地组件目录未知。"));
    auto &audit=core_.taskAudit();int matches=0;
    if(audit.fetchScopeMatches(legacyHttpPushTree_))for(const auto &record:audit.records())if(record.request==legacyHttpPushRequest_&&record.generation==legacyHttpPushGeneration_&&record.action==gitdock::v1::Request::kTransportSecurity&&record.repository==audit.currentRepository()&&record.tree==audit.currentTree()){++matches;if(!record.id.isEmpty()&&record.state==TaskAudit::Completed&&record.finished>=record.started)legacyHttpPushAudit_=record;}
    if(matches!=1)legacyHttpPushAudit_.reset();legacyHttpPushStatus_->setText(v.policy_blocked()?tr("已观察直接阻止条件；未连接，不开放写入。"):tr("未观察直接阻止条件；有效策略及写入能力仍未知，不开放写入。"));updateLegacyHttpPushWorkbench();
}
