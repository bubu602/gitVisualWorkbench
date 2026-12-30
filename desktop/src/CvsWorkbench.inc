// GD157: actual direct repository CVS configuration and local mapping only.
// No effective service settings, external service, tool launch or writer.
void MainWindow::buildCvsWorkbench(){
    cvsWorkbench_=new QWidget(pages_);cvsWorkbench_->setObjectName("cvsWorkbench");cvsWorkbench_->setAccessibleName(tr("CVS 兼容服务 / 本地诊断"));
    auto *outer=column(cvsWorkbench_,14);outer->setSpacing(7);outer->addWidget(label(tr("CVS 兼容服务 · GD-157"),"title"));
    auto *notice=label(tr("本仓库直接配置与本地分支映射。有效服务、网络可访问性、权限和服务器模块未知；不启动任何程序，不写配置，不执行迁移。"),"info");notice->setWordWrap(true);outer->addWidget(notice);
    auto *split=new QSplitter(Qt::Horizontal);split->setChildrenCollapsible(false);outer->addWidget(split,1);
    auto *left=new QWidget;auto *l=column(left,8);l->addWidget(label(tr("本地模块映射（不是服务器清单）"),"section"));
    cvsWorkbenchMapping_=label(tr("尚未核对映射"),"info");cvsWorkbenchMapping_->setObjectName("cvsWorkbenchMapping");cvsWorkbenchMapping_->setWordWrap(true);l->addWidget(cvsWorkbenchMapping_);
    cvsWorkbenchRows_=new QTableWidget(0,3);cvsWorkbenchRows_->setObjectName("cvsWorkbenchRows");cvsWorkbenchRows_->setHorizontalHeaderLabels({tr("模块"),tr("本地分支引用"),tr("完整对象标识")});cvsWorkbenchRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);cvsWorkbenchRows_->setSelectionMode(QAbstractItemView::NoSelection);cvsWorkbenchRows_->verticalHeader()->hide();cvsWorkbenchRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Interactive);cvsWorkbenchRows_->setColumnWidth(0,100);cvsWorkbenchRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Interactive);cvsWorkbenchRows_->setColumnWidth(1,150);cvsWorkbenchRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);cvsWorkbenchRows_->setWordWrap(true);l->addWidget(cvsWorkbenchRows_,1);split->addWidget(left);
    auto *right=new QWidget;auto *r=column(right,8);r->addWidget(label(tr("当前仓库 · 直接配置"),"section"));
    cvsWorkbenchProject_=new QPlainTextEdit;cvsWorkbenchProject_->setObjectName("cvsWorkbenchProject");cvsWorkbenchProject_->setReadOnly(true);cvsWorkbenchProject_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);cvsWorkbenchProject_->setFixedHeight(cvsWorkbenchProject_->fontMetrics().lineSpacing()*3+18);r->addWidget(cvsWorkbenchProject_);
    auto add=[&](const char *name,const QString &message){auto *v=label(message,"info");v->setObjectName(name);v->setTextFormat(Qt::PlainText);v->setWordWrap(true);r->addWidget(v);return v;};
    cvsWorkbenchStatus_=add("cvsWorkbenchStatus",tr("尚未核对"));cvsWorkbenchConfig_=add("cvsWorkbenchConfig",tr("直接配置未知"));cvsWorkbenchCapability_=add("cvsWorkbenchCapability",tr("命令可见性未知"));r->addStretch();split->addWidget(right);split->setSizes({650,400});connect(split,&QSplitter::splitterMoved,this,[this]{cvsWorkbenchRows_->resizeRowsToContents();});
    auto *actions=new QHBoxLayout;outer->addLayout(actions);cvsWorkbenchClose_=button(tr("返回历史"));cvsWorkbenchClose_->setObjectName("cvsWorkbenchClose");actions->addWidget(cvsWorkbenchClose_);cvsWorkbenchLog_=button(tr("诊断操作日志"));cvsWorkbenchLog_->setObjectName("cvsWorkbenchLog");actions->addWidget(cvsWorkbenchLog_);actions->addStretch();cvsWorkbenchRefresh_=button(tr("重新核对直接配置"),true);cvsWorkbenchRefresh_->setObjectName("cvsWorkbenchRefresh");actions->addWidget(cvsWorkbenchRefresh_);
    pages_->addWidget(cvsWorkbench_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,cvsWorkbenchNav_,pages_,cvsWorkbench_);
    connect(cvsWorkbenchRefresh_,&QPushButton::clicked,this,&MainWindow::submitCvsWorkbench);connect(cvsWorkbenchClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(cvsWorkbenchLog_,&QPushButton::clicked,this,[this]{const auto record=cvsWorkbenchAuditRecord();if(!record)return;const auto selected=*record;core_.taskAudit().showDialog(this,{}, {},&selected,[this,selected]{const auto current=cvsWorkbenchAuditRecord();return current&&current->id==selected.id&&current->request==selected.request&&current->generation==selected.generation;});updateCvsWorkbench();});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=cvsWorkbench_)clearCvsWorkbench();updateCvsWorkbench();});updateCvsWorkbench();
}
void MainWindow::clearCvsWorkbench(){
    if(!cvsWorkbench_)return;
    if(cvsWorkbenchPending_&&active_&&active_->cvsWorkbench&&active_->request.generation()==cvsWorkbenchGeneration_&&generation_==cvsWorkbenchGeneration_&&!pending_){++generation_;cancelActive();}
    cvsWorkbenchTree_.clear();cvsWorkbenchRoot_.clear();cvsWorkbenchHead_.clear();cvsWorkbenchAuditId_.clear();cvsWorkbenchGeneration_=0;cvsWorkbenchRequest_=0;cvsWorkbenchPending_=false;cvsWorkbenchObservation_.reset();cvsWorkbenchProject_->clear();cvsWorkbenchProject_->setAccessibleDescription({});cvsWorkbenchRows_->setRowCount(0);cvsWorkbenchMapping_->setText(tr("尚未核对映射"));cvsWorkbenchStatus_->setText(tr("尚未核对"));cvsWorkbenchConfig_->setText(tr("直接配置未知"));cvsWorkbenchCapability_->setText(tr("命令可见性未知"));
}
void MainWindow::openCvsWorkbench(){
    if(!hasRepo_||active_||pending_||!core_.ready()||pages_->currentWidget()==cvsWorkbench_)return;leavePreview();clearCvsWorkbench();cvsWorkbenchTree_=repo_.tree_id();cvsWorkbenchRoot_=repo_.root();cvsWorkbenchHead_=repo_.head_oid();cvsWorkbenchGeneration_=generation_;cvsWorkbenchProject_->setPlainText(visiblePath(normalizedMaintenancePath(qs(cvsWorkbenchRoot_)))+"\n"+qs(cvsWorkbenchHead_));cvsWorkbenchProject_->setAccessibleDescription(qs(cvsWorkbenchRoot_));pages_->setCurrentWidget(cvsWorkbench_);submitCvsWorkbench();
}
bool MainWindow::cvsWorkbenchCurrent()const{return cvsWorkbench_&&pages_->currentWidget()==cvsWorkbench_&&hasRepo_&&core_.ready()&&!active_&&!pending_&&!cvsWorkbenchPending_&&cvsWorkbenchRequest_&&!cvsWorkbenchTree_.empty()&&cvsWorkbenchTree_==repo_.tree_id()&&cvsWorkbenchRoot_==repo_.root()&&cvsWorkbenchHead_==repo_.head_oid()&&cvsWorkbenchGeneration_==generation_&&cvsWorkbenchObservation_&&cvsWorkbenchObservation_->tree_id()==cvsWorkbenchTree_&&cvsWorkbenchObservation_->kind()==gitdock::v1::MIGRATION_TOOL_KIND_CVS_SERVER;}
std::optional<TaskAudit::Record> MainWindow::cvsWorkbenchAuditRecord(){
    if(!cvsWorkbenchCurrent()||cvsWorkbenchAuditId_.isEmpty())return {};const auto &audit=core_.taskAudit();if(!audit.fetchScopeMatches(cvsWorkbenchTree_))return {};
    for(const auto &record:audit.records())if(record.id==cvsWorkbenchAuditId_&&record.request==cvsWorkbenchRequest_&&record.generation==cvsWorkbenchGeneration_&&record.repository==audit.currentRepository()&&record.tree==audit.currentTree()&&record.action==int(gitdock::v1::Request::kMigrationTool)&&record.state==TaskAudit::Completed)return record;return {};
}
void MainWindow::updateCvsWorkbench(){
    if(!cvsWorkbench_)return;cvsWorkbenchNav_->setEnabled(hasRepo_&&core_.ready()&&!active_&&!pending_);if(pages_->currentWidget()!=cvsWorkbench_)return;
    const bool scope=hasRepo_&&core_.ready()&&!cvsWorkbenchTree_.empty()&&cvsWorkbenchTree_==repo_.tree_id()&&cvsWorkbenchRoot_==repo_.root()&&cvsWorkbenchHead_==repo_.head_oid()&&cvsWorkbenchGeneration_==generation_;
    if(!scope){clearCvsWorkbench();cvsWorkbenchStatus_->setText(tr("仓库或查询范围已变化；请返回后重新打开。"));}
    cvsWorkbenchRefresh_->setEnabled(scope&&!active_&&!pending_&&!cvsWorkbenchPending_);cvsWorkbenchLog_->setEnabled(cvsWorkbenchAuditRecord().has_value());if(!active_&&!pending_)setStatus(cvsWorkbenchStatus_->text());
}
void MainWindow::submitCvsWorkbench(){
    updateCvsWorkbench();if(!cvsWorkbenchRefresh_->isEnabled())return;cvsWorkbenchObservation_.reset();cvsWorkbenchAuditId_.clear();cvsWorkbenchRequest_=0;cvsWorkbenchPending_=true;cvsWorkbenchRows_->setRowCount(0);cvsWorkbenchMapping_->setText(tr("映射未知"));cvsWorkbenchConfig_->setText(tr("直接配置未知"));cvsWorkbenchCapability_->setText(tr("命令可见性未知"));cvsWorkbenchStatus_->setText(tr("正在核对当前仓库直接配置…"));
    gitdock::v1::Request request;auto *q=request.mutable_migration_tool();q->set_tree_id(cvsWorkbenchTree_);q->set_kind(gitdock::v1::MIGRATION_TOOL_KIND_CVS_SERVER);
    QSet<QString> old;for(const auto &record:core_.taskAudit().records())old.insert(record.id);
    cvsWorkbenchGeneration_=generation_+1;Job job{Kind::MigrationTool,std::move(request)};job.cvsWorkbench=true;queue(std::move(job));
    if(!active_||!active_->cvsWorkbench||active_->request.generation()!=cvsWorkbenchGeneration_)return;const auto &audit=core_.taskAudit();QString selected;
    for(const auto &record:audit.records())if(!old.contains(record.id)&&record.request==active_->request.request_id()&&record.generation==cvsWorkbenchGeneration_&&record.tree==audit.currentTree()&&record.repository==audit.currentRepository()&&record.action==int(gitdock::v1::Request::kMigrationTool)&&record.state==TaskAudit::Submitted){if(!selected.isEmpty()){selected.clear();break;}selected=record.id;}cvsWorkbenchAuditId_=selected;
}
void MainWindow::completeCvsWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    using namespace gitdock::v1;
    const bool scope=current&&cvsWorkbenchPending_&&hasRepo_&&core_.ready()&&pages_->currentWidget()==cvsWorkbench_&&cvsWorkbenchTree_==repo_.tree_id()&&cvsWorkbenchRoot_==repo_.root()&&cvsWorkbenchHead_==repo_.head_oid()&&job.request.generation()==cvsWorkbenchGeneration_&&generation_==cvsWorkbenchGeneration_&&!pending_;
    if(!scope){if(pages_->currentWidget()==cvsWorkbench_){clearCvsWorkbench();updateCvsWorkbench();}else if(!active_&&!pending_&&(status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))setStatus(tr("旧 CVS 诊断已结束，未保留。"));return;}
    cvsWorkbenchPending_=false;auto fail=[&]{cvsWorkbenchObservation_.reset();cvsWorkbenchAuditId_.clear();cvsWorkbenchRequest_=0;cvsWorkbenchRows_->setRowCount(0);cvsWorkbenchMapping_->setText(tr("映射未知，不猜测模块"));cvsWorkbenchConfig_->setText(tr("直接配置未知，不补写设置"));cvsWorkbenchStatus_->setText(tr("诊断未完成或已失效；未执行任何服务操作。"));updateCvsWorkbench();};
    if(r.has_failure()||!r.has_migration_tool()||!job.request.has_migration_tool()){fail();return;}
    const auto &q=job.request.migration_tool();const auto &v=r.migration_tool();auto enumValid=[](int n){return n>=MIGRATION_CVS_ENABLE_STATE_UNKNOWN&&n<=MIGRATION_CVS_ENABLE_STATE_DISABLED;};
    bool valid=q.tree_id()==cvsWorkbenchTree_&&v.tree_id()==q.tree_id()&&q.kind()==MIGRATION_TOOL_KIND_CVS_SERVER&&v.kind()==q.kind()&&v.command()=="cvsserver"&&!v.history_collected()&&!v.git_version().empty()&&v.git_version().size()<=256&&v.cvs_local_modules_size()<=100&&v.cvs_include_count()<=1024&&enumValid(v.cvs_direct_enabled())&&enumValid(v.cvs_ext_enabled())&&enumValid(v.cvs_pserver_enabled())&&(v.cvs_config_observed()||(!v.cvs_ref_mapping_observed()&&!v.cvs_include_count()&&v.cvs_direct_enabled()==0&&v.cvs_ext_enabled()==0&&v.cvs_pserver_enabled()==0))&&(!v.cvs_ref_mapping_observed()?v.cvs_local_modules_size()==0:v.cvs_config_observed()&&v.cvs_include_count()==0)&&!v.web_config_observed()&&v.web_address_state().empty()&&v.web_address().empty()&&v.web_scheme().empty()&&v.web_host().empty()&&v.web_port().empty()&&!v.web_include_count();
    QSet<QString> names;for(const auto &row:v.cvs_local_modules()){auto name=qs(row.name());valid&=name.startsWith("refs/heads/")&&name.size()>11&&name.size()<=251&&!names.contains(name)&&queryPageOid(row.oid(),repo_.object_format());names.insert(name);}
    if(!valid){fail();return;}
    cvsWorkbenchObservation_=v;cvsWorkbenchRequest_=r.request_id();auto state=[&](int n){return n==MIGRATION_CVS_ENABLE_STATE_ENABLED?tr("直接配置启用"):n==MIGRATION_CVS_ENABLE_STATE_DISABLED?tr("直接配置禁用"):n==MIGRATION_CVS_ENABLE_STATE_NOT_CONFIGURED?tr("直接配置未设置"):tr("未知");};
    cvsWorkbenchConfig_->setText(v.cvs_config_observed()?tr("仓库直接配置：%1\next：%2\npserver：%3\n未展开 include：%4 条").arg(state(v.cvs_direct_enabled()),state(v.cvs_ext_enabled()),state(v.cvs_pserver_enabled())).arg(v.cvs_include_count()):tr("直接配置不可核验；全部状态未知，不补写设置。"));
    cvsWorkbenchCapability_->setText(tr("cvsserver 命令：%1；PATH 文件：%2。仅可见性，不启动。").arg(v.command_present()?tr("存在"):tr("未检测"),v.path_executable_visible()?tr("可见"):tr("未检测")));
    cvsWorkbenchMapping_->setText(v.cvs_ref_mapping_observed()?tr("已读取 %1 个实际本地分支映射；服务器模块仍未知。").arg(v.cvs_local_modules_size()):tr("完整映射不可核验；未知，不推断为空。"));
    cvsWorkbenchRows_->setRowCount(v.cvs_local_modules_size());int i=0;for(const auto &row:v.cvs_local_modules()){const QStringList cells{qs(row.name()).mid(11),qs(row.name()),qs(row.oid())};for(int c=0;c<3;++c){auto *item=new QTableWidgetItem(cells[c]);item->setToolTip(cells[c]);cvsWorkbenchRows_->setItem(i,c,item);}++i;}cvsWorkbenchRows_->resizeRowsToContents();
    cvsWorkbenchStatus_->setText(v.cvs_config_observed()?tr("本仓库直接配置已核对；有效服务配置与访问权限未知。未启动服务。"):tr("直接配置未知或被占用；没有修复、写入或服务操作。"));updateCvsWorkbench();
}
