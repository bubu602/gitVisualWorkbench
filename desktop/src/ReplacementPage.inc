// GD046: scoped one-shot private replacement plan and receipt. No source ref
// publication, no overwrite, no global replacement reads. Existing backend
// alone attests/copies/re-hashes, checks source seal and consumes the token.
namespace {
bool replacementDigest(const std::string &value){
    return value.size()==64&&value.find_first_not_of("0123456789abcdef")==std::string::npos;
}
bool replacementRawProof(const std::string &kind,const std::string &sha,quint64 bytes){
    return kind.empty()?sha.empty()&&bytes==0:(kind=="commit"||kind=="tree"||kind=="blob"||kind=="tag")&&replacementDigest(sha)&&bytes<=512u*1024u;
}
}
void MainWindow::buildReplacementPage(){
    replacementPage_=new QWidget(pages_);replacementPage_->setObjectName("replacementPage");replacementPage_->setAccessibleName(tr("对象替换 / 私有复核"));
    auto *outer=column(replacementPage_,14);outer->setSpacing(8);outer->addWidget(label(tr("对象替换 · GD-046（私有复核）"),"title"));
    auto *boundary=label(tr("只支持直接受保护仓库的首次独立私有映射；当前来源引用、索引、工作区和原对象不改变。真实来源创建或覆盖未开放。"),"info");boundary->setWordWrap(true);outer->addWidget(boundary);
    auto *split=new QSplitter(Qt::Horizontal,replacementPage_);split->setChildrenCollapsible(false);outer->addWidget(split,1);
    auto *left=new QWidget;auto *l=column(left,10);l->addWidget(label(tr("操作设置"),"section"));l->addWidget(label(tr("原对象（完整标识）")));
    replacementPageOriginal_=new QLineEdit;replacementPageOriginal_->setObjectName("replacementPageOriginal");replacementPageOriginal_->setPlaceholderText(tr("完整原对象 ID"));l->addWidget(replacementPageOriginal_);
    l->addWidget(label(tr("替代对象（完整标识）")));replacementPageTarget_=new QLineEdit;replacementPageTarget_->setObjectName("replacementPageTarget");replacementPageTarget_->setPlaceholderText(tr("完整替代对象 ID"));l->addWidget(replacementPageTarget_);
    auto *typeCheck=new QCheckBox(tr("校验双方原始对象类型与字节"));typeCheck->setChecked(true);typeCheck->setEnabled(false);l->addWidget(typeCheck);
    auto *overwrite=new QCheckBox(tr("覆盖已有映射（不可用）"));overwrite->setEnabled(false);l->addWidget(overwrite);
    replacementPageConsent_=new QCheckBox(tr("只同意独立私有复核"));replacementPageConsent_->setObjectName("replacementPageConsent");l->addWidget(replacementPageConsent_);
    l->addWidget(label(tr("先核验双方原始对象、现有映射及循环风险。计划与实际私有回执不同；计划只可确认一次，改变输入或离开即作废。"),"info"));l->addStretch();
    auto *scroll=new QScrollArea;scroll->setWidgetResizable(true);scroll->setFrameShape(QFrame::NoFrame);scroll->setWidget(left);scroll->setMinimumWidth(180);split->addWidget(scroll);
    auto *right=new QWidget;auto *r=column(right,10);r->addWidget(label(tr("替换检查 · 实际回执"),"section"));
    replacementPageStatus_=label(tr("尚未复核"),"info");replacementPageStatus_->setObjectName("replacementPageStatus");replacementPageStatus_->setTextFormat(Qt::PlainText);replacementPageStatus_->setWordWrap(true);r->addWidget(replacementPageStatus_);
    replacementPageFacts_=new QTableWidget(0,3);replacementPageFacts_->setObjectName("replacementPageFacts");replacementPageFacts_->setEditTriggers(QAbstractItemView::NoEditTriggers);replacementPageFacts_->setSelectionMode(QAbstractItemView::NoSelection);replacementPageFacts_->verticalHeader()->hide();replacementPageFacts_->setWordWrap(true);replacementPageFacts_->setHorizontalHeaderLabels({tr("检查项"),tr("完整实际值"),tr("状态")});replacementPageFacts_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Interactive);replacementPageFacts_->setColumnWidth(0,125);replacementPageFacts_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);replacementPageFacts_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::ResizeToContents);r->addWidget(replacementPageFacts_,1);
    split->addWidget(right);split->setSizes({440,690});connect(split,&QSplitter::splitterMoved,this,[this]{replacementPageFacts_->resizeRowsToContents();});outer->addWidget(line());outer->addWidget(label(tr("组件关系（说明）：git replace（仅独立私有目标，无 --force）"),"info"));
    auto *actions=new QHBoxLayout;outer->addLayout(actions);
    replacementPageClose_=button(tr("返回历史"));replacementPageClose_->setObjectName("replacementPageClose");actions->addWidget(replacementPageClose_);
    replacementPageInventory_=button(tr("独立映射清单…"));replacementPageInventory_->setObjectName("replacementPageInventory");actions->addWidget(replacementPageInventory_);actions->addStretch();
    replacementPagePlan_=button(tr("准备私有计划"));replacementPagePlan_->setObjectName("replacementPagePlan");actions->addWidget(replacementPagePlan_);
    replacementPageConfirm_=button(tr("确认私有映射一次"),true);replacementPageConfirm_->setObjectName("replacementPageConfirm");actions->addWidget(replacementPageConfirm_);
    pages_->addWidget(replacementPage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,replacementPageNav_,pages_,replacementPage_);
    auto changed=[this]{if(replacementPageUpdating_)return;retireReplacementPage();{const QSignalBlocker b(replacementPageConsent_);replacementPageConsent_->setChecked(false);}replacementPageStatus_->setText(tr("对象选择已变化；旧计划作废，请重新授权。"));updateReplacementPage();};
    connect(replacementPageOriginal_,&QLineEdit::textChanged,this,changed);connect(replacementPageTarget_,&QLineEdit::textChanged,this,changed);
    connect(replacementPageConsent_,&QCheckBox::toggled,this,[this](bool on){if(replacementPageUpdating_)return;if(!on){retireReplacementPage();replacementPageStatus_->setText(tr("已撤回私有计划确认；不会执行。"));}updateReplacementPage();});
    connect(replacementPagePlan_,&QPushButton::clicked,this,[this]{submitReplacementPage(false);});
    connect(replacementPageConfirm_,&QPushButton::clicked,this,[this]{submitReplacementPage(true);});
    connect(replacementPageClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(replacementPageInventory_,&QPushButton::clicked,this,[this]{updateReplacementPage();if(!replacementPageInventory_->isEnabled())return;pages_->setCurrentWidget(historyPage_);replacements_->click();});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=replacementPage_)clearReplacementPage();updateReplacementPage();});updateReplacementPage();
}
void MainWindow::retireReplacementPage(){
    const auto offer=replacementPageOfferRequest_;replacementPageOfferRequest_=0;replacementPageResult_.reset();replacementPageExpected_.reset();replacementPageFacts_->setRowCount(0);
    if(replacementPagePending_){
        if(active_&&active_->replacementWorkbench&&active_->request.generation()==replacementPageGeneration_&&generation_==replacementPageGeneration_&&!pending_){++generation_;replacementPageGeneration_=generation_;cancelActive();}
        replacementPagePending_.reset();
    }
    if(offer&&!active_&&!pending_)retireScopedReadReceipt(offer);
}
void MainWindow::clearReplacementPage(){
    if(!replacementPage_)return;QScopedValueRollback<bool> guard(replacementPageUpdating_,true);retireReplacementPage();
    replacementPageTree_.clear();replacementPageGeneration_=0;replacementPageOriginal_->clear();replacementPageTarget_->clear();replacementPageConsent_->setChecked(false);replacementPageStatus_->setText(tr("尚未复核"));
}
void MainWindow::openReplacementPage(){
    if(!hasRepo_||active_||!replacementPage_||pages_->currentWidget()==replacementPage_)return;
    leavePreview();clearReplacementPage();replacementPageTree_=repo_.tree_id();replacementPageGeneration_=generation_;{QSignalBlocker b(replacementPageOriginal_);replacementPageOriginal_->setText(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_);}replacementPageStatus_->setText(tr("请选择双方完整对象并明确同意私有复核。"));
    pages_->setCurrentWidget(replacementPage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(replacementPageNav_,0,6);updateReplacementPage();
}
bool MainWindow::replacementPageCurrent()const{
    if(!replacementPage_||pages_->currentWidget()!=replacementPage_||!hasRepo_||!core_.ready()||active_||pending_||replacementPagePending_||!replacementPageResult_||replacementPageTree_.empty()||replacementPageTree_!=repo_.tree_id()||replacementPageGeneration_!=generation_)return false;
    const auto &v=*replacementPageResult_;return v.has_selection()&&v.selection().tree_id()==replacementPageTree_&&qs(v.selection().original_oid())==replacementPageOriginal_->text()&&qs(v.selection().replacement_oid())==replacementPageTarget_->text()&&v.source_unchanged()&&!v.source_execution_allowed();
}
void MainWindow::updateReplacementPage(){
    if(!replacementPage_||replacementPageUpdating_)return;QScopedValueRollback<bool> guard(replacementPageUpdating_,true);replacementPageNav_->setEnabled(hasRepo_&&!active_);
    const bool visible=pages_->currentWidget()==replacementPage_;const bool scoped=visible&&hasRepo_&&core_.ready()&&!replacementPageTree_.empty()&&replacementPageTree_==repo_.tree_id()&&replacementPageGeneration_==generation_;
    if(visible&&!scoped){clearReplacementPage();replacementPageStatus_->setText(tr("仓库或查询范围变化；旧计划作废，请重新打开。"));}
    const bool idle=scoped&&!active_&&!pending_&&!replacementPagePending_;
    const bool ready=replacementPageCurrent()&&replacementPageResult_->status()=="private_ready"&&replacementPageOfferRequest_&&replacementPageResult_->plan_id().size()==32;
    const bool exact=queryPageOid(utf8(replacementPageOriginal_->text()),repo_.object_format())&&queryPageOid(utf8(replacementPageTarget_->text()),repo_.object_format());
    replacementPageOriginal_->setEnabled(idle);replacementPageTarget_->setEnabled(idle);replacementPageConsent_->setEnabled(idle&&exact);
    replacementPagePlan_->setEnabled(idle&&exact&&replacementPageConsent_->isChecked()&&!ready);
    replacementPageConfirm_->setEnabled(idle&&ready&&replacementPageConsent_->isChecked());replacementPageInventory_->setEnabled(idle);
    if(visible&&hasRepo_&&!active_&&!pending_&&!replacementPagePending_)setStatus(replacementPageStatus_->text());
}
void MainWindow::submitReplacementPage(bool confirm){
    updateReplacementPage();if(confirm?!replacementPageConfirm_->isEnabled():!replacementPagePlan_->isEnabled())return;
    gitdock::v1::Request req;auto *q=req.mutable_replacement_private();q->set_tree_id(replacementPageTree_);q->set_original_oid(utf8(replacementPageOriginal_->text()));q->set_replacement_oid(utf8(replacementPageTarget_->text()));q->set_explicitly_private_only(true);q->set_prepare_only(!confirm);
    if(confirm){
        // Retire the UI capability synchronously before queue or a second
        // click; the backend consumes exactly this token on next generation.
        replacementPageExpected_=replacementPageResult_;q->set_expected_plan_id(replacementPageExpected_->plan_id());replacementPageOfferRequest_=0;replacementPageResult_.reset();
        replacementPageConfirm_->setEnabled(false);{QSignalBlocker b(replacementPageConsent_);replacementPageConsent_->setChecked(false);}
    }else{retireReplacementPage();if(!hasRepo_||pages_->currentWidget()!=replacementPage_)return;}
    replacementPageFacts_->setRowCount(0);replacementPagePending_=*q;replacementPageGeneration_=generation_+1;replacementPageStatus_->setText(confirm?tr("正在核验一次性私有映射…"):tr("正在准备原始对象及引用复核…"));
    Job job{Kind::ReplacementPrivate,std::move(req)};job.replacementWorkbench=true;queue(std::move(job));
}
void MainWindow::completeReplacementPage(const Job &job,const gitdock::v1::Response &r,bool current){
    using namespace gitdock::v1;const auto &q=job.request.replacement_private();
    const bool token=r.has_replacement_private()&&r.replacement_private().status()=="private_ready"&&r.replacement_private().plan_id().size()==32&&r.generation()==job.request.generation();
    const bool scoped=current&&replacementPagePending_&&replacementPagePending_->SerializeAsString()==q.SerializeAsString()&&hasRepo_&&core_.ready()&&pages_->currentWidget()==replacementPage_&&replacementPageTree_==repo_.tree_id()&&q.tree_id()==replacementPageTree_&&replacementPageGeneration_==generation_&&job.request.generation()==generation_&&qs(q.original_oid())==replacementPageOriginal_->text()&&qs(q.replacement_oid())==replacementPageTarget_->text();
    if(!scoped){if(token&&!active_&&!pending_)retireScopedReadReceipt(r.request_id());if(pages_->currentWidget()==replacementPage_){replacementPagePending_.reset();replacementPageExpected_.reset();replacementPageStatus_->setText(tr("旧查询已失效；不会执行或保留旧计划。"));updateReplacementPage();}else if(!active_&&!pending_&&(status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))setStatus(tr("旧私有复核已结束；未保留结果。"));return;}
    const auto expected=std::move(replacementPageExpected_);replacementPageExpected_.reset();replacementPagePending_.reset();
    auto fail=[&](const QString &text){if(token&&!active_&&!pending_)retireScopedReadReceipt(r.request_id());replacementPageResult_.reset();replacementPageOfferRequest_=0;replacementPageFacts_->setRowCount(0);{const QSignalBlocker b(replacementPageConsent_);replacementPageConsent_->setChecked(false);}replacementPageStatus_->setText(text);updateReplacementPage();};
    if(r.has_failure()||!r.has_replacement_private()){fail(tr("来源或私有复核不可用、已变化或被拒绝；没有有效执行回执。不要重放。"));return;}
    const auto &v=r.replacement_private();const bool valid=v.has_selection()&&v.selection().SerializeAsString()==q.SerializeAsString()&&q.explicitly_private_only()&&v.source_unchanged()&&!v.source_execution_allowed()&&replacementDigest(v.source_snapshot_sha256())&&replacementRawProof(v.original_type(),v.original_raw_sha256(),v.original_bytes())&&replacementRawProof(v.replacement_type(),v.replacement_raw_sha256(),v.replacement_bytes())&&v.original_objects_verified()==(!v.original_type().empty()&&!v.replacement_type().empty())&&(v.occupied_target_oid().empty()||queryPageOid(v.occupied_target_oid(),repo_.object_format()));
    const bool emptyEffects=!v.private_native_ref_verified()&&v.private_ref().empty()&&v.private_ref_target().empty()&&!v.one_shot_consumed();
    const bool clear=v.original_objects_verified()&&v.original_type()==v.replacement_type()&&v.existing_mapping_count()==0&&v.occupied_target_oid().empty()&&!v.cycle_risk();
    const auto refusalStatus=!v.original_objects_verified()?"missing":v.original_type()!=v.replacement_type()?"type_mismatch":!v.occupied_target_oid().empty()?"occupied":v.cycle_risk()?"cycle":v.existing_mapping_count()?"existing_mappings":"";
    const bool ready=valid&&q.prepare_only()&&q.expected_plan_id().empty()&&v.status()=="private_ready"&&v.plan_id().size()==32&&emptyEffects&&clear&&replacementPageConsent_->isChecked();
    const bool refusal=valid&&q.prepare_only()&&q.expected_plan_id().empty()&&!std::string(refusalStatus).empty()&&v.status()==refusalStatus&&v.plan_id().empty()&&emptyEffects;
    const bool positive=valid&&!q.prepare_only()&&expected&&q.expected_plan_id().size()==32&&v.plan_id()==q.expected_plan_id()&&v.plan_id()==expected->plan_id()&&v.status()=="private_only"&&v.one_shot_consumed()&&v.private_native_ref_verified()&&clear&&v.private_ref()=="refs/replace/"+q.original_oid()&&v.private_ref_target()==q.replacement_oid()&&v.source_snapshot_sha256()==expected->source_snapshot_sha256()&&v.original_type()==expected->original_type()&&v.replacement_type()==expected->replacement_type()&&v.original_raw_sha256()==expected->original_raw_sha256()&&v.replacement_raw_sha256()==expected->replacement_raw_sha256()&&v.original_bytes()==expected->original_bytes()&&v.replacement_bytes()==expected->replacement_bytes();
    if(!ready&&!refusal&&!positive){fail(tr("回执与固定计划不匹配；没有有效执行授权或成功证明。"));return;}
    replacementPageResult_=v;
    if(ready)replacementPageOfferRequest_=r.request_id();
    else{replacementPageResult_->clear_plan_id();replacementPageResult_->mutable_selection()->clear_expected_plan_id();const QSignalBlocker b(replacementPageConsent_);replacementPageConsent_->setChecked(false);}
    replacementPageFacts_->setRowCount(0);
    auto add=[&](const QString &a,const QString &b,const QString &c){const int n=replacementPageFacts_->rowCount();replacementPageFacts_->insertRow(n);for(int j=0;j<3;++j){auto *item=new QTableWidgetItem(QStringList{a,b,c}[j]);item->setToolTip(item->text());replacementPageFacts_->setItem(n,j,item);}};
    add(tr("原对象"),qs(q.original_oid()),v.original_type().empty()?tr("缺失"):qs(v.original_type()));
    add(tr("原始内容"),v.original_type().empty()?tr("未核验"):tr("%1 B · SHA-256 %2").arg(v.original_bytes()).arg(qs(v.original_raw_sha256())),v.original_type().empty()?tr("未知"):tr("已核验"));
    add(tr("替代对象"),qs(q.replacement_oid()),v.replacement_type().empty()?tr("缺失"):qs(v.replacement_type()));
    add(tr("替代内容"),v.replacement_type().empty()?tr("未核验"):tr("%1 B · SHA-256 %2").arg(v.replacement_bytes()).arg(qs(v.replacement_raw_sha256())),v.replacement_type().empty()?tr("未知"):tr("已核验"));
    add(tr("现有映射"),QString::number(v.existing_mapping_count()),v.occupied_target_oid().empty()?tr("未占用所选原对象"):tr("已占用"));
    add(tr("循环风险"),v.cycle_risk()?tr("检测到风险"):tr("未检测到"),v.cycle_risk()?tr("拒绝"):tr("已核对"));
    add(tr("引用目标"),positive?qs(v.private_ref())+"\n"+qs(v.private_ref_target()):ready?qs("refs/replace/"+q.original_oid())+"\n"+qs(q.replacement_oid()):v.occupied_target_oid().empty()?tr("无可执行目标"):qs(v.occupied_target_oid()),positive?tr("仅私有已回读"):ready?tr("尚未创建"):tr("拒绝"));
    add(tr("来源快照"),qs(v.source_snapshot_sha256()),tr("未改变"));
    replacementPageStatus_->setText(ready?tr("双方原始对象与来源已核验；尚未创建私有映射。仅可确认一次。"):positive?tr("私有映射已实际创建并回读；私有仓库已释放，来源完全未变。不会重放。"):v.status()=="occupied"?tr("已有选定映射；禁止覆盖。"):v.status()=="cycle"?tr("检测到循环风险；未创建映射。"):v.status()=="missing"?tr("对象缺失；未创建映射。"):v.status()=="type_mismatch"?tr("类型不一致；未创建映射。"):tr("存在其他映射；仅支持首次私有预演。"));
    replacementPageFacts_->resizeRowsToContents();updateReplacementPage();
}
