// GD105-C: explicit separate application-private copy on a same-name existing
// output. Never accept caller output paths, overwrite or start external programs.
void MainWindow::buildExtractWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("提取临时文件"),QStringLiteral("private blob extraction · no overwrite"));extractPage_=f.page;f.page->setObjectName("extractWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *p:{f.conditions,f.results}){p->setContentsMargins(6,6,6,6);p->setSpacing(4);}
    f.page->setStyleSheet(QStringLiteral("QWidget#extractWorkbench QLabel#section {font-size:15px;} QWidget#extractWorkbench QLabel#info {padding:3px 4px;} QWidget#extractWorkbench QPushButton {padding:4px 8px;}"));
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({370,470});auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPixelSize(12);
    auto *selected=new QHBoxLayout;selected->addWidget(label(tr("固定文件对象"),"section"));extractOid_=new QLineEdit;extractOid_->setObjectName("extractOid");extractOid_->setAccessibleName(tr("完整对象 ID"));extractOid_->setMaxLength(128);extractOid_->setMinimumWidth(0);extractOid_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);extractOid_->setFont(font);selected->addWidget(extractOid_,1);f.outer->insertLayout(f.outer->indexOf(f.split),selected);
    f.conditions->addWidget(label(tr("目标由应用分配；不接受外部路径。只提取 blob，不会覆盖、自动打开或修改源仓库。"),"info"));
    auto *prior=label(tr("原有同名私有副本（保留）"),"section");f.conditions->addWidget(prior);extractPrior_=new QPlainTextEdit;extractPrior_->setObjectName("extractPrior");extractPrior_->setAccessibleName(tr("保留的原私有副本路径"));extractPrior_->setReadOnly(true);extractPrior_->setFont(font);extractPrior_->setMinimumSize(0,80);f.conditions->addWidget(extractPrior_,1);
    extractStatus_=label(tr("请输入完整对象 ID。"),"info");extractStatus_->setObjectName("extractStatus");extractStatus_->setWordWrap(true);f.conditions->addWidget(extractStatus_);
    f.results->addWidget(label(tr("实际独立临时副本"),"section"));extractSummary_=label(tr("尚未提取。"),"info");extractSummary_->setObjectName("extractSummary");extractSummary_->setWordWrap(true);f.results->addWidget(extractSummary_);
    extractEvidence_=new QPlainTextEdit;extractEvidence_->setObjectName("extractEvidence");extractEvidence_->setAccessibleName(tr("已核验副本大小及完整 SHA-256"));extractEvidence_->setReadOnly(true);extractEvidence_->setFont(font);extractEvidence_->setWordWrapMode(QTextOption::WrapAnywhere);extractEvidence_->setMinimumWidth(0);extractEvidence_->setFixedHeight(extractEvidence_->fontMetrics().lineSpacing()*4+18);f.results->addWidget(extractEvidence_);
    extractOutput_=new QPlainTextEdit;extractOutput_->setObjectName("extractOutput");extractOutput_->setAccessibleName(tr("已核验的新私有副本完整位置"));extractOutput_->setReadOnly(true);extractOutput_->setFont(font);extractOutput_->setMinimumSize(0,80);f.results->addWidget(extractOutput_,1);
    extractCopy_=button(tr("复制新位置"));extractCopy_->setObjectName("extractCopy");f.resultActions->addWidget(extractCopy_);f.resultActions->addStretch();
    auto *command=commandPreviewLabel(tr("仅应用私有新文件 · 关闭仓库后清理"),"extractCommand");command->setWordWrap(false);auto *scroll=commandPreviewPane(command,"extractCommandScroll");f.actions->addWidget(scroll,1);scroll->ensurePolished();command->ensurePolished();scroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);scroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+scroll->horizontalScrollBar()->sizeHint().height()+2);
    extractClose_=button(tr("取消 / 返回历史"));f.actions->addWidget(extractClose_);extractRun_=button(tr("提取私有副本"),true);extractRun_->setObjectName("extractRun");f.actions->addWidget(extractRun_);extractFresh_=button(tr("另存独立副本"));extractFresh_->setObjectName("extractFresh");f.actions->addWidget(extractFresh_);pages_->addWidget(f.page);
    if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,extractNav_,pages_,f.page);
    connect(extractOid_,&QLineEdit::textChanged,this,[this]{invalidateExtractWorkbench();updateExtractWorkbench();});connect(extractRun_,&QPushButton::clicked,this,[this]{submitExtractWorkbench(false);});connect(extractFresh_,&QPushButton::clicked,this,[this]{submitExtractWorkbench(true);});connect(extractClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(extractCopy_,&QPushButton::clicked,this,[this]{if(!extractCurrent()||extractCurrentPath_.isEmpty())return;const auto observed=PatchSelectedInput::read(extractCurrentPath_,extractCurrentPath_);if(!observed||observed->identity!=extractOutputIdentity_||observed->bytes!=extractOutputBytes_){extractStatus_->setText(tr("当前副本身份或字节已变化；未复制路径。"));updateExtractWorkbench();return;}QApplication::clipboard()->setText(extractCurrentPath_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool visible=pages_->currentWidget()==extractPage_;if(extractVisible_&&!visible)invalidateExtractWorkbench();extractVisible_=visible;updateExtractWorkbench();});updateExtractWorkbench();
}
void MainWindow::openExtractWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==extractPage_)return;
    leavePreview();invalidateExtractWorkbench();extractTree_=repo_.tree_id();extractRepo_=repo_.repo_id();extractHead_=repo_.head_oid();extractOid_->clear();pages_->setCurrentWidget(extractPage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(extractNav_,0,6);updateExtractWorkbench();
}
std::optional<QString> MainWindow::extractPrivatePath(const QString &path) const{
    // Only accept the known application-owned output shape from the typed
    // receipt, never a caller-selected file, and reject aliases/reparse paths
    // before reading prior bytes with the descriptor-based helper.
    QFileInfo f(path);if(!f.isAbsolute()||!f.isFile()||f.isSymLink()||f.fileName()!="blob.bin")return {};
    const auto canonical=f.canonicalFilePath();const QFileInfo files(f.absolutePath());if(canonical.isEmpty()||files.isSymLink()||files.fileName()!="files")return {};
    const QFileInfo cache(files.absolutePath());if(cache.isSymLink()||!QRegularExpression(QStringLiteral("^gitdock-private-index-v2-[A-Za-z0-9]{16}$")).match(cache.fileName()).hasMatch())return {};
    const auto temp=QFileInfo(QDir::tempPath()).canonicalFilePath();if(temp.isEmpty()||QFileInfo(cache.absolutePath()).canonicalFilePath()!=temp)return {};
    if(QFileInfo(canonical).absolutePath()!=files.canonicalFilePath())return {};
    return canonical;
}
std::optional<gitdock::v1::PrivateExportQuery> MainWindow::extractQuery() const{
    if(!extractPage_||!hasRepo_||!handshaken_||!core_.ready()||pages_->currentWidget()!=extractPage_||extractTree_!=repo_.tree_id()||extractRepo_!=repo_.repo_id()||extractHead_!=repo_.head_oid())return {};
    const auto oid=utf8(extractOid_->text());if(!queryPageOid(oid,repo_.object_format()))return {};
    gitdock::v1::PrivateExportQuery q;q.set_tree_id(extractTree_);q.set_mode("blob");q.set_blob_oid(oid);q.set_confirm_private(true);return q;
}
void MainWindow::invalidateExtractWorkbench(){
    if(!extractPage_)return;const bool own=extractPending_&&extractSubmitted_&&active_&&!pending_&&active_->kind==Kind::ExtractWorkbench&&active_->request.request_id()==extractRequest_&&active_->request.generation()==extractGeneration_&&generation_==extractGeneration_&&active_->request.has_private_export()&&active_->request.private_export().SerializeAsString()==extractSubmitted_->SerializeAsString();
    ++extractEpoch_;extractPending_=false;extractSubmitted_.reset();extractResult_.reset();extractRequest_=extractGeneration_=extractSubmittedEpoch_=0;extractCurrentPath_.clear();extractPriorPath_.clear();extractPriorIdentity_.clear();extractPriorBytes_.clear();extractOutputIdentity_.clear();extractOutputBytes_.clear();extractCollisionPreserved_=false;
    extractOutput_->clear();extractPrior_->clear();extractEvidence_->clear();extractEvidence_->setAccessibleDescription({});extractSummary_->setText(tr("尚未提取当前对象。"));extractStatus_->setText(tr("选择变化；请明确提取。旧私有副本不再作为当前结果。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::extractCurrent() const{
    auto q=extractQuery();return q&&!active_&&!pending_&&!extractPending_&&extractSubmitted_&&extractResult_&&extractGeneration_==generation_&&extractSubmittedEpoch_==extractEpoch_&&q->SerializeAsString()==extractSubmitted_->SerializeAsString();
}
void MainWindow::updateExtractWorkbench(){
    if(!extractPage_)return;const bool visible=pages_->currentWidget()==extractPage_;const bool scope=visible&&hasRepo_&&handshaken_&&core_.ready()&&!extractTree_.empty()&&extractTree_==repo_.tree_id()&&extractRepo_==repo_.repo_id()&&extractHead_==repo_.head_oid();const auto q=extractQuery();
    if((extractPending_||extractResult_)&&(!q||!extractSubmitted_||extractGeneration_!=generation_||extractSubmittedEpoch_!=extractEpoch_||q->SerializeAsString()!=extractSubmitted_->SerializeAsString()))invalidateExtractWorkbench();
    const bool current=extractCurrent(),hasCopy=current&&!extractCurrentPath_.isEmpty()&&extractResult_->status()=="private_exported";
    extractNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());extractOid_->setEnabled(scope);extractRun_->setEnabled(q&&!active_&&!pending_&&!hasCopy);extractFresh_->setEnabled(hasCopy&&!extractOutputIdentity_.isEmpty());extractCopy_->setEnabled(hasCopy&&!extractOutputIdentity_.isEmpty());extractClose_->setEnabled(visible);
    if(visible&&!scope)extractStatus_->setText(tr("仓库上下文变化；请重新打开。"));if(visible&&!active_&&!pending_)setStatus(extractStatus_->text());
}
void MainWindow::submitExtractWorkbench(bool fresh){
    updateExtractWorkbench();const auto q=extractQuery();if(!q||!(fresh?extractFresh_:extractRun_)->isEnabled())return;
    QString previous;QByteArray identity,bytes;
    if(fresh){const auto path=extractPrivatePath(extractCurrentPath_);const auto observed=path?PatchSelectedInput::read(*path,*path):std::nullopt;
        if(!observed){extractStatus_->setText(tr("原有同名文件无法在受限预算内核验；保留旧文件，不另存。"));updateExtractWorkbench();return;}
        previous=*path;identity=observed->identity;bytes=observed->bytes;}
    invalidateExtractWorkbench();extractPriorPath_=previous;extractPriorIdentity_=identity;extractPriorBytes_=bytes;
    if(fresh)extractPrior_->setPlainText(previous);
    extractSubmitted_=q;extractPending_=true;extractGeneration_=generation_+1;extractRequest_=id_+1;extractSubmittedEpoch_=extractEpoch_;extractStatus_->setText(fresh?tr("已有同名文件；正在请求另一个独立位置，不覆盖。"):tr("正在提取明确选择的私有副本。"));
    gitdock::v1::Request r;*r.mutable_private_export()=*q;queue({Kind::ExtractWorkbench,std::move(r)});
}
void MainWindow::completeExtractWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!extractPending_||!extractSubmitted_||job.request.request_id()!=extractRequest_||job.request.generation()!=extractGeneration_)return;
    const auto q=extractQuery();auto refuse=[this](const QString &s){invalidateExtractWorkbench();extractStatus_->setText(s);updateExtractWorkbench();};
    if(!current||!q||extractGeneration_!=generation_||extractSubmittedEpoch_!=extractEpoch_||!job.request.has_private_export()||job.request.private_export().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=extractSubmitted_->SerializeAsString()){refuse(tr("旧选择已失效；私有副本未作为当前结果展示。"));return;}
    if(!r.has_private_export()){refuse(tr("未取得核验回执；不会重试或覆盖。"));return;}const auto &v=r.private_export();
    if(!v.has_selection()||v.selection().SerializeAsString()!=q->SerializeAsString()||!v.private_only()){refuse(tr("提取回应不一致。"));return;}
    if(v.status()=="object_type_not_blob"&&!v.private_output_verified()&&v.output_path().empty()&&!v.rows_size()&&!v.conflicts_size()&&!v.blockers_size()&&v.snapshot_id().empty()&&v.index_identity().empty()&&(v.observed_object_type()=="tree"||v.observed_object_type()=="commit"||v.observed_object_type()=="tag")){
        extractPending_=false;extractResult_=v;extractSummary_->setText(tr("实际类型：%1。仅 blob 可以提取；请使用对象检查器。").arg(qs(v.observed_object_type())));extractStatus_->setText(tr("没有生成临时副本，不启动外部程序。"));updateExtractWorkbench();return;}
    if(v.status()!="private_exported"||v.observed_object_type()!="blob"||!exactPrivateExportOutput(v,repo_.object_format()=="sha256"?64u:40u)||v.rows_size()!=1){refuse(tr("私有提取未取得完整回读证据。"));return;}
    const auto output=extractPrivatePath(qs(v.output_path()));if(!output){refuse(tr("实际私有位置无法核验；不展示路径。"));return;}
    if(!extractPriorPath_.isEmpty()){
        if(*output==extractPriorPath_){refuse(tr("另存位置与原有位置相同；拒绝声明成功。"));return;}
        const auto observed=PatchSelectedInput::read(extractPriorPath_,extractPriorPath_);
        if(!observed||observed->identity!=extractPriorIdentity_||observed->bytes!=extractPriorBytes_){refuse(tr("原有同名文件身份或内容已变化；不声明保留核验成功。"));return;}
        extractCollisionPreserved_=true;
    }
    const auto &row=v.rows(0);const auto hash=qs(row.sha256());
    // Reobserve bounded nonempty copies before offering another operation;
    // larger/empty outputs retain only the verified core receipt.
    if(row.size()>0&&row.size()<=384*1024){
        const auto observed=PatchSelectedInput::read(*output,*output);
        if(!observed||quint64(observed->bytes.size())!=row.size()||QCryptographicHash::hash(observed->bytes,QCryptographicHash::Sha256).toHex().toStdString()!=row.sha256()){refuse(tr("新副本的独立身份或字节复核失败。"));return;}
        extractOutputIdentity_=observed->identity;extractOutputBytes_=observed->bytes;
    }
    extractPending_=false;extractResult_=v;extractCurrentPath_=*output;extractOutput_->setPlainText(*output);
    extractEvidence_->setPlainText(tr("blob · %1 字节 · SHA-256：\n%2").arg(qulonglong(row.size())).arg(hash));extractEvidence_->setAccessibleDescription(hash);
    extractSummary_->setText(extractCollisionPreserved_?tr("原有同名文件身份及字节不变；新位置独立回读核验。"):tr("私有副本已回读核验。当前同名文件已存在，只允许另存独立位置或取消。"));extractStatus_->setText(tr("未修改源仓库或启动外部程序。关闭仓库后清理临时副本。"));updateExtractWorkbench();
}
