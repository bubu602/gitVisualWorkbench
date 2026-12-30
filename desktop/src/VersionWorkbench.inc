// GD066: fixed immutable commit, actual native local describe/components.
// No dirty/worktree lookup or raw output; previous quick dialogs unchanged.
namespace {
// Fit the real styled text, not just a fixed row height. Keep the output
// above the scrollable table; long real tag descriptions can scroll without
// squeezing the selected result or hiding the controls.
void fitVersionWorkbenchRows(QTableWidget *rows){
    if(!rows)return;
    rows->resizeRowsToContents();
    int needed=rows->horizontalHeader()->sizeHint().height()+2*rows->frameWidth()+rows->horizontalScrollBar()->sizeHint().height()+2;
    for(int row=0;row<rows->rowCount();++row){
        const int base=std::max(28,rows->rowHeight(row));if(rows->rowHeight(row)!=base)rows->setRowHeight(row,base);int extra=0;
        for(int col=0;col<rows->columnCount();++col){
            auto *cell=rows->item(row,col);if(!cell)continue;const auto rect=rows->visualItemRect(cell);if(!rect.isValid())continue;
            QStyleOptionViewItem opt;opt.initFrom(rows);opt.rect=rect;opt.widget=rows;opt.font=rows->font();opt.fontMetrics=rows->fontMetrics();opt.index=rows->model()->index(row,col);
            opt.text=cell->text();opt.features=QStyleOptionViewItem::HasDisplay|QStyleOptionViewItem::WrapText;opt.textElideMode=Qt::ElideNone;
            const auto area=rows->style()->subElementRect(QStyle::SE_ItemViewItemText,&opt,rows);if(area.width()<=0)continue;
            QTextLayout layout(opt.text,opt.font);QTextOption option;option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);layout.setTextOption(option);layout.beginLayout();qreal height=0;
            while(true){auto line=layout.createLine();if(!line.isValid())break;line.setLineWidth(area.width());height+=line.height();}
            layout.endLayout();extra=std::max(extra,int(height)+2-area.height());
        }
        if(extra>0)rows->setRowHeight(row,base+extra);needed+=rows->rowHeight(row);
    }
    // Exceptional long tags keep normal table scrolling; the fixture still
    // checks every actual cell at both viewports without any test scrolling.
    needed=std::min(220,needed);if(rows->minimumHeight()!=needed)rows->setMinimumHeight(needed);
}
}
void MainWindow::buildVersionWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("版本描述"),QStringLiteral("git describe"));versionWorkbench_=f.page;f.page->setObjectName("versionWorkbench");f.page->setAccessibleName(tr("版本描述"));
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);
    for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,6,6,6);pane->setSpacing(4);}
    f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({460,460});
    auto oidFont=QFontDatabase::systemFont(QFontDatabase::FixedFont);oidFont.setPixelSize(12);
    f.conditions->addWidget(label(tr("查询条件 · 固定提交"),"section"));
    f.conditions->addWidget(label(tr("目标版本（完整提交 ID）")));versionWorkbenchTarget_=new QLineEdit;versionWorkbenchTarget_->setObjectName("versionWorkbenchTarget");versionWorkbenchTarget_->setPlaceholderText(tr("完整提交 ID"));versionWorkbenchTarget_->setFont(oidFont);versionWorkbenchTarget_->setMinimumWidth(0);versionWorkbenchTarget_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);f.conditions->addWidget(versionWorkbenchTarget_);
    auto *tagLine=new QHBoxLayout;tagLine->setContentsMargins(0,0,0,0);tagLine->setSpacing(6);tagLine->addWidget(label(tr("标签来源")));versionWorkbenchTags_=new QComboBox;versionWorkbenchTags_->setObjectName("versionWorkbenchTags");versionWorkbenchTags_->addItems({tr("包含轻量和附注标签"),tr("仅附注标签")});versionWorkbenchTags_->setMinimumWidth(0);versionWorkbenchTags_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);tagLine->addWidget(versionWorkbenchTags_,1);f.conditions->addLayout(tagLine);
    versionWorkbenchLong_=new QCheckBox(tr("始终显示距离"));versionWorkbenchLong_->setObjectName("versionWorkbenchLong");f.conditions->addWidget(versionWorkbenchLong_);
    versionWorkbenchDirty_=new QCheckBox(tr("工作区标记（未授权）"));versionWorkbenchDirty_->setObjectName("versionWorkbenchDirty");versionWorkbenchDirty_->setEnabled(false);versionWorkbenchDirty_->setToolTip(tr("附加工作区标记未获实时读取授权。"));f.conditions->addWidget(versionWorkbenchDirty_);
    f.conditions->addWidget(label(tr("仅固定提交及可核验本地标签。无标签须另选缩写；浅克隆不推断。未读取工作区或原始输出。"),"info"));
    versionWorkbenchStatus_=label(tr("请选择固定提交。"),"info");versionWorkbenchStatus_->setObjectName("versionWorkbenchStatus");versionWorkbenchStatus_->setTextFormat(Qt::PlainText);f.conditions->addWidget(versionWorkbenchStatus_);f.conditions->addStretch();
    f.results->addWidget(label(tr("版本组成 · 本地原生结果"),"section"));versionWorkbenchSummary_=label(tr("尚未查询"));versionWorkbenchSummary_->setObjectName("versionWorkbenchSummary");versionWorkbenchSummary_->setTextFormat(Qt::PlainText);f.results->addWidget(versionWorkbenchSummary_);
    versionWorkbenchFallback_=new QCheckBox(tr("另选显示提交缩写（不是标签版本描述）"));versionWorkbenchFallback_->setObjectName("versionWorkbenchFallback");versionWorkbenchFallback_->hide();f.results->addWidget(versionWorkbenchFallback_);
    f.results->addWidget(label(tr("实际可复制文本"),"section"));versionWorkbenchOutput_=new QLineEdit;versionWorkbenchOutput_->setObjectName("versionWorkbenchOutput");versionWorkbenchOutput_->setReadOnly(true);versionWorkbenchOutput_->setFont(oidFont);versionWorkbenchOutput_->setMinimumWidth(0);versionWorkbenchOutput_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);f.results->addWidget(versionWorkbenchOutput_);
    versionWorkbenchRows_=new QTableWidget(0,3);versionWorkbenchRows_->setObjectName("versionWorkbenchRows");versionWorkbenchRows_->setHorizontalHeaderLabels({tr("字段"),tr("值"),tr("含义")});versionWorkbenchRows_->setSelectionBehavior(QAbstractItemView::SelectRows);versionWorkbenchRows_->setSelectionMode(QAbstractItemView::SingleSelection);versionWorkbenchRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);versionWorkbenchRows_->verticalHeader()->hide();versionWorkbenchRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);versionWorkbenchRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);versionWorkbenchRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::ResizeToContents);versionWorkbenchRows_->setTextElideMode(Qt::ElideNone);versionWorkbenchRows_->setWordWrap(true);f.results->addWidget(versionWorkbenchRows_,1);
    connect(versionWorkbenchRows_->horizontalHeader(),&QHeaderView::sectionResized,versionWorkbenchRows_,[rows=versionWorkbenchRows_]{QTimer::singleShot(0,rows,[rows]{fitVersionWorkbenchRows(rows);});});
    f.resultActions->addStretch();versionWorkbenchCopy_=button(tr("复制版本描述"));versionWorkbenchCopy_->setObjectName("versionWorkbenchCopy");f.resultActions->addWidget(versionWorkbenchCopy_);
    f.actions->addWidget(commandPreviewPane(commandPreviewLabel(tr("git describe · 固定提交 · 本地标签 · 只读"),"versionWorkbenchCommand"),"versionWorkbenchCommandScroll"),1);
    versionWorkbenchClose_=button(tr("返回历史"));versionWorkbenchClose_->setObjectName("versionWorkbenchClose");f.actions->addWidget(versionWorkbenchClose_);
    versionWorkbenchRun_=button(tr("查询"),true);versionWorkbenchRun_->setObjectName("versionWorkbenchRun");f.actions->addWidget(versionWorkbenchRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,versionWorkbenchNav_,pages_,f.page);
    connect(versionWorkbenchTarget_,&QLineEdit::textChanged,this,[this](const QString &value){const bool exact=hasRepo_&&queryPageOid(utf8(value),repo_.object_format());versionWorkbenchTarget_->setAccessibleDescription(exact?value:QString{});versionWorkbenchTarget_->setToolTip(exact?QStringLiteral("<qt>")+value.toHtmlEscaped()+QStringLiteral("</qt>"):QString{});invalidateVersionWorkbench();updateVersionWorkbench();});
    connect(versionWorkbenchTags_,qOverload<int>(&QComboBox::currentIndexChanged),this,[this]{invalidateVersionWorkbench();updateVersionWorkbench();});
    connect(versionWorkbenchLong_,&QCheckBox::toggled,this,[this]{invalidateVersionWorkbench();updateVersionWorkbench();});
    connect(versionWorkbenchFallback_,&QCheckBox::toggled,this,[this]{showVersionWorkbenchValue();updateVersionWorkbench();});
    connect(versionWorkbenchRun_,&QPushButton::clicked,this,&MainWindow::submitVersionWorkbench);
    connect(versionWorkbenchCopy_,&QPushButton::clicked,this,[this]{const auto value=versionWorkbenchCopyValue();if(value.isEmpty()||versionWorkbenchOutput_->text()!=value)return;QApplication::clipboard()->setText(value);versionWorkbenchStatus_->setText(versionWorkbenchResult_->description().empty()?tr("已复制明确选择的提交缩写（不是标签版本描述）。"):tr("已复制实际版本描述，未附加工作区标记。"));setStatus(versionWorkbenchStatus_->text());});
    connect(versionWorkbenchClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==versionWorkbench_;if(versionWorkbenchVisible_&&!now)invalidateVersionWorkbench();versionWorkbenchVisible_=now;updateVersionWorkbench();});
    updateVersionWorkbench();
}
void MainWindow::openVersionWorkbench(){
    if(!hasRepo_||active_||pending_||pages_->currentWidget()==versionWorkbench_)return;
    const auto fixed=queryPageOid(utf8(detailOid_),repo_.object_format())?detailOid_:qs(repo_.head_oid());leavePreview();invalidateVersionWorkbench();
    versionWorkbenchTarget_->setText(fixed);versionWorkbenchTags_->setCurrentIndex(0);versionWorkbenchLong_->setChecked(false);
    pages_->setCurrentWidget(versionWorkbench_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(versionWorkbenchNav_,0,6);
    versionWorkbenchStatus_->setText(tr("固定提交尚未查询；请显式运行。"));setStatus(versionWorkbenchStatus_->text());updateVersionWorkbench();
}
std::optional<gitdock::v1::VersionQuery> MainWindow::versionWorkbenchQuery()const{
    if(!hasRepo_||repo_.shallow()||!versionWorkbench_)return std::nullopt;const auto oid=utf8(versionWorkbenchTarget_->text());
    if(!queryPageOid(oid,repo_.object_format())||versionWorkbenchTags_->currentIndex()<0||versionWorkbenchTags_->currentIndex()>1||versionWorkbenchDirty_->isChecked())return std::nullopt;
    gitdock::v1::VersionQuery q;q.set_tree_id(repo_.tree_id());q.set_oid(oid);q.set_annotated_only(versionWorkbenchTags_->currentIndex()==1);q.set_force_long(versionWorkbenchLong_->isChecked());return q;
}
void MainWindow::invalidateVersionWorkbench(){
    if(!versionWorkbench_)return;const bool own=versionWorkbenchPending_&&active_&&active_->versionWorkbench&&active_->versionWorkbenchEpoch==versionWorkbenchEpoch_&&versionWorkbenchSubmitted_&&active_->request.request_id()==versionWorkbenchRequest_&&active_->request.generation()==versionWorkbenchGeneration_&&generation_==versionWorkbenchGeneration_&&active_->request.version_description().SerializeAsString()==versionWorkbenchSubmitted_->SerializeAsString()&&!pending_;
    ++versionWorkbenchEpoch_;versionWorkbenchPending_=false;versionWorkbenchGeneration_=0;versionWorkbenchRequest_=0;versionWorkbenchSubmitted_.reset();versionWorkbenchResult_.reset();
    if(own){++generation_;cancelActive();}
    {QSignalBlocker block(versionWorkbenchFallback_);versionWorkbenchFallback_->setChecked(false);versionWorkbenchFallback_->hide();}
    versionWorkbenchRows_->setRowCount(0);fitVersionWorkbenchRows(versionWorkbenchRows_);versionWorkbenchOutput_->clear();versionWorkbenchOutput_->setAccessibleDescription(QString{});versionWorkbenchOutput_->setToolTip(QString{});
    versionWorkbenchCopy_->setText(tr("复制版本描述"));versionWorkbenchSummary_->setText(tr("尚未查询"));versionWorkbenchStatus_->setText(tr("选择变化，需要显式重新查询。"));
    if(hasRepo_&&pages_->currentWidget()==versionWorkbench_&&!pending_&&(!active_||own))setStatus(versionWorkbenchStatus_->text());
}
bool MainWindow::versionWorkbenchCurrent()const{
    const auto q=versionWorkbenchQuery();return hasRepo_&&!active_&&!pending_&&!versionWorkbenchPending_&&pages_->currentWidget()==versionWorkbench_&&versionWorkbenchResult_&&versionWorkbenchSubmitted_&&versionWorkbenchGeneration_==generation_&&q&&q->SerializeAsString()==versionWorkbenchSubmitted_->SerializeAsString();
}
QString MainWindow::versionWorkbenchCopyValue()const{
    if(!versionWorkbenchCurrent())return {};const auto &v=*versionWorkbenchResult_;return qs(!v.description().empty()?v.description():versionWorkbenchFallback_->isChecked()?v.abbreviation():std::string{});
}
void MainWindow::updateVersionWorkbench(){
    if(!versionWorkbench_)return;if((versionWorkbenchResult_||versionWorkbenchPending_)&&(!hasRepo_||versionWorkbenchGeneration_!=generation_))invalidateVersionWorkbench();
    const bool current=hasRepo_&&pages_->currentWidget()==versionWorkbench_;versionWorkbenchNav_->setEnabled(hasRepo_&&!active_&&!pending_&&!repo_.head_oid().empty());
    versionWorkbenchTarget_->setEnabled(current);versionWorkbenchTags_->setEnabled(current);versionWorkbenchLong_->setEnabled(current);
    versionWorkbenchRun_->setEnabled(current&&!active_&&!pending_&&versionWorkbenchQuery().has_value());versionWorkbenchFallback_->setEnabled(versionWorkbenchCurrent()&&versionWorkbenchResult_->description().empty());
    versionWorkbenchCopy_->setEnabled(!versionWorkbenchCopyValue().isEmpty()&&versionWorkbenchOutput_->text()==versionWorkbenchCopyValue());versionWorkbenchClose_->setEnabled(current);
    if(current&&repo_.shallow()&&!active_&&!pending_){versionWorkbenchStatus_->setText(tr("浅克隆历史不完整；本页不能确定可达标签版本。"));setStatus(versionWorkbenchStatus_->text());}
}
void MainWindow::submitVersionWorkbench(){
    const auto q=versionWorkbenchQuery();if(!q||active_||pending_||pages_->currentWidget()!=versionWorkbench_)return;
    invalidateVersionWorkbench();versionWorkbenchSubmitted_=*q;versionWorkbenchGeneration_=generation_+1;versionWorkbenchRequest_=id_+1;versionWorkbenchPending_=true;
    versionWorkbenchStatus_->setText(tr("正在读取固定提交的本地标签版本；修改条件会取消旧选择。"));versionWorkbenchSummary_->setText(tr("正在查询…"));
    gitdock::v1::Request r;*r.mutable_version_description()=*q;Job job{Kind::VersionDescription,std::move(r)};job.versionWorkbench=true;job.versionWorkbenchEpoch=versionWorkbenchEpoch_;queue(std::move(job));
}
void MainWindow::showVersionWorkbenchValue(){
    if(!versionWorkbenchCurrent())return;const auto &v=*versionWorkbenchResult_;const bool tagged=!v.description().empty();
    const auto value=versionWorkbenchCopyValue();versionWorkbenchOutput_->setText(value);versionWorkbenchOutput_->setAccessibleDescription(value);versionWorkbenchOutput_->setToolTip(value.isEmpty()?QString{}:QStringLiteral("<qt>")+value.toHtmlEscaped()+QStringLiteral("</qt>"));versionWorkbenchOutput_->setCursorPosition(0);
    versionWorkbenchCopy_->setText(tagged?tr("复制版本描述"):tr("复制提交缩写"));
    if(!tagged){auto *item=versionWorkbenchRows_->item(2,1);if(item){const auto text=value.isEmpty()?tr("另选显示"):value;item->setText(text);item->setToolTip(QStringLiteral("<qt>")+text.toHtmlEscaped()+QStringLiteral("</qt>"));}}
    fitVersionWorkbenchRows(versionWorkbenchRows_);versionWorkbenchStatus_->setText(tagged?tr("已读取固定提交的本地版本描述，未附加工作区标记。"):value.isEmpty()?tr("没有可达本地标签；请选择是否另行显示提交缩写。"):tr("没有可达本地标签；当前仅明确选择提交缩写，不是标签版本描述。"));setStatus(versionWorkbenchStatus_->text());
}
void MainWindow::completeVersionWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!versionWorkbenchPending_||!versionWorkbenchSubmitted_||job.versionWorkbenchEpoch!=versionWorkbenchEpoch_||job.request.generation()!=versionWorkbenchGeneration_||job.request.request_id()!=versionWorkbenchRequest_||!job.request.has_version_description()||job.request.version_description().SerializeAsString()!=versionWorkbenchSubmitted_->SerializeAsString())return;
    const auto q=versionWorkbenchQuery();versionWorkbenchPending_=false;
    if(!current||!q||pages_->currentWidget()!=versionWorkbench_||generation_!=versionWorkbenchGeneration_||r.request_id()!=versionWorkbenchRequest_||r.generation()!=versionWorkbenchGeneration_||q->SerializeAsString()!=versionWorkbenchSubmitted_->SerializeAsString()){invalidateVersionWorkbench();updateVersionWorkbench();return;}
    if(r.has_failure()){invalidateVersionWorkbench();versionWorkbenchStatus_->setText(qs(r.failure().message()));setStatus(versionWorkbenchStatus_->text());updateVersionWorkbench();return;}
    if(!r.has_version_description()){invalidateVersionWorkbench();offline(tr("固定版本描述响应类型不一致"));return;}
    const auto &v=r.version_description();const auto &s=*versionWorkbenchSubmitted_;const auto &abbr=v.abbreviation();const bool tagged=!v.description().empty();
    const auto expected=v.distance()==0&&!v.force_long()?v.tag():v.tag()+"-"+std::to_string(v.distance())+"-g"+abbr;
    const auto printable=[](const std::string &raw){const auto text=qs(raw);return text.size()<=1024&&std::all_of(text.cbegin(),text.cend(),[](QChar c){const auto n=c.unicode();return n>=32&&n!=127&&!(n>=0x80&&n<=0x9f)&&!(n>=0x202a&&n<=0x202e)&&!(n>=0x2066&&n<=0x2069);});};
    const bool valid=v.tree_id()==s.tree_id()&&v.oid()==s.oid()&&v.annotated_only()==s.annotated_only()&&v.force_long()==s.force_long()&&queryPageOid(v.oid(),repo_.object_format())&&abbr.size()>=12&&abbr.size()<=v.oid().size()&&v.oid().compare(0,abbr.size(),abbr)==0&&printable(v.tag())&&printable(v.description())&&(tagged?(!v.tag().empty()&&v.description()==expected):(v.tag().empty()&&v.distance()==0));
    if(!valid){invalidateVersionWorkbench();offline(tr("固定目标、标签选项或原生版本描述不一致"));return;}
    versionWorkbenchResult_=v;versionWorkbenchRows_->setRowCount(3);
    const QStringList facts{tr("最近可达标签"),tr("提交距离"),tr("缩写标识")};
    const QStringList values{tagged?qs(v.tag()):tr("无可达标签"),tagged?QString::number(v.distance()):tr("不适用"),tagged?qs(abbr):tr("另选显示")};
    const QStringList meanings{tr("本地标签"),tr("相对标签"),tr("固定提交")};
    for(int i=0;i<3;++i){const QStringList fields{facts[i],values[i],meanings[i]};for(int col=0;col<3;++col){auto *item=new QTableWidgetItem(fields[col]);item->setToolTip(QStringLiteral("<qt>")+fields[col].toHtmlEscaped()+QStringLiteral("</qt>"));versionWorkbenchRows_->setItem(i,col,item);}}
    {QSignalBlocker block(versionWorkbenchFallback_);versionWorkbenchFallback_->setChecked(false);versionWorkbenchFallback_->setVisible(!tagged);}
    versionWorkbenchSummary_->setText(tagged?tr("实际标签版本 · 3 项组成"):tr("无可达标签 · 不生成标签版本"));
    showVersionWorkbenchValue();updateVersionWorkbench();fitVersionWorkbenchRows(versionWorkbenchRows_);QTimer::singleShot(0,versionWorkbenchRows_,[rows=versionWorkbenchRows_]{fitVersionWorkbenchRows(rows);});
}
