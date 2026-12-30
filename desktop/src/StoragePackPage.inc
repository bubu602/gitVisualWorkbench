// GD137/GD138 preview workbench: existing private candidate queries only.
// The existing quick export route keeps its own fresh selection/consent and
// exact publication transaction. This page never retains output authority.
void MainWindow::buildStoragePackPage(){
    storagePackPage_=new QWidget(pages_);storagePackPage_->setObjectName("storagePackPage");storagePackPage_->setAccessibleName(tr("对象包与索引"));
    auto *outer=column(storagePackPage_,14);outer->setSpacing(8);storagePackPageHeading_=label(tr("创建对象包 · GD-137"),"title");outer->addWidget(storagePackPageHeading_);
    auto *note=label(tr("私有候选预览 · 不公布文件、不导入对象库、不执行任意命令。对象包可能包含真实历史和文件内容。"),"info");note->setWordWrap(true);outer->addWidget(note);
    auto *split=new QSplitter(Qt::Horizontal,storagePackPage_);split->setChildrenCollapsible(false);outer->addWidget(split,1);
    auto *left=new QWidget;auto *l=column(left,10);l->addWidget(label(tr("操作设置"),"section"));
    storagePackPageMode_=new QComboBox;storagePackPageMode_->setObjectName("storagePackPageMode");storagePackPageMode_->addItems({tr("创建对象包（私有候选）"),tr("创建包索引（严格校验）")});l->addWidget(storagePackPageMode_);
    storagePackPageOids_=new QPlainTextEdit;storagePackPageOids_->setObjectName("storagePackPageOids");storagePackPageOids_->setPlaceholderText(tr("每行一个完整提交标识；最多16个"));storagePackPageOids_->setMinimumHeight(94);l->addWidget(storagePackPageOids_);
    storagePackPageInput_=new QLineEdit;storagePackPageInput_->setObjectName("storagePackPageInput");storagePackPageInput_->setPlaceholderText(tr("选择本机 .pack 文件（≤384 KiB）"));l->addWidget(storagePackPageInput_);
    storagePackPageBrowse_=button(tr("选择本机包文件…"));storagePackPageBrowse_->setObjectName("storagePackPageBrowse");l->addWidget(storagePackPageBrowse_);
    auto *strict=new QCheckBox(tr("严格核验对象 / 匹配包与索引"));strict->setChecked(true);strict->setEnabled(false);l->addWidget(strict);
    auto *noImport=new QCheckBox(tr("导入当前对象库（不可用）"));noImport->setEnabled(false);l->addWidget(noImport);
    auto *noPublish=label(tr("输出目录与前缀：本页不接受发布授权。配套索引只作为私有候选验证；标准输出、覆盖和导入不可用。现有独立本机输出流程需要重新选择与授权。"),"info");noPublish->setWordWrap(true);l->addWidget(noPublish);
    storagePackPageConsent_=new QCheckBox(tr("同意生成私有候选（不输出）"));storagePackPageConsent_->setObjectName("storagePackPageConsent");l->addWidget(storagePackPageConsent_);l->addStretch();split->addWidget(left);
    auto *right=new QWidget;auto *r=column(right,10);r->addWidget(label(tr("私有候选回执 · 实际检查"),"section"));
    storagePackPageStatus_=label(tr("尚未运行"),"info");storagePackPageStatus_->setObjectName("storagePackPageStatus");storagePackPageStatus_->setTextFormat(Qt::PlainText);storagePackPageStatus_->setWordWrap(true);r->addWidget(storagePackPageStatus_);
    storagePackPageFacts_=new QTableWidget(0,3);storagePackPageFacts_->setObjectName("storagePackPageFacts");storagePackPageFacts_->setHorizontalHeaderLabels({tr("内容 / 来源"),tr("实际值"),tr("结果")});storagePackPageFacts_->setEditTriggers(QAbstractItemView::NoEditTriggers);storagePackPageFacts_->setSelectionMode(QAbstractItemView::NoSelection);storagePackPageFacts_->verticalHeader()->hide();storagePackPageFacts_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Interactive);storagePackPageFacts_->setColumnWidth(0,125);storagePackPageFacts_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);storagePackPageFacts_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::ResizeToContents);storagePackPageFacts_->setWordWrap(true);r->addWidget(storagePackPageFacts_,1);split->addWidget(right);split->setSizes({500,630});
    connect(split,&QSplitter::splitterMoved,this,[this]{storagePackPageFacts_->resizeRowsToContents();});
    outer->addWidget(line());storagePackPageRelation_=label(tr("组件关系（说明，不执行）：git pack-objects"),"info");storagePackPageRelation_->setWordWrap(true);outer->addWidget(storagePackPageRelation_);
    auto *actions=new QHBoxLayout;outer->addLayout(actions);storagePackPageClose_=button(tr("返回历史"));storagePackPageClose_->setObjectName("storagePackPageClose");actions->addWidget(storagePackPageClose_);
    storagePackPageQuick_=button(tr("另行选择本机输出…"));storagePackPageQuick_->setObjectName("storagePackPageQuick");actions->addWidget(storagePackPageQuick_);actions->addStretch();
    storagePackPageRun_=button(tr("生成私有候选"),true);storagePackPageRun_->setObjectName("storagePackPageRun");actions->addWidget(storagePackPageRun_);pages_->addWidget(storagePackPage_);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,storagePackPageNav_,pages_,storagePackPage_);
    auto changed=[this]{
        if(storagePackPageUpdating_)return;
        {const QSignalBlocker b(storagePackPageConsent_);storagePackPageConsent_->setChecked(false);}
        storagePackPageReceiptMode_=-1;storagePackPageVerifiedFacts_.clear();
        storagePackPageFacts_->setRowCount(0);storagePackPageStatus_->setText(tr("操作或输入已变化，请重新授权并运行。"));
        updateStoragePackPage();
    };
    connect(storagePackPageMode_,qOverload<int>(&QComboBox::currentIndexChanged),this,changed);connect(storagePackPageOids_,&QPlainTextEdit::textChanged,this,changed);connect(storagePackPageInput_,&QLineEdit::textChanged,this,changed);connect(storagePackPageConsent_,&QCheckBox::toggled,this,&MainWindow::updateStoragePackPage);
    connect(storagePackPageBrowse_,&QPushButton::clicked,this,[this]{if(!storagePackPageBrowse_->isEnabled())return;const auto tree=storagePackPageTree_;const auto gen=storagePackPageGeneration_;
        const auto selected=QFileDialog::getOpenFileName(this,tr("选择对象包"),{},tr("Git pack (*.pack)"));
        if(!selected.isEmpty()&&pages_->currentWidget()==storagePackPage_&&repo_.tree_id()==tree&&generation_==gen&&!active_)storagePackPageInput_->setText(selected);});
    connect(storagePackPageRun_,&QPushButton::clicked,this,&MainWindow::submitStoragePackPage);
    connect(storagePackPageClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(storagePackPageQuick_,&QPushButton::clicked,this,[this]{if(!storagePackPageQuick_->isEnabled())return;
        const bool index=storagePackPageMode_->currentIndex()==1;
        // No previous bytes/token/consent passed to this existing route.
        pages_->setCurrentWidget(historyPage_);if(index)prepareStorageInput(false);else prepareStoragePack();
    });
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{
        if(pages_->currentWidget()!=storagePackPage_){
            if(storagePackPagePending_&&active_&&active_->storageWorkbench&&active_->request.generation()==storagePackPageGeneration_&&generation_==storagePackPageGeneration_){++generation_;cancelActive();}
            clearStoragePackPage();
        }
        updateStoragePackPage();
    });updateStoragePackPage();
}
void MainWindow::clearStoragePackPage(){
    if(!storagePackPage_)return;
    QScopedValueRollback<bool> updating(storagePackPageUpdating_,true);
    storagePackPagePending_=false;storagePackPageSelection_.reset();storagePackPageTree_.clear();storagePackPageGeneration_=0;storagePackPageSubmittedInput_.clear();storagePackPageReceiptMode_=-1;storagePackPageVerifiedFacts_.clear();
    storagePackPageMode_->setCurrentIndex(0);storagePackPageOids_->clear();storagePackPageInput_->clear();storagePackPageConsent_->setChecked(false);storagePackPageFacts_->setRowCount(0);storagePackPageStatus_->setText(tr("尚未运行"));
}
void MainWindow::openStoragePackPage(){
    if(!hasRepo_||active_||!storagePackPage_||pages_->currentWidget()==storagePackPage_)return;
    leavePreview();clearStoragePackPage();storagePackPageTree_=repo_.tree_id();storagePackPageGeneration_=generation_;
    {QSignalBlocker b(storagePackPageOids_);storagePackPageOids_->setPlainText(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_);}
    pages_->setCurrentWidget(storagePackPage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(storagePackPageNav_,0,6);updateStoragePackPage();
}
void MainWindow::updateStoragePackPage(){
    if(!storagePackPage_||storagePackPageUpdating_)return;
    QScopedValueRollback<bool> updating(storagePackPageUpdating_,true);storagePackPageNav_->setEnabled(hasRepo_&&!active_);
    const bool visible=pages_->currentWidget()==storagePackPage_;
    const bool scoped=visible&&hasRepo_&&core_.ready()&&!storagePackPageTree_.empty()&&repo_.tree_id()==storagePackPageTree_&&generation_==storagePackPageGeneration_;
    if(visible&&!scoped){clearStoragePackPage();storagePackPageStatus_->setText(tr("工作台范围已变化；旧候选已失效。请重新打开。"));}
    const bool index=storagePackPageMode_->currentIndex()==1;
    storagePackPageHeading_->setText(index?tr("创建包索引 · GD-138"):tr("创建对象包 · GD-137"));storagePackPageRelation_->setText(index?tr("组件关系（说明，不执行）：git index-pack --strict"):tr("组件关系（说明，不执行）：git pack-objects"));
    storagePackPageOids_->setVisible(!index);storagePackPageInput_->setVisible(index);storagePackPageBrowse_->setVisible(index);
    const bool ready=scoped&&!active_&&!storagePackPagePending_;
    bool valid=index?QDir::isAbsolutePath(storagePackPageInput_->text()):false;
    if(!index){const auto ids=storagePackPageOids_->toPlainText().split(QRegularExpression("\\s+"),Qt::SkipEmptyParts);QSet<QString> seen;valid=!ids.isEmpty()&&ids.size()<=16;for(const auto &oid:ids){if(!fullStorageOid(oid,repo_.object_format()=="sha256"?64:40)||seen.contains(oid))valid=false;seen.insert(oid);}}
    storagePackPageMode_->setEnabled(ready);storagePackPageOids_->setEnabled(ready);storagePackPageInput_->setEnabled(ready);storagePackPageBrowse_->setEnabled(ready);storagePackPageConsent_->setEnabled(ready&&valid);storagePackPageRun_->setEnabled(ready&&valid&&storagePackPageConsent_->isChecked());storagePackPageQuick_->setEnabled(ready);
    if(visible&&hasRepo_&&!active_&&!pending_&&!storagePackPagePending_)setStatus(storagePackPageStatus_->text());
}
bool MainWindow::storagePackPageReceiptCurrent() const{
    // Match the exact positive receipt projection against the live controls.
    // No raw pack/index bytes, plan token, or write capability is retained.
    if(!storagePackPage_||pages_->currentWidget()!=storagePackPage_||!hasRepo_||!core_.ready()||active_||storagePackPagePending_||storagePackPageSelection_||
       storagePackPageTree_.empty()||repo_.tree_id()!=storagePackPageTree_||generation_!=storagePackPageGeneration_||
       storagePackPageReceiptMode_<0||storagePackPageMode_->currentIndex()!=storagePackPageReceiptMode_||
       storagePackPageSubmittedInput_!=(storagePackPageReceiptMode_==1?storagePackPageInput_->text():storagePackPageOids_->toPlainText())||
       storagePackPageVerifiedFacts_.isEmpty()||storagePackPageFacts_->rowCount()!=storagePackPageVerifiedFacts_.size())return false;
    for(int i=0;i<storagePackPageVerifiedFacts_.size();++i){const auto &row=storagePackPageVerifiedFacts_[i];if(row.size()!=3)return false;
        for(int j=0;j<3;++j)if(!storagePackPageFacts_->item(i,j)||storagePackPageFacts_->item(i,j)->text()!=row[j])return false;}
    return true;
}
void MainWindow::submitStoragePackPage(){
    updateStoragePackPage();if(!storagePackPageRun_->isEnabled())return;
    storagePackPageReceiptMode_=-1;storagePackPageVerifiedFacts_.clear();storagePackPageFacts_->setRowCount(0);
    gitdock::v1::Request q;const bool index=storagePackPageMode_->currentIndex()==1;
    storagePackPageSubmittedInput_=index?storagePackPageInput_->text():storagePackPageOids_->toPlainText();
    if(index){const auto bytes=readStoragePackFile(storagePackPageSubmittedInput_);if(bytes.isEmpty()){storagePackPageStatus_->setText(tr("本机输入不可读、不是 PACK、超限或发生变化；未提交。"));return;}
        auto *v=q.mutable_storage_index();v->set_tree_id(storagePackPageTree_);v->set_pack(bytes.constData(),size_t(bytes.size()));}
    else{auto *v=q.mutable_storage_pack();v->set_tree_id(storagePackPageTree_);for(const auto &oid:storagePackPageSubmittedInput_.split(QRegularExpression("\\s+"),Qt::SkipEmptyParts))v->add_commit_oids(utf8(oid));}
    storagePackPageSelection_=q;storagePackPageGeneration_=generation_+1;storagePackPagePending_=true;
    storagePackPageFacts_->setRowCount(0);storagePackPageStatus_->setText(tr("正在进行独立私有原生检查；不会公布文件。"));
    {QSignalBlocker b(storagePackPageConsent_);storagePackPageConsent_->setChecked(false);}
    Job job{index?Kind::StorageIndex:Kind::StoragePack,std::move(q)};job.storageWorkbench=true;queue(std::move(job));
}
void MainWindow::showStoragePackPage(const gitdock::v1::Request &q,const gitdock::v1::Response &r,bool canceled){
    using namespace gitdock::v1;
    // This prototype never passes an export token to any publication path.
    // Release the exact scoped native candidate after the query.
    const bool token=(r.has_storage_pack()&&r.storage_pack().export_plan_id().size()==32)||(r.has_storage_index()&&r.storage_index().export_plan_id().size()==32);
    const bool index=q.has_storage_index();const bool same=storagePackPageSelection_&&(index?storagePackPageSelection_->has_storage_index()&&storagePackPageSelection_->storage_index().SerializeAsString()==q.storage_index().SerializeAsString():q.has_storage_pack()&&storagePackPageSelection_->has_storage_pack()&&storagePackPageSelection_->storage_pack().SerializeAsString()==q.storage_pack().SerializeAsString());
    const bool current=pages_->currentWidget()==storagePackPage_&&storagePackPagePending_&&same&&hasRepo_&&!active_&&generation_==storagePackPageGeneration_&&q.generation()==generation_&&repo_.tree_id()==storagePackPageTree_&&storagePackPageMode_->currentIndex()==(index?1:0)&&storagePackPageSubmittedInput_==(index?storagePackPageInput_->text():storagePackPageOids_->toPlainText());
    if(token)retireScopedReadReceipt(r.request_id());
    if(!current||!core_.ready()||!hasRepo_){if(pages_->currentWidget()==storagePackPage_&&storagePackPagePending_){storagePackPagePending_=false;storagePackPageSelection_.reset();storagePackPageFacts_->setRowCount(0);storagePackPageStatus_->setText(tr("旧输入结果已失效。"));updateStoragePackPage();}return;}
    storagePackPagePending_=false;storagePackPageSelection_.reset();storagePackPageFacts_->setRowCount(0);
    if(canceled||r.has_failure()){storagePackPageStatus_->setText(canceled?tr("已取消，不保留候选。"):tr("查询未通过或不可用；未公布文件。"));updateStoragePackPage();return;}
    QVector<QStringList> checkedFacts;
    auto add=[&](const QString &name,const QString &value,const QString &state){const int row=storagePackPageFacts_->rowCount();storagePackPageFacts_->insertRow(row);const QStringList fields{name,value,state};checkedFacts.push_back(fields);for(int i=0;i<3;++i){auto *item=new QTableWidgetItem(fields[i]);item->setToolTip(fields[i]);storagePackPageFacts_->setItem(row,i,item);}};
    const int width=repo_.object_format()=="sha256"?64:40;bool valid=false,rejected=false;
    if(!index&&r.has_storage_pack()){
        const auto &v=r.storage_pack();const auto &input=q.storage_pack();bool bound=v.source_snapshot_rechecked()&&v.tree_id()==input.tree_id()&&v.commit_oids_size()==input.commit_oids_size()&&v.input_rows_size()==input.commit_oids_size()&&v.input_rows_size()>0&&v.input_rows_size()<=16;
        for(int i=0;bound&&i<v.input_rows_size();++i){const auto &row=v.input_rows(i);bound=fullStorageOid(qs(row.oid()),width)&&row.oid()==v.commit_oids(i)&&row.oid()==input.commit_oids(i)&&((row.state()==PACK_INPUT_COMMIT&&row.object_type()=="commit")||(row.state()==PACK_INPUT_MISSING&&row.object_type().empty())||(row.state()==PACK_INPUT_NOT_COMMIT&&(row.object_type()=="tree"||row.object_type()=="blob"||row.object_type()=="tag")));rejected|=row.state()!=PACK_INPUT_COMMIT;}
        if(bound&&v.inputs_rejected()==rejected&&v.packing_attempted()!=rejected){
            if(rejected)valid=v.pack().empty()&&v.index().empty()&&v.pack_id().empty()&&v.pack_sha256().empty()&&v.index_sha256().empty()&&v.objects()==0&&v.export_plan_id().empty();
            else{const auto pack=QByteArray::fromStdString(v.pack()),idx=QByteArray::fromStdString(v.index());valid=!pack.isEmpty()&&pack.size()<=storagePackLimit&&!idx.isEmpty()&&idx.size()<=storageIndexLimit&&v.objects()>0&&fullStorageOid(qs(v.pack_id()),width)&&maintenanceDigest(pack)==qs(v.pack_sha256())&&maintenanceDigest(idx)==qs(v.index_sha256());}
        }
        if(valid){for(const auto &row:v.input_rows())add(tr("选定对象"),qs(row.oid()),row.state()==PACK_INPUT_COMMIT?tr("实际 commit"):row.state()==PACK_INPUT_MISSING?tr("未知对象"):tr("非提交 · %1").arg(qs(row.object_type())));if(!rejected){add(tr("私有包标识"),qs(v.pack_id()),tr("已核验"));add(tr("包候选"),tr("%1 B · SHA-256 %2").arg(quint64(v.pack().size())).arg(qs(v.pack_sha256())),tr("未公布"));add(tr("配套索引候选"),tr("%1 B · SHA-256 %2").arg(quint64(v.index().size())).arg(qs(v.index_sha256())),tr("未公布"));add(tr("核验对象"),QString::number(v.objects()),tr("已核验"));}}
    }else if(index&&r.has_storage_index()){
        const auto &v=r.storage_index();const auto &input=q.storage_index();const auto pack=QByteArray::fromStdString(input.pack()),idx=QByteArray::fromStdString(v.index());
        const bool bound=v.source_context_rechecked()&&v.tree_id()==input.tree_id()&&v.input_bytes()==quint64(pack.size())&&pack.size()<=storagePackLimit&&maintenanceDigest(pack)==qs(v.pack_sha256());
        rejected=v.state()!=INDEX_INPUT_VERIFIED;
        QString reason;bool flags=false;
        switch(v.state()){
        case INDEX_INPUT_TRUNCATED:reason=tr("输入过短");break;case INDEX_INPUT_MAGIC_INVALID:reason=tr("包标记不匹配");break;case INDEX_INPUT_VERSION_UNSUPPORTED:reason=tr("版本不受支持");break;case INDEX_INPUT_COUNT_UNSUPPORTED:reason=tr("对象数超安全预算");break;case INDEX_INPUT_CHECKSUM_MISMATCH:reason=tr("尾部校验值不匹配");flags=v.checksum_checked()&&!v.checksum_matches()&&!v.native_strict_attempted();break;case INDEX_INPUT_NATIVE_STRICT_REJECTED:reason=tr("私有原生严格检查拒绝");flags=v.checksum_checked()&&v.checksum_matches()&&v.native_strict_attempted();break;default:break;}
        if(v.state()==INDEX_INPUT_TRUNCATED||v.state()==INDEX_INPUT_MAGIC_INVALID||v.state()==INDEX_INPUT_VERSION_UNSUPPORTED||v.state()==INDEX_INPUT_COUNT_UNSUPPORTED)flags=!v.checksum_checked()&&!v.checksum_matches()&&!v.native_strict_attempted();
        valid=bound&&(rejected?flags&&!reason.isEmpty()&&!v.native_strict_verified()&&idx.isEmpty()&&v.index_sha256().empty()&&v.pack_id().empty()&&v.objects()==0&&v.export_plan_id().empty():v.checksum_checked()&&v.checksum_matches()&&v.native_strict_attempted()&&v.native_strict_verified()&&v.objects()>0&&v.objects()==v.declared_objects()&&!idx.isEmpty()&&idx.size()<=storageIndexLimit&&maintenanceDigest(idx)==qs(v.index_sha256())&&fullStorageOid(qs(v.pack_id()),width));
        if(valid){add(tr("已读取输入快照"),tr("%1 B · SHA-256 %2").arg(pack.size()).arg(qs(v.pack_sha256())),rejected?reason:tr("已核验"));if(!rejected){add(tr("实际包标识"),qs(v.pack_id()),tr("已核验"));add(tr("索引候选"),tr("%1 B · SHA-256 %2").arg(idx.size()).arg(qs(v.index_sha256())),tr("未公布"));add(tr("严格核验对象"),QString::number(v.objects()),tr("已核验"));}}
    }
    if(!valid){storagePackPageFacts_->setRowCount(0);storagePackPageStatus_->setText(tr("响应与固定输入不一致；未保留候选或输出授权。"));updateStoragePackPage();return;}
    if(!rejected){storagePackPageReceiptMode_=index?1:0;storagePackPageVerifiedFacts_=checkedFacts;}
    storagePackPageStatus_->setText(rejected?tr("输入检查失败，整批停止；未产生可交付文件。"):tr("独立私有候选已核验；只显示该次输入快照的回执。未公布文件、未导入源库，未保留输出授权。"));
    storagePackPageFacts_->resizeRowsToContents();updateStoragePackPage();
}
