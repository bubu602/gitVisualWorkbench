// GD009: source selection remains editable during its own immutable read.
// The existing modal history routes remain separate; no fetch or live fallback.
namespace {
bool fixedWorkbenchOid(const std::string &id,const std::string &format){
    const size_t width=format=="sha1"?40:format=="sha256"?64:0;
    return width&&id.size()==width&&id.find_first_not_of("0123456789abcdef")==std::string::npos&&id.find_first_not_of('0')!=std::string::npos;
}
QString fixedWorkbenchType(uint32_t mode){
    switch(mode){
    case 0040000:return QObject::tr("目录");
    case 0100644:return QObject::tr("普通文件");
    case 0100755:return QObject::tr("可执行文件");
    case 0120000:return QObject::tr("符号链接（不跟随）");
    case 0160000:return QObject::tr("子模块（不展开）");
    default:return {};
    }
}
gitdock::v1::CommitTreeQuery fixedWorkbenchQuery(const gitdock::v1::CommitTreePage &page){
    gitdock::v1::CommitTreeQuery q;q.set_tree_id(page.tree_id());q.set_oid(page.oid());q.set_directory(page.directory());q.set_expected_directory_oid(page.directory_oid());q.set_offset(page.offset());return q;
}
bool fixedWorkbenchPageShape(const gitdock::v1::CommitTreePage &page,const gitdock::v1::CommitTreeQuery &q,const std::string &format){
    if(page.tree_id()!=q.tree_id()||page.oid()!=q.oid()||page.directory()!=q.directory()||page.offset()!=q.offset()||
       !fixedWorkbenchOid(page.oid(),format)||page.directory_oid()!=q.expected_directory_oid()||
       (page.directory().empty()?!page.directory_oid().empty():!fixedWorkbenchOid(page.directory_oid(),format)))return false;
    if(page.missing_directory())return !page.directory().empty()&&page.offset()==0&&page.total()==0&&page.entries().empty();
    if(page.offset()%100||page.total()>10000||page.offset()>page.total()||(page.offset()&&page.offset()==page.total())||
       page.entries_size()!=int(std::min(100u,page.total()-page.offset())))return false;
    const std::string prefix=page.directory().empty()?std::string{}:page.directory()+"/";QSet<QByteArray> keys;
    for(const auto &entry:page.entries()){
        const auto &path=entry.path_key();const auto name=path.substr(std::min(prefix.size(),path.size()));
        const QByteArray raw=QByteArray::fromStdString(path);
        if(path.size()>4096||path.size()<=prefix.size()||path.compare(0,prefix.size(),prefix)!=0||name.find('/')!=std::string::npos||
           path.find('\0')!=std::string::npos||name=="."||name==".."||keys.contains(raw)||
           !fixedWorkbenchOid(entry.oid(),format)||fixedWorkbenchType(entry.mode()).isEmpty())return false;
        keys.insert(raw);
    }
    return true;
}
bool fixedWorkbenchFileShape(const gitdock::v1::CommitLineScope &s,const gitdock::v1::CommitLineScopeQuery &q,uint32_t mode,bool shallow){
    if(!s.has_query()||s.query().SerializeAsString()!=q.SerializeAsString()||s.blob_oid()!=q.expected_blob_oid()||
       s.mode()!=mode||(mode!=0100644&&mode!=0100755)||s.history_not_shallow()==shallow)return false;
    const bool bounded=s.byte_size()<=128u*1024u;
    if(s.status()=="text")return s.bytes_verified()&&s.byte_size()>0&&bounded&&s.total_lines()>0&&s.total_lines()<=65536&&s.total_lines()<=s.byte_size();
    if(s.status()=="empty")return s.bytes_verified()&&s.byte_size()==0&&s.total_lines()==0;
    if(s.status()=="binary")return s.bytes_verified()&&s.byte_size()>0&&bounded&&s.total_lines()==0;
    if(s.status()=="limited")return s.byte_size()>0&&s.total_lines()==0&&(s.bytes_verified()==bounded);
    return s.status()=="missing_object"&&!s.bytes_verified()&&s.byte_size()==0&&s.total_lines()==0;
}
}
void MainWindow::buildFixedTreeWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("固定提交文件树"),QStringLiteral("ls-tree · read only"));
    fixedTreeWorkbenchPage_=f.page;f.page->setObjectName("fixedTreeWorkbenchPage");f.page->setAccessibleName(tr("固定提交文件树"));
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *p:{f.conditions,f.results}){p->setContentsMargins(6,6,6,6);p->setSpacing(4);}
    f.split->setSizes({260,620});f.split->setStretchFactor(0,0);f.split->setStretchFactor(1,1);
    f.conditions->addWidget(label(tr("版本（当前历史已读取的提交）"),"section"));
    fixedTreeVersion_=new QComboBox;fixedTreeVersion_->setObjectName("fixedTreeVersion");fixedTreeVersion_->setAccessibleName(tr("完整提交对象标识"));fixedTreeVersion_->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);fixedTreeVersion_->setMinimumContentsLength(10);f.conditions->addWidget(fixedTreeVersion_);
    fixedTreeStatus_=label(tr("请选择已读取的固定提交。"),"info");fixedTreeStatus_->setObjectName("fixedTreeStatus");fixedTreeStatus_->setWordWrap(true);f.conditions->addWidget(fixedTreeStatus_);
    fixedTreeDetail_=new QPlainTextEdit;fixedTreeDetail_->setObjectName("fixedTreeDetail");fixedTreeDetail_->setAccessibleName(tr("固定目录及所选对象详情"));fixedTreeDetail_->setReadOnly(true);fixedTreeDetail_->setWordWrapMode(QTextOption::WrapAnywhere);fixedTreeDetail_->setMinimumSize(0,0);f.conditions->addWidget(fixedTreeDetail_,1);
    f.results->addWidget(label(tr("历史对象条目"),"section"));fixedTreeSummary_=label(tr("尚未读取。"),"info");fixedTreeSummary_->setObjectName("fixedTreeSummary");fixedTreeSummary_->setWordWrap(true);f.results->addWidget(fixedTreeSummary_);
    fixedTreeRows_=new QTableWidget(0,3);fixedTreeRows_->setObjectName("fixedTreeRows");fixedTreeRows_->setAccessibleName(tr("实际固定提交条目"));fixedTreeRows_->setHorizontalHeaderLabels({tr("路径"),tr("类型"),tr("完整对象标识")});
    fixedTreeRows_->setSelectionBehavior(QAbstractItemView::SelectRows);fixedTreeRows_->setSelectionMode(QAbstractItemView::SingleSelection);fixedTreeRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);fixedTreeRows_->verticalHeader()->hide();fixedTreeRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);fixedTreeRows_->setColumnWidth(1,132);fixedTreeRows_->setColumnWidth(2,190);fixedTreeRows_->setMinimumSize(0,0);f.results->addWidget(fixedTreeRows_,1);
    fixedTreeParent_=button(tr("上级目录"));fixedTreeParent_->setObjectName("fixedTreeParent");f.resultActions->addWidget(fixedTreeParent_);
    fixedTreePrev_=button(tr("上一页"));fixedTreePrev_->setObjectName("fixedTreePrev");f.resultActions->addWidget(fixedTreePrev_);
    fixedTreeNext_=button(tr("下一页"));fixedTreeNext_->setObjectName("fixedTreeNext");f.resultActions->addWidget(fixedTreeNext_);f.resultActions->addStretch();
    fixedTreeCopy_=button(tr("复制路径"));fixedTreeCopy_->setObjectName("fixedTreeCopy");f.resultActions->addWidget(fixedTreeCopy_);
    fixedTreeOpen_=button(tr("读取所选"));fixedTreeOpen_->setObjectName("fixedTreeOpen");f.resultActions->addWidget(fixedTreeOpen_);
    auto *command=commandPreviewLabel(tr("固定提交 / 树内路径 · Git ls-tree · 不读取工作区"),"fixedTreeCommand");command->setWordWrap(false);auto *scroll=commandPreviewPane(command,"fixedTreeCommandScroll");f.actions->addWidget(scroll,1);scroll->ensurePolished();command->ensurePolished();scroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);scroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+scroll->horizontalScrollBar()->sizeHint().height()+2);
    fixedTreeClose_=button(tr("返回历史"));fixedTreeClose_->setObjectName("fixedTreeClose");f.actions->addWidget(fixedTreeClose_);fixedTreeRun_=button(tr("读取根目录"),true);fixedTreeRun_->setObjectName("fixedTreeRun");f.actions->addWidget(fixedTreeRun_);pages_->addWidget(f.page);
    connect(fixedTreeVersion_,&QComboBox::currentIndexChanged,this,[this](int){retireFixedTreeWorkbench();updateFixedTreeWorkbench();});
    auto rowChanged=[this]{if(fixedTreeOwned()&&fixedTreeSubmitted_->has_commit_line_scope()){retireFixedTreeWorkbench();updateFixedTreeWorkbench();return;}fixedTreeFile_.reset();updateFixedTreeWorkbench();};
    connect(fixedTreeRows_,&QTableWidget::itemSelectionChanged,this,rowChanged);
    connect(fixedTreeRows_,&QTableWidget::currentCellChanged,this,[rowChanged](int,int,int,int){rowChanged();});
    connect(fixedTreeRun_,&QPushButton::clicked,this,[this]{if(!fixedTreeRun_->isEnabled())return;fixedTreeParents_.clear();gitdock::v1::CommitTreeQuery q;q.set_tree_id(fixedTreeTree_);q.set_oid(fixedTreeVersion());submitFixedTreePage(q);});
    connect(fixedTreeParent_,&QPushButton::clicked,this,[this]{if(!fixedTreeParent_->isEnabled()||fixedTreeParents_.isEmpty())return;const auto q=fixedTreeParents_.takeLast();submitFixedTreePage(q);});
    auto pageMove=[this](bool next){if(!fixedTreePageCurrent()||fixedTreeResult_->missing_directory())return;auto q=fixedWorkbenchQuery(*fixedTreeResult_);if(next){if(q.offset()+100>=fixedTreeResult_->total())return;q.set_offset(q.offset()+100);}else{if(!q.offset())return;q.set_offset(q.offset()-100);}submitFixedTreePage(q);};
    connect(fixedTreePrev_,&QPushButton::clicked,this,[pageMove]{pageMove(false);});connect(fixedTreeNext_,&QPushButton::clicked,this,[pageMove]{pageMove(true);});
    connect(fixedTreeOpen_,&QPushButton::clicked,this,[this]{
        auto *entry=fixedTreeSelected();if(!entry)return;
        if(entry->mode()==0040000){gitdock::v1::CommitTreeQuery q;q.set_tree_id(fixedTreeTree_);q.set_oid(fixedTreeVersion());q.set_directory(entry->path_key());q.set_expected_directory_oid(entry->oid());fixedTreeParents_.append(fixedWorkbenchQuery(*fixedTreeResult_));submitFixedTreePage(q);}
        else if(entry->mode()==0100644||entry->mode()==0100755)submitFixedTreeFile();
    });
    connect(fixedTreeCopy_,&QPushButton::clicked,this,[this]{const auto *e=fixedTreeSelected();if(!e)return;const auto raw=QByteArray::fromStdString(e->path_key());const auto path=QString::fromUtf8(raw);if(path.toUtf8()!=raw||std::any_of(path.begin(),path.end(),[](QChar c){return !c.isPrint();}))return;QApplication::clipboard()->setText(path);});
    connect(fixedTreeClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=fixedTreeWorkbenchPage_&&!fixedTreeTree_.empty())retireFixedTreeWorkbench(true);updateFixedTreeWorkbench();});
    updateFixedTreeWorkbench();
}
void MainWindow::openFixedTreeWorkbench(){
    if(!fixedTreeWorkbenchEntry_->isEnabled()||pages_->currentWidget()!=historyPage_)return;
    retireFixedTreeWorkbench(true);fixedTreeRepo_=repo_.repo_id();fixedTreeTree_=repo_.tree_id();fixedTreeHead_=repo_.head_oid();fixedTreeFormat_=repo_.object_format();
    const auto selected=detailOid_;fixedTreeVersions_.append(selected);
    for(int row=0;row<model_.rowCount()&&fixedTreeVersions_.size()<100;++row)if(const auto *rev=model_.revision(row)){
        const auto id=qs(rev->oid());if(fixedWorkbenchOid(rev->oid(),fixedTreeFormat_)&&!fixedTreeVersions_.contains(id))fixedTreeVersions_.append(id);
    }
    {const QSignalBlocker b(fixedTreeVersion_);fixedTreeVersion_->clear();for(const auto &id:fixedTreeVersions_){fixedTreeVersion_->addItem(id,id);fixedTreeVersion_->setItemData(fixedTreeVersion_->count()-1,id,Qt::ToolTipRole);}fixedTreeVersion_->setCurrentIndex(0);}
    pages_->setCurrentWidget(fixedTreeWorkbenchPage_);updateFixedTreeWorkbench();
}
bool MainWindow::fixedTreeScope() const{
    return fixedTreeWorkbenchPage_&&pages_->currentWidget()==fixedTreeWorkbenchPage_&&hasRepo_&&handshaken_&&core_.ready()&&!fixedTreeTree_.empty()&&
        fixedTreeTree_==repo_.tree_id()&&fixedTreeRepo_==repo_.repo_id()&&fixedTreeHead_==repo_.head_oid()&&fixedTreeFormat_==repo_.object_format();
}
std::string MainWindow::fixedTreeVersion() const{
    if(!fixedTreeScope())return {};const auto selected=fixedTreeVersion_->currentData().toString();
    if(!fixedTreeVersions_.contains(selected)||selected!=fixedTreeVersion_->currentText()||!fixedWorkbenchOid(utf8(selected),fixedTreeFormat_))return {};
    return utf8(selected);
}
bool MainWindow::fixedTreeOwned() const{
    return fixedTreeSubmitted_&&active_&&!pending_&&active_->kind==Kind::FixedTreeWorkbench&&generation_==fixedTreeSubmitted_->generation()&&
        active_->request.SerializeAsString()==fixedTreeSubmitted_->SerializeAsString();
}
bool MainWindow::fixedTreeDraining() const{
    return fixedTreeDrain_&&active_&&!pending_&&active_->kind==Kind::FixedTreeWorkbench&&active_->request.SerializeAsString()==fixedTreeDrain_->SerializeAsString();
}
bool MainWindow::fixedTreePageCurrent() const{
    return fixedTreeScope()&&!active_&&!pending_&&!fixedTreeSubmitted_&&fixedTreeResult_&&fixedTreePageGeneration_==generation_&&
        fixedTreeResult_->tree_id()==fixedTreeTree_&&fixedTreeResult_->oid()==fixedTreeVersion();
}
const gitdock::v1::CommitTreeEntry *MainWindow::fixedTreeSelected() const{
    if(!fixedTreePageCurrent()||fixedTreeResult_->missing_directory())return nullptr;
    const int row=fixedTreeRows_->currentRow();const auto rows=fixedTreeRows_->selectionModel()->selectedRows();
    if(row<0||row>=fixedTreeResult_->entries_size()||rows.size()!=1||rows.first().row()!=row||fixedTreeRows_->isRowHidden(row))return nullptr;
    const auto &entry=fixedTreeResult_->entries(row);const auto *path=fixedTreeRows_->item(row,0),*oid=fixedTreeRows_->item(row,2);
    return path&&oid&&path->data(Qt::UserRole).toByteArray()==QByteArray::fromStdString(entry.path_key())&&oid->data(Qt::UserRole).toString()==qs(entry.oid())?&entry:nullptr;
}
void MainWindow::retireFixedTreeWorkbench(bool discard){
    if(!fixedTreeWorkbenchPage_)return;
    const bool own=fixedTreeOwned();if(own)fixedTreeDrain_=fixedTreeSubmitted_;
    ++fixedTreeEpoch_;fixedTreeSubmitted_.reset();fixedTreeResult_.reset();fixedTreeFile_.reset();fixedTreePageGeneration_=fixedTreeSubmittedEpoch_=0;fixedTreeParents_.clear();
    {const QSignalBlocker b(fixedTreeRows_);fixedTreeRows_->clearContents();fixedTreeRows_->setRowCount(0);}
    fixedTreeDetail_->clear();fixedTreeSummary_->setText(tr("尚未读取。"));fixedTreeStatus_->setText(tr("选择已变化；请明确读取固定提交。"));
    if(discard){fixedTreeTree_.clear();fixedTreeRepo_.clear();fixedTreeHead_.clear();fixedTreeFormat_.clear();fixedTreeVersions_.clear();const QSignalBlocker b(fixedTreeVersion_);fixedTreeVersion_->clear();}
    if(own){++generation_;cancelActive();}
}
void MainWindow::updateFixedTreeWorkbench(){
    if(!fixedTreeWorkbenchPage_)return;
    fixedTreeWorkbenchEntry_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready()&&pages_->currentWidget()==historyPage_&&fixedWorkbenchOid(utf8(detailOid_),repo_.object_format()));
    const bool scope=fixedTreeScope();if(!scope&&!fixedTreeTree_.empty())retireFixedTreeWorkbench(true);
    if(fixedTreeResult_&&fixedTreePageGeneration_!=generation_)retireFixedTreeWorkbench();
    const bool idle=scope&&!active_&&!pending_,current=fixedTreePageCurrent();const auto *e=fixedTreeSelected();
    fixedTreeVersion_->setEnabled(scope&&(idle||fixedTreeOwned()||fixedTreeDraining()));fixedTreeRun_->setEnabled(idle&&!fixedTreeVersion().empty());fixedTreeClose_->setEnabled(pages_->currentWidget()==fixedTreeWorkbenchPage_);
    fixedTreeParent_->setEnabled(idle&&!fixedTreeParents_.isEmpty());fixedTreeRows_->setEnabled(current);
    fixedTreePrev_->setEnabled(current&&!fixedTreeResult_->missing_directory()&&fixedTreeResult_->offset()>0);
    fixedTreeNext_->setEnabled(current&&!fixedTreeResult_->missing_directory()&&fixedTreeResult_->offset()+100<fixedTreeResult_->total());
    fixedTreeOpen_->setEnabled(e&&(e->mode()==0040000||e->mode()==0100644||e->mode()==0100755));
    fixedTreeOpen_->setText(e&&e->mode()==0040000?tr("查看目录"):tr("核对文件状态"));bool copy=false;
    if(e){const auto raw=QByteArray::fromStdString(e->path_key());const auto path=QString::fromUtf8(raw);copy=path.toUtf8()==raw&&std::all_of(path.begin(),path.end(),[](QChar c){return c.isPrint();});}fixedTreeCopy_->setEnabled(copy);
    fixedTreeDetail_->clear();
    if(current){
        QString detail=tr("固定提交：%1\n目录：%2\n目录对象：%3").arg(qs(fixedTreeResult_->oid()),qs(fixedTreeResult_->display_directory()),fixedTreeResult_->directory_oid().empty()?tr("由固定提交解析的根树"):qs(fixedTreeResult_->directory_oid()));
        if(e){detail+=tr("\n所选路径：%1\n对象：%2\n类型：%3").arg(qs(e->display_path()),qs(e->oid()),fixedWorkbenchType(e->mode()));
            if(fixedTreeFile_&&fixedTreeFile_->has_query()&&fixedTreeFile_->query().path_key()==e->path_key()&&fixedTreeFile_->blob_oid()==e->oid()){
                const auto &v=*fixedTreeFile_;QString state=v.status()=="missing_object"?tr("对象缺失，大小未知；未下载"):v.status()=="empty"?tr("实际空文件（0 字节）"):v.status()=="text"?tr("文本对象"):v.status()=="binary"?tr("二进制或非 UTF-8"):tr("超出读取预算");
                detail+=QStringLiteral("\n")+state;if(v.bytes_verified())detail+=tr("\n已核验 %1 字节").arg(v.byte_size());else if(v.status()=="limited")detail+=tr("\n本机对象元数据 %1 字节；正文未核验").arg(v.byte_size());
            }
        }fixedTreeDetail_->setPlainText(detail);
    }
}
void MainWindow::submitFixedTreePage(const gitdock::v1::CommitTreeQuery &q){
    if(!fixedTreeScope()||active_||pending_||q.tree_id()!=fixedTreeTree_||q.oid()!=fixedTreeVersion()||q.offset()%100||q.offset()>=10000||
       (q.directory().empty()?!q.expected_directory_oid().empty():!fixedWorkbenchOid(q.expected_directory_oid(),fixedTreeFormat_)))return;
    ++fixedTreeEpoch_;fixedTreeResult_.reset();fixedTreeFile_.reset();fixedTreePageGeneration_=0;
    {const QSignalBlocker b(fixedTreeRows_);fixedTreeRows_->clearContents();fixedTreeRows_->setRowCount(0);}
    fixedTreeDetail_->clear();fixedTreeSummary_->setText(tr("正在核对固定提交目录…"));
    gitdock::v1::Request r;*r.mutable_commit_tree()=q;r.set_request_id(id_+1);r.set_generation(generation_+1);
    fixedTreeSubmitted_=r;fixedTreeSubmittedEpoch_=fixedTreeEpoch_;fixedTreeStatus_->setText(tr("正在读取实际历史对象；可更换版本，旧结果将失效。"));
    queue({Kind::FixedTreeWorkbench,std::move(r)});
}
void MainWindow::submitFixedTreeFile(){
    const auto *e=fixedTreeSelected();if(!e||(e->mode()!=0100644&&e->mode()!=0100755))return;
    gitdock::v1::Request r;auto *q=r.mutable_commit_line_scope();q->set_tree_id(fixedTreeTree_);q->set_oid(fixedTreeVersion());q->set_path_key(e->path_key());q->set_expected_blob_oid(e->oid());
    ++fixedTreeEpoch_;fixedTreeFile_.reset();r.set_request_id(id_+1);r.set_generation(generation_+1);fixedTreeSubmitted_=r;fixedTreeSubmittedEpoch_=fixedTreeEpoch_;fixedTreePageGeneration_=r.generation();fixedTreeStatus_->setText(tr("正在核对实际所选文件；不读取工作区，也不下载。"));queue({Kind::FixedTreeWorkbench,std::move(r)});
}
void MainWindow::completeFixedTreeWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(fixedTreeDrain_&&job.request.SerializeAsString()==fixedTreeDrain_->SerializeAsString()){fixedTreeDrain_.reset();updateFixedTreeWorkbench();return;}
    if(!fixedTreeSubmitted_||job.request.SerializeAsString()!=fixedTreeSubmitted_->SerializeAsString())return;
    const auto request=*fixedTreeSubmitted_;fixedTreeSubmitted_.reset();
    auto refuse=[this](const QString &message){retireFixedTreeWorkbench();fixedTreeStatus_->setText(message);updateFixedTreeWorkbench();};
    if(!current||!fixedTreeScope()||request.generation()!=generation_||request.generation()!=r.generation()||request.request_id()!=r.request_id()||fixedTreeSubmittedEpoch_!=fixedTreeEpoch_){refuse(tr("旧读取已失效；请明确读取当前选择。"));return;}
    if(request.has_commit_tree()){
        const auto &q=request.commit_tree();if(q.oid()!=fixedTreeVersion()||!r.has_commit_tree()||!fixedWorkbenchPageShape(r.commit_tree(),q,fixedTreeFormat_)){refuse(tr("未核验固定目录结果；请重新读取，不显示为空目录。"));return;}
        fixedTreeResult_=r.commit_tree();fixedTreePageGeneration_=generation_;const auto &page=*fixedTreeResult_;
        {const QSignalBlocker b(fixedTreeRows_);fixedTreeRows_->setRowCount(page.entries_size());
            for(int i=0;i<page.entries_size();++i){const auto &e=page.entries(i);auto *path=new QTableWidgetItem(qs(e.display_path()));path->setData(Qt::UserRole,QByteArray::fromStdString(e.path_key()));path->setToolTip(QStringLiteral("<qt>%1</qt>").arg(path->text().toHtmlEscaped()));fixedTreeRows_->setItem(i,0,path);fixedTreeRows_->setItem(i,1,new QTableWidgetItem(fixedWorkbenchType(e.mode())));auto *oid=new QTableWidgetItem(qs(e.oid()));oid->setData(Qt::UserRole,qs(e.oid()));oid->setToolTip(oid->text());fixedTreeRows_->setItem(i,2,oid);}
            fixedTreeRows_->clearSelection();fixedTreeRows_->setCurrentCell(-1,-1);
        }
        fixedTreeSummary_->setText(page.missing_directory()?tr("父树记录的目录对象缺失，条目数未知。"):tr("%1–%2 / %3 项（固定目录分页）。").arg(page.total()?page.offset()+1:0).arg(page.offset()+page.entries_size()).arg(page.total()));
        fixedTreeStatus_->setText(tr("仅显示经核验的固定历史条目；链接与子模块不读取。"));
    }else if(request.has_commit_line_scope()){
        const auto &q=request.commit_line_scope();const auto *e=fixedTreeSelected();
        if(!e||q.oid()!=fixedTreeVersion()||q.path_key()!=e->path_key()||q.expected_blob_oid()!=e->oid()||!r.has_commit_line_scope()||!fixedWorkbenchFileShape(r.commit_line_scope(),q,e->mode(),repo_.shallow())){refuse(tr("所选文件状态未核验；未显示旧结果。"));return;}
        fixedTreeFile_=r.commit_line_scope();fixedTreeStatus_->setText(tr("已核对所选历史文件元数据，不展示正文。"));
    }else{refuse(tr("未知读取类型；未显示结果。"));return;}
    updateFixedTreeWorkbench();
}
