// GD047: actual direct configuration inventory and memory-only native candidate.
// Never disclose endpoint values or add a save/network authority.
void MainWindow::buildRemoteConfigPage(){
    remoteConfigPage_=new QWidget(pages_);remoteConfigPage_->setObjectName("remoteConfigPage");remoteConfigPage_->setAccessibleName(tr("远程仓库 / 配置复核"));
    auto *outer=column(remoteConfigPage_,14);outer->setSpacing(8);outer->addWidget(label(tr("远程仓库 · GD-047"),"title"));
    auto *notice=label(tr("当前仓库直接配置 · 地址及凭据不显示；不展开 include，不推断重写目标。不联网、不保存。"),"info");notice->setWordWrap(true);outer->addWidget(notice);
    auto *split=new QSplitter(Qt::Horizontal);split->setChildrenCollapsible(false);outer->addWidget(split,1);
    auto *left=new QWidget;auto *l=column(left,8);l->addWidget(label(tr("已配置远程"),"section"));
    remoteConfigPageRows_=new QTableWidget(0,3);remoteConfigPageRows_->setObjectName("remoteConfigPageRows");remoteConfigPageRows_->setHorizontalHeaderLabels({tr("远程"),tr("抓取记录 / 类型"),tr("独立推送记录 / 类型")});remoteConfigPageRows_->setSelectionBehavior(QAbstractItemView::SelectRows);remoteConfigPageRows_->setSelectionMode(QAbstractItemView::SingleSelection);remoteConfigPageRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);remoteConfigPageRows_->verticalHeader()->hide();remoteConfigPageRows_->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);l->addWidget(remoteConfigPageRows_,1);split->addWidget(left);
    auto *right=new QWidget;auto *r=column(right,8);r->addWidget(label(tr("所选远程 · 本仓库作用域"),"section"));
    remoteConfigPageOperation_=new QComboBox;remoteConfigPageOperation_->setObjectName("remoteConfigPageOperation");
    using namespace gitdock::v1;
    remoteConfigPageOperation_->addItem(tr("拟议独立推送地址"),REMOTE_ENDPOINT_REPLACE_PUSH);remoteConfigPageOperation_->addItem(tr("拟议替换抓取地址"),REMOTE_ENDPOINT_REPLACE_FETCH);remoteConfigPageOperation_->addItem(tr("拟议移除独立推送地址"),REMOTE_ENDPOINT_REMOVE_PUSH_OVERRIDE);remoteConfigPageOperation_->addItem(tr("拟议移除所选远程"),REMOTE_ENDPOINT_REMOVE_REMOTE_CONFIG);r->addWidget(remoteConfigPageOperation_);
    remoteConfigPageCandidate_=new QLineEdit;remoteConfigPageCandidate_->setObjectName("remoteConfigPageCandidate");remoteConfigPageCandidate_->setEchoMode(QLineEdit::Password);remoteConfigPageCandidate_->setMaxLength(2048);remoteConfigPageCandidate_->setPlaceholderText(tr("拟议地址（请勿输入凭据）"));r->addWidget(remoteConfigPageCandidate_);
    remoteConfigPageConsent_=new QCheckBox(tr("仅复核独立内存候选"));remoteConfigPageConsent_->setObjectName("remoteConfigPageConsent");r->addWidget(remoteConfigPageConsent_);
    remoteConfigPageStatus_=label(tr("尚未读取"),"info");remoteConfigPageStatus_->setObjectName("remoteConfigPageStatus");remoteConfigPageStatus_->setTextFormat(Qt::PlainText);remoteConfigPageStatus_->setWordWrap(true);r->addWidget(remoteConfigPageStatus_);
    remoteConfigPageFacts_=new QTableWidget(0,2);remoteConfigPageFacts_->setObjectName("remoteConfigPageFacts");remoteConfigPageFacts_->setHorizontalHeaderLabels({tr("核验项"),tr("实际复核")});remoteConfigPageFacts_->setEditTriggers(QAbstractItemView::NoEditTriggers);remoteConfigPageFacts_->verticalHeader()->hide();remoteConfigPageFacts_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);remoteConfigPageFacts_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);r->addWidget(remoteConfigPageFacts_,1);split->addWidget(right);split->setSizes({650,520});
    auto *actions=new QHBoxLayout;outer->addLayout(actions);remoteConfigPageCancel_=button(tr("取消草稿 / 重读"));remoteConfigPageCancel_->setObjectName("remoteConfigPageCancel");actions->addWidget(remoteConfigPageCancel_);remoteConfigPageRefresh_=button(tr("刷新远程"));actions->addWidget(remoteConfigPageRefresh_);actions->addStretch();remoteConfigPagePreview_=button(tr("核验私有候选"),true);remoteConfigPagePreview_->setObjectName("remoteConfigPagePreview");actions->addWidget(remoteConfigPagePreview_);remoteConfigPageSave_=button(tr("保存（未开放）"));remoteConfigPageSave_->setObjectName("remoteConfigPageSave");remoteConfigPageSave_->setEnabled(false);actions->addWidget(remoteConfigPageSave_);
    pages_->addWidget(remoteConfigPage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,remoteConfigPageNav_,pages_,remoteConfigPage_);
    auto edit=[this]{if(remoteConfigPageUpdating_)return;remoteConfigPageResult_.reset();remoteConfigPageFacts_->setRowCount(0);{QSignalBlocker b(remoteConfigPageConsent_);remoteConfigPageConsent_->setChecked(false);}remoteConfigPageStatus_->setText(tr("选择或草稿已变化；请重新核验。"));updateRemoteConfigPage();};
    connect(remoteConfigPageRows_,&QTableWidget::itemSelectionChanged,this,[this,edit]{if(remoteConfigPageUpdating_)return;{QSignalBlocker b(remoteConfigPageCandidate_);remoteConfigPageCandidate_->clear();}edit();});
    connect(remoteConfigPageOperation_,qOverload<int>(&QComboBox::currentIndexChanged),this,[this,edit]{if(remoteConfigPageUpdating_)return;{QSignalBlocker b(remoteConfigPageCandidate_);remoteConfigPageCandidate_->clear();}edit();});
    connect(remoteConfigPageCandidate_,&QLineEdit::textChanged,this,edit);connect(remoteConfigPageConsent_,&QCheckBox::toggled,this,[this](bool){updateRemoteConfigPage();});
    connect(remoteConfigPagePreview_,&QPushButton::clicked,this,&MainWindow::submitRemoteConfigPage);connect(remoteConfigPageRefresh_,&QPushButton::clicked,this,&MainWindow::refreshRemoteConfigPage);connect(remoteConfigPageCancel_,&QPushButton::clicked,this,&MainWindow::refreshRemoteConfigPage);
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=remoteConfigPage_)clearRemoteConfigPage();updateRemoteConfigPage();});updateRemoteConfigPage();
}
void MainWindow::clearRemoteConfigPage(){
    if(!remoteConfigPage_)return;QScopedValueRollback<bool> guard(remoteConfigPageUpdating_,true);
    if(remoteConfigPagePending_&&active_&&active_->remoteConfigWorkbench&&active_->request.generation()==remoteConfigPageGeneration_&&generation_==remoteConfigPageGeneration_&&!pending_){++generation_;cancelActive();}
    remoteConfigPageFirstCommit_.reset();remoteConfigPagePending_=false;remoteConfigPageGeneration_=0;remoteConfigPageTree_.clear();remoteConfigPagePrefill_.clear();remoteConfigPageOverview_.reset();remoteConfigPageResult_.reset();remoteConfigPageRows_->setRowCount(0);remoteConfigPageFacts_->setRowCount(0);remoteConfigPageCandidate_->clear();remoteConfigPageConsent_->setChecked(false);remoteConfigPageStatus_->setText(tr("尚未读取"));
}
void MainWindow::openRemoteConfigPage(){
    if(!hasRepo_||active_||!core_.ready()||pages_->currentWidget()==remoteConfigPage_)return;leavePreview();pages_->setCurrentWidget(remoteConfigPage_);refreshRemoteConfigPage();
}
void MainWindow::openRemoteConfigPageForRemote(const QString &remote){
    if(!hasRepo_||active_||pending_||!core_.ready()||pages_->currentWidget()==remoteConfigPage_||!QRegularExpression(QStringLiteral("^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}\\z")).match(remote).hasMatch()||remote.contains("..")||remote.endsWith('.')||remote.endsWith(".lock"))return;
    leavePreview();pages_->setCurrentWidget(remoteConfigPage_);requestRemoteConfigPageOverview(remote);
}
void MainWindow::refreshRemoteConfigPage(){requestRemoteConfigPageOverview(QString{});}
void MainWindow::openFirstCommitRemoteConfigPage(const FirstCommitRemoteReview::Receipt &receipt){
    if(!hasRepo_||active_||pending_||!core_.ready()||pages_->currentWidget()!=historyPage_||!receipt.matchesBorn(repo_))return;
    pages_->setCurrentWidget(remoteConfigPage_);requestRemoteConfigPageOverview(QString{},receipt);
}
void MainWindow::requestRemoteConfigPageOverview(const QString &remote,const std::optional<FirstCommitRemoteReview::Receipt> &firstCommit){
    if(!hasRepo_||active_||pending_||pages_->currentWidget()!=remoteConfigPage_)return;clearRemoteConfigPage();remoteConfigPagePrefill_=remote;remoteConfigPageTree_=repo_.tree_id();remoteConfigPageGeneration_=generation_;
    gitdock::v1::Request req;auto *query=req.mutable_remote_config();query->set_tree_id(remoteConfigPageTree_);
    if(firstCommit){
        const auto config=firstCommit->configSeal();
        if(!config||!firstCommit->matchesBorn(repo_)){remoteConfigPageStatus_->setText(tr("首次提交对应直接配置或 HEAD 无法核验；远程状态未知。未连接或保存，请重新打开仓库。"));updateRemoteConfigPage();return;}
        remoteConfigPageFirstCommit_=FirstCommitRemoteReview::BoundConfig{*firstCommit,*config};firstCommit->bind(*query,*config);
    }
    remoteConfigPageGeneration_=generation_+1;remoteConfigPagePending_=true;remoteConfigPageStatus_->setText(tr("正在读取本仓库直接配置…"));
    Job job{Kind::RemoteConfig,std::move(req)};job.remoteConfigWorkbench=true;queue(std::move(job));
}
int MainWindow::remoteConfigPageRow()const{
    if(!remoteConfigPageOverview_)return -1;const auto rows=remoteConfigPageRows_->selectionModel()->selectedRows();const int row=remoteConfigPageRows_->currentRow();
    if(rows.size()!=1||rows[0].row()!=row||row<0||row>=remoteConfigPageOverview_->remotes_size())return -1;
    const auto n=qs(remoteConfigPageOverview_->remotes(row).display_name());if(!QRegularExpression("^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$").match(n).hasMatch()||n.contains("..")||n.endsWith('.')||n.endsWith(".lock"))return -1;
    int matches=0;for(const auto &v:remoteConfigPageOverview_->remotes())matches+=qs(v.display_name())==n;return matches==1&&remoteConfigPageRows_->item(row,0)&&remoteConfigPageRows_->item(row,0)->text()==n?row:-1;
}
bool MainWindow::remoteConfigPageCurrent()const{
    if(!remoteConfigPage_||pages_->currentWidget()!=remoteConfigPage_||!hasRepo_||!core_.ready()||active_||pending_||remoteConfigPagePending_||remoteConfigPageTree_!=repo_.tree_id()||remoteConfigPageGeneration_!=generation_||!remoteConfigPageResult_||remoteConfigPageRow()<0)return false;
    const auto &v=*remoteConfigPageResult_;return v.tree_id()==remoteConfigPageTree_&&v.remote_name()==remoteConfigPageOverview_->remotes(remoteConfigPageRow()).display_name()&&v.operation()==remoteConfigPageOperation_->currentData().toInt()&&v.native_direct_candidate_verified();
}
void MainWindow::updateRemoteConfigPage(){
    if(!remoteConfigPage_||remoteConfigPageUpdating_)return;QScopedValueRollback<bool> guard(remoteConfigPageUpdating_,true);remoteConfigPageNav_->setEnabled(hasRepo_&&!active_);
    const bool visible=pages_->currentWidget()==remoteConfigPage_,scoped=visible&&hasRepo_&&core_.ready()&&!remoteConfigPageTree_.empty()&&remoteConfigPageTree_==repo_.tree_id()&&remoteConfigPageGeneration_==generation_;
    if(visible&&!scoped){clearRemoteConfigPage();remoteConfigPageStatus_->setText(tr("仓库或查询范围已变化；请刷新。"));}
    const bool idle=visible&&hasRepo_&&core_.ready()&&!active_&&!pending_&&!remoteConfigPagePending_,selected=idle&&scoped&&remoteConfigPageRow()>=0;const auto op=remoteConfigPageOperation_->currentData().toInt();const bool input=op==1||op==2;
    remoteConfigPageRows_->setEnabled(idle&&scoped);remoteConfigPageOperation_->setEnabled(selected);remoteConfigPageCandidate_->setEnabled(selected&&input);remoteConfigPageConsent_->setEnabled(selected);
    remoteConfigPagePreview_->setEnabled(selected&&remoteConfigPageConsent_->isChecked()&&(!input||!remoteConfigPageCandidate_->text().trimmed().isEmpty()));remoteConfigPageRefresh_->setEnabled(idle);remoteConfigPageCancel_->setEnabled(idle);remoteConfigPageSave_->setEnabled(false);
    if(idle)setStatus(remoteConfigPageStatus_->text());
}
void MainWindow::submitRemoteConfigPage(){
    updateRemoteConfigPage();if(!remoteConfigPagePreview_->isEnabled())return;const int row=remoteConfigPageRow();if(row<0)return;
    gitdock::v1::Request req;auto *q=req.mutable_remote_endpoint_draft();q->set_tree_id(remoteConfigPageTree_);q->set_remote_name(remoteConfigPageOverview_->remotes(row).display_name());q->set_operation(static_cast<gitdock::v1::RemoteEndpointOperation>(remoteConfigPageOperation_->currentData().toInt()));q->set_verify_private_candidate(true);if(q->operation()==1||q->operation()==2)q->set_candidate(utf8(remoteConfigPageCandidate_->text()));
    {QScopedValueRollback<bool> guard(remoteConfigPageUpdating_,true);remoteConfigPageCandidate_->clear();remoteConfigPageConsent_->setChecked(false);}
    remoteConfigPageResult_.reset();remoteConfigPageFacts_->setRowCount(0);remoteConfigPageGeneration_=generation_+1;remoteConfigPagePending_=true;remoteConfigPageStatus_->setText(tr("正在核验选中远程的私有候选…"));Job job{Kind::RemoteEndpointDraft,std::move(req)};job.remoteConfigWorkbench=true;queue(std::move(job));
}
void MainWindow::completeRemoteConfigPage(const Job &job,const gitdock::v1::Response &reply,bool current){
    using namespace gitdock::v1;
    const bool scoped=current&&remoteConfigPagePending_&&hasRepo_&&core_.ready()&&pages_->currentWidget()==remoteConfigPage_&&remoteConfigPageTree_==repo_.tree_id()&&job.request.generation()==remoteConfigPageGeneration_&&generation_==remoteConfigPageGeneration_;
    if(!scoped){if(pages_->currentWidget()==remoteConfigPage_){clearRemoteConfigPage();updateRemoteConfigPage();}else if(!active_&&!pending_)setStatus(tr("旧远程复核已结束；未保留草稿。"));return;}
    QScopedValueRollback<bool> guard(remoteConfigPageUpdating_,true);remoteConfigPagePending_=false;
    auto fail=[&]{remoteConfigPagePrefill_.clear();remoteConfigPageResult_.reset();remoteConfigPageOverview_.reset();remoteConfigPageRows_->setRowCount(0);remoteConfigPageFacts_->setRowCount(0);remoteConfigPageStatus_->setText(tr("配置已变化或核验未完成；未保存。请刷新。"));};
    const auto firstCommit=std::move(remoteConfigPageFirstCommit_);remoteConfigPageFirstCommit_.reset();
    auto firstCurrent=[&]{if(!firstCommit)return !job.request.has_remote_config()||!job.request.remote_config().has_first_commit();
        const auto config=firstCommit->receipt.configSeal();if(!config||!(*config==firstCommit->config)||!firstCommit->receipt.matchesBorn(repo_)||!job.request.has_remote_config()||!reply.has_remote_config())return false;
        RemoteConfigQuery expected;expected.set_tree_id(remoteConfigPageTree_);firstCommit->receipt.bind(expected,firstCommit->config);
        return job.request.remote_config().SerializeAsString()==expected.SerializeAsString()&&reply.remote_config().bound_first_commit_oid()==firstCommit->receipt.verifiedCommit;};
    if(!firstCurrent()){fail();remoteConfigPageStatus_->setText(tr("首次提交对应直接配置、仓库或 HEAD 已变化，或未取得绑定核验；远程状态未知。未连接或保存，请重新打开仓库。"));}
    else if(reply.has_failure()){fail();}
    else if(job.kind==Kind::RemoteConfig&&reply.has_remote_config()&&reply.remote_config().tree_id()==remoteConfigPageTree_&&job.request.remote_config().tree_id()==remoteConfigPageTree_){
        const auto &v=reply.remote_config();bool valid=v.remotes_size()<=100&&v.include_count()<=1024&&(firstCommit||v.bound_first_commit_oid().empty());const QStringList kinds{"http","https","ssh","git","file","local","empty","other/unknown"};
        for(const auto &row:v.remotes()){valid&=row.display_name().size()<=120&&quint64(row.fetch_url_count())+row.push_url_count()+row.fetch_refspec_count()+row.push_refspec_count()<=1024&&row.fetch_transports_size()<=row.fetch_url_count()&&row.push_transports_size()<=row.push_url_count();for(const auto &k:row.fetch_transports())valid&=kinds.contains(qs(k));for(const auto &k:row.push_transports())valid&=kinds.contains(qs(k));}
        if(!valid)fail();else{remoteConfigPageOverview_=v;remoteConfigPageRows_->setRowCount(v.remotes_size());int i=0;for(const auto &row:v.remotes()){QStringList fetch,push;for(const auto &k:row.fetch_transports())fetch<<qs(k);for(const auto &k:row.push_transports())push<<qs(k);const QStringList cells{qs(row.display_name()),QString::number(row.fetch_url_count())+" / "+fetch.join(", "),QString::number(row.push_url_count())+" / "+push.join(", ")};for(int c=0;c<3;++c){auto *item=new QTableWidgetItem(cells[c]);item->setToolTip(cells[c]);remoteConfigPageRows_->setItem(i,c,item);}++i;}remoteConfigPageRows_->clearSelection();remoteConfigPageStatus_->setText((firstCommit?tr("首次提交已核验；"):QString{})+(firstCommit&&v.remotes_size()==0?
            tr("本次直接配置观察未发现远程（非实时监视）。include %1 条 · URL 重写 %2。其他配置层及有效远程未知；不会假定默认名称或地址，未连接、未保存。").arg(v.include_count()).arg(v.rewrite_rules_present()?tr("存在"):tr("未发现")):
            tr("直接配置 %1 个远程 · include %2 条 · URL 重写 %3。请选择唯一远程。").arg(v.remotes_size()).arg(v.include_count()).arg(v.rewrite_rules_present()?tr("存在"):tr("未发现"))));const auto chosen=remoteConfigPagePrefill_;remoteConfigPagePrefill_.clear();if(!chosen.isEmpty()){int match=-1,count=0;for(int j=0;j<v.remotes_size();++j)if(qs(v.remotes(j).display_name())==chosen){match=j;++count;}if(count==1&&match>=0){remoteConfigPageRows_->setCurrentCell(match,0);remoteConfigPageRows_->selectRow(match);}if(count==1&&remoteConfigPageRow()==match&&match>=0)remoteConfigPageStatus_->setText(tr("已定位所选远程的直接配置；未连接、未生成候选。"));else{remoteConfigPageRows_->clearSelection();remoteConfigPageStatus_->setText(tr("未能唯一确认原远程；请明确重新选择。未连接。"));}}}
    }else if(job.kind==Kind::RemoteEndpointDraft&&reply.has_remote_endpoint_draft()&&remoteConfigPageRow()>=0){
        const auto &q=job.request.remote_endpoint_draft();const auto &v=reply.remote_endpoint_draft();const auto &row=remoteConfigPageOverview_->remotes(remoteConfigPageRow());const auto op=q.operation();const bool replacing=op==1||op==2;const QStringList transports{"http","https","ssh","git","file","local"};
        const bool valid=q.verify_private_candidate()&&q.tree_id()==remoteConfigPageTree_&&v.tree_id()==q.tree_id()&&v.remote_name()==q.remote_name()&&q.remote_name()==row.display_name()&&v.operation()==op&&op==remoteConfigPageOperation_->currentData().toInt()&&op>=1&&op<=4&&v.native_direct_candidate_verified()&&v.direct_remote_keys()>0&&v.direct_remote_keys()<=1024&&quint64(v.direct_fetch_count())+v.direct_push_count()+v.direct_fetch_rules()+v.direct_push_rules()<=v.direct_remote_keys()&&v.direct_fetch_count()==row.fetch_url_count()&&v.direct_push_count()==row.push_url_count()&&v.direct_fetch_rules()==row.fetch_refspec_count()&&v.direct_push_rules()==row.push_refspec_count()&&v.include_count()==remoteConfigPageOverview_->include_count()&&v.rewrite_rules_present()==remoteConfigPageOverview_->rewrite_rules_present()&&v.planned_fetch_count()==(op==1?1u:op==4?0u:v.direct_fetch_count())&&v.planned_push_count()==(op==2?1u:op==3||op==4?0u:v.direct_push_count())&&(replacing?transports.contains(qs(v.candidate_transport())):v.candidate_transport().empty())&&v.configured_branch_dependencies()<=1024&&v.direct_fetch_dependency_refs_size()<=1024&&v.direct_push_dependency_refs_size()<=1024;
        if(!valid)fail();else{remoteConfigPageResult_=v;auto add=[&](const QString &a,const QString &b){int n=remoteConfigPageFacts_->rowCount();remoteConfigPageFacts_->insertRow(n);for(int i=0;i<2;++i){auto *item=new QTableWidgetItem(i?b:a);item->setToolTip(item->text());remoteConfigPageFacts_->setItem(n,i,item);}};
            add(tr("选中远程"),qs(v.remote_name()));add(tr("抓取记录"),tr("%1 → %2").arg(v.direct_fetch_count()).arg(v.planned_fetch_count()));add(tr("独立推送记录"),tr("%1 → %2").arg(v.direct_push_count()).arg(v.planned_push_count()));add(tr("候选类型"),replacing?qs(v.candidate_transport()):tr("移除草稿"));add(tr("直接关联分支数"),QString::number(v.configured_branch_dependencies()));
            if(op==4){for(const auto &ref:v.direct_fetch_dependency_refs())add(tr("branch.remote"),qs(ref));for(const auto &ref:v.direct_push_dependency_refs())add(tr("branch.pushRemote"),qs(ref));add(tr("remote.pushDefault"),v.direct_push_default_dependency()?tr("存在"):tr("未发现"));add(tr("依赖范围"),v.dependencies_incomplete()||v.private_candidate_dependencies_incomplete()?tr("存在未确认项"):tr("仅直接配置，不代表有效跟踪"));}remoteConfigPageFacts_->resizeRowsToContents();remoteConfigPageStatus_->setText(tr("实际 Git 私有候选已回读，原配置标识及字节未变。未保存；不会删除服务器或本地引用。"));}
    }else fail();
    remoteConfigPageUpdating_=false;updateRemoteConfigPage();
}
