// GD133: verified selected pack index in the real read-only workbench.
// No retained execution plan, source modification, or raw process output.
void MainWindow::buildPackIndexWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("读取包索引"),QStringLiteral("git show-index · GD-133"));packIndexPage_=f.page;f.page->setObjectName("packIndexWorkbench");
    f.outer->setContentsMargins(12,8,12,8);f.outer->setSpacing(5);f.conditions->setContentsMargins(6,4,6,4);f.results->setContentsMargins(6,4,6,4);
    auto plain=[&](const char *name,int lines){auto *p=new QPlainTextEdit;p->setObjectName(name);p->setReadOnly(true);p->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);p->setFixedHeight(p->fontMetrics().lineSpacing()*lines+20);return p;};
    f.conditions->addWidget(label(tr("查询条件"),"section"));packIndexSource_=plain("packIndexSource",2);f.conditions->addWidget(packIndexSource_);
    f.conditions->addWidget(label(tr("索引文件")));packIndexPack_=new QComboBox;packIndexPack_->setObjectName("packIndexPack");packIndexPack_->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);packIndexPack_->setMinimumContentsLength(12);f.conditions->addWidget(packIndexPack_);
    packIndexName_=plain("packIndexName",3);f.conditions->addWidget(packIndexName_);
    packIndexRefresh_=button(tr("刷新包清单"));packIndexRefresh_->setObjectName("packIndexRefresh");f.conditions->addWidget(packIndexRefresh_);
    f.conditions->addWidget(label(tr("查看顺序")));packIndexOrder_=new QComboBox;packIndexOrder_->setObjectName("packIndexOrder");packIndexOrder_->addItems({tr("索引顺序"),tr("字节偏移顺序")});f.conditions->addWidget(packIndexOrder_);
    packIndexOffsets_=new QCheckBox(tr("显示偏移量"));packIndexOffsets_->setObjectName("packIndexOffsets");packIndexOffsets_->setChecked(true);f.conditions->addWidget(packIndexOffsets_);
    packIndexCrc_=new QCheckBox(tr("显示校验字段"));packIndexCrc_->setObjectName("packIndexCrc");packIndexCrc_->setChecked(true);f.conditions->addWidget(packIndexCrc_);
    auto *boundary=label(tr("独立副本联合校验；仅显示已核验记录，不表明源对象仍可读。不修复、写入、下载或执行外部程序。"),"info");boundary->setTextFormat(Qt::PlainText);boundary->setWordWrap(true);f.conditions->addWidget(boundary);f.conditions->addStretch();
    packIndexStatus_=label(tr("请先刷新包清单。"),"section");packIndexStatus_->setObjectName("packIndexStatus");packIndexStatus_->setTextFormat(Qt::PlainText);packIndexStatus_->setWordWrap(true);f.results->addWidget(packIndexStatus_);
    packIndexEvidence_=label({});packIndexEvidence_->setObjectName("packIndexEvidence");packIndexEvidence_->setTextFormat(Qt::PlainText);packIndexEvidence_->setWordWrap(true);f.results->addWidget(packIndexEvidence_);
    packIndexRows_=new QTableWidget(0,3);packIndexRows_->setObjectName("packIndexRows");packIndexRows_->setHorizontalHeaderLabels({tr("对象"),tr("字节偏移"),tr("校验字段")});packIndexRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);packIndexRows_->setSelectionBehavior(QAbstractItemView::SelectRows);packIndexRows_->setSelectionMode(QAbstractItemView::SingleSelection);packIndexRows_->verticalHeader()->hide();packIndexRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);packIndexRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);packIndexRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::ResizeToContents);packIndexRows_->setTextElideMode(Qt::ElideRight);f.results->addWidget(packIndexRows_,1);
    packIndexRawToggle_=button(tr("原始输出（结构化 / 脱敏）"));packIndexRawToggle_->setObjectName("packIndexRawToggle");f.results->addWidget(packIndexRawToggle_);
    packIndexRaw_=new QPlainTextEdit;packIndexRaw_->setObjectName("packIndexRaw");packIndexRaw_->setReadOnly(true);packIndexRaw_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);packIndexRaw_->hide();f.results->addWidget(packIndexRaw_,1);
    packIndexSelected_=plain("packIndexSelected",2);packIndexSelected_->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));packIndexSelected_->setFixedHeight(packIndexSelected_->fontMetrics().lineSpacing()*2+22);packIndexSelected_->setAccessibleName(tr("所选完整对象标识"));packIndexSelected_->setPlaceholderText(tr("选择核验记录后显示完整对象标识"));f.resultActions->addWidget(packIndexSelected_,1);
    packIndexCopy_=button(tr("复制标识"));packIndexCopy_->setObjectName("packIndexCopy");f.resultActions->addWidget(packIndexCopy_);
    packIndexLocate_=button(tr("对象详情"));packIndexLocate_->setObjectName("packIndexLocate");f.resultActions->addWidget(packIndexLocate_);
    packIndexCommand_=commandPreviewLabel({},"packIndexCommand");packIndexCommand_->setTextFormat(Qt::PlainText);f.actions->addWidget(commandPreviewPane(packIndexCommand_,"packIndexCommandPane"),1);
    auto *close=button(tr("返回历史"));f.actions->addWidget(close);packIndexRead_=button(tr("读取索引"),true);packIndexRead_->setObjectName("packIndexRead");f.actions->addWidget(packIndexRead_);
    pages_->addWidget(f.page);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,packIndexNav_,pages_,f.page);
    connect(packIndexRefresh_,&QPushButton::clicked,this,[this]{submitPackIndexWorkbench(true);});connect(packIndexRead_,&QPushButton::clicked,this,[this]{submitPackIndexWorkbench(false);});
    connect(packIndexPack_,&QComboBox::currentIndexChanged,this,[this]{if(pages_->currentWidget()!=packIndexPage_)return;clearPackIndexWorkbench(false);packIndexStatus_->setText(tr("选择已变化；旧结果已失效，请明确重新读取。"));updatePackIndexWorkbench();});
    connect(packIndexOrder_,&QComboBox::currentIndexChanged,this,&MainWindow::renderPackIndexWorkbench);
    connect(packIndexOffsets_,&QCheckBox::toggled,this,[this](bool checked){packIndexRows_->setColumnHidden(1,!checked);updatePackIndexWorkbench();});connect(packIndexCrc_,&QCheckBox::toggled,this,[this](bool checked){packIndexRows_->setColumnHidden(2,!checked);updatePackIndexWorkbench();});
    connect(packIndexRows_,&QTableWidget::itemSelectionChanged,this,&MainWindow::updatePackIndexWorkbench);connect(packIndexRows_,&QTableWidget::currentCellChanged,this,&MainWindow::updatePackIndexWorkbench);
    connect(packIndexRawToggle_,&QPushButton::clicked,this,[this]{if(packIndexWorkbenchCurrent())packIndexRaw_->setVisible(!packIndexRaw_->isVisible());});
    connect(packIndexCopy_,&QPushButton::clicked,this,[this]{const auto oid=packIndexSelectedOid();if(!oid.isEmpty())QApplication::clipboard()->setText(oid);});
    connect(packIndexLocate_,&QPushButton::clicked,this,[this]{const auto oid=packIndexSelectedOid();const auto tree=packIndexTree_;if(oid.isEmpty()||active_||pending_)return;openObjectQueryPage();if(hasRepo_&&!active_&&!pending_&&repo_.tree_id()==tree&&pages_->currentWidget()==objectQueryPage_){objectQueryOid_->setText(oid);objectQueryStatus_->setText(tr("已定位索引对象；确认后单独读取。"));setStatus(objectQueryStatus_->text());updateObjectQueryPage();}});
    connect(close,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==packIndexPage_;if(packIndexVisible_&&!now){packIndexVisible_=false;packIndexTree_.clear();clearPackIndexWorkbench(true);packIndexSource_->clear();}packIndexVisible_=now;updatePackIndexWorkbench();});updatePackIndexWorkbench();
}
void MainWindow::openPackIndexWorkbench(){
    if(!hasRepo_||active_||pending_||pages_->currentWidget()==packIndexPage_)return;
    leavePreview();clearPackIndexWorkbench(true);packIndexTree_=repo_.tree_id();packIndexGeneration_=generation_;
    {QSignalBlocker a(packIndexOrder_),b(packIndexOffsets_),c(packIndexCrc_);packIndexOrder_->setCurrentIndex(0);packIndexOffsets_->setChecked(true);packIndexCrc_->setChecked(true);}
    packIndexRows_->setColumnHidden(1,false);packIndexRows_->setColumnHidden(2,false);
    packIndexSource_->setPlainText(visiblePath(qs(repo_.root())));packIndexStatus_->setText(tr("请先刷新包清单。"));pages_->setCurrentWidget(packIndexPage_);updatePackIndexWorkbench();
}
void MainWindow::clearPackIndexWorkbench(bool catalog){
    const bool own=packIndexPending_&&active_&&!pending_&&(active_->kind==Kind::PackIndexRead||active_->kind==Kind::PackIndexCatalog)&&active_->request.request_id()==packIndexRequest_&&active_->request.generation()==packIndexGeneration_&&generation_==packIndexGeneration_;
    ++packIndexEpoch_;packIndexPending_.reset();packIndexResult_.reset();packIndexRequest_=packIndexSubmittedEpoch_=0;
    {QSignalBlocker b(packIndexRows_);packIndexRows_->setRowCount(0);}packIndexSelected_->clear();packIndexEvidence_->clear();packIndexRaw_->clear();packIndexRaw_->hide();
    if(catalog){QSignalBlocker b(packIndexPack_);packIndexPack_->clear();packIndexCatalogReady_=false;packIndexName_->clear();}
    if(own){++generation_;cancelActive();}packIndexGeneration_=generation_;
}
bool MainWindow::packIndexWorkbenchCurrent() const{
    return hasRepo_&&handshaken_&&core_.ready()&&!active_&&!pending_&&pages_->currentWidget()==packIndexPage_&&packIndexTree_==repo_.tree_id()&&packIndexResult_&&packIndexGeneration_==generation_&&packIndexSubmittedEpoch_==packIndexEpoch_&&packIndexRequest_>0&&packIndexResult_->tree_id()==packIndexTree_&&qs(packIndexResult_->pack_id())==packIndexPack_->currentData().toString();
}
QString MainWindow::packIndexSelectedOid() const{
    if(!packIndexWorkbenchCurrent()||!packIndexResult_->verified())return {};
    const int row=packIndexRows_->currentRow();const auto selected=packIndexRows_->selectionModel()->selectedRows();if(row<0||selected.size()!=1||selected.front().row()!=row||!packIndexRows_->item(row,0))return {};
    const auto *cell=packIndexRows_->item(row,0);const auto oid=cell->data(Qt::UserRole).toString();if(cell->text()!=oid||!queryPageOid(utf8(oid),repo_.object_format()))return {};
    for(const auto &v:packIndexResult_->rows())if(qs(v.oid())==oid)return oid;return {};
}
void MainWindow::updatePackIndexWorkbench(){
    if(!packIndexPage_)return;packIndexNav_->setEnabled(hasRepo_&&!active_);if(pages_->currentWidget()!=packIndexPage_)return;
    const bool scope=hasRepo_&&handshaken_&&core_.ready()&&!packIndexTree_.empty()&&packIndexTree_==repo_.tree_id()&&packIndexGeneration_==generation_;
    if(!scope){clearPackIndexWorkbench(true);packIndexTree_.clear();packIndexSource_->clear();packIndexStatus_->setText(tr("仓库或连接已变化；返回历史重新打开。"));}
    const auto id=packIndexPack_->currentData().toString();const bool own=active_&&active_->kind==Kind::PackIndexRead&&active_->request.request_id()==packIndexRequest_&&!pending_;
    packIndexPack_->setEnabled(scope&&packIndexCatalogReady_&&(!active_||own));packIndexRefresh_->setEnabled(scope&&!active_&&!pending_);packIndexRead_->setEnabled(scope&&packIndexCatalogReady_&&!active_&&!pending_&&queryPageOid(utf8(id),repo_.object_format()));
    const bool current=packIndexWorkbenchCurrent(),verified=current&&packIndexResult_->verified();packIndexOrder_->setEnabled(verified);packIndexOffsets_->setEnabled(verified);packIndexCrc_->setEnabled(verified);packIndexRawToggle_->setEnabled(current);
    const auto oid=packIndexSelectedOid();packIndexCopy_->setEnabled(!oid.isEmpty());packIndexLocate_->setEnabled(!oid.isEmpty());if(packIndexSelected_->toPlainText()!=oid)packIndexSelected_->setPlainText(oid);
    const auto name=id.isEmpty()?QString{}:"pack-"+id+".idx";if(packIndexName_->toPlainText()!=name)packIndexName_->setPlainText(name);packIndexCommand_->setText(id.isEmpty()?tr("git show-index · 请选择索引"):QStringLiteral("git show-index < ")+name);
    if(!active_&&!pending_)setStatus(packIndexStatus_->text());
}
void MainWindow::submitPackIndexWorkbench(bool catalog){
    updatePackIndexWorkbench();if(catalog?!packIndexRefresh_->isEnabled():!packIndexRead_->isEnabled())return;
    const auto id=packIndexPack_->currentData().toString();clearPackIndexWorkbench(catalog);gitdock::v1::Request q;
    if(catalog)q.mutable_maintenance_space()->set_tree_id(packIndexTree_);else{auto *v=q.mutable_maintenance_index();v->set_tree_id(packIndexTree_);v->set_pack_id(utf8(id));}
    packIndexPending_=q;packIndexRequest_=id_+1;packIndexGeneration_=generation_+1;packIndexSubmittedEpoch_=packIndexEpoch_;packIndexStatus_->setText(tr("正在查询当前选择…"));queue({catalog?Kind::PackIndexCatalog:Kind::PackIndexRead,std::move(q)});
}
void MainWindow::renderPackIndexWorkbench(){
    if(!packIndexWorkbenchCurrent()||!packIndexResult_->verified())return;
    const auto selected=packIndexSelectedOid();QVector<int> sequence;for(int i=0;i<packIndexResult_->rows_size();++i)sequence.append(i);
    if(packIndexOrder_->currentIndex()==1)std::sort(sequence.begin(),sequence.end(),[this](int a,int b){return packIndexResult_->rows(a).offset()<packIndexResult_->rows(b).offset();});
    {QSignalBlocker b(packIndexRows_);packIndexRows_->clearSelection();packIndexRows_->setCurrentCell(-1,-1);packIndexRows_->setRowCount(sequence.size());int chosen=-1;for(int i=0;i<sequence.size();++i){const auto &v=packIndexResult_->rows(sequence[i]);const QString oid=qs(v.oid());const QStringList cells{oid,QString::number(v.offset()),v.crc32().empty()?tr("未提供"):qs(v.crc32())};for(int j=0;j<3;++j){auto *cell=new QTableWidgetItem(cells[j]);cell->setData(Qt::AccessibleTextRole,cells[j]);cell->setData(Qt::UserRole,cells[j]);cell->setToolTip("<qt>"+cells[j].toHtmlEscaped()+"</qt>");packIndexRows_->setItem(i,j,cell);}if(oid==selected)chosen=i;}if(chosen>=0){packIndexRows_->setCurrentCell(chosen,0);packIndexRows_->selectRow(chosen);packIndexRows_->scrollToItem(packIndexRows_->item(chosen,0),QAbstractItemView::EnsureVisible);}}
    updatePackIndexWorkbench();
}
void MainWindow::completePackIndexWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    using namespace gitdock::v1;
    if(pages_->currentWidget()!=packIndexPage_){if(!active_&&!pending_&&job.request.generation()+1==generation_&&(status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))setStatus(tr("原索引查询已结束，未应用旧结果。"));return;}
    if(!packIndexPending_){updatePackIndexWorkbench();return;}
    auto sent=job.request;sent.clear_generation();sent.clear_request_id();if(sent.SerializeAsString()!=packIndexPending_->SerializeAsString()||job.request.request_id()!=packIndexRequest_||job.request.generation()!=packIndexGeneration_)return;
    packIndexPending_.reset();auto terminal=[this](const QString &s){packIndexStatus_->setText(s);updatePackIndexWorkbench();};
    if(!current||!hasRepo_||packIndexGeneration_!=generation_||packIndexTree_!=repo_.tree_id()||packIndexSubmittedEpoch_!=packIndexEpoch_||r.request_id()!=packIndexRequest_||r.generation()!=packIndexGeneration_){terminal(tr("旧范围已失效；未取得结果。"));return;}
    if(r.has_failure()){terminal(tr("查询未完成；未取得有效索引结论（%1）。").arg(int(r.failure().code())));return;}
    if(job.kind==Kind::PackIndexCatalog&&r.has_maintenance_space()&&r.maintenance_space().tree_id()==packIndexTree_){
        const auto &v=r.maintenance_space();QSet<QString> seen;if(v.pack_ids_size()>10000){terminal(tr("包清单超限；未发布选择。"));return;}
        for(const auto &id:v.pack_ids()){if(!queryPageOid(id,repo_.object_format())||seen.contains(qs(id))){terminal(tr("包清单身份不一致；未发布选择。"));return;}seen.insert(qs(id));}
        {QSignalBlocker b(packIndexPack_);for(const auto &id:v.pack_ids())packIndexPack_->addItem("pack-"+qs(id)+".idx",qs(id));}packIndexCatalogReady_=true;terminal(seen.isEmpty()?tr("未观察到可选索引。"):tr("已读取实际包清单；选择后明确读取索引。"));return;
    }
    if(job.kind!=Kind::PackIndexRead||!r.has_maintenance_index()){terminal(tr("查询未完成；不提供有效偏移。"));return;}
    const auto &v=r.maintenance_index();const auto &q=job.request.maintenance_index();
    bool shape=v.tree_id()==packIndexTree_&&q.tree_id()==packIndexTree_&&v.pack_id()==q.pack_id()&&qs(v.pack_id())==packIndexPack_->currentData().toString()&&v.rows_size()<=5000&&v.ByteSizeLong()<=2*1024*1024;
    const bool good=v.verified()&&v.state()==PACK_INDEX_VERIFIED&&v.index_present()&&v.pack_present()&&!v.missing_pair()&&(!v.v2_checksum_checked()||v.v2_checksum_matches())&&v.rows_size()>0;
    QSet<QString> ids;QSet<qulonglong> offsets;for(const auto &row:v.rows()){const auto oid=qs(row.oid());const auto crc=qs(row.crc32());shape &= queryPageOid(row.oid(),repo_.object_format())&&!ids.contains(oid)&&row.offset()>=12&&!offsets.contains(row.offset())&&(crc.isEmpty()||QRegularExpression("^[0-9a-f]{8}$").match(crc).hasMatch())&&(row.object_type()=="commit"||row.object_type()=="tree"||row.object_type()=="blob"||row.object_type()=="tag");ids.insert(oid);offsets.insert(row.offset());}
    if(!shape||(!good&&(v.verified()||v.rows_size()!=0||v.state()<PACK_INDEX_PAIR_MISSING||v.state()>PACK_INDEX_NATIVE_DECODE_REJECTED))){terminal(tr("回应不一致；不提供有效偏移。"));return;}
    packIndexResult_=v;packIndexEvidence_->setText(tr("观测索引：%1 字节；最低所需：%2；校验字段：%3").arg(v.observed_index_bytes()).arg(v.required_minimum_bytes()).arg(!v.v2_checksum_checked()?tr("未核对"):v.v2_checksum_matches()?tr("匹配（非独立充分证明）"):tr("不匹配")));
    QStringList lines;if(good)for(const auto &row:v.rows())lines<<QString("%1 %2 %3").arg(row.offset()).arg(qs(row.oid()),qs(row.crc32()));
    packIndexRaw_->setPlainText(tr("原始进程输出未采集；仅为实际结构化诊断。")+QStringLiteral("\n")+(good?lines.join('\n'):tr("索引未通过完整校验，无有效位置。")));
    if(good){terminal(tr("索引记录 · %1 项；独立副本关联包已核验。").arg(v.rows_size()));renderPackIndexWorkbench();}
    else{
        QString reason;switch(v.state()){case PACK_INDEX_PAIR_MISSING:reason=tr("关联包或索引缺失");break;case PACK_INDEX_HEADER_SHORT:reason=tr("索引头部截断");break;case PACK_INDEX_V2_LENGTH_MISMATCH:reason=tr("索引结构或长度不符");break;case PACK_INDEX_V2_CHECKSUM_MISMATCH:reason=tr("索引校验值不符");break;case PACK_INDEX_NATIVE_PAIR_REJECTED:reason=tr("关联包未通过原生联合校验");break;case PACK_INDEX_NATIVE_DECODE_REJECTED:reason=tr("索引未通过原生解码");break;default:reason=tr("未取得可靠诊断");break;}
        packIndexEvidence_->setText(packIndexEvidence_->text()+tr("；不提供有效文件偏移。"));terminal(tr("索引未完成：%1；不提供有效文件偏移。").arg(reason));
    }
}
