// GD095: live typed read-only query page in the existing main window shell.
// Shared layout has no Git execution authority; only the owning page queues
// its existing typed action. Legacy quick-inspector callers stay unchanged.
namespace {
struct ReadOnlyQueryFrame {
    QWidget *page=nullptr;QVBoxLayout *conditions=nullptr,*results=nullptr,*outer=nullptr;
    QHBoxLayout *actions=nullptr,*resultActions=nullptr;
    QWidget *heading=nullptr; QSplitter *split=nullptr;
};
ReadOnlyQueryFrame makeReadOnlyQueryFrame(QWidget *parent,const QString &title,const QString &command,bool scopedVisualPilot=false){
    ReadOnlyQueryFrame f;f.page=new QWidget(parent);f.outer=column(f.page,18);f.outer->setSpacing(10);
    auto *heading=new QHBoxLayout;heading->addWidget(label(title,"title"));
    auto *cap=label(command);cap->setProperty("queryCapability",true);heading->addWidget(cap);
    auto *safe=label(QObject::tr("只读预览"));safe->setProperty("queryReadOnly",true);heading->addWidget(safe);heading->addStretch();
    if(scopedVisualPilot){
        f.heading=new QWidget;f.heading->setObjectName("readOnlyQueryHeading");
        heading->setContentsMargins(0,0,0,0);f.heading->setLayout(heading);
        f.heading->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);f.outer->addWidget(f.heading);
    }else f.outer->addLayout(heading);
    f.outer->addWidget(line());
    auto *split=new QSplitter(Qt::Horizontal,f.page);f.split=split;split->setObjectName("readOnlyQuerySplit");split->setChildrenCollapsible(false);
    auto *left=new QWidget;f.conditions=column(left,12);f.conditions->setSpacing(10);
    auto *right=new QWidget;f.results=column(right,12);f.results->setSpacing(10);
    // Retain narrow viewport scrolling without forcing the entire shell wider.
    auto wrap=[](QWidget *pane){auto *scroll=new QScrollArea;scroll->setWidgetResizable(true);scroll->setFrameShape(QFrame::NoFrame);scroll->setWidget(pane);scroll->setMinimumWidth(180);return scroll;};
    split->addWidget(wrap(left));split->addWidget(wrap(right));split->setSizes({440,740});split->setStretchFactor(1,1);f.outer->addWidget(split,1);
    // Selected-result actions must never live inside either scrollable
    // splitter pane: native CJK metrics can make their horizontal group
    // wider than that pane at 1100x650. Anchor the actual buttons in the
    // full document-width footer, separate from scrollable result content.
    f.resultActions=new QHBoxLayout;f.resultActions->setSpacing(8);f.outer->addLayout(f.resultActions);
    f.outer->addWidget(line());f.outer->addWidget(label(QObject::tr("命令范围（只读说明，不直接执行）")));
    f.actions=new QHBoxLayout;f.outer->addLayout(f.actions);return f;
}
// Opt-in visual geometry only for GD095. The shared base frame and the
// existing History Comparison page keep their prior dimensions and style.
// No input, result, selection or request values are touched here.
class ObjectQueryVisualGeometry final : public QObject {
    QPointer<QWidget> page_,heading_;
    QPointer<QSplitter> split_;
    QPointer<QTableWidget> rows_;
    QVBoxLayout *outer_;
    bool pending_=false,initialized_=false,wide_=false;
    int measuredWidth_=0;
    void schedule(){
        if(pending_)return;pending_=true;
        QTimer::singleShot(0,this,[this]{pending_=false;arrange();});
    }
    void arrange(){
        if(!page_||!heading_||!split_||!rows_||!page_->isVisible())return;
        const bool wide=page_->width()>=1160&&page_->height()>=660;
        if(!initialized_||wide!=wide_){
            initialized_=true;wide_=wide;measuredWidth_=0;
            page_->setProperty("queryVisualMode",wide?"wide":"compact");
            outer_->setContentsMargins(wide?28:16,wide?14:8,wide?28:16,wide?14:8);outer_->setSpacing(wide?10:6);
            heading_->setFixedHeight(wide?72:42);
            // Local stylesheet only. Preserve application-wide controls,
            // native focus rings and the exact narrow action affordances.
            page_->setStyleSheet(wide?QStringLiteral(
                "QWidget#objectQueryPage QLabel {font-size:17px;}"
                "QWidget#objectQueryPage QLabel#title {font-size:28px;font-weight:700;}"
                "QWidget#objectQueryPage QLabel#section {font-size:21px;font-weight:700;}"
                "QWidget#objectQueryPage QLineEdit {font-size:18px;min-height:32px;}"
                "QWidget#objectQueryPage QCheckBox {font-size:17px;}"
                "QWidget#objectQueryPage QTableWidget {font-size:17px;}"
                "QWidget#objectQueryPage QHeaderView::section {font-size:16px;}"
                "QWidget#objectQueryPage QPushButton {font-size:17px;min-height:28px;}"
            ):QStringLiteral(
                "QWidget#objectQueryPage QLabel#title {font-size:22px;font-weight:700;}"
                "QWidget#objectQueryPage QLabel#section {font-size:17px;font-weight:700;}"
                "QWidget#objectQueryPage QTableWidget {font-size:15px;}"
            ));
            rows_->verticalHeader()->setDefaultSectionSize(wide?54:38);
            for(int i=0;i<rows_->rowCount();++i)rows_->setRowHeight(i,wide?54:38);
            rows_->horizontalHeader()->setFixedHeight(wide?42:34);
        }
        const int available=split_->width()-split_->handleWidth();
        if(available>=560&&available!=measuredWidth_){
            // Measure the actual document viewport after fonts/layout, not
            // the top-level width or a fixed 440px condition reservation.
            // User dragging at the same viewport is not overwritten.
            measuredWidth_=available;
            const int left=std::clamp(available*40/100,260,available-300);
            split_->setSizes({left,available-left});
        }
    }
public:
    ObjectQueryVisualGeometry(const ReadOnlyQueryFrame &f,QTableWidget *rows)
        :QObject(f.page),page_(f.page),heading_(f.heading),split_(f.split),rows_(rows),outer_(f.outer){
        page_->installEventFilter(this);split_->installEventFilter(this);schedule();
    }
private:
    bool eventFilter(QObject *watched,QEvent *event)override{
        if(event->type()==QEvent::Resize||event->type()==QEvent::Show||event->type()==QEvent::LayoutRequest)schedule();
        return QObject::eventFilter(watched,event);
    }
};
// Only GD095's active navigation is revealed when its viewport/range or
// page changes. A deliberate user scroll does not trigger this handler.
class ObjectQueryNavReveal final : public QObject {
    QPointer<QScrollArea> scroll_;
    QPointer<QPushButton> nav_;
    QPointer<QStackedWidget> pages_;
    QPointer<QWidget> page_;
    bool pending_=false;
    void schedule(){
        if(pending_)return;pending_=true;
        QTimer::singleShot(0,this,[this]{
            pending_=false;
            if(scroll_&&nav_&&pages_&&page_&&pages_->currentWidget()==page_&&nav_->isVisible())
                scroll_->ensureWidgetVisible(nav_,0,6);
        });
    }
public:
    ObjectQueryNavReveal(QScrollArea *scroll,QPushButton *nav,QStackedWidget *pages,QWidget *page)
        :QObject(scroll),scroll_(scroll),nav_(nav),pages_(pages),page_(page){
        scroll->viewport()->installEventFilter(this);
        connect(scroll->verticalScrollBar(),&QScrollBar::rangeChanged,this,[this](int,int){schedule();});
        connect(scroll->horizontalScrollBar(),&QScrollBar::rangeChanged,this,[this](int,int){schedule();});
        connect(pages,&QStackedWidget::currentChanged,this,[this](int){schedule();});
        schedule();
    }
private:
    bool eventFilter(QObject *watched,QEvent *event)override{
        if(event->type()==QEvent::Resize||event->type()==QEvent::Show)schedule();
        return QObject::eventFilter(watched,event);
    }
};
bool queryPageOid(const std::string &oid,const std::string &format){
    const size_t width=format=="sha256"?64u:format=="sha1"?40u:0u;
    return width&&oid.size()==width&&oid.find_first_not_of("0123456789abcdef")==std::string::npos&&oid.find_first_not_of('0')!=std::string::npos;
}
}
void MainWindow::buildObjectQueryPage(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("对象检查器"),QStringLiteral("git cat-file"),true);objectQueryPage_=f.page;f.page->setObjectName("objectQueryPage");
    f.conditions->addWidget(label(tr("查询条件"),"section"));
    f.conditions->addWidget(label(tr("完整对象标识")));
    objectQueryOid_=new QLineEdit;objectQueryOid_->setObjectName("objectQueryPageOid");objectQueryOid_->setPlaceholderText(tr("输入完整对象标识"));f.conditions->addWidget(objectQueryOid_);
    objectQuerySize_=new QCheckBox(tr("仅显示大小"));objectQuerySize_->setObjectName("objectQueryPageSize");f.conditions->addWidget(objectQuerySize_);
    f.conditions->addWidget(label(tr("通过固定 Git 查询读取实际对象类型和大小。完整标识固定于当前打开的仓库；不接受缩写、不运行任意命令、不写入对象库。"),"info"));
    f.conditions->addWidget(label(tr("选择 tree / parent 等实际对象字段可继续只读查询；返回保留准确对象链。"),"info"));
    f.conditions->addStretch();
    objectQueryStatus_=label(tr("请选择完整对象标识。"),"info");objectQueryStatus_->setObjectName("objectQueryPageStatus");f.conditions->addWidget(objectQueryStatus_);
    f.results->addWidget(label(tr("对象字段"),"section"));
    objectQuerySummary_=label(tr("尚未查询"));objectQuerySummary_->setObjectName("objectQueryPageSummary");objectQuerySummary_->setWordWrap(true);f.results->addWidget(objectQuerySummary_);
    objectQueryRows_=new QTableWidget(0,3);objectQueryRows_->setObjectName("objectQueryPageRows");objectQueryRows_->setHorizontalHeaderLabels({tr("字段"),tr("完整值"),tr("对象类型")});
    objectQueryRows_->setSelectionBehavior(QAbstractItemView::SelectRows);objectQueryRows_->setSelectionMode(QAbstractItemView::SingleSelection);objectQueryRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);
    objectQueryRows_->setShowGrid(false);objectQueryRows_->setAlternatingRowColors(false);objectQueryRows_->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);
    objectQueryRows_->verticalHeader()->hide();objectQueryRows_->verticalHeader()->setDefaultSectionSize(42);objectQueryRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);objectQueryRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);objectQueryRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::ResizeToContents);
    f.results->addWidget(objectQueryRows_,1);
    auto *links=f.resultActions;objectQueryBack_=button(tr("返回上一对象"));objectQueryBack_->setObjectName("objectQueryPageBack");links->addWidget(objectQueryBack_);
    objectQueryCopy_=button(tr("复制所选完整值"));objectQueryCopy_->setObjectName("objectQueryPageCopy");links->addWidget(objectQueryCopy_);links->addStretch();
    objectQueryOpen_=button(tr("进入所选对象"));objectQueryOpen_->setObjectName("objectQueryPageOpen");links->addWidget(objectQueryOpen_);
    objectQueryCommand_=commandPreviewLabel(QStringLiteral("git cat-file"),"objectQueryPageCommand");objectQueryCommand_->setMinimumHeight(44);f.actions->addWidget(commandPreviewPane(objectQueryCommand_,"objectQueryPageCommandScroll"),1);
    objectQueryClose_=button(tr("返回历史"));objectQueryClose_->setObjectName("objectQueryPageClose");f.actions->addWidget(objectQueryClose_);
    objectQueryRun_=button(tr("查看对象"),true);objectQueryRun_->setObjectName("objectQueryPageRun");f.actions->addWidget(objectQueryRun_);
    pages_->addWidget(f.page);
    new ObjectQueryVisualGeometry(f,objectQueryRows_);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,objectQueryNav_,pages_,objectQueryPage_);
    auto changed=[this]{if(objectQueryPending_)return;objectQueryResult_.reset();objectQueryRows_->setRowCount(0);objectQuerySummary_->setText(tr("尚未查询"));objectQueryStatus_->setText(tr("输入变化，请重新查询。"));if(hasRepo_&&!active_&&pages_->currentWidget()==objectQueryPage_)setStatus(objectQueryStatus_->text());updateObjectQueryPage();};
    connect(objectQueryOid_,&QLineEdit::textChanged,this,changed);connect(objectQuerySize_,&QCheckBox::toggled,this,changed);
    connect(objectQueryRows_,&QTableWidget::itemSelectionChanged,this,&MainWindow::updateObjectQueryPage);
    connect(objectQueryRows_,&QTableWidget::currentCellChanged,this,&MainWindow::updateObjectQueryPage);
    connect(objectQueryRun_,&QPushButton::clicked,this,[this]{
        gitdock::v1::ObjectInspectQuery q;q.set_tree_id(repo_.tree_id());q.set_oid(utf8(objectQueryOid_->text().trimmed()));q.set_size_only(objectQuerySize_->isChecked());submitObjectQueryPage(q);
    });
    connect(objectQueryOpen_,&QPushButton::clicked,this,[this]{
        if(!objectQueryResultCurrent())return;const auto row=objectQueryRows_->currentRow();const auto &v=*objectQueryResult_;
        const auto picked=objectQueryRows_->selectionModel()->selectedRows(0);
        if(picked.size()!=1||picked.front().row()!=row||row<0||row>=v.fields_size()||v.selection().trail_size()>=12||!queryPageOid(v.fields(row).target_oid(),repo_.object_format()))return;
        auto q=v.selection();q.add_trail(q.oid());q.set_oid(v.fields(row).target_oid());submitObjectQueryPage(q);
    });
    connect(objectQueryBack_,&QPushButton::clicked,this,[this]{
        if(!objectQueryResultCurrent()||objectQueryResult_->selection().trail_size()==0)return;
        auto q=objectQueryResult_->selection();q.set_oid(q.trail(q.trail_size()-1));q.mutable_trail()->RemoveLast();submitObjectQueryPage(q);
    });
    connect(objectQueryCopy_,&QPushButton::clicked,this,[this]{
        if(!objectQueryResultCurrent())return;const auto row=objectQueryRows_->currentRow();const auto picked=objectQueryRows_->selectionModel()->selectedRows(0);if(picked.size()==1&&picked.front().row()==row&&row>=0&&row<objectQueryResult_->fields_size())QApplication::clipboard()->setText(qs(objectQueryResult_->fields(row).value()));
    });
    connect(objectQueryClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{
        const bool now=pages_->currentWidget()==objectQueryPage_;
        if(objectQueryVisible_&&!now){
            // Invalidate only this page's selected read-only query. A newly
            // queued unrelated job owns its own generation and must survive.
            if(objectQueryPending_&&active_&&!pending_&&active_->kind==Kind::ObjectInspect&&active_->request.generation()==objectQueryGeneration_&&generation_==objectQueryGeneration_&&active_->request.object_inspect().SerializeAsString()==objectQueryPending_->SerializeAsString()){
                ++generation_;cancelActive();
            }
            clearObjectQueryPage();
        }
        objectQueryVisible_=now;updateObjectQueryPage();
    });
    updateObjectQueryPage();
}
void MainWindow::openObjectQueryPage(){
    if(!hasRepo_||active_||!objectQueryPage_)return;
    if(pages_->currentWidget()==objectQueryPage_)return;
    leavePreview();clearObjectQueryPage();
    {QSignalBlocker a(objectQueryOid_),b(objectQuerySize_);objectQueryOid_->setText(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_);objectQuerySize_->setChecked(false);}
    objectQueryStatus_->setText(tr("确认完整对象标识后查询。"));pages_->setCurrentWidget(objectQueryPage_);setStatus(objectQueryStatus_->text());
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(objectQueryNav_,0,6);
    objectQueryOid_->setFocus();updateObjectQueryPage();
}
void MainWindow::clearObjectQueryPage(){
    objectQueryPending_.reset();objectQueryResult_.reset();objectQueryGeneration_=0;
    if(!objectQueryRows_)return;
    objectQueryRows_->setRowCount(0);objectQuerySummary_->setText(tr("尚未查询"));objectQueryStatus_->setText(tr("请选择完整对象标识。"));
    {QSignalBlocker a(objectQueryOid_),b(objectQuerySize_);objectQueryOid_->clear();objectQuerySize_->setChecked(false);}
}
bool MainWindow::objectQueryResultCurrent() const{
    return hasRepo_&&!active_&&pages_->currentWidget()==objectQueryPage_&&objectQueryResult_&&objectQueryGeneration_==generation_&&objectQueryResult_->selection().tree_id()==repo_.tree_id()&&qs(objectQueryResult_->selection().oid())==objectQueryOid_->text()&&objectQueryResult_->selection().size_only()==objectQuerySize_->isChecked();
}
void MainWindow::updateObjectQueryPage(){
    if(!objectQueryPage_)return;
    const bool current=pages_->currentWidget()==objectQueryPage_;
    if(objectQueryPending_&&!active_&&objectQueryGeneration_!=generation_){objectQueryPending_.reset();objectQueryStatus_->setText(tr("查询已取消或失效，请重新查询。"));}
    if(objectQueryResult_&&objectQueryGeneration_!=generation_){objectQueryResult_.reset();objectQueryRows_->setRowCount(0);objectQuerySummary_->setText(tr("旧查询已失效"));}
    objectQueryNav_->setEnabled(hasRepo_&&!active_);if(objectQueryNav_->property("activeQueryPage").toBool()!=current)objectQueryNav_->setProperty("activeQueryPage",current);
    objectQueryOid_->setEnabled(current&&hasRepo_&&!active_);objectQuerySize_->setEnabled(current&&hasRepo_&&!active_);
    const bool valid=hasRepo_&&queryPageOid(utf8(objectQueryOid_->text().trimmed()),repo_.object_format());
    objectQueryRun_->setEnabled(current&&!active_&&valid);
    objectQueryCommand_->setText(valid?QStringLiteral("git cat-file -t %1  ·  -s %1").arg(objectQueryOid_->text().trimmed()):QStringLiteral("git cat-file"));
    const auto row=objectQueryRows_->currentRow();const bool ready=objectQueryResultCurrent();const auto picked=objectQueryRows_->selectionModel()->selectedRows(0);const bool selected=ready&&row>=0&&row<objectQueryResult_->fields_size()&&picked.size()==1&&picked.front().row()==row;
    objectQueryCopy_->setEnabled(selected);objectQueryBack_->setEnabled(ready&&objectQueryResult_->selection().trail_size()>0);
    objectQueryOpen_->setEnabled(selected&&objectQueryResult_->selection().trail_size()<12&&queryPageOid(objectQueryResult_->fields(row).target_oid(),repo_.object_format()));
}
void MainWindow::submitObjectQueryPage(const gitdock::v1::ObjectInspectQuery &q){
    if(!hasRepo_||active_||pages_->currentWidget()!=objectQueryPage_||q.tree_id()!=repo_.tree_id()||!queryPageOid(q.oid(),repo_.object_format())||q.trail_size()>12)return;
    for(const auto &id:q.trail())if(!queryPageOid(id,repo_.object_format()))return;
    objectQueryResult_.reset();objectQueryPending_.reset();
    // A selected result row emits itemSelectionChanged synchronously when
    // the table is cleared. Do not expose a future-generation pending query
    // to updateObjectQueryPage before queue() advances that generation.
    // This occurs on drilldown/back, not an initial empty-table query.
    {QSignalBlocker a(objectQueryOid_),b(objectQuerySize_),c(objectQueryRows_);objectQueryOid_->setText(qs(q.oid()));objectQuerySize_->setChecked(q.size_only());objectQueryRows_->setRowCount(0);}
    objectQuerySummary_->setText(tr("正在读取所选对象…"));objectQueryStatus_->setText(tr("查询进行中，可使用顶部取消查询。"));
    objectQueryPending_=q;objectQueryGeneration_=generation_+1;
    gitdock::v1::Request req;*req.mutable_object_inspect()=q;queue({Kind::ObjectInspect,std::move(req)});
}
void MainWindow::showObjectQueryPage(const gitdock::v1::ObjectInspectResult &v){
    if(!objectQueryPending_||objectQueryGeneration_!=generation_||!v.has_selection()||v.selection().SerializeAsString()!=objectQueryPending_->SerializeAsString()||v.selection().tree_id()!=repo_.tree_id())return;
    // Read-only inputs are disabled while the request is active, but an
    // application-side selection change must still not render an old receipt.
    if(qs(v.selection().oid())!=objectQueryOid_->text()||v.selection().size_only()!=objectQuerySize_->isChecked()){
        objectQueryPending_.reset();objectQueryResult_.reset();objectQueryRows_->setRowCount(0);
        objectQuerySummary_->setText(tr("旧查询已失效"));objectQueryStatus_->setText(tr("对象选择已变化，请重新查询。"));if(!active_&&!pending_&&pages_->currentWidget()==objectQueryPage_)setStatus(objectQueryStatus_->text());updateObjectQueryPage();return;
    }
    const bool validKind=v.kind()=="commit"||v.kind()=="tree"||v.kind()=="blob"||v.kind()=="tag";
    if(!validKind||v.fields_size()>256||(v.selection().size_only()&&v.fields_size()!=0)){offline(tr("对象检查器响应范围不一致"));return;}
    for(const auto &row:v.fields())if(!row.target_oid().empty()&&!queryPageOid(row.target_oid(),repo_.object_format())){offline(tr("对象检查器目标标识不一致"));return;}
    objectQueryPending_.reset();objectQueryResult_=v;objectQueryRows_->setRowCount(v.fields_size());
    for(int i=0;i<v.fields_size();++i){const auto &row=v.fields(i);const QStringList cells={qs(row.name()),qs(row.value()),qs(row.kind())};for(int j=0;j<3;++j){auto *item=new QTableWidgetItem(cells[j]);item->setToolTip(QStringLiteral("<qt>%1</qt>").arg(cells[j].toHtmlEscaped()));objectQueryRows_->setItem(i,j,item);}}
    objectQuerySummary_->setText(tr("类型：%1 · %2 字节 · %3 项").arg(qs(v.kind())).arg(qulonglong(v.size())).arg(v.fields_size()));objectQueryStatus_->setText(tr("已读取当前固定对象；未写入仓库。"));
    // The matched native receipt is terminal. Do not leave the main shell
    // on the dispatch progress message or overwrite a newer active task.
    if(!active_&&!pending_&&pages_->currentWidget()==objectQueryPage_)setStatus(objectQueryStatus_->text());
    if(v.fields_size()>0)objectQueryRows_->selectRow(0);updateObjectQueryPage();
}
void MainWindow::failObjectQueryPage(const gitdock::v1::ObjectInspectQuery &q,const gitdock::v1::Failure &f){
    if(!objectQueryPending_||objectQueryGeneration_!=generation_||q.SerializeAsString()!=objectQueryPending_->SerializeAsString())return;
    objectQueryPending_.reset();objectQueryResult_.reset();objectQueryRows_->setRowCount(0);objectQuerySummary_->setText(tr("查询未完成"));objectQueryStatus_->setText(qs(f.message()));updateObjectQueryPage();
}
