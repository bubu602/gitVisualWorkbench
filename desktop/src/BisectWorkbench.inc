// GD064 independent session-local read-only draft. Never starts native bisect,
// checks out, executes tests, or persists a claim of external test results.
namespace {
// Grow actual single-line judgment cells and header text to their own styled metrics.
// Full SHA1 OIDs remain visible; a larger SHA256 range may scroll normally.
void fitBisectWorkbenchRows(QTableWidget *rows){
    if(!rows)return;
    auto *header=rows->horizontalHeader();
    int lastWidth=header->fontMetrics().horizontalAdvance(header->model()->headerData(1,Qt::Horizontal).toString())+24;
    for(int row=0;row<rows->rowCount();++row)if(auto *cell=rows->item(row,1))lastWidth=std::max(lastWidth,rows->fontMetrics().horizontalAdvance(cell->text())+24);
    if(header->sectionSize(1)!=lastWidth)header->resizeSection(1,lastWidth);
    const int headerHeight=std::max(30,header->fontMetrics().height()+16);
    if(header->minimumHeight()!=headerHeight)header->setMinimumHeight(headerHeight);
    for(int row=0;row<rows->rowCount();++row){
        int height=36;
        for(int col=0;col<2;++col)if(auto *cell=rows->item(row,col))height=std::max(height,QFontMetrics(col==0?cell->font():rows->font()).height()+16);
        if(rows->rowHeight(row)!=height)rows->setRowHeight(row,height);
    }
    int visibleHeight=std::max(headerHeight,header->sizeHint().height())+2*rows->frameWidth()+rows->horizontalScrollBar()->sizeHint().height()+2;
    for(int row=0;row<std::min(3,rows->rowCount());++row)visibleHeight+=rows->rowHeight(row);
    if(rows->minimumHeight()!=visibleHeight)rows->setMinimumHeight(visibleHeight);
}
class BisectWorkbenchSplitGeometry final:public QObject{
    QPointer<QSplitter> split_;int measured_=0;bool queued_=false;
    void schedule(){if(queued_)return;queued_=true;QTimer::singleShot(0,this,[this]{queued_=false;if(!split_||!split_->isVisible())return;const int available=split_->width()-split_->handleWidth();if(available>=720&&available!=measured_){measured_=available;const int left=std::clamp(available*38/100,320,available-400);split_->setSizes({left,available-left});}});}
public:
    explicit BisectWorkbenchSplitGeometry(const ReadOnlyQueryFrame &frame):QObject(frame.page),split_(frame.split){frame.page->installEventFilter(this);split_->installEventFilter(this);schedule();}
private:
    bool eventFilter(QObject *watched,QEvent *event)override{if(event->type()==QEvent::Resize||event->type()==QEvent::Show||event->type()==QEvent::LayoutRequest)schedule();return QObject::eventFilter(watched,event);}
};
}
void MainWindow::buildBisectWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("二分定位 · 判定草稿"),QStringLiteral("bisect · 不执行"));bisectWorkbenchPage_=f.page;f.page->setObjectName("bisectWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,6,6,6);pane->setSpacing(4);}f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.page->setStyleSheet(QStringLiteral(
        "QWidget#bisectWorkbench QLabel#section {font-size:15px;}"
        "QWidget#bisectWorkbench QLabel#info {padding:3px 4px;}"
        "QWidget#bisectWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;}"
        "QWidget#bisectWorkbench QPushButton {padding:4px 8px;}"
        "QWidget#bisectWorkbench QLineEdit {padding:3px 6px;}"
        "QWidget#bisectWorkbench QHeaderView::section {padding:3px 4px;}"
        "QWidget#bisectWorkbench QTableView::item {padding:2px;}"));
    f.conditions->addWidget(label(tr("已知正常 / 异常的完整提交"),"section"));bisectWorkbenchGood_=new QLineEdit;bisectWorkbenchGood_->setObjectName("bisectWorkbenchGood");bisectWorkbenchGood_->setPlaceholderText(tr("正常提交"));bisectWorkbenchGood_->setMaxLength(128);f.conditions->addWidget(bisectWorkbenchGood_);bisectWorkbenchBad_=new QLineEdit;bisectWorkbenchBad_->setObjectName("bisectWorkbenchBad");bisectWorkbenchBad_->setPlaceholderText(tr("异常提交"));bisectWorkbenchBad_->setMaxLength(128);f.conditions->addWidget(bisectWorkbenchBad_);
    bisectWorkbenchCandidate_=label(tr("未选定候选"),"info");bisectWorkbenchCandidate_->setObjectName("bisectWorkbenchCandidate");bisectWorkbenchCandidate_->setTextFormat(Qt::PlainText);bisectWorkbenchCandidate_->setWordWrap(true);bisectWorkbenchCandidate_->setTextInteractionFlags(Qt::TextSelectableByMouse);f.conditions->addWidget(bisectWorkbenchCandidate_);
    bisectWorkbenchStatus_=label(tr("仅计算私有草稿，未启动 Git 二分。"),"info");bisectWorkbenchStatus_->setObjectName("bisectWorkbenchStatus");bisectWorkbenchStatus_->setTextFormat(Qt::PlainText);bisectWorkbenchStatus_->setWordWrap(true);f.conditions->addWidget(bisectWorkbenchStatus_);auto *physical=label(tr("仅上次受信任打开的逻辑草稿；外部同路径替换及物理变化未核验。"),"info");physical->setObjectName("bisectWorkbenchPhysicalBoundary");physical->setWordWrap(true);f.conditions->addWidget(physical);f.conditions->addStretch();
    f.results->addWidget(label(tr("当前排查区间 · 已知标记与可能集合"),"section"));bisectWorkbenchRows_=new QTableWidget(0,2);bisectWorkbenchRows_->setObjectName("bisectWorkbenchRows");bisectWorkbenchRows_->setHorizontalHeaderLabels({tr("完整提交标识"),tr("当前判定")});bisectWorkbenchRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);bisectWorkbenchRows_->setSelectionMode(QAbstractItemView::NoSelection);bisectWorkbenchRows_->verticalHeader()->hide();bisectWorkbenchRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);bisectWorkbenchRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Fixed);bisectWorkbenchRows_->setWordWrap(false);bisectWorkbenchRows_->setTextElideMode(Qt::ElideNone);f.results->addWidget(bisectWorkbenchRows_,1);
    connect(bisectWorkbenchRows_->horizontalHeader(),&QHeaderView::sectionResized,bisectWorkbenchRows_,[rows=bisectWorkbenchRows_](int,int,int){QTimer::singleShot(0,rows,[rows]{fitBisectWorkbenchRows(rows);});});
    bisectWorkbenchGoodMark_=button(tr("独立验证正常"));bisectWorkbenchGoodMark_->setObjectName("bisectWorkbenchGoodMark");f.resultActions->addWidget(bisectWorkbenchGoodMark_);
    bisectWorkbenchBadMark_=button(tr("独立验证异常"));bisectWorkbenchBadMark_->setObjectName("bisectWorkbenchBadMark");f.resultActions->addWidget(bisectWorkbenchBadMark_);
    bisectWorkbenchSkip_=button(tr("跳过候选"));bisectWorkbenchSkip_->setObjectName("bisectWorkbenchSkip");f.resultActions->addWidget(bisectWorkbenchSkip_);f.resultActions->addStretch();
    auto *command=commandPreviewLabel(tr("仅 rev-list 私有只读计算 · 无测试 / 检出 / 持久恢复"),"bisectWorkbenchCommand");command->setWordWrap(false);auto *commandScroll=commandPreviewPane(command,"bisectWorkbenchCommandScroll");f.actions->addWidget(commandScroll,1);commandScroll->ensurePolished();command->ensurePolished();commandScroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);commandScroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+commandScroll->horizontalScrollBar()->sizeHint().height()+2);
    bisectWorkbenchClose_=button(tr("关闭页面"));bisectWorkbenchClose_->setObjectName("bisectWorkbenchClose");f.actions->addWidget(bisectWorkbenchClose_);bisectWorkbenchEnd_=button(tr("结束草稿"));bisectWorkbenchEnd_->setObjectName("bisectWorkbenchEnd");f.actions->addWidget(bisectWorkbenchEnd_);bisectWorkbenchRun_=button(tr("计算选定边界"),true);bisectWorkbenchRun_->setObjectName("bisectWorkbenchRun");f.actions->addWidget(bisectWorkbenchRun_);pages_->addWidget(f.page);new BisectWorkbenchSplitGeometry(f);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,bisectWorkbenchNav_,pages_,f.page);
    for(auto *edit:{bisectWorkbenchGood_,bisectWorkbenchBad_}){auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPixelSize(12);edit->setFont(font);edit->setMinimumWidth(0);edit->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);connect(edit,&QLineEdit::textChanged,this,[this,edit]{edit->setAccessibleDescription(edit->text());edit->setToolTip(QStringLiteral("<qt>")+edit->text().toHtmlEscaped()+QStringLiteral("</qt>"));invalidateBisectWorkbench();updateBisectWorkbench();});}
    connect(bisectWorkbenchRun_,&QPushButton::clicked,this,&MainWindow::submitBisectWorkbench);connect(bisectWorkbenchClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(bisectWorkbenchEnd_,&QPushButton::clicked,this,[this]{if(bisectWorkbenchEnd_->isEnabled()&&bisectWorkbenchCurrent()){invalidateBisectWorkbench();bisectWorkbenchStatus_->setText(tr("已结束内存草稿；没有 Git 会话或分支需要恢复。"));updateBisectWorkbench();}});
    connect(bisectWorkbenchGoodMark_,&QPushButton::clicked,this,[this]{markBisectWorkbench(1);});connect(bisectWorkbenchBadMark_,&QPushButton::clicked,this,[this]{markBisectWorkbench(2);});connect(bisectWorkbenchSkip_,&QPushButton::clicked,this,[this]{markBisectWorkbench(3);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{updateBisectWorkbench();});updateBisectWorkbench();
}
bool MainWindow::bisectWorkbenchScope() const{
    return bisectWorkbenchPage_&&hasRepo_&&!repo_.shallow()&&handshaken_&&core_.ready()&&!bisectWorkbenchTree_.empty()&&bisectWorkbenchTree_==repo_.tree_id()&&bisectWorkbenchRepo_==repo_.repo_id()&&bisectWorkbenchHead_==repo_.head_oid();
}
void MainWindow::openBisectWorkbench(){
    if(!hasRepo_||repo_.shallow()||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==bisectWorkbenchPage_||(active_&&!(bisectWorkbenchScope()&&bisectWorkbenchPending_&&active_->kind==Kind::BisectWorkbench&&active_->request.request_id()==bisectWorkbenchRequest_)))return;
    if(!bisectWorkbenchScope()){invalidateBisectWorkbench();bisectWorkbenchTree_=repo_.tree_id();bisectWorkbenchRepo_=repo_.repo_id();bisectWorkbenchHead_=repo_.head_oid();bisectWorkbenchGood_->clear();bisectWorkbenchBad_->clear();}
    leavePreview();pages_->setCurrentWidget(bisectWorkbenchPage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(bisectWorkbenchNav_,0,6);updateBisectWorkbench();
}
void MainWindow::invalidateBisectWorkbench(){
    if(!bisectWorkbenchPage_)return;
    const bool own=bisectWorkbenchPending_&&active_&&!pending_&&active_->kind==Kind::BisectWorkbench&&active_->request.request_id()==bisectWorkbenchRequest_&&active_->request.generation()==bisectWorkbenchGeneration_&&generation_==bisectWorkbenchGeneration_&&bisectWorkbenchSubmitted_&&active_->request.bisect_draft().SerializeAsString()==bisectWorkbenchSubmitted_->SerializeAsString();
    ++bisectWorkbenchEpoch_;bisectWorkbenchPending_=false;bisectWorkbenchResult_.reset();bisectWorkbenchSubmitted_.reset();bisectWorkbenchSubmittedEpoch_=bisectWorkbenchGeneration_=bisectWorkbenchRequest_=0;bisectWorkbenchRows_->setRowCount(0);fitBisectWorkbenchRows(bisectWorkbenchRows_);bisectWorkbenchCandidate_->setText(tr("未选定候选"));bisectWorkbenchStatus_->setText(tr("边界或上下文已变化；原草稿失效，需明确计算。"));
    if(own){++generation_;cancelActive();}
}
bool MainWindow::bisectWorkbenchCurrent() const{
    return bisectWorkbenchScope()&&!active_&&!pending_&&!bisectWorkbenchPending_&&bisectWorkbenchResult_&&bisectWorkbenchSubmitted_&&bisectWorkbenchSubmittedEpoch_==bisectWorkbenchEpoch_&&bisectWorkbenchGeneration_==generation_&&bisectWorkbenchResult_->tree_id()==bisectWorkbenchTree_&&bisectWorkbenchResult_->good_oid()==utf8(bisectWorkbenchGood_->text())&&bisectWorkbenchResult_->bad_oid()==utf8(bisectWorkbenchBad_->text());
}
void MainWindow::updateBisectWorkbench(){
    if(!bisectWorkbenchPage_)return;const bool visible=pages_->currentWidget()==bisectWorkbenchPage_,scope=bisectWorkbenchScope();
    if((bisectWorkbenchPending_||bisectWorkbenchResult_)&&(!scope||bisectWorkbenchGeneration_!=generation_||bisectWorkbenchSubmittedEpoch_!=bisectWorkbenchEpoch_||!bisectWorkbenchSubmitted_||bisectWorkbenchSubmitted_->good_oid()!=utf8(bisectWorkbenchGood_->text())||bisectWorkbenchSubmitted_->bad_oid()!=utf8(bisectWorkbenchBad_->text())))invalidateBisectWorkbench();
    const bool own=scope&&bisectWorkbenchPending_&&active_&&!pending_&&active_->kind==Kind::BisectWorkbench&&active_->request.request_id()==bisectWorkbenchRequest_&&active_->request.generation()==bisectWorkbenchGeneration_;
    const bool current=visible&&bisectWorkbenchCurrent();const bool mark=current&&bisectWorkbenchResult_->linear()&&bisectWorkbenchResult_->count()>1&&!bisectWorkbenchResult_->ambiguous()&&bisectWorkbenchResult_->range_oids_size()==int(bisectWorkbenchResult_->count());
    bisectWorkbenchNav_->setEnabled(hasRepo_&&!repo_.shallow()&&handshaken_&&core_.ready()&&!pending_&&(!active_||own));bisectWorkbenchGood_->setEnabled(visible&&scope);bisectWorkbenchBad_->setEnabled(visible&&scope);bisectWorkbenchRun_->setEnabled(visible&&scope&&!active_&&!pending_&&!current&&queryPageOid(utf8(bisectWorkbenchGood_->text()),repo_.object_format())&&queryPageOid(utf8(bisectWorkbenchBad_->text()),repo_.object_format())&&bisectWorkbenchGood_->text()!=bisectWorkbenchBad_->text());
    bisectWorkbenchClose_->setEnabled(visible);bisectWorkbenchEnd_->setEnabled(current);bisectWorkbenchGoodMark_->setEnabled(mark);bisectWorkbenchBadMark_->setEnabled(mark);bisectWorkbenchSkip_->setEnabled(mark&&bisectWorkbenchResult_->skipped_oids_size()<100);
    if(visible&&!scope)bisectWorkbenchStatus_->setText(tr("仓库上下文已改变；关闭后重新打开。"));if(visible&&!active_&&!pending_)setStatus(bisectWorkbenchStatus_->text());
}
void MainWindow::queueBisectWorkbench(const gitdock::v1::BisectDraftQuery &query){
    invalidateBisectWorkbench();bisectWorkbenchSubmitted_=query;bisectWorkbenchPending_=true;bisectWorkbenchGeneration_=generation_+1;bisectWorkbenchRequest_=id_+1;bisectWorkbenchSubmittedEpoch_=bisectWorkbenchEpoch_;
    {QSignalBlocker good(bisectWorkbenchGood_),bad(bisectWorkbenchBad_);bisectWorkbenchGood_->setText(qs(query.good_oid()));bisectWorkbenchBad_->setText(qs(query.bad_oid()));for(auto *edit:{bisectWorkbenchGood_,bisectWorkbenchBad_}){edit->setAccessibleDescription(edit->text());edit->setToolTip(QStringLiteral("<qt>")+edit->text().toHtmlEscaped()+QStringLiteral("</qt>"));}}
    bisectWorkbenchStatus_->setText(tr("计算当前私有草稿；关闭页面不会启动新序列。"));gitdock::v1::Request r;*r.mutable_bisect_draft()=query;queue({Kind::BisectWorkbench,std::move(r)});
}
void MainWindow::submitBisectWorkbench(){
    updateBisectWorkbench();if(!bisectWorkbenchRun_->isEnabled())return;gitdock::v1::BisectDraftQuery q;q.set_tree_id(bisectWorkbenchTree_);q.set_good_oid(utf8(bisectWorkbenchGood_->text()));q.set_bad_oid(utf8(bisectWorkbenchBad_->text()));queueBisectWorkbench(q);
}
void MainWindow::markBisectWorkbench(int mark){
    updateBisectWorkbench();if(mark<1||mark>3||!bisectWorkbenchCurrent()||pages_->currentWidget()!=bisectWorkbenchPage_||!(mark==1?bisectWorkbenchGoodMark_:mark==2?bisectWorkbenchBadMark_:bisectWorkbenchSkip_)->isEnabled())return;
    const auto &d=*bisectWorkbenchResult_;const auto &candidate=d.candidate_oid();const auto &range=d.range_oids();const auto ci=std::find(range.begin(),range.end(),candidate);if(ci==range.end()||candidate==d.bad_oid()||candidate==d.good_oid())return;
    gitdock::v1::BisectDraftQuery q;q.set_tree_id(bisectWorkbenchTree_);q.set_good_oid(mark==1?candidate:d.good_oid());q.set_bad_oid(mark==2?candidate:d.bad_oid());for(const auto &skip:d.skipped_oids()){const auto i=std::find(range.begin(),range.end(),skip);if(i==range.end()||i==ci)return;if(mark==3||(mark==1&&i>ci)||(mark==2&&i<ci))q.add_skipped_oids(skip);}if(mark==3)q.add_skipped_oids(candidate);
    queueBisectWorkbench(q);
}
void MainWindow::completeBisectWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!bisectWorkbenchPending_||job.request.request_id()!=bisectWorkbenchRequest_||job.request.generation()!=bisectWorkbenchGeneration_)return;
    const auto &q=job.request.bisect_draft();
    auto refuse=[this]{invalidateBisectWorkbench();bisectWorkbenchStatus_->setText(tr("草稿计算未完成或范围不一致；未记录判定，不启动 Git。"));updateBisectWorkbench();};
    if(!current||!r.has_bisect_draft()||!bisectWorkbenchScope()||bisectWorkbenchSubmittedEpoch_!=bisectWorkbenchEpoch_||bisectWorkbenchGeneration_!=generation_||!bisectWorkbenchSubmitted_||q.SerializeAsString()!=bisectWorkbenchSubmitted_->SerializeAsString()||q.good_oid()!=utf8(bisectWorkbenchGood_->text())||q.bad_oid()!=utf8(bisectWorkbenchBad_->text())){refuse();return;}
    const auto &d=r.bisect_draft();auto valid=[&](const std::string &id){return queryPageOid(id,repo_.object_format());};
    if(d.tree_id()!=q.tree_id()||d.good_oid()!=q.good_oid()||d.bad_oid()!=q.bad_oid()||d.explicitly_review_save_scope()||d.has_observed_raw_blockers()||d.has_observed_staged_blockers()||!valid(d.candidate_oid())||d.candidate_oid()==d.good_oid()||d.count()==0||d.count()>10000||(d.count()==1)!=(d.candidate_oid()==d.bad_oid()&&!d.ambiguous())||d.range_oids_size()>500||d.skipped_oids_size()>100||d.skipped_oids_size()!=q.skipped_oids_size()||!std::equal(d.skipped_oids().begin(),d.skipped_oids().end(),q.skipped_oids().begin())){refuse();return;}
    QSet<QString> ids,skipped;for(const auto &id:d.range_oids()){if(!valid(id)||id==d.good_oid()||ids.contains(qs(id))){refuse();return;}ids.insert(qs(id));}
    if((d.linear()&&d.count()<=500)!=(d.range_oids_size()>0)||(d.range_oids_size()&&(d.range_oids_size()!=int(d.count())||d.range_oids(d.range_oids_size()-1)!=d.bad_oid()||!ids.contains(qs(d.candidate_oid()))))){refuse();return;}
    for(const auto &id:d.skipped_oids()){if(!ids.contains(qs(id))||skipped.contains(qs(id))||id==d.bad_oid()||id==d.candidate_oid()){refuse();return;}skipped.insert(qs(id));}
    if(d.ambiguous()){if(!d.linear()||d.count()<2||d.candidate_oid()!=d.bad_oid()||d.possible_oids_size()!=d.range_oids_size()||skipped.size()!=int(d.count()-1)||!std::equal(d.possible_oids().begin(),d.possible_oids().end(),d.range_oids().begin())){refuse();return;}}else if(d.possible_oids_size()){refuse();return;}
    bisectWorkbenchPending_=false;bisectWorkbenchResult_=d;bisectWorkbenchRows_->setRowCount(d.range_oids_size()?d.range_oids_size():1);for(int i=0;i<bisectWorkbenchRows_->rowCount();++i){const auto id=qs(d.range_oids_size()?d.range_oids(i):d.candidate_oid());const auto state=d.ambiguous()?tr("可能异常（非唯一）"):id==qs(d.bad_oid())?tr("已知异常边界"):skipped.contains(id)?tr("已跳过"):id==qs(d.candidate_oid())?tr("待独立验证"):tr("尚未判定");auto *cell=new QTableWidgetItem(id);auto mono=QFontDatabase::systemFont(QFontDatabase::FixedFont);mono.setPixelSize(12);cell->setFont(mono);cell->setToolTip(QStringLiteral("<qt>")+id.toHtmlEscaped()+QStringLiteral("</qt>"));bisectWorkbenchRows_->setItem(i,0,cell);bisectWorkbenchRows_->setItem(i,1,new QTableWidgetItem(state));bisectWorkbenchRows_->setRowHeight(i,36);}fitBisectWorkbenchRows(bisectWorkbenchRows_);
    bisectWorkbenchCandidate_->setText(d.ambiguous()?tr("无法唯一定位；无当前待验证提交。"):d.count()==1?tr("仅剩已知异常边界：%1").arg(qs(d.bad_oid())):tr("建议独立验证：%1").arg(qs(d.candidate_oid())));
    bisectWorkbenchStatus_->setText(d.ambiguous()?tr("%1 个可能异常提交，不能归责某条。内存草稿，未启动 Git。").arg(d.count()):d.count()==1?tr("范围仅剩已知异常端点；结论取决于外部判定，未运行测试。"):tr("当前范围 %1 个提交；%2。仅内存草稿，未启动 Git。").arg(d.count()).arg(d.linear()&&d.range_oids_size()?tr("可以记录独立验证判定"):tr("仅展示候选，不开放判定")));updateBisectWorkbench();
}
