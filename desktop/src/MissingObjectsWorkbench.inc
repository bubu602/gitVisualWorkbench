// GD056-B: bounded local missing-object re-scan only. Never fetch, resume
// transfers, infer remote availability, or modify the source.
void MainWindow::buildMissingObjectsWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("缺失对象 · 本地扫描"),QStringLiteral("git rev-list --objects --missing=print"));missingObjectsPage_=f.page;f.page->setObjectName("missingObjectsWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,6,6,6);pane->setSpacing(4);}
    f.page->setStyleSheet(QStringLiteral("QWidget#missingObjectsWorkbench QLabel#section {font-size:15px;} QWidget#missingObjectsWorkbench QLabel#info {padding:3px 4px;} QWidget#missingObjectsWorkbench QPushButton {padding:4px 8px;}"));
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,2);f.split->setSizes({260,560});
    auto *selection=new QHBoxLayout;selection->addWidget(label(tr("固定提交"),"section"));missingObjectsOid_=new QLineEdit;missingObjectsOid_->setObjectName("missingObjectsOid");missingObjectsOid_->setAccessibleName(tr("完整提交对象 ID"));missingObjectsOid_->setMaxLength(128);missingObjectsOid_->setMinimumWidth(0);missingObjectsOid_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPixelSize(12);missingObjectsOid_->setFont(font);selection->addWidget(missingObjectsOid_,1);f.outer->insertLayout(f.outer->indexOf(f.split),selection);
    f.conditions->addWidget(label(tr("扫描范围"),"section"));auto *range=label(tr("从所选固定提交遍历本地对象，最多显示前 200 个缺失标识。不可用的子图可能无法继续遍历；不是完整远端缺失清单。"),"info");range->setObjectName("missingObjectsRange");f.conditions->addWidget(range);
    auto *policy=label(tr("直接仓库 promisor 配置只是本机记录；远端、传输、凭据及可用对象恢复状态未知。不会发送补全、重试或恢复传输请求。"),"info");policy->setObjectName("missingObjectsPolicy");f.conditions->addWidget(policy);f.conditions->addStretch();
    f.results->addWidget(label(tr("实际本地缺失对象估算"),"section"));missingObjectsCount_=label(tr("尚未扫描。"),"info");missingObjectsCount_->setObjectName("missingObjectsCount");f.results->addWidget(missingObjectsCount_);
    missingObjectsRows_=new QPlainTextEdit;missingObjectsRows_->setObjectName("missingObjectsRows");missingObjectsRows_->setAccessibleName(tr("本次观察的完整缺失对象 ID"));missingObjectsRows_->setReadOnly(true);missingObjectsRows_->setFont(font);missingObjectsRows_->setWordWrapMode(QTextOption::WrapAnywhere);missingObjectsRows_->setMinimumSize(0,80);f.results->addWidget(missingObjectsRows_,1);
    missingObjectsStatus_=label(tr("请明确执行本地扫描。"),"info");missingObjectsStatus_->setObjectName("missingObjectsStatus");f.results->addWidget(missingObjectsStatus_);
    missingObjectsFetch_=button(tr("下载 / 补全（不可用）"));missingObjectsFetch_->setObjectName("missingObjectsFetchBlocked");missingObjectsFetch_->setEnabled(false);f.resultActions->addWidget(missingObjectsFetch_);f.resultActions->addStretch();
    auto *command=commandPreviewLabel(tr("本地估算 · 不联网、不写入源"),"missingObjectsCommand");command->setWordWrap(false);auto *scroll=commandPreviewPane(command,"missingObjectsCommandScroll");f.actions->addWidget(scroll,1);scroll->ensurePolished();command->ensurePolished();scroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);scroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+scroll->horizontalScrollBar()->sizeHint().height()+2);
    missingObjectsClose_=button(tr("取消 / 返回"));missingObjectsClose_->setObjectName("missingObjectsClose");f.actions->addWidget(missingObjectsClose_);
    missingObjectsStop_=button(tr("停止观察"));missingObjectsStop_->setObjectName("missingObjectsStop");f.actions->addWidget(missingObjectsStop_);
    missingObjectsRun_=button(tr("本地扫描 / 重新扫描"),true);missingObjectsRun_->setObjectName("missingObjectsRun");f.actions->addWidget(missingObjectsRun_);pages_->addWidget(f.page);
    if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,missingObjectsNav_,pages_,f.page);
    connect(missingObjectsOid_,&QLineEdit::textChanged,this,[this]{invalidateMissingObjectsWorkbench();updateMissingObjectsWorkbench();});
    connect(missingObjectsRun_,&QPushButton::clicked,this,&MainWindow::submitMissingObjectsWorkbench);
    connect(missingObjectsStop_,&QPushButton::clicked,this,[this]{invalidateMissingObjectsWorkbench();updateMissingObjectsWorkbench();});
    connect(missingObjectsClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool visible=pages_->currentWidget()==missingObjectsPage_;if(missingObjectsVisible_&&!visible)invalidateMissingObjectsWorkbench();missingObjectsVisible_=visible;updateMissingObjectsWorkbench();});updateMissingObjectsWorkbench();
}
void MainWindow::openMissingObjectsWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==missingObjectsPage_)return;
    leavePreview();invalidateMissingObjectsWorkbench();missingObjectsTree_=repo_.tree_id();missingObjectsRepo_=repo_.repo_id();missingObjectsHead_=repo_.head_oid();
    missingObjectsOid_->setText(qs(missingObjectsHead_));pages_->setCurrentWidget(missingObjectsPage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(missingObjectsNav_,0,6);updateMissingObjectsWorkbench();
}
std::optional<gitdock::v1::CollaborationLocalQuery> MainWindow::missingObjectsQuery() const{
    if(!missingObjectsPage_||!hasRepo_||!handshaken_||!core_.ready()||pages_->currentWidget()!=missingObjectsPage_||missingObjectsTree_!=repo_.tree_id()||missingObjectsRepo_!=repo_.repo_id()||missingObjectsHead_!=repo_.head_oid())return {};
    const auto oid=utf8(missingObjectsOid_->text());if(!queryPageOid(oid,repo_.object_format()))return {};
    gitdock::v1::CollaborationLocalQuery q;q.set_tree_id(missingObjectsTree_);q.set_screen(56);q.set_revision(oid);q.set_batch_size(500);return q;
}
void MainWindow::invalidateMissingObjectsWorkbench(){
    if(!missingObjectsPage_)return;
    const bool own=missingObjectsPending_&&missingObjectsSubmitted_&&active_&&!pending_&&active_->kind==Kind::MissingObjectsWorkbench&&active_->request.request_id()==missingObjectsRequest_&&active_->request.generation()==missingObjectsGeneration_&&generation_==missingObjectsGeneration_&&active_->request.has_collaboration_local()&&active_->request.collaboration_local().SerializeAsString()==missingObjectsSubmitted_->SerializeAsString();
    ++missingObjectsEpoch_;missingObjectsPending_=false;missingObjectsSubmitted_.reset();missingObjectsResult_.reset();missingObjectsRequest_=missingObjectsGeneration_=missingObjectsSubmittedEpoch_=0;
    missingObjectsRows_->clear();missingObjectsCount_->setText(tr("数量未知；旧观察已失效。"));missingObjectsStatus_->setText(tr("请明确重新扫描；未发送补全请求。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::missingObjectsCurrent() const{
    const auto q=missingObjectsQuery();return q&&!active_&&!pending_&&!missingObjectsPending_&&missingObjectsSubmitted_&&missingObjectsResult_&&missingObjectsGeneration_==generation_&&missingObjectsSubmittedEpoch_==missingObjectsEpoch_&&q->SerializeAsString()==missingObjectsSubmitted_->SerializeAsString();
}
void MainWindow::updateMissingObjectsWorkbench(){
    if(!missingObjectsPage_)return;
    const bool visible=pages_->currentWidget()==missingObjectsPage_;const bool scope=visible&&hasRepo_&&handshaken_&&core_.ready()&&missingObjectsTree_==repo_.tree_id()&&missingObjectsRepo_==repo_.repo_id()&&missingObjectsHead_==repo_.head_oid();const auto q=missingObjectsQuery();
    if((missingObjectsPending_||missingObjectsResult_)&&(!q||!missingObjectsSubmitted_||missingObjectsGeneration_!=generation_||missingObjectsSubmittedEpoch_!=missingObjectsEpoch_||q->SerializeAsString()!=missingObjectsSubmitted_->SerializeAsString()))invalidateMissingObjectsWorkbench();
    missingObjectsNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());missingObjectsOid_->setEnabled(scope);missingObjectsRun_->setEnabled(q&&!active_&&!pending_);missingObjectsStop_->setEnabled(visible&&missingObjectsPending_&&active_&&!pending_&&active_->kind==Kind::MissingObjectsWorkbench);missingObjectsClose_->setEnabled(visible);missingObjectsFetch_->setEnabled(false);
    if(visible&&!scope)missingObjectsStatus_->setText(tr("仓库上下文变化；请重新打开。"));if(visible&&!active_&&!pending_)setStatus(missingObjectsStatus_->text());
}
void MainWindow::submitMissingObjectsWorkbench(){
    updateMissingObjectsWorkbench();const auto q=missingObjectsQuery();if(!q||!missingObjectsRun_->isEnabled())return;
    invalidateMissingObjectsWorkbench();missingObjectsPending_=true;missingObjectsSubmitted_=q;missingObjectsSubmittedEpoch_=missingObjectsEpoch_;missingObjectsGeneration_=generation_+1;missingObjectsRequest_=id_+1;missingObjectsStatus_->setText(tr("正在本地扫描；本次缺失数量尚未知。"));
    gitdock::v1::Request r;*r.mutable_collaboration_local()=*q;queue({Kind::MissingObjectsWorkbench,std::move(r)});
}
void MainWindow::completeMissingObjectsWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!missingObjectsPending_||!missingObjectsSubmitted_||job.request.request_id()!=missingObjectsRequest_||job.request.generation()!=missingObjectsGeneration_)return;
    const auto q=missingObjectsQuery();auto refuse=[this](const QString &s){invalidateMissingObjectsWorkbench();missingObjectsStatus_->setText(s);updateMissingObjectsWorkbench();};
    if(!current||!q||missingObjectsGeneration_!=generation_||missingObjectsSubmittedEpoch_!=missingObjectsEpoch_||!job.request.has_collaboration_local()||job.request.collaboration_local().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=missingObjectsSubmitted_->SerializeAsString()||!r.has_collaboration_local()){refuse(tr("本次扫描未取得当前可核验结果；数量未知。未发送补全请求。"));return;}
    const auto &v=r.collaboration_local();const bool incomplete=v.status()=="incomplete_scan";
    if(v.tree_id()!=q->tree_id()||v.screen()!=56||v.resolved_oid()!=q->revision()||(!incomplete&&v.status()!=(v.local_promisor_configured()?"local_missing_estimate":"not_confirmed_partial_clone"))||(incomplete?(v.total()!=0||v.rows_size()!=0||v.truncated()):(v.rows_size()!=int(std::min(v.total(),200u))||v.truncated()!=(v.total()>200)))){refuse(tr("本地扫描回应不一致；数量未知。"));return;}
    gitdock::v1::CollaborationLocalResult expected;expected.set_tree_id(q->tree_id());expected.set_screen(56);expected.set_status(v.status());expected.set_resolved_oid(q->revision());expected.set_total(v.total());expected.set_truncated(v.truncated());expected.set_local_promisor_configured(v.local_promisor_configured());
    QStringList ids;std::string previous;
    for(const auto &row:v.rows()){
        if(!queryPageOid(row.oid(),repo_.object_format())||row.state()!="missing_local"||(!previous.empty()&&row.oid()<=previous)){refuse(tr("本地缺失标识不一致；数量未知。"));return;}
        auto *exact=expected.add_rows();exact->set_oid(row.oid());exact->set_state("missing_local");previous=row.oid();ids<<qs(row.oid());
    }
    if(v.SerializeAsString()!=expected.SerializeAsString()){refuse(tr("本次回应包含非本地扫描字段；数量未知。"));return;}
    missingObjectsPending_=false;missingObjectsResult_=v;missingObjectsRows_->setPlainText(ids.join('\n'));
    const auto promisor=v.local_promisor_configured()?tr("直接配置记录 promisor"):tr("未确认直接 promisor 配置");
    missingObjectsCount_->setText(incomplete?tr("本次扫描不完整；缺失数量未知。%1。").arg(promisor):tr("本次观察缺失：%1 个（显示 %2 个）；%3。").arg(v.total()).arg(v.rows_size()).arg(promisor));
    missingObjectsStatus_->setText(tr("本次本地观察；未联网、未补全或修改源。下一次必须重新扫描。"));updateMissingObjectsWorkbench();
}
