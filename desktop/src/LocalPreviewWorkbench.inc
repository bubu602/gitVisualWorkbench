// GD162: explicit local-only transient native port observation. No start,
// listen, external access, process termination or executable command route.
void MainWindow::buildLocalPreviewWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("本地网页预览"),QStringLiteral("git instaweb · GD-162"));
    localPreviewPage_=f.page;f.page->setObjectName("localPreviewPage");
    f.outer->setContentsMargins(14,10,14,10);f.outer->setSpacing(6);f.conditions->setSpacing(6);f.results->setSpacing(6);
    if(f.split)new WebWorkbenchSplitGeometry(f.split);
    f.conditions->addWidget(label(tr("操作设置"),"section"));
    f.conditions->addWidget(label(tr("当前项目 / 打开时 HEAD")));
    localPreviewProject_=new QPlainTextEdit;localPreviewProject_->setObjectName("localPreviewProject");localPreviewProject_->setReadOnly(true);
    localPreviewProject_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);localPreviewProject_->setFixedHeight(localPreviewProject_->fontMetrics().lineSpacing()*3+18);f.conditions->addWidget(localPreviewProject_);
    f.conditions->addWidget(label(tr("访问范围")));
    auto *scope=new QComboBox;scope->setObjectName("localPreviewScope");scope->addItem(tr("仅本机（127.0.0.1）"));scope->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);scope->setMinimumContentsLength(12);scope->setEnabled(false);f.conditions->addWidget(scope);
    f.conditions->addWidget(label(tr("服务端口（1–65535）")));
    localPreviewPort_=new QSpinBox;localPreviewPort_->setObjectName("localPreviewPort");localPreviewPort_->setRange(1,65535);localPreviewPort_->setValue(1234);f.conditions->addWidget(localPreviewPort_);
    auto *local=new QCheckBox(tr("限制为本机访问"));local->setChecked(true);local->setEnabled(false);f.conditions->addWidget(local);
    auto *lan=new QCheckBox(tr("允许局域网访问（不支持）"));lan->setEnabled(false);f.conditions->addWidget(lan);f.conditions->addStretch();
    f.results->addWidget(label(tr("启动前检测 · 实际观察"),"section"));
    localPreviewComponents_=new QTableWidget(3,3);localPreviewComponents_->setObjectName("localPreviewComponents");localPreviewComponents_->setHorizontalHeaderLabels({tr("组件"),tr("用途"),tr("状态")});
    localPreviewComponents_->setEditTriggers(QAbstractItemView::NoEditTriggers);localPreviewComponents_->setSelectionMode(QAbstractItemView::NoSelection);reviewPathTable(localPreviewComponents_);localPreviewComponents_->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);localPreviewComponents_->setWordWrap(true);localPreviewComponents_->verticalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);f.results->addWidget(localPreviewComponents_,1);
    const QStringList names={tr("Gitweb / instaweb"),tr("本地 Web 服务"),tr("浏览器")},uses={tr("仓库浏览"),tr("网页渲染"),tr("查看页面")};
    for(int i=0;i<3;++i){localPreviewComponents_->setItem(i,0,new QTableWidgetItem(names[i]));localPreviewComponents_->setItem(i,1,new QTableWidgetItem(uses[i]));localPreviewComponents_->setItem(i,2,new QTableWidgetItem(tr("未知")));}
    localPreviewStatus_=label({},"info");localPreviewStatus_->setObjectName("localPreviewStatus");localPreviewStatus_->setTextFormat(Qt::PlainText);localPreviewStatus_->setWordWrap(true);f.results->addWidget(localPreviewStatus_);
    auto *boundary=label(tr("检测后立即释放端口；不保证随后仍可用。未验证服务依赖、未启动网页服务、未打开浏览器，也不会停止占用端口的进程。"),"info");boundary->setWordWrap(true);f.results->addWidget(boundary);
    localPreviewCommand_=commandPreviewLabel({},"localPreviewCommand");localPreviewCommand_->setTextFormat(Qt::PlainText);localPreviewCommand_->setTextInteractionFlags(Qt::TextSelectableByMouse);auto *commandPane=commandPreviewPane(localPreviewCommand_,"localPreviewCommandPane");commandPane->setMaximumHeight(localPreviewCommand_->fontMetrics().lineSpacing()*2+20);f.actions->addWidget(commandPane,1);
    localPreviewClose_=button(tr("取消"));localPreviewClose_->setObjectName("localPreviewClose");f.actions->addWidget(localPreviewClose_);
    localPreviewRun_=button(tr("检查预览环境"),true);localPreviewRun_->setObjectName("localPreviewRun");f.actions->addWidget(localPreviewRun_);
    pages_->addWidget(f.page);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,localPreviewNav_,pages_,f.page);
    auto edit=[this]{
        ++localPreviewRevision_;localPreviewObservation_.reset();localPreviewRequest_=0;
        localPreviewStatus_->setText(tr("旧观察已失效；当前输入尚未重新预检。"));
        for(int i=0;i<3;++i)localPreviewComponents_->item(i,2)->setText(tr("未知"));
        updateLocalPreviewWorkbench();if(pages_->currentWidget()==localPreviewPage_&&!active_&&!pending_)setStatus(localPreviewStatus_->text());
    };
    connect(localPreviewPort_,&QSpinBox::valueChanged,this,[edit](int){edit();});
    if(auto *editor=localPreviewPort_->findChild<QLineEdit*>())connect(editor,&QLineEdit::textEdited,this,[edit](const QString &){edit();});
    connect(localPreviewRun_,&QPushButton::clicked,this,&MainWindow::submitLocalPreviewWorkbench);
    connect(localPreviewClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=localPreviewPage_)clearLocalPreviewWorkbench();updateLocalPreviewWorkbench();});
    clearLocalPreviewWorkbench();updateLocalPreviewWorkbench();
}
void MainWindow::clearLocalPreviewWorkbench(){
    if(!localPreviewPage_)return;
    localPreviewTree_.clear();localPreviewRoot_.clear();localPreviewHead_.clear();localPreviewGeneration_=0;localPreviewPending_=false;localPreviewRequest_=0;localPreviewObservation_.reset();++localPreviewRevision_;
    localPreviewProject_->clear();localPreviewProject_->setAccessibleDescription({});
    localPreviewStatus_->setText(tr("尚未检查当前端口。"));
    for(int i=0;i<3;++i)localPreviewComponents_->item(i,2)->setText(tr("未知"));
}
bool MainWindow::localPreviewScope() const{
    return localPreviewPage_&&pages_->currentWidget()==localPreviewPage_&&hasRepo_&&core_.ready()&&!localPreviewTree_.empty()&&
        localPreviewTree_==repo_.tree_id()&&localPreviewRoot_==repo_.root()&&localPreviewHead_==repo_.head_oid()&&localPreviewGeneration_==generation_;
}
bool MainWindow::localPreviewCurrent() const{
    return localPreviewScope()&&!active_&&!pending_&&!localPreviewPending_&&localPreviewObservation_&&localPreviewRequest_&&
        localPreviewRevision_==localPreviewSubmittedRevision_&&localPreviewPort_->hasAcceptableInput()&&localPreviewObservation_->tree_id()==localPreviewTree_&&localPreviewObservation_->port()==unsigned(localPreviewPort_->value());
}
void MainWindow::openLocalPreviewWorkbench(){
    if(!hasRepo_||!core_.ready()||active_||pending_||pages_->currentWidget()==localPreviewPage_)return;
    leavePreview();clearLocalPreviewWorkbench();{QSignalBlocker block(localPreviewPort_);localPreviewPort_->setValue(1234);}
    localPreviewTree_=repo_.tree_id();localPreviewRoot_=repo_.root();localPreviewHead_=repo_.head_oid();localPreviewGeneration_=generation_;
    localPreviewProject_->setPlainText(visiblePath(normalizedMaintenancePath(qs(localPreviewRoot_)))+"\n"+qs(localPreviewHead_));localPreviewProject_->setAccessibleDescription(qs(localPreviewRoot_));
    pages_->setCurrentWidget(localPreviewPage_);updateLocalPreviewWorkbench();setStatus(localPreviewStatus_->text());
}
void MainWindow::updateLocalPreviewWorkbench(){
    if(!localPreviewPage_)return;
    localPreviewNav_->setEnabled(hasRepo_&&core_.ready()&&!active_&&!pending_);
    if(pages_->currentWidget()!=localPreviewPage_)return;
    // Stop retires the selected observation. Same repository may explicitly
    // recheck after the cancellation finishes; never reuse old response.
    if(hasRepo_&&core_.ready()&&localPreviewTree_==repo_.tree_id()&&localPreviewRoot_==repo_.root()&&localPreviewHead_==repo_.head_oid()&&active_&&active_->localPreviewWorkbench&&localPreviewPending_&&!pending_&&cancelSent_&&active_->request.generation()==localPreviewGeneration_&&generation_!=localPreviewGeneration_){
        localPreviewGeneration_=generation_;++localPreviewRevision_;localPreviewObservation_.reset();localPreviewRequest_=0;localPreviewStatus_->setText(tr("已请求取消；等待结束后重新检查。"));
    }
    const bool scope=localPreviewScope();if(!scope){clearLocalPreviewWorkbench();localPreviewStatus_->setText(tr("仓库上下文已变化；请返回后重新打开。"));}
    localPreviewPort_->setEnabled(scope);
    localPreviewRun_->setEnabled(scope&&!active_&&!pending_&&!localPreviewPending_&&localPreviewPort_->hasAcceptableInput());
    localPreviewCommand_->setText(localPreviewPort_->hasAcceptableInput()?tr("git instaweb --local --port=%1（仅命令语义，不执行）").arg(localPreviewPort_->value()):tr("端口无效；不生成命令预览。"));
}
void MainWindow::submitLocalPreviewWorkbench(){
    updateLocalPreviewWorkbench();if(!localPreviewRun_->isEnabled())return;
    localPreviewPort_->interpretText();if(!localPreviewScope()||!localPreviewPort_->hasAcceptableInput())return;
    localPreviewObservation_.reset();localPreviewRequest_=0;localPreviewPending_=true;localPreviewSubmittedRevision_=localPreviewRevision_;
    for(int i=0;i<3;++i)localPreviewComponents_->item(i,2)->setText(tr("未知"));
    localPreviewStatus_->setText(tr("正在检查当前本机端口…"));
    gitdock::v1::Request r;auto *q=r.mutable_migration_web();q->set_tree_id(localPreviewTree_);q->set_port(unsigned(localPreviewPort_->value()));
    localPreviewGeneration_=generation_+1;Job job{Kind::MigrationWeb,std::move(r)};job.localPreviewWorkbench=true;queue(std::move(job));
}
void MainWindow::completeLocalPreviewWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(pages_->currentWidget()!=localPreviewPage_){
        if(!active_&&!pending_&&job.request.generation()==generation_&&status_->text()==tr("正在查询…"))setStatus(tr("原本地端口诊断已结束；未应用旧结果。"));return;
    }
    if(!localPreviewPending_)return;localPreviewPending_=false;
    auto terminal=[this](const QString &message){localPreviewStatus_->setText(message);if(!active_&&!pending_)setStatus(message);};
    if(!current||!localPreviewScope()||job.request.generation()!=localPreviewGeneration_||localPreviewRevision_!=localPreviewSubmittedRevision_||!job.request.has_migration_web()||job.request.migration_web().tree_id()!=localPreviewTree_||job.request.migration_web().port()!=unsigned(localPreviewPort_->value())||!localPreviewPort_->hasAcceptableInput()){
        terminal(tr("旧观察已失效；当前输入尚未重新预检。"));return;
    }
    if(r.has_failure()||!r.has_migration_web()){terminal(tr("本机端口诊断未完成；状态未知。"));return;}
    const auto &v=r.migration_web();using namespace gitdock::v1;
    if(v.tree_id()!=localPreviewTree_||v.port()!=job.request.migration_web().port()||
       (v.port_state()!=MIGRATION_PORT_STATE_AVAILABLE&&v.port_state()!=MIGRATION_PORT_STATE_OCCUPIED&&v.port_state()!=MIGRATION_PORT_STATE_UNKNOWN)||v.visible_server_candidates()>3){terminal(tr("诊断范围不匹配；状态未知。"));return;}
    localPreviewObservation_=v;localPreviewRequest_=r.request_id();
    localPreviewComponents_->item(0,2)->setText(v.instaweb_present()?tr("instaweb 已检测；Gitweb 未核验"):tr("instaweb 未检测；Gitweb 未核验"));
    localPreviewComponents_->item(1,2)->setText(tr("程序候选 %1；依赖未知").arg(v.visible_server_candidates()));
    localPreviewComponents_->item(2,2)->setText(tr("未检查；未打开"));
    terminal(tr("127.0.0.1:%1：%2").arg(v.port()).arg(v.port_state()==MIGRATION_PORT_STATE_AVAILABLE?tr("瞬时可用"):v.port_state()==MIGRATION_PORT_STATE_OCCUPIED?tr("占用；请选择其他端口"):tr("未知（权限或其他错误）")));
}
