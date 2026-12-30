// GD132/GD147: live workbench uses the existing bounded native queries.
// No publication plan is retained, no command textbox, no source writer.
void MainWindow::buildMaintenanceWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("包文件 / 静态服务元数据"),QStringLiteral("Git · GD-132 / GD-147"));
    maintenanceWorkbench_=f.page;f.page->setObjectName("maintenanceWorkbench");
    maintenanceWorkbenchTitle_=label(tr("校验包文件 · GD-132"),"section");f.conditions->addWidget(maintenanceWorkbenchTitle_);
    maintenanceWorkbenchMode_=new QComboBox;maintenanceWorkbenchMode_->setObjectName("maintenanceWorkbenchMode");
    maintenanceWorkbenchMode_->addItems({tr("校验包文件"),tr("静态服务元数据（私有模拟）")});f.conditions->addWidget(maintenanceWorkbenchMode_);
    maintenanceWorkbenchSource_=new QPlainTextEdit;maintenanceWorkbenchSource_->setObjectName("maintenanceWorkbenchSource");maintenanceWorkbenchSource_->setReadOnly(true);
    maintenanceWorkbenchSource_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);maintenanceWorkbenchSource_->setFixedHeight(maintenanceWorkbenchSource_->fontMetrics().lineSpacing()*3+14);
    f.conditions->addWidget(label(tr("当前仓库 / 工作树")));f.conditions->addWidget(maintenanceWorkbenchSource_);
    maintenanceWorkbenchPack_=new QComboBox;maintenanceWorkbenchPack_->setObjectName("maintenanceWorkbenchPack");
    maintenanceWorkbenchPack_->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);maintenanceWorkbenchPack_->setMinimumContentsLength(12);
    auto *packLabel=label(tr("包索引（已有对象包）"));packLabel->setObjectName("maintenanceWorkbenchPackLabel");f.conditions->addWidget(packLabel);f.conditions->addWidget(maintenanceWorkbenchPack_);
    maintenanceWorkbenchExact_=new QPlainTextEdit;maintenanceWorkbenchExact_->setObjectName("maintenanceWorkbenchExact");maintenanceWorkbenchExact_->setReadOnly(true);
    maintenanceWorkbenchExact_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);maintenanceWorkbenchExact_->setFixedHeight(maintenanceWorkbenchExact_->fontMetrics().lineSpacing()*5+16);
    f.conditions->addWidget(maintenanceWorkbenchExact_);
    maintenanceWorkbenchDisplay_=new QComboBox;maintenanceWorkbenchDisplay_->setObjectName("maintenanceWorkbenchDisplay");maintenanceWorkbenchDisplay_->addItems({tr("逐对象详情"),tr("仅统计")});
    auto *displayLabel=label(tr("校验输出"));displayLabel->setObjectName("maintenanceWorkbenchDisplayLabel");f.conditions->addWidget(displayLabel);f.conditions->addWidget(maintenanceWorkbenchDisplay_);
    auto *boundary=label(tr("包校验：独立副本，64 MiB / 5000 项。静态元数据：仅私有生成与读回，不写源、不部署、不联网、不保留输出授权。"),"info");
    boundary->setTextFormat(Qt::PlainText);boundary->setWordWrap(true);f.conditions->addWidget(boundary);f.conditions->addStretch();
    maintenanceWorkbenchStatus_=label(tr("请选择查询范围。"),"section");maintenanceWorkbenchStatus_->setObjectName("maintenanceWorkbenchStatus");maintenanceWorkbenchStatus_->setTextFormat(Qt::PlainText);maintenanceWorkbenchStatus_->setWordWrap(true);f.results->addWidget(maintenanceWorkbenchStatus_);
    maintenanceWorkbenchEvidence_=label({});maintenanceWorkbenchEvidence_->setObjectName("maintenanceWorkbenchEvidence");maintenanceWorkbenchEvidence_->setTextFormat(Qt::PlainText);maintenanceWorkbenchEvidence_->setWordWrap(true);f.results->addWidget(maintenanceWorkbenchEvidence_);
    auto table=[](const char *name){auto *t=new QTableWidget;t->setObjectName(name);reviewPathTable(t);t->setSelectionBehavior(QAbstractItemView::SelectRows);t->setSelectionMode(QAbstractItemView::SingleSelection);t->setEditTriggers(QAbstractItemView::NoEditTriggers);t->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);return t;};
    maintenanceWorkbenchSummary_=table("maintenanceWorkbenchSummary");f.results->addWidget(maintenanceWorkbenchSummary_,1);
    maintenanceWorkbenchRows_=table("maintenanceWorkbenchRows");f.results->addWidget(maintenanceWorkbenchRows_,2);
    maintenanceWorkbenchCommand_=commandPreviewLabel({}, "maintenanceWorkbenchCommand");maintenanceWorkbenchCommand_->setTextFormat(Qt::PlainText);maintenanceWorkbenchCommand_->setTextInteractionFlags(Qt::TextSelectableByMouse);
    auto *command=commandPreviewPane(maintenanceWorkbenchCommand_,"maintenanceWorkbenchCommandPane");command->setMaximumHeight(maintenanceWorkbenchCommand_->fontMetrics().lineSpacing()*2+20);
    f.actions->addWidget(command,1);
    maintenanceWorkbenchClose_=button(tr("返回历史"));maintenanceWorkbenchClose_->setObjectName("maintenanceWorkbenchClose");f.actions->addWidget(maintenanceWorkbenchClose_);
    maintenanceWorkbenchRun_=button(tr("读取包清单"),true);maintenanceWorkbenchRun_->setObjectName("maintenanceWorkbenchRun");f.actions->addWidget(maintenanceWorkbenchRun_);
    // Exact selected result is outside both scrollable panes. A narrow
    // table column or scrolled filename list cannot hide its full identity.
    maintenanceWorkbenchSelected_=new QPlainTextEdit;maintenanceWorkbenchSelected_->setObjectName("maintenanceWorkbenchSelected");
    maintenanceWorkbenchSelected_->setAccessibleName(tr("所选完整对象标识或 SHA-256"));maintenanceWorkbenchSelected_->setReadOnly(true);
    maintenanceWorkbenchSelected_->setPlaceholderText(tr("选择已核验结果后显示完整标识"));
    maintenanceWorkbenchSelected_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);
    maintenanceWorkbenchSelected_->setFixedHeight(maintenanceWorkbenchSelected_->fontMetrics().lineSpacing()*2+18);
    maintenanceWorkbenchSelected_->setVerticalScrollBarPolicy(Qt::ScrollBarAsNeeded);
    f.resultActions->addWidget(maintenanceWorkbenchSelected_,1);
    maintenanceWorkbenchCopy_=button(tr("复制所选完整标识"));maintenanceWorkbenchCopy_->setObjectName("maintenanceWorkbenchCopy");f.resultActions->addWidget(maintenanceWorkbenchCopy_);
    pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,maintenanceWorkbenchNav_,pages_,f.page);
    auto selectionChanged=[this]{
        if(pages_->currentWidget()!=maintenanceWorkbench_)return;
        // A late authentic result cannot reacquire a different selection.
        if(active_&&active_->maintenanceWorkbench&&!pending_){maintenanceWorkbenchPending_.reset();++generation_;cancelActive();if(pages_->currentWidget()!=maintenanceWorkbench_)return;}
        maintenanceWorkbenchGeneration_=generation_;
        maintenanceWorkbenchResult_.reset();{QSignalBlocker r(maintenanceWorkbenchRows_),s(maintenanceWorkbenchSummary_);maintenanceWorkbenchRows_->setRowCount(0);maintenanceWorkbenchSummary_->setRowCount(0);}
        maintenanceWorkbenchEvidence_->clear();maintenanceWorkbenchStatus_->setText(tr("选择已变化，请重新查询。"));
        if(!active_)setStatus(maintenanceWorkbenchStatus_->text());
        updateMaintenanceWorkbench();
    };
    connect(maintenanceWorkbenchMode_,&QComboBox::currentIndexChanged,this,[this,selectionChanged](int){selectionChanged();});
    connect(maintenanceWorkbenchPack_,&QComboBox::currentIndexChanged,this,[this,selectionChanged](int){selectionChanged();});
    connect(maintenanceWorkbenchDisplay_,&QComboBox::currentIndexChanged,this,[this](int){updateMaintenanceWorkbench();});
    connect(maintenanceWorkbenchRun_,&QPushButton::clicked,this,&MainWindow::submitMaintenanceWorkbench);
    connect(maintenanceWorkbenchClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    auto syncCopy=[this]{updateMaintenanceWorkbench();};
    connect(maintenanceWorkbenchRows_,&QTableWidget::itemSelectionChanged,this,syncCopy);
    connect(maintenanceWorkbenchSummary_,&QTableWidget::itemSelectionChanged,this,syncCopy);
    connect(maintenanceWorkbenchRows_,&QTableWidget::currentCellChanged,this,syncCopy);
    connect(maintenanceWorkbenchSummary_,&QTableWidget::currentCellChanged,this,syncCopy);
    connect(maintenanceWorkbenchCopy_,&QPushButton::clicked,this,[this]{
        updateMaintenanceWorkbench();const auto selected=maintenanceWorkbenchSelectedIdentity();
        if(maintenanceWorkbenchCopy_->isEnabled()&&!selected.isEmpty())QApplication::clipboard()->setText(selected);
    });
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=maintenanceWorkbench_)resetMaintenanceWorkbench();updateMaintenanceWorkbench();});
    updateMaintenanceWorkbench();
}
void MainWindow::resetMaintenanceWorkbench(){
    maintenanceWorkbenchTree_.clear();maintenanceWorkbenchGeneration_=0;maintenanceWorkbenchPending_.reset();maintenanceWorkbenchResult_.reset();maintenanceWorkbenchCatalogReady_=false;
    QSignalBlocker b(maintenanceWorkbenchPack_),r(maintenanceWorkbenchRows_),s(maintenanceWorkbenchSummary_);
    maintenanceWorkbenchPack_->clear();maintenanceWorkbenchRows_->setRowCount(0);maintenanceWorkbenchSummary_->setRowCount(0);
    maintenanceWorkbenchSource_->clear();maintenanceWorkbenchExact_->clear();maintenanceWorkbenchSelected_->clear();maintenanceWorkbenchEvidence_->clear();
    maintenanceWorkbenchStatus_->setText(tr("请选择查询范围。"));
}
void MainWindow::openMaintenanceWorkbench(){
    if(!hasRepo_||active_||pages_->currentWidget()==maintenanceWorkbench_)return;
    leavePreview();resetMaintenanceWorkbench();{QSignalBlocker b(maintenanceWorkbenchMode_);maintenanceWorkbenchMode_->setCurrentIndex(0);}
    maintenanceWorkbenchTree_=repo_.tree_id();maintenanceWorkbenchGeneration_=generation_;
    maintenanceWorkbenchSource_->setPlainText(visiblePath(qs(repo_.root())));
    maintenanceWorkbenchStatus_->setText(tr("请先读取当前仓库包清单。"));pages_->setCurrentWidget(maintenanceWorkbench_);setStatus(maintenanceWorkbenchStatus_->text());updateMaintenanceWorkbench();
}
bool MainWindow::maintenanceWorkbenchCurrent() const{
    if(!hasRepo_||!core_.ready()||active_||pending_||pages_->currentWidget()!=maintenanceWorkbench_||maintenanceWorkbenchTree_!=repo_.tree_id()||generation_!=maintenanceWorkbenchGeneration_||!maintenanceWorkbenchResult_)return false;
    const auto &r=*maintenanceWorkbenchResult_;
    if(maintenanceWorkbenchMode_->currentIndex()==1)return r.has_storage_static_info()&&r.storage_static_info().tree_id()==repo_.tree_id();
    return r.has_maintenance_pack()&&r.maintenance_pack().tree_id()==repo_.tree_id()&&qs(r.maintenance_pack().pack_id())==maintenanceWorkbenchPack_->currentData().toString();
}
QString MainWindow::maintenanceWorkbenchSelectedIdentity() const{
    if(!maintenanceWorkbenchCurrent())return {};
    const bool st=maintenanceWorkbenchMode_->currentIndex()==1;
    if(!st&&maintenanceWorkbenchDisplay_->currentIndex()!=0)return {};
    auto *table=st?maintenanceWorkbenchSummary_:maintenanceWorkbenchRows_;
    const int row=table->currentRow(),col=st?2:0;const auto selected=table->selectionModel()->selectedRows();
    if(row<0||row>=table->rowCount()||selected.size()!=1||selected.front().row()!=row||!table->item(row,col)||!table->item(row,col)->data(Qt::UserRole).toBool())return {};
    const auto &r=*maintenanceWorkbenchResult_;QString exact;
    if(st&&row<2)exact=qs(row==0?r.storage_static_info().info_refs_sha256():r.storage_static_info().info_packs_sha256());
    else if(!st&&row<r.maintenance_pack().rows_size())exact=qs(r.maintenance_pack().rows(row).oid());
    return !exact.isEmpty()&&table->item(row,col)->text()==exact?exact:QString{};
}
void MainWindow::updateMaintenanceWorkbench(){
    if(!maintenanceWorkbench_)return;
    maintenanceWorkbenchNav_->setEnabled(hasRepo_&&!active_);
    if(pages_->currentWidget()!=maintenanceWorkbench_)return;
    const bool st=maintenanceWorkbenchMode_->currentIndex()==1;
    const bool scoped=hasRepo_&&handshaken_&&core_.ready()&&!maintenanceWorkbenchTree_.empty()&&maintenanceWorkbenchTree_==repo_.tree_id()&&generation_==maintenanceWorkbenchGeneration_;
    // Another query, context refresh or repository replacement invalidates both
    // displayed observations and catalog. It never inherits a prior receipt.
    if(!scoped){
        resetMaintenanceWorkbench();maintenanceWorkbenchStatus_->setText(tr("仓库或查询范围已变化；返回历史后重新打开。"));
    }
    maintenanceWorkbenchTitle_->setText(st?tr("静态服务元数据 · GD-147"):tr("校验包文件 · GD-132"));
    const auto id=maintenanceWorkbenchPack_->currentData().toString();
    // The exact selected pack can change while its own verification is
    // running; the prior native result is retired before it reaches UI.
    const bool ownActive=active_&&active_->maintenanceWorkbench&&!pending_;
    maintenanceWorkbenchMode_->setEnabled(scoped&&(!active_||ownActive));
    maintenanceWorkbenchPack_->setEnabled(scoped&&!st&&maintenanceWorkbenchCatalogReady_&&(!active_||(ownActive&&active_->kind==Kind::MaintenancePack)));
    maintenanceWorkbenchPack_->setVisible(!st);maintenanceWorkbenchDisplay_->setVisible(!st);
    if(auto *l=maintenanceWorkbench_->findChild<QLabel*>("maintenanceWorkbenchPackLabel"))l->setText(st?tr("更新范围：静态传输辅助文件（仅模拟）"):tr("包索引（已有对象包）"));
    if(auto *l=maintenanceWorkbench_->findChild<QLabel*>("maintenanceWorkbenchDisplayLabel"))l->setVisible(!st);
    maintenanceWorkbenchDisplay_->setEnabled(!st);
    const auto exactNames=st?QStringLiteral("info/refs\nobjects/info/packs"):id.isEmpty()?QString{}:"pack-"+id+".idx\npack-"+id+".pack";

    maintenanceWorkbenchCommand_->setText(st?tr("git update-server-info（仅私有副本）"):id.isEmpty()?tr("git verify-pack（请先选择包索引）"):QStringLiteral("git verify-pack -v pack-")+id+".idx");
    maintenanceWorkbenchRun_->setText(st?tr("核验私有元数据"):!maintenanceWorkbenchCatalogReady_?tr("读取包清单"):tr("查看校验报告"));
    maintenanceWorkbenchRun_->setEnabled(scoped&&!active_&&!pending_&&(st||!maintenanceWorkbenchCatalogReady_||!id.isEmpty()));
    maintenanceWorkbenchRows_->setVisible(!st&&maintenanceWorkbenchDisplay_->currentIndex()==0);
    const auto exact=maintenanceWorkbenchSelectedIdentity();
    maintenanceWorkbenchCopy_->setEnabled(!exact.isEmpty());
    if(maintenanceWorkbenchSelected_->toPlainText()!=exact)maintenanceWorkbenchSelected_->setPlainText(exact);
    if(maintenanceWorkbenchExact_->toPlainText()!=exactNames)maintenanceWorkbenchExact_->setPlainText(exactNames);
}
void MainWindow::submitMaintenanceWorkbench(){
    updateMaintenanceWorkbench();if(!maintenanceWorkbenchRun_->isEnabled())return;
    Job job{Kind::MaintenanceSpace,{}};job.maintenanceWorkbench=true;
    if(maintenanceWorkbenchMode_->currentIndex()==1){job.kind=Kind::StorageStaticInfo;job.request.mutable_storage_static_info()->set_tree_id(repo_.tree_id());}
    else if(!maintenanceWorkbenchCatalogReady_)job.request.mutable_maintenance_space()->set_tree_id(repo_.tree_id());
    else{job.kind=Kind::MaintenancePack;auto *p=job.request.mutable_maintenance_pack();p->set_tree_id(repo_.tree_id());p->set_pack_id(utf8(maintenanceWorkbenchPack_->currentData().toString()));if(!queryPageOid(p->pack_id(),repo_.object_format()))return;}
    {QSignalBlocker r(maintenanceWorkbenchRows_),s(maintenanceWorkbenchSummary_);maintenanceWorkbenchRows_->setRowCount(0);maintenanceWorkbenchSummary_->setRowCount(0);}
    maintenanceWorkbenchResult_.reset();maintenanceWorkbenchPending_=job.request;maintenanceWorkbenchEvidence_->clear();maintenanceWorkbenchStatus_->setText(tr("正在查询…"));maintenanceWorkbenchGeneration_=generation_+1;queue(std::move(job));
}
void MainWindow::completeMaintenanceWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(pages_->currentWidget()!=maintenanceWorkbench_){
        // Navigation alone does not advance generation. Do not leave the
        // abandoned read's pending footer in the destination view, or
        // overwrite a newer task's status.
        if(!active_&&!pending_&&generation_==job.request.generation()&&
           (status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))
            setStatus(tr("原维护查询已结束，未应用旧结果。"));
        return;
    }
    if(!maintenanceWorkbenchPending_){
        if(!active_&&!pending_)setStatus(maintenanceWorkbenchStatus_->text());
        return;
    }
    auto sent=job.request;sent.clear_generation();sent.clear_request_id();
    if(sent.SerializeAsString()!=maintenanceWorkbenchPending_->SerializeAsString())return;
    maintenanceWorkbenchPending_.reset();
    auto terminal=[this](const QString &message){maintenanceWorkbenchStatus_->setText(message);if(!active_&&!pending_)setStatus(message);};
    if(!current||!hasRepo_||maintenanceWorkbenchTree_!=repo_.tree_id()||job.request.generation()!=maintenanceWorkbenchGeneration_||generation_!=maintenanceWorkbenchGeneration_){terminal(tr("旧查询已失效；未显示结果。"));return;}
    if(r.has_failure()){terminal(tr("查询未完成；未发布核验结果（%1）。").arg(int(r.failure().code())));return;}
    const bool st=maintenanceWorkbenchMode_->currentIndex()==1;
    QSignalBlocker rblock(maintenanceWorkbenchRows_),sblock(maintenanceWorkbenchSummary_);
    auto *summary=maintenanceWorkbenchSummary_,*rows=maintenanceWorkbenchRows_;
    auto cell=[](QTableWidget *t,int row,int col,const QString &text,bool exact=false){auto *i=new QTableWidgetItem(text);i->setToolTip("<qt>"+text.toHtmlEscaped()+"</qt>");i->setData(Qt::UserRole,exact);t->setItem(row,col,i);};
    auto headers=[](QTableWidget *t,const QStringList &names){t->setColumnCount(names.size());t->setHorizontalHeaderLabels(names);t->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);t->horizontalHeader()->setStretchLastSection(true);};
    if(!st&&job.kind==Kind::MaintenanceSpace&&r.has_maintenance_space()&&r.maintenance_space().tree_id()==maintenanceWorkbenchTree_&&job.request.maintenance_space().tree_id()==maintenanceWorkbenchTree_){
        QSignalBlocker b(maintenanceWorkbenchPack_);maintenanceWorkbenchPack_->clear();
        const auto &catalog=r.maintenance_space();if(catalog.pack_ids_size()>10000){terminal(tr("包清单超限；未发布选择。"));return;}
        for(const auto &id:catalog.pack_ids())if(queryPageOid(id,repo_.object_format()))maintenanceWorkbenchPack_->addItem("pack-"+qs(id)+".idx",qs(id));
        maintenanceWorkbenchCatalogReady_=true;terminal(maintenanceWorkbenchPack_->count()?tr("已读取实际包清单；请选择并校验。"):tr("没有可选的格式有效包索引；未校验内容。"));return;
    }
    if(!st&&job.kind==Kind::MaintenancePack&&r.has_maintenance_pack()){
        const auto &p=r.maintenance_pack();if(p.tree_id()!=maintenanceWorkbenchTree_||p.tree_id()!=job.request.maintenance_pack().tree_id()||p.pack_id()!=job.request.maintenance_pack().pack_id()||qs(p.pack_id())!=maintenanceWorkbenchPack_->currentData().toString())return terminal(tr("回应范围不匹配；未发布结果。"));
        using namespace gitdock::v1;
        bool good=p.verified()&&p.state()==PACK_FILE_VERIFIED&&p.index_present()&&p.pack_present()&&p.pack_checksum_checked()&&p.pack_checksum_matches()&&p.rows_size()>0&&p.rows_size()<=5000&&p.declared_objects()==unsigned(p.rows_size());
        for(const auto &v:p.rows())good&=queryPageOid(v.oid(),repo_.object_format())&&v.offset()>0&&(v.object_type()=="commit"||v.object_type()=="tree"||v.object_type()=="blob"||v.object_type()=="tag");
        headers(summary,{tr("对象类型"),tr("数量"),tr("状态")});summary->setRowCount(4);
        const QStringList types={"commit","tree","blob","tag"};
        for(int i=0;i<4;++i){int n=0;for(const auto &v:p.rows())if(qs(v.object_type())==types[i])++n;cell(summary,i,0,types[i]);cell(summary,i,1,good?QString::number(n):QStringLiteral("—"));cell(summary,i,2,good?tr("通过"):tr("未完成"));}
        headers(rows,{tr("对象标识"),tr("类型"),tr("字节"),tr("压缩字节"),tr("偏移")});rows->setColumnWidth(0,270);
        rows->setRowCount(good?p.rows_size():0);
        if(good)for(int i=0;i<p.rows_size();++i){const auto &v=p.rows(i);cell(rows,i,0,qs(v.oid()),true);cell(rows,i,1,qs(v.object_type()));cell(rows,i,2,QString::number(v.bytes()));cell(rows,i,3,QString::number(v.packed_bytes()));cell(rows,i,4,QString::number(v.offset()));}
        maintenanceWorkbenchEvidence_->setText(tr(".pack：%1；.idx：%2；包尾部：%3").arg(p.pack_present()?tr("%1 字节").arg(p.observed_pack_bytes()):tr("缺失"),p.index_present()?tr("%1 字节").arg(p.observed_index_bytes()):tr("缺失"),!p.pack_checksum_checked()?tr("未执行"):p.pack_checksum_matches()?tr("匹配（非完整验证）"):tr("不匹配")));
        QString message=tr("未完成完整校验；不提供有效偏移。");
        if(good){maintenanceWorkbenchResult_=r;message=tr("校验通过：已核验 %1 个对象；未修改源包。").arg(p.rows_size());}
        else switch(p.state()){case PACK_FILE_PAIR_MISSING:message=tr("校验失败：关联 .pack 或 .idx 缺失；不提供偏移。");break;case PACK_FILE_HEADER_INVALID:message=tr("校验失败：.pack 文件头或计数不符。");break;case PACK_FILE_CHECKSUM_MISMATCH:message=tr("校验失败：.pack 尾部校验不匹配。");break;case PACK_FILE_NAME_ID_MISMATCH:message=tr("校验失败：.pack 文件名标识不匹配。");break;case PACK_FILE_INDEX_REJECTED:message=tr("校验失败：.idx 结构或校验值不符。");break;case PACK_FILE_NATIVE_PAIR_REJECTED:message=tr("关联包和索引联合核验失败；无法判定具体损坏文件。");break;default:break;}
        terminal(message);return;
    }
    if(st&&job.kind==Kind::StorageStaticInfo&&r.has_storage_static_info()){
        const auto &v=r.storage_static_info();if(v.tree_id()!=maintenanceWorkbenchTree_||v.tree_id()!=job.request.storage_static_info().tree_id())return terminal(tr("回应范围不匹配；未发布结果。"));
        const QRegularExpression digest("^[0-9a-f]{64}$");
        const bool good=v.verified()&&v.independent_ref_catalog_verified()&&v.source_snapshot_rechecked()&&digest.match(qs(v.info_refs_sha256())).hasMatch()&&digest.match(qs(v.info_packs_sha256())).hasMatch();
        headers(summary,{tr("私有文件"),tr("条目"),tr("SHA-256")});summary->setRowCount(2);summary->setColumnWidth(0,150);
        cell(summary,0,0,"info/refs");cell(summary,1,0,"objects/info/packs");cell(summary,0,1,good?QString::number(v.direct_refs()):QStringLiteral("—"));cell(summary,1,1,good?QString::number(v.packs()):QStringLiteral("—"));
        cell(summary,0,2,good?qs(v.info_refs_sha256()):QString{},good);cell(summary,1,2,good?qs(v.info_packs_sha256()):QString{},good);
        if(good){auto observed=r;observed.mutable_storage_static_info()->clear_export_plan_id();observed.mutable_storage_static_info()->clear_export_zip_sha256();observed.mutable_storage_static_info()->clear_export_zip_bytes();maintenanceWorkbenchResult_=std::move(observed);
            maintenanceWorkbenchEvidence_->setText(tr("直接引用 %1，剥离标签引用 %2；info/refs %3 字节，objects/info/packs %4 字节。不是已发布服务文件。").arg(v.direct_refs()).arg(v.peeled_refs()).arg(v.info_refs_bytes()).arg(v.info_packs_bytes()));
        }
        terminal(good?tr("私有元数据实际读回并独立核验；源仓库未更新。"):tr("私有元数据未通过核验；禁止依赖。"));return;
    }
    terminal(tr("回应类型不匹配；未发布结果。"));
}
