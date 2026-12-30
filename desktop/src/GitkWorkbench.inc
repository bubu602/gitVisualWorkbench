// GD160: capability observation and an actual built-in history fallback.
// External execution is permanently unavailable; original selection is immutable.
QByteArray MainWindow::gitkSelectedPath()const{
    const auto *item=files_->currentRow()>=0&&!files_->selectedItems().isEmpty()?files_->item(files_->currentRow(),0):nullptr;
    return item?item->data(Qt::UserRole).toByteArray():QByteArray{};
}
void MainWindow::buildGitkWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("外部历史浏览器 · 内置后备"),QStringLiteral("gitk · capability only"));gitkWorkbench_=f.page;f.page->setObjectName("gitkWorkbench");
    f.conditions->addWidget(label(tr("原选择 · 固定仓库与范围"),"section"));gitkContext_=new QPlainTextEdit;gitkContext_->setReadOnly(true);gitkContext_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);gitkContext_->setFixedHeight(122);f.conditions->addWidget(gitkContext_);
    gitkFileScope_=new QCheckBox(tr("明确选择固定提交的单文件历史"));gitkFileScope_->setObjectName("gitkWorkbenchFileScope");f.conditions->addWidget(gitkFileScope_);
    f.conditions->addWidget(label(tr("不启动外部程序。不改变检出。默认恢复原内置历史范围；文件后备仅限原所选提交和路径，不能以全量历史替代。"),"info"));gitkState_=label(tr("尚未检测本机组件。"),"info");gitkState_->setTextFormat(Qt::PlainText);f.conditions->addWidget(gitkState_);f.conditions->addStretch();
    f.results->addWidget(label(tr("本机能力 / 内置结果"),"section"));gitkFacts_=label(tr("外部程序启动状态未知。"),"info");gitkFacts_->setTextFormat(Qt::PlainText);f.results->addWidget(gitkFacts_);
    gitkRows_=new QTableWidget(0,3);gitkRows_->setObjectName("gitkWorkbenchRows");gitkRows_->setHorizontalHeaderLabels({tr("完整提交"),tr("提交说明"),tr("时间")});gitkRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);gitkRows_->setSelectionBehavior(QAbstractItemView::SelectRows);gitkRows_->setSelectionMode(QAbstractItemView::SingleSelection);gitkRows_->verticalHeader()->hide();gitkRows_->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);gitkRows_->setColumnWidth(0,360);gitkRows_->setColumnWidth(1,220);gitkRows_->setColumnWidth(2,150);f.results->addWidget(gitkRows_,1);
    gitkSelected_=new QLineEdit;gitkSelected_->setReadOnly(true);gitkSelected_->setPlaceholderText(tr("所选历史提交完整标识"));f.results->addWidget(gitkSelected_);
    auto *disabled=button(tr("启动外部浏览器（不可用）"));disabled->setObjectName("gitkWorkbenchDisabled");disabled->setEnabled(false);f.resultActions->addWidget(disabled);f.resultActions->addStretch();gitkOpen_=button(tr("查看所选提交"),true);f.resultActions->addWidget(gitkOpen_);
    auto *preview=commandPreviewLabel(tr("gitk · 不执行 · 内置历史仅只读"),"gitkWorkbenchCommand");f.actions->addWidget(commandPreviewPane(preview,"gitkWorkbenchCommandScroll"),1);gitkClose_=button(tr("取消 / 返回原历史"));gitkClose_->setObjectName("gitkWorkbenchClose");f.actions->addWidget(gitkClose_);gitkRun_=button(tr("检测本机能力"));gitkRun_->setObjectName("gitkWorkbenchRun");f.actions->addWidget(gitkRun_);gitkFallback_=button(tr("打开原范围内置历史"),true);gitkFallback_->setObjectName("gitkWorkbenchFallback");f.actions->addWidget(gitkFallback_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,gitkWorkbenchNav_,pages_,f.page);
    connect(gitkFileScope_,&QCheckBox::toggled,this,[this]{invalidateGitkWorkbench();updateGitkWorkbench();});connect(gitkRun_,&QPushButton::clicked,this,&MainWindow::submitGitkCapability);
    connect(gitkClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(gitkFallback_,&QPushButton::clicked,this,[this]{if(!gitkWorkbenchCurrent())return;if(gitkFileScope_->isChecked())submitGitkFileHistory();else pages_->setCurrentWidget(historyPage_);});
    connect(gitkRows_,&QTableWidget::itemSelectionChanged,this,&MainWindow::updateGitkSelection);
    connect(gitkOpen_,&QPushButton::clicked,this,[this]{const int row=gitkRows_->currentRow();if(!gitkWorkbenchCurrent()||!gitkFileResult_||row<0||row>=gitkFileResult_->revisions_size()||gitkRows_->selectedItems().isEmpty())return;const auto oid=qs(gitkFileResult_->revisions(row).oid());pages_->setCurrentWidget(historyPage_);openListedDetail(oid);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==gitkWorkbench_;if(gitkVisible_&&!now){invalidateGitkWorkbench();gitkTree_.clear();gitkRoot_.clear();gitkHead_.clear();gitkRange_.clear();gitkDetail_.clear();gitkBase_.clear();gitkPath_.clear();gitkContext_->clear();gitkContext_->setAccessibleDescription({});}gitkVisible_=now;updateGitkWorkbench();});updateGitkWorkbench();
}
bool MainWindow::gitkOriginCurrent()const{
    return gitkWorkbench_&&pages_->currentWidget()==gitkWorkbench_&&hasRepo_&&!gitkTree_.empty()&&gitkTree_==repo_.tree_id()&&gitkRoot_==repo_.root()&&gitkHead_==repo_.head_oid()&&gitkRange_==scope_->currentData().toString()&&gitkDetail_==detailOid_&&gitkBase_==baseOid_&&gitkPath_==gitkSelectedPath();
}
bool MainWindow::gitkFileEligible()const{return !repo_.shallow()&&!gitkPath_.isEmpty()&&gitkPath_.size()<=4096&&queryPageOid(utf8(gitkDetail_),repo_.object_format());}
bool MainWindow::gitkWorkbenchCurrent()const{
    return gitkOriginCurrent()&&!active_&&!pending_&&gitkPendingKind_==0&&gitkCapability_&&gitkGeneration_==generation_&&gitkCapability_->tree_id()==gitkTree_&&gitkCapability_->kind()==gitdock::v1::MIGRATION_TOOL_KIND_GITK;
}
void MainWindow::openGitkWorkbench(){
    if(!hasRepo_||active_||pending_||!gitkWorkbench_||pages_->currentWidget()!=historyPage_)return;invalidateGitkWorkbench();gitkTree_=repo_.tree_id();gitkRoot_=repo_.root();gitkHead_=repo_.head_oid();gitkRange_=scope_->currentData().toString();gitkDetail_=detailOid_;gitkBase_=baseOid_;gitkPath_=gitkSelectedPath();{QSignalBlocker b(gitkFileScope_);gitkFileScope_->setChecked(false);}
    gitkContext_->setPlainText(tr("项目：%1\n打开时 HEAD：%2\n原历史范围：%3\n原选中版本：%4\n原选中路径：%5").arg(visiblePath(normalizedMaintenancePath(qs(gitkRoot_))),qs(gitkHead_),gitkRange_.isEmpty()?tr("原内置范围（默认）"):gitkRange_,gitkDetail_.isEmpty()?tr("未选择"):gitkDetail_,gitkPath_.isEmpty()?tr("未选择"):visiblePath(QString::fromUtf8(gitkPath_))));gitkContext_->setAccessibleDescription(qs(gitkRoot_));pages_->setCurrentWidget(gitkWorkbench_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(gitkWorkbenchNav_,0,6);updateGitkWorkbench();
}
void MainWindow::invalidateGitkWorkbench(){
    if(!gitkWorkbench_)return;const bool own=gitkPendingKind_&&active_&&!pending_&&active_->request.generation()==gitkGeneration_&&generation_==gitkGeneration_&&((gitkPendingKind_==1&&active_->kind==Kind::GitkWorkbenchCapability&&active_->request.migration_tool().tree_id()==gitkTree_&&active_->request.migration_tool().kind()==gitdock::v1::MIGRATION_TOOL_KIND_GITK)||(gitkPendingKind_==2&&active_->kind==Kind::GitkWorkbenchFileHistory&&active_->request.file_history().tree_id()==gitkTree_&&active_->request.file_history().oid()==utf8(gitkDetail_)&&active_->request.file_history().path_key()==gitkPath_.toStdString()));gitkPendingKind_=0;gitkGeneration_=0;gitkCapability_.reset();gitkFileResult_.reset();if(own){++generation_;cancelActive();}gitkRows_->setRowCount(0);gitkSelected_->clear();gitkFacts_->setText(tr("外部程序启动状态未知；没有原生结果。"));gitkState_->setText(tr("选择变化，需要显式重新检测。"));
}
void MainWindow::updateGitkWorkbench(){
    if(!gitkWorkbench_)return;if((gitkPendingKind_||gitkCapability_)&&(!gitkOriginCurrent()||gitkGeneration_!=generation_))invalidateGitkWorkbench();const bool visible=pages_->currentWidget()==gitkWorkbench_,current=gitkOriginCurrent();
    gitkWorkbenchNav_->setEnabled(hasRepo_&&!active_&&pages_->currentWidget()==historyPage_);gitkFileScope_->setEnabled(current&&gitkFileEligible());gitkRun_->setEnabled(current&&!active_&&!pending_);gitkFallback_->setText(gitkFileScope_->isChecked()?tr("读取固定文件历史"):tr("打开原范围内置历史"));gitkFallback_->setEnabled(gitkWorkbenchCurrent()&&(!gitkFileScope_->isChecked()||gitkFileEligible()));updateGitkSelection();if(visible&&hasRepo_&&!active_&&!pending_&&!gitkPendingKind_)setStatus(gitkState_->text());
}
void MainWindow::submitGitkCapability(){
    if(!gitkOriginCurrent()||active_||pending_)return;invalidateGitkWorkbench();gitkPendingKind_=1;gitkGeneration_=generation_+1;gitkState_->setText(tr("正在检测本机组件；不启动外部浏览器。"));gitdock::v1::Request r;auto *q=r.mutable_migration_tool();q->set_tree_id(gitkTree_);q->set_kind(gitdock::v1::MIGRATION_TOOL_KIND_GITK);queue({Kind::GitkWorkbenchCapability,std::move(r)});
}
void MainWindow::submitGitkFileHistory(){
    if(!gitkWorkbenchCurrent()||!gitkFileScope_->isChecked()||!gitkFileEligible())return;gitkRows_->setRowCount(0);gitkSelected_->clear();gitkFileResult_.reset();gitkPendingKind_=2;gitkGeneration_=generation_+1;gitkState_->setText(tr("正在读取原选中固定提交与路径的历史；不读取工作树。"));gitdock::v1::Request r;auto *q=r.mutable_file_history();q->set_tree_id(gitkTree_);q->set_oid(utf8(gitkDetail_));q->set_path_key(gitkPath_.constData(),size_t(gitkPath_.size()));queue({Kind::GitkWorkbenchFileHistory,std::move(r)});
}
void MainWindow::failGitkWorkbench(){
    if(!gitkPendingKind_||gitkGeneration_!=generation_)return;invalidateGitkWorkbench();gitkState_->setText(tr("读取未完成；未启动外部程序，不使用其他范围替代。"));updateGitkWorkbench();
}
void MainWindow::showGitkCapability(const gitdock::v1::MigrationToolQuery &q,const gitdock::v1::MigrationTool &v,bool canceled){
    if(canceled||!gitkOriginCurrent()||gitkPendingKind_!=1||gitkGeneration_!=generation_||q.tree_id()!=gitkTree_||q.kind()!=gitdock::v1::MIGRATION_TOOL_KIND_GITK){invalidateGitkWorkbench();updateGitkWorkbench();return;}
    if(v.tree_id()!=q.tree_id()||v.kind()!=q.kind()||v.command()!="gitk"||v.git_version().empty()||v.git_version().size()>256||v.history_collected()||v.cvs_config_observed()||v.cvs_ref_mapping_observed()||v.cvs_local_modules_size()||v.cvs_include_count()||v.web_config_observed()||!v.web_address_state().empty()||!v.web_address().empty()||!v.web_scheme().empty()||!v.web_host().empty()||!v.web_port().empty()||v.web_include_count()){failGitkWorkbench();return;}
    gitkPendingKind_=0;gitkCapability_=v;
    gitkFacts_->setText(tr("Git：%1 · gitk\n命令清单：%2；PATH 文件：%3。未验证依赖完整性或启动成功；未采集外部历史。").arg(qs(v.git_version()),v.command_present()?tr("存在"):tr("未检测到"),v.path_executable_visible()?tr("可见"):tr("未检测到")));
    gitkState_->setText(tr("本机能力观察完成；内置历史可显式返回，未启动外部程序。"));updateGitkWorkbench();
}
void MainWindow::showGitkFileHistory(const gitdock::v1::FileHistoryQuery &q,const gitdock::v1::FileHistoryResults &v,bool canceled){
    if(canceled||!gitkOriginCurrent()||gitkPendingKind_!=2||gitkGeneration_!=generation_||!gitkCapability_||!gitkFileScope_->isChecked()||q.tree_id()!=gitkTree_||q.oid()!=utf8(gitkDetail_)||q.path_key()!=gitkPath_.toStdString()){invalidateGitkWorkbench();updateGitkWorkbench();return;}
    bool ok=v.tree_id()==q.tree_id()&&v.oid()==q.oid()&&v.path_key()==q.path_key()&&v.revisions_size()>=1&&v.revisions_size()<=100&&(!v.truncated()||v.revisions_size()==100);QSet<QString> seen;for(const auto &r:v.revisions()){const auto id=qs(r.oid());ok &= queryPageOid(r.oid(),repo_.object_format())&&!seen.contains(id);seen.insert(id);}
    if(!ok){failGitkWorkbench();return;}gitkPendingKind_=0;gitkFileResult_=v;gitkRows_->setRowCount(v.revisions_size());for(int i=0;i<v.revisions_size();++i){const auto &r=v.revisions(i);const QStringList cols{qs(r.oid()),qs(r.subject()),qs(r.authored_at())};for(int j=0;j<3;++j){auto *item=new QTableWidgetItem(cols[j]);item->setToolTip(cols[j]);item->setData(Qt::UserRole,cols[j]);gitkRows_->setItem(i,j,item);}}gitkRows_->clearSelection();gitkState_->setText(tr("原选中固定文件历史：%1 条%2；改名启发式，非完整合并谱系；未更改检出。").arg(v.revisions_size()).arg(v.truncated()?tr("（达到上限）"):QString{}));updateGitkWorkbench();
}
void MainWindow::updateGitkSelection(){
    if(!gitkRows_)return;const int row=gitkRows_->currentRow();const bool selected=gitkWorkbenchCurrent()&&gitkFileResult_&&row>=0&&row<gitkFileResult_->revisions_size()&&!gitkRows_->selectedItems().isEmpty();gitkOpen_->setEnabled(selected);gitkSelected_->setText(selected?qs(gitkFileResult_->revisions(row).oid()):QString{});
}
