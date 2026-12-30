// GD061/062: real persistent shell, exact immutable metadata before any blame.
// Existing quick dialogs continue to own their original routes.
namespace {
bool sameLineRequest(const gitdock::v1::Request &a,const gitdock::v1::Request &b){
    return (a.has_commit_line_scope()&&b.has_commit_line_scope()&&a.commit_line_scope().SerializeAsString()==b.commit_line_scope().SerializeAsString())||
        (a.has_commit_blame()&&b.has_commit_blame()&&a.commit_blame().SerializeAsString()==b.commit_blame().SerializeAsString());
}
}
void MainWindow::buildLineAttributionPage(){
    auto *page=new QWidget;lineAttributionPage_=page;page->setObjectName("lineAttributionPage");auto *outer=column(page,12);
    lineHeading_=label({}, "section");outer->addWidget(lineHeading_);
    auto *scope=new QGridLayout;outer->addLayout(scope);scope->setColumnStretch(1,2);scope->setColumnStretch(3,3);
    lineOid_=new QLineEdit;lineOid_->setObjectName("lineAttributionOid");lineOid_->setPlaceholderText(tr("完整提交 ID"));scope->addWidget(label(tr("固定版本")),0,0);scope->addWidget(lineOid_,0,1);
    linePath_=new QLineEdit;linePath_->setObjectName("lineAttributionPath");linePath_->setPlaceholderText(tr("提交中的精确相对路径"));scope->addWidget(label(tr("文件路径")),0,2);scope->addWidget(linePath_,0,3);
    lineScopeRun_=button(tr("读取文件范围"));lineScopeRun_->setObjectName("lineAttributionScopeRun");scope->addWidget(lineScopeRun_,0,4);
    auto *ranges=new QHBoxLayout;scope->addLayout(ranges,1,0,1,5);
    lineStart_=new QSpinBox;lineEnd_=new QSpinBox;for(auto *b:{lineStart_,lineEnd_}){b->setRange(1,65536);b->setValue(1);b->setKeyboardTracking(true);}
    lineStart_->setObjectName("lineAttributionStart");lineEnd_->setObjectName("lineAttributionEnd");
    ranges->addWidget(label(tr("起始行")));ranges->addWidget(lineStart_);ranges->addWidget(label(tr("结束行")));ranges->addWidget(lineEnd_);
    lineWhitespace_=new QCheckBox(tr("忽略空白"));lineWhitespace_->setObjectName("lineAttributionWhitespace");ranges->addWidget(lineWhitespace_);ranges->addStretch();
    lineBlameRun_=button(tr("读取行归属"),true);lineBlameRun_->setObjectName("lineAttributionRun");ranges->addWidget(lineBlameRun_);
    lineMetadata_=label({}, "info");lineMetadata_->setObjectName("lineAttributionMetadata");lineMetadata_->setTextFormat(Qt::PlainText);outer->addWidget(lineMetadata_);
    lineState_=label({}, "info");lineState_->setObjectName("lineAttributionStatus");lineState_->setTextFormat(Qt::PlainText);outer->addWidget(lineState_);
    auto *split=new QSplitter(Qt::Horizontal,page);split->setChildrenCollapsible(false);outer->addWidget(split,1);
    auto makeTable=[&](QWidget *host,const QString &name,const QStringList &headers){
        auto *t=new QTableWidget(0,headers.size(),host);t->setObjectName(name);t->setHorizontalHeaderLabels(headers);t->setEditTriggers(QAbstractItemView::NoEditTriggers);
        t->setSelectionBehavior(QAbstractItemView::SelectRows);t->setSelectionMode(QAbstractItemView::SingleSelection);t->verticalHeader()->hide();
        t->verticalHeader()->setSectionResizeMode(QHeaderView::Fixed);t->verticalHeader()->setMinimumSectionSize(1);t->setShowGrid(false);
        t->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);t->horizontalHeader()->setFixedHeight(std::max(32,page->fontMetrics().height()+14));t->setMinimumWidth(95);return t;};
    lineOriginsPane_=new QWidget(split);auto *left=column(lineOriginsPane_,4);left->addWidget(label(tr("逐行来源"),"section"));
    lineOrigins_=makeTable(lineOriginsPane_,"lineAttributionOrigins",{tr("当前行"),tr("作者"),tr("完整提交")});lineOrigins_->setColumnWidth(0,72);lineOrigins_->setColumnHidden(2,true);lineOrigins_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);lineOrigins_->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);left->addWidget(lineOrigins_,1);split->addWidget(lineOriginsPane_);
    auto *center=new QWidget(split);auto *cl=column(center,4);cl->addWidget(label(tr("固定历史原文"),"section"));
    lineSource_=makeTable(center,"lineAttributionSource",{tr("行号"),tr("原文"),tr("来源提交")});lineSource_->setColumnWidth(0,64);lineSource_->setColumnWidth(2,230);lineSource_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);cl->addWidget(lineSource_,1);split->addWidget(center);
    auto *right=new QWidget(split);auto *rl=column(right,4);lineSelected_=label(tr("所选行 · 来源详情"),"section");lineSelected_->setTextFormat(Qt::PlainText);rl->addWidget(lineSelected_);
    lineProvenance_=new QPlainTextEdit;lineProvenance_->setObjectName("lineAttributionProvenance");lineProvenance_->setReadOnly(true);lineProvenance_->setLineWrapMode(QPlainTextEdit::WidgetWidth);lineProvenance_->setMinimumWidth(140);rl->addWidget(lineProvenance_,1);split->addWidget(right);split->setStretchFactor(0,2);split->setStretchFactor(1,5);split->setStretchFactor(2,3);split->setSizes({220,540,300});
    auto *footer=new QHBoxLayout;outer->addLayout(footer);
    lineClose_=button(tr("返回历史"));lineClose_->setObjectName("lineAttributionClose");footer->addWidget(lineClose_);
    lineMode_=button(tr("切换行注释"));lineMode_->setObjectName("lineAttributionMode");footer->addWidget(lineMode_);
    linePrevious_=button(tr("追溯上一个版本"));linePrevious_->setObjectName("lineAttributionPrevious");footer->addWidget(linePrevious_);
    lineReturn_=button(tr("返回原选区"));lineReturn_->setObjectName("lineAttributionReturn");footer->addWidget(lineReturn_);
    footer->addStretch();lineOpen_=button(tr("查看来源提交"),true);lineOpen_->setObjectName("lineAttributionOpen");footer->addWidget(lineOpen_);
    pages_->addWidget(page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,lineAttributionNav_,pages_,lineAttributionPage_);
    for(auto *edit:{lineOid_,linePath_})connect(edit,&QLineEdit::textChanged,this,[this]{invalidateLineAttribution(true);updateLineAttributionPage();});
    for(auto *spin:{lineStart_,lineEnd_}){
        connect(spin,&QSpinBox::valueChanged,this,[this](int){invalidateLineAttribution(false);updateLineAttributionPage();});
        connect(spin,&QSpinBox::textChanged,this,[this,spin](const QString &){if(!spin->hasAcceptableInput())invalidateLineAttribution(false);updateLineAttributionPage();});
    }
    connect(lineWhitespace_,&QCheckBox::toggled,this,[this]{invalidateLineAttribution(false);updateLineAttributionPage();});
    connect(lineScopeRun_,&QPushButton::clicked,this,[this]{submitLineAttribution(true);});
    connect(lineBlameRun_,&QPushButton::clicked,this,[this]{submitLineAttribution(false);});
    connect(lineClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(lineMode_,&QPushButton::clicked,this,[this]{if(!lineAttributionCurrent()||linePreviousVisible_)return;lineAnnotated_=!lineAnnotated_;updateLineAttributionMode();selectLineAttribution(lineSelectedRow_);});
    connect(lineSource_,&QTableWidget::itemSelectionChanged,this,[this]{if(!lineSyncing_&&!linePreviousVisible_)selectLineAttribution(lineSource_->selectedItems().isEmpty()?-1:lineSource_->currentRow());});
    connect(lineOrigins_,&QTableWidget::itemSelectionChanged,this,[this]{if(lineSyncing_||lineAnnotated_||linePreviousVisible_)return;const int row=lineOrigins_->currentRow();selectLineAttribution(!lineAttributionCurrent()||lineOrigins_->selectedItems().isEmpty()||row<0||row>=lineBlame_->blocks_size()?-1:(lineSelectedRow_>=0&&lineSelectedRow_<lineBlocks_.size()&&lineBlocks_[lineSelectedRow_]==row?lineSelectedRow_:int(lineBlame_->blocks(row).first_line()-lineBlame_->start_line())));});
    connect(lineSource_->verticalScrollBar(),&QScrollBar::valueChanged,this,[this](int n){if(!lineAnnotated_&&!linePreviousVisible_){QSignalBlocker b(lineOrigins_->verticalScrollBar());lineOrigins_->verticalScrollBar()->setValue(n);}});
    connect(lineOrigins_->verticalScrollBar(),&QScrollBar::valueChanged,this,[this](int n){if(!lineAnnotated_&&!linePreviousVisible_){QSignalBlocker b(lineSource_->verticalScrollBar());lineSource_->verticalScrollBar()->setValue(n);}});
    connect(linePrevious_,&QPushButton::clicked,this,[this]{
        if(!lineAttributionCurrent()||lineSelectedRow_<0||lineSelectedRow_>=lineBlocks_.size()||lineSource_->selectedItems().isEmpty()||lineSource_->currentRow()!=lineSelectedRow_)return;
        const auto &b=lineBlame_->blocks(lineBlocks_[lineSelectedRow_]);if(!b.has_previous())return;const auto &p=b.previous();
        linePreviousVisible_=true;QStringList text{tr("固定父提交：%1").arg(qs(p.oid())),tr("来源路径：%1").arg(qs(p.display_path())),tr("邻近锚点：%1（并非精确逐行对应）").arg(p.anchor_line()),QString{}};
        for(const auto &l:p.lines())text<<QStringLiteral("%1 | %2").arg(l.line()).arg(qs(l.text()));
        lineProvenance_->setPlainText(text.join('\n'));lineSelected_->setText(tr("上一个版本 · 保留原选区"));updateLineAttributionPage();
    });
    connect(lineReturn_,&QPushButton::clicked,this,[this]{if(!lineAttributionCurrent()||!linePreviousVisible_)return;linePreviousVisible_=false;selectLineAttribution(lineSelectedRow_);});
    connect(lineOpen_,&QPushButton::clicked,this,[this]{if(!lineAttributionCurrent()||linePreviousVisible_||lineSelectedRow_<0||lineSelectedRow_>=lineBlocks_.size()||lineSource_->selectedItems().isEmpty()||lineSource_->currentRow()!=lineSelectedRow_)return;const auto id=qs(lineBlame_->blocks(lineBlocks_[lineSelectedRow_]).origin_oid());pages_->setCurrentWidget(historyPage_);setCommitFilesFocus(false);openListedDetail(id);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==lineAttributionPage_;const bool leaving=lineAttributionVisible_&&!now;lineAttributionVisible_=now;if(leaving)invalidateLineAttribution(true);updateLineAttributionPage();});
    updateLineAttributionMode();updateLineAttributionPage();
}
void MainWindow::openLineAttributionPage(){
    if(!hasRepo_||active_||!lineAttributionPage_||pages_->currentWidget()==lineAttributionPage_)return;
    leavePreview();invalidateLineAttribution(true);{QSignalBlocker b(lineOid_),c(linePath_);lineOid_->setText(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_);linePath_->clear();}
    lineAnnotated_=false;pages_->setCurrentWidget(lineAttributionPage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(lineAttributionNav_,0,6);updateLineAttributionMode();updateLineAttributionPage();
}
std::optional<gitdock::v1::CommitLineScopeQuery> MainWindow::lineScopeQuery()const{
    if(!hasRepo_||!lineOid_||!linePath_)return std::nullopt;
    auto oid=utf8(lineOid_->text()),path=utf8(linePath_->text());if(!queryPageOid(oid,repo_.object_format())||path.empty()||path.size()>4096||path.find('\0')!=std::string::npos)return std::nullopt;
    gitdock::v1::CommitLineScopeQuery q;q.set_tree_id(repo_.tree_id());q.set_oid(oid);q.set_path_key(path);return q;
}
bool MainWindow::lineScopeCurrent()const{
    const auto q=lineScopeQuery();return q&&lineScope_&&pages_->currentWidget()==lineAttributionPage_&&generation_==lineAttributionGeneration_&&lineScope_->has_query()&&q->SerializeAsString()==lineScope_->query().SerializeAsString();
}
std::optional<gitdock::v1::CommitBlameQuery> MainWindow::lineBlameQuery()const{
    if(!lineScopeCurrent()||lineScope_->status()!="text"||!lineScope_->history_not_shallow()||!lineStart_->hasAcceptableInput()||!lineEnd_->hasAcceptableInput())return std::nullopt;
    const int a=lineStart_->value(),b=lineEnd_->value();if(a<1||b<a||uint32_t(b)>lineScope_->total_lines()||b-a>=101)return std::nullopt;
    gitdock::v1::CommitBlameQuery q;q.set_tree_id(lineScope_->query().tree_id());q.set_oid(lineScope_->query().oid());q.set_path_key(lineScope_->query().path_key());q.set_start_line(a);q.set_end_line(b);q.set_ignore_whitespace(lineWhitespace_->isChecked());return q;
}
bool MainWindow::lineAttributionCurrent()const{
    const auto q=lineBlameQuery();return q&&lineBlame_&&!active_&&!pending_&&!linePending_&&lineBlame_->tree_id()==q->tree_id()&&lineBlame_->oid()==q->oid()&&lineBlame_->path_key()==q->path_key()&&lineBlame_->start_line()==q->start_line()&&lineBlame_->end_line()==q->end_line()&&lineBlame_->ignore_whitespace()==q->ignore_whitespace();
}
void MainWindow::invalidateLineAttribution(bool scope){
    if(!lineAttributionPage_)return;
    // Range edits don't retire the independently verified immutable metadata.
    // A metadata request is only retired by a version/path edit or leaving.
    const bool retire=linePending_&&(scope||linePending_->has_commit_blame());
    const bool own=retire&&active_&&!pending_&&active_->request.generation()==lineAttributionGeneration_&&generation_==lineAttributionGeneration_&&sameLineRequest(active_->request,*linePending_);
    if(retire)linePending_.reset();
    if(own){++generation_;lineAttributionGeneration_=generation_;cancelActive();}
    if(scope){lineScope_.reset();lineAttributionGeneration_=0;lineMetadata_->setText(tr("尚未读取固定文件范围"));}
    lineBlame_.reset();lineBlocks_.clear();linePreviousVisible_=false;lineSelectedRow_=-1;
    {QSignalBlocker a(lineSource_),b(lineOrigins_);lineSource_->setRowCount(0);lineOrigins_->setRowCount(0);}
    lineSelected_->setText(tr("所选行 · 来源详情"));lineProvenance_->clear();lineState_->setText(tr("选择变化，需要显式重新读取。"));
}
void MainWindow::updateLineAttributionMode(){
    lineOriginsPane_->setVisible(!lineAnnotated_);lineSource_->setColumnHidden(2,!lineAnnotated_);
    lineSource_->setHorizontalScrollBarPolicy(lineAnnotated_?Qt::ScrollBarAsNeeded:Qt::ScrollBarAlwaysOff);
    const auto title=lineAnnotated_?tr("行注释"):tr("逐行追溯");lineAttributionPage_->setAccessibleName(title);lineHeading_->setText(title+tr(" · 固定历史文本"));
    lineMode_->setText(lineAnnotated_?tr("切换逐行追溯"):tr("切换行注释"));
    if(pages_->currentWidget()==lineAttributionPage_)if(auto *c=findChild<QLabel*>("shellPageContext"))c->setText(title);
}
void MainWindow::updateLineAttributionPage(){
    if(!lineAttributionPage_)return;
    const bool current=pages_->currentWidget()==lineAttributionPage_;
    if((lineScope_||linePending_)&&lineAttributionGeneration_!=generation_)invalidateLineAttribution(true);
    lineAttributionNav_->setEnabled(hasRepo_&&!active_);lineOid_->setEnabled(current&&hasRepo_);linePath_->setEnabled(current&&hasRepo_);
    const bool readable=lineScopeCurrent()&&lineScope_->status()=="text"&&lineScope_->history_not_shallow();
    for(auto *b:{lineStart_,lineEnd_})b->setEnabled(current&&readable);
    lineWhitespace_->setEnabled(current&&readable);
    lineScopeRun_->setEnabled(current&&!active_&&!pending_&&lineScopeQuery().has_value());
    lineBlameRun_->setEnabled(current&&!active_&&!pending_&&lineBlameQuery().has_value());
    if(readable&&!linePending_&&!lineBlame_){
        const auto invalid=tr("有效范围 1 至 %1，每次最多 101 行；重新选择后才可查询。").arg(lineScope_->total_lines());
        if(!lineBlameQuery())lineState_->setText(invalid);else if(lineState_->text()==invalid)lineState_->setText(tr("实际 %1 行；当前范围有效，可显式读取。").arg(lineScope_->total_lines()));
    }
    const bool valid=lineAttributionCurrent(),selected=valid&&lineSelectedRow_>=0&&lineSelectedRow_<lineBlocks_.size()&&!lineSource_->selectedItems().isEmpty()&&lineSource_->currentRow()==lineSelectedRow_;
    lineMode_->setEnabled(valid&&!linePreviousVisible_);linePrevious_->setEnabled(selected&&!linePreviousVisible_&&lineBlame_->blocks(lineBlocks_[lineSelectedRow_]).has_previous());
    lineOpen_->setEnabled(selected&&!linePreviousVisible_);lineReturn_->setVisible(linePreviousVisible_);lineReturn_->setEnabled(valid&&linePreviousVisible_);
}
void MainWindow::submitLineAttribution(bool scope){
    if(active_||pending_||pages_->currentWidget()!=lineAttributionPage_)return;
    gitdock::v1::Request r;
    if(scope){const auto q=lineScopeQuery();if(!q)return;invalidateLineAttribution(true);*r.mutable_commit_line_scope()=*q;}
    else{const auto q=lineBlameQuery();if(!q)return;invalidateLineAttribution(false);*r.mutable_commit_blame()=*q;}
    linePending_=r;lineAttributionGeneration_=generation_+1;lineState_->setText(tr("正在读取固定范围；改变选择将取消旧查询。"));
    queue({scope?Kind::CommitLineScope:Kind::CommitBlame,std::move(r)});
}
void MainWindow::failLineAttribution(const gitdock::v1::Request &q,const gitdock::v1::Failure &f){
    if(!linePending_||lineAttributionGeneration_!=generation_||!sameLineRequest(q,*linePending_))return;
    invalidateLineAttribution(q.has_commit_line_scope());lineState_->setText(qs(f.message()));updateLineAttributionPage();
}
void MainWindow::showLineAttribution(const gitdock::v1::Request &q,const gitdock::v1::Response &r,bool canceled){
    if(!linePending_||lineAttributionGeneration_!=generation_||!sameLineRequest(q,*linePending_)||canceled){invalidateLineAttribution(true);updateLineAttributionPage();return;}
    linePending_.reset();
    const auto oid=[this](const std::string &id){return queryPageOid(id,repo_.object_format());};
    if(q.has_commit_line_scope()&&r.has_commit_line_scope()){
        const auto current=lineScopeQuery();const auto &x=r.commit_line_scope();
        const bool regular=x.mode()==0100644||x.mode()==0100755,bounded=x.byte_size()<=128u*1024u;
        const auto st=x.status();
        const bool shape=(st=="text"&&regular&&x.bytes_verified()&&bounded&&x.total_lines()>0&&x.total_lines()<=65536&&x.total_lines()<=x.byte_size())||
            (st=="empty"&&regular&&x.bytes_verified()&&x.byte_size()==0&&x.total_lines()==0)||
            (st=="binary"&&regular&&x.bytes_verified()&&bounded&&x.byte_size()>0&&x.total_lines()==0)||
            (st=="limited"&&regular&&x.byte_size()>0&&x.total_lines()==0&&x.bytes_verified()==bounded)||
            ((st=="missing_object"&&regular||st=="missing_path"&&x.mode()==0||st=="unsupported_entry"&&!regular&&x.mode()!=0)&&!x.bytes_verified()&&x.byte_size()==0&&x.total_lines()==0);
        if(!current||!x.has_query()||x.query().SerializeAsString()!=current->SerializeAsString()||x.query().SerializeAsString()!=q.commit_line_scope().SerializeAsString()||!shape||
           x.history_not_shallow()==repo_.shallow()||(st=="missing_path"?!x.blob_oid().empty():!oid(x.blob_oid()))){invalidateLineAttribution(true);lineState_->setText(tr("固定文件范围不一致，未显示。"));updateLineAttributionPage();return;}
        lineScope_=x;lineMetadata_->setText(tr("固定提交：%1 · 路径：%2\n对象：%3 · %4 · %5").arg(qs(x.query().oid()),qs(x.display_path()),qs(x.blob_oid()).isEmpty()?tr("不可用"):qs(x.blob_oid()),QString::number(x.mode(),8),x.bytes_verified()?tr("%1 字节，已校验").arg(x.byte_size()):tr("正文未核验")));
        {QSignalBlocker a(lineStart_),b(lineEnd_);lineStart_->setValue(1);lineEnd_->setValue(std::max(1u,std::min(101u,x.total_lines())));}
        lineState_->setText(st=="text"?(x.history_not_shallow()?tr("实际 %1 行；请选择有效范围。").arg(x.total_lines()):tr("浅克隆历史不完整；禁止行追溯。")):
            st=="binary"?tr("二进制或非 UTF-8 文件；禁止行追溯。"):st=="empty"?tr("空文件（0 行）。"):st=="missing_object"?tr("固定对象不可读取；不会下载。"):st=="missing_path"?tr("固定提交中没有所选路径。"):tr("不支持的文件或超出读取预算。"));
        updateLineAttributionPage();return;
    }
    if(q.has_commit_blame()&&r.has_commit_blame()){
        const auto current=lineBlameQuery();const auto &x=r.commit_blame();const auto first=x.start_line(),last=x.end_line();
        bool ok=current&&current->SerializeAsString()==q.commit_blame().SerializeAsString()&&x.tree_id()==current->tree_id()&&x.oid()==current->oid()&&x.path_key()==current->path_key()&&x.display_path()==lineScope_->display_path()&&first==current->start_line()&&last==current->end_line()&&x.ignore_whitespace()==current->ignore_whitespace()&&first>0&&last>=first&&last-first<101&&x.blocks_size()>0&&x.blocks_size()<=101&&x.source_lines_size()==int(last-first+1);
        quint64 expected=first;
        for(const auto &b:x.blocks()){
            ok &= b.first_line()==expected&&b.line_count()>0&&b.original_line()>0&&expected+b.line_count()-1<=last&&quint64(b.original_line())+b.line_count()-1<=std::numeric_limits<uint32_t>::max()&&oid(b.origin_oid())&&!b.origin_path_key().empty()&&b.origin_path_key().size()<=4096&&b.origin_path_key().find('\0')==std::string::npos&&b.authored_at()>=-62135596800LL&&b.authored_at()<=253402300799LL;
            if(b.has_previous()){const auto &p=b.previous();bool anchor=false;uint32_t n=p.lines_size()?p.lines(0).line():0;ok &= oid(p.oid())&&!p.path_key().empty()&&p.path_key().size()<=4096&&p.path_key().find('\0')==std::string::npos&&p.anchor_line()>0&&p.lines_size()>0&&p.lines_size()<=7;
                for(const auto &l:p.lines()){ok &= n>0&&l.line()==n++;anchor|=l.line()==p.anchor_line();}ok &= anchor;}
            expected+=b.line_count();
        }
        ok &= expected==quint64(last)+1;for(int i=0;i<x.source_lines_size();++i)ok &= x.source_lines(i).line()==first+uint32_t(i);
        if(!ok){invalidateLineAttribution(false);lineState_->setText(tr("行归属范围不一致，未显示。"));updateLineAttributionPage();return;}
        lineBlame_=x;lineState_->setText(tr("固定范围 %1–%2，实际 %3 组；未读取工作树。邮箱未返回，不推断身份。").arg(first).arg(last).arg(x.blocks_size()));renderLineAttribution();updateLineAttributionPage();return;
    }
    invalidateLineAttribution(true);updateLineAttributionPage();
}
void MainWindow::renderLineAttribution(){
    if(!lineAttributionCurrent())return;const auto &x=*lineBlame_;const int height=std::max(30,lineSource_->fontMetrics().height()+12);
    {QSignalBlocker a(lineSource_),b(lineOrigins_);lineBlocks_.clear();lineOrigins_->setRowCount(x.blocks_size());lineSource_->setRowCount(x.source_lines_size());
        const QList<QColor> bands={QColor("#eee9fc"),QColor("#e0ebff"),QColor("#e5f5ec"),QColor("#fff2e3")};auto mono=QFontDatabase::systemFont(QFontDatabase::FixedFont);
        for(int i=0;i<x.blocks_size();++i){const auto &v=x.blocks(i);lineOrigins_->setItem(i,0,new QTableWidgetItem(v.line_count()==1?QString::number(v.first_line()):QStringLiteral("%1-%2").arg(v.first_line()).arg(v.first_line()+v.line_count()-1)));lineOrigins_->setItem(i,1,new QTableWidgetItem(qs(v.author())));lineOrigins_->setItem(i,2,new QTableWidgetItem(qs(v.origin_oid())));lineOrigins_->setRowHeight(i,height*int(v.line_count()));for(int c:{0,1})lineOrigins_->item(i,c)->setBackground(bands[i%bands.size()]);}
        for(int i=0;i<x.source_lines_size();++i){const auto &v=x.source_lines(i);int j=0;while(j<x.blocks_size()&&v.line()>=x.blocks(j).first_line()+x.blocks(j).line_count())++j;lineBlocks_.append(j);
            lineSource_->setItem(i,0,new QTableWidgetItem(QString::number(v.line())));lineSource_->item(i,0)->setBackground(bands[j%bands.size()]);
            auto *text=new QTableWidgetItem(qs(v.text()));text->setFont(mono);if(v.masked())text->setToolTip(tr("受限或脱敏的历史原文"));lineSource_->setItem(i,1,text);
            lineSource_->setItem(i,2,new QTableWidgetItem(qs(x.blocks(j).origin_oid())));lineSource_->setRowHeight(i,height);}
    }
    updateLineAttributionMode();selectLineAttribution(0);
}
void MainWindow::selectLineAttribution(int row){
    if(lineSyncing_)return;QScopedValueRollback<bool> sync(lineSyncing_,true);
    const bool valid=lineAttributionCurrent()&&row>=0&&row<lineBlocks_.size();
    lineSelectedRow_=valid?row:-1;
    {QSignalBlocker a(lineSource_),b(lineOrigins_);if(!valid){lineSource_->clearSelection();lineOrigins_->clearSelection();}
        else{lineSource_->setCurrentCell(row,0);lineSource_->selectRow(row);lineOrigins_->setCurrentCell(lineBlocks_[row],0);lineOrigins_->selectRow(lineBlocks_[row]);lineSource_->scrollToItem(lineSource_->item(row,0),QAbstractItemView::EnsureVisible);if(!lineAnnotated_)lineOrigins_->verticalScrollBar()->setValue(lineSource_->verticalScrollBar()->value());}}
    if(!valid){lineSelected_->setText(tr("所选行 · 来源详情"));lineProvenance_->clear();updateLineAttributionPage();return;}
    const auto &b=lineBlame_->blocks(lineBlocks_[row]);const auto &v=lineBlame_->source_lines(row);
    lineSelected_->setText(tr("当前 %1 行 · 来源 %2 行").arg(v.line()).arg(quint64(b.original_line())+v.line()-b.first_line()));
    lineProvenance_->setPlainText(tr("来源提交\n%1\n\n作者（Git 归属）\n%2\n%3\n\n提交说明\n%4\n\n来源路径\n%5\n\n所选历史行\n%6\n\n%7").arg(qs(b.origin_oid()),qs(b.author()),QDateTime::fromSecsSinceEpoch(b.authored_at(),QTimeZone::utc()).toString(Qt::ISODate),qs(b.summary()),b.origin_path_key()==lineBlame_->path_key()?qs(lineBlame_->display_path()):tr("与所选不同；保留实际来源路径键"),qs(v.text()),b.has_previous()?tr("可查看已读取的父提交邻近片段。"):tr("上一个版本不可读取或不存在。")));
    updateLineAttributionPage();
}
