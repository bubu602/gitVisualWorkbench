// GD093 native selected-file trailer parsing. File identity and bytes stay
// local to this page, and only selected bytes travel to the private core.
void MainWindow::buildTrailerWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("提交附加信息"),QStringLiteral("interpret-trailers --parse · read only"));trailerPage_=f.page;f.page->setObjectName("trailerWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *p:{f.conditions,f.results}){p->setContentsMargins(6,6,6,6);p->setSpacing(4);}
    // Keep the selected identity and digest across the whole document width.
    // The original two narrow padded fields consumed/clipped the input pane
    // at 1100x650. Both panes now retain usable height without repositioning
    // any scroll bars or altering the independently retained raw bytes.
    f.page->setStyleSheet(QStringLiteral("QWidget#trailerWorkbench QLabel#section {font-size:15px;} QWidget#trailerWorkbench QLabel#info, QWidget#trailerWorkbench QLabel#trailerDigest, QWidget#trailerWorkbench QLabel#trailerStatus, QWidget#trailerWorkbench QLabel#trailerSummary {padding:3px 4px;} QWidget#trailerWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;} QWidget#trailerWorkbench QPushButton {padding:4px 8px;} QWidget#trailerWorkbench QLineEdit {padding:3px 6px;} QWidget#trailerWorkbench QHeaderView::section {padding:3px 4px;} QWidget#trailerWorkbench QTableView::item {padding:2px;}"));
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({400,450});auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPixelSize(12);
    auto *fileRow=new QHBoxLayout;fileRow->setSpacing(4);fileRow->addWidget(label(tr("选中的输入文件（只读）"),"section"));trailerFile_=new QLineEdit;trailerFile_->setObjectName("trailerFile");trailerFile_->setAccessibleName(tr("选中文件名称"));trailerFile_->setReadOnly(true);trailerFile_->setMinimumWidth(0);fileRow->addWidget(trailerFile_,1);
    trailerChoose_=button(tr("选择文件"));trailerChoose_->setObjectName("trailerChoose");fileRow->addWidget(trailerChoose_);f.outer->insertLayout(f.outer->indexOf(f.split),fileRow);
    f.conditions->addWidget(label(tr("规则：查看附加项（Git 原生解析，展开续行），不会保存到源文件。"),"info"));
    trailerDigest_=label(tr("尚未选择文件。"),"info");trailerDigest_->setObjectName("trailerDigest");trailerDigest_->setWordWrap(true);trailerDigest_->setFont(font);trailerDigest_->setMinimumHeight(trailerDigest_->fontMetrics().lineSpacing()*2+14);f.outer->insertWidget(f.outer->indexOf(f.split),trailerDigest_);
    trailerInput_=new QPlainTextEdit;trailerInput_->setObjectName("trailerInput");trailerInput_->setAccessibleName(tr("选中文件文本预览（原始字节独立保留）"));trailerInput_->setReadOnly(true);trailerInput_->setFont(font);trailerInput_->setWordWrapMode(QTextOption::WrapAnywhere);trailerInput_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Expanding);trailerInput_->setMinimumSize(0,trailerInput_->fontMetrics().lineSpacing()*7+18);f.conditions->addWidget(trailerInput_,1);
    trailerStatus_=label(tr("请选择文件并解析。"),"info");trailerStatus_->setObjectName("trailerStatus");trailerStatus_->setWordWrap(true);f.conditions->addWidget(trailerStatus_);
    f.results->addWidget(label(tr("实际附加项（保留重复字段和顺序）"),"section"));trailerSummary_=label(tr("尚未取得当前选择的结果。"),"info");trailerSummary_->setObjectName("trailerSummary");trailerSummary_->setWordWrap(true);f.results->addWidget(trailerSummary_);
    trailerRows_=new QTableWidget(0,3);trailerRows_->setObjectName("trailerRows");trailerRows_->setHorizontalHeaderLabels({tr("字段"),tr("值"),tr("解析顺序")});trailerRows_->setFont(font);trailerRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);trailerRows_->setSelectionMode(QAbstractItemView::NoSelection);trailerRows_->verticalHeader()->hide();trailerRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);trailerRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);trailerRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::ResizeToContents);trailerRows_->horizontalHeader()->setStretchLastSection(true);trailerRows_->setWordWrap(false);trailerRows_->setTextElideMode(Qt::ElideNone);f.results->addWidget(trailerRows_,1);
    trailerCopy_=button(tr("复制解析结果"));trailerCopy_->setObjectName("trailerCopy");f.resultActions->addWidget(trailerCopy_);f.resultActions->addStretch();
    auto *command=commandPreviewLabel(tr("原生 interpret-trailers --parse · 不修改源文件"),"trailerCommand");command->setWordWrap(false);auto *scroll=commandPreviewPane(command,"trailerCommandScroll");f.actions->addWidget(scroll,1);scroll->ensurePolished();command->ensurePolished();scroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);scroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+scroll->horizontalScrollBar()->sizeHint().height()+2);
    trailerClose_=button(tr("返回历史"));f.actions->addWidget(trailerClose_);trailerRun_=button(tr("解析附加项"),true);trailerRun_->setObjectName("trailerRun");f.actions->addWidget(trailerRun_);pages_->addWidget(f.page);
    if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,trailerNav_,pages_,f.page);
    connect(trailerChoose_,&QPushButton::clicked,this,&MainWindow::selectTrailerWorkbench);connect(trailerRun_,&QPushButton::clicked,this,&MainWindow::submitTrailerWorkbench);connect(trailerClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(trailerCopy_,&QPushButton::clicked,this,[this]{if(!trailerCurrent()||trailerResult_->status()!="ready")return;if(!trailerSelectionMatches()){invalidateTrailerWorkbench();trailerStatus_->setText(tr("所选文件已变化；请重新选择。"));updateTrailerWorkbench();return;}QApplication::clipboard()->setText(qs(trailerResult_->preview_text()));});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool visible=pages_->currentWidget()==trailerPage_;if(trailerVisible_&&!visible)invalidateTrailerWorkbench();trailerVisible_=visible;updateTrailerWorkbench();});updateTrailerWorkbench();
}
void MainWindow::openTrailerWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==trailerPage_)return;
    leavePreview();invalidateTrailerWorkbench();trailerTree_=repo_.tree_id();trailerRepo_=repo_.repo_id();trailerHead_=repo_.head_oid();trailerSelectedPath_.clear();trailerCanonical_.clear();trailerIdentity_.clear();trailerBytes_.clear();trailerFile_->clear();trailerFile_->setToolTip({});trailerFile_->setAccessibleDescription({});trailerInput_->clear();trailerDigest_->setText(tr("尚未选择文件。"));trailerDigest_->setAccessibleDescription({});
    pages_->setCurrentWidget(trailerPage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(trailerNav_,0,6);updateTrailerWorkbench();
}
bool MainWindow::trailerSelectionMatches() const{
    if(trailerSelectedPath_.isEmpty()||trailerCanonical_.isEmpty()||trailerIdentity_.isEmpty())return false;
    const auto observed=PatchSelectedInput::read(trailerSelectedPath_,trailerCanonical_);return observed&&observed->identity==trailerIdentity_&&observed->bytes==trailerBytes_;
}
void MainWindow::selectTrailerWorkbench(){
    if(!trailerChoose_->isEnabled()||trailerSelecting_)return;
    // Retire the prior result before opening the real nested file chooser.
    invalidateTrailerWorkbench();trailerSelecting_=true;const auto gen=generation_;const auto epoch=trailerEpoch_;const auto tree=trailerTree_;updateTrailerWorkbench();
    const auto path=QFileDialog::getOpenFileName(this,tr("选择提交说明文件（只读）"));trailerSelecting_=false;
    if(path.isEmpty()||!hasRepo_||pages_->currentWidget()!=trailerPage_||gen!=generation_||epoch!=trailerEpoch_||tree!=repo_.tree_id()){updateTrailerWorkbench();return;}
    const auto observed=PatchSelectedInput::read(path);
    trailerSelectedPath_.clear();trailerCanonical_.clear();trailerIdentity_.clear();trailerBytes_.clear();trailerFile_->clear();trailerFile_->setToolTip({});trailerFile_->setAccessibleDescription({});trailerInput_->clear();trailerDigest_->setText(tr("尚未取得受验证的输入。"));trailerDigest_->setAccessibleDescription({});
    if(!observed){trailerStatus_->setText(tr("无法核验普通本地文件身份和完整字节；请重新选择。"));updateTrailerWorkbench();return;}
    trailerSelectedPath_=path;trailerCanonical_=observed->canonical;trailerIdentity_=observed->identity;trailerBytes_=observed->bytes;trailerFile_->setText(QFileInfo(trailerCanonical_).fileName());trailerFile_->setToolTip(QStringLiteral("<qt>")+trailerCanonical_.toHtmlEscaped()+QStringLiteral("</qt>"));trailerFile_->setAccessibleDescription(trailerCanonical_);
    const auto text=QString::fromUtf8(trailerBytes_);trailerInput_->setPlainText(text.toUtf8()==trailerBytes_&&!trailerBytes_.contains('\0')?text:tr("原始字节不适合文本预览；保留完整所选字节。"));
    const auto digest=QString::fromLatin1(QCryptographicHash::hash(trailerBytes_,QCryptographicHash::Sha256).toHex());
    trailerDigest_->setText(tr("输入 %1 字节 · SHA-256：\n%2").arg(trailerBytes_.size()).arg(digest));trailerDigest_->setAccessibleDescription(digest);
    trailerStatus_->setText(tr("已选择文件；请明确解析。"));updateTrailerWorkbench();
}
std::optional<gitdock::v1::PatchInputQuery> MainWindow::trailerQuery() const{
    if(!trailerPage_||trailerSelecting_||!hasRepo_||!handshaken_||!core_.ready()||pages_->currentWidget()!=trailerPage_||trailerTree_!=repo_.tree_id()||trailerRepo_!=repo_.repo_id()||trailerHead_!=repo_.head_oid()||trailerIdentity_.isEmpty()||trailerBytes_.isEmpty()||trailerBytes_.size()>384*1024)return {};
    gitdock::v1::PatchInputQuery q;q.set_tree_id(trailerTree_);q.set_mode(gitdock::v1::PATCH_TRAILERS);q.set_input(trailerBytes_.constData(),trailerBytes_.size());return q;
}
void MainWindow::invalidateTrailerWorkbench(){
    if(!trailerPage_)return;const bool own=trailerPending_&&trailerSubmitted_&&active_&&!pending_&&active_->kind==Kind::TrailerWorkbench&&active_->request.request_id()==trailerRequest_&&active_->request.generation()==trailerGeneration_&&generation_==trailerGeneration_&&active_->request.has_patch_input()&&active_->request.patch_input().SerializeAsString()==trailerSubmitted_->SerializeAsString();
    ++trailerEpoch_;trailerPending_=false;trailerSubmitted_.reset();trailerResult_.reset();trailerRequest_=trailerGeneration_=trailerSubmittedEpoch_=0;trailerRows_->setRowCount(0);trailerSummary_->setText(tr("尚未取得当前选择的结果。"));trailerStatus_->setText(tr("选择变化；请明确重新解析。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::trailerCurrent() const{
    auto q=trailerQuery();return q&&!active_&&!pending_&&!trailerPending_&&trailerSubmitted_&&trailerResult_&&trailerGeneration_==generation_&&trailerSubmittedEpoch_==trailerEpoch_&&q->SerializeAsString()==trailerSubmitted_->SerializeAsString();
}
void MainWindow::updateTrailerWorkbench(){
    if(!trailerPage_)return;const bool visible=pages_->currentWidget()==trailerPage_;const bool scope=visible&&hasRepo_&&handshaken_&&core_.ready()&&!trailerTree_.empty()&&trailerTree_==repo_.tree_id()&&trailerRepo_==repo_.repo_id()&&trailerHead_==repo_.head_oid();const auto q=trailerQuery();
    if((trailerPending_||trailerResult_)&&(!q||!trailerSubmitted_||trailerGeneration_!=generation_||trailerSubmittedEpoch_!=trailerEpoch_||q->SerializeAsString()!=trailerSubmitted_->SerializeAsString()))invalidateTrailerWorkbench();
    trailerNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());trailerChoose_->setEnabled(scope&&!trailerSelecting_&&!pending_&&(!active_||active_->kind==Kind::TrailerWorkbench));trailerRun_->setEnabled(q&&!active_&&!pending_);trailerClose_->setEnabled(visible&&!trailerSelecting_);trailerCopy_->setEnabled(trailerCurrent()&&trailerResult_->status()=="ready"&&!trailerResult_->preview_text().empty());
    if(visible&&!scope)trailerStatus_->setText(tr("仓库上下文已变化；请重新打开。"));if(visible&&!active_&&!pending_)setStatus(trailerStatus_->text());
}
void MainWindow::submitTrailerWorkbench(){
    updateTrailerWorkbench();const auto q=trailerQuery();if(!q||!trailerRun_->isEnabled())return;
    if(!trailerSelectionMatches()){invalidateTrailerWorkbench();trailerStatus_->setText(tr("所选文件已变化；请重新选择。"));updateTrailerWorkbench();return;}
    invalidateTrailerWorkbench();trailerSubmitted_=q;trailerPending_=true;trailerGeneration_=generation_+1;trailerRequest_=id_+1;trailerSubmittedEpoch_=trailerEpoch_;trailerStatus_->setText(tr("正在私有视图解析所选文件。"));gitdock::v1::Request r;*r.mutable_patch_input()=*q;queue({Kind::TrailerWorkbench,std::move(r)});
}
void MainWindow::completeTrailerWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!trailerPending_||!trailerSubmitted_||job.request.request_id()!=trailerRequest_||job.request.generation()!=trailerGeneration_)return;
    const auto q=trailerQuery();auto refuse=[this](const QString &s){invalidateTrailerWorkbench();trailerStatus_->setText(s);updateTrailerWorkbench();};
    if(!current||!q||trailerGeneration_!=generation_||trailerSubmittedEpoch_!=trailerEpoch_||!job.request.has_patch_input()||job.request.patch_input().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=trailerSubmitted_->SerializeAsString()||!trailerSelectionMatches()){refuse(tr("旧查询或文件身份已失效；请重新选择并解析。"));return;}
    if(!r.has_patch_input()){refuse(tr("未取得解析结果。"));return;}
    const auto &v=r.patch_input();const auto bytes=QByteArray::fromStdString(v.preview_text());const auto hash=QCryptographicHash::hash(trailerBytes_,QCryptographicHash::Sha256).toHex().toStdString();const auto text=QString::fromUtf8(bytes);
    if(v.tree_id()!=q->tree_id()||v.mode()!=q->mode()||!v.oid().empty()||v.input_digest()!=hash||v.applicable()||v.files_size()||v.rows_size()||v.has_split_publication()||v.has_mail_parse()||v.has_apply_check()||!v.ephemeral_tree_oid().empty()||bytes.size()>384*1024||text.toUtf8()!=bytes||bytes.contains('\0')||((v.status()=="no_trailers")!=bytes.isEmpty())||(v.status()!="ready"&&v.status()!="no_trailers")){refuse(tr("解析结果不一致。"));return;}
    QList<QPair<QString,QString>> rows;
    if(!bytes.isEmpty()){
        if(!bytes.endsWith('\n')){refuse(tr("附加项格式不一致。"));return;}
        for(const auto &line:text.left(text.size()-1).split('\n')){const int colon=line.indexOf(':');if(colon<=0||rows.size()>=1000){refuse(tr("附加项格式或数量不受支持。"));return;}QString value=line.mid(colon+1);if(value.startsWith(' '))value.remove(0,1);rows.append({line.left(colon),value});}
    }
    trailerPending_=false;trailerResult_=v;trailerRows_->setRowCount(rows.size());for(int i=0;i<rows.size();++i){const QStringList cells{rows[i].first,rows[i].second,QString::number(i+1)};for(int j=0;j<3;++j){auto *cell=new QTableWidgetItem(cells[j]);cell->setData(Qt::AccessibleTextRole,cells[j]);cell->setData(Qt::UserRole,cells[j]);cell->setToolTip(QStringLiteral("<qt>")+cells[j].toHtmlEscaped()+QStringLiteral("</qt>"));trailerRows_->setItem(i,j,cell);}}
    trailerSummary_->setText(rows.isEmpty()?tr("未解析到有效的尾部附加字段。"):tr("已解析 %1 项；顺序为原生输出顺序，复制精确结果。").arg(rows.size()));trailerStatus_->setText(tr("未修改所选文件、提交草稿或仓库。"));updateTrailerWorkbench();
}
