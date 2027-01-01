// GD124: the real bounded integrity receipt in the live shell. Existing
// quick/historical reports keep their own routes; no source cleanup action.
void MainWindow::buildIntegrityWorkbench(){
    using namespace gitdock::v1;
    auto f=makeReadOnlyQueryFrame(pages_,tr("仓库完整性"),QStringLiteral("git fsck · GD-124"));integrityWorkbench_=f.page;f.page->setObjectName("integrityWorkbench");
    // Keep both the real selected row and full-width OID footer reachable
    // at compact viewport sizes. Avoid duplicate tall summary text blocks.
    f.outer->setContentsMargins(12,8,12,8);f.outer->setSpacing(5);
    f.conditions->setContentsMargins(6,4,6,4);f.conditions->setSpacing(6);
    f.results->setContentsMargins(6,4,6,4);f.results->setSpacing(4);
    f.conditions->addWidget(label(tr("校验范围"),"section"));f.conditions->addWidget(label(tr("当前已打开直接仓库 / 私有副本")));
    integritySource_=new QPlainTextEdit;integritySource_->setObjectName("integrityWorkbenchSource");integritySource_->setReadOnly(true);integritySource_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);integritySource_->setFixedHeight(integritySource_->fontMetrics().lineSpacing()*3+14);f.conditions->addWidget(integritySource_);
    f.conditions->addWidget(label(tr("报告级别")));f.conditions->addWidget(label(tr("限定范围完整检查（非全仓库健康证明）")));
    integrityReach_=new QCheckBox(tr("验证可达性"));integrityReach_->setObjectName("integrityWorkbenchReach");integrityReach_->setChecked(true);f.conditions->addWidget(integrityReach_);
    integrityIgnore_=new QCheckBox(tr("忽略引用日志"));integrityIgnore_->setObjectName("integrityWorkbenchIgnore");f.conditions->addWidget(integrityIgnore_);
    auto *boundary=label(tr("直接对象库、已安全捕获的引用与暂存索引。间接、共享、浅克隆、部分克隆不支持。未采集全仓库健康证明；不执行回收、修复或网络操作。"),"info");boundary->setTextFormat(Qt::PlainText);boundary->setWordWrap(true);f.conditions->addWidget(boundary);f.conditions->addStretch();
    integrityStatus_=label(tr("请明确执行当前范围的只读校验。"),"section");integrityStatus_->setObjectName("integrityWorkbenchStatus");integrityStatus_->setTextFormat(Qt::PlainText);integrityStatus_->setWordWrap(true);f.results->addWidget(integrityStatus_);
    integritySummary_=label(tr("检查汇总 · 待校验"),"section");integritySummary_->setObjectName("integrityWorkbenchSummary");integritySummary_->setTextFormat(Qt::PlainText);integritySummary_->setWordWrap(true);f.results->addWidget(integritySummary_);
    integrityFacts_=new QTableWidget(0,3);integrityFacts_->setObjectName("integrityWorkbenchFacts");integrityFacts_->setHorizontalHeaderLabels({tr("项目"),tr("实际结果"),tr("状态")});integrityFacts_->setSelectionMode(QAbstractItemView::NoSelection);integrityFacts_->setEditTriggers(QAbstractItemView::NoEditTriggers);integrityFacts_->verticalHeader()->hide();integrityFacts_->verticalHeader()->setMinimumSectionSize(18);integrityFacts_->verticalHeader()->setDefaultSectionSize(20);integrityFacts_->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);integrityFacts_->setFixedHeight(110);f.results->addWidget(integrityFacts_);
    auto *filters=new QHBoxLayout;f.results->addLayout(filters);
    integrityFilter_=new QComboBox;integrityFilter_->setObjectName("integrityWorkbenchFilter");
    integrityFilter_->addItem(tr("全部问题"),0);integrityFilter_->addItem(tr("悬空"),MAINTENANCE_INTEGRITY_KIND_DANGLING);integrityFilter_->addItem(tr("不可达"),MAINTENANCE_INTEGRITY_KIND_UNREACHABLE);integrityFilter_->addItem(tr("缺失"),MAINTENANCE_INTEGRITY_KIND_MISSING);integrityFilter_->addItem(tr("损坏或错误"),MAINTENANCE_INTEGRITY_KIND_DAMAGED);integrityFilter_->addItem(tr("警告 / 其他"),MAINTENANCE_INTEGRITY_KIND_WARNING);filters->addWidget(integrityFilter_,1);
    integrityDangling_=button(tr("悬空提交"));integrityDangling_->setObjectName("integrityWorkbenchDangling");filters->addWidget(integrityDangling_);
    integrityRows_=new QTableWidget(0,3);integrityRows_->setObjectName("integrityWorkbenchRows");integrityRows_->setHorizontalHeaderLabels({tr("问题"),tr("对象类型"),tr("完整对象标识")});integrityRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);integrityRows_->setSelectionBehavior(QAbstractItemView::SelectRows);integrityRows_->setSelectionMode(QAbstractItemView::SingleSelection);integrityRows_->verticalHeader()->hide();integrityRows_->horizontalHeader()->setMinimumSectionSize(40);
    integrityRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);integrityRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);integrityRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);
    integrityRows_->setTextElideMode(Qt::ElideRight);integrityRows_->setMinimumHeight(integrityRows_->fontMetrics().lineSpacing()*3+24);integrityRows_->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);f.results->addWidget(integrityRows_,1);
    integrityObjectReadAction_=new QAction(tr("只读核对所选对象元数据"),integrityRows_);integrityObjectReadAction_->setObjectName("integrityWorkbenchObjectRead");
    integrityObjectReadAction_->setToolTip(tr("读取所选完整对象标识、类型及大小；不执行修复。"));
    integrityRows_->addAction(integrityObjectReadAction_);integrityRows_->setContextMenuPolicy(Qt::ActionsContextMenu);
    integrityRows_->setAccessibleDescription(tr("选择诊断对象后右键或双击，可单独读取元数据；原报告不变。"));
    connect(integrityObjectReadAction_,&QAction::triggered,this,&MainWindow::submitIntegrityObjectRead);
    connect(integrityRows_,&QTableWidget::cellDoubleClicked,this,[this](int row,int){if(row==integrityRows_->currentRow())submitIntegrityObjectRead();});
    integrityRawToggle_=button(tr("已脱敏诊断"));integrityRawToggle_->setObjectName("integrityWorkbenchRawToggle");f.results->addWidget(integrityRawToggle_);
    integrityRaw_=new QPlainTextEdit;integrityRaw_->setObjectName("integrityWorkbenchRaw");integrityRaw_->setReadOnly(true);integrityRaw_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);integrityRaw_->setPlaceholderText(tr("原始进程输出未采集；只显示已核验的结构化诊断"));integrityRaw_->hide();f.results->addWidget(integrityRaw_,1);
    integritySelected_=new QPlainTextEdit;integritySelected_->setObjectName("integrityWorkbenchSelected");integritySelected_->setReadOnly(true);integritySelected_->setAccessibleName(tr("所选完整对象标识"));integritySelected_->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));integritySelected_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);integritySelected_->setFixedHeight(integritySelected_->fontMetrics().lineSpacing()*2+22);integritySelected_->setHorizontalScrollBarPolicy(Qt::ScrollBarAsNeeded);integritySelected_->setVerticalScrollBarPolicy(Qt::ScrollBarAsNeeded);integritySelected_->setPlaceholderText(tr("选择问题后显示完整对象标识"));f.resultActions->addWidget(integritySelected_,1);
    integrityCopy_=button(tr("复制标识"));integrityCopy_->setObjectName("integrityWorkbenchCopy");f.resultActions->addWidget(integrityCopy_);
    integrityLocate_=button(tr("定位对象"));integrityLocate_->setObjectName("integrityWorkbenchLocate");f.resultActions->addWidget(integrityLocate_);
    integrityCommand_=commandPreviewLabel({}, "integrityWorkbenchCommand");integrityCommand_->setTextFormat(Qt::PlainText);f.actions->addWidget(commandPreviewPane(integrityCommand_,"integrityWorkbenchCommandPane"),1);
    auto *close=button(tr("返回历史"));close->setObjectName("integrityWorkbenchClose");f.actions->addWidget(close);
    integrityRun_=button(tr("执行只读校验"),true);integrityRun_->setObjectName("integrityWorkbenchRun");f.actions->addWidget(integrityRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,integrityWorkbenchNav_,pages_,f.page);
    auto changed=[this]{if(pages_->currentWidget()==integrityWorkbench_){invalidateIntegrityWorkbench();updateIntegrityWorkbench();}};
    connect(integrityReach_,&QCheckBox::toggled,this,changed);connect(integrityIgnore_,&QCheckBox::toggled,this,changed);
    connect(integrityFilter_,&QComboBox::currentIndexChanged,this,[this]{integrityCommitsOnly_=false;filterIntegrityWorkbench();});
    connect(integrityDangling_,&QPushButton::clicked,this,[this]{if(!integrityWorkbenchCurrent())return;{QSignalBlocker b(integrityFilter_);integrityFilter_->setCurrentIndex(1);}integrityCommitsOnly_=true;filterIntegrityWorkbench();});
    connect(integrityRows_,&QTableWidget::itemSelectionChanged,this,&MainWindow::integritySelectionChanged);
    connect(integrityRows_,&QTableWidget::currentCellChanged,this,&MainWindow::integritySelectionChanged);
    connect(integrityRawToggle_,&QPushButton::clicked,this,[this]{if(integrityWorkbenchCurrent())integrityRaw_->setVisible(!integrityRaw_->isVisible());});
    connect(integrityCopy_,&QPushButton::clicked,this,[this]{const auto oid=integrityWorkbenchSelectedOid();if(!oid.isEmpty())QApplication::clipboard()->setText(oid);});
    connect(integrityLocate_,&QPushButton::clicked,this,[this]{
        const auto oid=integrityWorkbenchSelectedOid();const auto tree=integrityTree_;
        if(oid.isEmpty()||active_||pending_)return;openObjectQueryPage();
        if(hasRepo_&&!active_&&!pending_&&repo_.tree_id()==tree&&pages_->currentWidget()==objectQueryPage_){
            objectQueryOid_->setText(oid);objectQueryStatus_->setText(tr("已定位所选诊断对象；确认后单独读取。"));setStatus(objectQueryStatus_->text());updateObjectQueryPage();
        }
    });
    connect(integrityRun_,&QPushButton::clicked,this,&MainWindow::submitIntegrityWorkbench);connect(close,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{
        const bool now=pages_->currentWidget()==integrityWorkbench_;
        if(integrityVisible_&&!now){integrityVisible_=false;integrityTree_.clear();invalidateIntegrityWorkbench();integritySource_->clear();}
        integrityVisible_=now;updateIntegrityWorkbench();
    });updateIntegrityWorkbench();
}
void MainWindow::openIntegrityWorkbench(){
    if(!hasRepo_||active_||pending_||!integrityWorkbench_||pages_->currentWidget()==integrityWorkbench_)return;
    leavePreview();invalidateIntegrityWorkbench();integrityTree_=repo_.tree_id();
    {QSignalBlocker a(integrityReach_),b(integrityIgnore_),c(integrityFilter_);integrityReach_->setChecked(true);integrityIgnore_->setChecked(false);integrityFilter_->setCurrentIndex(0);}
    integritySource_->setPlainText(visiblePath(qs(repo_.root())));integrityStatus_->setText(tr("请明确执行当前范围的只读校验。"));
    pages_->setCurrentWidget(integrityWorkbench_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(integrityWorkbenchNav_,0,6);updateIntegrityWorkbench();
}
void MainWindow::invalidateIntegrityWorkbench(){
    if(!integrityWorkbench_)return;
    const bool own=integrityQuery_&&active_&&!pending_&&active_->kind==Kind::IntegrityWorkbench&&active_->request.request_id()==integrityRequest_&&active_->request.generation()==integrityGeneration_&&generation_==integrityGeneration_&&active_->request.maintenance_integrity().SerializeAsString()==integrityQuery_->SerializeAsString();
    retireIntegrityObjectRead();integrityReportSource_.clear();integrityDisplayGeneration_=0;
    ++integrityEpoch_;integrityQuery_.reset();integrityResult_.reset();integrityRequest_=integrityGeneration_=integritySubmittedEpoch_=0;integrityCommitsOnly_=false;
    {QSignalBlocker a(integrityRows_),b(integrityFilter_);integrityRows_->setRowCount(0);integrityFilter_->setCurrentIndex(0);}
    integrityFacts_->setRowCount(0);integritySelected_->clear();integrityRaw_->clear();integrityRaw_->hide();integritySummary_->setText(tr("检查汇总 · 待校验"));integrityStatus_->setText(tr("选择已变化；旧结果已失效，请明确重新校验。"));
    if(own){++generation_;cancelActive();}
}
bool MainWindow::integrityReportDisplayCurrent() const{
    // The scan receipt keeps its original request/generation. Only an
    // explicitly selected metadata read advances this presentation epoch.
    return hasRepo_&&handshaken_&&core_.ready()&&!pending_&&(!active_||active_->kind==Kind::IntegrityObjectRead)&&
        pages_->currentWidget()==integrityWorkbench_&&integrityTree_==repo_.tree_id()&&integrityQuery_&&integrityResult_&&integrityRequest_>0&&
        integrityDisplayGeneration_==generation_&&integrityReportSource_.size()==32&&integrityReportSource_==componentIntegritySourceDigest()&&
        integritySubmittedEpoch_==integrityEpoch_&&integrityQuery_->tree_id()==integrityTree_&&integrityQuery_->reachability()==integrityReach_->isChecked()&&
        integrityQuery_->ignore_reflogs()==integrityIgnore_->isChecked()&&integrityResult_->tree_id()==integrityTree_&&
        integrityResult_->reachability()==integrityQuery_->reachability()&&integrityResult_->ignore_reflogs()==integrityQuery_->ignore_reflogs();
}
bool MainWindow::integrityWorkbenchCurrent() const{return !active_&&integrityReportDisplayCurrent();}
const gitdock::v1::MaintenanceIntegrityRow *MainWindow::integritySelectedRow() const{
    if(!integrityReportDisplayCurrent())return nullptr;
    const auto selected=integrityRows_->selectionModel()->selectedRows();const int row=integrityRows_->currentRow();
    if(selected.size()!=1||row<0||row>=integrityResult_->rows_size()||row>=integrityRows_->rowCount()||selected.front().row()!=row||integrityRows_->isRowHidden(row))return nullptr;
    const auto &entry=integrityResult_->rows(row);const auto exact=qs(entry.oid());
    const auto *oid=integrityRows_->item(row,2),*type=integrityRows_->item(row,1);
    if(!oid||!type||!queryPageOid(entry.oid(),repo_.object_format())||oid->text()!=exact||oid->data(Qt::UserRole).toString()!=exact||
       type->text()!=qs(entry.object_type())||type->data(Qt::UserRole).toString()!=type->text())return nullptr;
    return &entry;
}
QString MainWindow::integrityWorkbenchSelectedOid() const{
    const auto *row=integritySelectedRow();return row?qs(row->oid()):QString{};
}
void MainWindow::retireIntegrityObjectRead(){
    integrityObjectSelection_.reset();
    if(auto *dialog=integrityObjectDialog_.data()){integrityObjectDialog_.clear();dialog->reject();}
}
void MainWindow::integritySelectionChanged(){
    const auto *row=integritySelectedRow();
    if(integrityObjectSelection_&&(!row||row->SerializeAsString()!=integrityObjectSelection_->row)){
        retireIntegrityObjectRead();
        // Keep the genuine scan and newly selected row. Drain the old
        // passive query without dispatching another or changing the report.
        integrityStatus_->setText(tr("对象选择已变化；旧元数据不再适用，请明确读取当前选择。"));
    }
    updateIntegrityWorkbench();
}
void MainWindow::submitIntegrityObjectRead(){
    updateIntegrityWorkbench();
    const auto *row=integritySelectedRow();
    if(!row||!integrityWorkbenchCurrent()||!integrityObjectReadAction_->isEnabled())return;
    retireIntegrityObjectRead();
    IntegrityObjectSelection selection;
    selection.query.set_tree_id(integrityTree_);selection.query.set_oid(row->oid());selection.row=row->SerializeAsString();
    selection.scanRequest=integrityRequest_;selection.scanGeneration=integrityGeneration_;selection.scanEpoch=integrityEpoch_;
    selection.source=integrityReportSource_;selection.request=id_+1;selection.generation=generation_+1;
    integrityDisplayGeneration_=selection.generation;integrityObjectSelection_=selection;
    integrityStatus_->setText(tr("正在只读核对所选对象元数据；原完整性报告仍是此前观察。"));
    gitdock::v1::Request request;*request.mutable_object_metadata()=selection.query;
    queue({Kind::IntegrityObjectRead,std::move(request)});
}
bool MainWindow::integrityObjectReadOwns(const Job &job) const{
    const auto *row=integritySelectedRow();
    return row&&integrityObjectSelection_&&job.kind==Kind::IntegrityObjectRead&&job.request.has_object_metadata()&&
        job.request.request_id()==integrityObjectSelection_->request&&job.request.generation()==integrityObjectSelection_->generation&&
        job.request.object_metadata().SerializeAsString()==integrityObjectSelection_->query.SerializeAsString()&&
        integrityObjectSelection_->scanRequest==integrityRequest_&&integrityObjectSelection_->scanGeneration==integrityGeneration_&&
        integrityObjectSelection_->scanEpoch==integrityEpoch_&&integrityObjectSelection_->source==integrityReportSource_&&
        row->SerializeAsString()==integrityObjectSelection_->row;
}
void MainWindow::completeIntegrityObjectRead(const Job &job,const gitdock::v1::Response &r,bool current){
    // Old native responses belong only to the retired selection. They may
    // finish the task audit, but cannot change the new row or open a modal.
    if(!integrityObjectReadOwns(job))return;
    const auto *row=integritySelectedRow();const auto &v=r.object_metadata();
    const bool kind=v.object_type()=="commit"||v.object_type()=="tree"||v.object_type()=="blob"||v.object_type()=="tag";
    if(!current||r.request_id()!=job.request.request_id()||r.generation()!=job.request.generation()||!r.has_object_metadata()||v.has_preview()||v.tree_id()!=integrityTree_||v.oid()!=row->oid()||!kind||
       (!row->object_type().empty()&&v.object_type()!=row->object_type())){
        retireIntegrityObjectRead();integrityStatus_->setText(tr("当前对象元数据未核验；不提供修复或完整健康结论。"));updateIntegrityWorkbench();return;
    }
    integrityStatus_->setText(tr("当前所选对象元数据已读取；原完整性报告不重新校验。"));
    const auto completed=job;const auto data=v;
    QTimer::singleShot(0,this,[this,completed,data]{
        if(!active_&&!pending_&&integrityObjectReadOwns(completed))showIntegrityObjectRead(data);
    });
}
void MainWindow::showIntegrityObjectRead(const gitdock::v1::ObjectMetadata &v){
    if(integrityObjectDialog_||!integrityObjectSelection_||!integrityWorkbenchCurrent())return;
    auto *dialog=new QDialog(this);integrityObjectDialog_=dialog;dialog->setAttribute(Qt::WA_DeleteOnClose);
    dialog->setObjectName("integritySelectedObjectDialog");dialog->setWindowTitle(tr("所选诊断对象 · 只读元数据"));dialog->resize(760,360);
    auto *layout=column(dialog,10);auto *detail=new QPlainTextEdit(dialog);detail->setReadOnly(true);detail->setObjectName("integritySelectedObjectMetadata");
    detail->setPlainText(tr("完整对象标识：\n%1\n对象类型：%2\n大小（字节）：%3\n此为单独对象读取，不是完整性再校验或修复。").arg(qs(v.oid()),qs(v.object_type())).arg(qulonglong(v.size())));layout->addWidget(detail);
    auto *close=new QDialogButtonBox(QDialogButtonBox::Close,dialog);layout->addWidget(close);connect(close,&QDialogButtonBox::rejected,dialog,&QDialog::reject);
    connect(dialog,&QDialog::finished,this,[this,dialog]{if(integrityObjectDialog_.data()==dialog)integrityObjectDialog_.clear();});
    dialog->open();
}
void MainWindow::updateIntegrityWorkbench(){
    if(!integrityWorkbench_)return;const bool visible=pages_->currentWidget()==integrityWorkbench_;
    integrityWorkbenchNav_->setEnabled(hasRepo_&&!active_);if(!visible)return;
    const bool scope=hasRepo_&&handshaken_&&core_.ready()&&!integrityTree_.empty()&&integrityTree_==repo_.tree_id();
    if((integrityQuery_||integrityResult_)&&(!scope||integrityDisplayGeneration_!=generation_||integritySubmittedEpoch_!=integrityEpoch_||integrityReportSource_!=componentIntegritySourceDigest()))invalidateIntegrityWorkbench();
    if(!scope){integritySource_->clear();integrityStatus_->setText(tr("仓库或连接已变化；返回历史并重新打开校验页。"));}
    integrityReach_->setEnabled(scope);integrityIgnore_->setEnabled(scope);integrityRun_->setEnabled(scope&&!active_&&!pending_);
    const bool current=integrityWorkbenchCurrent();integrityFilter_->setEnabled(current);integrityDangling_->setEnabled(current&&integrityResult_->reachability());integrityRawToggle_->setEnabled(current);
    const auto oid=integrityWorkbenchSelectedOid();integrityCopy_->setEnabled(current&&!oid.isEmpty());integrityLocate_->setEnabled(current&&!oid.isEmpty());
    integrityObjectReadAction_->setEnabled(current&&!oid.isEmpty());if(integritySelected_->toPlainText()!=oid)integritySelected_->setPlainText(oid);
    integrityCommand_->setText(tr("git fsck --full · 私有对象副本 · %1 · %2").arg(integrityReach_->isChecked()?tr("验证可达性"):tr("不报告悬空"),integrityIgnore_->isChecked()?tr("排除日志根"):tr("包含已捕获日志根")));
    if(scope&&!active_&&!pending_)setStatus(integrityStatus_->text());
}
void MainWindow::submitIntegrityWorkbench(){
    updateIntegrityWorkbench();if(!integrityRun_->isEnabled())return;
    invalidateIntegrityWorkbench();
    gitdock::v1::MaintenanceIntegrityQuery q;q.set_tree_id(integrityTree_);q.set_reachability(integrityReach_->isChecked());q.set_ignore_reflogs(integrityIgnore_->isChecked());
    integrityReportSource_=componentIntegritySourceDigest();if(integrityReportSource_.size()!=32)return;
    integrityQuery_=q;integrityGeneration_=generation_+1;integrityDisplayGeneration_=integrityGeneration_;integrityRequest_=id_+1;integritySubmittedEpoch_=integrityEpoch_;
    integrityStatus_->setText(tr("正在校验；改变范围会取消旧结果。"));gitdock::v1::Request request;*request.mutable_maintenance_integrity()=q;queue({Kind::IntegrityWorkbench,std::move(request)});
}
void MainWindow::filterIntegrityWorkbench(){
    using namespace gitdock::v1;
    if(!integrityWorkbenchCurrent()){updateIntegrityWorkbench();return;}
    {QSignalBlocker b(integrityRows_);integrityRows_->clearSelection();integrityRows_->setCurrentCell(-1,-1);const int kind=integrityFilter_->currentData().toInt();
        for(int i=0;i<integrityResult_->rows_size();++i){const auto &r=integrityResult_->rows(i);const bool keep=kind==0||r.kind()==kind||(kind==MAINTENANCE_INTEGRITY_KIND_WARNING&&r.kind()==MAINTENANCE_INTEGRITY_KIND_OTHER);integrityRows_->setRowHidden(i,!keep||(integrityCommitsOnly_&&r.object_type()!="commit"));}}
    integritySelectionChanged();
}
void MainWindow::completeIntegrityWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    using namespace gitdock::v1;
    if(pages_->currentWidget()!=integrityWorkbench_){
        if(!active_&&!pending_&&job.request.generation()+1==generation_&&(status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))setStatus(tr("原完整性查询已结束，未应用旧结果。"));return;
    }
    if(!integrityQuery_){updateIntegrityWorkbench();return;}
    if(job.request.request_id()!=integrityRequest_||job.request.generation()!=integrityGeneration_||job.request.maintenance_integrity().SerializeAsString()!=integrityQuery_->SerializeAsString())return;
    auto unavailable=[this](const QString &msg){invalidateIntegrityWorkbench();integrityStatus_->setText(msg);updateIntegrityWorkbench();};
    if(!current||!hasRepo_||integrityTree_!=repo_.tree_id()||integrityGeneration_!=generation_||integritySubmittedEpoch_!=integrityEpoch_||r.request_id()!=integrityRequest_||r.generation()!=integrityGeneration_||integrityQuery_->reachability()!=integrityReach_->isChecked()||integrityQuery_->ignore_reflogs()!=integrityIgnore_->isChecked()){
        unavailable(tr("原范围校验已失效，未取得当前范围结论。"));return;}
    if(r.has_failure()||!r.has_maintenance_integrity()){
        unavailable(tr("检查未完成：当前限定范围没有有效诊断结果；不提供健康结论。"));return;}
    const auto &v=r.maintenance_integrity();
    bool valid=v.tree_id()==integrityTree_&&v.reachability()==integrityQuery_->reachability()&&v.ignore_reflogs()==integrityQuery_->ignore_reflogs()&&v.root_count()<=4096&&v.rows_size()<=4000&&v.ByteSizeLong()<=2*1024*1024;
    QSet<QString> seen;bool hasProblem=false;for(const auto &row:v.rows()){
        const int k=row.kind();const bool explicitObject=k==MAINTENANCE_INTEGRITY_KIND_DANGLING||k==MAINTENANCE_INTEGRITY_KIND_UNREACHABLE||k==MAINTENANCE_INTEGRITY_KIND_MISSING;
        const bool knownType=row.object_type()=="commit"||row.object_type()=="tree"||row.object_type()=="blob"||row.object_type()=="tag";
        const bool oid=queryPageOid(row.oid(),repo_.object_format());
        const auto key=QString::number(k)+"|"+qs(row.oid())+"|"+qs(row.object_type());
        valid &= k>=MAINTENANCE_INTEGRITY_KIND_DANGLING&&k<=MAINTENANCE_INTEGRITY_KIND_OTHER&&!seen.contains(key)&&(explicitObject?(knownType&&oid):(row.object_type().empty()&&(row.oid().empty()||oid)));
        if(!v.reachability()&&(k==MAINTENANCE_INTEGRITY_KIND_DANGLING||k==MAINTENANCE_INTEGRITY_KIND_UNREACHABLE))valid=false;
        hasProblem|=k>=MAINTENANCE_INTEGRITY_KIND_MISSING;seen.insert(key);
    }
    if(!valid||(v.complete()&&hasProblem)||(!v.complete()&&v.rows_size()==0)){unavailable(tr("诊断响应与当前限定范围不一致；未取得完整结论。"));return;}
    integrityResult_=v;QStringList lines;int dangling=0,unreachable=0,missing=0,other=0;
    auto name=[this](int k){switch(k){case MAINTENANCE_INTEGRITY_KIND_DANGLING:return tr("悬空");case MAINTENANCE_INTEGRITY_KIND_UNREACHABLE:return tr("不可达");case MAINTENANCE_INTEGRITY_KIND_MISSING:return tr("缺失");case MAINTENANCE_INTEGRITY_KIND_DAMAGED:return tr("损坏或错误");case MAINTENANCE_INTEGRITY_KIND_WARNING:return tr("警告");default:return tr("其他异常");}};
    {QSignalBlocker b(integrityRows_);integrityRows_->setRowCount(v.rows_size());for(int i=0;i<v.rows_size();++i){const auto &row=v.rows(i);const int k=row.kind();if(k==MAINTENANCE_INTEGRITY_KIND_DANGLING)++dangling;else if(k==MAINTENANCE_INTEGRITY_KIND_UNREACHABLE)++unreachable;else if(k==MAINTENANCE_INTEGRITY_KIND_MISSING)++missing;else ++other;
        const QStringList cells{name(k),qs(row.object_type()),qs(row.oid())};for(int j=0;j<3;++j){auto *cell=new QTableWidgetItem(cells[j]);cell->setData(Qt::UserRole,cells[j]);cell->setData(Qt::AccessibleTextRole,cells[j]);cell->setToolTip("<qt>"+cells[j].toHtmlEscaped()+"</qt>");integrityRows_->setItem(i,j,cell);}lines.append(cells.join(' '));}}
    integrityRaw_->setPlainText(tr("原始进程输出未采集；以下仅为实际结构化、已脱敏诊断。")+"\n"+lines.join('\n'));
    integritySummary_->setText(tr("检查汇总 · 已报告 %1 项").arg(v.rows_size()));
    integrityStatus_->setText(v.complete()?tr("本次限定范围检查已完成；非全仓库健康证明。"):tr("检查未完成或发现异常；不可作为完整健康结论。"));
    const QList<QStringList> facts{
        {tr("对象核验"),v.complete()?tr("已完成"):tr("未完成"),v.complete()?tr("限定"):tr("需核对")},
        {tr("引用/日志根"),QString::number(v.root_count()),tr("实际捕获")},
        {tr("悬空/不可达"),v.reachability()?QString::number(dangling)+QStringLiteral(" / ")+QString::number(unreachable):tr("未检查"),v.complete()&&v.reachability()?tr("待查看"):tr("未确认完整")},
        {tr("缺失/其他"),QString::number(missing)+QStringLiteral(" / ")+QString::number(other),missing||other?tr("需核对"):v.complete()?tr("未报告"):tr("未确认完整")}
    };
    integrityFacts_->setRowCount(facts.size());for(int i=0;i<facts.size();++i)for(int j=0;j<3;++j){auto *cell=new QTableWidgetItem(facts[i][j]);cell->setData(Qt::AccessibleTextRole,facts[i][j]);cell->setToolTip("<qt>"+facts[i][j].toHtmlEscaped()+"</qt>");integrityFacts_->setItem(i,j,cell);}
    retainComponentIntegrityReport(job,r,integritySubmittedEpoch_);
    filterIntegrityWorkbench();
}
