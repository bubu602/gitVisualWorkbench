// GD057-C: actual fixed committed file list and selected pointer observation.
// No LFS invocation, fetch, download, filter execution, or source mutation.
namespace {
QString lfsPointerState(const std::string &state){
    if(state=="missing")return QObject::tr("本地对象缺失");
    if(state=="present_size_only")return QObject::tr("本地大小匹配（内容未核验）");
    if(state=="size_mismatch")return QObject::tr("本地大小不匹配");
    if(state=="unsafe"||state=="unknown_or_unsafe")return QObject::tr("本地不可安全核验");
    return {};
}
QString lfsPointerAttribute(const std::string &state){
    if(state=="lfs")return QObject::tr("提交 filter=lfs");
    if(state=="unspecified")return QObject::tr("提交未指定 filter");
    if(state=="unset")return QObject::tr("提交明确取消 filter");
    if(state=="set")return QObject::tr("提交设置 filter（非 LFS 值）");
    if(state=="other_hidden")return QObject::tr("提交设置其他 filter（原值隐藏）");
    if(state=="unavailable")return QObject::tr("提交 filter 未能核对");
    return {};
}
bool lfsPointerHex(const std::string &hash){return hash.size()==64&&hash.find_first_not_of("0123456789abcdef")==std::string::npos;}
void fitLfsPointerRows(QTableWidget *rows){
    if(!rows||!rows->viewport()||rows->columnCount()!=3)return;
    auto *header=rows->horizontalHeader();auto *vertical=rows->verticalHeader();
    const int base=std::max(28,rows->fontMetrics().height()+8);
    const int minimumRow=std::max(1,rows->fontMetrics().height()+4);
    if(vertical->minimumSectionSize()!=minimumRow)vertical->setMinimumSectionSize(minimumRow);
    if(vertical->defaultSectionSize()!=base)vertical->setDefaultSectionSize(base);
    // Measure the platform's real header/item text areas. Keep the short
    // size column compact and give exact names plus local status the
    // remaining viewport, rather than stretching both blindly.
    int minimum[3]{},wanted[3]{};
    for(int j=0;j<3;++j){
        const auto *title=rows->horizontalHeaderItem(j);if(!title)return;
        QStyleOptionHeader h;h.initFrom(header);h.orientation=Qt::Horizontal;h.section=j;h.rect=QRect(0,0,256,std::max(1,header->sizeHint().height()));h.text=title->text();h.textAlignment=header->defaultAlignment();h.position=j==0?QStyleOptionHeader::Beginning:j==2?QStyleOptionHeader::End:QStyleOptionHeader::Middle;
        const auto labelArea=header->style()->subElementRect(QStyle::SE_HeaderLabel,&h,header);
        const int headerPadding=labelArea.isValid()?std::max(8,h.rect.width()-labelArea.width()):12;
        minimum[j]=header->fontMetrics().horizontalAdvance(h.text)+headerPadding+2;wanted[j]=minimum[j];
        for(int i=0;i<rows->rowCount();++i){
            const auto *cell=rows->item(i,j);if(!cell)continue;QStyleOptionViewItem opt;opt.initFrom(rows);opt.rect=QRect(0,0,256,base);opt.widget=rows;opt.font=rows->font();opt.fontMetrics=rows->fontMetrics();opt.index=rows->model()->index(i,j);opt.text=cell->text();opt.features=QStyleOptionViewItem::HasDisplay|QStyleOptionViewItem::WrapText;opt.textElideMode=Qt::ElideNone;
            const auto area=rows->style()->subElementRect(QStyle::SE_ItemViewItemText,&opt,rows);const int padding=area.isValid()?std::max(4,opt.rect.width()-area.width()):8;
            wanted[j]=std::max(wanted[j],opt.fontMetrics.horizontalAdvance(opt.text)+padding+4);
        }
    }
    const int available=rows->viewport()->width();
    if(available>0){
        int widths[3]{minimum[0],minimum[1],minimum[2]};
        if(available>=minimum[0]+minimum[1]+minimum[2]){
            widths[1]=std::min(wanted[1],std::max(minimum[1],available/3));
            widths[1]=std::min(widths[1],available-minimum[0]-minimum[2]);
            const int remaining=available-widths[1];
            if(wanted[0]+wanted[2]<=remaining)widths[0]=wanted[0]+(remaining-wanted[0]-wanted[2])/2;
            else{
                // Long paths may wrap, but cannot monopolize the status
                // column. A very small viewport remains honestly scrollable.
                const int pathCeiling=std::max(minimum[0],std::min(remaining-minimum[2],remaining/2));
                widths[0]=std::max(minimum[0],std::min(wanted[0],pathCeiling));
            }
            widths[2]=remaining-widths[0];
        }
        for(int j=0;j<3;++j)if(rows->columnWidth(j)!=widths[j])rows->setColumnWidth(j,widths[j]);
    }
    // Recompute from a readable font-derived base each time, not the native
    // resizeRowsToContents estimate (which can keep needless tall rows on
    // some styles). Each cell's actual styled word-wrapped area must fit.
    for(int i=0;i<rows->rowCount();++i){
        int extra=0;
        for(int j=0;j<3;++j){
            const auto *cell=rows->item(i,j);if(!cell)continue;auto rect=rows->visualItemRect(cell);if(!rect.isValid())rect=QRect(0,0,1,1);
            rect.setWidth(std::max(1,rows->columnWidth(j)-(rows->showGrid()?1:0)));rect.setHeight(std::max(1,base-(rows->showGrid()?1:0)));
            QStyleOptionViewItem opt;opt.initFrom(rows);opt.rect=rect;opt.widget=rows;opt.font=rows->font();opt.fontMetrics=rows->fontMetrics();opt.index=rows->model()->index(i,j);opt.text=cell->text();opt.features=QStyleOptionViewItem::HasDisplay|QStyleOptionViewItem::WrapText;opt.textElideMode=Qt::ElideNone;
            const auto area=rows->style()->subElementRect(QStyle::SE_ItemViewItemText,&opt,rows);if(area.width()<=0)continue;
            QTextLayout layout(opt.text,opt.font);QTextOption option;option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);layout.setTextOption(option);layout.beginLayout();qreal height=0;
            while(true){auto line=layout.createLine();if(!line.isValid())break;line.setLineWidth(area.width());height+=line.height();}
            layout.endLayout();extra=std::max(extra,int(height)+2-area.height());
        }
        if(rows->rowHeight(i)!=base+extra)rows->setRowHeight(i,base+extra);
    }
}
class LfsPointerRowsGeometry final : public QObject {
    QTableWidget *rows_;bool queued_=false;
    void schedule(){
        if(queued_)return;queued_=true;
        QTimer::singleShot(0,this,[this]{queued_=false;fitLfsPointerRows(rows_);});
    }
    bool eventFilter(QObject *watched,QEvent *event) override{
        if(event->type()==QEvent::Resize||event->type()==QEvent::Show||event->type()==QEvent::FontChange||event->type()==QEvent::StyleChange)schedule();
        return QObject::eventFilter(watched,event);
    }
public:
    explicit LfsPointerRowsGeometry(QTableWidget *rows):QObject(rows),rows_(rows){
        rows_->installEventFilter(this);rows_->viewport()->installEventFilter(this);
        connect(rows_->horizontalHeader(),&QHeaderView::sectionResized,this,[this](int,int,int){schedule();});
        schedule();
    }
};
}
void MainWindow::buildLfsPointerWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("大文件管理 · 所选对象"),QStringLiteral("fixed Git pointer · local metadata"));lfsPointerPage_=f.page;f.page->setObjectName("lfsPointerWorkbench");
    f.outer->setContentsMargins(8,6,8,6);f.outer->setSpacing(3);for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,4,6,4);pane->setSpacing(3);}
    // The fixed capability is a short badge, not a paragraph. Keep the
    // whole capability on one line; the heading already has a trailing
    // stretch and can allocate its full natural width.
    for(auto *badge:f.page->findChildren<QLabel*>())if(badge->property("queryCapability").toBool()){
        badge->setObjectName("lfsPointerCapability");badge->setWordWrap(false);
        badge->setSizePolicy(QSizePolicy::Minimum,QSizePolicy::Fixed);
    }
    f.page->setStyleSheet(QStringLiteral("QWidget#lfsPointerWorkbench QLabel#section {font-size:15px;} QWidget#lfsPointerWorkbench QLabel#info {padding:3px 4px;} QWidget#lfsPointerWorkbench QPushButton {padding:4px 8px;} QWidget#lfsPointerWorkbench QLabel[commandPreview=\"true\"] {padding:4px 8px;} QWidget#lfsPointerWorkbench QHeaderView::section {padding:3px 4px;} QWidget#lfsPointerWorkbench QTableView::item {padding:2px 4px;}"));
    // Both actual LFS panes already own scrollable content (candidate table
    // and proof editor). A second enclosing QScrollArea can retain a larger
    // pane size after the window shrinks, clipping the editor itself. Give
    // the real scroll controls their directly allocated splitter viewports.
    for(int i=0;i<2;++i) {
        auto *wrapper=qobject_cast<QScrollArea*>(f.split->widget(i));
        if(!wrapper)continue;
        auto *pane=wrapper->takeWidget();if(!pane)continue;
        pane->setMinimumWidth(180);pane->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);
        auto *retired=f.split->replaceWidget(i,pane);if(retired)retired->deleteLater();
    }
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({500,500});
    auto *selection=new QHBoxLayout;selection->addWidget(label(tr("固定提交"),"section"));lfsPointerOid_=new QLineEdit;lfsPointerOid_->setReadOnly(true);lfsPointerOid_->setObjectName("lfsPointerOid");lfsPointerOid_->setAccessibleName(tr("完整固定提交对象 ID"));lfsPointerOid_->setMinimumWidth(0);lfsPointerOid_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPixelSize(12);lfsPointerOid_->setFont(font);selection->addWidget(lfsPointerOid_,1);f.outer->insertLayout(f.outer->indexOf(f.split),selection);
    // One truthful scope heading directly above the real candidate table.
    // Avoid using a second row for the same candidate title; keep the actual
    // root coverage, exact-selectable count and non-LFS-catalog limitation.
    lfsCatalogScope_=label(tr("已提交普通文件候选 · 尚未读取根目录。"),"section");lfsCatalogScope_->setObjectName("lfsCatalogScope");f.conditions->addWidget(lfsCatalogScope_);
    lfsPointerRows_=new QTableWidget(0,3);lfsPointerRows_->setObjectName("lfsPointerRows");lfsPointerRows_->setHorizontalHeaderLabels({tr("精确路径"),tr("指针大小"),tr("本地状态")});lfsPointerRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);lfsPointerRows_->setSelectionBehavior(QAbstractItemView::SelectRows);lfsPointerRows_->setSelectionMode(QAbstractItemView::SingleSelection);lfsPointerRows_->horizontalHeader()->setSectionResizeMode(QHeaderView::Fixed);lfsPointerRows_->horizontalHeader()->setStretchLastSection(false);lfsPointerRows_->verticalHeader()->setSectionResizeMode(QHeaderView::Fixed);lfsPointerRows_->verticalHeader()->hide();lfsPointerRows_->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);lfsPointerRows_->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);lfsPointerRows_->setWordWrap(true);lfsPointerRows_->setTextElideMode(Qt::ElideNone);f.conditions->addWidget(lfsPointerRows_,1);
    new LfsPointerRowsGeometry(lfsPointerRows_);
    // The unchanged disclosure applies to the entire operation. Keep it on
    // the full document width, instead of spending several wrapped rows of
    // the narrower proof viewport on policy text.
    auto *policy=label(tr("只读取固定提交中的指针和属性、本机命令目录及本地对象大小元数据；不运行 LFS，不下载，不读负载。"),"info");policy->setObjectName("lfsPointerPolicy");f.outer->insertWidget(f.outer->indexOf(f.split),policy);
    f.results->addWidget(label(tr("当前所选文件 · 指针详情"),"section"));
    lfsPointerProof_=new QPlainTextEdit;lfsPointerProof_->setObjectName("lfsPointerProof");lfsPointerProof_->setAccessibleName(tr("实际所选对象完整标识及指针记录"));lfsPointerProof_->setReadOnly(true);lfsPointerProof_->setFont(font);lfsPointerProof_->setWordWrapMode(QTextOption::WrapAnywhere);lfsPointerProof_->setSizeAdjustPolicy(QAbstractScrollArea::AdjustIgnored);lfsPointerProof_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);lfsPointerProof_->setMinimumSize(0,100);f.results->addWidget(lfsPointerProof_,1);
    lfsPointerStatus_=label(tr("请选择并读取实际对象。"),"info");lfsPointerStatus_->setObjectName("lfsPointerStatus");f.resultActions->addWidget(lfsPointerStatus_,1);
    lfsPointerDownload_=button(tr("下载（未开放）"));lfsPointerDownload_->setObjectName("lfsPointerDownloadBlocked");lfsPointerDownload_->setEnabled(false);f.resultActions->addWidget(lfsPointerDownload_);
    // The static command scope fits directly alongside the buttons. Unlike
    // an arbitrary command token, it can wrap on smaller windows without
    // loss; reserve no permanently empty scrollbar row.
    auto *command=commandPreviewLabel(tr("固定对象 · 仅本地只读"),"lfsPointerCommand");command->setWordWrap(true);auto commandPolicy=command->sizePolicy();commandPolicy.setHorizontalPolicy(QSizePolicy::Expanding);commandPolicy.setVerticalPolicy(QSizePolicy::Preferred);command->setSizePolicy(commandPolicy);f.actions->addWidget(command,1);
    lfsPointerClose_=button(tr("取消 / 返回"));lfsPointerClose_->setObjectName("lfsPointerClose");f.actions->addWidget(lfsPointerClose_);
    lfsPointerStop_=button(tr("停止查询"));lfsPointerStop_->setObjectName("lfsPointerStop");f.actions->addWidget(lfsPointerStop_);
    lfsCatalogRun_=button(tr("读取根目录"));lfsCatalogRun_->setObjectName("lfsCatalogRun");f.actions->addWidget(lfsCatalogRun_);
    lfsPointerRun_=button(tr("查看对象详情"),true);lfsPointerRun_->setObjectName("lfsPointerRun");f.actions->addWidget(lfsPointerRun_);pages_->addWidget(f.page);
    if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,lfsPointerNav_,pages_,f.page);
    auto selectionChanged=[this]{const auto q=lfsPointerQuery();if(lfsPointerSubmitted_&&(!q||q->SerializeAsString()!=lfsPointerSubmitted_->SerializeAsString()))retireLfsPointerWorkbench(false);updateLfsPointerWorkbench();};
    connect(lfsPointerRows_,&QTableWidget::currentCellChanged,this,[selectionChanged](int,int,int,int){selectionChanged();});
    connect(lfsPointerRows_,&QTableWidget::itemSelectionChanged,this,selectionChanged);
    connect(lfsCatalogRun_,&QPushButton::clicked,this,&MainWindow::submitLfsCatalogWorkbench);connect(lfsPointerRun_,&QPushButton::clicked,this,&MainWindow::submitLfsPointerWorkbench);
    connect(lfsPointerStop_,&QPushButton::clicked,this,[this]{retireLfsPointerWorkbench(!lfsCatalog_);updateLfsPointerWorkbench();});connect(lfsPointerClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool visible=pages_->currentWidget()==lfsPointerPage_;if(lfsPointerVisible_&&!visible)retireLfsPointerWorkbench(true);lfsPointerVisible_=visible;updateLfsPointerWorkbench();});updateLfsPointerWorkbench();
}
void MainWindow::openLfsPointerWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==lfsPointerPage_)return;
    const auto fixed=pages_->currentWidget()==historyPage_&&queryPageOid(utf8(detailOid_),repo_.object_format())?utf8(detailOid_):repo_.head_oid();
    leavePreview();retireLfsPointerWorkbench(true);lfsPointerTree_=repo_.tree_id();lfsPointerRepo_=repo_.repo_id();lfsPointerHead_=repo_.head_oid();lfsPointerCommit_=fixed;lfsPointerOid_->setText(qs(fixed));pages_->setCurrentWidget(lfsPointerPage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(lfsPointerNav_,0,6);updateLfsPointerWorkbench();
}
bool MainWindow::lfsPointerScope() const{
    return lfsPointerPage_&&hasRepo_&&handshaken_&&core_.ready()&&pages_->currentWidget()==lfsPointerPage_&&lfsPointerTree_==repo_.tree_id()&&lfsPointerRepo_==repo_.repo_id()&&lfsPointerHead_==repo_.head_oid()&&queryPageOid(lfsPointerCommit_,repo_.object_format())&&utf8(lfsPointerOid_->text())==lfsPointerCommit_;
}
std::optional<gitdock::v1::CollaborationLocalQuery> MainWindow::lfsPointerQuery() const{
    if(!lfsPointerScope()||!lfsCatalog_)return {};
    const auto picked=lfsPointerRows_->selectionModel()->selectedRows(0);const int i=lfsPointerRows_->currentRow();
    if(i<0||picked.size()!=1||picked.first().row()!=i||lfsPointerRows_->isRowHidden(i))return {};
    const auto *item=lfsPointerRows_->item(i,0);if(!item||!item->isSelected()||item->data(Qt::AccessibleTextRole).toString()!=item->text())return {};
    const auto raw=item->data(Qt::UserRole).toByteArray();const auto blob=item->data(Qt::UserRole+1).toString();if(raw.isEmpty())return {};
    for(const auto &entry:lfsCatalog_->entries())if(entry.path_key()==raw.toStdString()&&entry.oid()==blob.toStdString()&&item->text()==qs(entry.display_path())&&(entry.mode()==0100644||entry.mode()==0100755)){
        gitdock::v1::CollaborationLocalQuery q;q.set_tree_id(lfsPointerTree_);q.set_screen(57);q.set_revision(lfsPointerCommit_);q.set_path_key(entry.path_key());return q;
    }return {};
}
void MainWindow::retireLfsPointerWorkbench(bool clearCatalog){
    if(!lfsPointerPage_)return;const bool own=lfsPointerPending_&&active_&&!pending_&&(active_->kind==Kind::LfsCatalogWorkbench||active_->kind==Kind::LfsPointerWorkbench)&&active_->request.request_id()==lfsPointerRequest_&&active_->request.generation()==lfsPointerGeneration_&&generation_==lfsPointerGeneration_;
    ++lfsPointerEpoch_;lfsPointerPending_=false;lfsPointerSubmitted_.reset();lfsPointerResult_.reset();lfsPointerRequest_=lfsPointerGeneration_=lfsPointerSubmittedEpoch_=0;lfsPointerProof_->clear();lfsPointerStatus_->setText(tr("旧所选对象观察已失效；请明确读取。未下载。"));
    QSignalBlocker block(lfsPointerRows_);if(clearCatalog){lfsCatalog_.reset();lfsPointerRows_->setRowCount(0);lfsCatalogScope_->setText(tr("已提交普通文件候选 · 尚未读取根目录。"));}
    else for(int i=0;i<lfsPointerRows_->rowCount();++i){lfsPointerRows_->item(i,1)->setText(tr("未知"));lfsPointerRows_->item(i,2)->setText(tr("未读取"));}
    fitLfsPointerRows(lfsPointerRows_);if(own){++generation_;cancelActive();}
}
bool MainWindow::lfsPointerCurrent() const{
    const auto q=lfsPointerQuery();return q&&!active_&&!pending_&&!lfsPointerPending_&&lfsPointerSubmitted_&&lfsPointerResult_&&lfsPointerGeneration_==generation_&&lfsPointerSubmittedEpoch_==lfsPointerEpoch_&&q->SerializeAsString()==lfsPointerSubmitted_->SerializeAsString();
}
void MainWindow::updateLfsPointerWorkbench(){
    if(!lfsPointerPage_)return;const bool visible=pages_->currentWidget()==lfsPointerPage_,scope=lfsPointerScope();const auto q=lfsPointerQuery();
    if((lfsCatalog_||lfsPointerPending_||lfsPointerResult_)&&!scope)retireLfsPointerWorkbench(true);
    else if((lfsPointerPending_||lfsPointerResult_)&&(lfsPointerGeneration_!=generation_||lfsPointerSubmittedEpoch_!=lfsPointerEpoch_||(lfsPointerSubmitted_&&(!q||q->SerializeAsString()!=lfsPointerSubmitted_->SerializeAsString()))))retireLfsPointerWorkbench(!lfsCatalog_);
    lfsPointerNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());lfsPointerRows_->setEnabled(scope&&lfsCatalog_.has_value());lfsCatalogRun_->setEnabled(scope&&!active_&&!pending_);lfsPointerRun_->setEnabled(q&&!active_&&!pending_);lfsPointerStop_->setEnabled(visible&&lfsPointerPending_&&active_&&!pending_);lfsPointerClose_->setEnabled(visible);lfsPointerDownload_->setEnabled(false);
    if(visible&&!scope)lfsPointerStatus_->setText(tr("仓库或固定提交上下文变化；请重新打开。"));if(visible&&!active_&&!pending_)setStatus(lfsPointerStatus_->text());
}
void MainWindow::submitLfsCatalogWorkbench(){
    updateLfsPointerWorkbench();if(!lfsCatalogRun_->isEnabled())return;retireLfsPointerWorkbench(true);lfsPointerPending_=true;lfsPointerSubmittedEpoch_=lfsPointerEpoch_;lfsPointerGeneration_=generation_+1;lfsPointerRequest_=id_+1;lfsPointerStatus_->setText(tr("正在读取固定提交根目录。"));
    gitdock::v1::Request r;auto *q=r.mutable_commit_tree();q->set_tree_id(lfsPointerTree_);q->set_oid(lfsPointerCommit_);queue({Kind::LfsCatalogWorkbench,std::move(r)});
}
void MainWindow::submitLfsPointerWorkbench(){
    updateLfsPointerWorkbench();const auto q=lfsPointerQuery();if(!q||!lfsPointerRun_->isEnabled())return;retireLfsPointerWorkbench(false);lfsPointerPending_=true;lfsPointerSubmitted_=q;lfsPointerSubmittedEpoch_=lfsPointerEpoch_;lfsPointerGeneration_=generation_+1;lfsPointerRequest_=id_+1;lfsPointerStatus_->setText(tr("正在读取所选对象；未下载。"));
    gitdock::v1::Request r;*r.mutable_collaboration_local()=*q;queue({Kind::LfsPointerWorkbench,std::move(r)});
}
void MainWindow::completeLfsPointerWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!lfsPointerPending_||job.request.request_id()!=lfsPointerRequest_||job.request.generation()!=lfsPointerGeneration_)return;
    const bool catalog=job.kind==Kind::LfsCatalogWorkbench;auto refuse=[this,catalog](const QString &s){retireLfsPointerWorkbench(catalog);lfsPointerStatus_->setText(s);updateLfsPointerWorkbench();};
    if(!current||!lfsPointerScope()||lfsPointerGeneration_!=generation_||lfsPointerSubmittedEpoch_!=lfsPointerEpoch_){refuse(tr("旧选择已失效；未展示结果。"));return;}
    if(catalog){
        const auto &q=job.request.commit_tree();if(!job.request.has_commit_tree()||q.tree_id()!=lfsPointerTree_||q.oid()!=lfsPointerCommit_||!q.directory().empty()||q.offset()!=0||!q.expected_directory_oid().empty()||!r.has_commit_tree()){refuse(tr("未取得固定根目录结果。"));return;}
        const auto &v=r.commit_tree();if(v.tree_id()!=q.tree_id()||v.oid()!=q.oid()||!v.directory().empty()||v.display_directory()!="/"||!v.directory_oid().empty()||v.missing_directory()||v.offset()!=0||v.total()>10000||v.entries_size()!=int(std::min(v.total(),100u))){refuse(tr("根目录结果范围不一致。"));return;}
        QSet<QByteArray> seen;for(const auto &e:v.entries()){const auto raw=QByteArray::fromStdString(e.path_key());if(raw.isEmpty()||raw.size()>4096||raw.contains('/')||raw.contains('\0')||raw=="."||raw==".."||seen.contains(raw)||!queryPageOid(e.oid(),repo_.object_format())||(e.mode()!=0040000&&e.mode()!=0100644&&e.mode()!=0100755&&e.mode()!=0120000&&e.mode()!=0160000)){refuse(tr("实际根目录条目不一致。"));return;}seen.insert(raw);}
        lfsPointerPending_=false;lfsCatalog_=v;QSignalBlocker block(lfsPointerRows_);lfsPointerRows_->setRowCount(0);
        for(const auto &e:v.entries()){
            if(e.mode()!=0100644&&e.mode()!=0100755)continue;const auto raw=QByteArray::fromStdString(e.path_key());const auto display=qs(e.display_path());if(display.toUtf8()!=raw||display.contains(QChar::Null)||std::any_of(display.begin(),display.end(),[](QChar c){return c.category()==QChar::Other_Control||c.category()==QChar::Other_Format;}))continue;
            const int i=lfsPointerRows_->rowCount();lfsPointerRows_->insertRow(i);auto *path=new QTableWidgetItem(display);path->setData(Qt::UserRole,raw);path->setData(Qt::UserRole+1,qs(e.oid()));path->setData(Qt::AccessibleTextRole,display);path->setToolTip(QStringLiteral("<qt>")+display.toHtmlEscaped()+QStringLiteral("</qt>"));lfsPointerRows_->setItem(i,0,path);lfsPointerRows_->setItem(i,1,new QTableWidgetItem(tr("未知")));lfsPointerRows_->setItem(i,2,new QTableWidgetItem(tr("未读取")));
        }
        lfsPointerRows_->clearSelection();lfsPointerRows_->setCurrentCell(-1,-1);fitLfsPointerRows(lfsPointerRows_);lfsCatalogScope_->setText(tr("已提交普通文件候选 · 根目录前 %1 / %2 项；%3 个可精确选择（不是 LFS 全集）。").arg(v.entries_size()).arg(v.total()).arg(lfsPointerRows_->rowCount()));lfsPointerStatus_->setText(tr("请选择文件并明确查看详情。未下载。"));updateLfsPointerWorkbench();return;
    }
    const auto q=lfsPointerQuery();if(!q||!lfsPointerSubmitted_||!job.request.has_collaboration_local()||job.request.collaboration_local().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=lfsPointerSubmitted_->SerializeAsString()||!r.has_collaboration_local()){refuse(tr("未取得当前所选对象的核验结果。"));return;}
    const auto &v=r.collaboration_local();const int row=lfsPointerRows_->currentRow();const auto *item=lfsPointerRows_->item(row,0);const auto blob=item->data(Qt::UserRole+1).toString();const bool pointer=v.status()=="pointer";const auto attr=lfsPointerAttribute(v.committed_filter()),local=lfsPointerState(v.local_object_state());
    if(v.tree_id()!=q->tree_id()||v.screen()!=57||v.resolved_oid()!=q->revision()||v.total()!=1||v.rows_size()!=1||v.truncated()||v.rows(0).path_key()!=q->path_key()||v.rows(0).oid()!=blob.toStdString()||v.rows(0).display_path()!=utf8(item->text())||v.rows(0).state()!="file"||attr.isEmpty()||(!v.lfs_catalog_known()&&v.lfs_catalog_listed())||(pointer?(!lfsPointerHex(v.pointer_hash())||local.isEmpty()):((v.status()!="not_pointer"&&v.status()!="not_small_pointer")||!v.pointer_hash().empty()||v.pointer_size()||!v.local_object_state().empty()))){refuse(tr("当前所选对象回应不一致。"));return;}
    gitdock::v1::CollaborationLocalResult expected;expected.set_tree_id(q->tree_id());expected.set_screen(57);expected.set_status(v.status());expected.set_resolved_oid(q->revision());expected.set_total(1);expected.set_pointer_hash(v.pointer_hash());expected.set_pointer_size(v.pointer_size());expected.set_local_object_state(v.local_object_state());expected.set_committed_filter(v.committed_filter());expected.set_lfs_catalog_known(v.lfs_catalog_known());expected.set_lfs_catalog_listed(v.lfs_catalog_listed());
    auto *exact=expected.add_rows();exact->set_path_key(q->path_key());exact->set_display_path(utf8(item->text()));exact->set_oid(blob.toStdString());exact->set_state("file");
    if(expected.SerializeAsString()!=v.SerializeAsString()){refuse(tr("当前所选对象包含范围外回应字段。"));return;}
    lfsPointerPending_=false;lfsPointerResult_=v;
    const auto catalogText=!v.lfs_catalog_known()?tr("本机命令目录未知"):v.lfs_catalog_listed()?tr("本机目录列出 LFS（未运行）"):tr("本机目录未列出 LFS");
    QString proof=tr("路径：%1\n提交 blob：%2\n%3\n%4").arg(item->text(),blob,attr,catalogText);
    if(pointer){proof+=tr("\n指针 SHA-256：\n%1\n指针大小：%2 字节\n%3").arg(qs(v.pointer_hash())).arg(qulonglong(v.pointer_size())).arg(local);lfsPointerRows_->item(row,1)->setText(QString::number(qulonglong(v.pointer_size())));lfsPointerRows_->item(row,2)->setText(local);}
    else{proof+=v.status()=="not_pointer"?tr("\n所选 blob 不是 LFS 指针。"):tr("\nblob 超过受限指针读取范围；不判断指针。");lfsPointerRows_->item(row,2)->setText(tr("非指针 / 未确认"));}
    lfsPointerProof_->setPlainText(proof);fitLfsPointerRows(lfsPointerRows_);lfsPointerStatus_->setText(tr("本次所选对象已读取；未运行 LFS、未下载、未修改源。"));updateLfsPointerWorkbench();
}
