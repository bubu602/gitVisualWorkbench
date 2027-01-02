// GD108: exact two immutable tree objects in the live read-only shell.
// The existing tree/index and quick history dialogs remain distinct.
namespace {
bool sameTreeCompareScope(gitdock::v1::TreeIndexDiffQuery a,gitdock::v1::TreeIndexDiffQuery b){a.clear_path_key();b.clear_path_key();return a.SerializeAsString()==b.SerializeAsString();}
bool validTreeCompareRows(const gitdock::v1::TreeIndexDiffResult &v,const std::string &format){
    using namespace gitdock::v1;
    const size_t width=format=="sha1"?40:format=="sha256"?64:0;if(!width||v.rows_size()>256)return false;
    const auto mode=[](uint32_t m){return m==0100644||m==0100755||m==0120000||m==0160000;};
    const auto side=[&](uint32_t m,const std::string &id){return m==0?id==std::string(width,'0'):mode(m)&&queryPageOid(id,format);};
    QSet<QByteArray> seen;
    for(const auto &row:v.rows()){
        if(!row.has_change())return false;const auto &c=row.change();const auto key=QByteArray::fromStdString(c.path_key());
        if(key.isEmpty()||key.size()>4096||key.contains(char(0))||seen.contains(key)||c.display_path().size()>16384||!side(c.old_mode(),c.old_oid())||!side(c.new_mode(),c.new_oid()))return false;seen.insert(key);
        if(c.kind()==STAGED_ADDED){if(c.old_mode()!=0||c.new_mode()==0)return false;}
        else if(c.kind()==STAGED_DELETED){if(c.old_mode()==0||c.new_mode()!=0)return false;}
        else if(c.kind()==STAGED_MODIFIED||c.kind()==STAGED_TYPE_CHANGED){if(!c.old_mode()||!c.new_mode())return false;}
        else return false;
        if(row.has_stat()&&(row.stat().path_key()!=c.path_key()||row.stat().display_path()!=c.display_path()||(row.stat().binary()&&(row.stat().added()||row.stat().deleted()))))return false;
    }return true;
}

struct TreeCompareSplitLine {QString leftNumber,leftText,rightNumber,rightText;int kind=0;}; // 0 context, 1 deletion, 2 addition, 3 native hunk header
// Presentation only: parse the already verified, sanitized native selected-file
// patch. No native read, re-query, decoding fallback or invented alignment.
std::optional<QVector<TreeCompareSplitLine>> parseTreeCompareSplit(const gitdock::v1::TreeIndexDiffResult &v,int selected){
    using namespace gitdock::v1;
    if(selected<0||selected>=v.rows_size()||!v.has_selection()||v.selection().path_key()!=v.rows(selected).change().path_key())return {};
    const auto &row=v.rows(selected);const auto &c=row.change();
    if(!row.has_stat()||row.stat().binary()||c.kind()==STAGED_TYPE_CHANGED)return {};
    const auto regular=[](uint32_t mode){return mode==0100644||mode==0100755;};
    const bool added=c.kind()==STAGED_ADDED,deleted=c.kind()==STAGED_DELETED;
    if((!added&&!regular(c.old_mode()))||(!deleted&&!regular(c.new_mode()))||(!added&&!deleted&&c.old_mode()!=c.new_mode()))return {};
    const auto path=qs(c.path_key()),raw=qs(v.patch());
    static const QRegularExpression safePath(QStringLiteral("^[A-Za-z0-9_./-]+$"));
    if(!safePath.match(path).hasMatch()||raw.size()>65536||!raw.endsWith('\n')||raw.contains('\r'))return {};
    auto lines=raw.split('\n',Qt::KeepEmptyParts);lines.removeLast();
    if(lines.size()<5||lines.first()!=QStringLiteral("diff --git a/%1 b/%1").arg(path))return {};
    int i=1;
    auto modeText=[](uint32_t mode){return QString::number(mode,8).rightJustified(6,'0');};
    if(added||deleted){
        const auto expected=added?QStringLiteral("new file mode ")+modeText(c.new_mode()):QStringLiteral("deleted file mode ")+modeText(c.old_mode());
        if(i>=lines.size()||lines.at(i++)!=expected)return {};
    }
    static const QRegularExpression indexRx(QStringLiteral("^index ([0-9a-f]{4,64})\\.\\.([0-9a-f]{4,64})(?: ([0-7]{6}))?$"));
    if(i>=lines.size())return {};const auto index=indexRx.match(lines.at(i++));
    if(!index.hasMatch()||!qs(c.old_oid()).startsWith(index.captured(1))||!qs(c.new_oid()).startsWith(index.captured(2))||
       ((!added&&!deleted)&&index.captured(3)!=modeText(c.old_mode()))||((added||deleted)&&!index.captured(3).isEmpty()))return {};
    const auto left=added?QStringLiteral("/dev/null"):QStringLiteral("a/")+path,right=deleted?QStringLiteral("/dev/null"):QStringLiteral("b/")+path;
    if(i+2>lines.size()||lines.at(i++)!=QStringLiteral("--- ")+left||lines.at(i++)!=QStringLiteral("+++ ")+right)return {};
    static const QRegularExpression hunkRx(QStringLiteral("^@@ -([0-9]+)(?:,([0-9]+))? \\+([0-9]+)(?:,([0-9]+))? @@(?: .*)?$"));
    QVector<TreeCompareSplitLine> out;qulonglong adds=0,dels=0,priorLeft=1,priorRight=1;int hunkCount=0;
    auto integer=[](const QString &value,qulonglong fallback,qulonglong limit)->std::optional<qulonglong>{
        if(value.isEmpty())return fallback;bool ok=false;const auto n=value.toULongLong(&ok);if(!ok||n>limit||QString::number(n)!=value)return {};return n;
    };
    while(i<lines.size()){
        const auto header=lines.at(i++);const auto hm=hunkRx.match(header);if(!hm.hasMatch()||out.size()>=4096)return {};
        const auto a=integer(hm.captured(1),0,1000000000),b=integer(hm.captured(2),1,4096),c0=integer(hm.captured(3),0,1000000000),e=integer(hm.captured(4),1,4096);
        if(!a||!b||!c0||!e||(!*b&&!*e)||(*b&&!*a)||(*e&&!*c0))return {};
        ++hunkCount;
        // Created/deleted regular files must be represented by exactly one
        // whole-file hunk. The nonexistent side has the literal zero anchor
        // and count; the present side starts at one and covers its numstat.
        if(added&&(hunkCount!=1||*a!=0||*b!=0||*c0!=1||*e!=row.stat().added()||row.stat().deleted()!=0))return {};
        if(deleted&&(hunkCount!=1||*c0!=0||*e!=0||*a!=1||*b!=row.stat().deleted()||row.stat().added()!=0))return {};
        // Unified zero-count ranges anchor AFTER the given line. Normalize
        // to next-line positions; omitted unchanged gaps between hunks must
        // be equal on both sides (including the omitted leading context).
        const qulonglong oldBegin=*a+(*b==0?1:0),newBegin=*c0+(*e==0?1:0);
        if(oldBegin<priorLeft||newBegin<priorRight||oldBegin-priorLeft!=newBegin-priorRight)return {};
        out.append(TreeCompareSplitLine{{},header,{},{},3});
        qulonglong old=*a,fresh=*c0,oldUsed=0,newUsed=0;
        while(oldUsed<*b||newUsed<*e){
            if(i>=lines.size()||out.size()>=4096)return {};const auto line=lines.at(i++);if(line.isEmpty())return {};
            const auto marker=line.at(0);const auto body=line.mid(1);
            if(marker==' '&&oldUsed<*b&&newUsed<*e){out.append(TreeCompareSplitLine{QString::number(old++),body,QString::number(fresh++),body,0});++oldUsed;++newUsed;}
            else if(marker=='-'&&oldUsed<*b){out.append(TreeCompareSplitLine{QString::number(old++),QStringLiteral("- ")+body,{},{},1});++oldUsed;++dels;}
            else if(marker=='+'&&newUsed<*e){out.append(TreeCompareSplitLine{{},{},QString::number(fresh++),QStringLiteral("+ ")+body,2});++newUsed;++adds;}
            else return {};
        }
        priorLeft=oldBegin+*b;priorRight=newBegin+*e;
    }
    // Every native hunk count and selected-path numstat agree. Unsupported
    // binary, mode-only, no-newline markers or malformed text retain unified.
    if(out.isEmpty()||(!adds&&!dels)||adds!=row.stat().added()||dels!=row.stat().deleted())return {};
    return out;
}
class TreeCompareViewGeometry final:public QObject{
    QPointer<QWidget> page_,stack_;
    std::function<void()> refresh_;bool scheduled_=false;
    void schedule(){if(scheduled_)return;scheduled_=true;QTimer::singleShot(0,this,[this]{scheduled_=false;if(page_&&stack_)refresh_();});}
public:
    TreeCompareViewGeometry(QWidget *page,QWidget *stack,std::function<void()> refresh):QObject(page),page_(page),stack_(stack),refresh_(std::move(refresh)){
        page->installEventFilter(this);stack->installEventFilter(this);
    }
    bool eventFilter(QObject *object,QEvent *event) override{
        if((object==page_.data()||object==stack_.data())&&(event->type()==QEvent::Resize||event->type()==QEvent::Show))schedule();
        return QObject::eventFilter(object,event);
    }
};
void fitTreeCompareRows(QTableWidget *table){
    if(!table)return;
    const int visibleCount=std::min(3,table->rowCount());int height=table->horizontalHeader()->sizeHint().height()+2*table->frameWidth()+table->horizontalScrollBar()->sizeHint().height()+2;
    for(int i=0;i<visibleCount;++i)height+=table->rowHeight(i);
    if(table->rowCount()<=3)table->setFixedHeight(height);
    else{table->setMaximumHeight(QWIDGETSIZE_MAX);table->setMinimumHeight(height);}
}
}
void MainWindow::buildTreeCompareWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("树对象比较"),QStringLiteral("git diff-tree"));treeCompareWorkbench_=f.page;f.page->setObjectName("treeCompareWorkbench");f.page->setAccessibleName(tr("树对象比较"));
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);
    for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,6,6,6);pane->setSpacing(4);}
    f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.page->setStyleSheet(QStringLiteral(
        "QWidget#treeCompareWorkbench QLabel#section {font-size:15px;}"
        "QWidget#treeCompareWorkbench QLabel#info, QWidget#treeCompareWorkbench QLabel#treeCompareWorkbenchStatus, QWidget#treeCompareWorkbench QLabel#treeCompareWorkbenchSummary {padding:3px 4px;}"
        "QWidget#treeCompareWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;}"
        "QWidget#treeCompareWorkbench QPushButton {padding:4px 8px;}"
        "QWidget#treeCompareWorkbench QLineEdit {padding:3px 6px;}"
        "QWidget#treeCompareWorkbench QHeaderView::section {padding:3px 4px;}"
        "QWidget#treeCompareWorkbench QTableView::item {padding:2px;}"));
    // Page-local layout: fixed two-end selectors above the file list and
    // selected native diff. The common shell and all other pages are unchanged.
    f.split->setStretchFactor(0,0);f.split->setStretchFactor(1,1);f.split->setSizes({410,840});
    auto oidFont=QFontDatabase::systemFont(QFontDatabase::FixedFont);oidFont.setPixelSize(13);
    auto *selectors=new QWidget(f.page);selectors->setObjectName("treeCompareWorkbenchSelectors");auto *selectorLayout=new QHBoxLayout(selectors);selectorLayout->setContentsMargins(6,2,6,4);selectorLayout->setSpacing(12);
    auto input=[&](const QString &name,const QString &caption){auto *pane=new QWidget(selectors);auto *col=column(pane,0);col->setSpacing(3);col->addWidget(label(caption));auto *field=new QLineEdit(pane);field->setObjectName(name);field->setFont(oidFont);field->setMinimumWidth(0);field->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);field->setPlaceholderText(tr("完整树对象 ID"));col->addWidget(field);selectorLayout->addWidget(pane,1);return field;};
    treeCompareWorkbenchLeft_=input("treeCompareWorkbenchLeft",tr("原始树"));auto *arrow=label(QStringLiteral("→"));arrow->setStyleSheet(QStringLiteral("color:#164FEB;font-size:20px;"));selectorLayout->addWidget(arrow,0,Qt::AlignBottom);treeCompareWorkbenchRight_=input("treeCompareWorkbenchRight",tr("目标树"));
    f.outer->insertWidget(f.outer->indexOf(f.split),selectors);f.outer->insertWidget(f.outer->indexOf(f.split),line());
    auto *heading=new QHBoxLayout;heading->setSpacing(4);heading->addWidget(label(tr("目录树差异"),"section"));treeCompareWorkbenchSummary_=label(tr("尚未比较"));treeCompareWorkbenchSummary_->setObjectName("treeCompareWorkbenchSummary");heading->addWidget(treeCompareWorkbenchSummary_,1);f.conditions->addLayout(heading);
    treeCompareWorkbenchRows_=new QTableWidget(0,4,f.results->parentWidget());treeCompareWorkbenchRows_->setObjectName("treeCompareWorkbenchRows");treeCompareWorkbenchRows_->setHorizontalHeaderLabels({tr("文件"),tr("类型"),tr("新增"),tr("删除")});treeCompareWorkbenchRows_->setSelectionBehavior(QAbstractItemView::SelectRows);treeCompareWorkbenchRows_->setSelectionMode(QAbstractItemView::SingleSelection);treeCompareWorkbenchRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);treeCompareWorkbenchRows_->verticalHeader()->hide();treeCompareWorkbenchRows_->horizontalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);treeCompareWorkbenchRows_->setTextElideMode(Qt::ElideNone);treeCompareWorkbenchRows_->setWordWrap(false);treeCompareWorkbenchRows_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);treeCompareWorkbenchRows_->ensurePolished();treeCompareWorkbenchRows_->horizontalHeader()->ensurePolished();const int rowHeight=std::max(27,treeCompareWorkbenchRows_->fontMetrics().height()+8);treeCompareWorkbenchRows_->verticalHeader()->setDefaultSectionSize(rowHeight);treeCompareWorkbenchRows_->verticalHeader()->setMinimumSectionSize(rowHeight);fitTreeCompareRows(treeCompareWorkbenchRows_);f.conditions->addWidget(treeCompareWorkbenchRows_,0);
    treeCompareWorkbenchIgnore_=new QCheckBox(tr("忽略空白"));treeCompareWorkbenchIgnore_->setObjectName("treeCompareWorkbenchIgnore");f.conditions->addWidget(treeCompareWorkbenchIgnore_);
    treeCompareWorkbenchStatus_=label(tr("请选择两端完整树对象 ID。"),"info");treeCompareWorkbenchStatus_->setObjectName("treeCompareWorkbenchStatus");treeCompareWorkbenchStatus_->setTextFormat(Qt::PlainText);treeCompareWorkbenchStatus_->setWordWrap(true);f.conditions->addWidget(treeCompareWorkbenchStatus_);f.conditions->addStretch();
    auto *diffHeading=new QHBoxLayout;diffHeading->setSpacing(4);treeCompareWorkbenchSelected_=label(tr("所选文件"),"section");treeCompareWorkbenchSelected_->setObjectName("treeCompareWorkbenchSelected");treeCompareWorkbenchSelected_->setTextFormat(Qt::PlainText);treeCompareWorkbenchSelected_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Preferred);diffHeading->addWidget(treeCompareWorkbenchSelected_,1);
    treeCompareWorkbenchSplitMode_=button(tr("并排"));treeCompareWorkbenchSplitMode_->setObjectName("treeCompareWorkbenchSplitMode");treeCompareWorkbenchSplitMode_->setCheckable(true);
    treeCompareWorkbenchUnifiedMode_=button(tr("统一"));treeCompareWorkbenchUnifiedMode_->setObjectName("treeCompareWorkbenchUnifiedMode");treeCompareWorkbenchUnifiedMode_->setCheckable(true);diffHeading->addWidget(treeCompareWorkbenchSplitMode_);diffHeading->addWidget(treeCompareWorkbenchUnifiedMode_);f.results->addLayout(diffHeading);
    treeCompareWorkbenchViews_=new QStackedWidget(f.results->parentWidget());treeCompareWorkbenchViews_->setObjectName("treeCompareWorkbenchViews");treeCompareWorkbenchViews_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);treeCompareWorkbenchViews_->setMinimumWidth(0);
    treeCompareWorkbenchPatch_=new QPlainTextEdit(treeCompareWorkbenchViews_);treeCompareWorkbenchPatch_->setObjectName("treeCompareWorkbenchPatch");treeCompareWorkbenchPatch_->setAccessibleName(tr("原生统一差异（脱敏后原文）"));treeCompareWorkbenchPatch_->setReadOnly(true);treeCompareWorkbenchPatch_->setFont(oidFont);treeCompareWorkbenchPatch_->setLineWrapMode(QPlainTextEdit::NoWrap);treeCompareWorkbenchPatch_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);treeCompareWorkbenchPatch_->ensurePolished();treeCompareWorkbenchPatch_->setMinimumHeight(10*treeCompareWorkbenchPatch_->fontMetrics().lineSpacing()+int(2*treeCompareWorkbenchPatch_->document()->documentMargin())+2*treeCompareWorkbenchPatch_->frameWidth()+treeCompareWorkbenchPatch_->horizontalScrollBar()->sizeHint().height()+2);treeCompareWorkbenchPatch_->setPlaceholderText(tr("选择实际差异文件后显式读取。"));treeCompareWorkbenchViews_->addWidget(treeCompareWorkbenchPatch_);
    treeCompareWorkbenchSplit_=new QTableWidget(0,4,treeCompareWorkbenchViews_);treeCompareWorkbenchSplit_->setObjectName("treeCompareWorkbenchSplit");treeCompareWorkbenchSplit_->setAccessibleName(tr("原生差异块的并排行号与内容"));treeCompareWorkbenchSplit_->setHorizontalHeaderLabels({tr("行号"),tr("原始内容"),tr("行号"),tr("比较内容")});treeCompareWorkbenchSplit_->setFont(oidFont);
    treeCompareWorkbenchSplit_->setEditTriggers(QAbstractItemView::NoEditTriggers);treeCompareWorkbenchSplit_->setSelectionMode(QAbstractItemView::NoSelection);treeCompareWorkbenchSplit_->setWordWrap(false);treeCompareWorkbenchSplit_->setTextElideMode(Qt::ElideNone);treeCompareWorkbenchSplit_->setShowGrid(false);treeCompareWorkbenchSplit_->verticalHeader()->hide();treeCompareWorkbenchSplit_->verticalHeader()->setSectionResizeMode(QHeaderView::Fixed);treeCompareWorkbenchSplit_->verticalHeader()->setDefaultSectionSize(std::max(23,treeCompareWorkbenchSplit_->fontMetrics().height()+6));treeCompareWorkbenchSplit_->horizontalHeader()->setSectionResizeMode(QHeaderView::Fixed);treeCompareWorkbenchSplit_->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);treeCompareWorkbenchSplit_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Expanding);treeCompareWorkbenchSplit_->setMinimumWidth(0);treeCompareWorkbenchViews_->addWidget(treeCompareWorkbenchSplit_);f.results->addWidget(treeCompareWorkbenchViews_,2);
    treeCompareWorkbenchModeNote_=label(tr("固定递归，不识别重命名；未读取实际索引或工作区。"),"info");treeCompareWorkbenchModeNote_->setObjectName("treeCompareWorkbenchModeNote");treeCompareWorkbenchModeNote_->setTextFormat(Qt::PlainText);treeCompareWorkbenchModeNote_->setWordWrap(true);f.results->addWidget(treeCompareWorkbenchModeNote_);
    connect(treeCompareWorkbenchSplitMode_,&QPushButton::clicked,this,[this]{treeCompareWorkbenchPreferSplit_=true;refreshTreeCompareWorkbenchMode();});
    connect(treeCompareWorkbenchUnifiedMode_,&QPushButton::clicked,this,[this]{treeCompareWorkbenchPreferSplit_=false;refreshTreeCompareWorkbenchMode();});
    new TreeCompareViewGeometry(f.page,treeCompareWorkbenchViews_,[this]{refreshTreeCompareWorkbenchMode();});
    treeCompareWorkbenchSwap_=button(tr("交换两端"));treeCompareWorkbenchSwap_->setObjectName("treeCompareWorkbenchSwap");f.resultActions->addWidget(treeCompareWorkbenchSwap_);f.resultActions->addStretch();
    treeCompareWorkbenchPatchRun_=button(tr("显示差异块"));treeCompareWorkbenchPatchRun_->setObjectName("treeCompareWorkbenchPatchRun");f.resultActions->addWidget(treeCompareWorkbenchPatchRun_);
    auto *command=commandPreviewLabel(tr("git diff-tree · 固定递归 · 不识别重命名 · 只读"),"treeCompareWorkbenchCommand");command->setWordWrap(false);auto *commandScroll=commandPreviewPane(command,"treeCompareWorkbenchCommandScroll");f.actions->addWidget(commandScroll,1);commandScroll->ensurePolished();command->ensurePolished();commandScroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);commandScroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+commandScroll->horizontalScrollBar()->sizeHint().height()+2);
    treeCompareWorkbenchClose_=button(tr("返回历史"));treeCompareWorkbenchClose_->setObjectName("treeCompareWorkbenchClose");f.actions->addWidget(treeCompareWorkbenchClose_);
    treeCompareWorkbenchRun_=button(tr("比较"),true);treeCompareWorkbenchRun_->setObjectName("treeCompareWorkbenchRun");f.actions->addWidget(treeCompareWorkbenchRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,treeCompareWorkbenchNav_,pages_,f.page);
    for(auto *field:{treeCompareWorkbenchLeft_,treeCompareWorkbenchRight_})connect(field,&QLineEdit::textChanged,this,[this,field](const QString &value){const bool exact=hasRepo_&&queryPageOid(utf8(value),repo_.object_format());field->setAccessibleDescription(exact?value:QString{});field->setToolTip(exact?QStringLiteral("<qt>")+value.toHtmlEscaped()+QStringLiteral("</qt>"):QString{});invalidateTreeCompareWorkbench();updateTreeCompareWorkbench();});
    connect(treeCompareWorkbenchIgnore_,&QCheckBox::toggled,this,[this]{invalidateTreeCompareWorkbench();updateTreeCompareWorkbench();});
    connect(treeCompareWorkbenchRows_,&QTableWidget::itemSelectionChanged,this,[this]{if(treeCompareWorkbenchPainting_)return;if(treeCompareWorkbenchPending_){invalidateTreeCompareWorkbench();updateTreeCompareWorkbench();return;}clearTreeCompareWorkbenchPatch();if(treeCompareWorkbenchCurrent()){treeCompareWorkbenchStatus_->setText(tr("选择变化；请显式读取所选差异块。"));setStatus(treeCompareWorkbenchStatus_->text());}updateTreeCompareWorkbench();});
    connect(treeCompareWorkbenchRun_,&QPushButton::clicked,this,[this]{submitTreeCompareWorkbench(false);});
    connect(treeCompareWorkbenchPatchRun_,&QPushButton::clicked,this,[this]{submitTreeCompareWorkbench(true);});
    connect(treeCompareWorkbenchSwap_,&QPushButton::clicked,this,[this]{if(!treeCompareWorkbenchQuery()||active_||pending_||pages_->currentWidget()!=treeCompareWorkbench_)return;const auto left=treeCompareWorkbenchLeft_->text(),right=treeCompareWorkbenchRight_->text();treeCompareWorkbenchLeft_->setText(right);treeCompareWorkbenchRight_->setText(left);invalidateTreeCompareWorkbench();treeCompareWorkbenchStatus_->setText(tr("已交换两端，请显式重新比较。"));setStatus(treeCompareWorkbenchStatus_->text());updateTreeCompareWorkbench();});
    connect(treeCompareWorkbenchClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==treeCompareWorkbench_;if(treeCompareWorkbenchVisible_&&!now)invalidateTreeCompareWorkbench();treeCompareWorkbenchVisible_=now;updateTreeCompareWorkbench();});
    updateTreeCompareWorkbench();
}

