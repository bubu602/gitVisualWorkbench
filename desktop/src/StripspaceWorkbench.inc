// GD094: independent native normalization preview. Never replace the manual
// commit draft or publish files. Legacy PatchMail dialog remains separate.
void MainWindow::buildStripspaceWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("规范提交说明"),QStringLiteral("stripspace · read only"));stripspacePage_=f.page;f.page->setObjectName("stripspaceWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *p:{f.conditions,f.results}){p->setContentsMargins(6,6,6,6);p->setSpacing(4);}
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({400,400});
    f.conditions->addWidget(label(tr("原始说明（私有草稿）"),"section"));
    auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPixelSize(13);
    stripspaceInput_=new QPlainTextEdit;stripspaceInput_->setObjectName("stripspaceInput");stripspaceInput_->setAccessibleName(tr("原始说明"));stripspaceInput_->setFont(font);stripspaceInput_->setMinimumSize(0,0);f.conditions->addWidget(stripspaceInput_,1);
    stripspaceComments_=new QCheckBox(tr("移除注释（Git 默认 #）"));stripspaceComments_->setObjectName("stripspaceComments");stripspaceComments_->setChecked(false);f.conditions->addWidget(stripspaceComments_);
    stripspaceStatus_=label(tr("请选择规则并规范说明。"),"info");stripspaceStatus_->setObjectName("stripspaceStatus");stripspaceStatus_->setWordWrap(true);f.conditions->addWidget(stripspaceStatus_);
    f.results->addWidget(label(tr("实际规范结果"),"section"));stripspaceSummary_=label(tr("尚未取得当前规则的结果。"),"info");stripspaceSummary_->setObjectName("stripspaceSummary");stripspaceSummary_->setWordWrap(true);f.results->addWidget(stripspaceSummary_);
    stripspacePreview_=new QPlainTextEdit;stripspacePreview_->setObjectName("stripspacePreview");stripspacePreview_->setAccessibleName(tr("规范结果预览"));stripspacePreview_->setReadOnly(true);stripspacePreview_->setFont(font);stripspacePreview_->setMinimumSize(0,0);f.results->addWidget(stripspacePreview_,1);
    stripspaceCopy_=button(tr("复制规范结果"));stripspaceCopy_->setObjectName("stripspaceCopy");f.resultActions->addWidget(stripspaceCopy_);f.resultActions->addStretch();
    auto *command=commandPreviewLabel(tr("私有说明 · Git stripspace · 不覆盖手工草稿"),"stripspaceCommand");command->setWordWrap(false);auto *scroll=commandPreviewPane(command,"stripspaceCommandScroll");f.actions->addWidget(scroll,1);scroll->ensurePolished();command->ensurePolished();scroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);scroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+scroll->horizontalScrollBar()->sizeHint().height()+2);
    stripspaceClose_=button(tr("返回历史"));f.actions->addWidget(stripspaceClose_);stripspaceRun_=button(tr("规范说明"),true);stripspaceRun_->setObjectName("stripspaceRun");f.actions->addWidget(stripspaceRun_);pages_->addWidget(f.page);
    if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,stripspaceNav_,pages_,f.page);
    auto changed=[this]{invalidateStripspaceWorkbench();updateStripspaceWorkbench();};connect(stripspaceInput_,&QPlainTextEdit::textChanged,this,changed);connect(stripspaceComments_,&QCheckBox::toggled,this,changed);
    connect(stripspaceRun_,&QPushButton::clicked,this,&MainWindow::submitStripspaceWorkbench);connect(stripspaceClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(stripspaceCopy_,&QPushButton::clicked,this,[this]{if(stripspaceCurrent()&&!stripspaceResult_->preview_text().empty())QApplication::clipboard()->setText(qs(stripspaceResult_->preview_text()));});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool visible=pages_->currentWidget()==stripspacePage_;if(stripspaceVisible_&&!visible)invalidateStripspaceWorkbench();stripspaceVisible_=visible;updateStripspaceWorkbench();});updateStripspaceWorkbench();
}
void MainWindow::openStripspaceWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==stripspacePage_)return;
    leavePreview();invalidateStripspaceWorkbench();stripspaceTree_=repo_.tree_id();stripspaceRepo_=repo_.repo_id();stripspaceHead_=repo_.head_oid();
    stripspaceInput_->setPlainText(commitMessageDraft_);stripspaceComments_->setChecked(false);pages_->setCurrentWidget(stripspacePage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(stripspaceNav_,0,6);updateStripspaceWorkbench();
}
std::optional<gitdock::v1::PatchInputQuery> MainWindow::stripspaceQuery() const{
    if(!stripspacePage_||!hasRepo_||!handshaken_||!core_.ready()||pages_->currentWidget()!=stripspacePage_||stripspaceTree_!=repo_.tree_id()||stripspaceRepo_!=repo_.repo_id()||stripspaceHead_!=repo_.head_oid())return {};
    const auto bytes=stripspaceInput_->toPlainText().toUtf8();if(bytes.size()>384*1024||bytes.contains('\0'))return {};
    gitdock::v1::PatchInputQuery q;q.set_tree_id(stripspaceTree_);q.set_mode(gitdock::v1::PATCH_STRIPSPACE);q.set_input(bytes.constData(),bytes.size());q.set_strip_comments(stripspaceComments_->isChecked());return q;
}
void MainWindow::invalidateStripspaceWorkbench(){
    if(!stripspacePage_)return;
    const bool own=stripspacePending_&&stripspaceSubmitted_&&active_&&!pending_&&active_->kind==Kind::StripspaceWorkbench&&active_->request.request_id()==stripspaceRequest_&&active_->request.generation()==stripspaceGeneration_&&generation_==stripspaceGeneration_&&active_->request.has_patch_input()&&active_->request.patch_input().SerializeAsString()==stripspaceSubmitted_->SerializeAsString();
    ++stripspaceEpoch_;stripspacePending_=false;stripspaceSubmitted_.reset();stripspaceResult_.reset();stripspaceRequest_=stripspaceGeneration_=stripspaceSubmittedEpoch_=0;
    stripspacePreview_->clear();stripspaceSummary_->setText(tr("尚未取得当前规则的结果。"));stripspaceStatus_->setText(tr("输入或规则已变化；请明确重新规范。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::stripspaceCurrent() const{
    auto q=stripspaceQuery();return q&&!active_&&!pending_&&!stripspacePending_&&stripspaceSubmitted_&&stripspaceResult_&&stripspaceGeneration_==generation_&&stripspaceSubmittedEpoch_==stripspaceEpoch_&&q->SerializeAsString()==stripspaceSubmitted_->SerializeAsString();
}
void MainWindow::updateStripspaceWorkbench(){
    if(!stripspacePage_)return;const bool visible=pages_->currentWidget()==stripspacePage_;const bool scope=visible&&hasRepo_&&handshaken_&&core_.ready()&&!stripspaceTree_.empty()&&stripspaceTree_==repo_.tree_id()&&stripspaceRepo_==repo_.repo_id()&&stripspaceHead_==repo_.head_oid();const auto q=stripspaceQuery();
    if((stripspacePending_||stripspaceResult_)&&(!q||!stripspaceSubmitted_||stripspaceGeneration_!=generation_||stripspaceSubmittedEpoch_!=stripspaceEpoch_||q->SerializeAsString()!=stripspaceSubmitted_->SerializeAsString()))invalidateStripspaceWorkbench();
    stripspaceNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());stripspaceInput_->setEnabled(scope);stripspaceComments_->setEnabled(scope);stripspaceRun_->setEnabled(q&&!active_&&!pending_);stripspaceClose_->setEnabled(visible);
    stripspaceCopy_->setEnabled(stripspaceCurrent()&&stripspaceResult_->status()=="ready"&&!stripspaceResult_->preview_text().empty());
    if(visible&&!scope)stripspaceStatus_->setText(tr("仓库上下文已变化；请重新打开。"));else if(visible&&!q)stripspaceStatus_->setText(tr("说明超过安全预算或含无效字节。"));if(visible&&!active_&&!pending_)setStatus(stripspaceStatus_->text());
}
void MainWindow::submitStripspaceWorkbench(){
    updateStripspaceWorkbench();const auto q=stripspaceQuery();if(!q||!stripspaceRun_->isEnabled())return;invalidateStripspaceWorkbench();stripspaceSubmitted_=q;stripspacePending_=true;stripspaceGeneration_=generation_+1;stripspaceRequest_=id_+1;stripspaceSubmittedEpoch_=stripspaceEpoch_;stripspaceStatus_->setText(tr("正在使用 Git 规范当前说明。"));gitdock::v1::Request r;*r.mutable_patch_input()=*q;queue({Kind::StripspaceWorkbench,std::move(r)});
}
void MainWindow::completeStripspaceWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!stripspacePending_||!stripspaceSubmitted_||job.request.request_id()!=stripspaceRequest_||job.request.generation()!=stripspaceGeneration_)return;
    const auto q=stripspaceQuery();auto refuse=[this](const QString &s){invalidateStripspaceWorkbench();stripspaceStatus_->setText(s);updateStripspaceWorkbench();};
    if(!current||!q||stripspaceGeneration_!=generation_||stripspaceSubmittedEpoch_!=stripspaceEpoch_||!job.request.has_patch_input()||job.request.patch_input().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=stripspaceSubmitted_->SerializeAsString()){refuse(tr("旧规范已失效；保留原始说明。"));return;}
    if(!r.has_patch_input()){refuse(tr("未取得规范结果；保留原始说明。"));return;}
    const auto &v=r.patch_input();const auto bytes=QByteArray::fromStdString(v.preview_text());const auto hash=QCryptographicHash::hash(QByteArray::fromStdString(q->input()),QCryptographicHash::Sha256).toHex().toStdString();const auto text=QString::fromUtf8(bytes);
    if(v.tree_id()!=q->tree_id()||v.mode()!=q->mode()||!v.oid().empty()||v.input_digest()!=hash||v.applicable()||v.files_size()||v.rows_size()||v.has_split_publication()||v.has_mail_parse()||v.has_apply_check()||!v.ephemeral_tree_oid().empty()||bytes.size()>384*1024||text.toUtf8()!=bytes||bytes.contains('\0')||((v.status()=="empty_normalized")!=bytes.isEmpty())||(v.status()!="ready"&&v.status()!="empty_normalized")){refuse(tr("规范结果不一致；保留原始说明。"));return;}
    stripspacePreview_->setPlainText(text);if(stripspacePreview_->toPlainText().toUtf8()!=bytes){refuse(tr("规范结果无法完整显示；保留原始说明。"));return;}
    stripspacePending_=false;stripspaceResult_=v;
    stripspaceSummary_->setText(bytes.isEmpty()?tr("规范结果为空；禁止复制或覆盖原草稿。"):tr("已取得 %1 字节的实际规范结果；可精确复制。").arg(bytes.size()));
    stripspaceStatus_->setText(tr("未修改原始说明、手工提交草稿或源仓库。"));updateStripspaceWorkbench();
}
