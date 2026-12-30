// GD080: immutable commit metadata, not a cryptographic verifier.
namespace {
// Native delegate size hints can round wrapped lines short on macOS.
// Reserve the actual styled text rectangle height after measuring every cell.
void fitCommitSignatureRows(QTableWidget *rows){
    rows->resizeRowsToContents();
    for(int row=0;row<rows->rowCount();++row){
        const int base=rows->rowHeight(row);int extra=0;
        for(int col=0;col<rows->columnCount();++col){
            auto *cell=rows->item(row,col);if(!cell)continue;
            const auto rect=rows->visualItemRect(cell);if(!rect.isValid())continue;
            QStyleOptionViewItem opt;opt.initFrom(rows);opt.rect=rect;opt.widget=rows;
            opt.font=rows->font();opt.fontMetrics=rows->fontMetrics();opt.index=rows->model()->index(row,col);
            opt.text=cell->text();opt.features=QStyleOptionViewItem::HasDisplay|QStyleOptionViewItem::WrapText;opt.textElideMode=Qt::ElideNone;
            const auto area=rows->style()->subElementRect(QStyle::SE_ItemViewItemText,&opt,rows);
            if(area.width()<=0)continue;
            QTextLayout layout(opt.text,opt.font);QTextOption option;option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);layout.setTextOption(option);
            layout.beginLayout();qreal height=0;
            while(true){auto line=layout.createLine();if(!line.isValid())break;line.setLineWidth(area.width());height+=line.height();}
            layout.endLayout();
            extra=std::max(extra,int(height)+2-area.height());
        }
        if(extra>0)rows->setRowHeight(row,base+extra);
    }
    int total=0;for(int row=0;row<rows->rowCount();++row)total+=rows->rowHeight(row);
    const int needed=rows->rowCount()?std::max(rows->horizontalHeader()->height(),rows->horizontalHeader()->sizeHint().height())+total+2*rows->frameWidth()+rows->horizontalScrollBar()->sizeHint().height()+2:0;
    if(rows->minimumHeight()!=needed)rows->setMinimumHeight(needed);
}
}
bool MainWindow::commitSignatureOidValid(const QString &oid) const{
    const int size=repo_.object_format()=="sha256"?64:repo_.object_format()=="sha1"?40:0;
    return size>0&&oid.size()==size&&std::all_of(oid.cbegin(),oid.cend(),[](QChar c){return (c>='0'&&c<='9')||(c>='a'&&c<='f');})&&oid!=QString(size,QChar('0'));
}
void MainWindow::buildCommitSignatureWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("提交签名校验 · 元数据"),QStringLiteral("verify-commit · 不执行验证"));commitSignaturePage_=f.page;f.page->setObjectName("commitSignatureWorkbench");f.page->setAccessibleName(tr("提交签名元数据"));
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,6,6,6);pane->setSpacing(4);}
    f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.page->setStyleSheet(QStringLiteral("QWidget#commitSignatureWorkbench QLabel#section {font-size:15px;} QWidget#commitSignatureWorkbench QLabel#info, QWidget#commitSignatureWorkbench QLabel#commitSignatureStatus {padding:3px 4px;} QWidget#commitSignatureWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;} QWidget#commitSignatureWorkbench QPushButton {padding:4px 8px;} QWidget#commitSignatureWorkbench QLineEdit {padding:3px 6px;} QWidget#commitSignatureWorkbench QHeaderView::section {padding:3px 4px;} QWidget#commitSignatureWorkbench QTableView::item {padding:2px 4px;}"));
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({420,500});
    auto oidFont=QFontDatabase::systemFont(QFontDatabase::FixedFont);oidFont.setPixelSize(13);
    f.conditions->addWidget(label(tr("待核对提交"),"section"));commitSignatureOid_=new QLineEdit;commitSignatureOid_->setObjectName("commitSignatureOid");commitSignatureOid_->setAccessibleName(tr("完整提交对象标识"));commitSignatureOid_->setPlaceholderText(tr("完整提交对象标识"));commitSignatureOid_->setFont(oidFont);commitSignatureOid_->setMinimumWidth(0);commitSignatureOid_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);commitSignatureOid_->setMaxLength(128);f.conditions->addWidget(commitSignatureOid_);
    f.conditions->addWidget(label(tr("读取选定提交自身的签名封装。不会启动验证程序、读取公钥或信任库，不会下载密钥。"),"info"));
    commitSignatureStatus_=label(tr("尚未读取选定提交。"),"info");commitSignatureStatus_->setTextFormat(Qt::PlainText);commitSignatureStatus_->setWordWrap(true);commitSignatureStatus_->setObjectName("commitSignatureStatus");f.conditions->addWidget(commitSignatureStatus_);f.conditions->addStretch();
    f.results->addWidget(label(tr("实际元数据与未验证条件"),"section"));
    commitSignatureRows_=new QTableWidget(0,3,f.results->parentWidget());commitSignatureRows_->setObjectName("commitSignatureRows");commitSignatureRows_->setHorizontalHeaderLabels({tr("核对项"),tr("观察值"),tr("结论")});commitSignatureRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);commitSignatureRows_->setSelectionMode(QAbstractItemView::NoSelection);commitSignatureRows_->verticalHeader()->hide();commitSignatureRows_->setWordWrap(true);commitSignatureRows_->setTextElideMode(Qt::ElideNone);commitSignatureRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);commitSignatureRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);commitSignatureRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::ResizeToContents);commitSignatureRows_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);commitSignatureRows_->ensurePolished();commitSignatureRows_->horizontalHeader()->ensurePolished();f.results->addWidget(commitSignatureRows_,1);
    commitSignatureCopy_=button(tr("复制完整提交标识"));commitSignatureCopy_->setObjectName("commitSignatureCopy");f.resultActions->addWidget(commitSignatureCopy_);f.resultActions->addStretch();
    auto *command=commandPreviewLabel(tr("仅读取对象元数据 · 不运行 git verify-commit"),"commitSignatureCommand");command->setWordWrap(false);
    auto *commandScroll=commandPreviewPane(command,"commitSignatureCommandScroll");f.actions->addWidget(commandScroll,1);commandScroll->ensurePolished();command->ensurePolished();commandScroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);
    commandScroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+commandScroll->horizontalScrollBar()->sizeHint().height()+2);
    commitSignatureClose_=button(tr("返回历史"));commitSignatureClose_->setObjectName("commitSignatureClose");f.actions->addWidget(commitSignatureClose_);
    commitSignatureRun_=button(tr("重新读取元数据"),true);commitSignatureRun_->setObjectName("commitSignatureRun");f.actions->addWidget(commitSignatureRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,commitSignatureNav_,pages_,f.page);
    connect(commitSignatureOid_,&QLineEdit::textChanged,this,[this]{const auto text=commitSignatureOid_->text();const bool exact=commitSignatureOidValid(text);commitSignatureOid_->setAccessibleDescription(exact?text:QString{});commitSignatureOid_->setToolTip(exact?QStringLiteral("<qt>")+text.toHtmlEscaped()+QStringLiteral("</qt>"):QString{});invalidateCommitSignatureWorkbench();updateCommitSignatureWorkbench();});
    connect(commitSignatureRows_->horizontalHeader(),&QHeaderView::sectionResized,commitSignatureRows_,[rows=commitSignatureRows_]{QTimer::singleShot(0,rows,[rows]{fitCommitSignatureRows(rows);});});
    connect(commitSignatureRun_,&QPushButton::clicked,this,&MainWindow::submitCommitSignatureWorkbench);
    connect(commitSignatureClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(commitSignatureCopy_,&QPushButton::clicked,this,[this]{if(commitSignatureCurrent())QApplication::clipboard()->setText(qs(commitSignatureResult_->oid()));});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==commitSignaturePage_;if(commitSignatureVisible_&&!now)invalidateCommitSignatureWorkbench();commitSignatureVisible_=now;updateCommitSignatureWorkbench();});
    updateCommitSignatureWorkbench();
}
void MainWindow::openCommitSignatureWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==commitSignaturePage_)return;
    leavePreview();invalidateCommitSignatureWorkbench();commitSignatureTree_=repo_.tree_id();commitSignatureRepo_=repo_.repo_id();commitSignatureHead_=repo_.head_oid();
    commitSignatureOid_->clear();pages_->setCurrentWidget(commitSignaturePage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(commitSignatureNav_,0,6);updateCommitSignatureWorkbench();
}
void MainWindow::invalidateCommitSignatureWorkbench(){
    if(!commitSignaturePage_)return;
    const bool own=commitSignaturePending_&&active_&&!pending_&&active_->kind==Kind::CommitSignatureWorkbench&&active_->request.request_id()==commitSignatureRequest_&&active_->request.generation()==commitSignatureGeneration_&&generation_==commitSignatureGeneration_&&active_->request.signature_metadata().tree_id()==commitSignatureTree_&&active_->request.signature_metadata().oid()==commitSignatureSelected_;
    ++commitSignatureEpoch_;commitSignaturePending_=false;commitSignatureResult_.reset();commitSignatureSubmittedEpoch_=commitSignatureGeneration_=commitSignatureRequest_=0;commitSignatureSelected_.clear();
    commitSignatureRows_->setRowCount(0);commitSignatureRows_->setMinimumHeight(0);commitSignatureStatus_->setText(tr("尚无当前选定提交的观察；需要明确读取。"));
    if(own){++generation_;cancelActive();}
}
bool MainWindow::commitSignatureCurrent() const{
    return commitSignaturePage_&&hasRepo_&&handshaken_&&core_.ready()&&!active_&&!pending_&&!commitSignaturePending_&&pages_->currentWidget()==commitSignaturePage_&&commitSignatureTree_==repo_.tree_id()&&commitSignatureRepo_==repo_.repo_id()&&commitSignatureHead_==repo_.head_oid()&&commitSignatureResult_&&commitSignatureResult_->tree_id()==commitSignatureTree_&&commitSignatureResult_->oid()==commitSignatureSelected_&&commitSignatureSelected_==utf8(commitSignatureOid_->text())&&commitSignatureOidValid(commitSignatureOid_->text())&&commitSignatureGeneration_==generation_&&commitSignatureSubmittedEpoch_==commitSignatureEpoch_;
}
void MainWindow::updateCommitSignatureWorkbench(){
    if(!commitSignaturePage_)return;
    const bool visible=pages_->currentWidget()==commitSignaturePage_,scope=visible&&hasRepo_&&handshaken_&&core_.ready()&&!commitSignatureTree_.empty()&&commitSignatureTree_==repo_.tree_id()&&commitSignatureRepo_==repo_.repo_id()&&commitSignatureHead_==repo_.head_oid();
    if((commitSignaturePending_||commitSignatureResult_)&&(!scope||commitSignatureGeneration_!=generation_||commitSignatureSubmittedEpoch_!=commitSignatureEpoch_||commitSignatureSelected_!=utf8(commitSignatureOid_->text())))invalidateCommitSignatureWorkbench();
    commitSignatureNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());commitSignatureOid_->setEnabled(scope);commitSignatureRun_->setEnabled(scope&&!active_&&!pending_&&commitSignatureOidValid(commitSignatureOid_->text()));commitSignatureCopy_->setEnabled(commitSignatureCurrent());commitSignatureClose_->setEnabled(visible);
    if(visible&&!scope)commitSignatureStatus_->setText(tr("仓库上下文已变化；返回历史后重新打开。"));
    if(visible&&!active_&&!pending_)setStatus(commitSignatureStatus_->text());
}
void MainWindow::submitCommitSignatureWorkbench(){
    updateCommitSignatureWorkbench();if(!commitSignatureRun_->isEnabled())return;invalidateCommitSignatureWorkbench();
    commitSignatureSelected_=utf8(commitSignatureOid_->text());commitSignaturePending_=true;commitSignatureGeneration_=generation_+1;commitSignatureRequest_=id_+1;commitSignatureSubmittedEpoch_=commitSignatureEpoch_;commitSignatureStatus_->setText(tr("正在读取选定对象的签名元数据。"));
    gitdock::v1::Request r;auto *q=r.mutable_signature_metadata();q->set_tree_id(commitSignatureTree_);q->set_oid(commitSignatureSelected_);queue({Kind::CommitSignatureWorkbench,std::move(r)});
}
void MainWindow::completeCommitSignatureWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!commitSignaturePending_||job.request.request_id()!=commitSignatureRequest_||job.request.generation()!=commitSignatureGeneration_)return;
    const auto &q=job.request.signature_metadata();
    if(!current||!r.has_signature_metadata()||!hasRepo_||pages_->currentWidget()!=commitSignaturePage_||commitSignatureSubmittedEpoch_!=commitSignatureEpoch_||commitSignatureGeneration_!=generation_||commitSignatureTree_!=repo_.tree_id()||commitSignatureRepo_!=repo_.repo_id()||commitSignatureHead_!=repo_.head_oid()||!commitSignatureOidValid(commitSignatureOid_->text())||q.tree_id()!=commitSignatureTree_||q.oid()!=commitSignatureSelected_||q.oid()!=utf8(commitSignatureOid_->text())){
        invalidateCommitSignatureWorkbench();commitSignatureStatus_->setText(tr("观察未完成或已过期；没有签名校验结果。"));updateCommitSignatureWorkbench();return;
    }
    const auto &v=r.signature_metadata();const auto state=actualSignatureState(v);
    if(!state||v.tree_id()!=q.tree_id()||v.oid()!=q.oid()||v.object_type()!="commit"||!v.target_oid().empty()||!v.target_type().empty()){
        invalidateCommitSignatureWorkbench();commitSignatureStatus_->setText(tr("回应不一致或不是提交对象；没有签名校验结果。"));updateCommitSignatureWorkbench();return;
    }
    commitSignaturePending_=false;commitSignatureResult_=v;const bool absent=v.verification_state()=="unsigned";
    const QStringList names={tr("对象内容"),tr("签名封装"),tr("签名人 / 公钥"),tr("验证程序"),tr("有效性 / 信任")};
    const QStringList values={tr("完整对象哈希吻合"),*state,absent?tr("无签名，不适用"):tr("未读取，未知"),tr("未执行"),absent?tr("无签名，不适用"):tr("未验证，未知")};
    const QStringList conclusions={tr("已核对"),absent?tr("无签名"):tr("仅元数据"),tr("未判定"),tr("无程序结果"),tr("未判定")};
    commitSignatureRows_->setRowCount(names.size());for(int i=0;i<names.size();++i){for(int c=0;c<3;++c){auto *cell=new QTableWidgetItem(c==0?names.at(i):c==1?values.at(i):conclusions.at(i));cell->setToolTip(cell->text().toHtmlEscaped());commitSignatureRows_->setItem(i,c,cell);}}fitCommitSignatureRows(commitSignatureRows_);QTimer::singleShot(0,commitSignatureRows_,[rows=commitSignatureRows_]{fitCommitSignatureRows(rows);});
    commitSignatureStatus_->setText(tr("已核对所选提交对象；签名密码学验证未执行，身份信任未判定。"));updateCommitSignatureWorkbench();
}
