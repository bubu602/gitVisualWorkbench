// GD156: source single-commit statistics and local marker metadata only.
// No target contents read, no CVS invocation or file publication authority.
namespace {
void fitCvsExportRows(QTableWidget *rows){
    if(!rows)return;rows->resizeRowsToContents();
    const int first=std::min(3,rows->rowCount());int needed=rows->horizontalHeader()->sizeHint().height()+2*rows->frameWidth()+rows->horizontalScrollBar()->sizeHint().height()+2;
    for(int row=0;row<rows->rowCount();++row){
        const int base=std::max(rows->verticalHeader()->defaultSectionSize(),rows->rowHeight(row));if(rows->rowHeight(row)!=base)rows->setRowHeight(row,base);
        if(row<first)needed+=rows->rowHeight(row);
    }
    // Reserve the first actual result rows; longer catalogs/paths retain
    // their regular scrolling rather than imposing an unbounded page size.
    needed=std::min(220,needed);if(rows->minimumHeight()!=needed)rows->setMinimumHeight(needed);
}
}
QStringList MainWindow::cvsExportTargetObservation(const QString &input) const{
    const auto normalized=normalizedMaintenancePath(input);
    if(input.isEmpty()||input.size()>4096||normalized.startsWith("//")||!QDir::isAbsolutePath(normalized))return {};
    const auto canonical=canonicalMaintenanceDirectory(normalized);
    if(canonical.isEmpty()||normalized.compare(canonical,maintenancePathCase())!=0||QFileInfo(normalized).isSymLink()||!allowedMaintenanceDirectory(canonical,{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())}))return {};
    for(const auto &source:{repo_.root(),repo_.git_dir(),repo_.common_dir()}){
        const auto resolved=canonicalMaintenanceDirectory(qs(source));if(resolved.isEmpty()||withinMaintenancePath(resolved,canonical))return {};
    }
    const QFileInfo dir(canonical),meta(QDir(canonical).filePath("CVS")),entries(QDir(canonical).filePath("CVS/Entries"));
    const auto key=[](const QFileInfo &info){return QString::number(info.lastModified().toMSecsSinceEpoch())+":"+QString::number(info.size());};
    if(meta.isSymLink()||entries.isSymLink())return {canonical,"unsafe",key(dir)};
    if(!meta.isDir()||!entries.isFile())return {canonical,"missing",key(dir)};
    if(normalizedMaintenancePath(meta.canonicalFilePath()).compare(QDir(canonical).filePath("CVS"),maintenancePathCase())!=0||normalizedMaintenancePath(entries.canonicalFilePath()).compare(QDir(canonical).filePath("CVS/Entries"),maintenancePathCase())!=0)return {canonical,"unsafe",key(dir)};
    return {canonical,"present",key(dir),key(meta),key(entries)};
}
void MainWindow::buildCvsExportWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("导出到 CVS · 只读预检"),QStringLiteral("cvsexportcommit · 不执行"));cvsExportPage_=f.page;f.page->setObjectName("cvsExportWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,6,6,6);pane->setSpacing(4);}f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.page->setStyleSheet(QStringLiteral("QWidget#cvsExportWorkbench QLabel#section {font-size:15px;} QWidget#cvsExportWorkbench QLabel#info {padding:3px 4px;} QWidget#cvsExportWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;} QWidget#cvsExportWorkbench QPushButton {padding:4px 8px;} QWidget#cvsExportWorkbench QHeaderView::section {padding:3px 4px;} QWidget#cvsExportWorkbench QTableView::item {padding:2px;}"));
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({430,470});
    f.conditions->addWidget(label(tr("来源完整单提交")));cvsExportOid_=new QLineEdit;cvsExportOid_->setObjectName("cvsExportOid");cvsExportOid_->setMaxLength(128);f.conditions->addWidget(cvsExportOid_);
    auto *targetLabel=new QHBoxLayout;targetLabel->setContentsMargins(0,0,0,0);targetLabel->setSpacing(4);targetLabel->addWidget(label(tr("独立本机 CVS 工作副本")),1);cvsExportTarget_=new QLineEdit;cvsExportTarget_->setObjectName("cvsExportTarget");cvsExportTarget_->setMaxLength(4096);
    // Keep the actual selected scope compact without eliding or rewriting the value.
    for(auto *field:{cvsExportOid_,cvsExportTarget_}){auto font=field->font();font.setPixelSize(12);field->setFont(font);field->setMinimumWidth(0);field->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);connect(field,&QLineEdit::textChanged,field,[field](const QString &value){field->setAccessibleDescription(value);field->setToolTip(QStringLiteral("<qt>")+value.toHtmlEscaped()+QStringLiteral("</qt>"));});}
    cvsExportBrowse_=button(tr("明确选择目录…"));cvsExportBrowse_->setObjectName("cvsExportBrowse");targetLabel->addWidget(cvsExportBrowse_);f.conditions->addLayout(targetLabel);f.conditions->addWidget(cvsExportTarget_);
    cvsExportMarker_=label(tr("目标未观察"),"info");cvsExportMarker_->setTextFormat(Qt::PlainText);cvsExportMarker_->setWordWrap(true);cvsExportMarker_->setObjectName("cvsExportMarker");f.conditions->addWidget(cvsExportMarker_);
    cvsExportStatus_=label(tr("需明确选定来源与目录；仅只读预检。"),"info");cvsExportStatus_->setTextFormat(Qt::PlainText);cvsExportStatus_->setWordWrap(true);cvsExportStatus_->setObjectName("cvsExportStatus");f.conditions->addWidget(cvsExportStatus_);f.conditions->addStretch();
    f.results->addWidget(label(tr("实际单提交文件统计（非目标路径授权）"),"section"));
    cvsExportRows_=new QTableWidget(0,4,f.results->parentWidget());cvsExportRows_->setObjectName("cvsExportRows");cvsExportRows_->setHorizontalHeaderLabels({tr("来源文件"),tr("增加行"),tr("删除行"),tr("类型")});cvsExportRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);cvsExportRows_->setSelectionMode(QAbstractItemView::NoSelection);cvsExportRows_->verticalHeader()->hide();cvsExportRows_->setWordWrap(true);cvsExportRows_->setTextElideMode(Qt::ElideNone);cvsExportRows_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);auto tableFont=cvsExportRows_->font();tableFont.setPixelSize(12);cvsExportRows_->setFont(tableFont);cvsExportRows_->ensurePolished();cvsExportRows_->horizontalHeader()->ensurePolished();cvsExportRows_->verticalHeader()->setDefaultSectionSize(std::max(27,cvsExportRows_->fontMetrics().height()+8));cvsExportRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);for(int i=1;i<4;++i)cvsExportRows_->horizontalHeader()->setSectionResizeMode(i,QHeaderView::ResizeToContents);f.results->addWidget(cvsExportRows_,1);connect(cvsExportRows_->horizontalHeader(),&QHeaderView::sectionResized,cvsExportRows_,[rows=cvsExportRows_]{QTimer::singleShot(0,rows,[rows]{fitCvsExportRows(rows);});});
    f.results->addWidget(label(tr("未读取 CVS/Entries 内容；没有目标冲突、版本匹配、占用或目录身份的完整证明。禁止覆盖、清理、远程提交。"),"info"));
    auto *command=commandPreviewLabel(tr("只读 Git 单提交差异与本机标记元数据 · 不执行 cvsexportcommit"),"cvsExportCommand");command->setWordWrap(false);auto *commandScroll=commandPreviewPane(command,"cvsExportCommandScroll");f.actions->addWidget(commandScroll,1);commandScroll->ensurePolished();command->ensurePolished();commandScroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);commandScroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+commandScroll->horizontalScrollBar()->sizeHint().height()+2);
    cvsExportClose_=button(tr("取消 / 返回"));cvsExportClose_->setObjectName("cvsExportClose");f.actions->addWidget(cvsExportClose_);cvsExportRun_=button(tr("预检所选范围"),true);cvsExportRun_->setObjectName("cvsExportRun");f.actions->addWidget(cvsExportRun_);
    cvsExportWrite_=button(tr("写入工作副本（不可用）"));cvsExportWrite_->setObjectName("cvsExportWrite");cvsExportWrite_->setEnabled(false);f.resultActions->addWidget(cvsExportWrite_);f.resultActions->addStretch();pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,cvsExportNav_,pages_,f.page);
    connect(cvsExportOid_,&QLineEdit::textChanged,this,[this]{invalidateCvsExportWorkbench();updateCvsExportWorkbench();});connect(cvsExportTarget_,&QLineEdit::textChanged,this,[this]{invalidateCvsExportWorkbench();updateCvsExportWorkbench();});
    connect(cvsExportBrowse_,&QPushButton::clicked,this,[this]{if(!cvsExportBrowse_->isEnabled())return;const auto gen=generation_,epoch=cvsExportEpoch_;const auto path=QFileDialog::getExistingDirectory(this,tr("明确选择 CVS 本机目录"));if(!path.isEmpty()&&pages_->currentWidget()==cvsExportPage_&&gen==generation_&&epoch==cvsExportEpoch_)cvsExportTarget_->setText(path);});
    connect(cvsExportRun_,&QPushButton::clicked,this,&MainWindow::submitCvsExportWorkbench);connect(cvsExportClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==cvsExportPage_;if(cvsExportVisible_&&!now)invalidateCvsExportWorkbench();cvsExportVisible_=now;updateCvsExportWorkbench();});updateCvsExportWorkbench();
}
void MainWindow::openCvsExportWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==cvsExportPage_)return;
    leavePreview();invalidateCvsExportWorkbench();cvsExportTree_=repo_.tree_id();cvsExportRepo_=repo_.repo_id();cvsExportHead_=repo_.head_oid();cvsExportOid_->clear();cvsExportTarget_->clear();pages_->setCurrentWidget(cvsExportPage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(cvsExportNav_,0,6);updateCvsExportWorkbench();
}
void MainWindow::invalidateCvsExportWorkbench(){
    if(!cvsExportPage_)return;
    const bool own=cvsExportPending_&&active_&&!pending_&&active_->kind==Kind::CvsExportWorkbench&&active_->request.request_id()==cvsExportRequest_&&active_->request.generation()==cvsExportGeneration_&&generation_==cvsExportGeneration_&&active_->request.migration_cvs().tree_id()==cvsExportTree_&&active_->request.migration_cvs().commit_oid()==cvsExportSelected_;
    ++cvsExportEpoch_;cvsExportPending_=false;cvsExportResult_.reset();cvsExportSubmittedEpoch_=cvsExportGeneration_=cvsExportRequest_=0;cvsExportSelected_.clear();cvsExportSelectedTarget_.clear();cvsExportTargetSnapshot_.clear();cvsExportRows_->setRowCount(0);cvsExportRows_->setMinimumHeight(0);cvsExportMarker_->setText(tr("目标未观察"));cvsExportStatus_->setText(tr("需重新预检当前选定范围；禁止写入。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::cvsExportCurrent() const{
    return cvsExportPage_&&hasRepo_&&handshaken_&&core_.ready()&&!active_&&!pending_&&!cvsExportPending_&&pages_->currentWidget()==cvsExportPage_&&cvsExportTree_==repo_.tree_id()&&cvsExportRepo_==repo_.repo_id()&&cvsExportHead_==repo_.head_oid()&&cvsExportResult_&&cvsExportResult_->tree_id()==cvsExportTree_&&cvsExportResult_->commit_oid()==cvsExportSelected_&&cvsExportSelected_==utf8(cvsExportOid_->text())&&cvsExportSelectedTarget_==cvsExportTarget_->text()&&cvsExportGeneration_==generation_&&cvsExportSubmittedEpoch_==cvsExportEpoch_;
}
void MainWindow::updateCvsExportWorkbench(){
    if(!cvsExportPage_)return;const bool visible=pages_->currentWidget()==cvsExportPage_,scope=visible&&hasRepo_&&handshaken_&&core_.ready()&&!cvsExportTree_.empty()&&cvsExportTree_==repo_.tree_id()&&cvsExportRepo_==repo_.repo_id()&&cvsExportHead_==repo_.head_oid();
    if((cvsExportPending_||cvsExportResult_)&&(!scope||cvsExportGeneration_!=generation_||cvsExportSubmittedEpoch_!=cvsExportEpoch_||cvsExportSelected_!=utf8(cvsExportOid_->text())||cvsExportSelectedTarget_!=cvsExportTarget_->text()))invalidateCvsExportWorkbench();
    cvsExportNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());cvsExportOid_->setEnabled(scope);cvsExportTarget_->setEnabled(scope);cvsExportBrowse_->setEnabled(scope&&!active_&&!pending_);cvsExportRun_->setEnabled(scope&&!active_&&!pending_&&fullStorageOid(cvsExportOid_->text(),repo_.object_format()=="sha256"?64:40)&&!cvsExportTarget_->text().isEmpty());cvsExportClose_->setEnabled(visible);cvsExportWrite_->setEnabled(false);
    if(visible&&!scope)cvsExportStatus_->setText(tr("仓库上下文已改变；需返回后重新打开。"));if(visible&&!active_&&!pending_)setStatus(cvsExportStatus_->text());
}
void MainWindow::submitCvsExportWorkbench(){
    updateCvsExportWorkbench();if(!cvsExportRun_->isEnabled())return;invalidateCvsExportWorkbench();const auto observed=cvsExportTargetObservation(cvsExportTarget_->text());if(observed.size()<3){cvsExportStatus_->setText(tr("目标目录未能安全定位；禁止覆盖，不读取文件内容。"));updateCvsExportWorkbench();return;}
    cvsExportTargetSnapshot_=observed;cvsExportSelectedTarget_=cvsExportTarget_->text();cvsExportSelected_=utf8(cvsExportOid_->text());cvsExportPending_=true;cvsExportGeneration_=generation_+1;cvsExportRequest_=id_+1;cvsExportSubmittedEpoch_=cvsExportEpoch_;cvsExportStatus_->setText(tr("只读核对实际单提交差异与目标标记。"));
    gitdock::v1::Request r;auto *q=r.mutable_migration_cvs();q->set_tree_id(cvsExportTree_);q->set_commit_oid(cvsExportSelected_);queue({Kind::CvsExportWorkbench,std::move(r)});
}
void MainWindow::completeCvsExportWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!cvsExportPending_||job.request.request_id()!=cvsExportRequest_||job.request.generation()!=cvsExportGeneration_)return;const auto &q=job.request.migration_cvs();
    if(!current||!r.has_migration_cvs()||!hasRepo_||pages_->currentWidget()!=cvsExportPage_||cvsExportSubmittedEpoch_!=cvsExportEpoch_||cvsExportGeneration_!=generation_||cvsExportTree_!=repo_.tree_id()||cvsExportRepo_!=repo_.repo_id()||cvsExportHead_!=repo_.head_oid()||q.tree_id()!=cvsExportTree_||q.commit_oid()!=cvsExportSelected_||q.commit_oid()!=utf8(cvsExportOid_->text())||cvsExportSelectedTarget_!=cvsExportTarget_->text()){
        invalidateCvsExportWorkbench();cvsExportStatus_->setText(tr("预检未完成或范围已变化；禁止覆盖。"));updateCvsExportWorkbench();return;}
    const auto &v=r.migration_cvs();const auto observed=cvsExportTargetObservation(cvsExportSelectedTarget_);
    if(observed!=cvsExportTargetSnapshot_||v.tree_id()!=q.tree_id()||v.commit_oid()!=q.commit_oid()||v.files_size()>1000){invalidateCvsExportWorkbench();cvsExportStatus_->setText(tr("目标标记观察已变化或回应不一致；禁止覆盖，需重新预检。"));updateCvsExportWorkbench();return;}
    cvsExportPending_=false;cvsExportResult_=v;const auto marker=observed.at(1);cvsExportMarker_->setText(marker=="present"?tr("预检时观察到 CVS/Entries 普通文件标记；未读取内容。"):marker=="unsafe"?tr("标记不安全；未读取内容。"):tr("标记缺失；未读取内容。"));
    cvsExportRows_->setRowCount(v.files_size());for(int i=0;i<v.files_size();++i){const auto &f=v.files(i);const QStringList fields={qs(f.display_path()),v.stats_available()&&!f.binary()?QString::number(f.added()):tr("—"),v.stats_available()&&!f.binary()?QString::number(f.deleted()):tr("—"),f.binary()?tr("二进制"):v.stats_available()?tr("文本"):tr("未观察")};for(int c=0;c<fields.size();++c){auto *cell=new QTableWidgetItem(fields.at(c));cell->setToolTip(cell->text().toHtmlEscaped());cvsExportRows_->setItem(i,c,cell);}}fitCvsExportRows(cvsExportRows_);QTimer::singleShot(0,cvsExportRows_,[rows=cvsExportRows_]{fitCvsExportRows(rows);});
    cvsExportStatus_->setText(tr("预检完成：桥接命令 %1，CVS 文件 %2；可运行性、目标冲突与身份均未验证。不开放写入。").arg(v.command_present()?tr("目录已列出"):tr("未观察"),v.cvs_present()?tr("可发现"):tr("未观察")));updateCvsExportWorkbench();
}
