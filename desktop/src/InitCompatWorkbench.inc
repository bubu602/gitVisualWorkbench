// GD188: actual opened repository context plus fixed native catalog only.
// The initialization form receives the selected path, never a preflight or execution ticket.
namespace {
bool initCompatPathOkay(const QString &path){return QDir::isAbsolutePath(path)&&path.size()<=4096&&std::none_of(path.cbegin(),path.cend(),[](QChar c){return c.category()==QChar::Other_Control||c.category()==QChar::Other_Format;});}
void fitInitCompatRows(QTableWidget *rows){
    if(!rows)return;rows->resizeRowsToContents();int needed=rows->horizontalHeader()->sizeHint().height()+2*rows->frameWidth()+rows->horizontalScrollBar()->sizeHint().height()+2;
    for(int row=0;row<rows->rowCount();++row){
        const int base=std::max(28,rows->rowHeight(row));if(rows->rowHeight(row)!=base)rows->setRowHeight(row,base);int extra=0;
        for(int col=0;col<rows->columnCount();++col){auto *cell=rows->item(row,col);if(!cell)continue;const auto rect=rows->visualItemRect(cell);if(!rect.isValid())continue;
            QStyleOptionViewItem opt;opt.initFrom(rows);opt.rect=rect;opt.widget=rows;opt.font=rows->font();opt.fontMetrics=rows->fontMetrics();opt.index=rows->model()->index(row,col);opt.text=cell->text();opt.features=QStyleOptionViewItem::HasDisplay|QStyleOptionViewItem::WrapText;opt.textElideMode=Qt::ElideNone;
            const auto area=rows->style()->subElementRect(QStyle::SE_ItemViewItemText,&opt,rows);if(area.width()<=0)continue;
            QTextLayout layout(opt.text,opt.font);QTextOption option;option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);layout.setTextOption(option);layout.beginLayout();qreal height=0;
            while(true){auto line=layout.createLine();if(!line.isValid())break;line.setLineWidth(area.width());height+=line.height();}layout.endLayout();extra=std::max(extra,int(height)+2-area.height());}
        if(extra>0)rows->setRowHeight(row,base+extra);needed+=rows->rowHeight(row);}
    needed=std::min(220,needed);if(rows->minimumHeight()!=needed)rows->setMinimumHeight(needed);
}
}
void MainWindow::buildInitCompatWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("初始化兼容入口"),QStringLiteral("init-db → init · 只读"));initCompatPage_=f.page;f.page->setObjectName("initCompatWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,6,6,6);pane->setSpacing(4);}f.resultActions->setSpacing(4);f.actions->setSpacing(4);f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({440,460});
    f.conditions->addWidget(label(tr("当前所选仓库路径"),"section"));initCompatRootView_=new QPlainTextEdit;initCompatRootView_->setObjectName("initCompatRoot");initCompatRootView_->setReadOnly(true);initCompatRootView_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);auto font=initCompatRootView_->font();font.setPixelSize(12);initCompatRootView_->setFont(font);initCompatRootView_->setFixedHeight(64);f.conditions->addWidget(initCompatRootView_);
    f.conditions->addWidget(label(tr("关系说明：旧名称 init-db 指向标准初始化流程；不执行内部助手。"),"info"));
    initCompatStatus_=label(tr("需明确读取当前仓库上下文。"),"info");initCompatStatus_->setTextFormat(Qt::PlainText);initCompatStatus_->setWordWrap(true);initCompatStatus_->setObjectName("initCompatStatus");f.conditions->addWidget(initCompatStatus_);f.conditions->addStretch();
    f.results->addWidget(label(tr("实际目录与参数转交观察"),"section"));initCompatRows_=new QTableWidget(0,2);initCompatRows_->setObjectName("initCompatRows");initCompatRows_->setHorizontalHeaderLabels({tr("项目"),tr("结果")});initCompatRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);initCompatRows_->setSelectionMode(QAbstractItemView::NoSelection);initCompatRows_->verticalHeader()->hide();initCompatRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);initCompatRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);initCompatRows_->setWordWrap(true);initCompatRows_->setTextElideMode(Qt::ElideNone);f.results->addWidget(initCompatRows_,1);connect(initCompatRows_->horizontalHeader(),&QHeaderView::sectionResized,initCompatRows_,[rows=initCompatRows_]{QTimer::singleShot(0,rows,[rows]{fitInitCompatRows(rows);});});
    f.results->addWidget(label(tr("仅预填标准表单的路径；分支、对象格式及裸库选项保持标准默认值。已打开仓库不重复初始化。"),"info"));
    initCompatLog_=button(tr("操作日志（本次查询）"));initCompatLog_->setObjectName("initCompatLog");f.resultActions->addWidget(initCompatLog_);f.resultActions->addStretch();
    initCompatExisting_=button(tr("查看现有仓库"));initCompatExisting_->setObjectName("initCompatExisting");f.resultActions->addWidget(initCompatExisting_);
    initCompatForm_=button(tr("打开初始化页（只预填）"));initCompatForm_->setObjectName("initCompatForm");f.resultActions->addWidget(initCompatForm_);
    f.actions->addWidget(commandPreviewPane(commandPreviewLabel(tr("固定目录能力观察 · 标准入口 · 不创建或覆盖"),"initCompatCommand"),"initCompatCommandScroll"),1);
    initCompatClose_=button(tr("返回历史"));initCompatClose_->setObjectName("initCompatClose");f.actions->addWidget(initCompatClose_);initCompatRun_=button(tr("查看诊断"),true);initCompatRun_->setObjectName("initCompatRun");f.actions->addWidget(initCompatRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,initCompatNav_,pages_,f.page);
    connect(initCompatRun_,&QPushButton::clicked,this,&MainWindow::submitInitCompatWorkbench);
    connect(initCompatClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(initCompatForm_,&QPushButton::clicked,this,[this]{if(initCompatCurrent()&&initCompatPathOkay(qs(initCompatRoot_)))showInitFormWithDirectory(qs(initCompatRoot_));});
    connect(initCompatExisting_,&QPushButton::clicked,this,[this]{if(initCompatCurrent())showRepositoryOverview();});
    connect(initCompatLog_,&QPushButton::clicked,this,[this]{const auto exact=initCompatRecord();if(exact)core_.taskAudit().showDialog(this,{}, {},&*exact,[this,selected=*exact]{const auto now=initCompatRecord();return now&&now->id==selected.id&&now->repository==selected.repository&&now->tree==selected.tree&&now->request==selected.request&&now->generation==selected.generation&&now->action==selected.action&&now->state==selected.state&&now->started==selected.started&&now->finished==selected.finished&&now->error==selected.error;});});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool visible=pages_->currentWidget()==initCompatPage_;if(initCompatVisible_&&!visible){invalidateInitCompatWorkbench();initCompatRootView_->clear();initCompatRootView_->setAccessibleDescription({});}initCompatVisible_=visible;updateInitCompatWorkbench();});updateInitCompatWorkbench();
}
void MainWindow::openInitCompatWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==initCompatPage_)return;
    leavePreview();invalidateInitCompatWorkbench();initCompatTree_=repo_.tree_id();initCompatRepo_=repo_.repo_id();initCompatRoot_=repo_.root();initCompatHead_=repo_.head_oid();initCompatBare_=repo_.bare();
    initCompatRootView_->setPlainText(visiblePath(qs(initCompatRoot_)));initCompatRootView_->setAccessibleDescription(qs(initCompatRoot_));pages_->setCurrentWidget(initCompatPage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(initCompatNav_,0,6);updateInitCompatWorkbench();
}
void MainWindow::invalidateInitCompatWorkbench(){
    if(!initCompatPage_)return;
    const bool own=initCompatPending_&&active_&&!pending_&&active_->kind==Kind::InitCompatWorkbench&&active_->request.request_id()==initCompatRequest_&&active_->request.generation()==initCompatGeneration_&&generation_==initCompatGeneration_&&active_->request.component_diagnostic().screen()==188&&active_->request.component_diagnostic().tree_id()==initCompatTree_;
    ++initCompatEpoch_;initCompatPending_=false;initCompatResult_.reset();initCompatAudit_.reset();initCompatSubmittedEpoch_=initCompatGeneration_=initCompatRequest_=0;
    initCompatRows_->setRowCount(0);fitInitCompatRows(initCompatRows_);initCompatStatus_->setText(tr("旧观察已失效；需明确重新读取。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::initCompatCurrent() const{
    return initCompatPage_&&hasRepo_&&handshaken_&&core_.ready()&&!active_&&!pending_&&!initCompatPending_&&pages_->currentWidget()==initCompatPage_&&initCompatTree_==repo_.tree_id()&&initCompatRepo_==repo_.repo_id()&&initCompatRoot_==repo_.root()&&initCompatHead_==repo_.head_oid()&&initCompatBare_==repo_.bare()&&initCompatRootView_->toPlainText()==visiblePath(qs(initCompatRoot_))&&initCompatRootView_->accessibleDescription()==qs(initCompatRoot_)&&initCompatResult_&&initCompatResult_->screen()==188&&initCompatResult_->context_verified()&&initCompatResult_->tree_id()==initCompatTree_&&initCompatGeneration_==generation_&&initCompatSubmittedEpoch_==initCompatEpoch_;
}
std::optional<TaskAudit::Record> MainWindow::initCompatRecord(){
    if(!initCompatCurrent()||!initCompatAudit_)return {};
    const auto &old=*initCompatAudit_;auto &audit=core_.taskAudit();if(!audit.fetchScopeMatches(initCompatTree_)||old.repository!=audit.currentRepository()||old.tree!=audit.currentTree())return {};
    int matches=0;std::optional<TaskAudit::Record> found;for(const auto &r:audit.records())if(r.repository==old.repository&&r.tree==old.tree&&r.request==old.request&&r.generation==old.generation&&r.action==old.action){++matches;if(r.id==old.id&&r.state==old.state&&r.error==old.error&&r.started==old.started&&r.finished==old.finished)found=r;}return matches==1?found:std::nullopt;
}
void MainWindow::updateInitCompatWorkbench(){
    if(!initCompatPage_)return;const bool visible=pages_->currentWidget()==initCompatPage_,scope=visible&&hasRepo_&&handshaken_&&core_.ready()&&!initCompatTree_.empty()&&initCompatTree_==repo_.tree_id()&&initCompatRepo_==repo_.repo_id()&&initCompatRoot_==repo_.root()&&initCompatHead_==repo_.head_oid()&&initCompatBare_==repo_.bare();
    if((initCompatPending_||initCompatResult_)&&(!scope||initCompatGeneration_!=generation_||initCompatSubmittedEpoch_!=initCompatEpoch_))invalidateInitCompatWorkbench();
    initCompatNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());initCompatRun_->setEnabled(scope&&!active_&&!pending_);initCompatForm_->setEnabled(initCompatCurrent()&&initCompatPathOkay(qs(initCompatRoot_)));initCompatExisting_->setEnabled(initCompatCurrent());initCompatLog_->setEnabled(initCompatRecord().has_value());initCompatClose_->setEnabled(visible);
    if(visible&&!scope){initCompatRootView_->clear();initCompatRootView_->setAccessibleDescription({});initCompatStatus_->setText(tr("仓库上下文已变化；返回历史后重新打开。"));}if(visible&&!active_&&!pending_)setStatus(initCompatStatus_->text());
}
void MainWindow::submitInitCompatWorkbench(){
    updateInitCompatWorkbench();if(!initCompatRun_->isEnabled())return;
    invalidateInitCompatWorkbench();initCompatPending_=true;initCompatGeneration_=generation_+1;initCompatRequest_=id_+1;initCompatSubmittedEpoch_=initCompatEpoch_;
    initCompatStatus_->setText(tr("正在核对固定组件目录与打开上下文；不执行初始化。"));
    gitdock::v1::Request r;auto *q=r.mutable_component_diagnostic();q->set_screen(188);q->set_tree_id(initCompatTree_);queue({Kind::InitCompatWorkbench,std::move(r)});
}
void MainWindow::completeInitCompatWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!initCompatPending_||job.request.request_id()!=initCompatRequest_||job.request.generation()!=initCompatGeneration_)return;
    const auto &q=job.request.component_diagnostic();
    if(!current||!r.has_component_diagnostic()||!hasRepo_||pages_->currentWidget()!=initCompatPage_||initCompatSubmittedEpoch_!=initCompatEpoch_||initCompatGeneration_!=generation_||initCompatTree_!=repo_.tree_id()||initCompatRepo_!=repo_.repo_id()||initCompatRoot_!=repo_.root()||initCompatHead_!=repo_.head_oid()||initCompatBare_!=repo_.bare()||q.screen()!=188||q.tree_id()!=initCompatTree_||!q.message_template().empty()){
        invalidateInitCompatWorkbench();updateInitCompatWorkbench();return;}
    const auto &v=r.component_diagnostic();const auto catalog=qs(v.catalog_state()),branch=qs(v.display_branch());
    if(v.screen()!=188||!v.context_verified()||v.tree_id()!=initCompatTree_||v.detached()!=repo_.head_ref().empty()||v.unborn()!=repo_.head_oid().empty()||v.config_state()!="not_observed"||v.cache_timeout_known()||v.cache_timeout_seconds()!=0||!v.message_preview().empty()||v.source_hidden()||v.missing_placeholder()||branch.size()>256||std::any_of(branch.cbegin(),branch.cend(),[](QChar c){return c.category()==QChar::Other_Control||c.category()==QChar::Other_Format;})||(catalog!="builtin_listed"&&catalog!="catalog_listed"&&catalog!="not_listed"&&catalog!="probe_failed")){
        invalidateInitCompatWorkbench();initCompatStatus_->setText(tr("组件回应不一致；禁止复用旧上下文。"));updateInitCompatWorkbench();return;}
    initCompatPending_=false;initCompatResult_=v;
    const auto catalogLabel=catalog=="builtin_listed"?tr("内建目录列出 init-db"):catalog=="catalog_listed"?tr("命令目录列出 init-db"):catalog=="probe_failed"?tr("目录检测失败"):tr("目录未列出（不代表不存在）");
    const QStringList names{tr("旧名称"),tr("仓库类型"),tr("分支观察"),tr("转交")};
    const QStringList values{catalogLabel,initCompatBare_?tr("已打开裸仓库"):tr("已打开工作树"),v.detached()?tr("分离 HEAD"):branch.isEmpty()?tr("未知或隐藏"):branch,tr("仅路径；不创建仓库")};
    initCompatRows_->setRowCount(names.size());for(int i=0;i<names.size();++i)for(int j=0;j<2;++j){auto *cell=new QTableWidgetItem(j?values.at(i):names.at(i));cell->setToolTip(cell->text().toHtmlEscaped());initCompatRows_->setItem(i,j,cell);}fitInitCompatRows(initCompatRows_);
    auto &audit=core_.taskAudit();int matches=0;if(audit.fetchScopeMatches(initCompatTree_))for(const auto &record:audit.records())if(record.request==initCompatRequest_&&record.generation==initCompatGeneration_&&record.action==gitdock::v1::Request::kComponentDiagnostic&&record.repository==audit.currentRepository()&&record.tree==audit.currentTree()){
        ++matches;if(!record.id.isEmpty()&&record.state==TaskAudit::Completed&&record.finished>=record.started)initCompatAudit_=record;}
    if(matches!=1)initCompatAudit_.reset();initCompatStatus_->setText(tr("已核对打开时仓库及组件目录；不重复初始化。标准表单须另行明确操作。"));updateInitCompatWorkbench();
}