void MainWindow::clearTreeCompareWorkbenchPatch(){
    if(!treeCompareWorkbenchPatch_)return;
    treeCompareWorkbenchPatch_->clear();treeCompareWorkbenchSplit_->clearSpans();treeCompareWorkbenchSplit_->setRowCount(0);
    treeCompareWorkbenchSelected_->setText(tr("所选文件"));treeCompareWorkbenchSelected_->setToolTip({});treeCompareWorkbenchSelected_->setAccessibleDescription({});
    refreshTreeCompareWorkbenchMode();
}
bool MainWindow::populateTreeCompareWorkbenchSplit(const gitdock::v1::TreeIndexDiffResult &v,int selected){
    auto *table=treeCompareWorkbenchSplit_;table->clearSpans();table->setRowCount(0);
    const auto parsed=parseTreeCompareSplit(v,selected);if(!parsed){refreshTreeCompareWorkbenchMode();return false;}
    table->setRowCount(parsed->size());
    const QColor removedBg("#FCE8E8"),removedFg("#A62431"),addedBg("#E0F5E9"),addedFg("#146B48"),neutralBg("#F0F4FB"),neutralFg("#50617B");
    for(int i=0;i<parsed->size();++i){
        const auto &r=parsed->at(i);
        if(r.kind==3){
            auto *item=new QTableWidgetItem(r.leftText);item->setData(Qt::UserRole,r.kind);item->setBackground(neutralBg);item->setForeground(neutralFg);table->setItem(i,0,item);table->setSpan(i,0,1,4);continue;
        }
        const QStringList fields{r.leftNumber,r.leftText,r.rightNumber,r.rightText};
        for(int col=0;col<4;++col){
            auto *item=new QTableWidgetItem(fields.at(col));item->setData(Qt::UserRole,r.kind);item->setToolTip(QStringLiteral("<qt>")+fields.at(col).toHtmlEscaped()+QStringLiteral("</qt>"));
            if(col%2==0)item->setTextAlignment(Qt::AlignRight|Qt::AlignVCenter);
            if((r.kind==1&&col<2)||(r.kind==2&&col>=2)){item->setBackground(r.kind==1?removedBg:addedBg);item->setForeground(r.kind==1?removedFg:addedFg);}
            else if(col%2==0)item->setForeground(neutralFg);
            table->setItem(i,col,item);
        }
    }
    table->verticalScrollBar()->setValue(0);table->horizontalScrollBar()->setValue(0);
    refreshTreeCompareWorkbenchMode();return true;
}
void MainWindow::refreshTreeCompareWorkbenchMode(){
    if(!treeCompareWorkbenchViews_||!treeCompareWorkbenchSplitMode_||!treeCompareWorkbenchUnifiedMode_)return;
    const bool parsed=treeCompareWorkbenchSplit_->rowCount()>0;
    // Keep both complete columns usable at nominal wide geometry. Compact
    // views use the exact original native text, even if split was preferred.
    const bool wide=treeCompareWorkbench_->width()>=1160&&treeCompareWorkbenchViews_->width()>=640;
    const bool split=parsed&&wide&&treeCompareWorkbenchPreferSplit_;
    treeCompareWorkbenchViews_->setCurrentWidget(split?static_cast<QWidget*>(treeCompareWorkbenchSplit_):static_cast<QWidget*>(treeCompareWorkbenchPatch_));
    treeCompareWorkbenchSplitMode_->setEnabled(parsed&&wide);treeCompareWorkbenchSplitMode_->setChecked(split);
    treeCompareWorkbenchUnifiedMode_->setEnabled(!treeCompareWorkbenchPatch_->toPlainText().isEmpty());treeCompareWorkbenchUnifiedMode_->setChecked(!split);
    treeCompareWorkbenchSplitMode_->setToolTip(!parsed?tr("没有可严格解析的文本差异块；保留原生统一输出。"):!wide?tr("窄窗口使用完整统一差异；扩大窗口后可切换并排。"):tr("并排行号只来自原生差异块，不猜测修改行对应关系。"));
    treeCompareWorkbenchModeNote_->setText(split?tr("仅按原生差异块展示行号和内容：上下文共享，新增/删除独立排列；不读取工作区。"):parsed&&!wide?tr("窄窗口：完整统一差异；扩大窗口可并排查看。"):tr("固定递归，不识别重命名；统一视图保留原生脱敏文本，不读取工作区。"));
    if(split){
        auto *table=treeCompareWorkbenchSplit_;int number=48;
        for(int i=0;i<table->rowCount();++i)if(table->columnSpan(i,0)==1)for(int col:{0,2})if(auto *item=table->item(i,col))number=std::max(number,table->fontMetrics().horizontalAdvance(item->text())+12);
        int content=std::max(210,(table->viewport()->width()-2*number-4)/2);
        for(int i=0;i<table->rowCount();++i)for(int col:{1,3})if(auto *item=table->item(i,col))content=std::max(content,table->fontMetrics().horizontalAdvance(item->text())+14);
        table->setColumnWidth(0,number);table->setColumnWidth(1,content);table->setColumnWidth(2,number);table->setColumnWidth(3,content);
    }
}
void MainWindow::openTreeCompareWorkbench(){
    if(!hasRepo_||active_||pending_||pages_->currentWidget()==treeCompareWorkbench_)return;leavePreview();invalidateTreeCompareWorkbench();
    treeCompareWorkbenchLeft_->clear();treeCompareWorkbenchRight_->clear();treeCompareWorkbenchIgnore_->setChecked(false);
    pages_->setCurrentWidget(treeCompareWorkbench_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(treeCompareWorkbenchNav_,0,6);
    treeCompareWorkbenchStatus_->setText(tr("请选择两端完整树对象 ID，未运行比较。"));setStatus(treeCompareWorkbenchStatus_->text());updateTreeCompareWorkbench();
}
std::optional<gitdock::v1::TreeIndexDiffQuery> MainWindow::treeCompareWorkbenchQuery()const{
    if(!hasRepo_||!treeCompareWorkbench_)return std::nullopt;const auto left=utf8(treeCompareWorkbenchLeft_->text()),right=utf8(treeCompareWorkbenchRight_->text());
    if(!queryPageOid(left,repo_.object_format())||!queryPageOid(right,repo_.object_format()))return std::nullopt;
    gitdock::v1::TreeIndexDiffQuery q;q.set_tree_id(repo_.tree_id());q.set_mode("tree");q.set_left_tree(left);q.set_right_tree(right);q.set_ignore_space(treeCompareWorkbenchIgnore_->isChecked());return q;
}
void MainWindow::invalidateTreeCompareWorkbench(){
    if(!treeCompareWorkbench_)return;const bool own=treeCompareWorkbenchPending_&&active_&&active_->treeCompareWorkbench&&active_->treeCompareWorkbenchEpoch==treeCompareWorkbenchEpoch_&&treeCompareWorkbenchSubmitted_&&active_->request.request_id()==treeCompareWorkbenchRequest_&&active_->request.generation()==treeCompareWorkbenchGeneration_&&generation_==treeCompareWorkbenchGeneration_&&active_->request.tree_index_diff().SerializeAsString()==treeCompareWorkbenchSubmitted_->SerializeAsString()&&!pending_;
    ++treeCompareWorkbenchEpoch_;treeCompareWorkbenchPending_=false;treeCompareWorkbenchGeneration_=0;treeCompareWorkbenchRequest_=0;treeCompareWorkbenchSubmitted_.reset();treeCompareWorkbenchResult_.reset();treeCompareWorkbenchPrior_.reset();
    if(own){++generation_;cancelActive();}
    treeCompareWorkbenchPainting_=true;treeCompareWorkbenchRows_->setRowCount(0);fitTreeCompareRows(treeCompareWorkbenchRows_);clearTreeCompareWorkbenchPatch();treeCompareWorkbenchPainting_=false;
    treeCompareWorkbenchSummary_->setText(tr("尚未比较"));treeCompareWorkbenchStatus_->setText(tr("选择变化，需要显式重新比较。"));
    if(hasRepo_&&pages_->currentWidget()==treeCompareWorkbench_&&!pending_&&(!active_||own))setStatus(treeCompareWorkbenchStatus_->text());
}
bool MainWindow::treeCompareWorkbenchCurrent()const{
    const auto q=treeCompareWorkbenchQuery();return hasRepo_&&!active_&&!pending_&&!treeCompareWorkbenchPending_&&pages_->currentWidget()==treeCompareWorkbench_&&treeCompareWorkbenchResult_&&treeCompareWorkbenchSubmitted_&&treeCompareWorkbenchGeneration_==generation_&&q&&sameTreeCompareScope(*q,*treeCompareWorkbenchSubmitted_);
}
int MainWindow::treeCompareWorkbenchRow()const{
    if(!treeCompareWorkbenchCurrent()||treeCompareWorkbenchResult_->status()!="ok")return -1;const auto rows=treeCompareWorkbenchRows_->selectionModel()->selectedRows(0);if(rows.size()!=1)return -1;
    const int i=rows.first().row();return i>=0&&i<treeCompareWorkbenchResult_->rows_size()&&treeCompareWorkbenchRows_->item(i,0)&&treeCompareWorkbenchRows_->item(i,0)->data(Qt::UserRole).toByteArray()==QByteArray::fromStdString(treeCompareWorkbenchResult_->rows(i).change().path_key())?i:-1;
}
void MainWindow::updateTreeCompareWorkbench(){
    if(!treeCompareWorkbench_)return;if((treeCompareWorkbenchResult_||treeCompareWorkbenchPending_)&&(!hasRepo_||treeCompareWorkbenchGeneration_!=generation_))invalidateTreeCompareWorkbench();
    const bool current=hasRepo_&&pages_->currentWidget()==treeCompareWorkbench_;treeCompareWorkbenchNav_->setEnabled(hasRepo_&&!active_&&!pending_);
    treeCompareWorkbenchLeft_->setEnabled(current);treeCompareWorkbenchRight_->setEnabled(current);treeCompareWorkbenchIgnore_->setEnabled(current);
    const bool run=current&&!active_&&!pending_&&treeCompareWorkbenchQuery().has_value();treeCompareWorkbenchRun_->setEnabled(run);treeCompareWorkbenchSwap_->setEnabled(run);treeCompareWorkbenchPatchRun_->setEnabled(treeCompareWorkbenchRow()>=0);treeCompareWorkbenchClose_->setEnabled(current);refreshTreeCompareWorkbenchMode();
}
void MainWindow::submitTreeCompareWorkbench(bool patch){
    auto q=treeCompareWorkbenchQuery();if(!q||active_||pending_||pages_->currentWidget()!=treeCompareWorkbench_)return;
    if(patch){
        const auto row=treeCompareWorkbenchRow();if(row<0)return;q->set_path_key(treeCompareWorkbenchResult_->rows(row).change().path_key());treeCompareWorkbenchPrior_=*treeCompareWorkbenchResult_;treeCompareWorkbenchResult_.reset();clearTreeCompareWorkbenchPatch();++treeCompareWorkbenchEpoch_;
    }else invalidateTreeCompareWorkbench();
    treeCompareWorkbenchSubmitted_=*q;treeCompareWorkbenchGeneration_=generation_+1;treeCompareWorkbenchRequest_=id_+1;treeCompareWorkbenchPending_=true;
    treeCompareWorkbenchStatus_->setText(patch?tr("正在重新核对固定树和所选路径。"):tr("正在比较固定树；编辑条件会取消旧选择。"));treeCompareWorkbenchSummary_->setText(patch?tr("正在核对差异块…"):tr("正在比较…"));
    gitdock::v1::Request r;*r.mutable_tree_index_diff()=*q;Job job{Kind::TreeIndexDiff,std::move(r)};job.treeCompareWorkbench=true;job.treeCompareWorkbenchEpoch=treeCompareWorkbenchEpoch_;queue(std::move(job));
}
void MainWindow::completeTreeCompareWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!treeCompareWorkbenchPending_||!treeCompareWorkbenchSubmitted_||job.treeCompareWorkbenchEpoch!=treeCompareWorkbenchEpoch_||job.request.generation()!=treeCompareWorkbenchGeneration_||job.request.request_id()!=treeCompareWorkbenchRequest_||!job.request.has_tree_index_diff()||job.request.tree_index_diff().SerializeAsString()!=treeCompareWorkbenchSubmitted_->SerializeAsString())return;
    const auto q=treeCompareWorkbenchQuery();treeCompareWorkbenchPending_=false;
    if(!current||!q||pages_->currentWidget()!=treeCompareWorkbench_||generation_!=treeCompareWorkbenchGeneration_||r.request_id()!=treeCompareWorkbenchRequest_||r.generation()!=treeCompareWorkbenchGeneration_||!sameTreeCompareScope(*q,*treeCompareWorkbenchSubmitted_)){invalidateTreeCompareWorkbench();updateTreeCompareWorkbench();return;}
    if(r.has_failure()){invalidateTreeCompareWorkbench();treeCompareWorkbenchStatus_->setText(qs(r.failure().message()));setStatus(treeCompareWorkbenchStatus_->text());updateTreeCompareWorkbench();return;}
    if(!r.has_tree_index_diff()){invalidateTreeCompareWorkbench();offline(tr("固定目录树比较响应类型不一致"));return;}
    const auto &v=r.tree_index_diff();const auto &s=*treeCompareWorkbenchSubmitted_;const bool patch=!s.path_key().empty();
    bool valid=v.has_selection()&&v.selection().SerializeAsString()==s.SerializeAsString()&&v.snapshot_id().empty()&&v.conflicts_size()==0&&v.patch().size()<=65536&&validTreeCompareRows(v,repo_.object_format());
    if(v.status()=="invalid_left")valid=valid&&!patch&&v.left_tree().empty()&&v.right_tree().empty()&&v.rows_size()==0&&v.patch().empty();
    else if(v.status()=="invalid_right")valid=valid&&!patch&&v.left_tree()==s.left_tree()&&v.right_tree().empty()&&v.rows_size()==0&&v.patch().empty();
    else if(v.status()=="empty"||v.status()=="ok")valid=valid&&v.left_tree()==s.left_tree()&&v.right_tree()==s.right_tree()&&(v.status()=="empty")==(v.rows_size()==0)&&(!patch?v.patch().empty():v.status()=="ok");
    else valid=false;
    int selected=-1;
    if(patch){
        const auto rows=treeCompareWorkbenchRows_->selectionModel()->selectedRows(0);
        valid=valid&&treeCompareWorkbenchPrior_&&treeCompareWorkbenchPrior_->status()=="ok"&&treeCompareWorkbenchPrior_->has_selection()&&sameTreeCompareScope(s,treeCompareWorkbenchPrior_->selection())&&treeCompareWorkbenchPrior_->rows_size()==v.rows_size()&&rows.size()==1;
        for(int i=0;valid&&i<v.rows_size();++i){if(v.rows(i).SerializeAsString()!=treeCompareWorkbenchPrior_->rows(i).SerializeAsString())valid=false;else if(v.rows(i).change().path_key()==s.path_key())selected=i;}
        valid=valid&&selected>=0&&rows.first().row()==selected&&treeCompareWorkbenchRows_->item(selected,0)&&treeCompareWorkbenchRows_->item(selected,0)->data(Qt::UserRole).toByteArray()==QByteArray::fromStdString(s.path_key());
    }
    if(!valid){invalidateTreeCompareWorkbench();offline(tr("固定树、文件身份或差异响应不一致；未显示结果"));return;}
    treeCompareWorkbenchPrior_.reset();treeCompareWorkbenchResult_=v;treeCompareWorkbenchPainting_=true;clearTreeCompareWorkbenchPatch();treeCompareWorkbenchRows_->setRowCount(v.rows_size());
    using namespace gitdock::v1;
    for(int i=0;i<v.rows_size();++i){const auto &row=v.rows(i);const auto &c=row.change();const QString type=c.kind()==STAGED_ADDED?tr("新增"):c.kind()==STAGED_DELETED?tr("删除"):c.kind()==STAGED_MODIFIED?tr("修改"):tr("类型变化");const QStringList fields{qs(c.display_path()),type,row.has_stat()?(row.stat().binary()?tr("二进制"):QString::number(qulonglong(row.stat().added()))):tr("未知"),row.has_stat()?(row.stat().binary()?tr("二进制"):QString::number(qulonglong(row.stat().deleted()))):tr("未知")};
        for(int col=0;col<fields.size();++col){auto *item=new QTableWidgetItem(fields[col]);item->setToolTip(QStringLiteral("<qt>")+fields[col].toHtmlEscaped()+QStringLiteral("</qt>"));if(col==0)item->setData(Qt::UserRole,QByteArray::fromStdString(c.path_key()));treeCompareWorkbenchRows_->setItem(i,col,item);}
    }
    fitTreeCompareRows(treeCompareWorkbenchRows_);if(v.rows_size())treeCompareWorkbenchRows_->selectRow(selected<0?0:selected);if(patch){
        treeCompareWorkbenchPatch_->setPlainText(qs(v.patch()));const auto selectedPath=qs(v.rows(selected).change().display_path());
        treeCompareWorkbenchSelected_->setText(selectedPath);treeCompareWorkbenchSelected_->setAccessibleDescription(selectedPath);treeCompareWorkbenchSelected_->setToolTip(QStringLiteral("<qt>")+selectedPath.toHtmlEscaped()+QStringLiteral("</qt>"));
        populateTreeCompareWorkbenchSplit(v,selected);
    }treeCompareWorkbenchPainting_=false;
    treeCompareWorkbenchSummary_->setText(tr("固定树差异 · %1 项").arg(v.rows_size()));
    // Native safe_patch sentinels are literal unavailable/redacted content,
    // not a successful display of a text patch. Never attempt a raw fallback.
    const auto nativePatch=qs(v.patch());
    treeCompareWorkbenchStatus_->setText(v.status()=="invalid_left"?tr("原始端不是有效树；保留目标输入。"):v.status()=="invalid_right"?tr("目标端不是有效树；保留原始输入。"):v.status()=="empty"?tr("两个固定树没有差异。"):!patch?tr("固定树已比较，选择路径后显式读取差异块。"):nativePatch==QStringLiteral("[非 UTF-8 或二进制差异未展示]")?tr("所选路径已重新核对；原生差异内容不可展示（非 UTF-8 或二进制）。"):nativePatch==QStringLiteral("[敏感或不安全差异已隐藏]")?tr("所选路径已重新核对；原生差异内容已隐藏（敏感或不安全）。"):nativePatch.isEmpty()?tr("所选路径已重新核对，本次没有可显示的文本差异。"):tr("已独立核对所选路径并读取原生统一差异。"));
    setStatus(treeCompareWorkbenchStatus_->text());updateTreeCompareWorkbench();
}
