// GD056-B: bounded local missing-object re-scan only. Never fetch, resume
// transfers, infer remote availability, or modify the source.
namespace {
bool sameMissingObjectsScope(const gitdock::v1::CollaborationLocalQuery &base,const gitdock::v1::CollaborationLocalQuery &submitted){
    // The full submitted packet remains immutable for response binding.
    // Only the scope comparison excludes the explicit prior-list probe.
    auto scope=submitted;scope.clear_previous_missing_oids();
    return base.SerializeAsString()==scope.SerializeAsString();
}
}
void MainWindow::buildMissingObjectsWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("缺失对象 · 本地扫描"),QStringLiteral("git rev-list --objects --missing=print"));missingObjectsPage_=f.page;f.page->setObjectName("missingObjectsWorkbench");
    f.outer->setContentsMargins(8,6,8,6);f.outer->setSpacing(3);for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,4,6,4);pane->setSpacing(3);}f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    // The fixed capability fits as a complete badge, not a wrapped second
    // heading row. Keep the full text and its existing presentation role.
    for(auto *badge:f.page->findChildren<QLabel*>())if(badge->property("queryCapability").toBool()){
        badge->setWordWrap(false);badge->setSizePolicy(QSizePolicy::Minimum,QSizePolicy::Fixed);
    }
    f.page->setStyleSheet(QStringLiteral("QWidget#missingObjectsWorkbench QLabel#section {font-size:15px;} QWidget#missingObjectsWorkbench QLabel#info {padding:3px 4px;} QWidget#missingObjectsWorkbench QPushButton {padding:4px 8px;}"));
    // The results already contain their own scrolling list. Allocate the
    // actual editor pane directly so a nested scroll viewport cannot retain
    // a taller child after the top-level window is resized.
    if(auto *wrapper=qobject_cast<QScrollArea*>(f.split->widget(1))){
        if(auto *pane=wrapper->takeWidget()){
            pane->setMinimumWidth(180);pane->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);
            if(auto *retired=f.split->replaceWidget(1,pane))retired->deleteLater();
        }
    }
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,2);f.split->setSizes({260,560});
    auto *selection=new QHBoxLayout;selection->addWidget(label(tr("固定提交"),"section"));missingObjectsOid_=new QLineEdit;missingObjectsOid_->setObjectName("missingObjectsOid");missingObjectsOid_->setAccessibleName(tr("完整提交对象 ID"));missingObjectsOid_->setMaxLength(128);missingObjectsOid_->setMinimumWidth(0);missingObjectsOid_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPixelSize(12);missingObjectsOid_->setFont(font);selection->addWidget(missingObjectsOid_,1);f.outer->insertLayout(f.outer->indexOf(f.split),selection);
    f.conditions->addWidget(label(tr("扫描范围"),"section"));auto *range=label(tr("从所选固定提交遍历本地对象，最多显示前 200 个缺失标识。不可用的子图可能无法继续遍历；不是完整远端缺失清单。"),"info");range->setObjectName("missingObjectsRange");f.conditions->addWidget(range);
    auto *policy=label(tr("直接仓库 promisor 配置只是本机记录；远端、传输、凭据及可用对象恢复状态未知。不会发送补全、重试或恢复传输请求。"),"info");policy->setObjectName("missingObjectsPolicy");f.conditions->addWidget(policy);f.conditions->addStretch();
    f.results->addWidget(label(tr("实际本地缺失对象估算"),"section"));missingObjectsCount_=label(tr("尚未扫描。"),"info");missingObjectsCount_->setObjectName("missingObjectsCount");f.results->addWidget(missingObjectsCount_);
    missingObjectsRows_=new QPlainTextEdit;missingObjectsRows_->setObjectName("missingObjectsRows");missingObjectsRows_->setAccessibleName(tr("本次观察的完整缺失对象 ID"));missingObjectsRows_->setReadOnly(true);missingObjectsRows_->setFont(font);missingObjectsRows_->setWordWrapMode(QTextOption::WrapAnywhere);missingObjectsRows_->setSizeAdjustPolicy(QAbstractScrollArea::AdjustIgnored);missingObjectsRows_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);missingObjectsRows_->setMinimumSize(0,80);f.results->addWidget(missingObjectsRows_,1);
    // The full safety and previous-observation summary concerns the entire
    // scan, not only the missing-ID list. Give the original wrapping label
    // the full document width outside the splitter's scrollable content.
    // Keep the exact text, tooltip, accessibility and status-bar binding.
    missingObjectsStatus_=label(tr("请明确执行本地扫描。"),"info");missingObjectsStatus_->setObjectName("missingObjectsStatus");
    auto statusPolicy=missingObjectsStatus_->sizePolicy();statusPolicy.setHorizontalPolicy(QSizePolicy::Expanding);statusPolicy.setVerticalPolicy(QSizePolicy::Minimum);missingObjectsStatus_->setSizePolicy(statusPolicy);
    f.outer->insertWidget(f.outer->indexOf(f.split)+1,missingObjectsStatus_);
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
    missingObjectsRows_->clear();missingObjectsCount_->setText(tr("数量未知；旧观察已失效。"));missingObjectsStatus_->setToolTip(QString());missingObjectsStatus_->setAccessibleDescription(QString());missingObjectsStatus_->setText(tr("请明确重新扫描；未发送补全请求。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::missingObjectsCurrent() const{
    const auto q=missingObjectsQuery();return q&&!active_&&!pending_&&!missingObjectsPending_&&missingObjectsSubmitted_&&missingObjectsResult_&&missingObjectsGeneration_==generation_&&missingObjectsSubmittedEpoch_==missingObjectsEpoch_&&sameMissingObjectsScope(*q,*missingObjectsSubmitted_);
}
void MainWindow::updateMissingObjectsWorkbench(){
    if(!missingObjectsPage_)return;
    const bool visible=pages_->currentWidget()==missingObjectsPage_;const bool scope=visible&&hasRepo_&&handshaken_&&core_.ready()&&missingObjectsTree_==repo_.tree_id()&&missingObjectsRepo_==repo_.repo_id()&&missingObjectsHead_==repo_.head_oid();const auto q=missingObjectsQuery();
    if((missingObjectsPending_||missingObjectsResult_)&&(!q||!missingObjectsSubmitted_||missingObjectsGeneration_!=generation_||missingObjectsSubmittedEpoch_!=missingObjectsEpoch_||!sameMissingObjectsScope(*q,*missingObjectsSubmitted_)))invalidateMissingObjectsWorkbench();
    missingObjectsNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());missingObjectsOid_->setEnabled(scope);missingObjectsRun_->setEnabled(q&&!active_&&!pending_);missingObjectsStop_->setEnabled(visible&&missingObjectsPending_&&active_&&!pending_&&active_->kind==Kind::MissingObjectsWorkbench);missingObjectsClose_->setEnabled(visible);missingObjectsFetch_->setEnabled(false);
    if(visible&&!scope)missingObjectsStatus_->setText(tr("仓库上下文变化；请重新打开。"));if(visible&&!active_&&!pending_)setStatus(missingObjectsStatus_->text());
}
void MainWindow::submitMissingObjectsWorkbench(){
    updateMissingObjectsWorkbench();auto q=missingObjectsQuery();if(!q||!missingObjectsRun_->isEnabled())return;
    // Copy only the shown, already validated missing rows of a current
    // clean local promisor observation in this exact fixed scope. No user
    // supplied probe, inferred IDs, or automatic follow-up.
    if(missingObjectsCurrent()&&missingObjectsResult_->status()=="local_missing_estimate"&&missingObjectsResult_->local_promisor_configured()){
        for(const auto &row:missingObjectsResult_->rows())q->add_previous_missing_oids(row.oid());
    }
    invalidateMissingObjectsWorkbench();missingObjectsPending_=true;missingObjectsSubmitted_=q;missingObjectsSubmittedEpoch_=missingObjectsEpoch_;missingObjectsGeneration_=generation_+1;missingObjectsRequest_=id_+1;missingObjectsStatus_->setText(tr("正在本地扫描；本次缺失数量尚未知。"));
    gitdock::v1::Request r;*r.mutable_collaboration_local()=*q;queue({Kind::MissingObjectsWorkbench,std::move(r)});
}
void MainWindow::completeMissingObjectsWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!missingObjectsPending_||!missingObjectsSubmitted_||job.request.request_id()!=missingObjectsRequest_||job.request.generation()!=missingObjectsGeneration_)return;
    const auto q=missingObjectsQuery();auto refuse=[this](const QString &s){invalidateMissingObjectsWorkbench();missingObjectsStatus_->setText(s);updateMissingObjectsWorkbench();};
    if(!current||!q||missingObjectsGeneration_!=generation_||missingObjectsSubmittedEpoch_!=missingObjectsEpoch_||r.request_id()!=missingObjectsRequest_||r.generation()!=missingObjectsGeneration_||!job.request.has_collaboration_local()||job.request.collaboration_local().SerializeAsString()!=missingObjectsSubmitted_->SerializeAsString()||!sameMissingObjectsScope(*q,*missingObjectsSubmitted_)||!r.has_collaboration_local()){refuse(tr("本次扫描未取得当前可核验结果；数量未知。未发送补全请求。"));return;}
    const auto &v=r.collaboration_local();const bool incomplete=v.status()=="incomplete_scan";const auto &submitted=*missingObjectsSubmitted_;
    if(v.tree_id()!=q->tree_id()||v.screen()!=56||v.resolved_oid()!=q->revision()||(!incomplete&&v.status()!=(v.local_promisor_configured()?"local_missing_estimate":"not_confirmed_partial_clone"))||(incomplete?(v.total()!=0||v.rows_size()!=0||v.truncated()):(v.rows_size()!=int(std::min(v.total(),200u))||v.truncated()!=(v.total()>200)))){refuse(tr("本地扫描回应不一致；数量未知。"));return;}
    gitdock::v1::CollaborationLocalResult expected;expected.set_tree_id(q->tree_id());expected.set_screen(56);expected.set_status(v.status());expected.set_resolved_oid(q->revision());expected.set_total(v.total());expected.set_truncated(v.truncated());expected.set_local_promisor_configured(v.local_promisor_configured());
    QStringList ids;std::string previous;
    for(const auto &row:v.rows()){
        if(!queryPageOid(row.oid(),repo_.object_format())||row.state()!="missing_local"||(!previous.empty()&&row.oid()<=previous)){refuse(tr("本地缺失标识不一致；数量未知。"));return;}
        auto *exact=expected.add_rows();exact->set_oid(row.oid());exact->set_state("missing_local");previous=row.oid();ids<<qs(row.oid());
    }
    if(v.previous_missing_observations_size()!=(incomplete?0:submitted.previous_missing_oids_size())||(submitted.previous_missing_oids_size()&&!v.local_promisor_configured())){refuse(tr("本次上次缺失标识观察不一致；数量未知。"));return;}
    QStringList priorDetails;quint32 stillMissing=0,headerPresent=0,notObserved=0;
    for(int i=0;i<v.previous_missing_observations_size();++i){
        const auto &observation=v.previous_missing_observations(i);const auto &id=submitted.previous_missing_oids(i);
        if(observation.oid()!=id||!queryPageOid(id,repo_.object_format())||(i&&id<=submitted.previous_missing_oids(i-1))){refuse(tr("上次缺失标识绑定不一致；数量未知。"));return;}
        const bool visiblyMissing=ids.contains(qs(id));QString state;
        switch(observation.state()){
        case gitdock::v1::MISSING_LOCAL:
            if(!visiblyMissing&&(!v.truncated()||(!previous.empty()&&id<=previous))){refuse(tr("本地缺失观察与列表冲突；数量未知。"));return;}
            ++stillMissing;state=tr("仍缺失");break;
        case gitdock::v1::LOCAL_HEADER_PRESENT:
            if(visiblyMissing){refuse(tr("本地头部观察与列表冲突；数量未知。"));return;}
            ++headerPresent;state=tr("本地头部可见");break;
        case gitdock::v1::NOT_OBSERVED:
            if(visiblyMissing){refuse(tr("本次范围观察与列表冲突；数量未知。"));return;}
            ++notObserved;state=tr("本次未观察");break;
        default:refuse(tr("未知本地观察状态；数量未知。"));return;
        }
        auto *exact=expected.add_previous_missing_observations();exact->set_oid(id);exact->set_state(observation.state());
        priorDetails<<qs(id)+QStringLiteral("  ")+state;
    }
    if(stillMissing>v.total()||v.SerializeAsString()!=expected.SerializeAsString()){refuse(tr("本次回应包含不一致或非本地扫描字段；数量未知。"));return;}
    missingObjectsPending_=false;missingObjectsResult_=v;missingObjectsRows_->setPlainText(ids.join('\n'));
    const auto promisor=v.local_promisor_configured()?tr("直接配置记录 promisor"):tr("未确认直接 promisor 配置");
    missingObjectsCount_->setText(incomplete?tr("本次扫描不完整；缺失数量未知。%1。").arg(promisor):tr("本次观察缺失：%1 个（显示 %2 个）；%3。").arg(v.total()).arg(v.rows_size()).arg(promisor));
    auto status=tr("本次本地观察；未联网、未补全或修改源。下一次必须重新扫描。");
    if(!priorDetails.isEmpty()){
        const auto summary=tr("上次显示缺失：仍缺失 %1 / 本地头部可见 %2 / 未观察 %3。仅头部，不证明完整对象或下载。").arg(stillMissing).arg(headerPresent).arg(notObserved);
        const auto detail=summary+QStringLiteral("\n")+priorDetails.join('\n');
        // Keep the existing missing-only list. Complete ordered OID/state
        // detail stays read-only in the status tooltip and accessibility text.
        status+=QStringLiteral("\n")+summary;
        missingObjectsStatus_->setToolTip(QStringLiteral("<qt>")+detail.toHtmlEscaped().replace(QLatin1Char('\n'),QStringLiteral("<br>"))+QStringLiteral("</qt>"));
        missingObjectsStatus_->setAccessibleDescription(detail);
    }
    missingObjectsStatus_->setText(status);updateMissingObjectsWorkbench();
}
