// GD141 B/C: actual explicitly selected stream/target read-only proof.
// No import into selected directories and no new execution authority.
namespace {
void fitStreamTargetRows(QTableWidget *rows){
    if(!rows)return;
    rows->resizeRowsToContents();int required=rows->horizontalHeader()->sizeHint().height()+2*rows->frameWidth()+rows->horizontalScrollBar()->sizeHint().height()+2;
    for(int row=0;row<rows->rowCount();++row){
        const int base=std::max(28,rows->rowHeight(row));if(rows->rowHeight(row)!=base)rows->setRowHeight(row,base);
        int extra=0;
        for(int col=0;col<rows->columnCount();++col){
            auto *cell=rows->item(row,col);if(!cell)continue;
            const auto rect=rows->visualItemRect(cell);if(!rect.isValid())continue;
            QStyleOptionViewItem opt;opt.initFrom(rows);opt.rect=rect;opt.widget=rows;opt.font=rows->font();opt.fontMetrics=rows->fontMetrics();opt.index=rows->model()->index(row,col);
            opt.text=cell->text();opt.features=QStyleOptionViewItem::HasDisplay|QStyleOptionViewItem::WrapText;opt.textElideMode=Qt::ElideNone;
            const auto area=rows->style()->subElementRect(QStyle::SE_ItemViewItemText,&opt,rows);if(area.width()<=0)continue;
            QTextLayout layout(opt.text,opt.font);QTextOption option;option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);layout.setTextOption(option);layout.beginLayout();qreal height=0;
            while(true){auto line=layout.createLine();if(!line.isValid())break;line.setLineWidth(area.width());height+=line.height();}
            layout.endLayout();extra=std::max(extra,int(height)+2-area.height());
        }
        if(extra>0)rows->setRowHeight(row,base+extra);
        required+=rows->rowHeight(row);
    }
    if(rows->minimumHeight()!=required)rows->setMinimumHeight(required);
}
bool streamTargetDigest(const std::string &s){return s.size()==64&&s.find_first_not_of("0123456789abcdef")==std::string::npos;}
bool streamTargetVerified(const gitdock::v1::SelectedStreamTargetReview &v,int width){
    using namespace gitdock::v1;
    return v.target_state()==MIGRATION_PATH_STATE_EMPTY&&!v.execution_allowed()&&v.independently_verified()&&v.selected_target_rechecked()&&
        streamTargetDigest(v.observation_id())&&streamTargetDigest(v.stream_sha256())&&v.stream_bytes()>0&&v.stream_bytes()<=384*1024&&v.commits()>0&&
        v.synthetic_ref()=="refs/heads/gitdock-export"&&fullStorageOid(qs(v.private_tip()),width)&&v.private_tip().find_first_not_of('0')!=std::string::npos;
}
bool streamTargetRefused(const gitdock::v1::SelectedStreamTargetReview &v){
    using namespace gitdock::v1;
    const auto state=v.target_state();
    return (state==MIGRATION_PATH_STATE_NONEMPTY||state==MIGRATION_PATH_STATE_OVERLAP||state==MIGRATION_PATH_STATE_MISSING||
        state==MIGRATION_PATH_STATE_INACCESSIBLE||state==MIGRATION_PATH_STATE_UNSAFE)&&!v.execution_allowed()&&!v.independently_verified()&&!v.selected_target_rechecked()&&
        v.observation_id().empty()&&v.stream_sha256().empty()&&!v.stream_bytes()&&v.synthetic_ref().empty()&&v.private_tip().empty()&&!v.commits()&&!v.blobs();
}
}
void MainWindow::buildStreamTargetWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("历史流 · 所选目标预检"),QStringLiteral("仅私有读回 / 不执行所选目标"));streamTargetPage_=f.page;f.page->setObjectName("streamTargetWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,6,6,6);pane->setSpacing(4);}f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({440,460});
    auto input=[&](const QString &caption,const QString &name){f.conditions->addWidget(label(caption));auto *field=new QLineEdit;field->setObjectName(name);field->setMaxLength(4096);auto font=field->font();font.setPixelSize(12);field->setFont(font);f.conditions->addWidget(field);connect(field,&QLineEdit::textChanged,field,[field](const QString &s){field->setAccessibleDescription(s);field->setToolTip(QStringLiteral("<qt>")+s.toHtmlEscaped()+QStringLiteral("</qt>"));});return field;};
    streamTargetSource_=input(tr("明确选择本机历史流 (*.stream)"),"streamTargetSource");
    streamTargetSourceBrowse_=button(tr("选流文件…"));f.conditions->addWidget(streamTargetSourceBrowse_);
    streamTargetDirectory_=input(tr("明确选择独立目标目录"),"streamTargetDirectory");
    streamTargetDirectoryBrowse_=button(tr("选目标目录…"));f.conditions->addWidget(streamTargetDirectoryBrowse_);
    streamTargetConsent_=new QCheckBox(tr("同意只读核验所选范围"));streamTargetConsent_->setObjectName("streamTargetConsent");f.conditions->addWidget(streamTargetConsent_);
    f.conditions->addWidget(label(tr("仅读取有限流和目标元数据；不写所选目录。"),"info"));f.conditions->addStretch();
    f.results->addWidget(label(tr("实际导入预检 · 非空或重叠目标拒绝"),"section"));
    streamTargetRows_=new QTableWidget(0,2);streamTargetRows_->setObjectName("streamTargetRows");streamTargetRows_->setHorizontalHeaderLabels({tr("检查项"),tr("实际观察")});streamTargetRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);streamTargetRows_->setSelectionMode(QAbstractItemView::NoSelection);streamTargetRows_->verticalHeader()->hide();streamTargetRows_->setWordWrap(true);streamTargetRows_->setTextElideMode(Qt::ElideNone);streamTargetRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);streamTargetRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);f.results->addWidget(streamTargetRows_,1);
    connect(streamTargetRows_->horizontalHeader(),&QHeaderView::sectionResized,streamTargetRows_,[rows=streamTargetRows_](int,int,int){QTimer::singleShot(0,rows,[rows]{fitStreamTargetRows(rows);});});
    streamTargetStatus_=label(tr("需明确选择并核对；没有导入授权。"),"info");streamTargetStatus_->setTextFormat(Qt::PlainText);streamTargetStatus_->setWordWrap(true);streamTargetStatus_->setObjectName("streamTargetStatus");f.results->addWidget(streamTargetStatus_);
    streamTargetRecheck_=button(tr("重新核对原选择"));streamTargetRecheck_->setObjectName("streamTargetRecheck");f.resultActions->addWidget(streamTargetRecheck_);
    streamTargetWrite_=button(tr("导入／覆盖（不可用）"));streamTargetWrite_->setObjectName("streamTargetWriteBlocked");streamTargetWrite_->setEnabled(false);f.resultActions->addWidget(streamTargetWrite_);f.resultActions->addStretch();
    f.actions->addWidget(commandPreviewPane(commandPreviewLabel(tr("只读选择与私有空仓库读回 · 不导入所选目标"),"streamTargetCommand"),"streamTargetCommandScroll"),1);
    streamTargetClose_=button(tr("取消 / 返回"));streamTargetClose_->setObjectName("streamTargetClose");f.actions->addWidget(streamTargetClose_);
    streamTargetRun_=button(tr("核对所选目标"),true);streamTargetRun_->setObjectName("streamTargetRun");f.actions->addWidget(streamTargetRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,streamTargetNav_,pages_,f.page);
    auto inputChanged=[this]{invalidateStreamTargetWorkbench();{QSignalBlocker b(streamTargetConsent_);streamTargetConsent_->setChecked(false);}updateStreamTargetWorkbench();};
    connect(streamTargetSource_,&QLineEdit::textChanged,this,inputChanged);connect(streamTargetDirectory_,&QLineEdit::textChanged,this,inputChanged);
    connect(streamTargetConsent_,&QCheckBox::toggled,this,[this](bool checked){if(!checked)invalidateStreamTargetWorkbench();updateStreamTargetWorkbench();});
    connect(streamTargetSourceBrowse_,&QPushButton::clicked,this,[this]{const auto gen=generation_,epoch=streamTargetEpoch_;const auto path=QFileDialog::getOpenFileName(this,tr("选择历史流"),{},tr("历史流 (*.stream)"));if(!path.isEmpty()&&pages_->currentWidget()==streamTargetPage_&&gen==generation_&&epoch==streamTargetEpoch_)streamTargetSource_->setText(path);});
    connect(streamTargetDirectoryBrowse_,&QPushButton::clicked,this,[this]{const auto gen=generation_,epoch=streamTargetEpoch_;const auto path=QFileDialog::getExistingDirectory(this,tr("选择实际目标目录"));if(!path.isEmpty()&&pages_->currentWidget()==streamTargetPage_&&gen==generation_&&epoch==streamTargetEpoch_)streamTargetDirectory_->setText(path);});
    connect(streamTargetRun_,&QPushButton::clicked,this,[this]{submitStreamTargetWorkbench(false);});connect(streamTargetRecheck_,&QPushButton::clicked,this,[this]{submitStreamTargetWorkbench(true);});connect(streamTargetClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool visible=pages_->currentWidget()==streamTargetPage_;if(streamTargetVisible_&&!visible){invalidateStreamTargetWorkbench();QSignalBlocker b(streamTargetConsent_);streamTargetConsent_->setChecked(false);}streamTargetVisible_=visible;updateStreamTargetWorkbench();});updateStreamTargetWorkbench();
}
void MainWindow::openStreamTargetWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==streamTargetPage_)return;
    leavePreview();invalidateStreamTargetWorkbench();streamTargetTree_=repo_.tree_id();streamTargetRepo_=repo_.repo_id();streamTargetHead_=repo_.head_oid();streamTargetSource_->clear();streamTargetDirectory_->clear();{QSignalBlocker b(streamTargetConsent_);streamTargetConsent_->setChecked(false);}
    pages_->setCurrentWidget(streamTargetPage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(streamTargetNav_,0,6);updateStreamTargetWorkbench();
}
std::optional<gitdock::v1::SelectedStreamTargetQuery> MainWindow::streamTargetWorkbenchQuery() const{
#ifndef Q_OS_LINUX
    return {};
#else
    if(!hasRepo_||!handshaken_||!core_.ready()||pages_->currentWidget()!=streamTargetPage_||streamTargetTree_!=repo_.tree_id()||streamTargetRepo_!=repo_.repo_id()||streamTargetHead_!=repo_.head_oid()||!streamTargetConsent_->isChecked())return {};
    const auto src=streamTargetSource_->text(),dst=streamTargetDirectory_->text();
    if(src.isEmpty()||dst.isEmpty()||!QDir::isAbsolutePath(src)||!QDir::isAbsolutePath(dst)||!src.endsWith(".stream")||src.contains(QChar::Null)||dst.contains(QChar::Null))return {};
    gitdock::v1::SelectedStreamTargetQuery q;q.set_tree_id(streamTargetTree_);q.set_stream_path(utf8(src));q.set_target_directory(utf8(dst));q.set_explicitly_read_selected(true);return q;
#endif
}
void MainWindow::invalidateStreamTargetWorkbench(bool keepConsent){
    if(!streamTargetPage_)return;
    const bool own=streamTargetPending_&&streamTargetSubmitted_&&active_&&!pending_&&active_->kind==Kind::StreamTargetWorkbench&&active_->request.request_id()==streamTargetRequest_&&active_->request.generation()==streamTargetGeneration_&&generation_==streamTargetGeneration_&&active_->request.selected_stream_target().SerializeAsString()==streamTargetSubmitted_->SerializeAsString();
    ++streamTargetEpoch_;streamTargetPending_=false;streamTargetSubmitted_.reset();streamTargetResult_.reset();streamTargetSubmittedEpoch_=streamTargetGeneration_=streamTargetRequest_=0;streamTargetRows_->setRowCount(0);fitStreamTargetRows(streamTargetRows_);if(!keepConsent){QSignalBlocker b(streamTargetConsent_);streamTargetConsent_->setChecked(false);}streamTargetStatus_->setText(tr("旧预检已失效；需明确重新核对，禁止导入。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::streamTargetWorkbenchCurrent() const{
    auto q=streamTargetWorkbenchQuery();if(!q||active_||pending_||streamTargetPending_||!streamTargetSubmitted_||!streamTargetResult_||streamTargetGeneration_!=generation_||streamTargetSubmittedEpoch_!=streamTargetEpoch_)return false;
    q->set_expected_observation_id(streamTargetSubmitted_->expected_observation_id());
    return q->SerializeAsString()==streamTargetSubmitted_->SerializeAsString()&&streamTargetResult_->has_selection()&&streamTargetResult_->selection().SerializeAsString()==q->SerializeAsString()&&!streamTargetResult_->execution_allowed();
}
void MainWindow::updateStreamTargetWorkbench(){
    if(!streamTargetPage_)return;
    const bool visible=pages_->currentWidget()==streamTargetPage_,scope=visible&&hasRepo_&&handshaken_&&core_.ready()&&streamTargetTree_==repo_.tree_id()&&streamTargetRepo_==repo_.repo_id()&&streamTargetHead_==repo_.head_oid();
    auto q=streamTargetWorkbenchQuery();if(q&&streamTargetSubmitted_)q->set_expected_observation_id(streamTargetSubmitted_->expected_observation_id());
    if((streamTargetSubmitted_||streamTargetResult_)&&(!q||!streamTargetSubmitted_||streamTargetGeneration_!=generation_||streamTargetSubmittedEpoch_!=streamTargetEpoch_||q->SerializeAsString()!=streamTargetSubmitted_->SerializeAsString())){invalidateStreamTargetWorkbench();{QSignalBlocker b(streamTargetConsent_);streamTargetConsent_->setChecked(false);}q.reset();}
#ifdef Q_OS_LINUX
    const bool supported=true;
#else
    const bool supported=false;
#endif
    streamTargetNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());
    streamTargetSource_->setEnabled(scope&&supported);streamTargetDirectory_->setEnabled(scope&&supported);streamTargetConsent_->setEnabled(scope&&supported);
    streamTargetSourceBrowse_->setEnabled(scope&&supported&&!active_&&!pending_);streamTargetDirectoryBrowse_->setEnabled(scope&&supported&&!active_&&!pending_);
    streamTargetRun_->setEnabled(scope&&supported&&q&&!active_&&!pending_&&!streamTargetResult_);
    streamTargetRecheck_->setEnabled(streamTargetWorkbenchCurrent()&&streamTargetVerified(*streamTargetResult_,repo_.object_format()=="sha256"?64:40));streamTargetClose_->setEnabled(visible);streamTargetWrite_->setEnabled(false);
    if(visible&&!supported)streamTargetStatus_->setText(tr("当前平台未验证无链接物理身份；不将其视为空目标，不开放导入。"));
    else if(visible&&!scope)streamTargetStatus_->setText(tr("仓库上下文已变化；需重新打开。"));
    if(visible&&!active_&&!pending_)setStatus(streamTargetStatus_->text());
}
void MainWindow::submitStreamTargetWorkbench(bool recheck){
    auto q=streamTargetWorkbenchQuery();if(!q||active_||pending_||(!recheck&&streamTargetResult_))return;
    if(recheck){if(!streamTargetWorkbenchCurrent()||!streamTargetVerified(*streamTargetResult_,repo_.object_format()=="sha256"?64:40))return;q->set_expected_observation_id(streamTargetResult_->observation_id());}
    invalidateStreamTargetWorkbench(true);streamTargetSubmitted_=q;streamTargetPending_=true;streamTargetGeneration_=generation_+1;streamTargetRequest_=id_+1;streamTargetSubmittedEpoch_=streamTargetEpoch_;
    streamTargetStatus_->setText(tr("正在核对所选实际文件与目录；不导入所选目标。"));gitdock::v1::Request r;*r.mutable_selected_stream_target()=*q;queue({Kind::StreamTargetWorkbench,std::move(r)});
}
void MainWindow::completeStreamTargetWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    using namespace gitdock::v1;
    if(!streamTargetPending_||job.request.request_id()!=streamTargetRequest_||job.request.generation()!=streamTargetGeneration_)return;
    auto q=streamTargetWorkbenchQuery();if(q&&streamTargetSubmitted_)q->set_expected_observation_id(streamTargetSubmitted_->expected_observation_id());
    if(!current||!q||!streamTargetSubmitted_||streamTargetGeneration_!=generation_||streamTargetSubmittedEpoch_!=streamTargetEpoch_||job.request.selected_stream_target().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=streamTargetSubmitted_->SerializeAsString()){
        invalidateStreamTargetWorkbench();updateStreamTargetWorkbench();return;}
    auto fresh=[this](const QString &reason){invalidateStreamTargetWorkbench();streamTargetSource_->clear();streamTargetDirectory_->clear();{QSignalBlocker b(streamTargetConsent_);streamTargetConsent_->setChecked(false);}streamTargetStatus_->setText(reason);updateStreamTargetWorkbench();};
    if(r.has_failure()){fresh(r.failure().code()==STALE_CONTEXT?tr("旧预检已失效；输入或目标无法再次核验。重新选择，禁止覆盖，不自动重试。"):tr("无法核验所选范围；重新选择，禁止导入。"));return;}
    if(!r.has_selected_stream_target()){fresh(tr("回应不一致；重新选择，禁止导入。"));return;}
    const auto &v=r.selected_stream_target();const bool valid=streamTargetVerified(v,repo_.object_format()=="sha256"?64:40),blocked=streamTargetRefused(v);
    if(!v.has_selection()||v.selection().SerializeAsString()!=q->SerializeAsString()||(!valid&&!blocked)||(!q->expected_observation_id().empty()&&(!valid||v.observation_id()!=q->expected_observation_id()))){fresh(tr("预检回应不一致；旧选择已失效，禁止导入。"));return;}
    streamTargetPending_=false;streamTargetResult_=v;
    QString state;
    switch(v.target_state()){case MIGRATION_PATH_STATE_EMPTY:state=tr("预检返回时为空；其后状态未知");break;case MIGRATION_PATH_STATE_NONEMPTY:state=tr("实际目录非空；拒绝覆盖");break;case MIGRATION_PATH_STATE_OVERLAP:state=tr("与源仓库或输入重叠；拒绝");break;case MIGRATION_PATH_STATE_MISSING:state=tr("不存在；不创建");break;case MIGRATION_PATH_STATE_INACCESSIBLE:state=tr("不可访问；未知");break;default:state=tr("边界不安全；拒绝");break;}
    const QStringList rows{state,valid?tr("私有空仓库读回通过（%1 提交，%2 blob）").arg(v.commits()).arg(v.blobs()):tr("未读取流／无私有读回证据"),valid?qs(v.synthetic_ref()):tr("无目标引用计划"),tr("未导入所选目录，禁止覆盖")};
    const QStringList labels{tr("目标状态"),tr("历史流"),tr("私有预计引用"),tr("写入")};streamTargetRows_->setRowCount(rows.size());for(int i=0;i<rows.size();++i){for(int j=0;j<2;++j){auto *cell=new QTableWidgetItem(j?rows.at(i):labels.at(i));cell->setToolTip(cell->text().toHtmlEscaped());streamTargetRows_->setItem(i,j,cell);}streamTargetRows_->setRowHeight(i,34);}fitStreamTargetRows(streamTargetRows_);
    streamTargetStatus_->setText(valid?tr("预检返回时空目录和输入已核对；其后状态未知，须重新核对。不开放写入。"):tr("所选目标已拒绝；另选独立空目录重新核对，禁止导入或覆盖。"));updateStreamTargetWorkbench();
}
