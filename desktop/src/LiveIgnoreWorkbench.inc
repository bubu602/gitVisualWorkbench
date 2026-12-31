// GD033-C: exact selected ordinary path and bounded actual local ignore rule
// observation. No source writes, global rule reads, or external programs.
namespace {
bool liveIgnorePathSafe(const QString &path){
    if(path.isEmpty()||path.size()>512)return false;const auto parts=path.split('/');if(parts.size()>16)return false;
    static const QRegularExpression allowed(QRegularExpression::anchoredPattern(QStringLiteral("[A-Za-z0-9._ -]+")));
    static const QRegularExpression device(QRegularExpression::anchoredPattern(QStringLiteral("(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])")),QRegularExpression::CaseInsensitiveOption);
    for(const auto &p:parts){if(p.isEmpty()||p=="."||p==".."||p.compare(".git",Qt::CaseInsensitive)==0||p.endsWith('.')||p.endsWith(' ')||!allowed.match(p).hasMatch()||device.match(p.section('.',0,0).trimmed()).hasMatch())return false;}
    return true;
}
bool liveIgnoreHex(const std::string &s){return s.size()==64&&s.find_first_not_of("0123456789abcdef")==std::string::npos;}
bool liveIgnoreRuleForPath(const QString &path,const QString &rule){
    if(rule==".git/info/exclude"||rule==".gitignore")return true;
    QString prefix;const auto parts=path.split('/');for(int i=0;i+1<parts.size();++i){if(!prefix.isEmpty())prefix+="/";prefix+=parts[i];if(rule==prefix+"/.gitignore")return true;}return false;
}
void fitLiveIgnoreRows(QTableWidget *rows){
    if(!rows)return;rows->resizeRowsToContents();
    for(int i=0;i<rows->rowCount();++i){const int base=std::max(30,rows->rowHeight(i));rows->setRowHeight(i,base);int extra=0;
        for(int j=0;j<rows->columnCount();++j){const auto *cell=rows->item(i,j);if(!cell)continue;const auto rect=rows->visualItemRect(cell);if(!rect.isValid())continue;
            QStyleOptionViewItem opt;opt.initFrom(rows);opt.rect=rect;opt.widget=rows;opt.font=rows->font();opt.fontMetrics=rows->fontMetrics();opt.index=rows->model()->index(i,j);opt.text=cell->text();opt.features=QStyleOptionViewItem::HasDisplay|QStyleOptionViewItem::WrapText;opt.textElideMode=Qt::ElideNone;
            const auto area=rows->style()->subElementRect(QStyle::SE_ItemViewItemText,&opt,rows);if(area.width()<=0)continue;QTextLayout layout(opt.text,opt.font);QTextOption option;option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);layout.setTextOption(option);layout.beginLayout();qreal height=0;while(true){auto line=layout.createLine();if(!line.isValid())break;line.setLineWidth(area.width());height+=line.height();}layout.endLayout();extra=std::max(extra,int(height)+2-area.height());}
        if(extra>0)rows->setRowHeight(i,base+extra);
    }
    const auto total=rows->horizontalHeader()->sizeHint().height()+2*rows->frameWidth()+(rows->horizontalScrollBar()->maximum()>0?rows->horizontalScrollBar()->sizeHint().height():0)+2+(rows->rowCount()?rows->rowHeight(0):30);
    if(rows->minimumHeight()!=total||rows->maximumHeight()!=total)rows->setFixedHeight(total);
}
}
void MainWindow::buildLiveIgnoreWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("忽略规则检查 · 当前工作树"),QStringLiteral("git check-ignore · local only"));liveIgnoreWorkbenchPage_=f.page;f.page->setObjectName("liveIgnoreWorkbench");
    f.outer->setContentsMargins(8,6,8,6);f.outer->setSpacing(3);for(auto *p:{f.conditions,f.results}){p->setContentsMargins(6,4,6,4);p->setSpacing(3);}
    f.page->setStyleSheet(QStringLiteral("QWidget#liveIgnoreWorkbench QLabel#section {font-size:15px;} QWidget#liveIgnoreWorkbench QLabel#info {padding:3px 4px;} QWidget#liveIgnoreWorkbench QPushButton {padding:4px 8px;}"));
    f.split->setStretchFactor(0,2);f.split->setStretchFactor(1,3);f.split->setSizes({330,570});
    auto *head=new QHBoxLayout;head->addWidget(label(tr("打开的 HEAD"),"section"));liveIgnoreWorkbenchHead_=new QLineEdit;liveIgnoreWorkbenchHead_->setReadOnly(true);liveIgnoreWorkbenchHead_->setObjectName("liveIgnoreWorkbenchHead");liveIgnoreWorkbenchHead_->setAccessibleName(tr("打开的完整 HEAD 或未出生"));liveIgnoreWorkbenchHead_->setMinimumWidth(0);liveIgnoreWorkbenchHead_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPixelSize(12);liveIgnoreWorkbenchHead_->setFont(font);head->addWidget(liveIgnoreWorkbenchHead_,1);f.outer->insertLayout(f.outer->indexOf(f.split),head);
    f.conditions->addWidget(label(tr("待检查路径（仓库内相对路径）"),"section"));liveIgnoreWorkbenchPath_=new QLineEdit;liveIgnoreWorkbenchPath_->setObjectName("liveIgnoreWorkbenchPath");liveIgnoreWorkbenchPath_->setAccessibleName(tr("待检查的精确相对路径"));liveIgnoreWorkbenchPath_->setMaxLength(4096);liveIgnoreWorkbenchPath_->setPlaceholderText(tr("build/report.tmp"));f.conditions->addWidget(liveIgnoreWorkbenchPath_);
    liveIgnoreWorkbenchIndex_=new QCheckBox(tr("忽略索引状态（仍显示实际跟踪）"));liveIgnoreWorkbenchIndex_->setObjectName("liveIgnoreWorkbenchIndex");f.conditions->addWidget(liveIgnoreWorkbenchIndex_);
    auto *policy=label(tr("仅当前祖先 .gitignore 与 .git/info/exclude。用户、系统及外部全局规则明确排除；不是整体 Git 忽略配置。"),"info");policy->setObjectName("liveIgnoreWorkbenchPolicy");f.conditions->addWidget(policy);
    auto *scope=label(tr("读取当前索引及规则的独立副本；不读取所选工作文件内容，不联网，不修改来源。"),"info");scope->setObjectName("liveIgnoreWorkbenchScope");f.conditions->addWidget(scope);f.conditions->addStretch();
    liveIgnoreWorkbenchRows_=new QTableWidget(0,4);liveIgnoreWorkbenchRows_->setAccessibleName(tr("本次实际规则匹配"));liveIgnoreWorkbenchRows_->setObjectName("liveIgnoreWorkbenchRows");liveIgnoreWorkbenchRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);liveIgnoreWorkbenchRows_->setSelectionBehavior(QAbstractItemView::SelectRows);liveIgnoreWorkbenchRows_->setSelectionMode(QAbstractItemView::SingleSelection);liveIgnoreWorkbenchRows_->verticalHeader()->hide();liveIgnoreWorkbenchRows_->setWordWrap(true);liveIgnoreWorkbenchRows_->setTextElideMode(Qt::ElideNone);
    liveIgnoreWorkbenchRows_->setHorizontalHeaderLabels({tr("本次实际规则来源"),tr("行"),tr("匹配项"),tr("结果")});auto *header=liveIgnoreWorkbenchRows_->horizontalHeader();for(int i:{0,2,3})header->setSectionResizeMode(i,QHeaderView::Stretch);header->setSectionResizeMode(1,QHeaderView::ResizeToContents);f.results->addWidget(liveIgnoreWorkbenchRows_);fitLiveIgnoreRows(liveIgnoreWorkbenchRows_);
    connect(header,&QHeaderView::sectionResized,liveIgnoreWorkbenchRows_,[rows=liveIgnoreWorkbenchRows_](int,int,int){QTimer::singleShot(0,rows,[rows]{fitLiveIgnoreRows(rows);});});
    connect(liveIgnoreWorkbenchRows_->horizontalScrollBar(),&QScrollBar::rangeChanged,liveIgnoreWorkbenchRows_,[rows=liveIgnoreWorkbenchRows_](int,int){QTimer::singleShot(0,rows,[rows]{fitLiveIgnoreRows(rows);});});
    liveIgnoreWorkbenchProof_=new QPlainTextEdit;liveIgnoreWorkbenchProof_->setObjectName("liveIgnoreWorkbenchProof");liveIgnoreWorkbenchProof_->setAccessibleName(tr("本次所选路径的实际脱敏规则与索引摘要"));liveIgnoreWorkbenchProof_->setReadOnly(true);liveIgnoreWorkbenchProof_->setFont(font);liveIgnoreWorkbenchProof_->setWordWrapMode(QTextOption::WrapAnywhere);liveIgnoreWorkbenchProof_->setMinimumSize(0,100);f.results->addWidget(liveIgnoreWorkbenchProof_,1);
    liveIgnoreWorkbenchStatus_=label(tr("请输入精确相对路径并明确读取。"),"info");liveIgnoreWorkbenchStatus_->setObjectName("liveIgnoreWorkbenchStatus");f.resultActions->addWidget(liveIgnoreWorkbenchStatus_,1);
    liveIgnoreWorkbenchLocate_=button(tr("定位本次结果行"));liveIgnoreWorkbenchLocate_->setObjectName("liveIgnoreWorkbenchLocate");f.resultActions->addWidget(liveIgnoreWorkbenchLocate_);
    liveIgnoreWorkbenchCopy_=button(tr("复制本次脱敏摘要"));liveIgnoreWorkbenchCopy_->setObjectName("liveIgnoreWorkbenchCopy");f.resultActions->addWidget(liveIgnoreWorkbenchCopy_);
    auto *cmd=commandPreviewLabel(tr("本仓库规则 · 仅只读"),"liveIgnoreWorkbenchCommand");cmd->setWordWrap(false);auto *scroll=commandPreviewPane(cmd,"liveIgnoreWorkbenchCommandScroll");f.actions->addWidget(scroll,1);scroll->ensurePolished();cmd->ensurePolished();scroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);scroll->setFixedHeight(std::max(cmd->minimumHeight(),cmd->sizeHint().height())+scroll->horizontalScrollBar()->sizeHint().height()+2);
    liveIgnoreWorkbenchClose_=button(tr("取消 / 返回"));liveIgnoreWorkbenchClose_->setObjectName("liveIgnoreWorkbenchClose");f.actions->addWidget(liveIgnoreWorkbenchClose_);
    liveIgnoreWorkbenchStop_=button(tr("停止查询"));liveIgnoreWorkbenchStop_->setObjectName("liveIgnoreWorkbenchStop");f.actions->addWidget(liveIgnoreWorkbenchStop_);
    liveIgnoreWorkbenchRun_=button(tr("检查规则"),true);liveIgnoreWorkbenchRun_->setObjectName("liveIgnoreWorkbenchRun");f.actions->addWidget(liveIgnoreWorkbenchRun_);pages_->addWidget(f.page);
    if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,liveIgnoreWorkbenchNav_,pages_,f.page);
    auto changed=[this]{retireLiveIgnoreWorkbench();updateLiveIgnoreWorkbench();};connect(liveIgnoreWorkbenchPath_,&QLineEdit::textChanged,this,changed);connect(liveIgnoreWorkbenchIndex_,&QCheckBox::toggled,this,changed);
    connect(liveIgnoreWorkbenchRun_,&QPushButton::clicked,this,&MainWindow::submitLiveIgnoreWorkbench);connect(liveIgnoreWorkbenchStop_,&QPushButton::clicked,this,changed);
    connect(liveIgnoreWorkbenchClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(liveIgnoreWorkbenchLocate_,&QPushButton::clicked,this,[this]{if(liveIgnoreWorkbenchCurrent()&&liveIgnoreWorkbenchResult_->matched_rule()){liveIgnoreWorkbenchRows_->setCurrentCell(0,0,QItemSelectionModel::ClearAndSelect|QItemSelectionModel::Rows);liveIgnoreWorkbenchRows_->setFocus();}});
    connect(liveIgnoreWorkbenchCopy_,&QPushButton::clicked,this,[this]{if(liveIgnoreWorkbenchCurrent())QApplication::clipboard()->setText(liveIgnoreWorkbenchProof_->toPlainText());});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool visible=pages_->currentWidget()==liveIgnoreWorkbenchPage_;if(liveIgnoreWorkbenchVisible_&&!visible)retireLiveIgnoreWorkbench();liveIgnoreWorkbenchVisible_=visible;updateLiveIgnoreWorkbench();});updateLiveIgnoreWorkbench();
}
void MainWindow::openLiveIgnoreWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||repo_.bare()||!repo_.sequence().empty()||pages_->currentWidget()==liveIgnoreWorkbenchPage_)return;
    leavePreview();retireLiveIgnoreWorkbench();liveIgnoreWorkbenchTree_=repo_.tree_id();liveIgnoreWorkbenchRepo_=repo_.repo_id();liveIgnoreWorkbenchHeadOid_=repo_.head_oid();liveIgnoreWorkbenchRoot_=repo_.root();liveIgnoreWorkbenchHead_->setText(liveIgnoreWorkbenchHeadOid_.empty()?tr("未出生 HEAD"):qs(liveIgnoreWorkbenchHeadOid_));liveIgnoreWorkbenchPath_->clear();liveIgnoreWorkbenchIndex_->setChecked(false);pages_->setCurrentWidget(liveIgnoreWorkbenchPage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(liveIgnoreWorkbenchNav_,0,6);updateLiveIgnoreWorkbench();
}
bool MainWindow::liveIgnoreWorkbenchScope() const{
    return liveIgnoreWorkbenchPage_&&hasRepo_&&handshaken_&&core_.ready()&&!repo_.bare()&&repo_.sequence().empty()&&pages_->currentWidget()==liveIgnoreWorkbenchPage_&&liveIgnoreWorkbenchTree_==repo_.tree_id()&&liveIgnoreWorkbenchRepo_==repo_.repo_id()&&liveIgnoreWorkbenchHeadOid_==repo_.head_oid()&&liveIgnoreWorkbenchRoot_==repo_.root()&&liveIgnoreWorkbenchHead_->text()==(repo_.head_oid().empty()?tr("未出生 HEAD"):qs(repo_.head_oid()));
}
std::optional<gitdock::v1::LiveIgnoreQuery> MainWindow::liveIgnoreWorkbenchQuery() const{
    if(!liveIgnoreWorkbenchScope()||!liveIgnorePathSafe(liveIgnoreWorkbenchPath_->text()))return {};
    gitdock::v1::LiveIgnoreQuery q;q.set_tree_id(liveIgnoreWorkbenchTree_);q.set_path(utf8(liveIgnoreWorkbenchPath_->text()));q.set_explicitly_local_rules_only(true);q.set_ignore_index(liveIgnoreWorkbenchIndex_->isChecked());return q;
}
void MainWindow::retireLiveIgnoreWorkbench(){
    if(!liveIgnoreWorkbenchPage_)return;const bool own=liveIgnoreWorkbenchPending_&&liveIgnoreWorkbenchSubmitted_&&active_&&!pending_&&active_->kind==Kind::LiveIgnoreWorkbench&&active_->request.request_id()==liveIgnoreWorkbenchRequest_&&active_->request.generation()==liveIgnoreWorkbenchGeneration_&&generation_==liveIgnoreWorkbenchGeneration_&&active_->request.has_live_ignore()&&active_->request.live_ignore().SerializeAsString()==liveIgnoreWorkbenchSubmitted_->SerializeAsString();
    ++liveIgnoreWorkbenchEpoch_;liveIgnoreWorkbenchPending_=false;liveIgnoreWorkbenchSubmitted_.reset();liveIgnoreWorkbenchResult_.reset();liveIgnoreWorkbenchRequest_=liveIgnoreWorkbenchGeneration_=liveIgnoreWorkbenchSubmittedEpoch_=0;liveIgnoreWorkbenchRows_->setRowCount(0);fitLiveIgnoreRows(liveIgnoreWorkbenchRows_);liveIgnoreWorkbenchProof_->clear();liveIgnoreWorkbenchStatus_->setText(tr("旧路径观察已失效；请明确读取当前路径。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::liveIgnoreWorkbenchCurrent() const{
    const auto q=liveIgnoreWorkbenchQuery();return q&&!active_&&!pending_&&!liveIgnoreWorkbenchPending_&&liveIgnoreWorkbenchSubmitted_&&liveIgnoreWorkbenchResult_&&liveIgnoreWorkbenchGeneration_==generation_&&liveIgnoreWorkbenchSubmittedEpoch_==liveIgnoreWorkbenchEpoch_&&q->SerializeAsString()==liveIgnoreWorkbenchSubmitted_->SerializeAsString();
}
void MainWindow::updateLiveIgnoreWorkbench(){
    if(!liveIgnoreWorkbenchPage_)return;const bool visible=pages_->currentWidget()==liveIgnoreWorkbenchPage_,scope=liveIgnoreWorkbenchScope();const auto q=liveIgnoreWorkbenchQuery();
    if((liveIgnoreWorkbenchPending_||liveIgnoreWorkbenchResult_)&&(!q||!liveIgnoreWorkbenchSubmitted_||liveIgnoreWorkbenchGeneration_!=generation_||liveIgnoreWorkbenchSubmittedEpoch_!=liveIgnoreWorkbenchEpoch_||q->SerializeAsString()!=liveIgnoreWorkbenchSubmitted_->SerializeAsString()))retireLiveIgnoreWorkbench();
    const bool current=liveIgnoreWorkbenchCurrent();liveIgnoreWorkbenchNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready()&&!repo_.bare()&&repo_.sequence().empty());liveIgnoreWorkbenchPath_->setEnabled(scope);liveIgnoreWorkbenchIndex_->setEnabled(scope);liveIgnoreWorkbenchRun_->setEnabled(q&&!active_&&!pending_);liveIgnoreWorkbenchStop_->setEnabled(visible&&liveIgnoreWorkbenchPending_&&active_&&!pending_&&active_->kind==Kind::LiveIgnoreWorkbench);liveIgnoreWorkbenchLocate_->setEnabled(current&&liveIgnoreWorkbenchResult_->matched_rule());liveIgnoreWorkbenchCopy_->setEnabled(current);liveIgnoreWorkbenchClose_->setEnabled(visible);
    if(visible&&!scope)liveIgnoreWorkbenchStatus_->setText(tr("工作树上下文变化；请重新打开。"));
    else if(visible&&!q&&!liveIgnoreWorkbenchPath_->text().isEmpty())liveIgnoreWorkbenchStatus_->setText(liveIgnoreWorkbenchPath_->text().size()>512?tr("路径超过 512 个字符；未读取。"):tr("路径不符合本地普通相对路径规则；未读取。"));
    if(visible&&!active_&&!pending_)setStatus(liveIgnoreWorkbenchStatus_->text());
}
void MainWindow::submitLiveIgnoreWorkbench(){
    updateLiveIgnoreWorkbench();const auto q=liveIgnoreWorkbenchQuery();if(!q||!liveIgnoreWorkbenchRun_->isEnabled())return;retireLiveIgnoreWorkbench();liveIgnoreWorkbenchPending_=true;liveIgnoreWorkbenchSubmitted_=q;liveIgnoreWorkbenchSubmittedEpoch_=liveIgnoreWorkbenchEpoch_;liveIgnoreWorkbenchGeneration_=generation_+1;liveIgnoreWorkbenchRequest_=id_+1;liveIgnoreWorkbenchStatus_->setText(tr("正在读取当前路径本地规则；未改动来源。"));
    gitdock::v1::Request r;*r.mutable_live_ignore()=*q;queue({Kind::LiveIgnoreWorkbench,std::move(r)});
}
void MainWindow::completeLiveIgnoreWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!liveIgnoreWorkbenchPending_||!liveIgnoreWorkbenchSubmitted_||job.request.request_id()!=liveIgnoreWorkbenchRequest_||job.request.generation()!=liveIgnoreWorkbenchGeneration_)return;
    const auto q=liveIgnoreWorkbenchQuery();auto refuse=[this](const QString &s){retireLiveIgnoreWorkbench();liveIgnoreWorkbenchStatus_->setText(s);updateLiveIgnoreWorkbench();};
    if(!current||!q||liveIgnoreWorkbenchGeneration_!=generation_||liveIgnoreWorkbenchSubmittedEpoch_!=liveIgnoreWorkbenchEpoch_||!job.request.has_live_ignore()||job.request.live_ignore().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=liveIgnoreWorkbenchSubmitted_->SerializeAsString()||!r.has_live_ignore()){refuse(tr("本次未取得当前路径的可核验本地规则。"));return;}
    const auto &v=r.live_ignore();
    if(!v.has_selection()||v.selection().SerializeAsString()!=q->SerializeAsString()||!v.external_rules_excluded()||!v.source_unchanged()||v.head_oid()!=repo_.head_oid()||v.unborn()!=repo_.head_oid().empty()||(v.index_present()?!liveIgnoreHex(v.raw_index_sha256()):(!v.raw_index_sha256().empty()||v.tracked()||!v.unborn()))||
       v.ignored()!=(v.ignored_by_rule()&&(q->ignore_index()||!v.tracked()))||(v.matched_rule()?(!liveIgnoreRuleForPath(qs(q->path()),qs(v.rule_file()))||!v.rule_line()||!liveIgnoreHex(v.rule_file_sha256())||v.pattern().empty()):(!v.rule_file().empty()||v.rule_line()||!v.pattern().empty()||v.masked()||!v.rule_file_sha256().empty()||v.ignored_by_rule()))){refuse(tr("当前路径结果与本地规则范围不一致。"));return;}
    liveIgnoreWorkbenchPending_=false;liveIgnoreWorkbenchResult_=v;
    const auto state=v.tracked()&&!q->ignore_index()?tr("已跟踪"):v.ignored()?tr("被忽略"):v.matched_rule()?tr("匹配但不忽略"):tr("无匹配");
    if(v.matched_rule()){
        liveIgnoreWorkbenchRows_->setRowCount(1);const QStringList cells{qs(v.rule_file()),QString::number(v.rule_line()),qs(v.pattern()),state};
        for(int i=0;i<cells.size();++i){auto *item=new QTableWidgetItem(cells[i]);item->setData(Qt::AccessibleTextRole,cells[i]);item->setToolTip(QStringLiteral("<qt>")+cells[i].toHtmlEscaped()+QStringLiteral("</qt>"));liveIgnoreWorkbenchRows_->setItem(0,i,item);}
    }fitLiveIgnoreRows(liveIgnoreWorkbenchRows_);
    auto yes=[](bool b){return b?QObject::tr("是"):QObject::tr("否");};
    QString proof=tr("当前路径：%1\n实际跟踪：%2；实际文件存在：%3\n忽略索引状态：%4；规则忽略：%5；本次忽略：%6").arg(qs(q->path()),yes(v.tracked()),yes(v.target_present()),yes(q->ignore_index()),yes(v.ignored_by_rule()),yes(v.ignored()));
    if(v.matched_rule())proof+=tr("\n命中：%1 第 %2 行\n本次匹配项（脱敏）：%3\n规则 SHA-256：\n%4").arg(qs(v.rule_file())).arg(v.rule_line()).arg(qs(v.pattern()),qs(v.rule_file_sha256()));
    else proof+=tr("\n没有匹配的本地规则。");
    proof+=v.index_present()?tr("\n索引 SHA-256：\n%1").arg(qs(v.raw_index_sha256())):tr("\n本次未观察到索引。");
    liveIgnoreWorkbenchProof_->setPlainText(proof);liveIgnoreWorkbenchStatus_->setText(tr("本次本地规则与源索引已复核；外部规则排除，未修改来源。"));updateLiveIgnoreWorkbench();
}
