// GD199: actual bounded native catalog observation + current Qt locale.
// Never load a repository translation, inspect process variables or execute
// sh-i18n. The fixed source-message probe is not a Git error or parent task.
namespace {
constexpr auto scriptLocaleProbeSource="缺少翻译时保留原始消息 [GD199-FALLBACK]";
QString boundedLocaleName(const QString &name){
    static const QRegularExpression safe(QStringLiteral("^[A-Za-z0-9_-]{1,64}\\z"));
    return safe.match(name).hasMatch()?name:QStringLiteral("[未观察]");
}
void fitScriptLocaleRows(QTableWidget *table){
    if(!table)return;
    table->resizeRowsToContents();
    int rowsHeight=0;
    for(int i=0;i<table->rowCount();++i){
        const int height=std::max(34,table->rowHeight(i));
        if(table->rowHeight(i)!=height)table->setRowHeight(i,height);
        rowsHeight+=height;
    }
    const int needed=table->horizontalHeader()->sizeHint().height()+rowsHeight+2*table->frameWidth()+table->horizontalScrollBar()->sizeHint().height()+2;
    if(table->minimumHeight()!=needed)table->setMinimumHeight(needed);
}
}
QStringList MainWindow::scriptLocaleObservation() const{
    const auto locale=QLocale();
    const auto system=boundedLocaleName(QLocale::system().name()),effective=boundedLocaleName(locale.name());
    QStringList chain;const auto names=locale.uiLanguages();
    for(int i=0;i<qMin(8,int(names.size()));++i)chain<<boundedLocaleName(names.at(i));
    if(names.size()>8)chain<<tr("其余未列出");
    const auto source=QString::fromUtf8(scriptLocaleProbeSource);
    const auto actual=QCoreApplication::translate("GitDockScriptLocaleProbe",scriptLocaleProbeSource);
    const bool safe=!actual.isEmpty()&&actual.size()<=512&&std::none_of(actual.cbegin(),actual.cend(),[](QChar c){return c.category()==QChar::Other_Control||c.category()==QChar::Other_Format;});
    return {system,effective,chain.isEmpty()?tr("无已报告候选"):chain.join(QStringLiteral(" → ")),safe?actual:source,
            !safe?QStringLiteral("unavailable"):actual==source?QStringLiteral("source"):QStringLiteral("translated")};
}
void MainWindow::buildScriptLocaleWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("脚本语言环境"),QStringLiteral("sh-i18n · fixed catalog / Qt locale"));scriptLocalePage_=f.page;f.page->setObjectName("scriptLocaleWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);
    for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,6,6,6);pane->setSpacing(4);}
    f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.page->setStyleSheet(QStringLiteral(
        "QWidget#scriptLocaleWorkbench QLabel#section {font-size:15px;}"
        "QWidget#scriptLocaleWorkbench QLabel#info, QWidget#scriptLocaleWorkbench QLabel#scriptLocaleDetails, QWidget#scriptLocaleWorkbench QLabel#scriptLocaleStatus {padding:3px 4px;}"
        "QWidget#scriptLocaleWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;}"
        "QWidget#scriptLocaleWorkbench QPushButton {padding:4px 8px;}"
        "QWidget#scriptLocaleWorkbench QHeaderView::section {padding:3px 4px;}"
        "QWidget#scriptLocaleWorkbench QTableView::item {padding:2px;}"));
    f.conditions->addWidget(label(tr("调用信息 / 组件详情"),"section"));
    scriptLocaleDetails_=label(tr("尚未明确读取当前环境。"),"info");scriptLocaleDetails_->setTextFormat(Qt::PlainText);scriptLocaleDetails_->setWordWrap(true);scriptLocaleDetails_->setObjectName("scriptLocaleDetails");f.conditions->addWidget(scriptLocaleDetails_);
    f.conditions->addWidget(label(tr("组件关系：shell script → sh-i18n（关系说明，不执行）。Git 脚本有效语言和父任务未采集；不载入仓库翻译资源、不读取任意环境变量。"),"info"));
    scriptLocaleStatus_=label(tr("需要明确读取；脚本状态未知。"),"info");scriptLocaleStatus_->setTextFormat(Qt::PlainText);scriptLocaleStatus_->setWordWrap(true);scriptLocaleStatus_->setObjectName("scriptLocaleStatus");f.conditions->addWidget(scriptLocaleStatus_);f.conditions->addStretch();
    f.results->addWidget(label(tr("消息选择 · 当前实际观察与回退"),"section"));
    scriptLocaleRows_=new QTableWidget(0,3,f.results->parentWidget());scriptLocaleRows_->setObjectName("scriptLocaleRows");scriptLocaleRows_->setHorizontalHeaderLabels({tr("步骤"),tr("来源 / 观察"),tr("结果")});scriptLocaleRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);scriptLocaleRows_->setSelectionMode(QAbstractItemView::NoSelection);scriptLocaleRows_->verticalHeader()->hide();scriptLocaleRows_->setWordWrap(true);scriptLocaleRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);scriptLocaleRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);scriptLocaleRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::ResizeToContents);scriptLocaleRows_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);scriptLocaleRows_->ensurePolished();scriptLocaleRows_->horizontalHeader()->ensurePolished();scriptLocaleRows_->setTextElideMode(Qt::ElideNone);f.results->addWidget(scriptLocaleRows_,1);
    connect(scriptLocaleRows_->horizontalHeader(),&QHeaderView::sectionResized,scriptLocaleRows_,[table=scriptLocaleRows_]{QTimer::singleShot(0,table,[table]{fitScriptLocaleRows(table);});});
    f.results->addWidget(label(tr("固定翻译缺失探针 · 非 Git 原始错误"),"section"));scriptLocaleFallback_=new QPlainTextEdit(f.results->parentWidget());scriptLocaleFallback_->setObjectName("scriptLocaleFallback");scriptLocaleFallback_->setReadOnly(true);scriptLocaleFallback_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);scriptLocaleFallback_->ensurePolished();scriptLocaleFallback_->setFixedHeight(3*scriptLocaleFallback_->fontMetrics().lineSpacing()+int(2*scriptLocaleFallback_->document()->documentMargin())+2*scriptLocaleFallback_->frameWidth()+8);f.results->addWidget(scriptLocaleFallback_);
    scriptLocaleLog_=button(tr("操作日志（本次查询）"));scriptLocaleLog_->setObjectName("scriptLocaleLog");f.resultActions->addWidget(scriptLocaleLog_);f.resultActions->addStretch();
    scriptLocaleEnvironment_=button(tr("查看环境信息"));scriptLocaleEnvironment_->setObjectName("scriptLocaleEnvironment");f.resultActions->addWidget(scriptLocaleEnvironment_);
    auto *command=commandPreviewLabel(tr("固定命令目录观察 · Qt 语言与源消息 · 不运行内部助手"),"scriptLocaleCommand");command->setWordWrap(false);
    auto *commandScroll=commandPreviewPane(command,"scriptLocaleCommandScroll");f.actions->addWidget(commandScroll,1);commandScroll->ensurePolished();command->ensurePolished();commandScroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);
    commandScroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+commandScroll->horizontalScrollBar()->sizeHint().height()+2);
    scriptLocaleClose_=button(tr("返回历史"));scriptLocaleClose_->setObjectName("scriptLocaleClose");f.actions->addWidget(scriptLocaleClose_);
    scriptLocaleRun_=button(tr("读取语言环境"),true);scriptLocaleRun_->setObjectName("scriptLocaleRun");f.actions->addWidget(scriptLocaleRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,scriptLocaleNav_,pages_,f.page);
    connect(scriptLocaleRun_,&QPushButton::clicked,this,&MainWindow::submitScriptLocaleWorkbench);
    connect(scriptLocaleClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(scriptLocaleEnvironment_,&QPushButton::clicked,this,[this]{if(scriptLocaleWorkbenchCurrent())showEnvironment();});
    connect(scriptLocaleLog_,&QPushButton::clicked,this,[this]{const auto exact=scriptLocaleRecord();if(exact)core_.taskAudit().showDialog(this,{}, {},&*exact,[this,selected=*exact]{const auto now=scriptLocaleRecord();return now&&now->id==selected.id&&now->request==selected.request&&now->generation==selected.generation&&now->repository==selected.repository&&now->tree==selected.tree&&now->action==selected.action&&now->state==selected.state&&now->error==selected.error&&now->started==selected.started&&now->finished==selected.finished;});});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==scriptLocalePage_;if(scriptLocaleVisible_&&!now)invalidateScriptLocaleWorkbench();scriptLocaleVisible_=now;updateScriptLocaleWorkbench();});
    auto *observe=new QTimer(f.page);observe->setInterval(250);connect(observe,&QTimer::timeout,this,[this]{if(scriptLocaleVisible_&&(scriptLocalePending_||scriptLocaleResult_)&&scriptLocaleSnapshot_!=scriptLocaleObservation())updateScriptLocaleWorkbench();});observe->start();
    updateScriptLocaleWorkbench();
}
void MainWindow::openScriptLocaleWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==scriptLocalePage_)return;
    leavePreview();invalidateScriptLocaleWorkbench();scriptLocaleTree_=repo_.tree_id();scriptLocaleRepo_=repo_.repo_id();scriptLocaleHead_=repo_.head_oid();
    pages_->setCurrentWidget(scriptLocalePage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(scriptLocaleNav_,0,6);updateScriptLocaleWorkbench();
}
void MainWindow::invalidateScriptLocaleWorkbench(){
    if(!scriptLocalePage_)return;
    const bool own=scriptLocalePending_&&active_&&!pending_&&active_->kind==Kind::ScriptLocaleWorkbench&&active_->request.request_id()==scriptLocaleRequest_&&active_->request.generation()==scriptLocaleGeneration_&&generation_==scriptLocaleGeneration_&&active_->request.component_diagnostic().screen()==199&&active_->request.component_diagnostic().tree_id()==scriptLocaleTree_;
    ++scriptLocaleEpoch_;scriptLocalePending_=false;scriptLocaleResult_.reset();scriptLocaleAudit_.reset();scriptLocaleSnapshot_.clear();scriptLocaleSubmittedEpoch_=scriptLocaleGeneration_=scriptLocaleRequest_=0;
    scriptLocaleRows_->setRowCount(0);fitScriptLocaleRows(scriptLocaleRows_);scriptLocaleFallback_->clear();scriptLocaleFallback_->setAccessibleDescription({});scriptLocaleDetails_->setText(tr("尚无已核对的语言观察；Git 脚本有效语言未知。"));scriptLocaleStatus_->setText(tr("旧观察已失效；需要明确重新读取。"));
    if(own){++generation_;cancelActive();}
}
bool MainWindow::scriptLocaleWorkbenchCurrent() const{
    return scriptLocalePage_&&hasRepo_&&handshaken_&&core_.ready()&&!active_&&!pending_&&!scriptLocalePending_&&pages_->currentWidget()==scriptLocalePage_&&scriptLocaleTree_==repo_.tree_id()&&scriptLocaleRepo_==repo_.repo_id()&&scriptLocaleHead_==repo_.head_oid()&&scriptLocaleResult_&&scriptLocaleResult_->screen()==199&&scriptLocaleResult_->context_verified()&&scriptLocaleResult_->tree_id()==scriptLocaleTree_&&scriptLocaleGeneration_==generation_&&scriptLocaleSubmittedEpoch_==scriptLocaleEpoch_&&scriptLocaleSnapshot_==scriptLocaleObservation();
}
std::optional<TaskAudit::Record> MainWindow::scriptLocaleRecord(){
    if(!scriptLocaleWorkbenchCurrent()||!scriptLocaleAudit_)return {};
    const auto &old=*scriptLocaleAudit_;auto &audit=core_.taskAudit();if(!audit.fetchScopeMatches(scriptLocaleTree_)||old.repository!=audit.currentRepository()||old.tree!=audit.currentTree())return {};
    int matches=0;std::optional<TaskAudit::Record> found;
    for(const auto &r:audit.records())if(r.repository==old.repository&&r.tree==old.tree&&r.request==old.request&&r.generation==old.generation&&r.action==old.action){
        ++matches;if(r.id==old.id&&r.state==old.state&&r.error==old.error&&r.started==old.started&&r.finished==old.finished)found=r;
    }
    return matches==1?found:std::nullopt;
}
void MainWindow::updateScriptLocaleWorkbench(){
    if(!scriptLocalePage_)return;
    const bool visible=pages_->currentWidget()==scriptLocalePage_,scope=visible&&hasRepo_&&handshaken_&&core_.ready()&&!scriptLocaleTree_.empty()&&scriptLocaleTree_==repo_.tree_id()&&scriptLocaleRepo_==repo_.repo_id()&&scriptLocaleHead_==repo_.head_oid();
    if((scriptLocalePending_||scriptLocaleResult_)&&(!scope||scriptLocaleGeneration_!=generation_||scriptLocaleSubmittedEpoch_!=scriptLocaleEpoch_||scriptLocaleSnapshot_!=scriptLocaleObservation()))invalidateScriptLocaleWorkbench();
    scriptLocaleNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());scriptLocaleRun_->setEnabled(scope&&!active_&&!pending_);scriptLocaleEnvironment_->setEnabled(scriptLocaleWorkbenchCurrent());scriptLocaleLog_->setEnabled(scriptLocaleRecord().has_value());scriptLocaleClose_->setEnabled(visible);
    if(visible&&!scope)scriptLocaleStatus_->setText(tr("仓库上下文或连接已变化；返回历史后重新打开。"));
    if(visible&&!active_&&!pending_)setStatus(scriptLocaleStatus_->text());
}
void MainWindow::submitScriptLocaleWorkbench(){
    updateScriptLocaleWorkbench();if(!scriptLocaleRun_->isEnabled())return;
    invalidateScriptLocaleWorkbench();scriptLocaleSnapshot_=scriptLocaleObservation();scriptLocalePending_=true;scriptLocaleGeneration_=generation_+1;scriptLocaleRequest_=id_+1;scriptLocaleSubmittedEpoch_=scriptLocaleEpoch_;
    scriptLocaleStatus_->setText(tr("正在只读核对固定组件目录；不会启动内部助手。"));
    gitdock::v1::Request r;auto *q=r.mutable_component_diagnostic();q->set_screen(199);q->set_tree_id(scriptLocaleTree_);queue({Kind::ScriptLocaleWorkbench,std::move(r)});
}
void MainWindow::completeScriptLocaleWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!scriptLocalePending_||job.request.request_id()!=scriptLocaleRequest_||job.request.generation()!=scriptLocaleGeneration_)return;
    const auto &q=job.request.component_diagnostic();
    if(!current||!r.has_component_diagnostic()||!hasRepo_||pages_->currentWidget()!=scriptLocalePage_||scriptLocaleSubmittedEpoch_!=scriptLocaleEpoch_||scriptLocaleGeneration_!=generation_||scriptLocaleTree_!=repo_.tree_id()||scriptLocaleRepo_!=repo_.repo_id()||scriptLocaleHead_!=repo_.head_oid()||scriptLocaleSnapshot_!=scriptLocaleObservation()||q.screen()!=199||q.tree_id()!=scriptLocaleTree_||!q.message_template().empty()){
        invalidateScriptLocaleWorkbench();scriptLocaleStatus_->setText(tr("观察未完成或已过期；脚本有效语言未知。"));updateScriptLocaleWorkbench();return;
    }
    const auto &v=r.component_diagnostic();const auto catalog=qs(v.catalog_state());
    if(v.screen()!=199||!v.context_verified()||v.tree_id()!=scriptLocaleTree_||(catalog!="builtin_listed"&&catalog!="catalog_listed"&&catalog!="not_listed"&&catalog!="probe_failed")){
        invalidateScriptLocaleWorkbench();scriptLocaleStatus_->setText(tr("核对回应不一致；脚本有效语言未知。"));updateScriptLocaleWorkbench();return;
    }
    scriptLocalePending_=false;scriptLocaleResult_=v;
    const QString catalogStatus=catalog=="builtin_listed"?tr("内建目录列出"):catalog=="catalog_listed"?tr("命令目录列出"):catalog=="probe_failed"?tr("目录检测失败"):tr("目录未列出（不代表不存在）");
    scriptLocaleDetails_->setText(tr("系统 Qt 语言：%1\n当前 Qt 格式语言：%2\nQt 候选顺序：%3\nsh-i18n：%4\n脚本有效语言及父任务：未知").arg(scriptLocaleSnapshot_.at(0),scriptLocaleSnapshot_.at(1),scriptLocaleSnapshot_.at(2),catalogStatus));
    const QStringList steps={tr("确定语言"),tr("查找资源"),tr("生成提示")};
    const QStringList sources={scriptLocaleSnapshot_.at(2),tr("未读取仓库翻译资源"),tr("固定 Qt 翻译探针")};
    const QString fallback=scriptLocaleSnapshot_.at(4);
    const QStringList outcomes={tr("Qt 候选顺序"),tr("脚本资源未知"),fallback=="source"?tr("回退源文"):fallback=="translated"?tr("Qt 返回译文"):tr("译文不可用")};
    scriptLocaleRows_->setRowCount(3);for(int i=0;i<3;++i){for(int c=0;c<3;++c){auto *cell=new QTableWidgetItem(c==0?steps.at(i):c==1?sources.at(i):outcomes.at(i));cell->setToolTip(cell->text().toHtmlEscaped());scriptLocaleRows_->setItem(i,c,cell);}}fitScriptLocaleRows(scriptLocaleRows_);
    scriptLocaleFallback_->setPlainText(scriptLocaleSnapshot_.at(3));scriptLocaleFallback_->setAccessibleDescription(scriptLocaleSnapshot_.at(3));
    auto &audit=core_.taskAudit();int matches=0;
    if(audit.fetchScopeMatches(scriptLocaleTree_))for(const auto &record:audit.records())if(record.request==scriptLocaleRequest_&&record.generation==scriptLocaleGeneration_&&record.action==gitdock::v1::Request::kComponentDiagnostic&&record.repository==audit.currentRepository()&&record.tree==audit.currentTree()){
        ++matches;if(!record.id.isEmpty()&&record.state==TaskAudit::Completed&&record.finished>=record.started)scriptLocaleAudit_=record;
    }
    if(matches!=1)scriptLocaleAudit_.reset();
    scriptLocaleStatus_->setText(tr("已观察 Qt 语言候选与固定消息；未执行 sh-i18n，不代表 Git 脚本语言或翻译资源已验证。"));updateScriptLocaleWorkbench();
}
