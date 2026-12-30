// GD049: exact current local upstream and bounded immutable symmetric range.
// Strategy review describes selected input, not a native replay/success plan.
void MainWindow::buildPullReviewPage(){
    pullReviewPage_=new QWidget(pages_);pullReviewPage_->setObjectName("pullReviewPage");pullReviewPage_->setAccessibleName(tr("拉取整合 / 本地复核"));
    auto *outer=column(pullReviewPage_,14);outer->setSpacing(8);outer->addWidget(label(tr("拉取并整合 · GD-049"),"title"));
    auto *notice=label(tr("只核对当前分支与所选远端的本地跟踪快照。服务器、工作区整合、自动贮藏及执行进度未知；不会联网或写入。"),"info");notice->setWordWrap(true);outer->addWidget(notice);
    auto *split=new QSplitter(Qt::Horizontal);split->setChildrenCollapsible(false);outer->addWidget(split,1);
    auto *left=new QWidget;auto *l=column(left,8);l->addWidget(label(tr("分支关系 · 实际独有提交"),"section"));
    pullReviewPageGraph_=label(tr("尚未核对本地上游"),"info");pullReviewPageGraph_->setObjectName("pullReviewPageGraph");pullReviewPageGraph_->setTextFormat(Qt::PlainText);pullReviewPageGraph_->setWordWrap(true);l->addWidget(pullReviewPageGraph_);
    pullReviewPageCommits_=new QTableWidget(0,2);pullReviewPageCommits_->setObjectName("pullReviewPageCommits");pullReviewPageCommits_->setHorizontalHeaderLabels({tr("归属"),tr("完整提交 ID")});pullReviewPageCommits_->setEditTriggers(QAbstractItemView::NoEditTriggers);pullReviewPageCommits_->setSelectionMode(QAbstractItemView::NoSelection);pullReviewPageCommits_->verticalHeader()->hide();pullReviewPageCommits_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);pullReviewPageCommits_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);pullReviewPageCommits_->setWordWrap(true);l->addWidget(pullReviewPageCommits_,1);split->addWidget(left);
    auto *right=new QWidget;auto *r=column(right,8);r->addWidget(label(tr("整合参数"),"section"));r->addWidget(label(tr("远端（当前分支实际上游）")));
    pullReviewPageRemote_=new QComboBox;pullReviewPageRemote_->setObjectName("pullReviewPageRemote");r->addWidget(pullReviewPageRemote_);
    pullReviewPageStatus_=label(tr("尚未读取"),"info");pullReviewPageStatus_->setObjectName("pullReviewPageStatus");pullReviewPageStatus_->setTextFormat(Qt::PlainText);pullReviewPageStatus_->setWordWrap(true);r->addWidget(pullReviewPageStatus_);
    r->addWidget(label(tr("整合策略（仅复核）")));pullReviewPageStrategy_=new QComboBox;pullReviewPageStrategy_->setObjectName("pullReviewPageStrategy");pullReviewPageStrategy_->addItem(tr("请选择策略"),0);pullReviewPageStrategy_->addItem(tr("仅快进"),1);pullReviewPageStrategy_->addItem(tr("合并"),2);pullReviewPageStrategy_->addItem(tr("变基"),3);r->addWidget(pullReviewPageStrategy_);
    pullReviewPageAutostash_=new QCheckBox(tr("开始前自动贮藏（未开放）"));pullReviewPageAutostash_->setEnabled(false);r->addWidget(pullReviewPageAutostash_);
    pullReviewPagePreview_=label(tr("没有可用整合复核"),"info");pullReviewPagePreview_->setObjectName("pullReviewPagePreview");pullReviewPagePreview_->setTextFormat(Qt::PlainText);pullReviewPagePreview_->setWordWrap(true);r->addWidget(pullReviewPagePreview_);r->addStretch();split->addWidget(right);split->setSizes({690,350});
    auto *actions=new QHBoxLayout;outer->addLayout(actions);pullReviewPageClose_=button(tr("取消 / 返回历史"));actions->addWidget(pullReviewPageClose_);pullReviewPageRefresh_=button(tr("刷新远端"));actions->addWidget(pullReviewPageRefresh_);actions->addStretch();pullReviewPageRead_=button(tr("核对双方独有提交"),true);pullReviewPageRead_->setObjectName("pullReviewPageRead");actions->addWidget(pullReviewPageRead_);pullReviewPageExecute_=button(tr("拉取并整合（未开放）"));pullReviewPageExecute_->setObjectName("pullReviewPageExecute");pullReviewPageExecute_->setEnabled(false);actions->addWidget(pullReviewPageExecute_);
    pages_->addWidget(pullReviewPage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,pullReviewPageNav_,pages_,pullReviewPage_);
    connect(pullReviewPageRemote_,qOverload<int>(&QComboBox::currentIndexChanged),this,[this]{if(pullReviewPageUpdating_)return;pullReviewPageObservation_.reset();pullReviewPageLocal_.reset();pullReviewPageUpstream_.reset();pullReviewPageStep_=0;pullReviewPageCommits_->setRowCount(0);pullReviewPageGraph_->setText(tr("尚未核对本地上游"));pullReviewPageStatus_->setText(tr("远端选择变化，请重新核对。"));pullReviewPageStrategy_->setCurrentIndex(0);updatePullReviewPage();});
    connect(pullReviewPageStrategy_,qOverload<int>(&QComboBox::currentIndexChanged),this,[this]{updatePullReviewPage();});
    connect(pullReviewPageRefresh_,&QPushButton::clicked,this,&MainWindow::refreshPullReviewPage);connect(pullReviewPageRead_,&QPushButton::clicked,this,&MainWindow::submitPullReviewPage);connect(pullReviewPageClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=pullReviewPage_)clearPullReviewPage();updatePullReviewPage();});updatePullReviewPage();
}
void MainWindow::clearPullReviewPage(){
    if(!pullReviewPage_)return;QScopedValueRollback<bool> guard(pullReviewPageUpdating_,true);
    if(pullReviewPagePending_&&active_&&active_->pullReviewWorkbench&&active_->request.generation()==pullReviewPageGeneration_&&generation_==pullReviewPageGeneration_&&!pending_){++generation_;cancelActive();}
    pullReviewPagePending_=false;pullReviewPageGeneration_=0;pullReviewPageTree_.clear();pullReviewPageStep_=0;pullReviewPageObservation_.reset();pullReviewPageLocal_.reset();pullReviewPageUpstream_.reset();pullReviewPageRemote_->clear();pullReviewPageStrategy_->setCurrentIndex(0);pullReviewPageCommits_->setRowCount(0);pullReviewPageStatus_->setText(tr("尚未读取"));pullReviewPageGraph_->setText(tr("尚未核对本地上游"));pullReviewPagePreview_->setText(tr("没有可用整合复核"));
}
void MainWindow::openPullReviewPage(){if(!hasRepo_||active_||!core_.ready()||pages_->currentWidget()==pullReviewPage_)return;leavePreview();pages_->setCurrentWidget(pullReviewPage_);refreshPullReviewPage();}
void MainWindow::queuePullReviewPage(gitdock::v1::Request req,int step){
    pullReviewPageStep_=step;pullReviewPageGeneration_=generation_+1;pullReviewPagePending_=true;const auto kind=req.has_remote_config()?Kind::RemoteConfig:req.has_remote_review()?Kind::RemoteReview:Kind::RevisionRange;Job job{kind,std::move(req)};job.pullReviewWorkbench=true;queue(std::move(job));
}
void MainWindow::refreshPullReviewPage(){
    if(!hasRepo_||active_||pending_||pages_->currentWidget()!=pullReviewPage_)return;clearPullReviewPage();pullReviewPageTree_=repo_.tree_id();pullReviewPageStatus_->setText(tr("正在读取直接远端配置…"));gitdock::v1::Request req;req.mutable_remote_config()->set_tree_id(pullReviewPageTree_);queuePullReviewPage(std::move(req),0);
}
bool MainWindow::pullReviewPageCurrent()const{
    return pullReviewPage_&&pages_->currentWidget()==pullReviewPage_&&hasRepo_&&core_.ready()&&!active_&&!pending_&&!pullReviewPagePending_&&pullReviewPageStep_==5&&pullReviewPageObservation_&&pullReviewPageLocal_&&pullReviewPageUpstream_&&pullReviewPageTree_==repo_.tree_id()&&pullReviewPageGeneration_==generation_&&pullReviewPageObservation_->tree_id()==pullReviewPageTree_&&pullReviewPageObservation_->remote_name()==utf8(pullReviewPageRemote_->currentData().toString());
}
void MainWindow::updatePullReviewPage(){
    if(!pullReviewPage_||pullReviewPageUpdating_)return;QScopedValueRollback<bool> guard(pullReviewPageUpdating_,true);pullReviewPageNav_->setEnabled(hasRepo_&&!active_);
    const bool visible=pages_->currentWidget()==pullReviewPage_,scoped=visible&&hasRepo_&&core_.ready()&&!pullReviewPageTree_.empty()&&pullReviewPageTree_==repo_.tree_id()&&pullReviewPageGeneration_==generation_;
    if(visible&&!scoped){clearPullReviewPage();pullReviewPageStatus_->setText(tr("仓库或范围变化；请刷新。"));}
    const bool idle=visible&&hasRepo_&&core_.ready()&&!active_&&!pending_&&!pullReviewPagePending_,ready=pullReviewPageCurrent();pullReviewPageRemote_->setEnabled(idle&&scoped);pullReviewPageRead_->setEnabled(idle&&scoped&&!pullReviewPageRemote_->currentData().toString().isEmpty());pullReviewPageRefresh_->setEnabled(idle);pullReviewPageExecute_->setEnabled(false);pullReviewPageStrategy_->setEnabled(ready);
    const bool ff=ready&&pullReviewPageObservation_->ahead()==0;auto *model=qobject_cast<QStandardItemModel*>(pullReviewPageStrategy_->model());if(model&&model->item(1))model->item(1)->setEnabled(ff);
    if(!ready||(pullReviewPageStrategy_->currentData().toInt()==1&&!ff))pullReviewPageStrategy_->setCurrentIndex(0);
    const auto strategy=pullReviewPageStrategy_->currentData().toInt();
    if(!ready||!strategy)pullReviewPagePreview_->setText(tr("没有选定可复核整合策略。"));
    else{const auto &v=*pullReviewPageObservation_;pullReviewPagePreview_->setText(strategy==1?tr("就当前本地快照存在快进/相同关系；工作区可整合性未知。"):strategy==2?tr("合并复核输入：本地独有 %1、上游独有 %2。未模拟合并树或冲突。").arg(v.ahead()).arg(v.behind()):tr("变基复核输入：本地独有 %1、上游独有 %2。未生成可执行重放计划。").arg(v.ahead()).arg(v.behind()));}
    if(idle)setStatus(pullReviewPageStatus_->text());
}
void MainWindow::submitPullReviewPage(){
    updatePullReviewPage();if(!pullReviewPageRead_->isEnabled())return;gitdock::v1::Request req;auto *q=req.mutable_remote_review();q->set_tree_id(pullReviewPageTree_);q->set_remote_name(utf8(pullReviewPageRemote_->currentData().toString()));pullReviewPageObservation_.reset();pullReviewPageLocal_.reset();pullReviewPageUpstream_.reset();pullReviewPageCommits_->setRowCount(0);pullReviewPageGraph_->setText(tr("正在核对本地上游…"));pullReviewPageStatus_->setText(tr("正在读取固定双方快照…"));queuePullReviewPage(std::move(req),1);
}
void MainWindow::completePullReviewPage(const Job &job,const gitdock::v1::Response &reply,bool current){
    const bool scoped=current&&pullReviewPagePending_&&hasRepo_&&core_.ready()&&pages_->currentWidget()==pullReviewPage_&&pullReviewPageTree_==repo_.tree_id()&&job.request.generation()==pullReviewPageGeneration_&&generation_==pullReviewPageGeneration_&&!pending_;
    if(!scoped){if(pages_->currentWidget()==pullReviewPage_){clearPullReviewPage();updatePullReviewPage();}else if(!active_&&!pending_&&(status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))setStatus(tr("旧整合复核已结束。"));return;}
    QScopedValueRollback<bool> guard(pullReviewPageUpdating_,true);pullReviewPagePending_=false;
    auto fail=[&]{pullReviewPageStep_=0;pullReviewPageObservation_.reset();pullReviewPageLocal_.reset();pullReviewPageUpstream_.reset();pullReviewPageCommits_->setRowCount(0);pullReviewPageGraph_->setText(tr("差异未能完整复核"));pullReviewPageStatus_->setText(tr("本地上游或范围已变化、未知、超限或取消；请重新选择核对。未执行整合。"));};
    auto oid=[&](const std::string &id){return queryPageOid(id,repo_.object_format());};
    auto remoteValid=[&](const gitdock::v1::RemoteReview &v,const gitdock::v1::RemoteReviewQuery &q){
        const std::string prefix="refs/remotes/"+q.remote_name()+"/";int exact=0;
        for(const auto &tip:v.tips())if(!tip.symbolic()&&tip.display_ref()==v.upstream_ref()&&tip.oid()==v.observed_upstream_oid())++exact;
        return q.tree_id()==pullReviewPageTree_&&v.tree_id()==q.tree_id()&&v.remote_name()==q.remote_name()&&q.remote_name()==utf8(pullReviewPageRemote_->currentData().toString())&&v.refs_known()&&v.graph_known()&&v.conventional_fetch_mapping()&&v.fetch_rules()==1&&v.include_count()==0&&!v.rewrite_rules_present()&&v.tips_size()<=100&&v.head_oid()==repo_.head_oid()&&v.upstream_ref().rfind(prefix,0)==0&&oid(v.head_oid())&&oid(v.observed_upstream_oid())&&oid(v.merge_base_oid())&&exact==1&&v.ahead()<=100&&v.behind()<=100&&((v.ahead()==0)==(v.head_oid()==v.merge_base_oid()))&&((v.behind()==0)==(v.observed_upstream_oid()==v.merge_base_oid()))&&v.snapshot_changed()==(!q.previously_observed_oid().empty()&&q.previously_observed_oid()!=v.observed_upstream_oid());
    };
    auto range=[&](bool local){gitdock::v1::Request req;auto *q=req.mutable_revision_range();q->set_tree_id(pullReviewPageTree_);q->set_start(local?pullReviewPageObservation_->observed_upstream_oid():pullReviewPageObservation_->head_oid());q->set_end(local?pullReviewPageObservation_->head_oid():pullReviewPageObservation_->observed_upstream_oid());q->set_limit(100);pullReviewPageUpdating_=false;queuePullReviewPage(std::move(req),local?2:3);};
    if(reply.has_failure())fail();
    else if(pullReviewPageStep_==0&&job.kind==Kind::RemoteConfig&&reply.has_remote_config()&&reply.remote_config().tree_id()==pullReviewPageTree_&&job.request.remote_config().tree_id()==pullReviewPageTree_){
        const auto &v=reply.remote_config();if(v.remotes_size()>100||v.include_count()>1024)fail();else{pullReviewPageRemote_->clear();pullReviewPageRemote_->addItem(tr("请选择远端"),QString());for(const auto &row:v.remotes()){const auto n=qs(row.display_name());int count=0;for(const auto &other:v.remotes())count+=other.display_name()==row.display_name();if(count==1&&QRegularExpression("^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$").match(n).hasMatch()&&!n.contains("..")&&!n.endsWith('.')&&!n.endsWith(".lock"))pullReviewPageRemote_->addItem(n,n);}pullReviewPageStatus_->setText(tr("请选择当前分支关联的远端，不自动选择。"));}
    }else if(pullReviewPageStep_==1&&job.kind==Kind::RemoteReview&&reply.has_remote_review()&&remoteValid(reply.remote_review(),job.request.remote_review())&&!reply.remote_review().snapshot_changed()){
        pullReviewPageObservation_=reply.remote_review();range(true);return;
    }else if((pullReviewPageStep_==2||pullReviewPageStep_==3)&&job.kind==Kind::RevisionRange&&reply.has_revision_range()&&pullReviewPageObservation_){
        const bool local=pullReviewPageStep_==2;const auto &q=job.request.revision_range();const auto &v=reply.revision_range();const auto &fixed=*pullReviewPageObservation_;const auto expected=local?fixed.ahead():fixed.behind();
        bool valid=v.has_selection()&&v.selection().SerializeAsString()==q.SerializeAsString()&&q.tree_id()==pullReviewPageTree_&&q.start()==(local?fixed.observed_upstream_oid():fixed.head_oid())&&q.end()==(local?fixed.head_oid():fixed.observed_upstream_oid())&&v.start_oid()==q.start()&&v.end_oid()==q.end()&&q.offset()==0&&q.limit()==100&&!q.merges_only()&&!v.more()&&v.next_offset()==expected&&quint32(v.rows_size())==expected&&v.status()==(expected?"ok":"empty");
        QSet<QString> seen;for(const auto &commit:v.rows()){valid&=oid(commit.oid())&&commit.oid()!=fixed.merge_base_oid()&&commit.oid()!=q.start()&&!seen.contains(qs(commit.oid()))&&commit.parents_size()<=32;seen.insert(qs(commit.oid()));for(const auto &parent:commit.parents())valid&=oid(parent);}
        if(expected)valid&=seen.contains(qs(q.end()));if(!local&&pullReviewPageLocal_)for(const auto &commit:pullReviewPageLocal_->rows())valid&=!seen.contains(qs(commit.oid()));
        if(!valid)fail();else if(local){pullReviewPageLocal_=v;range(false);return;}else{pullReviewPageUpstream_=v;gitdock::v1::Request req;auto *next=req.mutable_remote_review();next->set_tree_id(pullReviewPageTree_);next->set_remote_name(fixed.remote_name());next->set_previously_observed_oid(fixed.observed_upstream_oid());pullReviewPageUpdating_=false;queuePullReviewPage(std::move(req),4);return;}
    }else if(pullReviewPageStep_==4&&job.kind==Kind::RemoteReview&&reply.has_remote_review()&&pullReviewPageObservation_&&pullReviewPageLocal_&&pullReviewPageUpstream_&&remoteValid(reply.remote_review(),job.request.remote_review())&&!reply.remote_review().snapshot_changed()&&reply.remote_review().SerializeAsString()==pullReviewPageObservation_->SerializeAsString()){
        const auto &v=*pullReviewPageObservation_;pullReviewPageStep_=5;pullReviewPageGraph_->setText(tr("本地领先 %1 / 落后 %2（本地快照）\n上游 %3\n共同祖先 %4").arg(v.ahead()).arg(v.behind()).arg(qs(v.upstream_ref()),qs(v.merge_base_oid())));pullReviewPageCommits_->setRowCount(0);
        auto rows=[&](const gitdock::v1::RevisionRangeResult &range,const QString &side){for(const auto &entry:range.rows()){int n=pullReviewPageCommits_->rowCount();pullReviewPageCommits_->insertRow(n);auto *kind=new QTableWidgetItem(side),*id=new QTableWidgetItem(qs(entry.oid()));id->setToolTip(id->text());pullReviewPageCommits_->setItem(n,0,kind);pullReviewPageCommits_->setItem(n,1,id);}};rows(*pullReviewPageLocal_,tr("本地独有"));rows(*pullReviewPageUpstream_,tr("上游独有"));pullReviewPageCommits_->resizeRowsToContents();pullReviewPageStatus_->setText(tr("双方独有提交已完整读取并重新核对固定本地上游；未执行整合。"));
    }else fail();
    pullReviewPageUpdating_=false;updatePullReviewPage();
}
