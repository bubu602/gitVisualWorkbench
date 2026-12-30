// GD158: observed legacy tool capability and a separate, explicitly selected
// fixed-OID read-only rebase-plan handoff. No filter-branch execution.
// StoragePack.inc defines this exact internal helper later in this TU.
namespace { bool fullStorageOid(const QString &value,int len); }
void MainWindow::buildRewriteWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("旧版历史改写"),QStringLiteral("git filter-branch · GD-158"));rewriteWorkbench_=f.page;f.page->setObjectName("rewriteWorkbench");
    f.outer->setContentsMargins(14,10,14,10);f.outer->setSpacing(6);f.conditions->setSpacing(6);f.results->setSpacing(6);
    if(f.split)new WebWorkbenchSplitGeometry(f.split);
    f.conditions->addWidget(label(tr("风险审查（组件说明）"),"section"));
    rewriteWorkbenchRisks_=new QTableWidget(3,3);rewriteWorkbenchRisks_->setObjectName("rewriteWorkbenchRisks");rewriteWorkbenchRisks_->setEditTriggers(QAbstractItemView::NoEditTriggers);rewriteWorkbenchRisks_->setSelectionMode(QAbstractItemView::NoSelection);rewriteWorkbenchRisks_->setHorizontalHeaderLabels({tr("步骤"),tr("影响"),tr("状态")});reviewPathTable(rewriteWorkbenchRisks_);rewriteWorkbenchRisks_->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);rewriteWorkbenchRisks_->verticalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);rewriteWorkbenchRisks_->setWordWrap(true);
    const QStringList names={tr("历史遍历"),tr("引用变化"),tr("备份与回退")},risks={tr("可能生成不同提交"),tr("可能影响本地引用"),tr("需要独立副本")},states={tr("高风险；未执行"),tr("待审查；未执行"),tr("未确认；未备份")};
    for(int i=0;i<3;++i){rewriteWorkbenchRisks_->setItem(i,0,new QTableWidgetItem(names[i]));rewriteWorkbenchRisks_->setItem(i,1,new QTableWidgetItem(risks[i]));rewriteWorkbenchRisks_->setItem(i,2,new QTableWidgetItem(states[i]));}f.conditions->addWidget(rewriteWorkbenchRisks_,1);
    auto *note=label(tr("批量改写可能影响签名、标签与协作者。旧过滤接口和交互式变基并不等价；不传递过滤器、命令或脚本。"),"info");note->setWordWrap(true);f.conditions->addWidget(note);
    f.results->addWidget(label(tr("调用信息 / 检查结论"),"section"));
    rewriteWorkbenchProject_=new QPlainTextEdit;rewriteWorkbenchProject_->setObjectName("rewriteWorkbenchProject");rewriteWorkbenchProject_->setReadOnly(true);rewriteWorkbenchProject_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);rewriteWorkbenchProject_->setFixedHeight(rewriteWorkbenchProject_->fontMetrics().lineSpacing()*3+18);f.results->addWidget(rewriteWorkbenchProject_);
    rewriteWorkbenchStatus_=label({},"info");rewriteWorkbenchStatus_->setObjectName("rewriteWorkbenchStatus");rewriteWorkbenchStatus_->setWordWrap(true);rewriteWorkbenchStatus_->setTextFormat(Qt::PlainText);f.results->addWidget(rewriteWorkbenchStatus_);
    f.results->addWidget(label(tr("源 / 目标（打开时引用快照，手工选择）")));
    auto *selectors=new QHBoxLayout;f.results->addLayout(selectors);
    auto make=[&](const char *id,const QString &name){auto *combo=new QComboBox;combo->setObjectName(id);combo->setAccessibleName(name);combo->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);combo->setMinimumContentsLength(8);selectors->addWidget(combo,1);return combo;};
    rewriteWorkbenchFrom_=make("rewriteWorkbenchFrom",tr("明确选择源分支"));rewriteWorkbenchOnto_=make("rewriteWorkbenchOnto",tr("明确选择目标分支"));
    f.results->removeWidget(rewriteWorkbenchStatus_);f.results->addWidget(rewriteWorkbenchStatus_);
    rewriteWorkbenchRange_=new QPlainTextEdit;rewriteWorkbenchRange_->setObjectName("rewriteWorkbenchRange");rewriteWorkbenchRange_->setReadOnly(true);rewriteWorkbenchRange_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);rewriteWorkbenchRange_->setFixedHeight(rewriteWorkbenchRange_->fontMetrics().lineSpacing()*3+18);f.outer->insertWidget(f.outer->indexOf(f.split)+1,rewriteWorkbenchRange_);
    rewriteWorkbenchRefresh_=button(tr("重新检测"));rewriteWorkbenchRefresh_->setObjectName("rewriteWorkbenchRefresh");f.resultActions->addStretch();f.resultActions->addWidget(rewriteWorkbenchRefresh_);
    auto *command=commandPreviewLabel(tr("filter-branch · 旧版功能，仅说明"),"rewriteWorkbenchCommand");command->setTextFormat(Qt::PlainText);command->setTextInteractionFlags(Qt::TextSelectableByMouse);auto *pane=commandPreviewPane(command,"rewriteWorkbenchCommandPane");pane->setMaximumHeight(command->fontMetrics().lineSpacing()*2+20);f.actions->addWidget(pane,1);
    rewriteWorkbenchClose_=button(tr("返回历史"));rewriteWorkbenchClose_->setObjectName("rewriteWorkbenchClose");f.actions->addWidget(rewriteWorkbenchClose_);
    rewriteWorkbenchLog_=button(tr("操作日志"));rewriteWorkbenchLog_->setObjectName("rewriteWorkbenchLog");f.actions->addWidget(rewriteWorkbenchLog_);
    rewriteWorkbenchPlan_=button(tr("查看交互式变基"),true);rewriteWorkbenchPlan_->setObjectName("rewriteWorkbenchPlan");f.actions->addWidget(rewriteWorkbenchPlan_);
    pages_->addWidget(f.page);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,rewriteWorkbenchNav_,pages_,f.page);
    connect(rewriteWorkbenchRefresh_,&QPushButton::clicked,this,&MainWindow::submitRewriteWorkbench);
    connect(rewriteWorkbenchClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(rewriteWorkbenchFrom_,qOverload<int>(&QComboBox::currentIndexChanged),this,[this]{updateRewriteWorkbench();});
    connect(rewriteWorkbenchOnto_,qOverload<int>(&QComboBox::currentIndexChanged),this,[this]{updateRewriteWorkbench();});
    connect(rewriteWorkbenchPlan_,&QPushButton::clicked,this,[this]{
        QString from,to;if(!rewriteWorkbenchSelection(from,to))return;
        // Only explicitly selected immutable commit IDs are carried over.
        // The existing native plan independently resolves common base and
        // linear commits; it never performs a rewrite.
        const auto tree=rewriteWorkbenchTree_;pages_->setCurrentWidget(historyPage_);
        gitdock::v1::Request r;auto *q=r.mutable_rebase_plan();q->set_tree_id(tree);q->set_source_oid(utf8(from));q->set_target_oid(utf8(to));queue({Kind::RebasePlan,std::move(r)});
    });
    connect(rewriteWorkbenchLog_,&QPushButton::clicked,this,[this]{
        const auto record=rewriteWorkbenchAuditRecord();if(!record)return;const auto selected=*record;
        core_.taskAudit().showDialog(this,{}, {},&selected,[this,selected]{const auto current=rewriteWorkbenchAuditRecord();return current&&current->id==selected.id&&current->request==selected.request&&current->generation==selected.generation;});updateRewriteWorkbench();
    });
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=rewriteWorkbench_)clearRewriteWorkbench();updateRewriteWorkbench();});
    clearRewriteWorkbench();updateRewriteWorkbench();
}
void MainWindow::clearRewriteWorkbench(){
    if(!rewriteWorkbench_)return;
    rewriteWorkbenchTree_.clear();rewriteWorkbenchRoot_.clear();rewriteWorkbenchHead_.clear();rewriteWorkbenchGeneration_=0;rewriteWorkbenchRequest_=0;rewriteWorkbenchPending_=false;rewriteWorkbenchAuditId_.clear();rewriteWorkbenchObservation_.reset();
    const QSignalBlocker a(rewriteWorkbenchFrom_),b(rewriteWorkbenchOnto_);rewriteWorkbenchFrom_->clear();rewriteWorkbenchOnto_->clear();
    rewriteWorkbenchProject_->clear();rewriteWorkbenchProject_->setAccessibleDescription({});rewriteWorkbenchRange_->clear();rewriteWorkbenchStatus_->setText(tr("旧版组件尚未检测；不会执行改写。"));
}
bool MainWindow::rewriteWorkbenchScope()const{
    return rewriteWorkbench_&&pages_->currentWidget()==rewriteWorkbench_&&hasRepo_&&core_.ready()&&!rewriteWorkbenchTree_.empty()&&rewriteWorkbenchTree_==repo_.tree_id()&&rewriteWorkbenchRoot_==repo_.root()&&rewriteWorkbenchHead_==repo_.head_oid()&&rewriteWorkbenchGeneration_==generation_;
}
bool MainWindow::rewriteWorkbenchCurrent()const{
    return rewriteWorkbenchScope()&&!active_&&!pending_&&!rewriteWorkbenchPending_&&rewriteWorkbenchRequest_&&rewriteWorkbenchObservation_&&rewriteWorkbenchObservation_->tree_id()==rewriteWorkbenchTree_&&rewriteWorkbenchObservation_->kind()==gitdock::v1::MIGRATION_TOOL_KIND_FILTER_BRANCH;
}
bool MainWindow::rewriteWorkbenchSelection(QString &from,QString &to)const{
    if(!rewriteWorkbenchCurrent()||repo_.shallow()||repo_.branches_truncated())return false;
    auto chosen=[&](QComboBox *combo,QString &value){
        if(combo->currentIndex()<1)return false;
        value=combo->currentData().toString();const auto ref=combo->currentData(Qt::UserRole+1).toString();
        if(!fullStorageOid(value,repo_.object_format()=="sha256"?64:40)||!ref.startsWith("refs/heads/"))return false;
        int matches=0;for(const auto &branch:repo_.branches())if(qs(branch.name())==ref&&qs(branch.oid())==value)++matches;
        return matches==1;
    };
    return chosen(rewriteWorkbenchFrom_,from)&&chosen(rewriteWorkbenchOnto_,to)&&from!=to;
}
std::optional<TaskAudit::Record> MainWindow::rewriteWorkbenchAuditRecord(){
    if(!rewriteWorkbenchCurrent()||rewriteWorkbenchAuditId_.isEmpty())return {};
    const auto &audit=core_.taskAudit();if(!audit.fetchScopeMatches(rewriteWorkbenchTree_))return {};
    for(const auto &record:audit.records())if(record.id==rewriteWorkbenchAuditId_&&record.request==rewriteWorkbenchRequest_&&record.generation==rewriteWorkbenchGeneration_&&record.repository==audit.currentRepository()&&record.tree==audit.currentTree()&&record.action==int(gitdock::v1::Request::kMigrationTool)&&record.state==TaskAudit::Completed)return record;
    return {};
}
void MainWindow::openRewriteWorkbench(){
    if(!hasRepo_||!core_.ready()||active_||pending_||pages_->currentWidget()==rewriteWorkbench_)return;
    leavePreview();clearRewriteWorkbench();rewriteWorkbenchTree_=repo_.tree_id();rewriteWorkbenchRoot_=repo_.root();rewriteWorkbenchHead_=repo_.head_oid();rewriteWorkbenchGeneration_=generation_;
    rewriteWorkbenchProject_->setPlainText(visiblePath(normalizedMaintenancePath(qs(rewriteWorkbenchRoot_)))+"\n"+qs(repo_.head_ref())+"\n"+qs(rewriteWorkbenchHead_));rewriteWorkbenchProject_->setAccessibleDescription(qs(rewriteWorkbenchRoot_));
    {const QSignalBlocker a(rewriteWorkbenchFrom_),b(rewriteWorkbenchOnto_);
    rewriteWorkbenchFrom_->addItem(tr("选择源"),QString());rewriteWorkbenchOnto_->addItem(tr("选择目标"),QString());
    if(!repo_.branches_truncated()&&!repo_.shallow())for(const auto &branch:repo_.branches())if(qs(branch.name()).startsWith("refs/heads/")&&fullStorageOid(qs(branch.oid()),repo_.object_format()=="sha256"?64:40)){
        for(auto *combo:{rewriteWorkbenchFrom_,rewriteWorkbenchOnto_}){const auto name=visiblePath(qs(branch.name()));combo->addItem(name,qs(branch.oid()));combo->setItemData(combo->count()-1,qs(branch.name()),Qt::UserRole+1);combo->setItemData(combo->count()-1,QStringLiteral("<qt>%1<br>%2</qt>").arg(name.toHtmlEscaped(),qs(branch.oid())),Qt::ToolTipRole);}
    }}
    pages_->setCurrentWidget(rewriteWorkbench_);submitRewriteWorkbench();
}
void MainWindow::updateRewriteWorkbench(){
    if(!rewriteWorkbench_)return;
    rewriteWorkbenchNav_->setEnabled(hasRepo_&&core_.ready()&&!active_&&!pending_);
    if(pages_->currentWidget()!=rewriteWorkbench_)return;
    if(hasRepo_&&core_.ready()&&rewriteWorkbenchTree_==repo_.tree_id()&&rewriteWorkbenchRoot_==repo_.root()&&rewriteWorkbenchHead_==repo_.head_oid()&&active_&&active_->rewriteWorkbench&&rewriteWorkbenchPending_&&!pending_&&cancelSent_&&active_->request.generation()==rewriteWorkbenchGeneration_&&generation_!=rewriteWorkbenchGeneration_){
        rewriteWorkbenchGeneration_=generation_;rewriteWorkbenchObservation_.reset();rewriteWorkbenchRequest_=0;rewriteWorkbenchAuditId_.clear();rewriteWorkbenchStatus_->setText(tr("取消已请求；等待结束后重新检测。"));
    }
    const bool scoped=rewriteWorkbenchScope();if(!scoped){clearRewriteWorkbench();rewriteWorkbenchStatus_->setText(tr("仓库范围已失效；请返回后重新打开。"));}
    rewriteWorkbenchRefresh_->setEnabled(scoped&&!active_&&!pending_&&!rewriteWorkbenchPending_);
    const bool current=rewriteWorkbenchCurrent();rewriteWorkbenchFrom_->setEnabled(current);rewriteWorkbenchOnto_->setEnabled(current);
    QString from,to;const bool selected=rewriteWorkbenchSelection(from,to);rewriteWorkbenchPlan_->setEnabled(selected);rewriteWorkbenchLog_->setEnabled(rewriteWorkbenchAuditRecord().has_value());
    rewriteWorkbenchRange_->setPlainText(selected?tr("源：%1\n目标：%2\n在新草稿独立核验共同祖先及线性范围。").arg(from,to):tr("暂无可安全转换的范围。请手工选择不同的已知本地分支；相同尖端、浅克隆或不完整引用不支持。旧方案不等价。"));
}
void MainWindow::submitRewriteWorkbench(){
    updateRewriteWorkbench();if(!rewriteWorkbenchRefresh_->isEnabled())return;
    rewriteWorkbenchObservation_.reset();rewriteWorkbenchRequest_=0;rewriteWorkbenchAuditId_.clear();rewriteWorkbenchPending_=true;rewriteWorkbenchStatus_->setText(tr("正在检测旧版组件…"));
    QSet<QString> previous;for(const auto &record:core_.taskAudit().records())previous.insert(record.id);
    const QSignalBlocker a(rewriteWorkbenchFrom_),b(rewriteWorkbenchOnto_);rewriteWorkbenchFrom_->setCurrentIndex(0);rewriteWorkbenchOnto_->setCurrentIndex(0);
    gitdock::v1::Request r;auto *q=r.mutable_migration_tool();q->set_tree_id(rewriteWorkbenchTree_);q->set_kind(gitdock::v1::MIGRATION_TOOL_KIND_FILTER_BRANCH);
    rewriteWorkbenchGeneration_=generation_+1;Job job{Kind::MigrationTool,std::move(r)};job.rewriteWorkbench=true;queue(std::move(job));
    if(!active_||!active_->rewriteWorkbench||active_->request.generation()!=rewriteWorkbenchGeneration_||pages_->currentWidget()!=rewriteWorkbench_)return;
    const auto &audit=core_.taskAudit();QString newId;
    for(const auto &record:audit.records())if(!previous.contains(record.id)&&record.request==active_->request.request_id()&&record.generation==rewriteWorkbenchGeneration_&&record.tree==audit.currentTree()&&record.repository==audit.currentRepository()&&record.action==int(gitdock::v1::Request::kMigrationTool)&&record.state==TaskAudit::Submitted){if(!newId.isEmpty()){newId.clear();break;}newId=record.id;}
    rewriteWorkbenchAuditId_=newId;
}
void MainWindow::completeRewriteWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(pages_->currentWidget()!=rewriteWorkbench_){if(!active_&&!pending_&&job.request.generation()==generation_&&status_->text()==tr("正在查询…"))setStatus(tr("旧版诊断已结束；未应用旧结果。"));return;}
    if(!rewriteWorkbenchPending_)return;rewriteWorkbenchPending_=false;
    auto terminal=[this](const QString &message){rewriteWorkbenchStatus_->setText(message);if(!active_&&!pending_)setStatus(message);};
    if(!current||!rewriteWorkbenchScope()||job.request.generation()!=rewriteWorkbenchGeneration_||!job.request.has_migration_tool()||job.request.migration_tool().tree_id()!=rewriteWorkbenchTree_||job.request.migration_tool().kind()!=gitdock::v1::MIGRATION_TOOL_KIND_FILTER_BRANCH){terminal(tr("旧诊断已失效；请重新检测。"));return;}
    if(r.has_failure()||!r.has_migration_tool()){terminal(tr("旧版组件检测未完成；状态未知。"));return;}
    const auto &v=r.migration_tool();
    if(v.tree_id()!=rewriteWorkbenchTree_||v.kind()!=gitdock::v1::MIGRATION_TOOL_KIND_FILTER_BRANCH||v.command()!="filter-branch"||v.history_collected()||v.cvs_config_observed()||v.cvs_ref_mapping_observed()||v.cvs_local_modules_size()||v.cvs_include_count()||v.web_config_observed()||!v.web_address_state().empty()||!v.web_address().empty()||!v.web_scheme().empty()||!v.web_host().empty()||!v.web_port().empty()||v.web_include_count()){terminal(tr("诊断回应范围不匹配；状态未知。"));return;}
    rewriteWorkbenchObservation_=v;rewriteWorkbenchRequest_=r.request_id();
    terminal(tr("filter-branch 命令：%1；PATH 文件：%2。仅审阅旧方案，不自动执行改写；依赖、许可和启动状态未知。").arg(v.command_present()?tr("存在"):tr("未检测"),v.path_executable_visible()?tr("可见"):tr("未检测")));
}
