// GD091-C: native selected-mail parse and real destination collision preflight.
// No path-based writer is introduced. Alternate means observed vacant, not
// reserved/published; the pre-existing legacy route remains separate.
void MainWindow::buildMailParseWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("解析单封邮件"),QStringLiteral("mailinfo · private candidates"));mailParsePage_=f.page;f.page->setObjectName("mailParseWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *p:{f.conditions,f.results}){p->setContentsMargins(6,6,6,6);p->setSpacing(4);}
    f.page->setStyleSheet(QStringLiteral("QWidget#mailParseWorkbench QLabel#section {font-size:15px;} QWidget#mailParseWorkbench QLabel#info {padding:3px 4px;} QWidget#mailParseWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;} QWidget#mailParseWorkbench QPushButton {padding:4px 8px;} QWidget#mailParseWorkbench QHeaderView::section {padding:3px 4px;} QWidget#mailParseWorkbench QTableView::item {padding:2px;}"));
    auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPixelSize(12);f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({350,450});
    auto *fileRow=new QHBoxLayout;fileRow->addWidget(label(tr("原始邮件（只读）"),"section"));mailParseFile_=new QLineEdit;mailParseFile_->setObjectName("mailParseSource");mailParseFile_->setReadOnly(true);mailParseFile_->setFont(font);mailParseFile_->setMinimumWidth(0);mailParseFile_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);fileRow->addWidget(mailParseFile_,1);mailParseChoose_=button(tr("选择邮件"));fileRow->addWidget(mailParseChoose_);f.outer->insertLayout(f.outer->indexOf(f.split),fileRow);
    auto proof=[font](const char *name,int lines){auto *e=new QPlainTextEdit;e->setObjectName(name);e->setReadOnly(true);e->setFont(font);e->setWordWrapMode(QTextOption::WrapAnywhere);e->setMinimumWidth(0);e->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Expanding);e->setMinimumHeight(e->fontMetrics().lineSpacing()*lines+18);return e;};
    mailParseDigest_=proof("mailParseDigest",2);mailParseDigest_->setAccessibleName(tr("原始邮件完整 SHA-256"));mailParseDigest_->setFixedHeight(mailParseDigest_->minimumHeight());f.outer->insertWidget(f.outer->indexOf(f.split),mailParseDigest_);
    f.conditions->addWidget(label(tr("目标目录 · 只读预检"),"section"));mailParseTarget_=proof("mailParseTarget",3);mailParseTarget_->setAccessibleName(tr("观察到的实际目标目录"));f.conditions->addWidget(mailParseTarget_,1);
    mailParseDestination_=button(tr("选择另存目录"));mailParseDestination_->setObjectName("mailParseDestination");
    mailParseStatus_=label(tr("请选择原始邮件。"),"info");mailParseStatus_->setObjectName("mailParseStatus");mailParseStatus_->setWordWrap(true);
    // The actual long collision status previously trailed the expanding
    // path editor in the narrow scroll pane. Keep the same status and
    // directory action together in the full-document result footer.
    f.resultActions->addWidget(mailParseStatus_,1);f.resultActions->addWidget(mailParseDestination_);
    f.results->addWidget(label(tr("实际原生提取候选"),"section"));mailParseAuthor_=label({},"info");mailParseAuthor_->setObjectName("mailParseAuthor");f.results->addWidget(mailParseAuthor_);
    mailParseSummary_=label(tr("尚未取得当前候选。"),"info");mailParseSummary_->setObjectName("mailParseSummary");mailParseSummary_->setWordWrap(true);f.results->addWidget(mailParseSummary_);
    mailParseRows_=new QTableWidget(0,3);mailParseRows_->setObjectName("mailParseRows");mailParseRows_->setHorizontalHeaderLabels({tr("文件"),tr("字节"),tr("目标状态")});mailParseRows_->setFont(font);mailParseRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);mailParseRows_->setSelectionMode(QAbstractItemView::NoSelection);mailParseRows_->verticalHeader()->hide();for(int i=0;i<3;++i)mailParseRows_->horizontalHeader()->setSectionResizeMode(i,QHeaderView::ResizeToContents);mailParseRows_->horizontalHeader()->setStretchLastSection(true);mailParseRows_->setWordWrap(false);mailParseRows_->setTextElideMode(Qt::ElideNone);f.results->addWidget(mailParseRows_,1);
    auto *command=commandPreviewLabel(tr("只读预检 · 不写入目录 · 不应用、不发送"),"mailParseCommand");command->setWordWrap(false);auto *scroll=commandPreviewPane(command,"mailParseCommandScroll");f.actions->addWidget(scroll,1);scroll->ensurePolished();command->ensurePolished();scroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);scroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+scroll->horizontalScrollBar()->sizeHint().height()+2);
    mailParseClose_=button(tr("取消 / 返回历史"));mailParseClose_->setObjectName("mailParseClose");f.actions->addWidget(mailParseClose_);mailParseRun_=button(tr("解析邮件"),true);mailParseRun_->setObjectName("mailParseRun");f.actions->addWidget(mailParseRun_);pages_->addWidget(f.page);
    if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,mailParseNav_,pages_,f.page);
    connect(mailParseChoose_,&QPushButton::clicked,this,&MainWindow::selectMailParseWorkbench);connect(mailParseRun_,&QPushButton::clicked,this,&MainWindow::submitMailParseWorkbench);connect(mailParseDestination_,&QPushButton::clicked,this,&MainWindow::chooseMailParseDestination);connect(mailParseClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool visible=pages_->currentWidget()==mailParsePage_;if(mailParseVisible_&&!visible){invalidateMailParseWorkbench();mailParseSelected_.clear();mailParseCanonical_.clear();mailParseIdentity_.clear();mailParseBytes_.clear();mailParseFile_->clear();mailParseFile_->setAccessibleDescription({});mailParseDigest_->clear();}mailParseVisible_=visible;updateMailParseWorkbench();});updateMailParseWorkbench();
}
void MainWindow::openMailParseWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==mailParsePage_)return;
    leavePreview();invalidateMailParseWorkbench();mailParseTree_=repo_.tree_id();mailParseRepo_=repo_.repo_id();mailParseHead_=repo_.head_oid();pages_->setCurrentWidget(mailParsePage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(mailParseNav_,0,6);updateMailParseWorkbench();
}
bool MainWindow::mailParseSelectionMatches() const{
    if(mailParseSelected_.isEmpty()||mailParseCanonical_.isEmpty()||mailParseIdentity_.isEmpty())return false;
    const auto observed=PatchSelectedInput::read(mailParseSelected_,mailParseCanonical_);return observed&&observed->identity==mailParseIdentity_&&observed->bytes==mailParseBytes_;
}
void MainWindow::selectMailParseWorkbench(){
    if(!mailParseChoose_->isEnabled()||mailParseSelecting_)return;
    invalidateMailParseWorkbench();mailParseSelected_.clear();mailParseCanonical_.clear();mailParseIdentity_.clear();mailParseBytes_.clear();mailParseFile_->clear();mailParseFile_->setAccessibleDescription({});mailParseDigest_->clear();
    mailParseSelecting_=true;const auto gen=generation_,epoch=mailParseEpoch_;updateMailParseWorkbench();const auto path=QFileDialog::getOpenFileName(this,tr("选择单封邮件（只读）"));mailParseSelecting_=false;
    if(path.isEmpty()||!hasRepo_||pages_->currentWidget()!=mailParsePage_||gen!=generation_||epoch!=mailParseEpoch_||mailParseTree_!=repo_.tree_id()){updateMailParseWorkbench();return;}
    // Reject an explicit UNC/network-like selection before metadata or reads.
    // This lexical refusal does not prove that mapped/mounted files are local.
    if(QDir::fromNativeSeparators(path).startsWith(QStringLiteral("//"))){mailParseStatus_->setText(tr("拒绝显式网络路径；未读取邮件。"));updateMailParseWorkbench();return;}
    const auto observed=PatchSelectedInput::read(path);
    if(!observed){mailParseStatus_->setText(tr("无法核验所选普通文件及完整字节。"));updateMailParseWorkbench();return;}
    mailParseSelected_=path;mailParseCanonical_=observed->canonical;mailParseIdentity_=observed->identity;mailParseBytes_=observed->bytes;mailParseFile_->setText(mailParseCanonical_);mailParseFile_->setAccessibleDescription(mailParseCanonical_);
    mailParseDigest_->setPlainText(tr("输入 %1 字节 · SHA-256：\n%2").arg(mailParseBytes_.size()).arg(QString::fromLatin1(QCryptographicHash::hash(mailParseBytes_,QCryptographicHash::Sha256).toHex())));mailParseStatus_->setText(tr("已选择邮件；请明确解析。"));updateMailParseWorkbench();
}
std::optional<gitdock::v1::PatchInputQuery> MainWindow::mailParseQuery() const{
    if(!mailParsePage_||mailParseSelecting_||!hasRepo_||!handshaken_||!core_.ready()||pages_->currentWidget()!=mailParsePage_||mailParseTree_!=repo_.tree_id()||mailParseRepo_!=repo_.repo_id()||mailParseHead_!=repo_.head_oid()||mailParseIdentity_.isEmpty()||mailParseBytes_.isEmpty()||mailParseBytes_.size()>384*1024)return {};
    gitdock::v1::PatchInputQuery q;q.set_tree_id(mailParseTree_);q.set_mode(gitdock::v1::PATCH_MAIL_PARSE);q.set_input(mailParseBytes_.constData(),mailParseBytes_.size());return q;
}
void MainWindow::invalidateMailParseWorkbench(){
    if(!mailParsePage_)return;const bool own=mailParsePending_&&mailParseSubmitted_&&active_&&!pending_&&active_->kind==Kind::MailParseWorkbench&&active_->request.request_id()==mailParseRequest_&&active_->request.generation()==mailParseGeneration_&&generation_==mailParseGeneration_&&active_->request.has_patch_input()&&active_->request.patch_input().SerializeAsString()==mailParseSubmitted_->SerializeAsString();
    ++mailParseEpoch_;mailParsePending_=false;mailParseSubmitted_.reset();mailParseResult_.reset();mailParseRequest_=mailParseGeneration_=mailParseSubmittedEpoch_=0;mailParseObservedDir_.clear();mailParseOccupied_.clear();mailParseTargetSafe_=false;mailParseTarget_->clear();mailParseRows_->setRowCount(0);mailParseAuthor_->clear();mailParseSummary_->setText(tr("尚未取得当前候选。"));mailParseStatus_->setText(tr("旧选择已失效；请重新解析。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::mailParseCurrent() const{
    const auto q=mailParseQuery();return q&&!active_&&!pending_&&!mailParsePending_&&mailParseSubmitted_&&mailParseResult_&&mailParseGeneration_==generation_&&mailParseSubmittedEpoch_==mailParseEpoch_&&q->SerializeAsString()==mailParseSubmitted_->SerializeAsString();
}
void MainWindow::updateMailParseWorkbench(){
    if(!mailParsePage_)return;const bool visible=pages_->currentWidget()==mailParsePage_;const bool scope=visible&&hasRepo_&&handshaken_&&core_.ready()&&mailParseTree_==repo_.tree_id()&&mailParseRepo_==repo_.repo_id()&&mailParseHead_==repo_.head_oid();const auto q=mailParseQuery();
    if((mailParsePending_||mailParseResult_)&&(!q||!mailParseSubmitted_||mailParseGeneration_!=generation_||mailParseSubmittedEpoch_!=mailParseEpoch_||q->SerializeAsString()!=mailParseSubmitted_->SerializeAsString()))invalidateMailParseWorkbench();
    mailParseNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());mailParseChoose_->setEnabled(scope&&!mailParseSelecting_&&!pending_&&(!active_||active_->kind==Kind::MailParseWorkbench));mailParseRun_->setEnabled(q&&!active_&&!pending_);mailParseClose_->setEnabled(visible&&!mailParseSelecting_);mailParseDestination_->setEnabled(!mailParseSelecting_&&mailParseCurrent()&&mailParseResult_->status()=="parsed"&&mailParseResult_->files_size()==2);
    if(visible&&!scope)mailParseStatus_->setText(tr("仓库上下文变化；请重新打开。"));if(visible&&!active_&&!pending_)setStatus(mailParseStatus_->text());
}
void MainWindow::submitMailParseWorkbench(){
    updateMailParseWorkbench();const auto q=mailParseQuery();if(!q||!mailParseRun_->isEnabled())return;if(!mailParseSelectionMatches()){invalidateMailParseWorkbench();mailParseStatus_->setText(tr("源邮件身份或字节变化；请重新选择。"));updateMailParseWorkbench();return;}
    invalidateMailParseWorkbench();mailParseSubmitted_=q;mailParsePending_=true;mailParseGeneration_=generation_+1;mailParseRequest_=id_+1;mailParseSubmittedEpoch_=mailParseEpoch_;mailParseStatus_->setText(tr("正在私有视图解析单封邮件。"));gitdock::v1::Request r;*r.mutable_patch_input()=*q;queue({Kind::MailParseWorkbench,std::move(r)});
}
void MainWindow::completeMailParseWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!mailParsePending_||!mailParseSubmitted_||job.request.request_id()!=mailParseRequest_||job.request.generation()!=mailParseGeneration_)return;
    const auto q=mailParseQuery();auto refuse=[this](const QString &s){invalidateMailParseWorkbench();mailParseStatus_->setText(s);updateMailParseWorkbench();};
    if(!current||!q||mailParseGeneration_!=generation_||mailParseSubmittedEpoch_!=mailParseEpoch_||!job.request.has_patch_input()||job.request.patch_input().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=mailParseSubmitted_->SerializeAsString()||!mailParseSelectionMatches()){refuse(tr("旧源邮件或查询已失效；请重新选择。"));return;}
    if(!r.has_patch_input()){refuse(tr("未取得原生解析回执。"));return;}const auto &v=r.patch_input();
    if(v.tree_id()!=q->tree_id()||v.mode()!=q->mode()||!v.oid().empty()||v.input_digest()!=QCryptographicHash::hash(mailParseBytes_,QCryptographicHash::Sha256).toHex().toStdString()||v.has_split_publication()||v.has_apply_check()||!validPatchFiles(v.files())||!exactMailParseResult(v,mailParseBytes_.size())){refuse(tr("实际邮件解析回执不一致。"));return;}
    mailParsePending_=false;mailParseResult_=v;const auto &m=v.mail_parse();mailParseAuthor_->setText(tr("实际识别作者：%1").arg(qs(m.recognized_author())));
    mailParseRows_->setRowCount(v.files_size());for(int i=0;i<v.files_size();++i){const auto &f=v.files(i);const QStringList cells{qs(f.name()),QString::number(f.data().size()),m.partial()?tr("部分 · 不交付"):tr("候选 · 未写入")};for(int j=0;j<3;++j){auto *item=new QTableWidgetItem(cells[j]);item->setData(Qt::AccessibleTextRole,cells[j]);item->setData(Qt::UserRole,cells[j]);mailParseRows_->setItem(i,j,item);}}
    mailParseSummary_->setText(m.partial()?tr("仅恢复部分候选；不提供目标预检或写入。"):tr("解析成功；只提供新文件目标碰撞预检，不发布文件。"));mailParseStatus_->setText(tr("未修改原邮件或仓库，未应用、未发送。"));updateMailParseWorkbench();
}
void MainWindow::chooseMailParseDestination(){
    if(!mailParseDestination_->isEnabled()||!mailParseCurrent())return;
    if(!mailParseSelectionMatches()){invalidateMailParseWorkbench();mailParseStatus_->setText(tr("源邮件已变化；旧候选不可使用。"));updateMailParseWorkbench();return;}
    mailParseObservedDir_.clear();mailParseOccupied_.clear();mailParseTargetSafe_=false;mailParseTarget_->clear();for(int i=0;i<mailParseRows_->rowCount();++i){auto *cell=mailParseRows_->item(i,2);const auto value=tr("候选 · 未写入");cell->setText(value);cell->setData(Qt::AccessibleTextRole,value);cell->setData(Qt::UserRole,value);}
    // Do not invalidate the candidate whilst a nested destination chooser is
    // open; it is held by exact epoch and read again before any observation.
    const auto epoch=mailParseEpoch_,gen=generation_;mailParseDestination_->setEnabled(false);
    const auto path=QFileDialog::getExistingDirectory(this,tr("选择另存目录（仅预检，不写入）"));
    if(epoch!=mailParseEpoch_||gen!=generation_||!mailParseCurrent()){updateMailParseWorkbench();return;}
    if(!mailParseSelectionMatches()){invalidateMailParseWorkbench();mailParseStatus_->setText(tr("源邮件已变化；旧候选不可使用。"));updateMailParseWorkbench();return;}
    if(path.isEmpty()){mailParseStatus_->setText(tr("已取消目录预检；未写入。"));updateMailParseWorkbench();return;}
    if(QDir::fromNativeSeparators(path).startsWith(QStringLiteral("//"))){mailParseStatus_->setText(tr("拒绝显式网络目录；未预检或写入。"));updateMailParseWorkbench();return;}
    const QFileInfo info(path);const auto canonical=info.canonicalFilePath();
#ifdef Q_OS_WIN
    const auto cs=Qt::CaseInsensitive;
#else
    const auto cs=Qt::CaseSensitive;
#endif
    bool safe=info.isDir()&&!info.isSymLink()&&!canonical.isEmpty()&&QDir::cleanPath(info.absoluteFilePath()).compare(QDir::cleanPath(canonical),cs)==0;
    for(const auto &root:{repo_.root(),repo_.git_dir(),repo_.common_dir()}){const auto value=QDir::cleanPath(qs(root)),target=QDir::cleanPath(canonical);if(target.compare(value,cs)==0||target.startsWith(value+"/",cs))safe=false;}
    if(!safe){mailParseStatus_->setText(tr("拒绝非实际目录或仓库内部目录；未写入。"));updateMailParseWorkbench();return;}
    QStringList occupied;for(const auto &f:mailParseResult_->files()){const QFileInfo member(QDir(canonical).filePath(qs(f.name())));if(member.exists()||member.isSymLink())occupied<<qs(f.name());}
    if(QFileInfo(path).canonicalFilePath().compare(canonical,cs)!=0||QFileInfo(path).isSymLink()){mailParseStatus_->setText(tr("目录观察期间变化；未写入。"));updateMailParseWorkbench();return;}
    mailParseObservedDir_=canonical;mailParseOccupied_=occupied;mailParseTargetSafe_=true;mailParseTarget_->setPlainText(canonical);
    for(int i=0;i<mailParseRows_->rowCount();++i){auto *cell=mailParseRows_->item(i,2);const auto value=occupied.contains(mailParseRows_->item(i,0)->text())?tr("同名占用 · 保留"):tr("未观察同名 · 未写入");cell->setText(value);cell->setData(Qt::AccessibleTextRole,value);cell->setData(Qt::UserRole,value);}
    mailParseStatus_->setText(occupied.isEmpty()?tr("另选目录未观察到同名；未核验可写性，未保留名称或写入。"):tr("发现同名文件，已保留原项；未开始写入，可另选目录或取消。"));updateMailParseWorkbench();
}
