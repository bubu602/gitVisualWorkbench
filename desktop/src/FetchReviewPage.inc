// GD048: bounded actual local tracking inventory, never a server observation or fetch permission.
void MainWindow::buildFetchReviewPage(){
    fetchReviewPage_=new QWidget(pages_);fetchReviewPage_->setObjectName("fetchReviewPage");fetchReviewPage_->setAccessibleName(tr("抓取更新 / 本地复核"));
    auto *outer=column(fetchReviewPage_,14);outer->setSpacing(8);outer->addWidget(label(tr("抓取更新 · GD-048"),"title"));
    auto *notice=label(tr("仅选中远端的直接配置和本地跟踪引用；服务器尖端、将下载对象、失效引用与实际更新均未知。此页不连接服务器、不写入、不清理。"),"info");notice->setWordWrap(true);outer->addWidget(notice);
    auto *split=new QSplitter(Qt::Horizontal);split->setChildrenCollapsible(false);outer->addWidget(split,1);
    auto *left=new QWidget;auto *l=column(left,10);l->addWidget(label(tr("抓取参数复核"),"section"));l->addWidget(label(tr("远程仓库（必选）")));
    fetchReviewPageRemote_=new QComboBox;fetchReviewPageRemote_->setObjectName("fetchReviewPageRemote");l->addWidget(fetchReviewPageRemote_);
    fetchReviewPageMapping_=label(tr("尚未核对映射"),"info");fetchReviewPageMapping_->setObjectName("fetchReviewPageMapping");fetchReviewPageMapping_->setTextFormat(Qt::PlainText);fetchReviewPageMapping_->setWordWrap(true);l->addWidget(fetchReviewPageMapping_);
    fetchReviewPagePrune_=new QCheckBox(tr("清理失效跟踪引用（未开放）"));fetchReviewPagePrune_->setEnabled(false);l->addWidget(fetchReviewPagePrune_);
    fetchReviewPageTags_=new QCheckBox(tr("抓取全部标签（未开放）"));fetchReviewPageTags_->setEnabled(false);l->addWidget(fetchReviewPageTags_);l->addStretch();
    split->addWidget(left);auto *right=new QWidget;auto *r=column(right,10);r->addWidget(label(tr("本地跟踪快照 · 实际引用"),"section"));
    fetchReviewPageStatus_=label(tr("尚未读取"),"info");fetchReviewPageStatus_->setObjectName("fetchReviewPageStatus");fetchReviewPageStatus_->setTextFormat(Qt::PlainText);fetchReviewPageStatus_->setWordWrap(true);r->addWidget(fetchReviewPageStatus_);
    fetchReviewPageTips_=new QTableWidget(0,4);fetchReviewPageTips_->setObjectName("fetchReviewPageTips");fetchReviewPageTips_->setHorizontalHeaderLabels({tr("本地跟踪引用"),tr("实际对象 ID"),tr("类型"),tr("抓取变化")});fetchReviewPageTips_->setEditTriggers(QAbstractItemView::NoEditTriggers);fetchReviewPageTips_->setSelectionMode(QAbstractItemView::NoSelection);fetchReviewPageTips_->verticalHeader()->hide();fetchReviewPageTips_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Interactive);fetchReviewPageTips_->setColumnWidth(0,160);fetchReviewPageTips_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);fetchReviewPageTips_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::ResizeToContents);fetchReviewPageTips_->horizontalHeader()->setSectionResizeMode(3,QHeaderView::ResizeToContents);fetchReviewPageTips_->setWordWrap(true);r->addWidget(fetchReviewPageTips_,1);
    fetchReviewPageGraph_=label(tr("差异计数未知"),"info");fetchReviewPageGraph_->setObjectName("fetchReviewPageGraph");fetchReviewPageGraph_->setTextFormat(Qt::PlainText);fetchReviewPageGraph_->setWordWrap(true);r->addWidget(fetchReviewPageGraph_);split->addWidget(right);split->setSizes({370,690});connect(split,&QSplitter::splitterMoved,this,[this]{fetchReviewPageTips_->resizeRowsToContents();});
    auto *actions=new QHBoxLayout;outer->addLayout(actions);fetchReviewPageClose_=button(tr("取消 / 返回历史"));actions->addWidget(fetchReviewPageClose_);fetchReviewPageRefresh_=button(tr("刷新远端列表"));actions->addWidget(fetchReviewPageRefresh_);actions->addStretch();fetchReviewPageRead_=button(tr("核对本地快照"),true);fetchReviewPageRead_->setObjectName("fetchReviewPageRead");actions->addWidget(fetchReviewPageRead_);fetchReviewPageExecute_=button(tr("抓取并清理（未开放）"));fetchReviewPageExecute_->setObjectName("fetchReviewPageExecute");fetchReviewPageExecute_->setEnabled(false);actions->addWidget(fetchReviewPageExecute_);
    pages_->addWidget(fetchReviewPage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,fetchReviewPageNav_,pages_,fetchReviewPage_);
    connect(fetchReviewPageRemote_,qOverload<int>(&QComboBox::currentIndexChanged),this,[this]{if(fetchReviewPageUpdating_)return;fetchReviewPageResult_.reset();fetchReviewPageTips_->setRowCount(0);fetchReviewPageMapping_->setText(tr("尚未核对映射"));fetchReviewPageGraph_->setText(tr("差异计数未知"));fetchReviewPageStatus_->setText(tr("所选远端变化；请重新核对本地快照。"));updateFetchReviewPage();});
    connect(fetchReviewPageRefresh_,&QPushButton::clicked,this,&MainWindow::refreshFetchReviewPage);connect(fetchReviewPageRead_,&QPushButton::clicked,this,&MainWindow::submitFetchReviewPage);connect(fetchReviewPageClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=fetchReviewPage_)clearFetchReviewPage();updateFetchReviewPage();});updateFetchReviewPage();
}
void MainWindow::clearFetchReviewPage(){
    if(!fetchReviewPage_)return;QScopedValueRollback<bool> guard(fetchReviewPageUpdating_,true);
    if(fetchReviewPagePending_&&active_&&active_->fetchReviewWorkbench&&active_->request.generation()==fetchReviewPageGeneration_&&generation_==fetchReviewPageGeneration_&&!pending_){++generation_;cancelActive();}
    fetchReviewPagePending_=false;fetchReviewPageGeneration_=0;fetchReviewPageTree_.clear();fetchReviewPagePrefill_.clear();fetchReviewPageOverview_.reset();fetchReviewPageResult_.reset();fetchReviewPageRemote_->clear();fetchReviewPageTips_->setRowCount(0);fetchReviewPageMapping_->setText(tr("尚未核对映射"));fetchReviewPageGraph_->setText(tr("差异计数未知"));fetchReviewPageStatus_->setText(tr("尚未读取"));
}
void MainWindow::openFetchReviewPage(){
    if(!hasRepo_||active_||!core_.ready()||pages_->currentWidget()==fetchReviewPage_)return;leavePreview();pages_->setCurrentWidget(fetchReviewPage_);refreshFetchReviewPage();
}
void MainWindow::openFetchReviewPageForRemote(const QString &remote){
    if(!hasRepo_||active_||pending_||!core_.ready()||pages_->currentWidget()==fetchReviewPage_||!QRegularExpression(QStringLiteral("^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}\\z")).match(remote).hasMatch()||remote.contains("..")||remote.endsWith('.')||remote.endsWith(".lock"))return;
    leavePreview();pages_->setCurrentWidget(fetchReviewPage_);requestFetchReviewPageOverview(remote);
}
void MainWindow::refreshFetchReviewPage(){requestFetchReviewPageOverview(QString{});}
void MainWindow::requestFetchReviewPageOverview(const QString &remote){
    if(!hasRepo_||active_||pending_||pages_->currentWidget()!=fetchReviewPage_)return;clearFetchReviewPage();fetchReviewPagePrefill_=remote;fetchReviewPageTree_=repo_.tree_id();fetchReviewPageGeneration_=generation_+1;fetchReviewPagePending_=true;fetchReviewPageStatus_->setText(tr("正在读取直接远端配置…"));
    gitdock::v1::Request req;req.mutable_remote_config()->set_tree_id(fetchReviewPageTree_);Job job{Kind::RemoteConfig,std::move(req)};job.fetchReviewWorkbench=true;queue(std::move(job));
}
bool MainWindow::fetchReviewPageCurrent()const{
    return fetchReviewPage_&&pages_->currentWidget()==fetchReviewPage_&&hasRepo_&&core_.ready()&&!active_&&!pending_&&!fetchReviewPagePending_&&fetchReviewPageOverview_&&fetchReviewPageResult_&&fetchReviewPageTree_==repo_.tree_id()&&fetchReviewPageGeneration_==generation_&&fetchReviewPageResult_->tree_id()==fetchReviewPageTree_&&fetchReviewPageResult_->remote_name()==utf8(fetchReviewPageRemote_->currentData().toString());
}
void MainWindow::updateFetchReviewPage(){
    if(!fetchReviewPage_||fetchReviewPageUpdating_)return;QScopedValueRollback<bool> guard(fetchReviewPageUpdating_,true);fetchReviewPageNav_->setEnabled(hasRepo_&&!active_);
    const bool visible=pages_->currentWidget()==fetchReviewPage_,scoped=visible&&hasRepo_&&core_.ready()&&!fetchReviewPageTree_.empty()&&fetchReviewPageTree_==repo_.tree_id()&&fetchReviewPageGeneration_==generation_;
    if(visible&&!scoped){clearFetchReviewPage();fetchReviewPageStatus_->setText(tr("仓库或查询范围已变化；请刷新。"));}
    const bool idle=visible&&hasRepo_&&core_.ready()&&!active_&&!pending_&&!fetchReviewPagePending_,selected=idle&&scoped&&fetchReviewPageOverview_&&!fetchReviewPageRemote_->currentData().toString().isEmpty();
    fetchReviewPageRemote_->setEnabled(idle&&scoped&&bool(fetchReviewPageOverview_));fetchReviewPageRead_->setEnabled(selected);fetchReviewPageRefresh_->setEnabled(idle);fetchReviewPageExecute_->setEnabled(false);
    fetchReviewPageRead_->setText(fetchReviewPageCurrent()?tr("重新核对本地快照"):tr("核对本地快照"));if(idle)setStatus(fetchReviewPageStatus_->text());
}
void MainWindow::submitFetchReviewPage(){
    updateFetchReviewPage();if(!fetchReviewPageRead_->isEnabled())return;gitdock::v1::Request req;auto *q=req.mutable_remote_review();q->set_tree_id(fetchReviewPageTree_);q->set_remote_name(utf8(fetchReviewPageRemote_->currentData().toString()));
    if(fetchReviewPageCurrent()&&!fetchReviewPageResult_->observed_upstream_oid().empty())q->set_previously_observed_oid(fetchReviewPageResult_->observed_upstream_oid());
    fetchReviewPageResult_.reset();fetchReviewPageTips_->setRowCount(0);fetchReviewPageMapping_->setText(tr("正在核对映射…"));fetchReviewPageGraph_->setText(tr("差异计数未知"));fetchReviewPageGeneration_=generation_+1;fetchReviewPagePending_=true;fetchReviewPageStatus_->setText(tr("正在核对选中远端本地快照…"));Job job{Kind::RemoteReview,std::move(req)};job.fetchReviewWorkbench=true;queue(std::move(job));
}
void MainWindow::completeFetchReviewPage(const Job &job,const gitdock::v1::Response &reply,bool current){
    const bool scoped=current&&fetchReviewPagePending_&&hasRepo_&&core_.ready()&&pages_->currentWidget()==fetchReviewPage_&&fetchReviewPageTree_==repo_.tree_id()&&job.request.generation()==fetchReviewPageGeneration_&&generation_==fetchReviewPageGeneration_;
    if(!scoped){if(pages_->currentWidget()==fetchReviewPage_){clearFetchReviewPage();updateFetchReviewPage();}else if(!active_&&!pending_&&(status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))setStatus(tr("旧远端复核已结束。"));return;}
    QScopedValueRollback<bool> guard(fetchReviewPageUpdating_,true);fetchReviewPagePending_=false;
    auto fail=[&]{fetchReviewPagePrefill_.clear();fetchReviewPageResult_.reset();fetchReviewPageOverview_.reset();fetchReviewPageRemote_->clear();fetchReviewPageTips_->setRowCount(0);fetchReviewPageMapping_->setText(tr("映射未知"));fetchReviewPageGraph_->setText(tr("差异计数未知"));fetchReviewPageStatus_->setText(tr("远端或本地快照已变化、不可用或被取消；请刷新。没有抓取结果。"));};
    if(reply.has_failure())fail();
    else if(job.kind==Kind::RemoteConfig&&reply.has_remote_config()&&reply.remote_config().tree_id()==fetchReviewPageTree_&&job.request.remote_config().tree_id()==fetchReviewPageTree_){
        const auto &v=reply.remote_config();if(v.remotes_size()>100||v.include_count()>1024)fail();else{fetchReviewPageOverview_=v;fetchReviewPageRemote_->clear();fetchReviewPageRemote_->addItem(tr("请选择远端"),QString());for(const auto &row:v.remotes()){const auto n=qs(row.display_name());int count=0;for(const auto &other:v.remotes())count+=other.display_name()==row.display_name();if(count==1&&QRegularExpression("^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$").match(n).hasMatch()&&!n.contains("..")&&!n.endsWith('.')&&!n.endsWith(".lock"))fetchReviewPageRemote_->addItem(n,n);}fetchReviewPageStatus_->setText(tr("直接配置 %1 个远端；可明确选择 %2 个。").arg(v.remotes_size()).arg(fetchReviewPageRemote_->count()-1));const auto selected=fetchReviewPagePrefill_;fetchReviewPagePrefill_.clear();if(!selected.isEmpty()){const auto index=fetchReviewPageRemote_->findData(selected);if(index>0){fetchReviewPageRemote_->setCurrentIndex(index);fetchReviewPageStatus_->setText(tr("已从诊断保留所选远端；未连接，请明确核对本地快照。"));}else fetchReviewPageStatus_->setText(tr("原远端未获唯一直接配置确认；请重新选择。未连接。"));}}
    }else if(job.kind==Kind::RemoteReview&&reply.has_remote_review()&&fetchReviewPageOverview_){
        const auto &q=job.request.remote_review();const auto &v=reply.remote_review();const std::string prefix="refs/remotes/"+q.remote_name()+"/";
        auto oid=[&](const std::string &id){return queryPageOid(id,repo_.object_format());};
        const gitdock::v1::RemoteConfigRow *row=nullptr;for(const auto &item:fetchReviewPageOverview_->remotes())if(item.display_name()==q.remote_name())row=&item;
        bool valid=row&&q.tree_id()==fetchReviewPageTree_&&v.tree_id()==q.tree_id()&&v.remote_name()==q.remote_name()&&q.remote_name()==utf8(fetchReviewPageRemote_->currentData().toString())&&v.snapshot_changed()==(!q.previously_observed_oid().empty()&&q.previously_observed_oid()!=v.observed_upstream_oid())&&v.tips_size()<=100&&v.local_branch_dependencies_size()<=100&&v.configured_dependency_count()>=quint32(v.local_branch_dependencies_size())&&v.configured_dependency_count()<=1024&&v.fetch_urls()<=1024&&v.push_urls()<=1024&&v.fetch_rules()<=1024&&v.push_rules()<=1024&&v.include_count()==fetchReviewPageOverview_->include_count()&&v.rewrite_rules_present()==fetchReviewPageOverview_->rewrite_rules_present()&&(!v.refs_known()?(v.tips_size()==0&&v.head_oid().empty()&&!v.graph_known()):v.head_oid()==repo_.head_oid());
        if(row)valid&=v.fetch_urls()==row->fetch_url_count()&&v.push_urls()==row->push_url_count()&&v.fetch_rules()==row->fetch_refspec_count()&&v.push_rules()==row->push_refspec_count();
        bool upstream=false;for(const auto &tip:v.tips()){valid&=tip.display_ref().rfind(prefix,0)==0&&oid(tip.oid());if(tip.display_ref()==v.upstream_ref()&&!tip.symbolic()&&tip.oid()==v.observed_upstream_oid()){valid&=!upstream;upstream=true;}}
        if(!v.observed_upstream_oid().empty())valid&=upstream&&oid(v.observed_upstream_oid());
        if(v.graph_known())valid&=upstream&&v.conventional_fetch_mapping()&&oid(v.head_oid())&&oid(v.merge_base_oid())&&v.ahead()<=100000&&v.behind()<=100000&&((v.ahead()==0)==(v.head_oid()==v.merge_base_oid()))&&((v.behind()==0)==(v.observed_upstream_oid()==v.merge_base_oid()));
        else valid&=v.ahead()==0&&v.behind()==0&&v.merge_base_oid().empty();
        if(!valid)fail();else{
            fetchReviewPageResult_=v;fetchReviewPageTips_->setRowCount(v.tips_size());int i=0;for(const auto &tip:v.tips()){const QStringList cells{qs(tip.display_ref()),qs(tip.oid()),tip.symbolic()?tr("符号引用"):tr("直接引用"),tr("未知")};for(int c=0;c<4;++c){auto *item=new QTableWidgetItem(cells[c]);item->setToolTip(cells[c]);fetchReviewPageTips_->setItem(i,c,item);}++i;}
            fetchReviewPageTips_->resizeRowsToContents();fetchReviewPageMapping_->setText(tr("抓取 URL %1 条 · 独立推送 URL %2 条\n抓取映射 %3 条 · %4\ninclude %5 条 · URL 重写 %6").arg(v.fetch_urls()).arg(v.push_urls()).arg(v.fetch_rules()).arg(v.conventional_fetch_mapping()?tr("单一常规分支映射"):tr("范围未确认")).arg(v.include_count()).arg(v.rewrite_rules_present()?tr("存在"):tr("未发现")));
            fetchReviewPageGraph_->setText(v.graph_known()?tr("当前分支领先 %1 / 落后 %2（仅本地）\n上游 %3\n本地观测尖端 %4").arg(v.ahead()).arg(v.behind()).arg(qs(v.upstream_ref()),qs(v.observed_upstream_oid())):tr("分支差异计数未知。"));
            fetchReviewPageStatus_->setText(v.snapshot_changed()?tr("所选上游本地观测尖端变化或不可再观测；旧复核失效。未抓取。"):v.refs_known()?tr("本地跟踪引用已核对 %1 条；抓取变化及清理范围未知。未抓取。").arg(v.tips_size()):tr("本地引用未获安全验证；不推断更新范围。未抓取。"));
        }
    }else fail();
    fetchReviewPageUpdating_=false;updateFetchReviewPage();
}
