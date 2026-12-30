// Independent GD125 statistics and GD135 private diagnostic manifest. No
// cleanup, output writer, raw archive retention or network authorization.
namespace {
QString reportSpaceUnit(qulonglong n,int selected){
    int u=selected;if(u==0)u=n>=1048576?3:n>=1024?2:1;
    if(u==1)return QString::number(n)+" B";
    const auto rendered=QString::number(double(n)/(u==2?1024:1048576),'f',2);
    return (n>0&&rendered=="0.00"?QString("<0.01"):rendered)+(u==2?" KiB":" MiB");
}
}
void MainWindow::buildReportWorkbench(ReportWorkbench &w,bool archive){
    w.archive=archive;const QString prefix=archive?"privacyWorkbench":"spaceWorkbench";
    w.page=new QWidget(pages_);w.page->setObjectName(prefix);w.page->setAccessibleName(archive?tr("统计诊断包 / 隐私预览"):tr("对象空间统计"));
    auto *outer=column(w.page,14);outer->setSpacing(8);outer->addWidget(label(archive?tr("导出诊断包 · GD-135（统计预览）"):tr("对象空间统计 · GD-125"),"title"));
    auto *split=new QSplitter(Qt::Horizontal,w.page);split->setChildrenCollapsible(false);outer->addWidget(split,1);
    auto *left=new QWidget;auto *l=column(left,8);l->addWidget(label(archive?tr("采集设置"):tr("查询条件"),"section"));
    l->addWidget(label(archive?tr("当前仓库范围（不会写入报告）"):tr("统计位置（当前公共对象目录）")));
    w.context=new QPlainTextEdit;w.context->setObjectName(prefix+"Context");w.context->setReadOnly(true);w.context->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);w.context->setFixedHeight(w.context->fontMetrics().lineSpacing()*3+14);l->addWidget(w.context);
    if(!archive){
        w.units=new QComboBox;w.units->setObjectName(prefix+"Units");w.units->addItems({tr("自动换算"),tr("字节"),tr("KiB"),tr("MiB")});l->addWidget(label(tr("统计单位")));l->addWidget(w.units);
        w.packs=new QCheckBox(tr("显示包文件统计"));w.packs->setObjectName(prefix+"Packs");w.packs->setChecked(true);l->addWidget(w.packs);
        w.loose=new QCheckBox(tr("只显示松散对象"));w.loose->setObjectName(prefix+"Loose");l->addWidget(w.loose);
        l->addWidget(label(tr("有限直接对象目录的独立副本统计（64 MiB / 10000 文件）。逻辑文件字节不等于磁盘分配空间；包文件占用不能重复相加。不可用时不填零。"),"info"));
    }else{
        l->addWidget(label(tr("采集范围：GitDock 统计模式（固定）")));
        auto *full=new QCheckBox(tr("包含完整元数据（不可用）"));full->setEnabled(false);l->addWidget(full);
        auto *risk=label(tr("隐私风险：无法保证匿名化或彻底清除敏感信息。平台、架构、对象格式、数字版本及库大小可能识别环境。"),"info");risk->setObjectName(prefix+"Risk");risk->setWordWrap(true);l->addWidget(risk);
        l->addWidget(label(tr("不采集原始 git diagnose 输出、路径、引用、对象标识、配置、日志、凭据或身份。本页不保留压缩包或写出权限。"),"info"));
        w.share=button(tr("直接分享 / 上传（禁止）"));w.share->setObjectName(prefix+"Share");w.share->setEnabled(false);l->addWidget(w.share);
    }
    l->addStretch();auto *scroll=new QScrollArea;scroll->setWidgetResizable(true);scroll->setFrameShape(QFrame::NoFrame);scroll->setWidget(left);scroll->setMinimumWidth(180);split->addWidget(scroll);
    auto *right=new QWidget;auto *r=column(right,8);r->addWidget(label(archive?tr("诊断包清单 · 私有候选"):tr("空间使用 · 已核验统计"),"section"));
    w.status=label(tr("尚未查询"),"info");w.status->setObjectName(prefix+"Status");w.status->setWordWrap(true);w.status->setTextFormat(Qt::PlainText);r->addWidget(w.status);
    w.observed=label({});w.observed->setObjectName(prefix+"Observed");w.observed->setTextFormat(Qt::PlainText);w.observed->setWordWrap(true);r->addWidget(w.observed);
    w.rows=new QTableWidget(0,3);w.rows->setObjectName(prefix+"Rows");w.rows->setEditTriggers(QAbstractItemView::NoEditTriggers);w.rows->setSelectionBehavior(QAbstractItemView::SelectRows);w.rows->setSelectionMode(QAbstractItemView::SingleSelection);w.rows->verticalHeader()->hide();w.rows->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Interactive);w.rows->setColumnWidth(0,145);w.rows->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);w.rows->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);
    w.rows->setHorizontalHeaderLabels(archive?QStringList{tr("内容"),tr("字节"),tr("SHA-256")}:QStringList{tr("类别"),tr("数量"),tr("占用")});w.rows->setWordWrap(true);r->addWidget(w.rows,1);
    w.rawText=new QPlainTextEdit;w.rawText->setObjectName(prefix+"RawText");w.rawText->setReadOnly(true);w.rawText->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);w.rawText->setFixedHeight(w.rawText->fontMetrics().lineSpacing()*4+18);w.rawText->hide();r->addWidget(w.rawText);
    split->addWidget(right);split->setSizes({480,650});connect(split,&QSplitter::splitterMoved,this,[table=w.rows]{table->resizeRowsToContents();});outer->addWidget(line());
    outer->addWidget(label(archive?tr("组件说明：统计级诊断候选（不直接执行 git diagnose）"):tr("组件说明：git count-objects -v（独立副本，只读）"),"info"));
    auto *actions=new QHBoxLayout;outer->addLayout(actions);
    w.close=button(tr("返回历史"));w.close->setObjectName(prefix+"Close");actions->addWidget(w.close);
    w.copy=button(archive?tr("复制选定摘要"):tr("复制精确字节"));w.copy->setObjectName(prefix+"Copy");actions->addWidget(w.copy);
    w.raw=button(archive?tr("候选摘要"):tr("原任务脱敏计数"));w.raw->setObjectName(prefix+"Raw");actions->addWidget(w.raw);actions->addStretch();
    if(archive){w.quick=button(tr("另行选择本机输出…"));w.quick->setObjectName(prefix+"Quick");actions->addWidget(w.quick);}
    w.run=button(archive?tr("预览统计诊断包"):tr("刷新空间统计"),true);w.run->setObjectName(prefix+"Run");actions->addWidget(w.run);
    pages_->addWidget(w.page);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,w.nav,pages_,w.page);
    auto *state=&w;
    if(!archive){
        auto update=[this,state]{renderReportSpace(*state);updateReportWorkbench(*state);};
        connect(w.units,qOverload<int>(&QComboBox::currentIndexChanged),this,update);connect(w.packs,&QCheckBox::toggled,this,update);connect(w.loose,&QCheckBox::toggled,this,update);
    }else connect(w.quick,&QPushButton::clicked,this,[this,state]{updateReportWorkbench(*state);if(!state->quick->isEnabled())return;pages_->setCurrentWidget(historyPage_);maintenanceDiagnostic_->click();});
    connect(w.rows,&QTableWidget::itemSelectionChanged,this,[this,state]{updateReportWorkbench(*state);});connect(w.rows,&QTableWidget::currentCellChanged,this,[this,state]{updateReportWorkbench(*state);});
    connect(w.copy,&QPushButton::clicked,this,[this,state]{updateReportWorkbench(*state);const int row=state->rows->currentRow();if(state->copy->isEnabled()&&row>=0&&state->rows->item(row,2))QApplication::clipboard()->setText(state->rows->item(row,2)->data(Qt::UserRole).toString());});
    connect(w.raw,&QPushButton::clicked,this,[this,state]{if(reportWorkbenchCurrent(*state))state->rawText->setVisible(!state->rawText->isVisible());});
    connect(w.run,&QPushButton::clicked,this,[this,state]{submitReportWorkbench(*state);});
    connect(w.close,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this,state]{if(pages_->currentWidget()!=state->page){
        if(state->pending&&active_&&active_->maintenanceReportWorkbench&&active_->request.generation()==state->generation&&generation_==state->generation&&!pending_){++generation_;cancelActive();}
        clearReportWorkbench(*state);}updateReportWorkbench(*state);});
    updateReportWorkbench(w);
}
void MainWindow::clearReportWorkbench(ReportWorkbench &w){
    if(!w.page)return;QScopedValueRollback<bool> guard(w.updating,true);w.tree.clear();w.generation=0;w.pending=false;w.space.reset();w.archiveSha.clear();w.archiveEntries.clear();w.archiveBytes=0;w.statsAvailable=false;w.volumeObserved=false;
    const QSignalBlocker block(w.rows);w.rows->setRowCount(0);w.context->clear();w.observed->clear();w.rawText->clear();w.rawText->hide();w.status->setText(tr("尚未查询"));
}
void MainWindow::openReportWorkbench(ReportWorkbench &w){
    if(!w.page||!hasRepo_||active_||pages_->currentWidget()==w.page)return;
    leavePreview();clearReportWorkbench(w);w.tree=repo_.tree_id();w.generation=generation_;
    w.context->setPlainText(visiblePath(qs(w.archive?repo_.root():repo_.common_dir()))+(w.archive?QString():QStringLiteral("/objects")));
    if(!w.archive){const QSignalBlocker a(w.units),b(w.packs),c(w.loose);w.units->setCurrentIndex(0);w.packs->setChecked(true);w.loose->setChecked(false);}
    w.status->setText(tr("请选择刷新，当前没有统计回执。"));pages_->setCurrentWidget(w.page);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(w.nav,0,6);updateReportWorkbench(w);
}
bool MainWindow::reportWorkbenchCurrent(const ReportWorkbench &w)const{
    return w.page&&pages_->currentWidget()==w.page&&hasRepo_&&core_.ready()&&!active_&&!pending_&&!w.pending&&!w.tree.empty()&&w.tree==repo_.tree_id()&&w.generation==generation_&&(w.archive?w.archiveSha.size()==64&&w.archiveEntries.size()==2&&w.archiveBytes>0:w.space&&w.space->tree_id()==w.tree);
}
void MainWindow::renderReportSpace(ReportWorkbench &w){
    if(!w.space||w.archive||!reportWorkbenchCurrent(w))return;
    const auto &v=*w.space;const QSignalBlocker block(w.rows);w.rows->setRowCount(4);
    const QStringList names{tr("已打包对象"),tr("松散对象"),tr("包文件（含索引）"),tr("可清理松散重复")};
    const QList<qulonglong> counts{v.packed_count(),v.loose_count(),v.pack_count(),v.prune_packable()};
    const QStringList sizes{reportSpaceUnit(v.pack_bytes(),w.units->currentIndex()),reportSpaceUnit(v.loose_bytes(),w.units->currentIndex()),tr("已计入包空间"),tr("未单独计量")};
    const QStringList exact{QString::number(v.pack_bytes())+" B",QString::number(v.loose_bytes())+" B",QString::number(v.pack_bytes())+tr(" B（已计入，不得重复相加）"),tr("未知字节")};
    for(int i=0;i<4;++i){w.rows->setItem(i,0,new QTableWidgetItem(names[i]));w.rows->setItem(i,1,new QTableWidgetItem(QString::number(counts[i])));auto *item=new QTableWidgetItem(sizes[i]);item->setToolTip(exact[i]);if(i!=3)item->setData(Qt::UserRole,names[i]+"\t"+QString::number(counts[i])+"\t"+exact[i]);w.rows->setItem(i,2,item);
        w.rows->setRowHidden(i,((i==0||i==2)&&(!w.packs->isChecked()||w.loose->isChecked()))||(i==3&&w.loose->isChecked()));}
    if(w.rows->currentRow()>=0&&w.rows->isRowHidden(w.rows->currentRow())){w.rows->clearSelection();w.rows->setCurrentCell(-1,-1);}
    w.rawText->setPlainText(QString("count: %1\nin-pack: %2\npacks: %3\nprune-packable: %4\nloose bytes: %5\npack bytes (incl. index): %6").arg(v.loose_count()).arg(v.packed_count()).arg(v.pack_count()).arg(v.prune_packable()).arg(v.loose_bytes()).arg(v.pack_bytes()));
}
void MainWindow::updateReportWorkbench(ReportWorkbench &w){
    if(!w.page||w.updating)return;QScopedValueRollback<bool> guard(w.updating,true);w.nav->setEnabled(hasRepo_&&!active_);
    const bool visible=pages_->currentWidget()==w.page;
    const bool scoped=visible&&hasRepo_&&core_.ready()&&!w.tree.empty()&&w.tree==repo_.tree_id()&&w.generation==generation_;
    if(visible&&!scoped){clearReportWorkbench(w);w.status->setText(tr("仓库或查询范围变化；旧回执失效，请重新打开。"));}
    const bool current=reportWorkbenchCurrent(w);const auto selected=w.rows->selectionModel()->selectedRows(0);const int row=w.rows->currentRow();
    w.copy->setEnabled(current&&selected.size()==1&&selected.front().row()==row&&row>=0&&!w.rows->isRowHidden(row)&&w.rows->item(row,2)&&!w.rows->item(row,2)->data(Qt::UserRole).toString().isEmpty());w.raw->setEnabled(current);
    if(!current)w.rawText->hide();if(w.archive)w.quick->setEnabled(scoped&&!active_&&!pending_&&!w.pending);
    else{w.units->setEnabled(current);w.packs->setEnabled(current);w.loose->setEnabled(current);}
    w.run->setEnabled(scoped&&!active_&&!pending_&&!w.pending);if(visible&&hasRepo_&&!active_&&!pending_&&!w.pending)setStatus(w.status->text());
}
void MainWindow::submitReportWorkbench(ReportWorkbench &w){
    updateReportWorkbench(w);if(!w.run->isEnabled())return;
    w.space.reset();w.archiveSha.clear();w.archiveEntries.clear();w.archiveBytes=0;w.statsAvailable=false;w.volumeObserved=false;
    {const QSignalBlocker b(w.rows);w.rows->setRowCount(0);}w.rawText->clear();w.rawText->hide();w.observed->clear();
    Job job{w.archive?Kind::MaintenanceDiagnosticArchive:Kind::MaintenanceSpace,{}};job.maintenanceReportWorkbench=true;
    if(w.archive)job.request.mutable_maintenance_diagnostic_archive()->set_tree_id(w.tree);else job.request.mutable_maintenance_space()->set_tree_id(w.tree);
    w.pending=true;w.generation=generation_+1;w.status->setText(tr("正在查询独立统计…"));queue(std::move(job));
}
void MainWindow::completeReportWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    auto &w=job.kind==Kind::MaintenanceDiagnosticArchive?privacyWorkbench_:spaceWorkbench_;
    if(!w.page||pages_->currentWidget()!=w.page||!w.pending){if(!active_&&!pending_&&(status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))setStatus(tr("旧统计查询已结束；未保留结果。"));return;}
    const auto expected=w.archive?job.request.maintenance_diagnostic_archive().tree_id():job.request.maintenance_space().tree_id();
    w.pending=false;
    if(!current||!hasRepo_||!core_.ready()||w.tree!=expected||w.tree!=repo_.tree_id()||w.generation!=generation_||job.request.generation()!=w.generation){w.status->setText(tr("旧查询已失效；没有保留结果。"));updateReportWorkbench(w);return;}
    if(r.has_failure()){w.status->setText(w.archive?tr("诊断候选不可用；未输出文件。"):tr("对象目录或文件不可读、路径不受支持或统计不可用；不填零。"));updateReportWorkbench(w);return;}
    if(!w.archive&&r.has_maintenance_space()){
        const auto &v=r.maintenance_space();bool valid=v.tree_id()==w.tree&&quint64(v.pack_ids_size())==v.pack_count()&&v.pack_count()<=5000&&v.loose_count()<=10000&&v.prune_packable()<=v.loose_count()&&v.pack_bytes()<=64u*1024u*1024u&&v.loose_bytes()<=64u*1024u*1024u-v.pack_bytes();
        QSet<QString> ids;for(const auto &id:v.pack_ids()){if(!queryPageOid(id,repo_.object_format())||ids.contains(qs(id)))valid=false;ids.insert(qs(id));}
        if(valid){w.space=v;w.status->setText(tr("已核验当前选择的独立副本统计；单位与过滤仅改变显示。"));w.observed->setText(tr("包文件字节含配套索引；共享或间接对象目录未核验。"));renderReportSpace(w);}
        else w.status->setText(tr("统计回执与固定范围不匹配；不填零。"));
    }else if(w.archive&&r.has_maintenance_diagnostic_archive()){
        const auto &v=r.maintenance_diagnostic_archive();const auto bytes=QByteArray::fromStdString(v.data());
        if(v.tree_id()==w.tree&&verifyMaintenanceManifest(v,bytes)){
            w.archiveSha=qs(v.sha256());w.archiveBytes=quint64(bytes.size());w.statsAvailable=v.stats_available();w.volumeObserved=v.volume_free_observed();
            for(const auto &entry:v.entries())w.archiveEntries.push_back(QStringList{qs(entry.name()),QString::number(entry.bytes()),qs(entry.sha256())});
            w.rows->setRowCount(w.archiveEntries.size());for(int i=0;i<w.archiveEntries.size();++i)for(int j=0;j<3;++j){auto *item=new QTableWidgetItem(w.archiveEntries[i][j]);item->setToolTip(item->text());if(j==2)item->setData(Qt::UserRole,item->text());w.rows->setItem(i,j,item);}w.rows->resizeRowsToContents();
            w.observed->setText(tr("本次统计：%1；卷可用空间：%2。").arg(w.statsAvailable?tr("包含对象数量及大小"):tr("不可用（未填零）"),w.volumeObserved?tr("已包含"):tr("未包含")));
            w.rawText->setPlainText(tr("私有候选 SHA-256：%1\n%2 字节。未输出文件；没有匿名化或直接分享授权。").arg(w.archiveSha).arg(w.archiveBytes));
            w.status->setText(tr("已验证统计级私有清单；未输出文件。无法保证匿名化，禁止直接分享。"));
        }else w.status->setText(tr("诊断清单或隐私标记核验失败；未输出文件。"));
    }else w.status->setText(tr("响应类型不匹配；没有保留回执。"));
    updateReportWorkbench(w);
}
