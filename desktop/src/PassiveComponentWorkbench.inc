// GD194-C / GD198-C. Fixed native catalogue only; no parent task broker,
// archive writer, prompt creation, answer, cleanup or execution authority.
namespace {
QString passiveName(unsigned screen){return screen==194?QStringLiteral("upload-archive--writer"):QStringLiteral("gui--askyesno");}
QString passiveCatalog(const std::string &state){return state=="builtin_listed"?QObject::tr("内建目录列出"):state=="catalog_listed"?QObject::tr("命令目录列出"):state=="probe_failed"?QObject::tr("目录检测失败"):QObject::tr("目录未列出（不代表不存在）");}
QString passiveIdentity(unsigned screen){return screen==194?QObject::tr("GD-194 · 归档写入任务"):QObject::tr("GD-198 · 图形确认提示");}
QString passiveLimits(unsigned screen){return screen==194?QObject::tr("仅目录诊断。父请求、会话、格式、写入量及完成状态未知；不读取二进制流。"):QObject::tr("仅目录诊断。父请求、发起工具、提示及答复状态未知；不创建提示，不发送答复。");}
QStringList passiveKeys(unsigned screen){return screen==194?QStringList{QObject::tr("组件目录"),QObject::tr("父请求 / 会话"),QObject::tr("格式 / 写入量"),QObject::tr("完成状态")}:QStringList{QObject::tr("组件目录"),QObject::tr("父请求 / 来源"),QObject::tr("真实提示"),QObject::tr("答复 / 取消")};}
QString passiveStatus(unsigned screen,bool failed){
    if(failed)return screen==194?QObject::tr("目录检测失败；未启动归档写入，不创建业务任务。"):QObject::tr("目录检测失败；未发起确认或答复，不创建业务任务。");
    return screen==194?QObject::tr("目录已核对；未启动归档写入，不创建业务任务。"):QObject::tr("目录已核对；未发起确认或答复，不创建业务任务。");
}
QString passiveCommand(unsigned screen){return screen==194?QObject::tr("固定目录 · 不执行归档写入"):QObject::tr("固定目录 · 不执行确认提示");}
bool validPassiveCatalog(const gitdock::v1::ComponentDiagnosticResult &v,unsigned screen,const std::string &tree){
    return v.screen()==screen&&v.context_verified()&&v.tree_id()==tree&&(v.catalog_state()=="builtin_listed"||v.catalog_state()=="catalog_listed"||v.catalog_state()=="not_listed"||v.catalog_state()=="probe_failed")&&v.config_state()=="not_observed"&&!v.cache_timeout_known()&&!v.cache_timeout_seconds()&&v.message_preview().empty()&&!v.missing_placeholder()&&!v.source_hidden()&&!v.unborn();
}
void fitPassiveRows(QTableWidget *rows){
    rows->resizeRowsToContents();int height=rows->horizontalHeader()->sizeHint().height()+2*rows->frameWidth()+rows->horizontalScrollBar()->sizeHint().height()+2;
    for(int i=0;i<rows->rowCount();++i){const auto h=std::max(30,rows->rowHeight(i));rows->setRowHeight(i,h);height+=h;}
    if(rows->minimumHeight()!=height)rows->setMinimumHeight(height);
}
}
MainWindow::PassiveComponentPage &MainWindow::passiveComponent(unsigned screen){return screen==194?archiveWriter_:graphicalPrompt_;}
void MainWindow::buildPassiveComponentWorkbench(unsigned screen){
    if(screen!=194&&screen!=198)return;auto &p=passiveComponent(screen);const bool archive=screen==194;
    const QString prefix=archive?"archiveWriter":"graphicalPrompt";
    auto f=makeReadOnlyQueryFrame(pages_,archive?tr("归档写入任务"):tr("图形确认提示"),tr("固定组件目录 · 不执行"),true);p.page=f.page;f.page->setObjectName(prefix+"Workbench");
    f.outer->setContentsMargins(8,6,8,6);f.outer->setSpacing(3);for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,4,6,4);pane->setSpacing(4);}f.resultActions->setSpacing(4);f.actions->setSpacing(4);f.split->setSizes({420,480});f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);
    f.page->setStyleSheet(QStringLiteral("QLabel#section {font-size:15px;} QLabel#info {padding:3px 4px;} QPushButton {padding:4px 8px;} QHeaderView::section {padding:3px 4px;} QTableView::item {padding:2px;} QLabel[commandPreview=\"true\"] {padding:3px 6px;}"));
    // These fixed title/capability/read-only labels are outside the scrollable
    // panes. As in the independently verified hook-review heading, reserve
    // polished native glyph and line metrics, not just the preferred style hint.
    // Keep the existing fonts, wording and padding on both passive pages.
    for(auto *heading:f.heading->findChildren<QLabel*>()){
        heading->setWordWrap(false);heading->setSizePolicy(QSizePolicy::Minimum,QSizePolicy::Fixed);
        heading->ensurePolished();
        const auto metrics=heading->fontMetrics();const auto ink=metrics.boundingRect(heading->text());
        const auto insets=heading->size()-heading->contentsRect().size();
        const int margin=2*heading->margin();
        const QSize measured(std::max(metrics.horizontalAdvance(heading->text()),ink.width())+std::max(0,insets.width())+margin+4,
                             std::max(metrics.height(),ink.height())+std::max(0,insets.height())+margin+2);
        heading->setMinimumSize(heading->sizeHint().expandedTo(measured));
    }
    f.heading->layout()->invalidate();f.heading->updateGeometry();
    f.conditions->addWidget(label(tr("选定固定组件"),"section"));p.identity=label(passiveIdentity(screen)+"\n"+passiveName(screen),"info");p.identity->setObjectName(prefix+"Identity");p.identity->setTextFormat(Qt::PlainText);p.identity->setWordWrap(true);f.conditions->addWidget(p.identity);
    p.limits=label(passiveLimits(screen),"info");p.limits->setObjectName(prefix+"Limits");p.limits->setTextFormat(Qt::PlainText);p.limits->setWordWrap(true);f.conditions->addWidget(p.limits);f.conditions->addStretch();
    f.results->addWidget(label(archive?tr("实际目录 / 会话观察"):tr("实际目录 / 确认观察"),"section"));
    p.rows=new QTableWidget(0,2,f.results->parentWidget());p.rows->setObjectName(prefix+"Rows");p.rows->setHorizontalHeaderLabels({tr("字段"),tr("实际观察")});p.rows->setEditTriggers(QAbstractItemView::NoEditTriggers);p.rows->setSelectionMode(QAbstractItemView::NoSelection);p.rows->verticalHeader()->hide();p.rows->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);p.rows->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);p.rows->setTextElideMode(Qt::ElideNone);p.rows->setWordWrap(true);f.results->addWidget(p.rows,1);
    connect(p.rows->horizontalHeader(),&QHeaderView::sectionResized,p.rows,[rows=p.rows]{QTimer::singleShot(0,rows,[rows]{fitPassiveRows(rows);});});
    p.status=label(tr("尚未读取；父任务未知。"),"info");p.status->setObjectName(prefix+"Status");p.status->setTextFormat(Qt::PlainText);p.status->setWordWrap(true);f.outer->insertWidget(f.outer->count()-3,p.status);
    p.log=button(tr("本次查询日志"));p.log->setObjectName(prefix+"Log");p.primary=button(archive?tr("归档会话"):tr("发起 / 答复"));p.primary->setObjectName(prefix+"Primary");p.primary->setEnabled(false);p.cleanup=button(tr("清理"));p.cleanup->setObjectName(prefix+"Cleanup");p.cleanup->setEnabled(false);p.write=button(tr("远程写入"));p.write->setObjectName(prefix+"Write");p.write->setEnabled(false);
    for(auto *b:{p.primary,p.cleanup,p.write,p.log})f.resultActions->addWidget(b);f.resultActions->addStretch();
    p.command=commandPreviewLabel(passiveCommand(screen),archive?"archiveWriterCommand":"graphicalPromptCommand");p.command->setWordWrap(false);auto *scroll=commandPreviewPane(p.command,archive?"archiveWriterCommandScroll":"graphicalPromptCommandScroll");f.actions->addWidget(scroll,1);scroll->ensurePolished();p.command->ensurePolished();scroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);scroll->setFixedHeight(std::max(p.command->minimumHeight(),p.command->sizeHint().height())+scroll->horizontalScrollBar()->sizeHint().height()+2);
    p.close=button(tr("返回历史"));p.close->setObjectName(prefix+"Close");p.run=button(tr("读取固定目录"),true);p.run->setObjectName(prefix+"Run");f.actions->addWidget(p.close);f.actions->addWidget(p.run);pages_->addWidget(f.page);
    if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,p.nav,pages_,f.page);
    connect(p.run,&QPushButton::clicked,this,[this,screen]{submitPassiveComponentWorkbench(screen);});connect(p.close,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(p.log,&QPushButton::clicked,this,[this,screen]{const auto exact=passiveComponentRecord(screen);if(exact)core_.taskAudit().showDialog(this,{}, {},&*exact,[this,screen,selected=*exact]{const auto now=passiveComponentRecord(screen);return now&&now->id==selected.id&&now->request==selected.request&&now->generation==selected.generation&&now->repository==selected.repository&&now->tree==selected.tree&&now->action==selected.action&&now->state==selected.state&&now->error==selected.error&&now->started==selected.started&&now->finished==selected.finished;});});
    connect(pages_,&QStackedWidget::currentChanged,this,[this,screen]{auto &x=passiveComponent(screen);const bool now=pages_->currentWidget()==x.page;if(x.visible&&!now)invalidatePassiveComponentWorkbench(screen);x.visible=now;updatePassiveComponentWorkbench(screen);});updatePassiveComponentWorkbench(screen);
}
bool MainWindow::passiveComponentScope(unsigned screen) const{
    if(screen!=194&&screen!=198)return false;const auto &p=screen==194?archiveWriter_:graphicalPrompt_;
    return p.page&&hasRepo_&&handshaken_&&core_.ready()&&pages_->currentWidget()==p.page&&!p.tree.empty()&&p.tree==repo_.tree_id()&&p.repo==repo_.repo_id()&&p.head==repo_.head_oid()&&queryPageOid(p.head,repo_.object_format());
}
void MainWindow::openPassiveComponentWorkbench(unsigned screen){
    if(screen!=194&&screen!=198)return;auto &p=passiveComponent(screen);if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||!queryPageOid(repo_.head_oid(),repo_.object_format())||pages_->currentWidget()==p.page)return;
    leavePreview();invalidatePassiveComponentWorkbench(screen);p.tree=repo_.tree_id();p.repo=repo_.repo_id();p.head=repo_.head_oid();pages_->setCurrentWidget(p.page);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(p.nav,0,6);updatePassiveComponentWorkbench(screen);
}
void MainWindow::invalidatePassiveComponentWorkbench(unsigned screen){
    auto &p=passiveComponent(screen);if(!p.page)return;
    const bool own=p.pending&&p.submitted&&active_&&!pending_&&active_->kind==Kind::PassiveComponentWorkbench&&active_->request.request_id()==p.request&&active_->request.generation()==p.generation&&generation_==p.generation&&active_->request.has_component_diagnostic()&&active_->request.component_diagnostic().SerializeAsString()==p.submitted->SerializeAsString();
    ++p.epoch;p.pending=false;p.submitted.reset();p.result.reset();p.audit.reset();p.request=p.generation=p.submittedEpoch=0;p.rows->setRowCount(0);fitPassiveRows(p.rows);p.status->setText(tr("尚未读取；父任务未知。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::passiveComponentCurrent(unsigned screen) const{
    if(!passiveComponentScope(screen))return false;const auto &p=screen==194?archiveWriter_:graphicalPrompt_;
    return !active_&&!pending_&&!p.pending&&p.submitted&&p.result&&p.request&&p.generation==generation_&&p.submittedEpoch==p.epoch&&p.submitted->screen()==screen&&p.submitted->tree_id()==p.tree&&p.submitted->message_template().empty()&&validPassiveCatalog(*p.result,screen,p.tree);
}
std::optional<TaskAudit::Record> MainWindow::passiveComponentRecord(unsigned screen){
    if(!passiveComponentCurrent(screen))return {};auto &p=passiveComponent(screen);if(!p.audit)return {};
    const auto &old=*p.audit;auto &audit=core_.taskAudit();if(!audit.fetchScopeMatches(p.tree)||old.repository!=audit.currentRepository()||old.tree!=audit.currentTree())return {};
    int matches=0;std::optional<TaskAudit::Record> found;for(const auto &r:audit.records())if(r.repository==old.repository&&r.tree==old.tree&&r.request==old.request&&r.generation==old.generation&&r.action==old.action){++matches;if(r.id==old.id&&r.state==old.state&&r.error==old.error&&r.started==old.started&&r.finished==old.finished)found=r;}return matches==1?found:std::nullopt;
}
void MainWindow::updatePassiveComponentWorkbench(unsigned screen){
    auto &p=passiveComponent(screen);if(!p.page)return;const bool visible=pages_->currentWidget()==p.page,scope=passiveComponentScope(screen);
    if((p.pending||p.result)&&(!scope||p.generation!=generation_||p.submittedEpoch!=p.epoch))invalidatePassiveComponentWorkbench(screen);
    p.nav->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready()&&queryPageOid(repo_.head_oid(),repo_.object_format()));p.run->setEnabled(scope&&!active_&&!pending_);p.log->setEnabled(passiveComponentRecord(screen).has_value());p.close->setEnabled(visible);p.primary->setEnabled(false);p.cleanup->setEnabled(false);p.write->setEnabled(false);
    if(visible&&!scope)p.status->setText(tr("仓库上下文已变化；返回后重新打开。"));if(visible&&!active_&&!pending_)setStatus(p.status->text());
}
void MainWindow::submitPassiveComponentWorkbench(unsigned screen){
    auto &p=passiveComponent(screen);updatePassiveComponentWorkbench(screen);if(!p.run->isEnabled())return;invalidatePassiveComponentWorkbench(screen);
    gitdock::v1::Request r;auto *q=r.mutable_component_diagnostic();q->set_screen(screen);q->set_tree_id(p.tree);p.submitted=*q;p.pending=true;p.request=id_+1;p.generation=generation_+1;p.submittedEpoch=p.epoch;p.status->setText(tr("正在只读核对固定目录；不启动组件。"));queue({Kind::PassiveComponentWorkbench,std::move(r)});
}
void MainWindow::completePassiveComponentWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!job.request.has_component_diagnostic())return;const auto &q=job.request.component_diagnostic();const unsigned screen=q.screen();if(screen!=194&&screen!=198)return;auto &p=passiveComponent(screen);
    if(!p.pending||job.request.request_id()!=p.request||job.request.generation()!=p.generation)return;
    if(!current||!p.submitted||!passiveComponentScope(screen)||p.generation!=generation_||p.submittedEpoch!=p.epoch||q.SerializeAsString()!=p.submitted->SerializeAsString()||q.tree_id()!=p.tree||!q.message_template().empty()||r.request_id()!=p.request||r.generation()!=p.generation||!r.has_component_diagnostic()||!validPassiveCatalog(r.component_diagnostic(),screen,p.tree)){invalidatePassiveComponentWorkbench(screen);p.status->setText(tr("目录观察未完成或已失效；父任务未知。"));updatePassiveComponentWorkbench(screen);return;}
    p.pending=false;p.result=r.component_diagnostic();const auto keys=passiveKeys(screen);const QStringList values{passiveCatalog(p.result->catalog_state()),tr("未知"),tr("未知"),tr("未知")};p.rows->setRowCount(keys.size());for(int i=0;i<keys.size();++i)for(int c=0;c<2;++c){const auto text=c?values.at(i):keys.at(i);auto *cell=new QTableWidgetItem(text);cell->setData(Qt::UserRole,text);cell->setData(Qt::AccessibleTextRole,text);cell->setToolTip(QStringLiteral("<qt>")+text.toHtmlEscaped()+QStringLiteral("</qt>"));p.rows->setItem(i,c,cell);}fitPassiveRows(p.rows);
    auto &audit=core_.taskAudit();int matches=0;if(audit.fetchScopeMatches(p.tree))for(const auto &record:audit.records())if(record.request==p.request&&record.generation==p.generation&&record.action==gitdock::v1::Request::kComponentDiagnostic&&record.repository==audit.currentRepository()&&record.tree==audit.currentTree()){++matches;if(!record.id.isEmpty()&&record.state==TaskAudit::Completed&&record.finished>=record.started)p.audit=record;}if(matches!=1)p.audit.reset();p.status->setText(passiveStatus(screen,p.result->catalog_state()=="probe_failed"));updatePassiveComponentWorkbench(screen);
}
