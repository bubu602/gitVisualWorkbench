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
// A validated native identity is split only for presentation. Remove at most
// the single conventional separator before the opening angle bracket; the
// full original and normalized strings remain byte-exact in proof rows.
QPair<QString,QString> mailmapDisplayIdentity(const QString &identity){
    const auto bracket=identity.lastIndexOf('<');auto name=identity.left(bracket);
    if(name.endsWith(' '))name.chop(1);
    return {name,identity.mid(bracket+1,identity.size()-bracket-2)};
}
void mailmapDisplayRows(QTableWidget *table,bool comparison,bool wide){
    if(!table)return;
    const int rowHeight=std::max(comparison?(wide?58:24):(wide?32:27),table->fontMetrics().height()+(comparison?(wide?18:4):8));
    const int headerHeight=std::max(wide?(comparison?39:30):25,table->horizontalHeader()->fontMetrics().height()+6);
    if(table->horizontalHeader()->height()!=headerHeight)table->horizontalHeader()->setFixedHeight(headerHeight);
    if(table->verticalHeader()->defaultSectionSize()!=rowHeight)table->verticalHeader()->setDefaultSectionSize(rowHeight);
    int height=headerHeight+2*table->frameWidth()+2;
    for(int row=0;row<table->rowCount();++row){if(table->rowHeight(row)!=rowHeight)table->setRowHeight(row,rowHeight);height+=table->rowHeight(row);}
    if(table->horizontalScrollBar()->maximum()>0)height+=table->horizontalScrollBar()->sizeHint().height();
    if(table->minimumHeight()!=height||table->maximumHeight()!=height)table->setFixedHeight(height);
}
// Per-page responsive presentation. No shared shell/navigation mutation,
// no change to active query/receipt or to any command.
class MailmapVisualGeometry final:public QObject {
    QPointer<QWidget> page_,heading_;QPointer<QSplitter> split_;QPointer<QTableWidget> comparison_,proof_;
    QVBoxLayout *outer_,*conditions_,*results_;QBoxLayout *options_;bool pending_=false,initialized_=false,wide_=false;int measuredWidth_=0;
    void schedule(){if(pending_)return;pending_=true;QTimer::singleShot(0,this,[this]{pending_=false;arrange();});}
    void arrange(){
        if(!page_||!heading_||!split_||!comparison_||!proof_||!page_->isVisible())return;
        const bool wide=page_->width()>=1160&&page_->height()>=660;
        if(!initialized_||wide!=wide_){
            initialized_=true;wide_=wide;measuredWidth_=0;page_->setProperty("mailmapVisualMode",wide?"wide":"compact");
            outer_->setContentsMargins(wide?28:8,wide?14:8,wide?28:8,wide?14:8);outer_->setSpacing(wide?10:4);
            heading_->setFixedHeight(wide?70:44);options_->setDirection(wide?QBoxLayout::TopToBottom:QBoxLayout::LeftToRight);
            for(auto *pane:{conditions_,results_}){pane->setContentsMargins(wide?12:6,wide?10:6,wide?12:6,wide?10:6);pane->setSpacing(wide?8:3);}
            page_->setStyleSheet(wide?QStringLiteral(
                "QWidget#mailmapPageWorkbench QLabel#title {font-size:28px;}"
                "QWidget#mailmapPageWorkbench QLabel#section {font-size:20px;font-weight:700;}"
                "QWidget#mailmapPageWorkbench QLabel#mailmapProofHeading {font-size:15px;font-weight:600;color:#53637F;}"
                "QWidget#mailmapPageWorkbench QLabel#info {padding:8px;}"
                "QWidget#mailmapPageWorkbench QLineEdit {min-height:32px;}"
                "QWidget#mailmapPageWorkbench QTableWidget#mailmapPageComparison {font-size:17px;gridline-color:#D9E1EE;}"
                "QWidget#mailmapPageWorkbench QHeaderView::section {padding:3px 4px;}"
                "QWidget#mailmapPageWorkbench QTableView::item {padding:2px;}"
            ):QStringLiteral(
                "QWidget#mailmapPageWorkbench QLabel#section {font-size:15px;}"
                "QWidget#mailmapPageWorkbench QLabel#mailmapProofHeading {font-size:13px;font-weight:600;color:#53637F;}"
                "QWidget#mailmapPageWorkbench QLabel#info, QWidget#mailmapPageWorkbench QLabel#mailmapPageStatus, QWidget#mailmapPageWorkbench QLabel#mailmapPageSummary {padding:2px 3px;}"
                "QWidget#mailmapPageWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;}"
                "QWidget#mailmapPageWorkbench QPushButton {padding:4px 8px;}"
                "QWidget#mailmapPageWorkbench QComboBox#mailmapPageSource {min-height:24px;padding:2px 6px;}"
                "QWidget#mailmapPageWorkbench QHeaderView::section {padding:2px 3px;}"
                "QWidget#mailmapPageWorkbench QTableView::item {padding:1px;}"
            ));
        }
        const int available=split_->width()-split_->handleWidth();
        if(available>=600&&available!=measuredWidth_){measuredWidth_=available;const int left=std::clamp(available*(wide?40:43)/100,275,available-310);split_->setSizes({left,available-left});}
        // Minimum measured content widths preserve long literal emails and
        // names via an actual horizontal scrollbar rather than elision.
        const int total=comparison_->viewport()->width();
        if(total>0){
            int widths[3]={wide?std::max(120,total*27/100):56,0,0};
            for(int col=0;col<3;++col){
                int min=std::max(comparison_->fontMetrics().horizontalAdvance(comparison_->horizontalHeaderItem(col)->text()),comparison_->horizontalHeader()->fontMetrics().horizontalAdvance(comparison_->horizontalHeaderItem(col)->text()))+18;
                for(int row=0;row<comparison_->rowCount();++row)if(auto *cell=comparison_->item(row,col))min=std::max(min,comparison_->fontMetrics().horizontalAdvance(cell->text())+12);
                widths[col]=std::max(widths[col],min);
            }
            const int left=std::max(0,total-widths[0]);widths[1]=std::max(widths[1],left/2);widths[2]=std::max(widths[2],left-widths[1]);
            for(int col=0;col<3;++col)if(comparison_->columnWidth(col)!=widths[col])comparison_->setColumnWidth(col,widths[col]);
        }
        mailmapDisplayRows(comparison_,true,wide);mailmapDisplayRows(proof_,false,wide);
    }
public:
    MailmapVisualGeometry(const ReadOnlyQueryFrame &f,QTableWidget *comparison,QTableWidget *proof,QBoxLayout *options)
      :QObject(f.page),page_(f.page),heading_(f.heading),split_(f.split),comparison_(comparison),proof_(proof),outer_(f.outer),conditions_(f.conditions),results_(f.results),options_(options){
        page_->installEventFilter(this);split_->installEventFilter(this);comparison_->viewport()->installEventFilter(this);proof_->viewport()->installEventFilter(this);
        connect(comparison_->model(),&QAbstractItemModel::rowsInserted,this,[this]{schedule();});connect(comparison_->model(),&QAbstractItemModel::rowsRemoved,this,[this]{schedule();});connect(comparison_->model(),&QAbstractItemModel::dataChanged,this,[this]{schedule();});
        connect(comparison_->horizontalScrollBar(),&QScrollBar::rangeChanged,this,[this]{schedule();});connect(proof_->horizontalScrollBar(),&QScrollBar::rangeChanged,this,[this]{schedule();});schedule();
    }
private:
    bool eventFilter(QObject *watched,QEvent *event)override{
        if(event->type()==QEvent::Resize||event->type()==QEvent::Show||event->type()==QEvent::LayoutRequest)schedule();
        return QObject::eventFilter(watched,event);
    }
};
}
void MainWindow::buildMailmapWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("作者身份映射"),QStringLiteral("git check-mailmap"),true);mailmapPagePage_=f.page;f.page->setObjectName("mailmapPageWorkbench");f.page->setAccessibleName(tr("作者身份映射 · 固定提交"));
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *p:{f.conditions,f.results}){p->setContentsMargins(6,6,6,6);p->setSpacing(3);}f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({360,500});auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPixelSize(12);
    auto *conditionHeading=label(tr("查询条件"),"section");f.conditions->addWidget(conditionHeading);
    auto makeId=[&](const QString &title,const char *name){f.conditions->addWidget(label(title));auto *edit=new QLineEdit;edit->setObjectName(name);edit->setAccessibleName(title);edit->setMaxLength(128);edit->setFont(font);edit->setMinimumWidth(0);edit->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);f.conditions->addWidget(edit);return edit;};
    mailmapPageLeft_=makeId(tr("固定提交完整标识"),"mailmapPageLeft");mailmapPageRight_=makeId(tr("输入身份（姓名 <邮箱>）"),"mailmapPageRight");mailmapPageRight_->setMaxLength(512);
    auto *sourceTitle=label(tr("映射来源"));sourceTitle->setObjectName("mailmapSourceTitle");f.conditions->addWidget(sourceTitle);
    mailmapPageSource_=new QComboBox;mailmapPageSource_->setObjectName("mailmapPageSource");mailmapPageSource_->setAccessibleName(tr("映射来源"));mailmapPageSource_->addItem(tr("固定提交中的 .mailmap"),QStringLiteral("fixed-tree-mailmap"));mailmapPageSource_->setEnabled(false);mailmapPageSource_->setAccessibleDescription(tr("仅支持固定提交中的 .mailmap；不读取工作区或配置指定的映射。"));mailmapPageSource_->setToolTip(mailmapPageSource_->accessibleDescription());f.conditions->addWidget(mailmapPageSource_);
    mailmapPageCanonical_=new QCheckBox(tr("规范姓名（固定）"));mailmapPageCanonical_->setObjectName("mailmapPageCanonical");mailmapPageCanonical_->setChecked(true);mailmapPageCanonical_->setEnabled(false);mailmapPageCanonical_->setAccessibleDescription(tr("本页始终展示真实规范身份，不改写历史。"));
    mailmapPageUnmapped_=new QCheckBox(tr("未映射项（保留）"));mailmapPageUnmapped_->setObjectName("mailmapPageUnmapped");mailmapPageUnmapped_->setChecked(true);mailmapPageUnmapped_->setEnabled(false);mailmapPageUnmapped_->setAccessibleDescription(tr("未匹配时始终展示原身份，不隐藏结果。"));
    // Stack the two fixed choices at nominal width, but arrange them on
    // one compact row so the explanatory note and actual status remain in
    // the real viewport without shrinking fonts or concealing a condition.
    auto *fixedOptions=new QBoxLayout(QBoxLayout::LeftToRight);fixedOptions->setSpacing(4);
    fixedOptions->addWidget(mailmapPageCanonical_);fixedOptions->addWidget(mailmapPageUnmapped_);f.conditions->addLayout(fixedOptions);
    auto *info=label(tr("仅固定提交；映射用于展示，不改写原提交身份。"),"info");info->setObjectName("mailmapPageScopeNote");f.conditions->addWidget(info);
    mailmapPageStatus_=label(tr("请选择固定提交并输入身份。"),"info");mailmapPageStatus_->setObjectName("mailmapPageStatus");mailmapPageStatus_->setTextFormat(Qt::PlainText);mailmapPageStatus_->setWordWrap(true);f.conditions->addWidget(mailmapPageStatus_);f.conditions->addStretch();
    auto *resultHeading=label(tr("映射结果"),"section");resultHeading->setObjectName("mailmapResultHeading");f.results->addWidget(resultHeading);mailmapPageSummary_=label(tr("尚未取得当前映射。"),"info");mailmapPageSummary_->setObjectName("mailmapPageSummary");mailmapPageSummary_->setTextFormat(Qt::PlainText);mailmapPageSummary_->setWordWrap(true);f.results->addWidget(mailmapPageSummary_);
    mailmapPageComparison_=new QTableWidget(0,3,f.results->parentWidget());mailmapPageComparison_->setObjectName("mailmapPageComparison");mailmapPageComparison_->setAccessibleName(tr("映射结果：字段、原记录、规范值"));mailmapPageComparison_->setHorizontalHeaderLabels({tr("字段"),tr("原记录"),tr("规范值")});mailmapPageComparison_->setEditTriggers(QAbstractItemView::NoEditTriggers);mailmapPageComparison_->setSelectionMode(QAbstractItemView::NoSelection);mailmapPageComparison_->verticalHeader()->hide();mailmapPageComparison_->horizontalHeader()->setSectionResizeMode(QHeaderView::Fixed);mailmapPageComparison_->setTextElideMode(Qt::ElideNone);mailmapPageComparison_->setWordWrap(false);mailmapPageComparison_->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);mailmapPageComparison_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);f.results->addWidget(mailmapPageComparison_);
    auto *proofHeading=label(tr("固定提交证据 · 完整值"),"mailmapProofHeading");f.results->addWidget(proofHeading);
    mailmapPageRows_=new QTableWidget(0,2,f.results->parentWidget());mailmapPageRows_->setObjectName("mailmapPageRows");mailmapPageRows_->setAccessibleName(tr("固定提交证据：完整标识与身份"));mailmapPageRows_->setHorizontalHeaderLabels({tr("字段"),tr("完整内容")});mailmapPageRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);mailmapPageRows_->setSelectionMode(QAbstractItemView::NoSelection);mailmapPageRows_->verticalHeader()->hide();mailmapPageRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);mailmapPageRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);mailmapPageRows_->horizontalHeader()->setStretchLastSection(true);mailmapPageRows_->setTextElideMode(Qt::ElideNone);mailmapPageRows_->setWordWrap(false);mailmapPageRows_->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);mailmapPageRows_->setFont(font);mailmapPageRows_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);mailmapPageRows_->ensurePolished();mailmapPageRows_->horizontalHeader()->ensurePolished();mailmapPageRows_->verticalHeader()->setDefaultSectionSize(std::max(27,mailmapPageRows_->fontMetrics().height()+8));f.results->addWidget(mailmapPageRows_);f.results->addStretch();
    mailmapPageCopyLeft_=button(tr("复制规范身份"));f.resultActions->addStretch();f.resultActions->addWidget(mailmapPageCopyLeft_);mailmapPageRaw_=button(tr("原始输出（未采集）"));mailmapPageRaw_->setEnabled(false);
    auto *command=commandPreviewLabel(tr("固定提交 · check-mailmap · 不改写身份或历史"),"mailmapPageCommand");command->setWordWrap(false);auto *scroll=commandPreviewPane(command,"mailmapPageCommandScroll");f.actions->addWidget(scroll,1);scroll->ensurePolished();command->ensurePolished();scroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);scroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+scroll->horizontalScrollBar()->sizeHint().height()+2);
    f.actions->addWidget(mailmapPageRaw_);mailmapPageClose_=button(tr("返回历史"));f.actions->addWidget(mailmapPageClose_);mailmapPageRun_=button(tr("检查映射"),true);f.actions->addWidget(mailmapPageRun_);pages_->addWidget(f.page);new MailmapVisualGeometry(f,mailmapPageComparison_,mailmapPageRows_,fixedOptions);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,mailmapPageNav_,pages_,f.page);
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
    mailmapPageRows_->setRowCount(0);mailmapPageComparison_->setRowCount(0);mailmapPageSummary_->setText(tr("尚未取得当前映射。"));mailmapPageStatus_->setText(tr("选择变化；需要明确重新检查。"));if(own){++generation_;cancelActive();}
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
    const auto original=mailmapDisplayIdentity(qs(q->identity())),canonical=mailmapDisplayIdentity(qs(v.normalized()));
    const auto displayName=[this](const QString &name){return name.isEmpty()?tr("（未提供姓名）"):name;};
    const QStringList comparisonKeys{tr("姓名"),tr("邮箱"),tr("来源")};
    const QStringList originals{displayName(original.first),original.second,blob.empty()?tr("固定提交无 .mailmap"):QStringLiteral(".mailmap")};
    const QStringList canonicals{displayName(canonical.first),canonical.second,v.mapped()?tr("已映射"):tr("未映射")};
    mailmapPageComparison_->setRowCount(3);
    for(int i=0;i<3;++i)for(int j=0;j<3;++j){const auto text=j==0?comparisonKeys.at(i):j==1?originals.at(i):canonicals.at(i);auto *cell=new QTableWidgetItem(text);
        cell->setData(Qt::UserRole,text);cell->setData(Qt::AccessibleTextRole,text);cell->setToolTip(QStringLiteral("<qt>")+text.toHtmlEscaped()+QStringLiteral("</qt>"));
        if(j==2&&i<2&&originals.at(i)!=canonicals.at(i)&&v.mapped()){cell->setForeground(QColor("#164FEB"));cell->setBackground(QColor("#E5EEFF"));}
        if(j==2&&i==2){cell->setForeground(QColor(v.mapped()?"#067A50":"#53637F"));cell->setBackground(QColor(v.mapped()?"#DFF4E9":"#F4F8FF"));}
        mailmapPageComparison_->setItem(i,j,cell);
    }
    const bool wide=mailmapPagePage_->property("mailmapVisualMode").toString()==QStringLiteral("wide");mailmapDisplayRows(mailmapPageComparison_,true,wide);mailmapDisplayRows(mailmapPageRows_,false,wide);
    mailmapPageSummary_->setText(v.mapped()?tr("已映射；仅展示固定提交的规范身份。未改写历史。"):tr("未映射；完整保留原身份。"));
    mailmapPageStatus_->setText(tr("已取得固定提交身份映射；只读查询，未改变分支、索引或工作树。"));updateMailmapWorkbench();
}
