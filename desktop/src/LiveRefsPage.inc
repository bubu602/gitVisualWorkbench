// GD051: explicit one-shot live reference read of an enrolled generated
// local receiver only. No external transport, fetch, publication or tags.
namespace {
void fitLiveRefsRows(QTableWidget *rows){
        rows->resizeRowsToContents();
        for(int i=0;i<rows->rowCount();++i){int extra=0;const auto base=rows->rowHeight(i);
            for(int j=0;j<rows->columnCount();++j){const auto *cell=rows->item(i,j);if(!cell)continue;const auto rect=rows->visualItemRect(cell);if(!rect.isValid())continue;
                QStyleOptionViewItem opt;opt.initFrom(rows);opt.rect=rect;opt.widget=rows;opt.font=rows->font();opt.fontMetrics=rows->fontMetrics();opt.index=rows->model()->index(i,j);opt.text=cell->text();opt.features=QStyleOptionViewItem::HasDisplay|QStyleOptionViewItem::WrapText;opt.textElideMode=Qt::ElideNone;const auto area=rows->style()->subElementRect(QStyle::SE_ItemViewItemText,&opt,rows);
                if(area.width()<=0)continue;QTextLayout text(opt.text,opt.font);QTextOption option;option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);text.setTextOption(option);text.beginLayout();qreal height=0;while(true){auto line=text.createLine();if(!line.isValid())break;line.setLineWidth(area.width());height+=line.height();}text.endLayout();extra=std::max(extra,int(height)+2-area.height());
            }if(extra>0)rows->setRowHeight(i,base+extra);
        }
}
}
void MainWindow::buildLiveRefsPage(){
    liveRefsPage_=new QWidget(pages_);liveRefsPage_->setObjectName("liveRefsPage");liveRefsPage_->setAccessibleName(tr("远程引用 / 受控读取"));
    auto *outer=column(liveRefsPage_,14);outer->setSpacing(8);outer->addWidget(label(tr("远程引用 · GD-051"),"title"));
    auto *notice=label(tr("只支持唯一直接登记的应用自有本地接收器实际 HEAD/main 公告，不联网、不下载对象、不写任何引用。其他远端、全部分支、标签及有效服务器状态未开放。"),"info");notice->setObjectName("liveRefsPageNotice");notice->setProperty("semanticInfo",true);notice->setWordWrap(true);outer->addWidget(notice);
    auto *split=new QSplitter(Qt::Horizontal);split->setChildrenCollapsible(false);outer->addWidget(split,1);
    auto *left=new QWidget;auto *l=column(left,10);l->addWidget(label(tr("查询条件"),"section"));l->addWidget(label(tr("远程仓库（必选）")));
    liveRefsPageRemote_=new QComboBox;liveRefsPageRemote_->setObjectName("liveRefsPageRemote");liveRefsPageRemote_->setAccessibleName(tr("所选直接远端名称"));l->addWidget(liveRefsPageRemote_);
    liveRefsPageTarget_=label(tr("尚未核验接收器身份"),"info");liveRefsPageTarget_->setObjectName("liveRefsPageTarget");liveRefsPageTarget_->setTextFormat(Qt::PlainText);liveRefsPageTarget_->setWordWrap(true);l->addWidget(liveRefsPageTarget_);
    auto *allNames=new QCheckBox(tr("显示完整引用名"));allNames->setChecked(true);allNames->setEnabled(false);l->addWidget(allNames);allNames->setObjectName("liveRefsPageAllNames");liveRefsPageTags_=new QCheckBox(tr("包含标签（未开放）"));liveRefsPageTags_->setObjectName("liveRefsPageTags");liveRefsPageTags_->setEnabled(false);l->addWidget(liveRefsPageTags_);
    liveRefsPageConsent_=new QCheckBox(tr("明确同意读取上述接收器一次"));liveRefsPageConsent_->setObjectName("liveRefsPageConsent");l->addWidget(liveRefsPageConsent_);l->addStretch();split->addWidget(left);
    auto *right=new QWidget;auto *r=column(right,10);r->addWidget(label(tr("接收器实际公告（非本地 tracking）"),"section"));liveRefsPageStatus_=label(tr("尚未读取；不能推断引用不存在"),"info");liveRefsPageStatus_->setObjectName("liveRefsPageStatus");liveRefsPageStatus_->setTextFormat(Qt::PlainText);liveRefsPageStatus_->setWordWrap(true);r->addWidget(liveRefsPageStatus_);
    liveRefsPageRows_=new QTableWidget(0,3);liveRefsPageRows_->setObjectName("liveRefsPageRows");liveRefsPageRows_->setHorizontalHeaderLabels({tr("实际引用"),tr("完整对象 ID"),tr("观察状态")});liveRefsPageRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);liveRefsPageRows_->setSelectionMode(QAbstractItemView::NoSelection);liveRefsPageRows_->verticalHeader()->hide();liveRefsPageRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);liveRefsPageRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);liveRefsPageRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::ResizeToContents);liveRefsPageRows_->setWordWrap(true);liveRefsPageRows_->setTextElideMode(Qt::ElideNone);r->addWidget(liveRefsPageRows_,1);split->addWidget(right);split->setSizes({340,710});
    connect(split,&QSplitter::splitterMoved,liveRefsPageRows_,[rows=liveRefsPageRows_](int,int){fitLiveRefsRows(rows);});
    connect(liveRefsPageRows_->horizontalHeader(),&QHeaderView::sectionResized,liveRefsPageRows_,[rows=liveRefsPageRows_](int,int,int){QTimer::singleShot(0,rows,[rows]{fitLiveRefsRows(rows);});});
    auto *actions=new QHBoxLayout;outer->addLayout(actions);liveRefsPageClose_=button(tr("取消 / 返回历史"));liveRefsPageClose_->setObjectName("liveRefsPageClose");liveRefsPageClose_->setToolTip(tr("读取时先取消并返回；旧查询结束后重新打开，选择另一接收器并明确授权。"));actions->addWidget(liveRefsPageClose_);liveRefsPageRefresh_=button(tr("刷新远端列表"));liveRefsPageRefresh_->setObjectName("liveRefsPageRefresh");actions->addWidget(liveRefsPageRefresh_);actions->addStretch();liveRefsPagePrepare_=button(tr("核验接收器资格"));liveRefsPagePrepare_->setObjectName("liveRefsPagePrepare");actions->addWidget(liveRefsPagePrepare_);liveRefsPageRead_=button(tr("读取实际引用"),true);liveRefsPageRead_->setObjectName("liveRefsPageRead");actions->addWidget(liveRefsPageRead_);
    pages_->addWidget(liveRefsPage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,liveRefsPageNav_,pages_,liveRefsPage_);
    connect(liveRefsPageRemote_,qOverload<int>(&QComboBox::currentIndexChanged),this,[this]{if(liveRefsPageUpdating_)return;retireLiveRefsPageOffer();liveRefsPagePrevious_.clear();liveRefsPageResult_.reset();liveRefsPageHistorical_.reset();liveRefsPageRows_->setRowCount(0);liveRefsPageTarget_->setText(tr("尚未核验接收器身份"));liveRefsPageStatus_->setText(tr("远端选择已变化；尚未读取，不能推断不存在。"));updateLiveRefsPage();});
    connect(liveRefsPageConsent_,&QCheckBox::toggled,this,[this](bool yes){if(liveRefsPageUpdating_)return;if(!yes&&liveRefsPagePlan_){retireLiveRefsPageOffer();liveRefsPageStatus_->setText(tr("已撤回本次读取授权；尚未读取。"));}updateLiveRefsPage();});
    connect(liveRefsPagePrepare_,&QPushButton::clicked,this,&MainWindow::prepareLiveRefsPage);connect(liveRefsPageRead_,&QPushButton::clicked,this,&MainWindow::readLiveRefsPage);connect(liveRefsPageRefresh_,&QPushButton::clicked,this,&MainWindow::refreshLiveRefsPage);connect(liveRefsPageClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=liveRefsPage_)clearLiveRefsPage();updateLiveRefsPage();});updateLiveRefsPage();
}
void MainWindow::retireLiveRefsPageOffer(){
    const auto id=liveRefsPageOfferRequest_;liveRefsPageOfferRequest_=0;liveRefsPagePlan_.reset();{QSignalBlocker guard(liveRefsPageConsent_);liveRefsPageConsent_->setChecked(false);}if(id&&!active_&&!pending_)retireScopedReadReceipt(id);
}
void MainWindow::clearLiveRefsPage(){
    if(!liveRefsPage_)return;QScopedValueRollback<bool> guard(liveRefsPageUpdating_,true);retireLiveRefsPageOffer();
    if(liveRefsPagePending_&&active_&&active_->liveRefsWorkbench&&active_->request.generation()==liveRefsPageGeneration_&&generation_==liveRefsPageGeneration_&&!pending_){++generation_;cancelActive();}
    liveRefsPagePending_=false;liveRefsPageGeneration_=0;liveRefsPageTree_.clear();liveRefsPageRepo_.clear();liveRefsPageRoot_.clear();liveRefsPageHead_.clear();liveRefsPagePrevious_.clear();liveRefsPageResult_.reset();liveRefsPageHistorical_.reset();liveRefsPageRemote_->clear();liveRefsPageRows_->setRowCount(0);liveRefsPageTarget_->setText(tr("尚未核验接收器身份"));liveRefsPageStatus_->setText(tr("尚未读取；不能推断引用不存在"));
}
void MainWindow::openLiveRefsPage(){if(!hasRepo_||active_||!core_.ready()||pages_->currentWidget()==liveRefsPage_)return;leavePreview();pages_->setCurrentWidget(liveRefsPage_);refreshLiveRefsPage();}
void MainWindow::refreshLiveRefsPage(){
    if(!hasRepo_||active_||pending_||pages_->currentWidget()!=liveRefsPage_)return;clearLiveRefsPage();liveRefsPageTree_=repo_.tree_id();liveRefsPageRepo_=repo_.repo_id();liveRefsPageRoot_=repo_.root();liveRefsPageHead_=repo_.head_oid();liveRefsPageGeneration_=generation_+1;liveRefsPagePending_=true;liveRefsPageStatus_->setText(tr("正在读取直接远端配置…"));gitdock::v1::Request req;req.mutable_remote_config()->set_tree_id(liveRefsPageTree_);Job job{Kind::RemoteConfig,std::move(req)};job.liveRefsWorkbench=true;queue(std::move(job));
}
bool MainWindow::liveRefsPageCurrent()const{return liveRefsPage_&&pages_->currentWidget()==liveRefsPage_&&hasRepo_&&core_.ready()&&!active_&&!pending_&&!liveRefsPagePending_&&!liveRefsPagePlan_&&liveRefsPageResult_&&liveRefsPageResult_->remote_name()==utf8(liveRefsPageRemote_->currentData().toString())&&liveRefsPageTree_==repo_.tree_id()&&liveRefsPageRepo_==repo_.repo_id()&&liveRefsPageRoot_==repo_.root()&&liveRefsPageHead_==repo_.head_oid()&&liveRefsPageGeneration_==generation_&&liveRefsPageResult_->tree_id()==liveRefsPageTree_;}
void MainWindow::updateLiveRefsPage(){
    if(!liveRefsPage_||liveRefsPageUpdating_)return;QScopedValueRollback<bool> guard(liveRefsPageUpdating_,true);liveRefsPageNav_->setEnabled(hasRepo_&&!active_);
    const bool visible=pages_->currentWidget()==liveRefsPage_,scoped=visible&&hasRepo_&&core_.ready()&&!liveRefsPageTree_.empty()&&liveRefsPageTree_==repo_.tree_id()&&liveRefsPageRepo_==repo_.repo_id()&&liveRefsPageRoot_==repo_.root()&&liveRefsPageHead_==repo_.head_oid()&&liveRefsPageGeneration_==generation_;
    if(visible&&!scoped){clearLiveRefsPage();liveRefsPageStatus_->setText(tr("仓库或查询范围变化；先刷新。结果未知。"));}
    const bool idle=visible&&hasRepo_&&core_.ready()&&!active_&&!pending_&&!liveRefsPagePending_,selected=idle&&scoped&&!liveRefsPageRemote_->currentData().toString().isEmpty();const bool plan=selected&&liveRefsPagePlan_&&liveRefsPageOfferRequest_&&liveRefsPagePlan_->tree_id()==liveRefsPageTree_&&liveRefsPagePlan_->remote_name()==utf8(liveRefsPageRemote_->currentData().toString());
    liveRefsPageRemote_->setEnabled(idle&&scoped);liveRefsPageRefresh_->setEnabled(idle);liveRefsPagePrepare_->setEnabled(selected&&!plan);liveRefsPageConsent_->setEnabled(plan);liveRefsPageRead_->setEnabled(plan&&liveRefsPageConsent_->isChecked());if(idle)setStatus(liveRefsPageStatus_->text());
}
void MainWindow::prepareLiveRefsPage(){
    updateLiveRefsPage();if(!liveRefsPagePrepare_->isEnabled())return;if(liveRefsPageCurrent())liveRefsPagePrevious_=liveRefsPageResult_->observed_main_oid();retireLiveRefsPageOffer();liveRefsPageResult_.reset();liveRefsPageRows_->setRowCount(0);liveRefsPageTarget_->setText(tr("正在核验接收器身份…"));liveRefsPageStatus_->setText(tr("尚未读取引用。"));
    gitdock::v1::Request req;auto *q=req.mutable_live_remote_prepare();q->set_tree_id(liveRefsPageTree_);q->set_remote_name(utf8(liveRefsPageRemote_->currentData().toString()));q->set_previously_observed_oid(liveRefsPagePrevious_);liveRefsPageGeneration_=generation_+1;liveRefsPagePending_=true;Job job{Kind::LiveRemotePrepare,std::move(req)};job.liveRefsWorkbench=true;queue(std::move(job));
}
void MainWindow::readLiveRefsPage(){
    updateLiveRefsPage();if(!liveRefsPageRead_->isEnabled())return;gitdock::v1::Request req;auto *q=req.mutable_live_remote_read();q->set_tree_id(liveRefsPageTree_);q->set_remote_name(liveRefsPagePlan_->remote_name());q->set_workspace_id(liveRefsPagePlan_->workspace_id());q->set_challenge(liveRefsPagePlan_->challenge());q->set_previously_observed_oid(liveRefsPagePrevious_);q->set_explicitly_consented(true);
    // Consume visible offer before dispatch; never re-use it, even after error.
    liveRefsPageOfferRequest_=0;liveRefsPagePlan_.reset();{QSignalBlocker guard(liveRefsPageConsent_);liveRefsPageConsent_->setChecked(false);}liveRefsPageRead_->setEnabled(false);liveRefsPageStatus_->setText(tr("正在读取所选接收器实际公告…；更换接收器请先取消并返回历史。"));liveRefsPageGeneration_=generation_+1;liveRefsPagePending_=true;Job job{Kind::LiveRemoteRead,std::move(req)};job.liveRefsWorkbench=true;queue(std::move(job));
}
void MainWindow::completeLiveRefsPage(const Job &job,const gitdock::v1::Response &reply,bool current){
    const bool hasOffer=(reply.has_live_remote_plan()&&reply.live_remote_plan().challenge().size()==32)||(reply.has_live_remote_observation()&&reply.live_remote_observation().fetch_challenge().size()==32);
    const bool scoped=current&&liveRefsPagePending_&&hasRepo_&&core_.ready()&&pages_->currentWidget()==liveRefsPage_&&liveRefsPageTree_==repo_.tree_id()&&liveRefsPageRepo_==repo_.repo_id()&&liveRefsPageRoot_==repo_.root()&&liveRefsPageHead_==repo_.head_oid()&&job.request.generation()==liveRefsPageGeneration_&&generation_==liveRefsPageGeneration_&&!pending_;
    if(!scoped){if(hasOffer&&!active_&&!pending_)retireScopedReadReceipt(reply.request_id());if(pages_->currentWidget()==liveRefsPage_){clearLiveRefsPage();updateLiveRefsPage();}else if(!active_&&!pending_&&(status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))setStatus(tr("旧接收器读取已结束；未保留结果。"));return;}
    QScopedValueRollback<bool> guard(liveRefsPageUpdating_,true);liveRefsPagePending_=false;
    auto historicalMatches=[&](const std::string &remote,const std::string &workspace){
        const auto &h=liveRefsPageHistorical_;
        return h&&h->tree==liveRefsPageTree_&&h->repo==liveRefsPageRepo_&&h->root==liveRefsPageRoot_&&h->head==liveRefsPageHead_&&h->format==repo_.object_format()&&h->remote==remote&&h->remote==utf8(liveRefsPageRemote_->currentData().toString())&&h->workspace==workspace&&h->request&&h->generation&&h->generation<job.request.generation()&&!h->completedUtc.isEmpty()&&(h->empty?h->oid.empty():queryPageOid(h->oid,h->format));
    };
    auto fail=[&]{
        if(hasOffer&&!active_&&!pending_)retireScopedReadReceipt(reply.request_id());retireLiveRefsPageOffer();liveRefsPageResult_.reset();
        liveRefsPageRows_->setRowCount(0);liveRefsPageTarget_->setText(tr("未核实接收器身份"));liveRefsPageStatus_->setText(tr("读取不可用、范围变化或被拒绝；结果未知，不代表引用已删除。未联网。"));
        // Only an actual scoped failure of the explicitly consented read for
        // the same previously observed enrolled target can display history.
        // It is neither a current observation nor authority to reuse an offer.
        if(reply.has_failure()&&gitdock::v1::ErrorCode_IsValid(reply.failure().code())&&reply.failure().code()!=gitdock::v1::ERROR_UNSPECIFIED&&reply.request_id()==job.request.request_id()&&reply.generation()==job.request.generation()&&job.kind==Kind::LiveRemoteRead&&job.request.has_live_remote_read()){
            const auto &q=job.request.live_remote_read();
            if(q.explicitly_consented()&&q.challenge().size()==32&&q.tree_id()==liveRefsPageTree_&&historicalMatches(q.remote_name(),q.workspace_id())&&q.previously_observed_oid()==liveRefsPageHistorical_->oid){
                const auto &h=*liveRefsPageHistorical_;
                liveRefsPageTarget_->setText(tr("本次未核实；上次观察本地接收器：%1\n远端：%2").arg(qs(h.workspace),qs(h.remote)));
                liveRefsPageStatus_->setText(tr("本次读取失败；当前结果未知，不代表引用已删除。未联网。\n仅显示上次观察（%1），不是当前公告；须重新核验并授权。").arg(h.completedUtc));
                liveRefsPageRows_->setRowCount(2);
                for(int i=0;i<2;++i){const QStringList cells{i==0?QStringLiteral("HEAD"):QStringLiteral("refs/heads/main"),h.empty?tr("上次无提交"):qs(h.oid),tr("历史观察（非当前）")};for(int c=0;c<3;++c){auto *item=new QTableWidgetItem(cells[c]);item->setData(Qt::AccessibleTextRole,cells[c]);item->setToolTip(QStringLiteral("<qt>")+cells[c].toHtmlEscaped()+QStringLiteral("</qt>"));liveRefsPageRows_->setItem(i,c,item);}}
                fitLiveRefsRows(liveRefsPageRows_);return;
            }
        }
        liveRefsPageHistorical_.reset();liveRefsPagePrevious_.clear();
    };
    if(reply.has_failure())fail();
    else if(job.kind==Kind::RemoteConfig&&reply.has_remote_config()&&reply.remote_config().tree_id()==liveRefsPageTree_&&job.request.remote_config().tree_id()==liveRefsPageTree_){
        const auto &v=reply.remote_config();if(v.remotes_size()>100||v.include_count()>1024)fail();else{liveRefsPageRemote_->clear();liveRefsPageRemote_->addItem(tr("请选择远端"),QString());for(const auto &row:v.remotes()){const auto n=qs(row.display_name());int count=0;for(const auto &other:v.remotes())count+=other.display_name()==row.display_name();if(count==1&&QRegularExpression("^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$").match(n).hasMatch()&&!n.contains("..")&&!n.endsWith('.')&&!n.endsWith(".lock"))liveRefsPageRemote_->addItem(n,n);}liveRefsPageStatus_->setText(tr("请选择直接配置远端；实际读取须通过受控本地身份核验。"));}
    }else if(job.kind==Kind::LiveRemotePrepare&&reply.has_live_remote_plan()){
        const auto &q=job.request.live_remote_prepare();const auto &v=reply.live_remote_plan();const auto &id=v.workspace_id();const bool valid=q.tree_id()==liveRefsPageTree_&&v.tree_id()==q.tree_id()&&v.remote_name()==q.remote_name()&&v.remote_name()==utf8(liveRefsPageRemote_->currentData().toString())&&q.previously_observed_oid()==liveRefsPagePrevious_&&v.challenge().size()==32&&id.size()==16&&id.find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")==std::string::npos;
        if(!valid)fail();else{
            // The same remote name may now designate another enrolled target.
            // Do not compare its next observed tip to the old target's tip.
            if(!historicalMatches(v.remote_name(),v.workspace_id())){liveRefsPageHistorical_.reset();liveRefsPagePrevious_.clear();}
            liveRefsPagePlan_=v;liveRefsPageOfferRequest_=reply.request_id();liveRefsPageTarget_->setText(tr("已核验本地接收器：%1\n远端：%2").arg(qs(id),qs(v.remote_name())));liveRefsPageStatus_->setText(tr("接收器资格已核验；尚未读取，请明确同意一次。"));}
    }else if(job.kind==Kind::LiveRemoteRead&&reply.has_live_remote_observation()){
        const auto &q=job.request.live_remote_read();const auto &v=reply.live_remote_observation();const auto &id=v.observed_main_oid();const bool valid=q.explicitly_consented()&&q.challenge().size()==32&&q.tree_id()==liveRefsPageTree_&&v.tree_id()==q.tree_id()&&v.remote_name()==q.remote_name()&&v.remote_name()==utf8(liveRefsPageRemote_->currentData().toString())&&v.workspace_id()==q.workspace_id()&&q.workspace_id().size()==16&&q.previously_observed_oid()==liveRefsPagePrevious_&&v.object_format()==repo_.object_format()&&v.source_config_unchanged()&&!v.network_used()&&v.observed_head_oid()==id&&(v.receiver_empty()?id.empty():queryPageOid(id,repo_.object_format()))&&v.snapshot_changed()==(!q.previously_observed_oid().empty()&&q.previously_observed_oid()!=id)&&(v.fetch_challenge().empty()?v.local_head_oid().empty():v.fetch_challenge().size()==32&&!v.receiver_empty()&&v.local_head_oid()==repo_.head_oid()&&queryPageOid(v.local_head_oid(),repo_.object_format()));
        if(!valid)fail();else{
            // No fetch continuation is permitted in this workbench: retire
            // exact native offer by its request ID and don't retain token.
            if(hasOffer&&!active_&&!pending_)retireScopedReadReceipt(reply.request_id());
            liveRefsPageResult_=v;liveRefsPageResult_->clear_fetch_challenge();liveRefsPageResult_->clear_local_head_oid();
            const auto completedUtc=QDateTime::currentDateTimeUtc().toString(Qt::ISODate);
            liveRefsPageHistorical_=LiveRefsHistorical{liveRefsPageTree_,liveRefsPageRepo_,liveRefsPageRoot_,liveRefsPageHead_,v.remote_name(),v.workspace_id(),id,v.object_format(),reply.request_id(),reply.generation(),completedUtc,v.receiver_empty()};
            liveRefsPageTarget_->setText(tr("已观察本地接收器：%1\n远端：%2").arg(qs(v.workspace_id()),qs(v.remote_name())));
            liveRefsPageRows_->setRowCount(2);for(int i=0;i<2;++i){const QStringList cells{i==0?QStringLiteral("HEAD"):QStringLiteral("refs/heads/main"),v.receiver_empty()?tr("无提交"):qs(id),v.receiver_empty()?tr("实际为空"):tr("实际已观察")};for(int c=0;c<3;++c){auto *item=new QTableWidgetItem(cells[c]);item->setData(Qt::AccessibleTextRole,cells[c]);item->setToolTip(QStringLiteral("<qt>")+cells[c].toHtmlEscaped()+QStringLiteral("</qt>"));liveRefsPageRows_->setItem(i,c,item);}}fitLiveRefsRows(liveRefsPageRows_);
            liveRefsPageStatus_->setText((v.receiver_empty()?tr("受控接收器实际尚无 main 提交。"):v.snapshot_changed()?tr("实际尖端与前次不同；旧观察已失效。"):tr("受控接收器 HEAD/main 实际已观察。"))+tr("\n本机完成时间 %1；未联网、未抓取，直接源配置未变。").arg(completedUtc));
        }
    }else fail();
    liveRefsPageUpdating_=false;updateLiveRefsPage();
}
