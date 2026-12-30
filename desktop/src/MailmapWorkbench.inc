// GD083 fixed-commit author identity mapping; never consult the worktree map.
// No configured mapping, history edit, raw output or external execution authority.
namespace {
bool mailmapWorkbenchLiteralIdentity(const std::string &identity){
    if(identity.empty()||identity.size()>512||identity.back()!='>'||identity.find('\0')!=std::string::npos)return false;
    const auto field=qs(identity);if(utf8(field)!=identity)return false;
    for(const QChar c:field)if(c.category()==QChar::Other_Control)return false;
    const auto bracket=field.lastIndexOf('<');if(bracket<0)return false;
    const auto name=field.left(bracket),email=field.mid(bracket+1,field.size()-bracket-2);
    if(name.contains('<')||name.contains('>')||email.isEmpty()||email.contains('<')||email.contains('>'))return false;
    for(const QChar c:email)if(c.isSpace())return false;
    return true;
}
}
void MainWindow::buildMailmapWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("作者身份映射 · 固定提交"),QStringLiteral("check-mailmap · read only"));mailmapPagePage_=f.page;f.page->setObjectName("mailmapPageWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *p:{f.conditions,f.results}){p->setContentsMargins(6,6,6,6);p->setSpacing(4);}f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.page->setStyleSheet(QStringLiteral("QWidget#mailmapPageWorkbench QLabel#section {font-size:15px;} QWidget#mailmapPageWorkbench QLabel#info, QWidget#mailmapPageWorkbench QLabel#mailmapPageStatus, QWidget#mailmapPageWorkbench QLabel#mailmapPageSummary {padding:3px 4px;} QWidget#mailmapPageWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;} QWidget#mailmapPageWorkbench QPushButton {padding:4px 8px;} QWidget#mailmapPageWorkbench QHeaderView::section {padding:3px 4px;} QWidget#mailmapPageWorkbench QTableView::item {padding:2px;}"));
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({360,500});auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPixelSize(12);
    f.conditions->addWidget(label(tr("固定提交与身份"),"section"));
    auto makeId=[&](const QString &title,const char *name){f.conditions->addWidget(label(title));auto *edit=new QLineEdit;edit->setObjectName(name);edit->setAccessibleName(title);edit->setMaxLength(128);edit->setFont(font);edit->setMinimumWidth(0);edit->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);f.conditions->addWidget(edit);return edit;};
    mailmapPageLeft_=makeId(tr("固定提交完整标识"),"mailmapPageLeft");mailmapPageRight_=makeId(tr("输入身份（姓名 <邮箱>）"),"mailmapPageRight");mailmapPageRight_->setMaxLength(512);
    f.conditions->addWidget(label(tr("来源：固定提交中的 .mailmap；不读取工作区或配置指定的映射。保留未映射原身份。"),"info"));
    mailmapPageStatus_=label(tr("请选择固定提交并输入身份。"),"info");mailmapPageStatus_->setObjectName("mailmapPageStatus");mailmapPageStatus_->setTextFormat(Qt::PlainText);mailmapPageStatus_->setWordWrap(true);f.conditions->addWidget(mailmapPageStatus_);f.conditions->addStretch();
    f.results->addWidget(label(tr("实际身份映射"),"section"));mailmapPageSummary_=label(tr("尚未取得当前映射。"),"info");mailmapPageSummary_->setObjectName("mailmapPageSummary");mailmapPageSummary_->setTextFormat(Qt::PlainText);mailmapPageSummary_->setWordWrap(true);f.results->addWidget(mailmapPageSummary_);
    mailmapPageRows_=new QTableWidget(0,2,f.results->parentWidget());mailmapPageRows_->setObjectName("mailmapPageRows");mailmapPageRows_->setHorizontalHeaderLabels({tr("字段"),tr("完整内容")});mailmapPageRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);mailmapPageRows_->setSelectionMode(QAbstractItemView::NoSelection);mailmapPageRows_->verticalHeader()->hide();mailmapPageRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);mailmapPageRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);mailmapPageRows_->horizontalHeader()->setStretchLastSection(true);mailmapPageRows_->setTextElideMode(Qt::ElideNone);mailmapPageRows_->setWordWrap(false);mailmapPageRows_->setFont(font);mailmapPageRows_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);mailmapPageRows_->ensurePolished();mailmapPageRows_->horizontalHeader()->ensurePolished();mailmapPageRows_->verticalHeader()->setDefaultSectionSize(std::max(27,mailmapPageRows_->fontMetrics().height()+8));f.results->addWidget(mailmapPageRows_,1);
    mailmapPageCopyLeft_=button(tr("复制规范身份"));f.resultActions->addWidget(mailmapPageCopyLeft_);f.resultActions->addStretch();mailmapPageRaw_=button(tr("原始输出（未采集）"));mailmapPageRaw_->setEnabled(false);f.resultActions->addWidget(mailmapPageRaw_);
    auto *command=commandPreviewLabel(tr("固定提交 · check-mailmap · 不改写身份或历史"),"mailmapPageCommand");command->setWordWrap(false);auto *scroll=commandPreviewPane(command,"mailmapPageCommandScroll");f.actions->addWidget(scroll,1);scroll->ensurePolished();command->ensurePolished();scroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);scroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+scroll->horizontalScrollBar()->sizeHint().height()+2);
    mailmapPageClose_=button(tr("返回历史"));f.actions->addWidget(mailmapPageClose_);mailmapPageRun_=button(tr("检查映射"),true);f.actions->addWidget(mailmapPageRun_);pages_->addWidget(f.page);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,mailmapPageNav_,pages_,f.page);
    for(auto *edit:{mailmapPageLeft_,mailmapPageRight_})connect(edit,&QLineEdit::textChanged,this,[this,edit]{const auto t=edit->text();const bool exact=edit==mailmapPageLeft_?(hasRepo_&&queryPageOid(utf8(t),repo_.object_format())):(!t.isEmpty()&&t.size()<=512&&!t.contains(QChar(0)));edit->setAccessibleDescription(exact?t:QString{});edit->setToolTip(exact?QStringLiteral("<qt>")+t.toHtmlEscaped()+QStringLiteral("</qt>"):QString{});invalidateMailmapWorkbench();updateMailmapWorkbench();});
    connect(mailmapPageRun_,&QPushButton::clicked,this,&MainWindow::submitMailmapWorkbench);connect(mailmapPageClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(mailmapPageCopyLeft_,&QPushButton::clicked,this,[this]{if(mailmapPageCurrent())QApplication::clipboard()->setText(qs(mailmapPageResult_->normalized()));});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==mailmapPagePage_;if(mailmapPageVisible_&&!now)invalidateMailmapWorkbench();mailmapPageVisible_=now;updateMailmapWorkbench();});updateMailmapWorkbench();
}
void MainWindow::openMailmapWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==mailmapPagePage_)return;
    leavePreview();invalidateMailmapWorkbench();mailmapPageTree_=repo_.tree_id();mailmapPageRepo_=repo_.repo_id();mailmapPageHead_=repo_.head_oid();mailmapPageLeft_->clear();mailmapPageRight_->clear();pages_->setCurrentWidget(mailmapPagePage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(mailmapPageNav_,0,6);updateMailmapWorkbench();
}
std::optional<gitdock::v1::MailmapQuery> MainWindow::mailmapPageQuery() const{
    if(!mailmapPagePage_||!hasRepo_||!handshaken_||!core_.ready()||pages_->currentWidget()!=mailmapPagePage_||mailmapPageTree_!=repo_.tree_id()||mailmapPageRepo_!=repo_.repo_id()||mailmapPageHead_!=repo_.head_oid())return {};
    const auto oid=utf8(mailmapPageLeft_->text()),identity=utf8(mailmapPageRight_->text());if(!queryPageOid(oid,repo_.object_format())||!mailmapWorkbenchLiteralIdentity(identity))return {};
    gitdock::v1::MailmapQuery q;q.set_tree_id(mailmapPageTree_);q.set_oid(oid);q.set_identity(identity);return q;
}
void MainWindow::invalidateMailmapWorkbench(){
    if(!mailmapPagePage_)return;
    const bool own=mailmapPagePending_&&mailmapPageSubmitted_&&active_&&!pending_&&active_->kind==Kind::MailmapWorkbench&&active_->request.request_id()==mailmapPageRequest_&&active_->request.generation()==mailmapPageGeneration_&&generation_==mailmapPageGeneration_&&active_->request.has_mailmap()&&active_->request.mailmap().SerializeAsString()==mailmapPageSubmitted_->SerializeAsString();
    ++mailmapPageEpoch_;mailmapPagePending_=false;mailmapPageSubmitted_.reset();mailmapPageResult_.reset();mailmapPageRequest_=mailmapPageGeneration_=mailmapPageSubmittedEpoch_=0;
    mailmapPageRows_->setRowCount(0);mailmapPageRows_->setMinimumHeight(0);mailmapPageSummary_->setText(tr("尚未取得当前映射。"));mailmapPageStatus_->setText(tr("选择变化；需要明确重新检查。"));if(own){++generation_;cancelActive();}
    if(hasRepo_&&pages_->currentWidget()==mailmapPagePage_&&!pending_&&(!active_||own))setStatus(mailmapPageStatus_->text());
}
bool MainWindow::mailmapPageCurrent() const{
    const auto q=mailmapPageQuery();return q&&!active_&&!pending_&&!mailmapPagePending_&&mailmapPageSubmitted_&&mailmapPageResult_&&mailmapPageGeneration_==generation_&&mailmapPageSubmittedEpoch_==mailmapPageEpoch_&&q->SerializeAsString()==mailmapPageSubmitted_->SerializeAsString()&&mailmapPageResult_->has_query()&&mailmapPageResult_->query().SerializeAsString()==q->SerializeAsString();
}
void MainWindow::updateMailmapWorkbench(){
    if(!mailmapPagePage_)return;const bool visible=pages_->currentWidget()==mailmapPagePage_;const bool scope=visible&&hasRepo_&&handshaken_&&core_.ready()&&!mailmapPageTree_.empty()&&mailmapPageTree_==repo_.tree_id()&&mailmapPageRepo_==repo_.repo_id()&&mailmapPageHead_==repo_.head_oid();const auto q=mailmapPageQuery();
    if((mailmapPagePending_||mailmapPageResult_)&&(!q||!mailmapPageSubmitted_||mailmapPageGeneration_!=generation_||mailmapPageSubmittedEpoch_!=mailmapPageEpoch_||(q&&mailmapPageSubmitted_&&q->SerializeAsString()!=mailmapPageSubmitted_->SerializeAsString())))invalidateMailmapWorkbench();
    mailmapPageNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());mailmapPageLeft_->setEnabled(scope);mailmapPageRight_->setEnabled(scope);mailmapPageRun_->setEnabled(q&&!active_&&!pending_);mailmapPageClose_->setEnabled(visible);mailmapPageCopyLeft_->setEnabled(mailmapPageCurrent());mailmapPageRaw_->setEnabled(false);
    if(visible&&!scope)mailmapPageStatus_->setText(tr("仓库上下文已变化；返回历史后重新打开。"));if(visible&&!active_&&!pending_)setStatus(mailmapPageStatus_->text());
}
void MainWindow::submitMailmapWorkbench(){
    updateMailmapWorkbench();const auto q=mailmapPageQuery();if(!q||!mailmapPageRun_->isEnabled())return;invalidateMailmapWorkbench();mailmapPageSubmitted_=q;mailmapPagePending_=true;mailmapPageGeneration_=generation_+1;mailmapPageRequest_=id_+1;mailmapPageSubmittedEpoch_=mailmapPageEpoch_;mailmapPageStatus_->setText(tr("正在检查明确选择的固定提交与身份。"));gitdock::v1::Request r;*r.mutable_mailmap()=*q;queue({Kind::MailmapWorkbench,std::move(r)});
}
void MainWindow::completeMailmapWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!mailmapPagePending_||!mailmapPageSubmitted_||job.request.request_id()!=mailmapPageRequest_||job.request.generation()!=mailmapPageGeneration_)return;
    const auto q=mailmapPageQuery();auto refuse=[this](const QString &s){invalidateMailmapWorkbench();mailmapPageStatus_->setText(s);updateMailmapWorkbench();};
    if(!current||!q||mailmapPageGeneration_!=generation_||mailmapPageSubmittedEpoch_!=mailmapPageEpoch_||!job.request.has_mailmap()||job.request.mailmap().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=mailmapPageSubmitted_->SerializeAsString()){refuse(tr("旧映射已失效；未取得身份结果。"));return;}
    if(r.has_failure()){refuse(r.failure().code()==gitdock::v1::UNSUPPORTED?tr("固定映射不支持；未取得身份结果。"):tr("身份检查未完成；未取得结果。"));return;}
    if(!r.has_mailmap()){refuse(tr("身份映射回应不一致；未取得结果。"));return;}
    const auto &v=r.mailmap();const auto &blob=v.mailmap_blob();if(!v.has_query()||v.query().SerializeAsString()!=q->SerializeAsString()||!mailmapWorkbenchLiteralIdentity(v.normalized())||v.mapped()!=(v.normalized()!=q->identity())||(v.mapped()&&blob.empty())||(!blob.empty()&&!queryPageOid(blob,repo_.object_format()))){refuse(tr("身份映射范围或结果不一致；未取得结果。"));return;}
    mailmapPagePending_=false;mailmapPageResult_=v;
    const QStringList keys{tr("固定提交"),tr("映射对象"),tr("原身份"),tr("规范身份")};const QStringList values{qs(q->oid()),blob.empty()?tr("固定提交无 .mailmap"):qs(blob),qs(q->identity()),qs(v.normalized())};mailmapPageRows_->setRowCount(keys.size());
    for(int i=0;i<keys.size();++i)for(int j=0;j<2;++j){const auto text=j==0?keys.at(i):values.at(i);auto *cell=new QTableWidgetItem(text);cell->setData(Qt::UserRole,text);cell->setData(Qt::AccessibleTextRole,text);cell->setToolTip(QStringLiteral("<qt>")+text.toHtmlEscaped()+QStringLiteral("</qt>"));mailmapPageRows_->setItem(i,j,cell);}
    int rowsHeight=0;for(int i=0;i<mailmapPageRows_->rowCount();++i)rowsHeight+=mailmapPageRows_->rowHeight(i);mailmapPageRows_->setMinimumHeight(mailmapPageRows_->horizontalHeader()->sizeHint().height()+rowsHeight+2*mailmapPageRows_->frameWidth()+mailmapPageRows_->horizontalScrollBar()->sizeHint().height()+2);
    mailmapPageSummary_->setText(v.mapped()?tr("已映射；仅展示固定提交的规范身份。未改写历史。"):tr("未映射；完整保留原身份。"));
    mailmapPageStatus_->setText(tr("已取得固定提交身份映射；只读查询，未改变分支、索引或工作树。"));updateMailmapWorkbench();
}
