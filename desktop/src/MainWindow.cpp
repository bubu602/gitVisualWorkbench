#include <QSpinBox>
#include <QCryptographicHash>
#include <QRegularExpression>
#include <QFile>
#include <QUrl>
#include <QLocale>
#include <QCoreApplication>
#include <QTextEdit>
#include <QPlainTextEdit>
#include "MainWindow.h"
#include "GitHelpWorkbench.h"
#include "OwnedFirstDialog.h"
#include "OwnedRemoteDialog.h"
#include "OwnedPolicyDialog.h"
#include "OwnedUpstreamDialog.h"
#include "WorktreePreviewPane.h"
#include <QApplication>
#include <QMap>
#include <QShortcut>
#include <QAction>
#include <QStyleOption>
#include <QStylePainter>
#include <QKeySequence>
#include <QClipboard>
#include <QCheckBox>
#include <QPoint>
#include <QColor>
#include <QComboBox>
#include <QDir>
#include <QDateTime>
#include <QTimeZone>
#include <QDialog>
#include <QDialogButtonBox>
#include <QTabWidget>
#include <QInputDialog>
#include <QSet>
#include <QFileDialog>
#include <QFileInfo>
#include <QFrame>
#include <QFormLayout>
#include <QFontDatabase>
#include <QHeaderView>
#include <QHBoxLayout>
#include <QGridLayout>
#include <QItemSelectionModel>
#include <QPersistentModelIndex>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QMessageBox>
#include <QPushButton>
#include <QProgressBar>
#include <QScrollArea>
#include <QRegularExpression>
#include <QScrollBar>
#include <QEvent>
#include <QTimer>
#include <QPointer>
#include <QStyle>
#include <QSettings>
#include <QSignalBlocker>
#include <QScopedValueRollback>
#include <QSplitter>
#include <QRadioButton>
#include <QStackedWidget>
#include <QStandardPaths>
#include <QTableView>
#include <QTableWidget>
#include <QStyledItemDelegate>
#include <QTextLayout>
#include <QTextDocument>
#include <QPainter>
#include <QVBoxLayout>
#include <algorithm>
#include <tuple>
#include <functional>
#include <limits>
#include "PatchSelectedInput.h"
#include "BundleDestinationObservation.h"

namespace {
QString qs(const std::string &s) { return QString::fromUtf8(s.data(), static_cast<qsizetype>(s.size())); }
std::string utf8(const QString &s) { auto b = s.toUtf8(); return {b.constData(), static_cast<size_t>(b.size())}; }
bool exactSplitPublication(const gitdock::v1::PatchInputResult &,const gitdock::v1::PatchInputQuery &);
QString splitPublicationSummary(const gitdock::v1::PatchSplitPublication &);
bool exactStoragePackReceipt(const gitdock::v1::StoragePackPublishResult &v,const gitdock::v1::StoragePackPublishQuery &q){
    if(!v.complete()||!v.source_snapshot_rechecked()||v.tree_id()!=q.tree_id()||v.export_plan_id()!=q.export_plan_id()||v.pack_id()!=q.pack_id()||!q.explicitly_publish_local()||!(q.publish_pack()||q.publish_index()))return false;
    auto exact=[&](const gitdock::v1::StoragePackMemberReceipt &p,bool index){const auto expectedName=std::string("gitdock-pack-")+q.file_id()+"-"+q.pack_id()+(index?".idx":".pack");const auto &digest=index?q.expected_index_sha256():q.expected_pack_sha256();const auto size=index?q.expected_index_bytes():q.expected_pack_bytes();return p.created()&&p.verified()&&p.file_name()==expectedName&&p.sha256()==digest&&p.bytes()==size&&size>0&&size<=(index?192u:384u)*1024u&&QRegularExpression("^[0-9a-f]{64}$").match(QString::fromStdString(digest)).hasMatch();};
    return (q.publish_pack()?v.has_pack()&&exact(v.pack(),false):!v.has_pack())&&(q.publish_index()?v.has_index()&&exact(v.index(),true):!v.has_index());
}
bool exactIndexInventory(const gitdock::v1::IndexInspectResult &,size_t);
bool exactPrivateExportOutput(const gitdock::v1::PrivateExportResult &,size_t);
QString missingIndexMeaning(unsigned);
QString visiblePath(QString path) { return path.replace("\r", "\\r").replace("\n", "\\n").replace("\t", "\\t"); }
QLabel *label(const QString &text = {}, const char *name = nullptr) {
    auto *l = new QLabel(text);
    l->setTextFormat(Qt::PlainText); l->setWordWrap(true);
    l->setTextInteractionFlags(Qt::TextSelectableByMouse);
    if (name) l->setObjectName(name);
    return l;
}
// A narrow header deliberately middle-elides the *painted* identity. Its
// complete QLabel text, accessible name and selected copy value remain exact.
// Callers that use text() (recent metadata/help) must never receive ellipsis.
class HeaderIdentityLabel final : public QLabel {
    QString role_,copyValue_;
    int floor_;
    QAction *copy_;
public:
    HeaderIdentityLabel(const QString &role,int floor,QWidget *parent=nullptr):QLabel(parent),role_(role),floor_(floor){
        setTextFormat(Qt::PlainText);setWordWrap(false);setAlignment(Qt::AlignLeft|Qt::AlignVCenter);
        setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Preferred);
        setFocusPolicy(Qt::StrongFocus);setContextMenuPolicy(Qt::ActionsContextMenu);
        copy_=new QAction(QObject::tr("复制完整标识"),this);copy_->setObjectName("headerCopyExact");
        copy_->setShortcut(QKeySequence(QKeySequence::Copy));copy_->setShortcutContext(Qt::WidgetShortcut);addAction(copy_);
        connect(copy_,&QAction::triggered,this,[this]{if(!copyValue_.isEmpty())QApplication::clipboard()->setText(copyValue_);});
    }
    QSize minimumSizeHint()const override{return QSize(floor_,std::max(28,fontMetrics().height()+8));}
    QSize sizeHint()const override{return QSize(std::clamp(fontMetrics().horizontalAdvance(text())+12,floor_,360),minimumSizeHint().height());}
    void identity(const QString &visible,const QString &full={}){
        QLabel::setText(visible);copyValue_=full;
        setAccessibleName(role_+QObject::tr("：")+visible);
        setAccessibleDescription(full.isEmpty()?visible:full);
        setToolTip(QStringLiteral("<qt>%1</qt>").arg(visiblePath(full.isEmpty()?visible:full).toHtmlEscaped()));
        copy_->setEnabled(!full.isEmpty());updateGeometry();update();
    }
protected:
    void paintEvent(QPaintEvent *) override{
        QPainter p(this);QStyleOption option;option.initFrom(this);
        style()->drawPrimitive(QStyle::PE_Widget,&option,&p,this);
        const auto area=contentsRect().adjusted(4,2,-4,-2);
        if(area.width()<=0||area.height()<=0)return;
        const auto visible=fontMetrics().elidedText(text(),Qt::ElideMiddle,area.width());
        p.setFont(font());p.setClipRect(area);
        style()->drawItemText(&p,area,Qt::AlignLeft|Qt::AlignVCenter|Qt::TextSingleLine,palette(),isEnabled(),visible,QPalette::WindowText);
        if(hasFocus()){
            p.setClipping(false);QStyleOptionFocusRect focus;focus.initFrom(this);focus.rect=rect().adjusted(1,1,-1,-1);
            style()->drawPrimitive(QStyle::PE_FrameFocusRect,&focus,&p,this);
        }
    }
};
void setHeaderIdentity(QLabel *label,const QString &visible,const QString &exact={}){
    static_cast<HeaderIdentityLabel*>(label)->identity(visible,exact);
}
// Keep the very same toolbar widgets and actions. The identity group and
// action group share one measured row when they fit; otherwise stack them.
// The one-row layout must not impose its combined minimum on the main window.
class ResponsiveToolbar final : public QWidget {
    QWidget *identity_,*actions_;
    QHBoxLayout *identityRow_,*actionsRow_;
    QBoxLayout *rows_;
    bool scheduled_=false,ready_=false;
    void schedule(){
        if(!ready_||scheduled_)return;scheduled_=true;
        QTimer::singleShot(0,this,[this]{scheduled_=false;arrange();});
    }
    int rowMinimum(QWidget *group)const{return group->minimumSizeHint().width();}
    void arrange(){
        if(!ready_)return;
        const auto margins=rows_->contentsMargins();
        const int available=width()-margins.left()-margins.right();
        const bool stack=available<rowMinimum(identity_)+rowMinimum(actions_)+rows_->spacing();
        const auto direction=stack?QBoxLayout::TopToBottom:QBoxLayout::LeftToRight;
        if(rows_->direction()!=direction){rows_->setDirection(direction);updateGeometry();}
        const int needed=stack?identity_->minimumSizeHint().height()+actions_->minimumSizeHint().height()+rows_->spacing():std::max(identity_->minimumSizeHint().height(),actions_->minimumSizeHint().height());
        const int height=std::max(62,needed+margins.top()+margins.bottom());
        if(minimumHeight()!=height){setMinimumHeight(height);updateGeometry();}
        if(property("stacked").isNull()||property("stacked").toBool()!=stack)setProperty("stacked",stack);
    }
public:
    explicit ResponsiveToolbar(QWidget *parent=nullptr):QWidget(parent){
        setObjectName("toolbar");setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Preferred);setMinimumHeight(62);
        rows_=new QBoxLayout(QBoxLayout::TopToBottom,this);rows_->setContentsMargins(12,6,12,6);rows_->setSpacing(6);
        rows_->setSizeConstraint(QLayout::SetNoConstraint);
        identity_=new QWidget(this);identity_->setObjectName("toolbarIdentity");identity_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);
        actions_=new QWidget(this);actions_->setObjectName("toolbarActions");actions_->setSizePolicy(QSizePolicy::Minimum,QSizePolicy::Fixed);
        identityRow_=new QHBoxLayout(identity_);identityRow_->setContentsMargins(0,0,0,0);identityRow_->setSpacing(6);
        actionsRow_=new QHBoxLayout(actions_);actionsRow_->setContentsMargins(0,0,0,0);actionsRow_->setSpacing(6);
        rows_->addWidget(identity_,1);rows_->addWidget(actions_);
        identity_->installEventFilter(this);actions_->installEventFilter(this);
    }
    QHBoxLayout *identityRow()const{return identityRow_;}
    QHBoxLayout *actionsRow()const{return actionsRow_;}
    void finish(){ready_=true;schedule();}
    QSize minimumSizeHint()const override{
        const auto m=rows_->contentsMargins();
        return QSize(std::max(rowMinimum(identity_),rowMinimum(actions_))+m.left()+m.right(),minimumHeight());
    }
    QSize sizeHint()const override{return QSize(minimumSizeHint().width(),minimumHeight());}
protected:
    void resizeEvent(QResizeEvent *e)override{QWidget::resizeEvent(e);schedule();}
    bool eventFilter(QObject *obj,QEvent *event)override{
        if(event->type()==QEvent::LayoutRequest||event->type()==QEvent::FontChange||event->type()==QEvent::StyleChange)schedule();
        return QWidget::eventFilter(obj,event);
    }
    void changeEvent(QEvent *event)override{QWidget::changeEvent(event);if(event->type()==QEvent::FontChange||event->type()==QEvent::StyleChange)schedule();}
};
// The preview role changes presentation only: the actual fixed command or
// parameter text is unchanged, remains selectable, and is never executed.
QLabel *commandPreviewLabel(const QString &text, const char *name) {
    auto *l=label(text,name);l->setProperty("commandPreview",true);
    auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);
    if(qApp->font().pointSizeF()>0)font.setPointSizeF(qApp->font().pointSizeF());
    l->setFont(font);l->setAlignment(Qt::AlignLeft|Qt::AlignVCenter);
    l->setToolTip(QObject::tr("只读预览；选择或复制文本不会执行命令。"));
    return l;
}
// Long SHA-256 tokens cannot be safely forced into a narrow QLabel: Qt's
// ordinary word wrap preserves the token but may clip it if its minimum is
// ignored. Keep the label's real minimum and make that surface scrollable.
QScrollArea *commandPreviewPane(QLabel *command,const char *name) {
    auto *scroll=new QScrollArea;scroll->setObjectName(name);
    scroll->setAccessibleName(QObject::tr("命令预览滚动区域"));
    scroll->setFrameShape(QFrame::NoFrame);scroll->setWidgetResizable(true);
    scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAsNeeded);scroll->setVerticalScrollBarPolicy(Qt::ScrollBarAsNeeded);
    scroll->setFocusPolicy(Qt::StrongFocus);scroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Preferred);
    scroll->horizontalScrollBar()->setObjectName("commandPreviewHorizontal");scroll->horizontalScrollBar()->setAccessibleName(QObject::tr("横向浏览完整命令"));
    scroll->setMinimumHeight(command->minimumHeight()+scroll->horizontalScrollBar()->sizeHint().height()+2);
    scroll->setWidget(command);return scroll;
}
// Only identity/path result tables without semantic row numbers use this
// layout. Code/diff tables and explicit line-number displays are untouched.
void reviewPathTable(QTableWidget *table) {
    table->setShowGrid(false);table->verticalHeader()->hide();
    table->verticalHeader()->setDefaultSectionSize(std::max(36,table->fontMetrics().height()+12));
    table->verticalHeader()->setMinimumSectionSize(std::max(30,table->fontMetrics().height()+8));
}
// A sidebar action retains its exact actual text, accessible name,
// tooltip, signals and enablement. Only its painting/minimum width adapt;
// exceptionally long specialist labels can be read in the existing tooltip
// without starving the document viewport. All other buttons use Qt unchanged.
class ShellActionButton final : public QPushButton {
public:
    explicit ShellActionButton(const QString &text):QPushButton(text){}
    QSize minimumSizeHint()const override{
        auto hint=QPushButton::minimumSizeHint();
        if(property("shellSidebarAction").toBool())hint.setWidth(std::min(hint.width(),184));
        return hint;
    }
    QSize sizeHint()const override{
        auto hint=QPushButton::sizeHint();
        if(property("shellSidebarAction").toBool())hint.setWidth(std::min(hint.width(),216));
        return hint;
    }
protected:
    void paintEvent(QPaintEvent *event)override{
        if(!property("shellSidebarAction").toBool()){QPushButton::paintEvent(event);return;}
        QStyleOptionButton option;initStyleOption(&option);
        const auto rect=style()->subElementRect(QStyle::SE_PushButtonContents,&option,this);
        option.text=fontMetrics().elidedText(text(),Qt::ElideRight,std::max(1,rect.width()-8));
        QStylePainter painter(this);painter.drawControl(QStyle::CE_PushButton,option);
    }
};
QPushButton *button(const QString &text, bool primary = false) {
    auto *b = new ShellActionButton(text);
    if (primary) b->setProperty("primary", true);
    return b;
}
QPushButton *blocked(const QString &text) {
    auto *b = button(text);
    b->setEnabled(false);
    b->setToolTip(QObject::tr("P0 安全验证期间尚未开放此操作"));
    return b;
}
QFrame *line() { auto *f = new QFrame; f->setFrameShape(QFrame::HLine); return f; }
QVBoxLayout *column(QWidget *w, int margin = 20) {
    auto *l = new QVBoxLayout(w); l->setContentsMargins(margin, margin, margin, margin); l->setSpacing(12); return l;
}
// Reserve the polished content minimum plus a vertical scrollbar gutter.
// The initial hints are measured before the window is shown, before the
// platform's fonts settle, and before labels such as the Git version arrive.
// Follow content layout requests so the splitter always has an up-to-date
// bounded minimum; unusually wide content remains horizontally scrollable.
class ToolScrollWidth final : public QObject {
    QScrollArea *area_;
    const int floor_, ceiling_;
    bool pending_=false;
public:
    ToolScrollWidth(QScrollArea *area,int floor,int ceiling)
        : QObject(area),area_(area),floor_(floor),ceiling_(ceiling) {
        area_->widget()->installEventFilter(this);
        area_->installEventFilter(this);
        area_->setHorizontalScrollBarPolicy(Qt::ScrollBarAsNeeded);
        recalculate();
    }
private:
    void recalculate() {
        auto *content=area_->widget();
        if(!content)return;
        content->ensurePolished();
        const auto width=std::max(content->minimumWidth(),content->minimumSizeHint().width());
        const auto gutter=std::max(area_->style()->pixelMetric(QStyle::PM_ScrollBarExtent,nullptr,area_),
                                   area_->verticalScrollBar()->sizeHint().width())+2*area_->frameWidth();
        const auto minimum=std::clamp(std::max(floor_,width)+gutter,floor_,ceiling_);
        if(area_->minimumWidth()!=minimum)area_->setMinimumWidth(minimum);
    }
    bool eventFilter(QObject *watched,QEvent *event) override {
        switch(event->type()){
        case QEvent::LayoutRequest:
        case QEvent::Show:
        case QEvent::PolishRequest:
        case QEvent::FontChange:
        case QEvent::StyleChange:
            // A queued, coalesced update observes the new layout hints after
            // Qt finishes the current layout/style event. Lifetime is bound
            // to the scroll area via the timer context.
            if(!pending_){
                pending_=true;
                QTimer::singleShot(0,this,[this]{pending_=false;recalculate();});
            }
            break;
        default: break;
        }
        return QObject::eventFilter(watched,event);
    }
};
void sizeToolScroll(QScrollArea *area,int floor,int ceiling) {
    new ToolScrollWidth(area,floor,ceiling);
}
// GD013 only: preserve the entire observed path/branch text in the model,
// painted wrapping and tooltip/copied value; very long rows remain scrollable.
// A bounded line limit is opt-in for any other call site.
class StructureWrapDelegate final : public QStyledItemDelegate {
    QTableWidget *table_;
    int maxLines_,compactBranchColumn_;
    QString compact(QString text,int column)const{
        if(column==compactBranchColumn_&&text.startsWith("refs/heads/"))return text.mid(11);
        return text;
    }
    QStringList lines(const QString &text,const QFont &font,int width) const {
        width=std::max(1,width);QStringList result;
        QTextLayout layout(text,font);QTextOption option;option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);
        layout.setTextOption(option);layout.beginLayout();const QFontMetrics fm(font);
        while(maxLines_<=0||result.size()<maxLines_){
            auto line=layout.createLine();if(!line.isValid())break;line.setLineWidth(width);
            const int start=line.textStart(),length=line.textLength();
            if(maxLines_>0&&result.size()==maxLines_-1&&start+length<text.size()){
                result<<fm.elidedText(text.mid(start),Qt::ElideRight,width);break;
            }
            result<<text.mid(start,length);
        }
        layout.endLayout();if(result.isEmpty())result<<QString();return result;
    }
public:
    StructureWrapDelegate(QTableWidget *table,int maxLines,int compactBranchColumn=-1):QStyledItemDelegate(table),table_(table),maxLines_(maxLines),compactBranchColumn_(compactBranchColumn){}
    QSize sizeHint(const QStyleOptionViewItem &option,const QModelIndex &index) const override {
        QStyleOptionViewItem opt(option);initStyleOption(&opt,index);
        const int width=std::max(1,table_->columnWidth(index.column())-18);
        return QSize(width+18,std::max(34,int(lines(compact(opt.text,index.column()),opt.font,width).size())*QFontMetrics(opt.font).lineSpacing()+12));
    }
    void paint(QPainter *painter,const QStyleOptionViewItem &option,const QModelIndex &index) const override {
        QStyleOptionViewItem opt(option);initStyleOption(&opt,index);const auto text=compact(opt.text,index.column());opt.text.clear();
        const auto *widget=opt.widget;auto *style=widget?widget->style():QApplication::style();
        style->drawControl(QStyle::CE_ItemViewItem,&opt,painter,widget);
        const QRect area=option.rect.adjusted(8,4,-8,-4);if(area.width()<1||area.height()<1)return;
        const auto wrapped=lines(text,opt.font,area.width());const int spacing=QFontMetrics(opt.font).lineSpacing();
        int y=area.top()+std::max(0,(area.height()-int(wrapped.size())*spacing)/2);
        painter->save();painter->setClipRect(area);painter->setFont(opt.font);
        painter->setPen(opt.palette.color((opt.state&QStyle::State_Selected)?QPalette::HighlightedText:QPalette::Text));
        for(const auto &line:wrapped){painter->drawText(QRect(area.left(),y,area.width(),spacing),Qt::AlignLeft|Qt::AlignVCenter|Qt::TextSingleLine,line);y+=spacing;}
        painter->restore();
    }
};
// Measure the real table viewport after splitter/style/scrollbar layout, not
// a fixed 170+130 pixel allocation that leaves the location column near zero.
class StructureTableSizing final : public QObject {
    QTableWidget *table_;std::function<bool()> current_;
    bool pending_=false,dirty_=true,wantReveal_=false,revealPending_=false,revealing_=false;
    quint64 revealRevision_=0;int revealAttempts_=0;
    QPersistentModelIndex selectedValue() const{
        const int row=table_->currentRow();
        auto *cell=row>=0?table_->item(row,1):nullptr;
        if(!cell||table_->isRowHidden(row)||!cell->isSelected()||table_->selectedItems().isEmpty())return {};
        return QPersistentModelIndex(table_->model()->index(row,1));
    }
    void cancelReveal(){wantReveal_=false;++revealRevision_;}
    void schedule(bool dirty=false,bool newIntent=false){
        dirty_=dirty_||dirty;
        // Only an actual selection or outer table geometry/style event
        // creates reveal intent. Layout-internal section/range/viewport
        // changes can carry that intent, never recreate it after user scroll.
        if(newIntent){wantReveal_=true;++revealRevision_;revealAttempts_=0;}
        if(pending_)return;pending_=true;
        QTimer::singleShot(0,this,[this]{pending_=false;resize();});
    }
    void reveal(const QPersistentModelIndex &chosen,quint64 revision){
        if(!wantReveal_||revision!=revealRevision_||!current_()||!table_->isVisible()||!table_->isEnabled()||
           !chosen.isValid()||chosen!=selectedValue())return;
        auto *cell=table_->item(chosen.row(),chosen.column());
        auto *viewport=table_->viewport();if(!cell||viewport->height()<=0)return;
        const QScopedValueRollback<bool> programmatic(revealing_,true);
        const int height=table_->rowHeight(chosen.row());
        table_->scrollToItem(cell,height>viewport->height()?QAbstractItemView::PositionAtTop:QAbstractItemView::EnsureVisible);
        // EnsureVisible may have used the pre-reflow item position. Correct
        // only the actual residual vertical clipping after layout, and only
        // when a complete row fits in the unchanged per-pixel viewport.
        const auto rect=table_->visualItemRect(cell),bounds=viewport->rect();
        if(!rect.isValid()||rect.height()>bounds.height()||table_->verticalScrollMode()!=QAbstractItemView::ScrollPerPixel||
           revision!=revealRevision_||!current_()||chosen!=selectedValue())return;
        const int delta=rect.top()<bounds.top()?rect.top()-bounds.top():rect.bottom()>bounds.bottom()?rect.bottom()-bounds.bottom():0;
        if(delta){auto *bar=table_->verticalScrollBar();bar->setValue(std::clamp(bar->value()+delta,bar->minimum(),bar->maximum()));}
    }
    void resize(){
        if(!current_()||!table_->isVisible()){cancelReveal();return;}
        const int available=table_->viewport()->width();if(available<=0)return;
        const int item=std::clamp(available*27/100,92,172);
        const int state=std::clamp(available*21/100,76,128);
        const int path=std::max(146,available-item-state);
        const bool changed=table_->columnWidth(0)!=item||table_->columnWidth(1)!=path||table_->columnWidth(2)!=state;
        if(changed){table_->setColumnWidth(0,item);table_->setColumnWidth(1,path);table_->setColumnWidth(2,state);}
        if(changed||dirty_){dirty_=false;table_->resizeRowsToContents();}
        if(!wantReveal_||pending_||revealPending_)return;
        // Row/scrollbar changes may schedule another layout pass. Let the
        // newest pass own the reveal, then check the exact selected index
        // again on the next turn; a retired panel or newer selection wins.
        const auto chosen=selectedValue();const auto revision=revealRevision_;
        if(!chosen.isValid()){cancelReveal();return;}
        revealPending_=true;
        QTimer::singleShot(0,this,[this,chosen,revision]{
            revealPending_=false;
            if(!wantReveal_)return;
            if(pending_||revision!=revealRevision_||chosen!=selectedValue()){schedule();return;}
            if(!current_()||!table_->isVisible()||!table_->isEnabled()){cancelReveal();return;}
            if(++revealAttempts_>4){cancelReveal();return;}
            reveal(chosen,revision);
            // A reveal can itself trigger one real scrollbar/layout reflow.
            // Carry the same bounded intent only while another pass is due.
            if(revision==revealRevision_&&!pending_)wantReveal_=false;
        });
    }
public:
    StructureTableSizing(QTableWidget *table,std::function<bool()> current):QObject(table),table_(table),current_(std::move(current)){
        table_->viewport()->installEventFilter(this);table_->installEventFilter(this);
        connect(table_->model(),&QAbstractItemModel::dataChanged,this,[this]{schedule(true);});
        connect(table_,&QTableWidget::currentCellChanged,this,[this]{schedule(false,true);});
        connect(table_,&QTableWidget::itemSelectionChanged,this,[this]{schedule(false,true);});
        connect(table_->verticalHeader(),&QHeaderView::sectionResized,this,[this]{schedule();});
        connect(table_->verticalScrollBar(),&QScrollBar::rangeChanged,this,[this]{schedule();});
        connect(table_->verticalScrollBar(),&QScrollBar::sliderPressed,this,[this]{if(!revealing_)cancelReveal();});
        connect(table_->verticalScrollBar(),&QAbstractSlider::actionTriggered,this,[this]{if(!revealing_)cancelReveal();});
        schedule(true,true);
    }
private:
    bool eventFilter(QObject *watched,QEvent *event) override {
        if(event->type()==QEvent::Resize||event->type()==QEvent::Show)schedule(false,watched==table_);
        else if(event->type()==QEvent::FontChange||event->type()==QEvent::StyleChange)schedule(true,watched==table_);
        else if((event->type()==QEvent::Wheel||event->type()==QEvent::Scroll)&&!revealing_)cancelReveal();
        return QObject::eventFilter(watched,event);
    }
};
// GD013 registration catalog: keep a real selected row visible through
// native row measurement, initial layout and normal selection/resize. The
// outer pane and the inner table still scroll independently by user input.
class StructureCatalogSizing final : public QObject {
    QTableWidget *table_;QScrollArea *outer_;bool pending_=false,dirty_=true,revealPending_=false;
    int selectedRow()const{
        const int row=table_->currentRow();const auto *cell=table_->currentItem();
        return row>=0&&cell&&cell->row()==row&&cell->isSelected()&&!table_->isRowHidden(row)?row:-1;
    }
    void reveal(){
        const int row=selectedRow();if(row<0||!table_->isVisible()||!table_->isEnabled()||table_->property("structurePreserveCatalogScroll").toBool())return;
        auto *cell=table_->item(row,0);if(!cell||table_->viewport()->height()<=0)return;
        const bool tall=table_->rowHeight(row)>table_->viewport()->height();
        table_->scrollToItem(cell,tall?QAbstractItemView::PositionAtTop:QAbstractItemView::EnsureVisible);
        // Scroll only enough to reveal the actual painted selected row; do not
        // reset the surrounding scroll position or intercept manual scrolling.
        const auto rect=table_->visualItemRect(cell).intersected(table_->viewport()->rect());
        if(rect.isEmpty()||outer_->viewport()->height()<=0)return;
        const auto top=table_->viewport()->mapTo(outer_->viewport(),rect.topLeft()).y();
        const auto bottom=top+rect.height()-1;auto *bar=outer_->verticalScrollBar();
        if(rect.height()>outer_->viewport()->height()||top<0)bar->setValue(bar->value()+top);
        else if(bottom>=outer_->viewport()->height())bar->setValue(bar->value()+bottom-outer_->viewport()->height()+1);
    }
    void measure(){
        if(!table_->isVisible()||outer_->viewport()->height()<=0)return;
        if(dirty_){dirty_=false;table_->resizeRowsToContents();}
        const int header=std::max(table_->horizontalHeader()->height(),table_->horizontalHeader()->sizeHint().height());
        const int chrome=header+2*table_->frameWidth()+2+(table_->horizontalScrollBar()->maximum()>0?table_->horizontalScrollBar()->sizeHint().height():0);
        const int budget=std::max(84,outer_->viewport()->height());const int row=selectedRow();
        const int needed=row>=0?std::clamp(chrome+table_->rowHeight(row),84,budget):84;
        const int usual=std::max(132,2*table_->verticalHeader()->defaultSectionSize()+chrome);
        const int available=outer_->viewport()->height()-table_->mapTo(outer_->widget(),QPoint(0,0)).y();
        // Preserve the usual two-row pane in wide layouts. Compact it to the
        // actual available height when possible, never below one measured row
        // (unless that row exceeds the entire viewport and must scroll).
        const int height=std::clamp(std::max(needed,std::min(usual,available)),84,budget);
        if(table_->minimumHeight()!=needed||table_->maximumHeight()!=height){
            table_->setMaximumHeight(height);table_->setMinimumHeight(needed);
        }
        if(!table_->property("structurePreserveCatalogScroll").toBool()&&!revealPending_){revealPending_=true;QTimer::singleShot(0,this,[this]{revealPending_=false;reveal();});}
    }
    void schedule(bool dirty=false){
        dirty_=dirty_||dirty;if(pending_)return;pending_=true;
        QTimer::singleShot(0,this,[this]{pending_=false;measure();});
    }
public:
    StructureCatalogSizing(QTableWidget *table,QScrollArea *outer):QObject(table),table_(table),outer_(outer){
        table_->installEventFilter(this);table_->viewport()->installEventFilter(this);outer_->viewport()->installEventFilter(this);
        connect(table_->horizontalHeader(),&QHeaderView::sectionResized,this,[this]{schedule(true);});
        connect(table_,&QTableWidget::itemSelectionChanged,this,[this]{table_->setProperty("structurePreserveCatalogScroll",false);schedule();});
        connect(table_,&QTableWidget::currentCellChanged,this,[this](int row,int,int previous,int){if(row!=previous)table_->setProperty("structurePreserveCatalogScroll",false);schedule();});schedule(true);
    }
private:
    bool eventFilter(QObject *watched,QEvent *event)override{
        if(event->type()==QEvent::Resize||event->type()==QEvent::Show){
            // A real outer viewport change is new reveal intent; transient
            // inner layout events during an append must retain manual anchor.
            if(watched==outer_->viewport()||event->type()==QEvent::Show)table_->setProperty("structurePreserveCatalogScroll",false);
            schedule();
        }else if(event->type()==QEvent::FontChange||event->type()==QEvent::StyleChange){if(watched==table_)table_->setProperty("structurePreserveCatalogScroll",false);schedule(true);}
        return QObject::eventFilter(watched,event);
    }
};
// The document split follows the original query/results proportions at a
// wide viewport without starving native compact path/status columns.
class StructurePaneSizing final : public QObject {
    QSplitter *split_;bool queued_=false;int previousWidth_=0;
    void schedule(){if(queued_)return;queued_=true;QTimer::singleShot(0,this,[this]{
        queued_=false;const int available=split_->width()-split_->handleWidth();if(available<=0||available==previousWidth_)return;
        previousWidth_=available;const int left=std::clamp(available*37/100,214,480);
        if(available-left>=280)split_->setSizes({left,available-left});
    });}
public:
    explicit StructurePaneSizing(QSplitter *split):QObject(split),split_(split){split_->installEventFilter(this);schedule();}
private:
    bool eventFilter(QObject *watched,QEvent *event) override{
        if(event->type()==QEvent::Resize||event->type()==QEvent::Show)schedule();
        return QObject::eventFilter(watched,event);
    }
};
void configureTable(QTableView *v) {
    v->verticalHeader()->hide(); v->setShowGrid(false); v->setAlternatingRowColors(false);
    v->setSelectionBehavior(QAbstractItemView::SelectRows);
    v->setEditTriggers(QAbstractItemView::NoEditTriggers);
    v->verticalHeader()->setDefaultSectionSize(44);
    v->horizontalHeader()->setMinimumSectionSize(40);
    v->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);
    v->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);
}
}
MainWindow::MainWindow() : core_(this), model_(this), previewModel_(this) {
    setWindowTitle("GitDock — Git Visual Workbench");
    resize(1600, 900); setMinimumSize(920, 580);
    buildUi(); loadRecents(); updateControls();
    connect(&core_, &CoreClient::online, this, &MainWindow::beginHello);
    connect(&core_, &CoreClient::response, this, &MainWindow::result);
    connect(&core_, &CoreClient::offline, this, &MainWindow::offline);
}
void MainWindow::buildUi() {
    auto *root = new QWidget; setCentralWidget(root);
    auto *outer = new QVBoxLayout(root); outer->setContentsMargins(0,0,0,0); outer->setSpacing(0);
    auto *toolbar=new ResponsiveToolbar(root);
    auto *identity=toolbar->identityRow();auto *top=toolbar->actionsRow();
    auto *logo=label("◈  GitDock","brand");logo->setWordWrap(false);logo->setSizePolicy(QSizePolicy::Fixed,QSizePolicy::Preferred);identity->addWidget(logo);
    auto *repoButton=button(tr("打开仓库…"));repoButton->setObjectName("toolbarOpenRepository");identity->addWidget(repoButton);
    connect(repoButton,&QPushButton::clicked,this,&MainWindow::chooseDirectory);
    repoName_=new HeaderIdentityLabel(tr("当前仓库"),104);repoName_->setObjectName("toolbarRepository");
    setHeaderIdentity(repoName_,tr("未打开仓库"));identity->addWidget(repoName_,3);
    branchName_=new HeaderIdentityLabel(tr("当前分支"),70);branchName_->setObjectName("toolbarBranch");
    setHeaderIdentity(branchName_,QStringLiteral("—"));identity->addWidget(branchName_,2);
    refresh_ = button(tr("刷新")); top->addWidget(refresh_);
    connect(refresh_, &QPushButton::clicked, this, [this] { if (hasRepo_) openTrusted(authorizedPath_); });
    fetchReview_=button(tr("抓取"));pullReview_=button(tr("拉取"));pushReview_=button(tr("推送"));
    for(auto *b:{fetchReview_,pullReview_,pushReview_}){top->addWidget(b);b->setToolTip(tr("仅打开远端安全复核，不联网或执行操作"));connect(b,&QPushButton::clicked,this,&MainWindow::requestRemoteConfiguration);}
    topStash_=button(tr("贮藏记录"));top->addWidget(topStash_);
    connect(topStash_,&QPushButton::clicked,this,[this]{browseRefs(gitdock::v1::REF_LIST_STASH);});
    topMerge_=button(tr("合并预览"));top->addWidget(topMerge_);
    connect(topMerge_,&QPushButton::clicked,this,&MainWindow::startMergeReview);
    auto *commandCenter=button(tr("命令中心"));commandCenter->setObjectName("commandCenter");top->addWidget(commandCenter);
    connect(commandCenter,&QPushButton::clicked,this,[this]{showCommandCenter();});
    auto *shortcut=new QShortcut(QKeySequence(Qt::CTRL|Qt::Key_K),this);connect(shortcut,&QShortcut::activated,this,[this]{showCommandCenter();});
    cancel_ = button(tr("取消查询")); top->addWidget(cancel_);
    connect(cancel_, &QPushButton::clicked, this, [this] {
        if(drafting()) resetPreviewRows();
        if(pages_->currentWidget()==worktreePage_) {
            if(active_ && (active_->kind==Kind::Tracked || active_->kind==Kind::RefreshInventory))
                worktreePane_->resetInventory(tr("已取消查询。点击「刷新文件状态」可重新读取。"));
            else worktreePane_->cancelSelection();
        }
        pending_.reset(); ++generation_; cancelActive(); updateControls();
    });
    toolbar->finish();outer->addWidget(toolbar);
    auto *split = new QSplitter(Qt::Horizontal);
    auto *nav = new QWidget; nav->setObjectName("sidebar");
    auto *side = column(nav,10);side->setSpacing(4);
    // The native Windows vertical gutter leaves at most 286 pixels
    // in the 300px sidebar. Preserve complete real labels/fonts and
    // vertical target sizes by using compact horizontal insets instead
    // of spending 20px on non-interactive margins.
    side->setContentsMargins(6,8,6,8);
    auto *primaryHeading=label(tr("常用导航"),"section");side->addWidget(primaryHeading);
    auto *recentNav = button(tr("▱  最近仓库"));recentNav->setObjectName("recentRepositoryNav");side->addWidget(recentNav);
    auto *repositoryHeading=label(tr("仓库与安全"),"section");side->addWidget(repositoryHeading);
    auto *gitHelp=button(tr("Git 帮助"));gitHelp->setObjectName("gitHelp");side->addWidget(gitHelp);connect(gitHelp,&QPushButton::clicked,this,&MainWindow::openGitHelpWorkbench);
    configDraft_=button(tr("本地配置编辑草稿"));side->addWidget(configDraft_);connect(configDraft_,&QPushButton::clicked,this,&MainWindow::openConfigDraft);
    maintenanceConfig_=button(tr("大型仓库维护诊断"));side->addWidget(maintenanceConfig_);
    connect(maintenanceConfig_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;
        leavePreview();pages_->setCurrentWidget(historyPage_);
        gitdock::v1::Request r;r.mutable_maintenance_config()->set_tree_id(repo_.tree_id());queue({Kind::MaintenanceConfig,std::move(r)});
    });
    batchCheck_=button(tr("批量检查仓库"));side->addWidget(batchCheck_);connect(batchCheck_,&QPushButton::clicked,this,&MainWindow::showBatchCheck);
    batchCheck_->setObjectName("batchRepositoryQuick");batchPageNav_=button(tr("批量检查工作台"));batchPageNav_->setObjectName("batchRepositoryPageNav");side->addWidget(batchPageNav_);connect(batchPageNav_,&QPushButton::clicked,this,&MainWindow::openBatchCheckPage);
    connectionSecurity_=button(tr("身份与连接安全诊断"));connectionSecurity_->setObjectName("connectionSecurityButton");side->addWidget(connectionSecurity_);
    connect(connectionSecurity_,&QPushButton::clicked,this,&MainWindow::openConnectionSecurity);
    hookReviewNav_=button(tr("钩子管理 · 只读审查"));hookReviewNav_->setObjectName("hookReviewWorkbenchNav");side->addWidget(hookReviewNav_);connect(hookReviewNav_,&QPushButton::clicked,this,&MainWindow::openHookReviewWorkbench);
    transportSecurity_=button(tr("传输组件安全诊断"));transportSecurity_->setObjectName("transportSecurityButton");side->addWidget(transportSecurity_);
    connect(transportSecurity_,&QPushButton::clicked,this,&MainWindow::openTransportSecurity);
    legacyHttpFetchNav_=button(tr("旧式 HTTP 获取 · 本地诊断"));legacyHttpFetchNav_->setObjectName("legacyHttpFetchNav");side->addWidget(legacyHttpFetchNav_);connect(legacyHttpFetchNav_,&QPushButton::clicked,this,[this]{openLegacyHttpFetchWorkbench(QString{});});
    httpsRemoteNav_=button(tr("HTTPS 远程助手 · 本地诊断"));httpsRemoteNav_->setObjectName("httpsRemoteNav");side->addWidget(httpsRemoteNav_);connect(httpsRemoteNav_,&QPushButton::clicked,this,[this]{openHttpsRemoteWorkbench(QString{});});
    ftpsRemoteNav_=button(tr("FTPS 兼容助手 · 本地诊断"));ftpsRemoteNav_->setObjectName("ftpsRemoteNav");side->addWidget(ftpsRemoteNav_);connect(ftpsRemoteNav_,&QPushButton::clicked,this,[this]{openFtpsRemoteWorkbench(QString{});});
    legacyHttpPushNav_=button(tr("旧式 HTTP 推送 · 安全诊断"));legacyHttpPushNav_->setObjectName("legacyHttpPushNav");side->addWidget(legacyHttpPushNav_);connect(legacyHttpPushNav_,&QPushButton::clicked,this,[this]{openLegacyHttpPushWorkbench(QStringLiteral("origin"));});
    privateAuth_=button(tr("远程认证失败（本机诊断）"));privateAuth_->setObjectName("privateAuthButton");side->addWidget(privateAuth_);connect(privateAuth_,&QPushButton::clicked,this,&MainWindow::openPrivateAuth);
    environment_=button(tr("环境与版本诊断"));side->addWidget(environment_);connect(environment_,&QPushButton::clicked,this,&MainWindow::showEnvironment);
    auto *audit=button(tr("任务与操作日志"));audit->setObjectName("taskAuditButton");side->addWidget(audit);
    connect(audit,&QPushButton::clicked,this,[this]{core_.taskAudit().showDialog(this,[this]{
        if(!hasRepo_||repo_.bare()||active_) {setStatus(tr("请打开当前工作树并等待查询结束后重新检查占用。"));return;}
        gitdock::v1::Request r;r.mutable_write_occupancy()->set_tree_id(repo_.tree_id());queue({Kind::WriteOccupancy,std::move(r)});
    },[this](const QString &workspace,const QString &plan){showOwnedRemoteDialog(this,gitPath_,&core_.taskAudit(),workspace,plan,true);});});
    auto *backupInspect=button(tr("本地备份核验（只读）"));backupInspect->setObjectName("backupInspectButton");side->addWidget(backupInspect);
    connect(backupInspect,&QPushButton::clicked,this,&MainWindow::requestBackupInspection);
    auto *enrollment=button(tr("现有仓库写入登记预检（只读）"));side->addWidget(enrollment);
    connect(enrollment,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_){setStatus(tr("请先打开可信仓库并等待查询结束。"));return;}
        gitdock::v1::Request r;r.mutable_enrollment_preflight()->set_tree_id(repo_.tree_id());queue({Kind::EnrollmentPreflight,std::move(r)});
    });
    auto *ownedFirst=button(tr("应用自有提交练习（受限）"));side->addWidget(ownedFirst);
    connect(ownedFirst,&QPushButton::clicked,this,[this]{showOwnedFirstDialog(this,gitPath_);});
    auto *ordinaryFirstReceipt=button(tr("普通首次提交回执核验"));side->addWidget(ordinaryFirstReceipt);
    connect(ordinaryFirstReceipt,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||repo_.bare()){setStatus(tr("请先打开同一可信仓库并等待查询结束。"));return;}
        const auto root=qs(repo_.root());if(showOrdinaryFirstDialog(this,gitPath_,root,std::string{},QString{}))openTrusted(root);
    });
    auto *ordinaryMultiReceipt=button(tr("多文件首次提交回执核验"));side->addWidget(ordinaryMultiReceipt);
    connect(ordinaryMultiReceipt,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||repo_.bare()){setStatus(tr("请先打开同一可信仓库并等待查询结束。"));return;}
        const auto root=qs(repo_.root());if(showOrdinaryFirstMultiDialog(this,gitPath_,root,std::vector<std::string>{},QString{}))openTrusted(root);
    });
    auto *ordinaryBornReceipt=button(tr("普通后续提交回执核验"));side->addWidget(ordinaryBornReceipt);
    connect(ordinaryBornReceipt,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||repo_.bare()||repo_.head_oid().empty()){setStatus(tr("请先打开同一可信已提交仓库。"));return;}
        const auto root=qs(repo_.root());if(showOrdinaryBornDialog(this,gitPath_,root,std::vector<std::string>{},qs(repo_.head_oid()),QString{}))openTrusted(root);
    });
    auto *ordinaryAmendReceipt=button(tr("仅修订说明回执核验"));side->addWidget(ordinaryAmendReceipt);
    connect(ordinaryAmendReceipt,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||repo_.bare()||repo_.head_oid().empty()){setStatus(tr("请先打开同一可信已提交仓库。"));return;}
        const auto root=qs(repo_.root());if(showOrdinaryBornDialog(this,gitPath_,root,{},qs(repo_.head_oid()),QString{},true))openTrusted(root);
    });
    auto *ordinaryStashKeepReceipt=button(tr("首次贮藏回执核验"));side->addWidget(ordinaryStashKeepReceipt);
    connect(ordinaryStashKeepReceipt,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||repo_.bare()||repo_.head_oid().empty()){setStatus(tr("请先打开同一可信已提交仓库。"));return;}
        const auto root=qs(repo_.root());if(showOrdinaryBornDialog(this,gitPath_,root,{},qs(repo_.head_oid()),QString{},false,true))openTrusted(root);
    });
    auto *ownedRemote=button(tr("应用自有本地远端演练"));ownedRemote->setObjectName("ownedRemoteEntry");side->addWidget(ownedRemote);
    connect(ownedRemote,&QPushButton::clicked,this,[this]{showOwnedRemoteDialog(this,gitPath_,&core_.taskAudit(),QString(),QString(),false);});
    auto *ownedPolicy=button(tr("本地接收策略与版本变化"));ownedPolicy->setObjectName("ownedPolicyEntry");side->addWidget(ownedPolicy);
    connect(ownedPolicy,&QPushButton::clicked,this,[this]{showOwnedPolicyDialog(this,gitPath_);});
    auto *ownedUpstream=button(tr("自有本地跟踪核验"));ownedUpstream->setObjectName("ownedUpstreamEntry");side->addWidget(ownedUpstream);
    connect(ownedUpstream,&QPushButton::clicked,this,[this]{showOwnedUpstreamDialog(this,gitPath_,{},{});});
    repoOverview_=button(tr("仓库结构"));repoOverview_->setObjectName("repositoryStructure");side->addWidget(repoOverview_);connect(repoOverview_,&QPushButton::clicked,this,&MainWindow::showRepositoryOverview);
    indexExportNav_=button(tr("导出索引文件 · 独立副本"));indexExportNav_->setObjectName("indexExportWorkbenchNav");side->addWidget(indexExportNav_);connect(indexExportNav_,&QPushButton::clicked,this,&MainWindow::openIndexExportWorkbench);
    extractNav_=button(tr("提取临时文件"));extractNav_->setObjectName("extractWorkbenchNav");side->addWidget(extractNav_);connect(extractNav_,&QPushButton::clicked,this,&MainWindow::openExtractWorkbench);
    mailParseNav_=button(tr("解析单封邮件"));mailParseNav_->setObjectName("mailParseWorkbenchNav");side->addWidget(mailParseNav_);connect(mailParseNav_,&QPushButton::clicked,this,&MainWindow::openMailParseWorkbench);
    trailerNav_=button(tr("提交附加信息"));trailerNav_->setObjectName("trailerWorkbenchNav");side->addWidget(trailerNav_);connect(trailerNav_,&QPushButton::clicked,this,&MainWindow::openTrailerWorkbench);
    stripspaceNav_=button(tr("规范提交说明"));stripspaceNav_->setObjectName("stripspaceWorkbenchNav");side->addWidget(stripspaceNav_);connect(stripspaceNav_,&QPushButton::clicked,this,&MainWindow::openStripspaceWorkbench);
    patchFileCompareNav_=button(tr("稳定补丁 · 文件比较"));patchFileCompareNav_->setObjectName("patchFileCompareWorkbenchNav");side->addWidget(patchFileCompareNav_);connect(patchFileCompareNav_,&QPushButton::clicked,this,&MainWindow::openPatchFileCompareWorkbench);
    patchStableNav_=button(tr("稳定补丁标识"));patchStableNav_->setObjectName("patchStableWorkbenchNav");side->addWidget(patchStableNav_);connect(patchStableNav_,&QPushButton::clicked,this,&MainWindow::openPatchStableWorkbench);
    registeredWorktreeNav_=button(tr("关联工作树核对"));registeredWorktreeNav_->setObjectName("registeredWorktreeWorkbenchNav");side->addWidget(registeredWorktreeNav_);connect(registeredWorktreeNav_,&QPushButton::clicked,this,&MainWindow::openRegisteredWorktreeWorkbench);
    graphVerifyNav_=button(tr("提交图索引验证"));graphVerifyNav_->setObjectName("graphVerifyWorkbenchNav");side->addWidget(graphVerifyNav_);connect(graphVerifyNav_,&QPushButton::clicked,this,&MainWindow::openGraphVerifyWorkbench);
    midxVerifyNav_=button(tr("多包索引验证"));midxVerifyNav_->setObjectName("midxVerifyWorkbenchNav");side->addWidget(midxVerifyNav_);connect(midxVerifyNav_,&QPushButton::clicked,this,&MainWindow::openMidxVerifyWorkbench);
    writeOccupancyNav_=button(tr("仓库写入占用（只读）"));writeOccupancyNav_->setObjectName("writeOccupancyWorkbenchNav");side->addWidget(writeOccupancyNav_);connect(writeOccupancyNav_,&QPushButton::clicked,this,&MainWindow::openWriteOccupancyWorkbench);
    archiveSourceNav_=button(tr("归档来源查询"));archiveSourceNav_->setObjectName("archiveSourceWorkbenchNav");side->addWidget(archiveSourceNav_);connect(archiveSourceNav_,&QPushButton::clicked,this,&MainWindow::openArchiveSourceWorkbench);
    submoduleComponentNav_=button(tr("子模块处理诊断"));submoduleComponentNav_->setObjectName("submoduleComponentWorkbenchNav");side->addWidget(submoduleComponentNav_);connect(submoduleComponentNav_,&QPushButton::clicked,this,&MainWindow::openSubmoduleComponentWorkbench);
    mailmapPageNav_=button(tr("作者身份映射"));mailmapPageNav_->setObjectName("mailmapPageWorkbenchNav");side->addWidget(mailmapPageNav_);connect(mailmapPageNav_,&QPushButton::clicked,this,&MainWindow::openMailmapWorkbench);
    patchMailTools_=button(tr("本地补丁与邮件"));side->addWidget(patchMailTools_);connect(patchMailTools_,&QPushButton::clicked,this,&MainWindow::openPatchMailTools);
    auto *advanced=button(tr("高级参数编辑"));advanced->setObjectName("advancedLogButton");side->addWidget(advanced);connect(advanced,&QPushButton::clicked,this,[this]{prepareAdvancedLog();});
    auto *terminal=button(tr("仓库终端与输出（只读）"));terminal->setObjectName("terminalOutputButton");side->addWidget(terminal);connect(terminal,&QPushButton::clicked,this,[this]{showTerminalSessions();});
    checkoutStateNav_=button(tr("当前检出状态 · 只读核对"));checkoutStateNav_->setObjectName("checkoutStateNav");side->addWidget(checkoutStateNav_);connect(checkoutStateNav_,&QPushButton::clicked,this,&MainWindow::openCheckoutStateWorkbench);
    auto *internal=button(tr("兼容与内部组件"));internal->setObjectName("internalComponentsButton");side->addWidget(internal);connect(internal,&QPushButton::clicked,this,&MainWindow::chooseInternalComponent);
    commitSignatureNav_=button(tr("提交签名元数据"));commitSignatureNav_->setObjectName("commitSignatureWorkbenchNav");side->addWidget(commitSignatureNav_);connect(commitSignatureNav_,&QPushButton::clicked,this,&MainWindow::openCommitSignatureWorkbench);
    initCompatNav_=button(tr("初始化兼容入口"));initCompatNav_->setObjectName("initCompatWorkbenchNav");side->addWidget(initCompatNav_);connect(initCompatNav_,&QPushButton::clicked,this,&MainWindow::openInitCompatWorkbench);
    archiveWriter_.nav=button(tr("归档写入诊断"));archiveWriter_.nav->setObjectName("archiveWriterWorkbenchNav");side->addWidget(archiveWriter_.nav);connect(archiveWriter_.nav,&QPushButton::clicked,this,[this]{openPassiveComponentWorkbench(194);});
    graphicalPrompt_.nav=button(tr("图形确认诊断"));graphicalPrompt_.nav->setObjectName("graphicalPromptWorkbenchNav");side->addWidget(graphicalPrompt_.nav);connect(graphicalPrompt_.nav,&QPushButton::clicked,this,[this]{openPassiveComponentWorkbench(198);});
    scriptLocaleNav_=button(tr("脚本语言环境"));scriptLocaleNav_->setObjectName("scriptLocaleWorkbenchNav");side->addWidget(scriptLocaleNav_);connect(scriptLocaleNav_,&QPushButton::clicked,this,&MainWindow::openScriptLocaleWorkbench);
    privateClone_=button(tr("克隆仓库（私有本地）"));privateClone_->setObjectName("privateCloneButton");side->addWidget(privateClone_);connect(privateClone_,&QPushButton::clicked,this,&MainWindow::openPrivateClone);
    auto *addTree=button(tr("添加工作树（私有预检）"));addTree->setObjectName("worktreeAddReviewButton");side->addWidget(addTree);connect(addTree,&QPushButton::clicked,this,&MainWindow::prepareWorktreeAddReview);
    const QStringList localCollabNames={tr("子模块更新范围"),tr("稀疏检出范围"),tr("补全缺失内容（估算）"),tr("LFS 对象详情")};
    for(int i=0;i<localCollabNames.size();++i){auto *b=button(localCollabNames[i]);b->setObjectName(QStringLiteral("localCollaboration%1").arg(54+i));side->addWidget(b);connect(b,&QPushButton::clicked,this,[this,i]{prepareLocalCollaboration(54+i);});}
    for(bool bundle:{true,false}){auto *b=button(bundle?tr("离线仓库包（私有候选）"):tr("导出版本快照（私有候选）"));b->setObjectName(bundle?"bundleCandidateButton":"archiveCandidateButton");side->addWidget(b);connect(b,&QPushButton::clicked,this,[this,bundle]{prepareSnapshotExport(bundle);});}
    trackingGraph_=button(tr("本地跟踪分歧"));side->addWidget(trackingGraph_);
    ancestorGraph_=button(tr("比较共同祖先"));side->addWidget(ancestorGraph_);
    connect(trackingGraph_,&QPushButton::clicked,this,[this]{queryFixedGraph(true);});
    connect(ancestorGraph_,&QPushButton::clicked,this,[this]{queryFixedGraph(false);});
    auto *migrationHeading=label(tr("文件、恢复与迁移"),"section");side->addWidget(migrationHeading);
    auto *realIgnore=button(tr("创建共享忽略规则 · 实际空仓库"));realIgnore->setObjectName("ordinaryIgnoreCreate");realIgnore->setEnabled(false);side->addWidget(realIgnore);connect(realIgnore,&QPushButton::clicked,this,&MainWindow::openOrdinaryIgnoreCreate);
    ignoreEditor_=button(tr("编辑忽略规则 · 私有练习"));ignoreEditor_->setObjectName("ignoreEditorButton");side->addWidget(ignoreEditor_);connect(ignoreEditor_,&QPushButton::clicked,this,&MainWindow::queryIgnoreEditor);
    undoPreflight_=button(tr("撤销操作 · 证据预检"));undoPreflight_->setObjectName("undoPreflightButton");side->addWidget(undoPreflight_);connect(undoPreflight_,&QPushButton::clicked,this,&MainWindow::queryUndoPreflight);
    flow10Stash_=button(tr("选定贮藏 · 固定分支私有冲突预演"));flow10Stash_->setObjectName("flow10StashButton");side->addWidget(flow10Stash_);connect(flow10Stash_,&QPushButton::clicked,this,&MainWindow::requestFlow10StashChoices);
    flow08Review_=button(tr("分离提交与分支占用复核"));flow08Review_->setObjectName("flow08ReviewButton");side->addWidget(flow08Review_);connect(flow08Review_,&QPushButton::clicked,this,&MainWindow::requestFlow08Review);
    linkedStageGuard_=button(tr("关联工作树 · 暂存占用核查"));linkedStageGuard_->setObjectName("linkedStageGuardButton");side->addWidget(linkedStageGuard_);connect(linkedStageGuard_,&QPushButton::clicked,this,&MainWindow::requestLinkedStagePreview);
    ordinaryUnstageLines_=button(tr("选行取消暂存 · 普通文件"));ordinaryUnstageLines_->setObjectName("ordinaryUnstageLinesButton");side->addWidget(ordinaryUnstageLines_);connect(ordinaryUnstageLines_,&QPushButton::clicked,this,[this]{queryOrdinaryUnstageLines();});
    ordinaryUnstage_=button(tr("取消暂存 · 单个普通文件"));ordinaryUnstage_->setObjectName("ordinaryUnstageButton");side->addWidget(ordinaryUnstage_);connect(ordinaryUnstage_,&QPushButton::clicked,this,[this]{queryOrdinaryUnstage();});
    ordinaryFileDelete_=button(tr("删除已跟踪工作文件 · 私有预演"));ordinaryFileDelete_->setObjectName("ordinaryFileDeleteButton");side->addWidget(ordinaryFileDelete_);connect(ordinaryFileDelete_,&QPushButton::clicked,this,[this]{queryOrdinaryFileDelete();});
    ordinaryClean_=button(tr("清理未跟踪文件 · 仅复核与备份"));ordinaryClean_->setObjectName("ordinaryCleanButton");side->addWidget(ordinaryClean_);connect(ordinaryClean_,&QPushButton::clicked,this,[this]{queryOrdinaryClean();});
    ordinaryUntrack_=button(tr("停止跟踪 · 受限普通事务"));ordinaryUntrack_->setObjectName("ordinaryUntrackButton");side->addWidget(ordinaryUntrack_);connect(ordinaryUntrack_,&QPushButton::clicked,this,[this]{queryOrdinaryUntrack();});
    ordinaryRestore_=button(tr("恢复缺失文件 · 受限普通事务"));ordinaryRestore_->setObjectName("ordinaryRestoreButton");side->addWidget(ordinaryRestore_);connect(ordinaryRestore_,&QPushButton::clicked,this,[this]{queryOrdinaryRestore();});
    fileOperation_=button(tr("文件与贮藏 · 私有练习"));fileOperation_->setObjectName("fileOperationButton");side->addWidget(fileOperation_);connect(fileOperation_,&QPushButton::clicked,this,[this]{queryFileOperation();});
    commitIgnore_=button(tr("忽略规则检查"));commitIgnore_->setObjectName("commitIgnoreButton");side->addWidget(commitIgnore_);connect(commitIgnore_,&QPushButton::clicked,this,&MainWindow::queryCommitIgnore);
    attributesPageNav_=button(tr("文件属性工作台"));attributesPageNav_->setObjectName("attributesPageNav");side->addWidget(attributesPageNav_);connect(attributesPageNav_,&QPushButton::clicked,this,&MainWindow::openAttributesPage);
    auto *liveAttr=button(tr("当前文件属性 · 索引与工作树"));liveAttr->setObjectName("liveAttributesButton");side->addWidget(liveAttr);connect(liveAttr,&QPushButton::clicked,this,[this]{queryLiveAttributes();});
    auto *abortReview=button(tr("变基中止风险与回读 · 真实只读"));abortReview->setObjectName("rebaseAbortButton");abortReview->setEnabled(false);side->addWidget(abortReview);connect(abortReview,&QPushButton::clicked,this,&MainWindow::queryRebaseAbort);
    auto *completion=button(tr("变基完成核对 · 真实回执"));completion->setObjectName("rebaseCompletionButton");completion->setEnabled(false);side->addWidget(completion);connect(completion,&QPushButton::clicked,this,&MainWindow::queryRebaseCompletion);
    recoveryLive_=button(tr("未完成变基 · 现场核对"));recoveryLive_->setObjectName("recoveryLiveButton");side->addWidget(recoveryLive_);connect(recoveryLive_,&QPushButton::clicked,this,&MainWindow::queryRecoveryLive);
    recoveryLab_=button(tr("变基恢复 · 私有练习"));recoveryLab_->setObjectName("recoveryLabButton");side->addWidget(recoveryLab_);connect(recoveryLab_,&QPushButton::clicked,this,[this]{queryRecoveryLab();});
    ordinaryFile_=button(tr("普通文件操作 · 只读预检"));ordinaryFile_->setObjectName("ordinaryFileButton");side->addWidget(ordinaryFile_);connect(ordinaryFile_,&QPushButton::clicked,this,[this]{queryOrdinaryFileKeys();});
    ordinaryStash_=button(tr("普通贮藏 · 选择与预检"));ordinaryStash_->setObjectName("ordinaryStashButton");side->addWidget(ordinaryStash_);connect(ordinaryStash_,&QPushButton::clicked,this,&MainWindow::queryOrdinaryStashChoices);
    archWorkbenchNav_=button(tr("GNU Arch · 依赖预检"));archWorkbenchNav_->setObjectName("archWorkbenchNav");side->addWidget(archWorkbenchNav_);connect(archWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openArchWorkbench);
    migrationBridge_=button(tr("迁移桥接预检"));migrationBridge_->setObjectName("migrationBridgeButton");side->addWidget(migrationBridge_);connect(migrationBridge_,&QPushButton::clicked,this,&MainWindow::prepareMigrationBridge);
    migrationQuilt_=button(tr("Quilt 补丁队列预检"));migrationQuilt_->setObjectName("migrationQuiltButton");side->addWidget(migrationQuilt_);connect(migrationQuilt_,&QPushButton::clicked,this,&MainWindow::prepareMigrationQuilt);
    cvsExportNav_=button(tr("CVS 导出预检"));cvsExportNav_->setObjectName("cvsExportWorkbenchNav");side->addWidget(cvsExportNav_);connect(cvsExportNav_,&QPushButton::clicked,this,&MainWindow::openCvsExportWorkbench);
    migrationCvs_=button(tr("CVS 导出目标复核"));migrationCvs_->setObjectName("migrationCvsButton");side->addWidget(migrationCvs_);connect(migrationCvs_,&QPushButton::clicked,this,&MainWindow::prepareMigrationCvs);
    gitkWorkbenchNav_=button(tr("外部历史浏览器工作台"));gitkWorkbenchNav_->setObjectName("gitkWorkbenchNav");side->addWidget(gitkWorkbenchNav_);connect(gitkWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openGitkWorkbench);
    migrationTool_=button(tr("外部工具与兼容诊断"));migrationTool_->setObjectName("migrationToolButton");side->addWidget(migrationTool_);connect(migrationTool_,&QPushButton::clicked,this,&MainWindow::queryMigrationTool);
    migrationWeb_=button(tr("本地网页预览预检"));migrationWeb_->setObjectName("migrationWebButton");side->addWidget(migrationWeb_);connect(migrationWeb_,&QPushButton::clicked,this,&MainWindow::prepareMigrationWeb);
    rewriteWorkbenchNav_=button(tr("旧版历史改写"));rewriteWorkbenchNav_->setObjectName("rewriteWorkbenchNav");side->addWidget(rewriteWorkbenchNav_);connect(rewriteWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openRewriteWorkbench);
    localPreviewNav_=button(tr("本地网页预览"));localPreviewNav_->setObjectName("localPreviewNav");side->addWidget(localPreviewNav_);connect(localPreviewNav_,&QPushButton::clicked,this,&MainWindow::openLocalPreviewWorkbench);
    cvsWorkbenchNav_=button(tr("CVS 兼容服务 · 本地诊断"));cvsWorkbenchNav_->setObjectName("cvsWorkbenchNav");side->addWidget(cvsWorkbenchNav_);connect(cvsWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openCvsWorkbench);
    webWorkbenchNav_=button(tr("仓库网页视图"));webWorkbenchNav_->setObjectName("webWorkbenchNav");side->addWidget(webWorkbenchNav_);connect(webWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openWebWorkbench);
    auto *storageHeading=label(tr("存储与传输"),"section");side->addWidget(storageHeading);
    storagePackPageNav_=button(tr("对象包 / 索引工作台"));storagePackPageNav_->setObjectName("storagePackPageNav");side->addWidget(storagePackPageNav_);connect(storagePackPageNav_,&QPushButton::clicked,this,&MainWindow::openStoragePackPage);
    storagePack_=button(tr("创建对象包（本地）"));storagePack_->setObjectName("storagePackButton");side->addWidget(storagePack_);connect(storagePack_,&QPushButton::clicked,this,&MainWindow::prepareStoragePack);
    storageIndex_=button(tr("创建包索引（本地）"));storageIndex_->setObjectName("storageIndexButton");side->addWidget(storageIndex_);connect(storageIndex_,&QPushButton::clicked,this,[this]{prepareStorageInput(false);});
    storageUnpack_=button(tr("解包对象（仅预检）"));storageUnpack_->setObjectName("storageUnpackButton");side->addWidget(storageUnpack_);connect(storageUnpack_,&QPushButton::clicked,this,[this]{prepareStorageInput(true);});
    storageStream_=button(tr("导出历史流（本地）"));storageStream_->setObjectName("storageStreamButton");side->addWidget(storageStream_);connect(storageStream_,&QPushButton::clicked,this,&MainWindow::prepareStorageStream);
    storageStreamImport_=button(tr("导入历史流（仅预检）"));storageStreamImport_->setObjectName("storageStreamImportButton");side->addWidget(storageStreamImport_);connect(storageStreamImport_,&QPushButton::clicked,this,&MainWindow::prepareStorageStreamImport);
    liveIgnoreWorkbenchNav_=button(tr("忽略规则 · 当前路径"));liveIgnoreWorkbenchNav_->setObjectName("liveIgnoreWorkbenchNav");side->addWidget(liveIgnoreWorkbenchNav_);connect(liveIgnoreWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openLiveIgnoreWorkbench);
    tagManagementNav_=button(tr("标签管理 · 所选标签"));tagManagementNav_->setObjectName("tagManagementWorkbenchNav");side->addWidget(tagManagementNav_);connect(tagManagementNav_,&QPushButton::clicked,this,&MainWindow::openTagManagementWorkbench);
    lfsPointerNav_=button(tr("大文件 · 所选对象"));lfsPointerNav_->setObjectName("lfsPointerWorkbenchNav");side->addWidget(lfsPointerNav_);connect(lfsPointerNav_,&QPushButton::clicked,this,&MainWindow::openLfsPointerWorkbench);
    missingObjectsNav_=button(tr("缺失对象 · 本地扫描"));missingObjectsNav_->setObjectName("missingObjectsWorkbenchNav");side->addWidget(missingObjectsNav_);connect(missingObjectsNav_,&QPushButton::clicked,this,&MainWindow::openMissingObjectsWorkbench);
    streamTargetNav_=button(tr("历史流 · 所选目标预检"));streamTargetNav_->setObjectName("streamTargetWorkbenchNav");side->addWidget(streamTargetNav_);connect(streamTargetNav_,&QPushButton::clicked,this,&MainWindow::openStreamTargetWorkbench);
    storageStatic_=button(tr("静态服务元数据（模拟）"));storageStatic_->setObjectName("storageStaticButton");side->addWidget(storageStatic_);
    connect(storageStatic_,&QPushButton::clicked,this,[this]{if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        gitdock::v1::Request q;q.mutable_storage_static_info()->set_tree_id(repo_.tree_id());queue({Kind::StorageStaticInfo,std::move(q)});});
    fetchDiagnosticNav_=button(tr("接收 / 服务端记录"));fetchDiagnosticNav_->setObjectName("fetchDiagnosticPageNav");side->addWidget(fetchDiagnosticNav_);connect(fetchDiagnosticNav_,&QPushButton::clicked,this,&MainWindow::openFetchDiagnosticPage);
    pushDiagnosticNav_=button(tr("推送诊断 · 既有本地任务"));pushDiagnosticNav_->setObjectName("pushDiagnosticPageNav");side->addWidget(pushDiagnosticNav_);
    connect(pushDiagnosticNav_,&QPushButton::clicked,this,&MainWindow::openPushDiagnosticPage);
    authDiagnosticNav_=button(tr("HTTP / 受限登录诊断"));authDiagnosticNav_->setObjectName("authDiagnosticPageNav");side->addWidget(authDiagnosticNav_);connect(authDiagnosticNav_,&QPushButton::clicked,this,&MainWindow::openAuthDiagnosticPage);
    daemonWorkbenchNav_=button(tr("Git 服务状态工作台"));daemonWorkbenchNav_->setObjectName("daemonWorkbenchNav");side->addWidget(daemonWorkbenchNav_);connect(daemonWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openDaemonWorkbench);
    storageCapability_=button(tr("传输组件兼容诊断"));storageCapability_->setObjectName("storageCapabilityButton");side->addWidget(storageCapability_);connect(storageCapability_,&QPushButton::clicked,this,&MainWindow::queryStorageCapability);
    auto *maintenanceHeading=label(tr("维护与诊断"),"section");side->addWidget(maintenanceHeading);
    maintenanceTask_=button(tr("仓库维护（副本模拟）"));maintenanceTask_->setObjectName("maintenanceTaskButton");side->addWidget(maintenanceTask_);
    connect(maintenanceTask_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();bool ok=false;
        const QStringList names={tr("提交图更新（独立副本模拟）"),tr("现有多包索引校验")};
        const auto selected=QInputDialog::getItem(this,tr("选择维护模拟任务"),tr("仅独立副本模拟或只读校验；不运行源维护或注册计划。"),names,0,false,&ok);
        if(ok&&hasRepo_&&!active_&&repo_.tree_id()==tree)queryMaintenanceTask(selected==names[0]?gitdock::v1::MAINTENANCE_TASK_KIND_GRAPH_SIMULATION:gitdock::v1::MAINTENANCE_TASK_KIND_MIDX_VERIFY);
    });
    privacyWorkbench_.nav=button(tr("统计诊断包 / 隐私预览"));privacyWorkbench_.nav->setObjectName("privacyWorkbenchNav");side->addWidget(privacyWorkbench_.nav);connect(privacyWorkbench_.nav,&QPushButton::clicked,this,[this]{openReportWorkbench(privacyWorkbench_);});
    maintenanceDiagnostic_=button(tr("导出统计诊断包"));maintenanceDiagnostic_->setObjectName("maintenanceDiagnosticButton");side->addWidget(maintenanceDiagnostic_);
    connect(maintenanceDiagnostic_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        gitdock::v1::Request q;q.mutable_maintenance_diagnostic_archive()->set_tree_id(repo_.tree_id());queue({Kind::MaintenanceDiagnosticArchive,std::move(q)});
    });
    maintenanceIssue_=button(tr("生成本地问题草稿"));maintenanceIssue_->setObjectName("maintenanceIssueButton");side->addWidget(maintenanceIssue_);
    connect(maintenanceIssue_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        gitdock::v1::Request q;q.mutable_maintenance_issue_draft()->set_tree_id(repo_.tree_id());queue({Kind::MaintenanceIssueDraft,std::move(q)});
    });
    maintenanceExpiry_=button(tr("不可达对象预演"));maintenanceExpiry_->setObjectName("maintenanceExpiryButton");side->addWidget(maintenanceExpiry_);
    connect(maintenanceExpiry_,&QPushButton::clicked,this,[this]{if(hasRepo_&&!active_)queryMaintenanceExpiry(14);});
    maintenanceGc_=button(tr("仓库回收预检（只读）"));maintenanceGc_->setObjectName("maintenanceGcButton");side->addWidget(maintenanceGc_);
    connect(maintenanceGc_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        gitdock::v1::Request q;q.mutable_maintenance_gc_plan()->set_tree_id(repo_.tree_id());queue({Kind::MaintenanceGcPlan,std::move(q)});
    });
    maintenanceRedundant_=button(tr("冗余包组件诊断"));maintenanceRedundant_->setObjectName("maintenanceRedundantButton");side->addWidget(maintenanceRedundant_);
    connect(maintenanceRedundant_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        gitdock::v1::Request q;q.mutable_maintenance_redundant()->set_tree_id(repo_.tree_id());queue({Kind::MaintenanceRedundant,std::move(q)});
    });
    maintenanceIntegrity_=button(tr("仓库完整性（只读）"));maintenanceIntegrity_->setObjectName("maintenanceIntegrityButton");side->addWidget(maintenanceIntegrity_);
    connect(maintenanceIntegrity_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        gitdock::v1::Request q;auto *v=q.mutable_maintenance_integrity();v->set_tree_id(repo_.tree_id());v->set_reachability(true);queue({Kind::MaintenanceIntegrity,std::move(q)});
    });
    integrityWorkbenchNav_=button(tr("仓库完整性工作台"));integrityWorkbenchNav_->setObjectName("integrityWorkbenchNav");side->addWidget(integrityWorkbenchNav_);
    connect(integrityWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openIntegrityWorkbench);
    spaceWorkbench_.nav=button(tr("对象空间统计工作台"));spaceWorkbench_.nav->setObjectName("spaceWorkbenchNav");side->addWidget(spaceWorkbench_.nav);connect(spaceWorkbench_.nav,&QPushButton::clicked,this,[this]{openReportWorkbench(spaceWorkbench_);});
    maintenanceSpace_=button(tr("维护诊断 · 对象空间 / 校验包"));maintenanceSpace_->setObjectName("maintenanceSpaceButton");side->addWidget(maintenanceSpace_);
    connect(maintenanceSpace_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        gitdock::v1::Request r;r.mutable_maintenance_space()->set_tree_id(repo_.tree_id());queue({Kind::MaintenanceSpace,std::move(r)});
    });
    maintenanceWorkbenchNav_=button(tr("包校验 / 静态元数据"));maintenanceWorkbenchNav_->setObjectName("maintenanceWorkbenchNav");side->addWidget(maintenanceWorkbenchNav_);
    connect(maintenanceWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openMaintenanceWorkbench);
    packIndexNav_=button(tr("读取包索引"));packIndexNav_->setObjectName("packIndexWorkbenchNav");side->addWidget(packIndexNav_);connect(packIndexNav_,&QPushButton::clicked,this,&MainWindow::openPackIndexWorkbench);
    localConfig_=button(tr("仓库配置与身份（只读）"));side->addWidget(localConfig_);
    connect(localConfig_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        gitdock::v1::Request r;r.mutable_local_config()->set_tree_id(repo_.tree_id());queue({Kind::LocalConfig,std::move(r)});
    });
    aliasConfig_=button(tr("本地别名元数据（脱敏）"));side->addWidget(aliasConfig_);
    connect(aliasConfig_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        gitdock::v1::Request r;r.mutable_alias_config()->set_tree_id(repo_.tree_id());queue({Kind::AliasConfig,std::move(r)});
    });
    remoteConfig_=button(tr("本地远端配置（脱敏）"));side->addWidget(remoteConfig_);
    connect(remoteConfig_,&QPushButton::clicked,this,&MainWindow::requestRemoteConfiguration);
    historyNav_ = button(tr("◷  提交历史"));historyNav_->setObjectName("historyNav");side->addWidget(historyNav_);
    connect(recentNav,&QPushButton::clicked,this,[this]{ leavePreview();pages_->setCurrentWidget(recentPage_); });
    connect(historyNav_,&QPushButton::clicked,this,[this]{ leavePreview();if(hasRepo_){setCommitFilesFocus(false);pages_->setCurrentWidget(historyPage_);} });
    contributorWorkbenchNav_=button(tr("贡献者统计"));contributorWorkbenchNav_->setObjectName("contributorWorkbenchNav");side->addWidget(contributorWorkbenchNav_);connect(contributorWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openContributorWorkbench);
    versionWorkbenchNav_=button(tr("版本描述"));versionWorkbenchNav_->setObjectName("versionWorkbenchNav");side->addWidget(versionWorkbenchNav_);connect(versionWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openVersionWorkbench);
    historyComparisonNav_=button(tr("分支 / 补丁对照"));historyComparisonNav_->setObjectName("historyComparisonPageNav");side->addWidget(historyComparisonNav_);connect(historyComparisonNav_,&QPushButton::clicked,this,&MainWindow::openHistoryComparisonPage);
    lineAttributionNav_=button(tr("逐行追溯 / 行注释"));lineAttributionNav_->setObjectName("lineAttributionPageNav");side->addWidget(lineAttributionNav_);connect(lineAttributionNav_,&QPushButton::clicked,this,&MainWindow::openLineAttributionPage);
    workspaceNav_=button(tr("▤  工作区"));workspaceNav_->setObjectName("workspaceNav");side->addWidget(workspaceNav_);
    auto *objectHeading=label(tr("对象、索引与引用"),"section");side->addWidget(objectHeading);
    liveRefsPageNav_=button(tr("远程引用 · 受控读取"));liveRefsPageNav_->setObjectName("liveRefsPageNav");side->addWidget(liveRefsPageNav_);connect(liveRefsPageNav_,&QPushButton::clicked,this,&MainWindow::openLiveRefsPage);
    pullReviewPageNav_=button(tr("拉取整合 · 本地复核"));pullReviewPageNav_->setObjectName("pullReviewPageNav");side->addWidget(pullReviewPageNav_);connect(pullReviewPageNav_,&QPushButton::clicked,this,&MainWindow::openPullReviewPage);
    fetchReviewPageNav_=button(tr("抓取更新 · 本地复核"));fetchReviewPageNav_->setObjectName("fetchReviewPageNav");side->addWidget(fetchReviewPageNav_);connect(fetchReviewPageNav_,&QPushButton::clicked,this,&MainWindow::openFetchReviewPage);
    remoteConfigPageNav_=button(tr("远程仓库 · 配置复核"));remoteConfigPageNav_->setObjectName("remoteConfigPageNav");side->addWidget(remoteConfigPageNav_);connect(remoteConfigPageNav_,&QPushButton::clicked,this,&MainWindow::openRemoteConfigPage);
    replacementPageNav_=button(tr("对象替换 · 私有复核"));replacementPageNav_->setObjectName("replacementPageNav");side->addWidget(replacementPageNav_);connect(replacementPageNav_,&QPushButton::clicked,this,&MainWindow::openReplacementPage);
    objectQueryNav_=button(tr("对象检查器"));objectQueryNav_->setObjectName("objectQueryPageNav");side->addWidget(objectQueryNav_);connect(objectQueryNav_,&QPushButton::clicked,this,&MainWindow::openObjectQueryPage);
    connect(workspaceNav_,&QPushButton::clicked,this,[this]{
        if(hasRepo_ && !repo_.bare()) {leavePreview();pages_->setCurrentWidget(workspacePage_);loadStaged();}
    });
    for(const QString mode:{QStringLiteral("chmod"),QStringLiteral("read_tree"),QStringLiteral("write_tree")}){
        auto *action=button(mode=="chmod"?tr("更新索引（私有模拟）"):mode=="read_tree"?tr("将树读入临时索引"):tr("保存索引树（私有模拟）"));
        action->setObjectName(mode=="chmod"?"indexChmodButton":mode=="read_tree"?"indexReadTreeButton":"indexWriteTreeButton");side->addWidget(action);
        connect(action,&QPushButton::clicked,this,[this,mode]{
            if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
            const auto tree=repo_.tree_id();QDialog dlg(this);dlg.setWindowTitle(mode=="chmod"?tr("更新索引"):mode=="read_tree"?tr("将树读入索引"):tr("保存索引树"));auto *l=column(&dlg);
            auto *input=new QLineEdit;input->setObjectName("indexObjectInput");input->setPlaceholderText(mode=="chmod"?tr("已暂存普通文件路径"):tr("完整树对象标识"));input->setVisible(mode!="write_tree");l->addWidget(input);
            auto *executable=new QCheckBox(tr("添加可执行位"));executable->setChecked(true);executable->setVisible(mode=="chmod");executable->setObjectName("indexObjectExecutable");l->addWidget(executable);
            if(mode=="read_tree"){
                auto *target=label(tr("目标：本次由应用分配的独立临时索引（不能输入路径）。"),"info");target->setObjectName("privateReadTreeTarget");l->addWidget(target);
                auto *sync=new QCheckBox(tr("同步实际工作树（禁止）"));sync->setObjectName("privateReadTreeSyncBlocked");sync->setChecked(false);sync->setEnabled(false);l->addWidget(sync);
            }
            l->addWidget(label(tr("实际只操作应用分配的私有索引和对象库。禁止同步工作树、写真实索引或发布对象。")));
            auto *run=button(tr("执行私有模拟"));l->addWidget(run);connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
            auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&dlg,&QDialog::reject);
            if(dlg.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
            gitdock::v1::Request r;auto *q=r.mutable_index_object();q->set_tree_id(tree);q->set_mode(utf8(mode));if(mode=="chmod"){q->set_path_key(utf8(input->text()));q->set_executable(executable->isChecked());}else if(mode=="read_tree")q->set_tree_oid(utf8(input->text()));queue({Kind::IndexObject,std::move(r)});
        });
    }
    for(bool index:{true,false}){
        auto *action=button(index?tr("导出索引文件（临时副本）"):tr("提取临时文件"));action->setObjectName(index?"indexExportButton":"blobExtractButton");side->addWidget(action);
        connect(action,&QPushButton::clicked,this,[this,index]{
            if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
            const auto tree=repo_.tree_id();QDialog dlg(this);dlg.setWindowTitle(index?tr("导出索引文件"):tr("提取临时文件"));auto *l=column(&dlg);
            auto *input=new QTextEdit;input->setObjectName("privateExportInput");input->setPlaceholderText(index?tr("每行一个确切暂存路径"):tr("完整 blob 对象标识"));l->addWidget(input);
            auto *all=new QCheckBox(tr("全部普通索引文件"));all->setObjectName("privateExportAll");all->setVisible(index);l->addWidget(all);
            auto *confirm=new QCheckBox(tr("确认创建私有临时副本，不覆盖任何已有文件或自动打开"));confirm->setObjectName("privateExportConfirm");l->addWidget(confirm);
            l->addWidget(label(tr("临时副本保留至关闭仓库。实际工作区与已有用户目录不会写入。")));
            auto *run=button(index?tr("导出暂存快照"):tr("提取临时文件"));run->setEnabled(false);l->addWidget(run);
            connect(confirm,&QCheckBox::toggled,run,&QPushButton::setEnabled);connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
            if(dlg.exec()!=QDialog::Accepted||!confirm->isChecked()||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
            gitdock::v1::Request r;auto *q=r.mutable_private_export();q->set_tree_id(tree);q->set_mode(index?"index":"blob");q->set_confirm_private(true);
            if(index){q->set_all(all->isChecked());if(!all->isChecked())for(const auto &row:input->toPlainText().split('\n',Qt::SkipEmptyParts))q->add_paths(utf8(row));}else q->set_blob_oid(utf8(input->toPlainText().trimmed()));
            queue({Kind::PrivateExport,std::move(r)});
        });
    }
    auto *treeBuild=button(tr("构建目录树（私有模拟）"));treeBuild->setObjectName("treeConstructButton");side->addWidget(treeBuild);
    connect(treeBuild,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        const auto tree=repo_.tree_id();const auto gen=generation_;QDialog dlg(this);dlg.setWindowTitle(tr("构建目录树"));auto *l=column(&dlg);
        auto *input=new QTextEdit;input->setObjectName("treeConstructInput");input->setPlaceholderText(tr("每个非空清单行：八进制模式 完整OID<TAB>单级名称"));l->addWidget(input);
        l->addWidget(label(tr("校验对象存在与实际类型；只在私有对象库生成树，不创建提交或更新引用。")));auto *run=button(tr("构建私有树"));l->addWidget(run);connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
        if(dlg.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_tree_construct();q->set_tree_id(tree);
        for(const auto &line:input->toPlainText().split('\n',Qt::SkipEmptyParts)){
            const auto tab=line.indexOf('\t');const auto fields=line.left(tab).split(' ',Qt::SkipEmptyParts);if(tab<0||fields.size()!=2){setStatus(tr("清单行格式错误"));return;}
            bool ok=false;const auto mode=fields[0].toUInt(&ok,8);if(!ok){setStatus(tr("模式格式错误"));return;}auto *row=q->add_members();row->set_mode(mode);row->set_oid(utf8(fields[1]));row->set_name(utf8(line.mid(tab+1)));
        }queue({Kind::TreeConstruct,std::move(r)});
    });
    for(bool tag:{false,true}){
        auto *action=button(tag?tr("创建标签对象（私有模拟）"):tr("创建提交对象（私有模拟）"));action->setObjectName(tag?"tagConstructButton":"commitConstructButton");side->addWidget(action);
        connect(action,&QPushButton::clicked,this,[this,tag]{
            if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
            const auto tree=repo_.tree_id();const auto gen=generation_;QDialog dlg(this);dlg.setWindowTitle(tag?tr("创建标签对象"):tr("创建提交对象"));auto *l=column(&dlg);
            auto *object=new QLineEdit;object->setObjectName("constructObject");object->setPlaceholderText(tag?tr("目标完整对象标识"):tr("完整树对象标识"));l->addWidget(object);
            auto *targetType=new QComboBox;targetType->setObjectName("constructTargetType");targetType->addItem(tr("核对实际目标类型"),QString());for(const auto *type:{"commit","tree","blob","tag"})targetType->addItem(QString::fromLatin1(type),QString::fromLatin1(type));targetType->setVisible(tag);l->addWidget(targetType);
            auto *extra=new QLineEdit;extra->setObjectName("constructExtra");extra->setPlaceholderText(tag?tr("标签名称"):tr("父提交完整标识，以空格分隔"));l->addWidget(extra);
            auto *root=new QCheckBox(tr("明确生成根提交"));root->setObjectName("constructRoot");root->setVisible(!tag);l->addWidget(root);
            auto *message=new QTextEdit;message->setObjectName("constructMessage");message->setPlaceholderText(tr("对象说明"));l->addWidget(message);
            l->addWidget(label(tr("固定合成预览身份、不签名。生成的对象仅在本次私有模拟存在，未写实际对象库或引用。")));
            auto *run=button(tr("生成私有对象"));l->addWidget(run);connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
            if(dlg.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
            gitdock::v1::Request r;auto *q=r.mutable_commit_construct();q->set_tree_id(tree);q->set_mode(tag?"tag":"commit");q->set_message(utf8(message->toPlainText()));
            if(tag){q->set_target_oid(utf8(object->text()));q->set_tag_name(utf8(extra->text()));q->set_expected_target_type(utf8(targetType->currentData().toString()));}else{q->set_tree_oid(utf8(object->text()));q->set_allow_root(root->isChecked());for(const auto &p:extra->text().split(' ',Qt::SkipEmptyParts))q->add_parents(utf8(p));}
            queue({Kind::CommitConstruct,std::move(r)});
        });
    }
    auto *workspaceIndex=button(tr("工作区与索引（现有受限流程）"));workspaceIndex->setObjectName("worktreeIndexButton");side->addWidget(workspaceIndex);
    connect(workspaceIndex,&QPushButton::clicked,this,[this]{if(hasRepo_&&!active_)workspaceNav_->click();});
    treeCompareWorkbenchNav_=button(tr("树对象比较工作台"));treeCompareWorkbenchNav_->setObjectName("treeCompareWorkbenchNav");side->addWidget(treeCompareWorkbenchNav_);connect(treeCompareWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openTreeCompareWorkbench);
    for(bool index:{true,false}){
        auto *action=button(index?tr("树与索引比较"):tr("树对象比较"));action->setObjectName(index?"treeIndexCompareButton":"treeCompareButton");side->addWidget(action);
        connect(action,&QPushButton::clicked,this,[this,index]{
            if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
            const auto tree=repo_.tree_id();QDialog dlg(this);dlg.setWindowTitle(index?tr("树与索引比较"):tr("树对象比较"));auto *l=column(&dlg);
            auto *left=new QLineEdit(index?QStringLiteral("HEAD"):QString());left->setObjectName("treeDiffLeft");left->setPlaceholderText(tr("原始完整树对象标识"));l->addWidget(left);
            auto *right=new QLineEdit;right->setObjectName("treeDiffRight");right->setPlaceholderText(tr("目标完整树对象标识"));right->setVisible(!index);l->addWidget(right);
            auto *ignore=new QCheckBox(tr("忽略空白"));ignore->setObjectName("treeDiffIgnore");l->addWidget(ignore);
            l->addWidget(label(tr("固定树对象与私有索引快照，无实时工作树读取；可查看选定差异块。")));
            auto *run=button(tr("比较"));l->addWidget(run);connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
            if(dlg.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
            gitdock::v1::Request r;auto *q=r.mutable_tree_index_diff();q->set_tree_id(tree);q->set_mode(index?"index":"tree");q->set_left_tree(utf8(left->text()));if(!index)q->set_right_tree(utf8(right->text()));q->set_ignore_space(ignore->isChecked());queue({Kind::TreeIndexDiff,std::move(r)});
        });
    }
    auto *pairs=button(tr("对象对比较"));pairs->setObjectName("objectPairDiffButton");side->addWidget(pairs);
    connect(pairs,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        const auto tree=repo_.tree_id();QDialog dlg(this);dlg.setWindowTitle(tr("对象对比较"));auto *l=column(&dlg);
        auto *input=new QTextEdit;input->setObjectName("objectPairInput");input->setPlaceholderText(tr("每行：旧 blob OID 新 blob OID<TAB>路径"));l->addWidget(input);
        auto *blob=new QLineEdit;blob->setObjectName("objectPairBlob");blob->setPlaceholderText(tr("可选：已存储 NUL 原始差异记录 blob 完整标识"));l->addWidget(blob);
        auto *patch=new QCheckBox(tr("显示差异块"));patch->setChecked(true);l->addWidget(patch);auto *run=button(tr("比较对象对"));l->addWidget(run);connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
        if(dlg.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_object_pair_diff();q->set_tree_id(tree);q->set_include_patch(patch->isChecked());
        if(!blob->text().isEmpty())q->set_input_blob_oid(utf8(blob->text()));else for(const auto &line:input->toPlainText().split('\n',Qt::SkipEmptyParts)){
            const auto tab=line.indexOf('\t');const auto fields=line.left(tab).split(' ',Qt::SkipEmptyParts);if(tab<0||fields.size()!=2){setStatus(tr("对象对记录格式错误"));return;}
            auto *row=q->add_pairs();row->set_old_oid(utf8(fields[0]));row->set_new_oid(utf8(fields[1]));row->set_path_key(utf8(line.mid(tab+1)));
        }queue({Kind::ObjectPairDiff,std::move(r)});
    });
    revisionFormatWorkbenchNav_=button(tr("格式化修订工作台"));revisionFormatWorkbenchNav_->setObjectName("revisionFormatWorkbenchNav");side->addWidget(revisionFormatWorkbenchNav_);connect(revisionFormatWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openRevisionFormatWorkbench);
    auto *formatRevision=button(tr("格式化修订"));formatRevision->setObjectName("revisionFormatButton");side->addWidget(formatRevision);
    connect(formatRevision,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        const auto tree=repo_.tree_id();QDialog dlg(this);dlg.setWindowTitle(tr("格式化修订"));auto *l=column(&dlg);
        auto *input=new QTextEdit;input->setObjectName("revisionFormatInput");input->setPlainText("HEAD");l->addWidget(input);
        auto *blob=new QLineEdit;blob->setObjectName("revisionFormatBlob");blob->setPlaceholderText(tr("可选：已存储修订列表 blob 完整标识（代替粘贴内容）"));l->addWidget(blob);
        auto *nul=new QCheckBox(tr("blob 记录使用 NUL 分隔"));nul->setEnabled(false);l->addWidget(nul);connect(blob,&QLineEdit::textChanged,nul,[nul](const QString &v){nul->setEnabled(!v.isEmpty());});
        auto *full=new QCheckBox(tr("完整对象标识 + 标题（否则缩写 + 标题）"));full->setObjectName("revisionFormatFull");l->addWidget(full);
        l->addWidget(label(tr("每行一条修订；固定格式，不读取实时文件或执行自定义命令。")));
        auto *run=button(tr("生成预览"));l->addWidget(run);connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
        if(dlg.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_revision_format();q->set_tree_id(tree);q->set_full_oid(full->isChecked());
        if(!blob->text().isEmpty()){q->set_input_blob_oid(utf8(blob->text()));q->set_nul_input(nul->isChecked());}
        else{auto rows=input->toPlainText().split('\n');if(rows.size()>1&&rows.last().isEmpty())rows.removeLast();for(const auto &row:rows)q->add_revisions(utf8(row));}
        queue({Kind::RevisionFormat,std::move(r)});
    });
    identityPageNav_=button(tr("Git 逻辑变量工作台"));identityPageNav_->setObjectName("identityPageNav");side->addWidget(identityPageNav_);connect(identityPageNav_,&QPushButton::clicked,this,&MainWindow::openIdentityVariablePage);
    auto *identityVariable=button(tr("Git 逻辑变量"));identityVariable->setObjectName("identityVariableButton");side->addWidget(identityVariable);
    connect(identityVariable,&QPushButton::clicked,this,&MainWindow::openIdentityVariableReview);
    urlWorkbenchNav_=button(tr("远程地址解析工作台"));urlWorkbenchNav_->setObjectName("urlWorkbenchNav");side->addWidget(urlWorkbenchNav_);connect(urlWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openUrlWorkbench);
    auto *urlInspect=button(tr("解析远程地址"));urlInspect->setObjectName("urlParseButton");side->addWidget(urlInspect);
    connect(urlInspect,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        const auto tree=repo_.tree_id();QDialog dlg(this);dlg.setWindowTitle(tr("解析远程地址"));auto *l=column(&dlg);
        auto *url=new QLineEdit;url->setObjectName("urlParseInput");url->setPlaceholderText("https://git.example.com/team/repo.git");url->setEchoMode(QLineEdit::PasswordEchoOnEdit);l->addWidget(url);
        l->addWidget(label(tr("只解析地址，不联网。隐藏认证、查询参数和敏感路径；仅复制主机名。")));
        auto *run=button(tr("解析地址"));l->addWidget(run);connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
        if(dlg.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_text_presentation();q->set_tree_id(tree);q->set_mode("url");q->set_text(utf8(url->text()));queue({Kind::TextPresentation,std::move(r)});
    });
    auto *columns=button(tr("多列文本排版"));columns->setObjectName("textColumnButton");side->addWidget(columns);
    connect(columns,&QPushButton::clicked,this,&MainWindow::openColumnReview);
    auto *archive=button(tr("归档来源查询"));archive->setObjectName("archiveOriginButton");side->addWidget(archive);
    connect(archive,&QPushButton::clicked,this,&MainWindow::openArchiveOriginReview);
    auto *updateRef=button(tr("更新指定引用（复核草稿）"));updateRef->setObjectName("refUpdateReviewButton");side->addWidget(updateRef);
    connect(updateRef,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        const auto tree=repo_.tree_id();QDialog dlg(this);dlg.setWindowTitle(tr("更新指定引用（只读复核）"));auto *l=column(&dlg);
        auto *name=new QLineEdit("refs/heads/review");name->setObjectName("refUpdateName");l->addWidget(name);
        auto *old=new QLineEdit;old->setPlaceholderText(tr("预期旧值：完整对象标识"));old->setObjectName("refUpdateOld");l->addWidget(old);
        auto *target=new QLineEdit(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_);target->setObjectName("refUpdateTarget");l->addWidget(target);
        l->addWidget(label(tr("必须核对完整旧值和新提交，禁止解引用或绕过已检出分支保护。此版本只生成复核草稿，不执行写入。")));
        auto *run=button(tr("核对更新条件"));l->addWidget(run);connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
        auto *cancel=button(tr("取消"));l->addWidget(cancel);cancel->setDefault(true);connect(cancel,&QPushButton::clicked,&dlg,&QDialog::reject);
        if(dlg.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_ref_update_review();q->set_tree_id(tree);q->set_name(utf8(name->text()));q->set_expected_old(utf8(old->text()));q->set_target_oid(utf8(target->text()));queue({Kind::RefUpdateReview,std::move(r)});
    });
    refUpdateWorkbenchNav_=button(tr("引用更新复核工作台"));refUpdateWorkbenchNav_->setObjectName("refUpdateWorkbenchNav");side->addWidget(refUpdateWorkbenchNav_);connect(refUpdateWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openRefUpdateWorkbench);
    symbolicWorkbenchNav_=button(tr("符号引用工作台"));symbolicWorkbenchNav_->setObjectName("symbolicWorkbenchNav");side->addWidget(symbolicWorkbenchNav_);connect(symbolicWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openSymbolicWorkbench);
    auto *symbolic=button(tr("符号引用"));symbolic->setObjectName("symbolicQueryButton");side->addWidget(symbolic);
    connect(symbolic,&QPushButton::clicked,this,[this]{openRevisionQueryInput(Kind::SymbolicQuery);});
    revisionRangeWorkbenchNav_=button(tr("提交遍历工作台"));revisionRangeWorkbenchNav_->setObjectName("revisionRangeWorkbenchNav");side->addWidget(revisionRangeWorkbenchNav_);connect(revisionRangeWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openRevisionRangeWorkbench);
    auto *range=button(tr("提交遍历"));range->setObjectName("revisionRangeButton");side->addWidget(range);
    connect(range,&QPushButton::clicked,this,[this]{openRevisionQueryInput(Kind::RevisionRange);});
    revisionResolveWorkbenchNav_=button(tr("修订解析工作台"));revisionResolveWorkbenchNav_->setObjectName("revisionResolveWorkbenchNav");side->addWidget(revisionResolveWorkbenchNav_);connect(revisionResolveWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openRevisionResolveWorkbench);
    auto *resolve=button(tr("解析修订表达式"));resolve->setObjectName("revisionResolveButton");side->addWidget(resolve);
    connect(resolve,&QPushButton::clicked,this,[this]{openRevisionQueryInput(Kind::RevisionResolve);});
    auto *storageCheck=button(tr("引用存储检查"));storageCheck->setObjectName("refStorageButton");side->addWidget(storageCheck);
    connect(storageCheck,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
        const auto tree=repo_.tree_id();QDialog dlg(this);dlg.setWindowTitle(tr("引用存储检查"));auto *l=column(&dlg);
        l->addWidget(label(tr("校验范围：全部本地引用；直接观察实际存储格式，不迁移引用。")));
        auto *strict=new QCheckBox(tr("严格检查"));strict->setChecked(true);strict->setObjectName("refStorageStrict");l->addWidget(strict);
        auto *run=button(tr("验证引用"));l->addWidget(run);connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
        if(dlg.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_ref_storage();q->set_tree_id(tree);q->set_strict(strict->isChecked());queue({Kind::RefStorage,std::move(r)});
    });
    referenceWorkbenchNav_=button(tr("引用查询工作台"));referenceWorkbenchNav_->setObjectName("referenceWorkbenchNav");side->addWidget(referenceWorkbenchNav_);connect(referenceWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openReferenceWorkbench);
    for(bool enumerate:{true,false}){
        auto *refLookup=button(enumerate?tr("遍历引用"):tr("查找本地引用"));refLookup->setObjectName(enumerate?"refEnumerateButton":"refLookupButton");side->addWidget(refLookup);
        connect(refLookup,&QPushButton::clicked,this,[this,enumerate]{
            if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
            const auto tree=repo_.tree_id();const auto gen=generation_;QDialog dlg(this);dlg.setWindowTitle(enumerate?tr("遍历引用"):tr("查找本地引用"));auto *l=column(&dlg);
            auto *name=new QLineEdit(enumerate?QStringLiteral("refs/heads/"):QStringLiteral("refs/heads/main"));name->setObjectName("refLookupName");l->addWidget(name);
            auto *exact=new QCheckBox(tr("精确核对完整分支或标签路径"));exact->setChecked(true);exact->setObjectName("refLookupExact");exact->setVisible(!enumerate);l->addWidget(exact);
            auto *peeled=new QCheckBox(tr("包含已解析标签"));peeled->setObjectName("refLookupPeeled");peeled->setVisible(!enumerate);l->addWidget(peeled);
            auto *newest=new QCheckBox(tr("按提交时间倒序（否则按名称）"));newest->setChecked(true);newest->setObjectName("refLookupNewest");newest->setVisible(enumerate);l->addWidget(newest);
            auto *merged=new QCheckBox(tr("仅显示已合并到打开时 HEAD 的引用"));merged->setObjectName("refLookupMerged");merged->setVisible(enumerate);l->addWidget(merged);
            l->addWidget(label(enumerate?tr("输入完整引用前缀，空匹配不会扩大查询。"):tr("仅本地分支和标签；精确模式必须使用完整路径，后缀模式区分名称。")));
            auto *run=button(enumerate?tr("刷新列表"):tr("验证引用"));l->addWidget(run);connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
            if(dlg.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
            gitdock::v1::Request r;auto *q=r.mutable_ref_lookup();q->set_tree_id(tree);q->set_name(utf8(name->text()));q->set_enumerate(enumerate);
            q->set_exact(!enumerate&&exact->isChecked());q->set_include_peeled(!enumerate&&peeled->isChecked());q->set_newest_first(enumerate&&newest->isChecked());q->set_merged_only(enumerate&&merged->isChecked());queue({Kind::RefLookup,std::move(r)});
        });
    }
    reflog_=button(tr("引用日志（HEAD）"));side->addWidget(reflog_);
    connect(reflog_,&QPushButton::clicked,this,[this]{browseRefs(gitdock::v1::REF_LIST_HEAD_REFLOG);});side->addWidget(line());
    auto *branchHeading=label(tr("本地分支"),"section");side->addWidget(branchHeading);
    branchManagementNav_=button(tr("本地分支管理"));branchManagementNav_->setObjectName("branchManagementNav");side->addWidget(branchManagementNav_);connect(branchManagementNav_,&QPushButton::clicked,this,&MainWindow::openBranchManagementPage);
    branches_ = new QListWidget; branches_->setSelectionMode(QAbstractItemView::SingleSelection);
    branches_->setAccessibleName(tr("本地分支"));branches_->setMinimumHeight(100);side->addWidget(branches_,1);
    branchSelectionStatus_=label(tr("选择分支以查看本地详情；选择不会切换分支。"),"info");branchSelectionStatus_->setObjectName("branchSelectionStatus");branchSelectionStatus_->setTextFormat(Qt::PlainText);branchSelectionStatus_->setWordWrap(true);side->addWidget(branchSelectionStatus_);
    auto *reload=button(tr("复核所选分支详情"));reload->setObjectName("branchSelectionRefresh");side->addWidget(reload);connect(reload,&QPushButton::clicked,this,&MainWindow::queryBranchSelection);
    branchSelectionOpen_=button(tr("打开占用此分支的工作树"));branchSelectionOpen_->setObjectName("branchSelectionOpenWorktree");branchSelectionOpen_->setEnabled(false);side->addWidget(branchSelectionOpen_);connect(branchSelectionOpen_,&QPushButton::clicked,this,&MainWindow::openSelectedBranchWorktree);
    branchSelectionCompare_=button(tr("与当前分支比较"));branchSelectionCompare_->setObjectName("branchSelectionCompare");branchSelectionCompare_->setEnabled(false);side->addWidget(branchSelectionCompare_);
    connect(branchSelectionCompare_,&QPushButton::clicked,this,[this]{if(!branchSelectionCompare_->isEnabled()||!branchSelection_.has_selection()||active_)return;const auto &s=branchSelection_.selection();gitdock::v1::Request r;auto *q=r.mutable_branch_comparison();q->set_tree_id(s.tree_id());q->set_left_oid(s.expected_head_oid());q->set_right_oid(s.expected_tip_oid());leavePreview();pages_->setCurrentWidget(historyPage_);queue({Kind::BranchComparison,std::move(r)});});
    connect(branches_,&QListWidget::itemSelectionChanged,this,&MainWindow::queryBranchSelection);
    connect(branches_,&QListWidget::itemClicked,this,[this](QListWidgetItem *){if(!branchSelection_.has_selection()&&!active_)queryBranchSelection();});
#ifdef Q_OS_LINUX
    auto *ordinaryRename=button(tr("重命名所选本地分支 · 仅引用"));ordinaryRename->setObjectName("ordinaryRenameSelected");ordinaryRename->setEnabled(false);side->addWidget(ordinaryRename);connect(ordinaryRename,&QPushButton::clicked,this,&MainWindow::openOrdinaryRenameSelected);
    auto *ordinaryDelete=button(tr("删除已合并所选本地分支"));ordinaryDelete->setObjectName("ordinaryDeleteSelected");ordinaryDelete->setEnabled(false);side->addWidget(ordinaryDelete);connect(ordinaryDelete,&QPushButton::clicked,this,&MainWindow::openOrdinaryDeleteSelected);
    auto *ordinarySwitch=button(tr("切换所选同尖端分支"));ordinarySwitch->setObjectName("ordinarySameTipSwitchSelected");ordinarySwitch->setEnabled(false);side->addWidget(ordinarySwitch);connect(ordinarySwitch,&QPushButton::clicked,this,&MainWindow::openOrdinarySameTipSwitch);
    auto *ordinaryDetached=button(tr("保留分离提交 · 创建并附接"));ordinaryDetached->setObjectName("ordinaryDetachedPreserve");ordinaryDetached->setVisible(false);side->addWidget(ordinaryDetached);connect(ordinaryDetached,&QPushButton::clicked,this,&MainWindow::openOrdinaryDetachedPreserve);
#endif
    bisectWorkbenchNav_=button(tr("二分定位判定草稿"));bisectWorkbenchNav_->setObjectName("bisectWorkbenchNav");side->addWidget(bisectWorkbenchNav_);connect(bisectWorkbenchNav_,&QPushButton::clicked,this,&MainWindow::openBisectWorkbench);
    bisectDraft_=button(tr("二分定位（只读）"));side->addWidget(bisectDraft_);
    connect(bisectDraft_,&QPushButton::clicked,this,&MainWindow::startBisectDraft);
    auto *strategy=button(tr("合并策略预演（只读）"));strategy->setObjectName("mergeStrategyButton");side->addWidget(strategy);connect(strategy,&QPushButton::clicked,this,[this]{openMergeStrategy();});
    auto *protection=button(tr("分支保护预演"));protection->setObjectName("branchProtectionButton");side->addWidget(protection);connect(protection,&QPushButton::clicked,this,&MainWindow::openBranchProtection);
    branchCompare_=button(tr("比较本地分支"));side->addWidget(branchCompare_);
    connect(branchCompare_,&QPushButton::clicked,this,&MainWindow::compareBranches);
    replayPlan_=button(tr("重放提交计划（只读）"));replayPlan_->setObjectName("replayPlanButton");side->addWidget(replayPlan_);connect(replayPlan_,&QPushButton::clicked,this,&MainWindow::startReplayPreview);
    remoteRefs_=button(tr("远程跟踪引用（本地）"));side->addWidget(remoteRefs_);
    tagList_=button(tr("标签"));side->addWidget(tagList_);
    connect(remoteRefs_,&QPushButton::clicked,this,[this]{browseRefs(gitdock::v1::REF_LIST_REMOTE_TRACKING);});
    connect(tagList_,&QPushButton::clicked,this,[this]{browseRefs(gitdock::v1::REF_LIST_TAGS);});
    stashList_=button(tr("贮藏（只读）"));side->addWidget(stashList_);
    connect(stashList_,&QPushButton::clicked,this,[this]{browseRefs(gitdock::v1::REF_LIST_STASH);});
    worktreeList_=button(tr("工作树（只读）"));side->addWidget(worktreeList_);
    connect(worktreeList_,&QPushButton::clicked,this,&MainWindow::browseWorktrees);
    submoduleList_=button(tr("子模块（提交记录）"));side->addWidget(submoduleList_);
    connect(submoduleList_,&QPushButton::clicked,this,&MainWindow::browseSubmodules);
    side->addWidget(line()); gitVersion_ = label(tr("Git 尚未检测")); side->addWidget(gitVersion_);
    auto *navScroll=new QScrollArea;navScroll->setObjectName("sidebarScroll");navScroll->setWidget(nav);navScroll->setWidgetResizable(true);
    navScroll->setFrameShape(QFrame::NoFrame);// CJK-capable fallback has wider actual glyphs than the previous missing-glyph run.
    // Common navigation and local branch selection should not be buried
    // below diagnostics. Move the original connected widgets, not copies or
    // substitutes. All other existing actions remain in the same live sidebar.
    int commonPosition=2;
    for(auto *b:{workspaceNav_,historyNav_,reflog_,repoOverview_,worktreeList_}){
        side->removeWidget(b);side->insertWidget(commonPosition++,b);
    }
    side->removeWidget(branchHeading);side->insertWidget(commonPosition++,branchHeading);
    side->removeWidget(branchManagementNav_);side->insertWidget(commonPosition++,branchManagementNav_);
    side->removeWidget(branches_);side->insertWidget(commonPosition++,branches_);
#ifdef Q_OS_LINUX
    for(auto *b:{ordinaryRename,ordinaryDelete,ordinarySwitch,ordinaryDetached}){
        side->removeWidget(b);side->insertWidget(commonPosition++,b);
    }
#endif
    // Keep display and keyboard order in agreement; do not alter any
    // enable/visibility gate (including the detached-only action).
    for(auto *b:nav->findChildren<QPushButton*>(QString(),Qt::FindDirectChildrenOnly)){
        if(b->toolTip().isEmpty())b->setToolTip(b->text());
        else if(!b->toolTip().contains(b->text()))b->setToolTip(b->text()+QStringLiteral("\n")+b->toolTip());
        if(b->accessibleName().isEmpty())b->setAccessibleName(b->text());
        b->setProperty("shellSidebarAction",true);b->updateGeometry();
    }
    const QList<QLabel*> headings{primaryHeading,branchHeading,repositoryHeading,migrationHeading,storageHeading,maintenanceHeading,objectHeading};
    for(int i=0;i<headings.size();++i){headings[i]->setObjectName(QStringLiteral("sidebarCategoryHeading%1").arg(i));headings[i]->setProperty("sidebarHeading",true);}
    const QStringList headingNames{tr("常用导航"),tr("本地分支"),tr("仓库与安全"),tr("文件、恢复与迁移"),tr("存储与传输"),tr("维护与诊断"),tr("对象、索引与引用")};
    auto *navPane=new QWidget;navPane->setObjectName("sidebarNavigation");auto *navLayout=column(navPane,0);navLayout->setSpacing(0);
    auto *jump=new QComboBox; jump->setObjectName("sidebarCategoryJump");jump->setAccessibleName(tr("定位侧栏分类"));jump->setToolTip(tr("跳到侧栏分类；所有工具始终保留"));
    jump->addItems(headingNames);jump->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);jump->setMinimumContentsLength(10);
    navLayout->addWidget(jump);navLayout->addWidget(navScroll,1);
    auto scrollToCategory=[navScroll,headings](int i){if(i>=0&&i<headings.size()&&headings[i])navScroll->ensureWidgetVisible(headings[i],0,4);};
    connect(jump,qOverload<int>(&QComboBox::activated),this,scrollToCategory);
    connect(jump,qOverload<int>(&QComboBox::currentIndexChanged),this,scrollToCategory);
    QWidget *previous=jump;
    for(int i=0;i<side->count();++i){auto *widget=side->itemAt(i)->widget();if(widget&&(widget->focusPolicy()&Qt::TabFocus)){QWidget::setTabOrder(previous,widget);previous=widget;}}
    // Preserve the real horizontal scrollbar fallback for genuinely wide
    // labels rather than truncating text or forcing a particular font.
    sizeToolScroll(navScroll,176,300);navScroll->setMaximumWidth(300);navPane->setMaximumWidth(300);
    split->setObjectName("mainWorkspaceSplit");split->setChildrenCollapsible(false);
    split->addWidget(navPane);
    pages_ = new QStackedWidget;
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{++binaryStageExportNavigation_;++legacyLineDiagnosticEpoch_;++maintenancePruneNavigation_;});
    // A leave-and-return is still a new view; old read-only log results
    // remain in their original session rather than stealing this view.
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{++advancedLogPresentationEpoch_;});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{++migrationCvsImportPresentationEpoch_;});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{++browserDiagnosticNavigation_;});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{++sparseIndexPresentationEpoch_;});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{++firstCommitRemoteNavigation_;});
    split->addWidget(pages_);split->setStretchFactor(0,0);split->setStretchFactor(1,1);split->setSizes({220,1380});
    outer->addWidget(split,1);

    // GD-010: recent repositories, identity/path separate from visible names.
    recentPage_ = new QWidget;recentPage_->setObjectName("recentRepositoryPage");auto *recentOuter = column(recentPage_, 16);recentOuter->setSpacing(8);
    recentOuter->addWidget(label(tr("最近仓库"),"title"));
    recentOuter->addWidget(line());
    auto *recentSplit = new QSplitter(Qt::Horizontal);recentSplit->setObjectName("recentRepositorySplit");recentSplit->setChildrenCollapsible(false);
    auto *left = new QWidget; auto *ll = column(left,10);ll->setSpacing(6);
    auto *recentHeading=new QHBoxLayout;recentHeading->addWidget(label(tr("最近打开"),"section"));
    recentCount_=label("0","info");recentHeading->addWidget(recentCount_);recentHeading->addStretch();ll->addLayout(recentHeading);
    recents_=new QTableWidget(0,3);recents_->setObjectName("recentRepositoryRows");recents_->setAccessibleName(tr("最近打开的仓库"));
    recents_->setHorizontalHeaderLabels({tr("仓库名称"),tr("上次分支"),tr("状态（待复核）")});
    recents_->setSelectionBehavior(QAbstractItemView::SelectRows);recents_->setSelectionMode(QAbstractItemView::SingleSelection);
    recents_->setEditTriggers(QAbstractItemView::NoEditTriggers);recents_->verticalHeader()->hide();
    recents_->verticalHeader()->setDefaultSectionSize(std::max(42,recents_->fontMetrics().height()+16));recents_->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);recents_->setShowGrid(false);
    ll->addWidget(recents_,1);
    auto *right = new QWidget;right->setObjectName("recentDetailsPane");auto *rl = column(right,10);rl->setSpacing(5);
    rl->addWidget(label(tr("仓库详情"),"section"));
    auto *recentIdentity=new QGridLayout;recentIdentity->setContentsMargins(0,0,0,0);recentIdentity->setHorizontalSpacing(6);recentIdentity->setVerticalSpacing(4);recentIdentity->setColumnStretch(1,1);
    recentIdentity->addWidget(label(tr("仓库路径")),0,0);
    recentPath_=new HeaderIdentityLabel(tr("仓库路径"),120);recentPath_->setObjectName("recentRepositoryExactPath");recentPath_->setProperty("shellCompactInfo",true);
    setHeaderIdentity(recentPath_,tr("请选择本地目录。"));recentIdentity->addWidget(recentPath_,0,1);
    auto *lastBranchTitle=label(tr("上次工作树"));lastBranchTitle->setToolTip(tr("工作树（上次验证）"));recentIdentity->addWidget(lastBranchTitle,1,0);recentWorktree_=new HeaderIdentityLabel(tr("工作树（上次验证）"),110);recentWorktree_->setObjectName("recentRepositoryLastBranch");recentWorktree_->setProperty("shellCompactInfo",true);
    setHeaderIdentity(recentWorktree_,tr("尚未选择"));recentIdentity->addWidget(recentWorktree_,1,1);rl->addLayout(recentIdentity);
    // Long historical metadata gets its own reachable viewport. The actual
    // selected path, favorite, relocation and removal actions remain outside
    // that scroll area so they cannot be clipped by it.
    auto *detailBody=new QWidget;auto *detailLayout=column(detailBody,0);detailLayout->setSpacing(4);
    recentObserved_=label(tr("尚无经过验证的记录。"),"info");recentObserved_->setObjectName("recentRepositoryObservedDetails");detailLayout->addWidget(recentObserved_);
    detailLayout->addWidget(label(tr("打开前确认 Git 与仓库来源；仅只读查询。")));detailLayout->addStretch();
    auto *recentScroll=new QScrollArea;recentScroll->setObjectName("recentDetailScroll");recentScroll->setAccessibleName(tr("上次验证详情"));
    recentScroll->setWidget(detailBody);recentScroll->setWidgetResizable(true);recentScroll->setFrameShape(QFrame::NoFrame);recentScroll->setMinimumHeight(64);
    recentScroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAsNeeded);rl->addWidget(recentScroll,1);
    recentFavorite_=new QCheckBox(tr("固定在收藏栏"));recentFavorite_->setObjectName("recentFavorite");rl->addWidget(recentFavorite_);
    auto *newWindow=new QCheckBox(tr("在新窗口中打开"));newWindow->setEnabled(false);newWindow->setToolTip(tr("独立会话尚未验证，不开放。"));rl->addWidget(newWindow);
    auto *recentSources=new QHBoxLayout;rl->addLayout(recentSources);
    auto *choose = button(tr("选择目录…"));choose->setObjectName("recentChooseDirectory");recentSources->addWidget(choose);
    connect(choose,&QPushButton::clicked,this,&MainWindow::chooseDirectory);
    auto *init=button(tr("初始化预检"));init->setObjectName("initRepository");recentSources->addWidget(init);
    connect(init,&QPushButton::clicked,this,&MainWindow::showInitForm);
    openRecent_ = button(tr("打开仓库"),true);openRecent_->setObjectName("recentOpen");
    auto *recentRecordActions=new QHBoxLayout;rl->addLayout(recentRecordActions);
    recentRelocate_=button(tr("重新定位…"));recentRelocate_->setObjectName("recentRelocate");recentRecordActions->addWidget(recentRelocate_);
    recentRemove_ = button(tr("移除记录"));recentRemove_->setObjectName("recentRemove");recentRecordActions->addWidget(recentRemove_);
    connect(recents_,&QTableWidget::currentItemChanged,this,[this](QTableWidgetItem *item) {
        const auto path=item?item->data(Qt::UserRole).toString():QString();
        QSettings st;const auto meta=st.value("recentObserved").toMap().value(path).toMap();
        setHeaderIdentity(recentPath_,path.isEmpty()?tr("请选择本地目录。"):visiblePath(path),path);
        const auto lastBranch=meta.isEmpty()?QString():meta.value("branch").toString();setHeaderIdentity(recentWorktree_,lastBranch.isEmpty()?tr("未知 / 打开后验证"):lastBranch,lastBranch);
        if(recentOperation_){recentOperation_->setText(path.isEmpty()?tr("尚未选择"):visiblePath(path));recentOperation_->setToolTip(visiblePath(path));}
        if(path.isEmpty())recentObserved_->setText(tr("尚无经过验证的记录。"));
        else if(!QFileInfo(path).isDir())recentObserved_->setText(tr("目录已失效或不可访问；可重新定位或移除记录，不删除磁盘文件。"));
        else recentObserved_->setText(meta.isEmpty()?tr("目录可访问；打开时重新验证仓库。"):
            tr("上次观察：%1 · %2 · %3。当前目录需重新验证。\n验证打开时间：%4\n上次公共仓库：%5").arg(meta.value("branch").toString(),meta.value("type").toString(),meta.value("sequence").toString(),
                meta.contains("openedAt")?QDateTime::fromString(meta.value("openedAt").toString(),Qt::ISODateWithMs).toLocalTime().toString(Qt::ISODate):tr("未知"),meta.contains("repoId")?visiblePath(meta.value("repoId").toString()):tr("未知")));
        {QSignalBlocker block(recentFavorite_);recentFavorite_->setChecked(st.value("recentFavorites").toStringList().contains(path));}
        updateControls();
    });
    connect(recents_,&QTableWidget::itemDoubleClicked,this,[this](QTableWidgetItem *item){ const auto path=item->data(Qt::UserRole).toString();if(QFileInfo(path).isDir())authorizeOpen(path);else setStatus(tr("目录不可访问，请重新定位或移除记录。")); });
    connect(openRecent_,&QPushButton::clicked,this,[this]{ if (auto *i=recents_->currentItem()) authorizeOpen(i->data(Qt::UserRole).toString()); });
    connect(recentFavorite_,&QCheckBox::toggled,this,[this](bool checked){
        if(auto *i=recents_->currentItem()){
            const auto path=i->data(Qt::UserRole).toString();QSettings st;auto favorites=st.value("recentFavorites").toStringList();
            favorites.removeAll(path);
            if(checked&&favorites.size()>=20){QSignalBlocker block(recentFavorite_);recentFavorite_->setChecked(false);setStatus(tr("收藏最多 20 个工作树。"));return;}
            if(checked)favorites.prepend(path);st.setValue("recentFavorites",favorites);loadRecents();
        }
    });
    connect(recentRelocate_,&QPushButton::clicked,this,[this]{
        auto *i=recents_->currentItem();if(!i)return;const auto old=i->data(Qt::UserRole).toString();
        const auto path=QFileDialog::getExistingDirectory(this,tr("重新定位仓库"),QFileInfo(old).absolutePath());
        if(!path.isEmpty()&&path!=old)authorizeOpen(path,old);
    });
    connect(recentRemove_,&QPushButton::clicked,this,[this] {
        if (auto *i=recents_->currentItem()) {
            const auto path=i->data(Qt::UserRole).toString();QSettings st;auto list=st.value("recents").toStringList();
            auto favorites=st.value("recentFavorites").toStringList();auto metadata=st.value("recentObserved").toMap();
            list.removeAll(path);favorites.removeAll(path);metadata.remove(path);
            st.setValue("recents",list);st.setValue("recentFavorites",favorites);st.setValue("recentObserved",metadata);loadRecents();
        }
    });
    // Keep all recent actions reachable at the existing 1100×650 regression
    // size; new metadata and explicit relocation must not enlarge the window.
    right->setMinimumWidth(248);
    recentSplit->addWidget(left);recentSplit->addWidget(right);
    recentSplit->setSizes({670,380}); recentSplit->setStretchFactor(0,3); recentSplit->setStretchFactor(1,2);
    recentOuter->addWidget(recentSplit,1);
    recentOuter->addWidget(label(tr("操作对象")));auto *recentActions=new QHBoxLayout;
    recentOperation_=label(tr("尚未选择"));recentOperation_->setObjectName("recentOperation");
    recentOperation_->setStyleSheet("background:#142139;color:white;padding:10px;border-radius:6px;");
    recentOperation_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Preferred);recentOperation_->setMinimumWidth(120);recentOperation_->setWordWrap(false);
    recentActions->addWidget(recentOperation_,1);
    auto *copyRecent=button(tr("复制路径"));recentActions->addWidget(copyRecent);
    connect(copyRecent,&QPushButton::clicked,this,[this]{if(auto *item=recents_->currentItem())QApplication::clipboard()->setText(item->data(Qt::UserRole).toString());});
    auto *cancelRecent=button(tr("取消"));recentActions->addWidget(cancelRecent);
    connect(cancelRecent,&QPushButton::clicked,this,[this]{if(active_)return;if(hasRepo_)pages_->setCurrentWidget(repo_.sequence().empty()?historyPage_:recoveryPage_);else{recents_->clearSelection();recents_->setCurrentCell(-1,-1);}});
    recentActions->addWidget(openRecent_);recentOuter->addLayout(recentActions);
    pages_->addWidget(recentPage_);
    recoveryPage_=new QWidget;auto *recovery=column(recoveryPage_,24);
    recovery->addWidget(label(tr("重新打开仓库 · GD-202"),"title"));
    recoveryObserved_=label({}, "info");recovery->addWidget(recoveryObserved_);
    recovery->addWidget(label(tr("仅显示当前工作树实际探测的未完成操作。继续、跳过或中止尚未通过生产写入验收，不会自动执行。")));
    auto *recheck=button(tr("重新检查现场"));recovery->addWidget(recheck);
    connect(recheck,&QPushButton::clicked,this,[this]{if(hasRepo_&&!active_)openTrusted(authorizedPath_);});
    auto *abortLanding=button(tr("中止风险与外部结果核对（只读）"));abortLanding->setObjectName("rebaseAbortRecoveryEntry");recovery->addWidget(abortLanding);connect(abortLanding,&QPushButton::clicked,this,&MainWindow::queryRebaseAbort);
    auto *returnHistory=button(tr("查看提交历史（只读）"));returnHistory->setObjectName("recoveryReadOnlyHistory");recovery->addWidget(returnHistory);
    connect(returnHistory,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    recovery->addStretch();pages_->addWidget(recoveryPage_);
    // GD-013 is a real main-stack page so the toolbar/sidebar stay visible.
    structurePage_=new QWidget;structurePage_->setObjectName("repositoryStructurePage");auto *structureOuter=column(structurePage_,16);structureOuter->setSpacing(7);
    auto *structureHeader=new QHBoxLayout;
    auto *structureTitle=label(tr("仓库结构"),"title");
    auto *structureCapability=label("git repo","repositoryStructureCapability");structureCapability->setProperty("queryCapability",true);
    auto *structureSafe=label(tr("只读预览"),"repositoryStructureReadOnly");structureSafe->setProperty("queryReadOnly",true);
    for(auto *part:{structureTitle,structureCapability,structureSafe}){
        part->setWordWrap(false);part->setSizePolicy(QSizePolicy::Minimum,QSizePolicy::Fixed);structureHeader->addWidget(part);
    }structureHeader->addStretch();
    structureRetry_=button(tr("刷新当前仓库结构"));structureRetry_->setObjectName("repositoryStructureRetry");structureHeader->addWidget(structureRetry_);
    connect(structureRetry_,&QPushButton::clicked,this,&MainWindow::showRepositoryOverview);structureOuter->addLayout(structureHeader);
    structureStatus_=label(tr("请选择可信仓库并刷新结构。"),"info");structureStatus_->setObjectName("repositoryStructureStatus");structureOuter->addWidget(structureStatus_);
    structureHost_=new QWidget;auto *hostLayout=new QVBoxLayout(structureHost_);hostLayout->setContentsMargins(0,0,0,0);
    structureOuter->addWidget(structureHost_,1);pages_->addWidget(structurePage_);
    for(auto *part:{structureTitle,structureCapability,structureSafe}){
        part->ensurePolished();const auto metrics=part->fontMetrics();const auto ink=metrics.boundingRect(part->text());
        const auto insets=part->size()-part->contentsRect().size();const int margin=2*part->margin();
        const QSize measured(std::max(metrics.horizontalAdvance(part->text()),ink.width())+std::max(0,insets.width())+margin+4,
                             std::max(metrics.height(),ink.height())+std::max(0,insets.height())+margin+2);
        part->setMinimumSize(part->sizeHint().expandedTo(measured));
    }
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{
        if(pages_->currentWidget()!=structurePage_&&(structurePanel_||structurePending_))retireRepositoryStructure(true);
    });

    // GD-001 / GD-060: virtual model + incremental topology, bounded detail.
    historyPage_ = new QWidget; auto *histOuter = new QVBoxLayout(historyPage_);
    histOuter->setContentsMargins(0,0,0,0); histOuter->setSpacing(0);
    auto *histSplit = new QSplitter(Qt::Horizontal);
    auto *histCenter = new QWidget;historyGraphCenter_=histCenter;histCenter->setObjectName("historyGraphCenter");
    // Real graph rows are the main content even when a native toolbar
    // requires two rows. Keep graph-only margins and inter-row spacing
    // compact; other document panels retain their existing layout.
    auto *hc = column(histCenter,12);hc->setSpacing(7);
    auto *header = new QHBoxLayout;
    header->addWidget(label(tr("提交历史"),"title"));
    scope_=new QComboBox; scope_->setAccessibleName(tr("分支范围")); header->addWidget(scope_);
    header->addStretch();
    search_=new QLineEdit; search_->setPlaceholderText(tr("定位已加载的提交、作者或哈希"));
    search_->setAccessibleName(tr("定位已加载的历史")); header->addWidget(search_,1);
    auto *find=button(tr("查找")); header->addWidget(find);
    detailFilesFocus_=button(tr("打开提交详情"));detailFilesFocus_->setObjectName("commitFilesFocus");
    connect(detailFilesFocus_,&QPushButton::clicked,this,[this]{setCommitFilesFocus(true);});
    messageSearch_=button(tr("搜索提交说明")); header->addWidget(messageSearch_);
    messageSearch_->setToolTip(tr("在打开时的当前分支范围内按字面匹配完整提交说明，不限已加载记录；最多显示 100 条。"));
    connect(messageSearch_,&QPushButton::clicked,this,&MainWindow::searchMessages);
    indexButton_=button(tr("加速历史（预览）"));header->addWidget(indexButton_);hc->addLayout(header);
    connect(indexButton_,&QPushButton::clicked,this,&MainWindow::prepareIndex);
    connect(scope_,qOverload<int>(&QComboBox::currentIndexChanged),this,[this](int){if(hasRepo_) resetHistory();});
    connect(find,&QPushButton::clicked,this,&MainWindow::search);
    connect(search_,&QLineEdit::returnPressed,this,&MainWindow::search);
    historyBanner_=label({}, "info");historyBanner_->setObjectName("historyGraphBanner");
    historyBanner_->setTextFormat(Qt::PlainText);historyBanner_->setWordWrap(true);
    historyBanner_->setTextInteractionFlags(Qt::TextSelectableByMouse|Qt::TextSelectableByKeyboard);
    historyBanner_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Minimum);
    // A separate full-height detail-action row was taking space from the
    // graph at 1100x650. Put the *actual* action beside the complete status,
    // and bound only the status viewport (long messages remain scrollable).
    auto *historyBannerScroll=new QScrollArea;historyBannerScroll->setObjectName("historyGraphBannerScroll");
    historyBannerScroll->setAccessibleName(tr("完整历史查询状态"));historyBannerScroll->setFrameShape(QFrame::NoFrame);
    historyBannerScroll->setWidgetResizable(true);historyBannerScroll->setWidget(historyBanner_);
    historyBannerScroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAsNeeded);historyBannerScroll->setVerticalScrollBarPolicy(Qt::ScrollBarAsNeeded);
    historyBannerScroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);
    historyBannerScroll->setFixedHeight(std::max(48,historyBanner_->fontMetrics().lineSpacing()*2+24));
    auto *detailActions=new QHBoxLayout;detailActions->setSpacing(7);detailActions->addWidget(historyBannerScroll,1);detailActions->addWidget(detailFilesFocus_);hc->addLayout(detailActions);
    historyUnbornGuide_=button(tr("打开空仓库起步引导"),true);historyUnbornGuide_->setObjectName("historyUnbornGuide");historyUnbornGuide_->hide();hc->addWidget(historyUnbornGuide_);connect(historyUnbornGuide_,&QPushButton::clicked,this,&MainWindow::showUnbornGuide);
    history_=new QTableView; history_->setModel(&model_); configureTable(history_);
    history_->setAccessibleName(tr("提交历史与拓扑")); history_->setSelectionMode(QAbstractItemView::ExtendedSelection);
    history_->setItemDelegateForColumn(0,new GraphDelegate(history_));history_->setItemDelegateForColumn(1,new HistorySubjectDelegate(history_));
    history_->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);
    history_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);
    history_->setColumnWidth(0,100); history_->setColumnWidth(2,100); history_->setColumnWidth(3,100); history_->setColumnWidth(4,175);
    hc->addWidget(history_,1);
    moreButton_=button(tr("加载下一批"),true); hc->addWidget(moreButton_);
    auto *objectInspect=button(tr("对象检查器（快捷查询）"));objectInspect->setObjectName("objectInspectButton");hc->addWidget(objectInspect);
    connect(objectInspect,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||pages_->currentWidget()!=historyPage_)return;
        const auto tree=repo_.tree_id();QDialog dlg(this);dlg.setWindowTitle(tr("对象检查器"));auto *l=column(&dlg);
        auto *oid=new QLineEdit(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_);oid->setObjectName("objectInspectOid");l->addWidget(oid);
        auto *size=new QCheckBox(tr("仅显示大小"));size->setObjectName("objectInspectSize");l->addWidget(size);
        l->addWidget(label(tr("按实际对象类型查看。请输入完整对象标识，缩写与表达式须先消歧。")));
        auto *run=button(tr("查看对象"));l->addWidget(run);connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
        if(dlg.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_object_inspect();q->set_tree_id(tree);q->set_oid(utf8(oid->text()));q->set_size_only(size->isChecked());queue({Kind::ObjectInspect,std::move(r)});
    });
    auto *indexInspect=button(tr("索引文件"));indexInspect->setObjectName("indexInspectButton");hc->addWidget(indexInspect);
    connect(indexInspect,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||repo_.bare()||pages_->currentWidget()!=historyPage_)return;
        const auto tree=repo_.tree_id();QDialog dlg(this);dlg.setWindowTitle(tr("索引文件"));auto *l=column(&dlg);
        l->addWidget(label(tr("数据来源：本地索引快照（只读）；不读取工作树。")));
        auto *scope=new QLineEdit;scope->setObjectName("indexInspectScope");scope->setPlaceholderText(tr("目录或文件；空值表示全部"));l->addWidget(scope);
        auto *conflicts=new QCheckBox(tr("仅显示冲突条目"));conflicts->setObjectName("indexInspectConflicts");l->addWidget(conflicts);
        auto *run=button(tr("展开索引项"));run->setObjectName("indexInspectRun");l->addWidget(run);connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
        if(dlg.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_index_inspect();q->set_tree_id(tree);q->set_path_prefix(utf8(scope->text()));q->set_conflicts_only(conflicts->isChecked());queue({Kind::IndexInspect,std::move(r)});
    });
    auto *fileHash=button(tr("文件对象标识"));fileHash->setObjectName("fileHashButton");hc->addWidget(fileHash);
    connect(fileHash,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||repo_.bare()||pages_->currentWidget()!=historyPage_)return;
        const auto tree=repo_.tree_id();const auto root=qs(repo_.root());
        QDialog dlg(this);dlg.setWindowTitle(tr("文件对象标识"));auto *l=column(&dlg);
        auto *file=new QLineEdit;file->setObjectName("fileHashPath");l->addWidget(file);
        auto *choose=button(tr("选择已提交普通文件"));l->addWidget(choose);
        connect(choose,&QPushButton::clicked,&dlg,[file,root,&dlg]{
            const QString path=QFileDialog::getOpenFileName(&dlg,tr("选择文件"),root);
            if(!path.isEmpty())file->setText(QDir(root).relativeFilePath(path));
        });
        l->addWidget(label(tr("对象类型：blob；默认源为已打开固定提交，不执行过滤器、不写对象库；4 MiB 上限。实时所选文件使用独立成员核验和二次授权。")));
        auto *consent=new QCheckBox(tr("确认计算已打开提交中的所选文件原始字节"));consent->setObjectName("fileHashConsent");l->addWidget(consent);
        auto *run=button(tr("计算已提交完整标识"));l->addWidget(run);run->setEnabled(false);
        auto *live=button(tr("实时已跟踪文件：预核验选择（尚不读字节）"));live->setObjectName("selectedLiveHashPrepare");live->setEnabled(false);l->addWidget(live);
        auto enable=[=]{run->setEnabled(consent->isChecked()&&!file->text().isEmpty());live->setEnabled(!file->text().isEmpty());};
        connect(consent,&QCheckBox::toggled,run,enable);connect(file,&QLineEdit::textChanged,run,enable);
        bool liveScope=false;connect(live,&QPushButton::clicked,&dlg,[&]{liveScope=true;dlg.accept();});
        connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
        if(dlg.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;
        if(liveScope){auto *q=r.mutable_selected_live_hash_prepare();q->set_tree_id(tree);q->set_path_key(utf8(file->text()));queue({Kind::SelectedLiveHashPrepare,std::move(r)});}
        else if(consent->isChecked()){auto *q=r.mutable_file_hash();q->set_tree_id(tree);q->set_path_key(utf8(file->text()));q->set_confirm_raw(true);q->set_committed_only(true);queue({Kind::FileHash,std::move(r)});}
    });
    auto *refCheck=button(tr("引用名称检查"));refCheck->setObjectName("refNameCheckButton");hc->addWidget(refCheck);
    connect(refCheck,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||pages_->currentWidget()!=historyPage_)return;
        const auto tree=repo_.tree_id();QDialog dlg(this);dlg.setWindowTitle(tr("引用名称检查"));
        auto *l=column(&dlg);auto *mode=new QComboBox;mode->setObjectName("refNameMode");mode->addItems({tr("本地分支"),tr("完整引用（分支或标签）")});l->addWidget(mode);
        auto *name=new QLineEdit;name->setObjectName("refNameCandidate");name->setPlaceholderText("feature/export-v2");l->addWidget(name);
        l->addWidget(label(tr("只读格式检查及本地重名检查，不创建引用。")));
        auto *run=button(tr("检查名称"));l->addWidget(run);run->setEnabled(false);
        connect(name,&QLineEdit::textChanged,run,[run](const QString &s){run->setEnabled(!s.isEmpty());});
        connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
        if(dlg.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_ref_name_check();q->set_tree_id(tree);q->set_name(utf8(name->text()));q->set_branch(mode->currentIndex()==0);queue({Kind::RefNameCheck,std::move(r)});
    });
    reachableRefs_=button(tr("引用可达名称"));hc->addWidget(reachableRefs_);
    connect(reachableRefs_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||pages_->currentWidget()!=historyPage_)return;
        const auto tree=repo_.tree_id();const auto gen=generation_;QStringList defaults;auto rows=history_->selectionModel()->selectedRows();
        std::sort(rows.begin(),rows.end(),[](const QModelIndex&a,const QModelIndex&b){return a.row()<b.row();});for(const auto &row:rows)if(auto rev=model_.revision(row.row()))defaults<<qs(rev->oid());
        QDialog d(this);d.setWindowTitle(tr("引用名称解析"));auto *l=column(&d);l->addWidget(label(tr("输入完整提交对象 ID，每行一项，按原顺序保留（最多10项）")));
        auto *input=new QTextEdit(&d);input->setPlainText(defaults.join('\n'));auto *tags=new QCheckBox(tr("仅使用标签"),&d);l->addWidget(input);l->addWidget(tags);auto *b=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel,&d);l->addWidget(b);connect(b,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
        if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_exact_refs();q->set_tree_id(tree);q->set_reachable(true);q->set_tags_only(tags->isChecked());for(const auto &v:input->toPlainText().split('\n',Qt::SkipEmptyParts))q->add_inputs(utf8(v.trimmed()));queue({Kind::ExactRefs,std::move(r)});
    });
    exactRefs_=button(tr("本地引用解析"));hc->addWidget(exactRefs_);
    connect(exactRefs_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;
        const auto tree=repo_.tree_id();QStringList defaults;
        auto rows=history_->selectionModel()->selectedRows();
        std::sort(rows.begin(),rows.end(),[](const QModelIndex &a,const QModelIndex &b){return a.row()<b.row();});
        for(const auto &row:rows)if(auto rev=model_.revision(row.row()))defaults.append(qs(rev->oid()));
        if(defaults.isEmpty()&&!detailOid_.isEmpty())defaults.append(detailOid_);
        bool ok=false;const auto input=QInputDialog::getMultiLineText(this,tr("本地引用解析"),tr("每行输入完整对象 ID 或本地分支/标签名称（最多十项）"),defaults.join('\n'),&ok);
        if(!ok||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        const auto lines=input.split('\n',Qt::SkipEmptyParts);
        if(lines.isEmpty()||lines.size()>10)return;
        gitdock::v1::Request r;auto *q=r.mutable_exact_refs();q->set_tree_id(tree);
        for(const auto &value:lines)q->add_inputs(utf8(value.trimmed()));
        queue({Kind::ExactRefs,std::move(r)});
    });
    rangeContributors_=button(tr("贡献者统计（指定范围）"));hc->addWidget(rangeContributors_);connect(rangeContributors_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||repo_.head_oid().empty())return;const auto tree=repo_.tree_id();const auto gen=generation_;
        QDialog d(this);d.setWindowTitle(tr("贡献者统计范围"));auto *l=column(&d);auto *base=new QLineEdit(&d);base->setObjectName("contributorRangeBase");auto *tip=new QLineEdit(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_,&d);tip->setObjectName("contributorRangeTip");auto *group=new QComboBox(&d);group->setObjectName("contributorRangeGrouping");group->addItems({tr("原始作者名"),tr("原始提交者名")});
        l->addWidget(label(tr("范围起点（完整提交 ID，排除该提交及其祖先）")));l->addWidget(base);l->addWidget(label(tr("终点（完整提交 ID）")));l->addWidget(tip);l->addWidget(group);auto *b=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel,&d);l->addWidget(b);connect(b,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
        if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_contributors();q->set_tree_id(tree);q->set_sample_limit(100);q->set_base_oid(utf8(base->text()));q->set_tip_oid(utf8(tip->text()));q->set_committer(group->currentIndex()==1);queue({Kind::Contributors,std::move(r)});
    });
    auto *mailmap=button(tr("作者身份映射（固定提交）"));mailmap->setObjectName("fixedMailmap");hc->addWidget(mailmap);connect(mailmap,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||detailOid_.isEmpty())return;
        const auto tree=repo_.tree_id();const auto gen=generation_;const auto oid=detailOid_;
        bool ok=false;const auto identity=QInputDialog::getText(this,tr("作者身份映射"),tr("仅检查固定提交中的 .mailmap；不会改写身份或历史。输入 姓名 <邮箱>"),QLineEdit::Normal,QString(),&ok);
        if(!ok||identity.isEmpty()||!hasRepo_||active_||tree!=repo_.tree_id()||gen!=generation_||oid!=detailOid_)return;
        gitdock::v1::Request r;auto *q=r.mutable_mailmap();q->set_tree_id(tree);q->set_oid(utf8(oid));q->set_identity(utf8(identity));queue({Kind::Mailmap,std::move(r)});
    });
    contributors_=button(tr("当前范围的贡献者统计")); hc->addWidget(contributors_);
    connect(contributors_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_)return;
        gitdock::v1::Request r;auto *q=r.mutable_contributors();q->set_tree_id(repo_.tree_id());
        q->set_scope(utf8(scope_->currentData().toString()));q->set_sample_limit(100);
        queue({Kind::Contributors,std::move(r)});
    });
    connect(moreButton_,&QPushButton::clicked,this,&MainWindow::loadPage);
    connect(history_->selectionModel(), &QItemSelectionModel::selectionChanged,this,[this]{selectionChanged();});

    // Keep the graph/table as the primary surface. Existing real analysis
    // buttons remain reachable in a horizontally scrollable single-row tray
    // instead of consuming the height of the history on every screen size.
    auto *historyTools=new QWidget;auto *toolRow=new QHBoxLayout(historyTools);toolRow->setContentsMargins(4,4,4,4);toolRow->setSpacing(8);
    QList<QPushButton*> analysisButtons;
    for(int i=0;i<hc->count();++i)if(auto *b=qobject_cast<QPushButton*>(hc->itemAt(i)->widget());b&&b!=historyUnbornGuide_)analysisButtons<<b;
    header->removeWidget(messageSearch_);header->removeWidget(indexButton_);
    for(auto *b:analysisButtons){hc->removeWidget(b);toolRow->addWidget(b);}
    toolRow->addWidget(messageSearch_);toolRow->addWidget(indexButton_);toolRow->addStretch();
    auto *historyToolScroll=new QScrollArea;historyToolScroll->setObjectName("historyAnalysisScroll");
    historyToolScroll->setAccessibleName(tr("更多历史只读查询"));historyToolScroll->setWidget(historyTools);historyToolScroll->setWidgetResizable(true);
    historyToolScroll->setFrameShape(QFrame::NoFrame);historyToolScroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAsNeeded);
    historyToolScroll->setVerticalScrollBarPolicy(Qt::ScrollBarAsNeeded);historyToolScroll->setFixedHeight(76);hc->addWidget(historyToolScroll);
    auto *detailPane = new QWidget;detailToolPane_=detailPane; detailPane->setMinimumWidth(280); auto *dr = column(detailPane,20);
    dr->addWidget(label(tr("提交详情"),"section")); dr->addWidget(line());
    detailTitle_=label(tr("请选择提交"),"title"); dr->addWidget(detailTitle_);
    detailMeta_=label(); dr->addWidget(detailMeta_);
    detailFocusedMeta_=new QPlainTextEdit;detailFocusedMeta_->setObjectName("commitFilesExactMetadata");detailFocusedMeta_->setReadOnly(true);detailFocusedMeta_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);detailFocusedMeta_->setAccessibleName(tr("完整所选提交与比较基准（可复制）"));detailFocusedMeta_->setFixedHeight(detailFocusedMeta_->fontMetrics().lineSpacing()*8+18);detailFocusedMeta_->hide();dr->addWidget(detailFocusedMeta_);
    copyOid_=button(tr("复制完整对象标识")); dr->addWidget(copyOid_);
    historyEditPreview_=button(tr("编辑提交历史 · 拆分预览"));historyEditPreview_->setObjectName("historyEditPreviewButton");dr->addWidget(historyEditPreview_);connect(historyEditPreview_,&QPushButton::clicked,this,&MainWindow::requestHistoryEditPreview);
    connect(copyOid_,&QPushButton::clicked,this,[this]{if(!detailOid_.isEmpty()) QApplication::clipboard()->setText(detailOid_);});
    replacements_=button(tr("对象替换映射（只读）"));replacements_->setObjectName("replacementOverviewButton");dr->addWidget(replacements_);
    connect(replacements_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;r.mutable_replacements()->set_tree_id(repo_.tree_id());queue({Kind::Replacements,std::move(r)});
    });
    commitNote_=button(tr("查看提交注释（只读）"));commitNote_->setObjectName("commitNoteButton");dr->addWidget(commitNote_);
    connect(commitNote_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||detailOid_.isEmpty()||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_commit_note();q->set_tree_id(repo_.tree_id());q->set_oid(utf8(detailOid_));
        queue({Kind::CommitNote,std::move(r)});
    });
    signature_=button(tr("提交签名存在性（未验证）"));dr->addWidget(signature_);
    connect(signature_,&QPushButton::clicked,this,[this]{if(!detailOid_.isEmpty())requestSignature(utf8(detailOid_));});
    versionOptions_=button(tr("版本描述（选项）"));dr->addWidget(versionOptions_);connect(versionOptions_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||detailOid_.isEmpty())return;const auto tree=repo_.tree_id();const auto oid=detailOid_;const auto gen=generation_;
        QDialog d(this);d.setWindowTitle(tr("版本描述条件"));auto *l=column(&d);l->addWidget(label(tr("固定提交：%1").arg(oid)));
        auto *tags=new QComboBox(&d);tags->addItems({tr("包含轻量标签"),tr("仅附注标签")});auto *distance=new QCheckBox(tr("始终显示距离"),&d);distance->setChecked(true);auto *dirty=new QCheckBox(tr("附加工作区标记（未授权实时读取）"),&d);dirty->setEnabled(false);l->addWidget(tags);l->addWidget(distance);l->addWidget(dirty);auto *b=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel,&d);l->addWidget(b);connect(b,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
        if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id()||oid!=detailOid_||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_version_description();q->set_tree_id(tree);q->set_oid(utf8(oid));q->set_annotated_only(tags->currentIndex()==1);q->set_force_long(distance->isChecked());queue({Kind::VersionDescription,std::move(r)});
    });
    version_=button(tr("此提交的本地版本描述"));dr->addWidget(version_);
    connect(version_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||detailOid_.isEmpty())return;
        gitdock::v1::Request r;auto *q=r.mutable_version_description();q->set_tree_id(repo_.tree_id());q->set_oid(utf8(detailOid_));
        queue({Kind::VersionDescription,std::move(r)});
    });
    branchDraft_=button(tr("新建/恢复分支草稿（只读）"));dr->addWidget(branchDraft_);
    switchRisk_=button(tr("检出 / 切换风险草稿（只读）"));dr->addWidget(switchRisk_);
    connect(switchRisk_,&QPushButton::clicked,this,&MainWindow::prepareSwitchRisk);
    tagDraft_=button(tr("创建标签草稿（只读）"));dr->addWidget(tagDraft_);
    connect(tagDraft_,&QPushButton::clicked,this,&MainWindow::prepareTagDraft);
    resetRisk_=button(tr("重置影响草稿（只读）"));dr->addWidget(resetRisk_);
    connect(resetRisk_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||detailOid_.isEmpty()||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_reset_risk();q->set_tree_id(repo_.tree_id());
        q->set_head_oid(repo_.head_oid());q->set_target_oid(utf8(detailOid_));queue({Kind::ResetRisk,std::move(r)});
    });
    connect(branchDraft_,&QPushButton::clicked,this,&MainWindow::prepareBranchDraft);
    patchButton_=button(tr("补丁标识与等价检查"));dr->addWidget(patchButton_);
    connect(patchButton_,&QPushButton::clicked,this,&MainWindow::inspectPatch);
    cherryReviewButton_=button(tr("分支补丁等价检查"));dr->addWidget(cherryReviewButton_);connect(cherryReviewButton_,&QPushButton::clicked,this,&MainWindow::queryCherryReview);
    patchRangeButton_=button(tr("两轮补丁范围比较"));dr->addWidget(patchRangeButton_);
    connect(patchRangeButton_,&QPushButton::clicked,this,&MainWindow::inspectPatchRange);
    advancedSearch_=button(tr("仓库内搜索（条件）"));dr->addWidget(advancedSearch_);connect(advancedSearch_,&QPushButton::clicked,this,&MainWindow::advancedContentSearch);
    contentSearch_=button(tr("搜索此提交中的文件内容"));dr->addWidget(contentSearch_);
    connect(contentSearch_,&QPushButton::clicked,this,&MainWindow::searchCommitContents);
    largeFiles_=button(tr("大文件检查（提交快照）"));dr->addWidget(largeFiles_);
    connect(largeFiles_,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||detailOid_.isEmpty())return;
        gitdock::v1::Request r;auto *q=r.mutable_large_files();q->set_tree_id(repo_.tree_id());q->set_oid(utf8(detailOid_));queue({Kind::LargeFiles,std::move(r)});
    });
    historicalChanges_=button(tr("历史文件变更"));dr->addWidget(historicalChanges_);connect(historicalChanges_,&QPushButton::clicked,this,&MainWindow::queryHistoricalChanges);
    lastModified_=button(tr("最近修改时间"));dr->addWidget(lastModified_);connect(lastModified_,&QPushButton::clicked,this,&MainWindow::queryLastModified);
    commitTree_=button(tr("浏览此提交的文件树"));dr->addWidget(commitTree_);
    connect(commitTree_,&QPushButton::clicked,this,[this]{requestCommitTree();});
    fixedTreeWorkbenchEntry_=button(tr("固定提交文件树 · 工作台"));fixedTreeWorkbenchEntry_->setObjectName("fixedTreeWorkbenchEntry");dr->addWidget(fixedTreeWorkbenchEntry_);
    connect(fixedTreeWorkbenchEntry_,&QPushButton::clicked,this,&MainWindow::openFixedTreeWorkbench);
    cherryPickPreview_=button(tr("拣选提交模拟（只读）"));dr->addWidget(cherryPickPreview_);
    revertPreview_=button(tr("还原提交模拟（只读）"));dr->addWidget(revertPreview_);
    auto *orderedCherry=button(tr("拣选两项 · 私有顺序预演"));orderedCherry->setObjectName("orderedCherryPairOpen");orderedCherry->setEnabled(false);dr->addWidget(orderedCherry);
    orderedCherryReceiptState_=label({},"info");orderedCherryReceiptState_->setObjectName("orderedCherryReceiptState");orderedCherryReceiptState_->setWordWrap(true);orderedCherryReceiptState_->hide();dr->addWidget(orderedCherryReceiptState_);
    orderedCherryReceiptOpen_=button(tr("查看原私有预演回执"));orderedCherryReceiptOpen_->setObjectName("orderedCherryReceiptOpen");orderedCherryReceiptOpen_->setEnabled(false);orderedCherryReceiptOpen_->hide();dr->addWidget(orderedCherryReceiptOpen_);
    connect(orderedCherryReceiptOpen_,&QPushButton::clicked,this,&MainWindow::openOrderedCherryReceipt);
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{
        if(pages_->currentWidget()!=historyPage_){
            if(orderedCherryReceipt_&&orderedCherryReceipt_->state==OrderedCherryReceiptState::Running)orderedCherryReceipt_->implicitRetired=true;
            closeOrderedCherryReceiptDialogs();
        }
        updateOrderedCherryReceipt();
    });
    connect(orderedCherry,&QPushButton::clicked,this,[this]{
        if(!hasRepo_||active_||pages_->currentWidget()!=historyPage_||detailOid_.isEmpty()||repo_.head_oid().empty()||repo_.shallow())return;
        const auto gen=generation_;const auto tree=repo_.tree_id(),head=repo_.head_oid();const auto first=detailOid_;
        const int width=repo_.object_format()=="sha256"?64:40;
        const auto validOid=[width](const QString &id){return id.size()==width&&QRegularExpression("^[0-9a-f]+$").match(id).hasMatch()&&id!=QString(width,QLatin1Char('0'));};
        if(!validOid(first)||first==qs(head))return;
        QDialog d(this);d.setObjectName("orderedCherryPairInput");d.setWindowTitle(tr("双项拣选 · 仅隔离预演"));d.resize(820,360);auto *v=column(&d,16);
        auto *intro=label(tr("固定当前 HEAD；先拣选当前所选完整提交，再拣选其直接单父子提交。实际工作区、索引及引用不会写入。私有候选关闭后不能继续或恢复。"),"info");intro->setWordWrap(true);v->addWidget(intro);
        v->addWidget(label(tr("目标 HEAD：%1").arg(qs(head))));
        auto *a=new QLineEdit(first);a->setObjectName("orderedCherryFirst");a->setReadOnly(true);v->addWidget(label(tr("第 1 项 · 当前所选提交")));v->addWidget(a);
        auto *b=new QLineEdit;b->setObjectName("orderedCherrySecond");b->setPlaceholderText(tr("输入第 2 项的完整对象 ID（第 1 项的直接子提交）"));v->addWidget(label(tr("第 2 项 · 显式选择")));v->addWidget(b);
        auto *consent=new QCheckBox(tr("仅允许独立私有对象副本运行预演，不执行真实拣选"));consent->setObjectName("orderedCherryConsent");v->addWidget(consent);
        auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *go=buttons->addButton(tr("验证顺序并预演"),QDialogButtonBox::ActionRole);go->setObjectName("orderedCherryPreview");go->setEnabled(false);v->addWidget(buttons);
        auto permitted=[&]{return consent->isChecked()&&validOid(b->text())&&b->text()!=first&&b->text()!=qs(head);};
        auto refresh=[&]{go->setEnabled(permitted());};connect(b,&QLineEdit::textChanged,&d,refresh);connect(consent,&QCheckBox::toggled,&d,refresh);
        connect(go,&QPushButton::clicked,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
        if(d.exec()!=QDialog::Accepted||!permitted()||!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id()||head!=repo_.head_oid()||first!=detailOid_||pages_->currentWidget()!=historyPage_)return;
        gitdock::v1::Request r;auto *q=r.mutable_cherry_pick_preview();q->set_tree_id(tree);q->set_head_oid(head);q->add_ordered_commit_oids(utf8(first));q->add_ordered_commit_oids(utf8(b->text()));q->set_explicitly_preview_ordered_pair(true);queue({Kind::CherryPickPreview,std::move(r)});
    });
    auto replay=[this](bool revert){
        if(!hasRepo_||active_||detailOid_.isEmpty()||repo_.head_oid().empty())return;
        gitdock::v1::Request r;auto *q=revert?r.mutable_revert_preview():r.mutable_cherry_pick_preview();
        q->set_tree_id(repo_.tree_id());q->set_head_oid(repo_.head_oid());q->set_commit_oid(utf8(detailOid_));
        if(revert&&parents_->count()>1){
            // A comparison parent is not a mainline choice. Make the user
            // choose again with full IDs and no preselected parent.
            QStringList choices{tr("请选择主线父提交（未选择）")};
            for(int i=0;i<parents_->count();++i)choices<<tr("主线 %1：%2").arg(i+1).arg(parents_->itemData(i).toString());
            const auto gen=generation_;const auto tree=repo_.tree_id();const auto selectedOid=detailOid_;
            bool accepted=false;const auto choice=QInputDialog::getItem(this,tr("选择合并还原主线（仅私有候选）"),
                tr("显式选定父提交；仅独立副本执行，不修改源仓库或远程。"),choices,0,false,&accepted);
            const auto index=choices.indexOf(choice);
            if(!accepted||index<=0||gen!=generation_||tree!=repo_.tree_id()||selectedOid!=detailOid_||active_)return;
            q->set_mainline_index(static_cast<unsigned>(index));q->set_mainline_parent_oid(utf8(parents_->itemData(index-1).toString()));q->set_explicitly_selected_mainline(true);
        }
        queue({revert?Kind::RevertPreview:Kind::CherryPickPreview,std::move(r)});
    };
    connect(cherryPickPreview_,&QPushButton::clicked,this,[replay]{replay(false);});
    connect(revertPreview_,&QPushButton::clicked,this,[replay]{replay(true);});
    dr->addWidget(label(tr("比较基准")));
    parents_=new QComboBox; parents_->setAccessibleName(tr("比较父级")); dr->addWidget(parents_);
    connect(parents_,qOverload<int>(&QComboBox::activated),this,[this](int i){if(i>=0) requestDetail(parents_->itemData(i).toString());});
    detailDirection_=label({}, "info"); dr->addWidget(detailDirection_);
    swapButton_=button(tr("交换比较方向")); dr->addWidget(swapButton_);
    connect(swapButton_,&QPushButton::clicked,this,[this]{swap_=!swap_;requestDetail();});
    dr->addWidget(line()); detailFileSection_=new QWidget;auto *fileLayout=column(detailFileSection_,0);fileLayout->setSpacing(8);detailFileSectionIndex_=dr->count();dr->addWidget(detailFileSection_,1);detailFileCount_=label(tr("变更文件"),"section"); fileLayout->addWidget(detailFileCount_);
    detailStatBar_=new QProgressBar;detailStatBar_->setObjectName("commitChangeRatio");detailStatBar_->setRange(0,1000);detailStatBar_->setTextVisible(false);detailStatBar_->setFixedHeight(8);detailStatBar_->setStyleSheet("QProgressBar{background:#D95B61;border:0;border-radius:4px;} QProgressBar::chunk{background:#39AF70;border-radius:4px;}");detailStatBar_->hide();fileLayout->addWidget(detailStatBar_);
    files_=new QTableWidget(0,4);files_->setObjectName("commitDetailChangedFiles"); configureTable(files_);
    files_->setHorizontalHeaderLabels({tr("文件"),tr("新增"),tr("删除"),tr("更改")});
    auto *showStats=new QCheckBox(tr("显示变动统计"));showStats->setChecked(true);fileLayout->addWidget(showStats);connect(showStats,&QCheckBox::toggled,this,[this](bool on){files_->setColumnHidden(1,!on);files_->setColumnHidden(2,!on);});
    files_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);
    files_->setColumnWidth(1,55); files_->setColumnWidth(2,55);files_->setColumnWidth(3,65); files_->setSelectionMode(QAbstractItemView::SingleSelection);
    files_->setAccessibleName(tr("提交变更文件"));
    previewOpen_=button(tr("查看文件差异"),true);fileLayout->addWidget(previewOpen_);
    fileLayout->addWidget(files_,1);
    connect(previewOpen_,&QPushButton::clicked,this,&MainWindow::openFilePreview);
    connect(files_,&QTableWidget::cellDoubleClicked,this,[this](int,int){openFilePreview();});
    connect(files_,&QTableWidget::itemSelectionChanged,this,&MainWindow::updateControls);
    connect(files_,&QTableWidget::itemSelectionChanged,this,[this]{++legacyLineDiagnosticEpoch_;});
    connect(files_,&QTableWidget::currentCellChanged,this,[this](int row,int,int previousRow,int){if(row!=previousRow)++legacyLineDiagnosticEpoch_;});
    fileLayout->addWidget(label(tr("只读预览；完整上下文及写入操作尚未开放。"),"info"));
    // Keep commit inspection and file comparison reachable on small displays.
    // As the read-only catalog grows, secondary operations must not squeeze out
    // the ordinary file list, or impose a window minimum taller than the screen.
    files_->setMinimumHeight(140);
    dr->addWidget(line());dr->addWidget(label(tr("更多只读分析与操作草稿"),"section"));
    QList<QPushButton*> secondaryDetail;
    for(int i=0;i<dr->count();++i)if(auto *b=qobject_cast<QPushButton*>(dr->itemAt(i)->widget()))
        if(b!=copyOid_&&b!=swapButton_&&b!=previewOpen_)secondaryDetail<<b;
    for(auto *secondary:secondaryDetail){dr->removeWidget(secondary);dr->addWidget(secondary);}
    detailFileSectionIndex_=dr->indexOf(detailFileSection_);
    auto *detailScroll=new QScrollArea;detailScroll->setObjectName("commitDetailScroll");
    detailScroll->setAccessibleName(tr("提交详情与只读工具"));
    detailScroll->setWidget(detailPane);detailScroll->setWidgetResizable(true);
    detailScroll->setFrameShape(QFrame::NoFrame);sizeToolScroll(detailScroll,280,380);
    historyCenterViews_=new QStackedWidget;historyCenterViews_->setObjectName("historyCenterViews");historyCenterViews_->addWidget(histCenter);
    historyFilesCenter_=new QWidget;historyFilesCenter_->setObjectName("commitFilesCenter");auto *focus=column(historyFilesCenter_,18);focus->setSpacing(8);
    auto *focusHeader=new QHBoxLayout;auto *back=button(tr("返回提交历史"));back->setObjectName("commitFilesBack");focusHeader->addWidget(back);focusHeader->addWidget(label(tr("提交详情 · GD-060"),"title"));focusHeader->addStretch();focus->addLayout(focusHeader);
    connect(back,&QPushButton::clicked,this,[this]{setCommitFilesFocus(false);});
    historyCenterViews_->addWidget(historyFilesCenter_);histSplit->addWidget(historyCenterViews_);histSplit->addWidget(detailScroll);histSplit->setSizes({920,398});histSplit->setStretchFactor(0,1);
    histOuter->addWidget(histSplit,1); pages_->addWidget(historyPage_);

    // GD-025: fixed direction above, literal files at left, virtual code
    // table at right; both display modes share the same edit anchors.
    previewPage_=new QWidget;auto *pv=column(previewPage_,20);
    auto *pvHeader=new QHBoxLayout;
    previewBack_=button(tr("返回提交历史"));pvHeader->addWidget(previewBack_);
    connect(previewBack_,&QPushButton::clicked,this,&MainWindow::backFromPreview);
    pvHeader->addWidget(label(tr("版本差异"),"title"));pvHeader->addStretch();
    externalDiffPolicy_=button(tr("外部差异工具"));externalDiffPolicy_->setObjectName("externalDiffPolicy");pvHeader->addWidget(externalDiffPolicy_);connect(externalDiffPolicy_,&QPushButton::clicked,this,&MainWindow::queryExternalDiffConfig);
    draftMode_=new QCheckBox(tr("按行预演取消暂存"));
    draftMode_->setToolTip(tr("重新读取索引 → HEAD 的差异。切换方向会清空选区，不写入仓库。"));
    pvHeader->addWidget(draftMode_);
    connect(draftMode_,&QCheckBox::toggled,this,[this] {
        if(previewStaged_) selectPreviewFile();
    });
    previewMode_=new QComboBox;previewMode_->setObjectName("versionDiffMode");previewMode_->setAccessibleName(tr("对照模式"));
    previewMode_->addItem(tr("并排"),true);previewMode_->addItem(tr("统一"),false);pvHeader->addWidget(previewMode_);
    previewHideWhitespace_=new QCheckBox(tr("隐藏纯空白变更"));previewHideWhitespace_->setObjectName("versionDiffWhitespace");pvHeader->addWidget(previewHideWhitespace_);
    connect(previewMode_,qOverload<int>(&QComboBox::currentIndexChanged),this,[this](int){layoutPreview();});
    connect(previewHideWhitespace_,&QCheckBox::toggled,this,[this](bool){layoutPreview();});
    pv->addLayout(pvHeader);previewVersions_=label({},"info");previewVersions_->setObjectName("versionDiffDirection");pv->addWidget(previewVersions_);
    auto *pvSplit=new QSplitter(Qt::Horizontal);auto *pvLeft=new QWidget;auto *pl=column(pvLeft,8);
    pl->addWidget(label(tr("变更文件"),"section"));previewListSummary_=label({},"info");previewListSummary_->setObjectName("versionDiffFileSummary");previewListSummary_->hide();pl->addWidget(previewListSummary_);previewFiles_=new QListWidget;
    previewFiles_->setObjectName("versionDiffFiles");previewFiles_->setWordWrap(true);
    previewFiles_->setAccessibleName(tr("版本差异文件列表"));pl->addWidget(previewFiles_,1);
    connect(previewFiles_,&QListWidget::currentRowChanged,this,[this](int){selectPreviewFile();});
    auto *pvRight=new QWidget;auto *pr=column(pvRight,8);
    previewTitle_=label({},"section");previewTitle_->setObjectName("versionDiffSelectedPath");pr->addWidget(previewTitle_);
    previewFileStats_=label({},"info");previewFileStats_->setObjectName("versionDiffSelectedStats");previewFileStats_->hide();pr->addWidget(previewFileStats_);
    previewObjects_=label();previewObjects_->setObjectName("versionDiffExactObjects");pr->addWidget(previewObjects_);
    previewStatus_=label(tr("请选择文件。"),"info");previewStatus_->setObjectName("versionDiffStatus");pr->addWidget(previewStatus_);
    previewAnchorNotice_=label({},"info");previewAnchorNotice_->setObjectName("versionDiffHiddenAnchor");previewAnchorNotice_->hide();pr->addWidget(previewAnchorNotice_);
    previewMetadataPanel_=new QWidget;previewMetadataPanel_->setObjectName("versionDiffMetadataOnly");auto *meta=column(previewMetadataPanel_,12);
    meta->addWidget(label(tr("当前安全预览仅提供元数据。可按需核对原、新对象的实际类型和未压缩字节数；不加载二进制或超预算正文，不连接远端。"),"info"));
    auto *metaSides=new QHBoxLayout;meta->addLayout(metaSides);
    for(bool newer:{false,true}){
        auto *side=new QWidget;auto *sideLayout=column(side,6);
        sideLayout->addWidget(label(newer?tr("新对象"):tr("原对象"),"section"));
        auto *summary=label();summary->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Preferred);summary->setObjectName(newer?"versionDiffNewMetadata":"versionDiffOldMetadata");sideLayout->addWidget(summary);
        auto *load=button(newer?tr("按需核对新对象大小"):tr("按需核对原对象大小"));load->setObjectName(newer?"versionDiffLoadNewMetadata":"versionDiffLoadOldMetadata");sideLayout->addWidget(load);sideLayout->addStretch();
        if(newer){previewNewMetadata_=summary;previewNewMetadataLoad_=load;}else{previewOldMetadata_=summary;previewOldMetadataLoad_=load;}
        connect(load,&QPushButton::clicked,this,[this,newer]{requestPreviewObjectMetadata(newer);});metaSides->addWidget(side,1);
    }
    previewMetadataPanel_->hide();pr->addWidget(previewMetadataPanel_,1);
    previewView_=new QTableView;previewView_->setObjectName("versionDiffLines");previewView_->setModel(&previewModel_);configureTable(previewView_);
    previewView_->setTabKeyNavigation(false);
    previewView_->setAccessibleName(tr("只读差异内容"));previewView_->setSelectionBehavior(QAbstractItemView::SelectItems);
    previewView_->setSelectionMode(QAbstractItemView::SingleSelection);previewView_->setWordWrap(false);
    previewView_->verticalHeader()->setDefaultSectionSize(28);pr->addWidget(previewView_,1);
    auto *draftActions=new QHBoxLayout;
    draftCount_=label();draftActions->addWidget(draftCount_,1);
    draftReview_=new QCheckBox(tr("只看已选"));
    draftReview_->setToolTip(tr("临时显示所有选中行，包含被隐藏的空白变更。退出后可继续修改选区。"));
    draftActions->addWidget(draftReview_);
    draftHunk_=button(tr("选择本块"));draftActions->addWidget(draftHunk_);
    draftClear_=button(tr("清空选行"));draftActions->addWidget(draftClear_);
    draftVerify_=button(tr("核对草稿"),true);draftActions->addWidget(draftVerify_);
    pr->addLayout(draftActions);
    draftResult_=label({},"info");pr->addWidget(draftResult_);
    connect(draftReview_,&QCheckBox::toggled,this,[this]{layoutPreview();updateControls();});
    connect(draftHunk_,&QPushButton::clicked,this,[this]{
        previewModel_.toggleHunk(previewView_->currentIndex());
    });
    connect(previewView_->selectionModel(),&QItemSelectionModel::currentChanged,this,[this]{
        // QAbstractItemModel resets and relayout can change the view's
        // current index without the user choosing another actual edit.
        if(!previewRelayout_)if(auto anchor=previewModel_.anchor(previewView_->currentIndex())){previewAnchor_=anchor;previewAnchorNotice_->hide();}
        updateDraftControls();
    });
    connect(draftClear_,&QPushButton::clicked,&previewModel_,&FilePreviewModel::clearChecks);
    connect(draftVerify_,&QPushButton::clicked,this,&MainWindow::verifyDraft);
    connect(&previewModel_,&FilePreviewModel::checksChanged,this,[this] {
        draftResult_->clear();
        draftReview_->setChecked(false);
        if(!active_) setStatus(tr("选区已更新，草稿尚未核对。"));
        updateDraftControls();
    });
    auto *pvActions=new QHBoxLayout;previewRetry_=button(tr("重新读取"));pvActions->addWidget(previewRetry_);
    pvActions->addStretch();previewNext_=button(tr("加载下一批"),true);pvActions->addWidget(previewNext_);pr->addLayout(pvActions);
    connect(previewRetry_,&QPushButton::clicked,this,&MainWindow::retryPreview);
    connect(previewNext_,&QPushButton::clicked,this,&MainWindow::loadPreviewPage);
    pvSplit->addWidget(pvLeft);pvSplit->addWidget(pvRight);pvSplit->setSizes({300,980});pvSplit->setStretchFactor(1,1);
    pv->addWidget(pvSplit,1);pages_->addWidget(previewPage_);layoutPreview();

    // GD-022 / GD-219 incremental read-only preview. Do not present the
    // not-yet-collected worktree layer as a clean or empty working tree.
    workspacePage_=new QWidget; auto *wc=column(workspacePage_,24);
    auto *workspaceHeader=new QHBoxLayout;
    workspaceHeader->addWidget(label(tr("工作区"),"title"));
    workspaceHeader->addStretch();
    stagedRefresh_=button(tr("刷新暂存区"),true);workspaceHeader->addWidget(stagedRefresh_);
    worktreeOpen_ = button(tr("文件状态与未暂存差异"));
    workspaceHeader->addWidget(worktreeOpen_);
    unbornStageOpen_=button(tr("未出生新文件逐行暂存"));unbornStageOpen_->setObjectName("unbornStageOpen");unbornStageOpen_->hide();workspaceHeader->addWidget(unbornStageOpen_);
    connect(unbornStageOpen_,&QPushButton::clicked,this,&MainWindow::openUnbornStage);
    unbornUnstageOpen_=button(tr("未出生索引逐行取消暂存"));unbornUnstageOpen_->setObjectName("unbornUnstageOpen");unbornUnstageOpen_->hide();workspaceHeader->addWidget(unbornUnstageOpen_);
    connect(unbornUnstageOpen_,&QPushButton::clicked,this,&MainWindow::openUnbornUnstage);
    unbornSharedRuleOpen_=button(tr("共享 .gitignore 整份暂存"));unbornSharedRuleOpen_->setObjectName("unbornSharedRuleOpen");unbornSharedRuleOpen_->hide();workspaceHeader->addWidget(unbornSharedRuleOpen_);connect(unbornSharedRuleOpen_,&QPushButton::clicked,this,&MainWindow::openUnbornSharedRule);
    wc->addLayout(workspaceHeader);
    connect(stagedRefresh_,&QPushButton::clicked,this,&MainWindow::loadStaged);
    connect(worktreeOpen_, &QPushButton::clicked, this, &MainWindow::openTrackedFiles);
    stagedBanner_=label(tr("尚未读取暂存区。"),"info");wc->addWidget(stagedBanner_);
    auto *workspaceSplit=new QSplitter(Qt::Horizontal);workspaceSplit->setObjectName("workspaceOverviewSplit");wc->addWidget(workspaceSplit,1);
    auto *stagedPane=new QWidget;auto *stagedLayout=column(stagedPane,12);stagedLayout->setSpacing(8);
    stagedLayout->addWidget(label(tr("未暂存 / 未跟踪"),"section"));
    stagedLayout->addWidget(label(tr("尚未读取；使用上方文件状态入口后按需检查。"),"info"));
    stagedCount_=label(tr("已暂存变更"),"section");stagedLayout->addWidget(stagedCount_);
    stagedFilter_ = new QLineEdit;
    stagedFilter_->setObjectName("stagedFileFilter");
    stagedFilter_->setAccessibleName(tr("筛选暂存文件"));
    stagedFilter_->setPlaceholderText(tr("按路径筛选暂存文件"));
    stagedFilter_->setClearButtonEnabled(true);stagedFilter_->setMaxLength(4096);
    stagedLayout->addWidget(stagedFilter_);
    stagedFiles_=new QTableWidget(0,3); configureTable(stagedFiles_);
    stagedFiles_->setTabKeyNavigation(false);stagedFiles_->setObjectName("stagedFiles");
    stagedFiles_->setAccessibleName(tr("HEAD 与索引的只读差异"));
    stagedFiles_->setHorizontalHeaderLabels({tr("文件"),tr("状态"),tr("模式")});
    stagedFiles_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);
    stagedFiles_->setColumnWidth(1,80);stagedFiles_->setColumnWidth(2,125);
    stagedFiles_->setSelectionMode(QAbstractItemView::SingleSelection);stagedFiles_->setMinimumHeight(125);
    stagedLayout->addWidget(stagedFiles_,1);
    connect(stagedFilter_, &QLineEdit::textChanged, this, &MainWindow::filterStagedFiles);
    connect(stagedFiles_,&QTableWidget::cellDoubleClicked,this,[this](int,int){openStagedPreview();});
    connect(stagedFiles_,&QTableWidget::itemSelectionChanged,this,&MainWindow::updateControls);
    stagedLayout->addWidget(line());stagedLayout->addWidget(label(tr("提交信息与复核"),"section"));
    auto *disabledActions=new QHBoxLayout;disabledActions->addWidget(blocked(tr("暂存选中")));disabledActions->addWidget(blocked(tr("取消暂存")));
    stagedLayout->addLayout(disabledActions);
    commitReview_=button(tr("提交前复核（只读）"),true);stagedLayout->addWidget(commitReview_);
    connect(commitReview_,&QPushButton::clicked,this,[this]{reviewCommit(false);});
    amendDraft_=button(tr("修订 HEAD 草稿（只读）"));stagedLayout->addWidget(amendDraft_);
    connect(amendDraft_,&QPushButton::clicked,this,[this]{reviewCommit(true);});
    stagedLayout->addWidget(blocked(tr("提交")));
    auto *stagedScroll=new QScrollArea;stagedScroll->setObjectName("workspaceStagedScroll");stagedScroll->setWidget(stagedPane);
    stagedScroll->setWidgetResizable(true);stagedScroll->setFrameShape(QFrame::NoFrame);stagedScroll->setFocusPolicy(Qt::NoFocus);sizeToolScroll(stagedScroll,280,420);
    workspaceSplit->addWidget(stagedScroll);
    auto *workspaceDetail=new QWidget;auto *wd=column(workspaceDetail,18);
    wd->addWidget(label(tr("所选文件 · 已暂存差异"),"section"));
    workspaceSelectionPath_=label(tr("请选择已暂存文件"),"title");workspaceSelectionPath_->setObjectName("workspaceSelectedPath");workspaceSelectionPath_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Preferred);workspaceSelectionPath_->setMinimumWidth(100);wd->addWidget(workspaceSelectionPath_);
    workspaceSelectionMeta_=label(tr("尚未选择有效索引快照中的文件。"),"info");workspaceSelectionMeta_->setObjectName("workspaceSelectedMetadata");workspaceSelectionMeta_->setMinimumHeight(76);wd->addWidget(workspaceSelectionMeta_);
    stagedPreviewOpen_=button(tr("查看已暂存差异"),true);stagedPreviewOpen_->setObjectName("workspaceOpenStagedDiff");wd->addWidget(stagedPreviewOpen_);
    connect(stagedPreviewOpen_,&QPushButton::clicked,this,&MainWindow::openStagedPreview);
    wd->addWidget(label(tr("差异内容按需读取。打开后可切换并排 / 统一，并按行预演取消暂存。"),"info"));
    wd->addWidget(label(tr("实际工作树状态"),"section"));
    auto *fileState=button(tr("打开文件清单与未暂存预览"));fileState->setObjectName("workspaceOpenInventory");wd->addWidget(fileState);
    connect(fileState,&QPushButton::clicked,this,&MainWindow::openTrackedFiles);
    workspaceInventoryEntry_=fileState;
    wd->addWidget(label(tr("当前未自动读取未暂存内容或未跟踪文件。请按需进入清单，任何实际写入仍未开放。"),"info"));
    wd->addStretch();auto *workspaceDetailScroll=new QScrollArea;workspaceDetailScroll->setObjectName("workspaceDetailScroll");
    workspaceDetailScroll->setWidget(workspaceDetail);workspaceDetailScroll->setWidgetResizable(true);workspaceDetailScroll->setFrameShape(QFrame::NoFrame);workspaceDetailScroll->setFocusPolicy(Qt::NoFocus);
    sizeToolScroll(workspaceDetailScroll,220,350);workspaceSplit->addWidget(workspaceDetailScroll);workspaceSplit->setSizes({420,850});workspaceSplit->setStretchFactor(1,1);
    // Scroll wrapper and split layout must not replace the established keyboard action order.
    setTabOrder(stagedRefresh_,worktreeOpen_);setTabOrder(worktreeOpen_,stagedFilter_);setTabOrder(stagedFilter_,stagedFiles_);
    pages_->addWidget(workspacePage_);

    worktreePage_ = new QWidget;
    auto *worktreeLayout = column(worktreePage_, 24);
    auto *worktreeHeader = new QHBoxLayout;
    worktreeBack_ = button(tr("返回工作区"));
    worktreeHeader->addWidget(worktreeBack_);
    worktreeHeader->addWidget(label(tr("文件状态与未暂存差异"), "title"), 1);
    inventoryRefresh_ = button(tr("刷新文件状态"));
    inventoryRefresh_->setToolTip(tr("重新读取暂存摘要与索引清单。保留匹配的路径选择，不自动检查工作树和未跟踪文件。"));
    worktreeHeader->addWidget(inventoryRefresh_);
    connect(inventoryRefresh_, &QPushButton::clicked, this, &MainWindow::refreshInventory);
    untrackedOpen_ = button(tr("检查未跟踪路径"));
    untrackedOpen_->hide();
    untrackedOpen_->setToolTip(tr("核对完整索引、已跟踪的 .gitignore 和仓库 info/exclude，只列出未跟踪路径。遇到不支持的规则时停止。"));
    worktreeHeader->addWidget(untrackedOpen_);
    worktreeLayout->addLayout(worktreeHeader);
    connect(untrackedOpen_, &QPushButton::clicked, this, [this] { loadTrackedFiles(true); });
    worktreePane_ = new WorktreePreviewPane(worktreePage_);
    worktreeLayout->addWidget(worktreePane_, 1);
    pages_->addWidget(worktreePage_);
    connect(pages_, &QStackedWidget::currentChanged, this, [this] {
        if(pages_->currentWidget()!=worktreePage_) cancelWorktreeRead();
    });
    connect(worktreeBack_, &QPushButton::clicked, this, [this] {
        workspaceView_.reset();
        pages_->setCurrentWidget(workspacePage_);
        if (worktreeOpen_->isEnabled()) worktreeOpen_->setFocus();
        else if (stagedRefresh_->isEnabled()) stagedRefresh_->setFocus();
        else workspaceNav_->setFocus();
    });


    auto *statusBar=new QWidget; statusBar->setObjectName("statusBar"); statusBar->setMinimumHeight(44);
    auto *sl=new QHBoxLayout(statusBar);sl->setContentsMargins(14,6,14,6);
    status_=label(tr("请选择可信的本地 Git 仓库。")); sl->addWidget(status_,1);
    auto *pageContext=label({}, "shellPageContext");pageContext->setWordWrap(false);sl->addWidget(pageContext);
    sl->addWidget(label(tr("本机范围 · 授权按操作核验")));outer->addWidget(statusBar);
    buildObjectQueryPage();
    buildIdentityVariablePage();
    buildReferenceWorkbench();
    buildSymbolicWorkbench();
    buildReplacementPage();
    buildRemoteConfigPage();
    buildFetchReviewPage();
    buildPullReviewPage();
    buildLiveRefsPage();
    buildRefUpdateWorkbench();
    buildRevisionRangeWorkbench();
    buildRevisionResolveWorkbench();
    buildRevisionFormatWorkbench();
    buildUrlWorkbench();
    buildDaemonWorkbench();
    buildGitkWorkbench();
    buildArchWorkbench();
    buildCheckoutStateWorkbench();
    buildCommitSignatureWorkbench();
    buildCvsExportWorkbench();
    buildStreamTargetWorkbench();
    buildMissingObjectsWorkbench();
    buildTagManagementWorkbench();
    buildLfsPointerWorkbench();
    buildLiveIgnoreWorkbench();
    buildBisectWorkbench();
    buildPatchStableWorkbench();
    buildPatchFileCompareWorkbench();
    buildHookReviewWorkbench();
    buildMailmapWorkbench();
    buildRegisteredWorktreeWorkbench();
    buildGraphVerifyWorkbench();
    buildMidxVerifyWorkbench();
    buildWriteOccupancyWorkbench();
    buildArchiveSourceWorkbench();
    buildSubmoduleComponentWorkbench();
    buildFixedTreeWorkbench();
    buildStripspaceWorkbench();
    buildTrailerWorkbench();
    buildMailParseWorkbench();
    buildExtractWorkbench();
    buildIndexExportWorkbench();
    buildPassiveComponentWorkbench(194);buildPassiveComponentWorkbench(198);
    buildScriptLocaleWorkbench();
    buildInitCompatWorkbench();
    buildLegacyHttpFetchWorkbench();
    buildHttpsRemoteWorkbench();
    buildFtpsRemoteWorkbench();
    buildLegacyHttpPushWorkbench();
    buildMaintenanceWorkbench();
    buildIntegrityWorkbench();
    buildPackIndexWorkbench();
    buildReportWorkbench(spaceWorkbench_,false);
    buildReportWorkbench(privacyWorkbench_,true);
    buildAttributesPage();
    buildWebWorkbench();
    buildCvsWorkbench();
    buildLocalPreviewWorkbench();
    buildRewriteWorkbench();
    buildBranchManagementPage();
    buildHistoryComparisonPage();
    buildVersionWorkbench();
    buildContributorWorkbench();
    buildTreeCompareWorkbench();
    buildLineAttributionPage();
    buildBatchCheckPage();
    buildFetchDiagnosticPage();
    buildPushDiagnosticPage();
    buildStoragePackPage();
    buildAuthDiagnosticPage();
    buildUnbornGuidePage();
    gitHelpWorkbench_=new GitHelpWorkbench(this);pages_->addWidget(gitHelpWorkbench_);
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{gitHelpWorkbench_->sync();});
    const auto syncNavigation=[this,recentNav,gitHelp,pageContext]{
        const auto *page=pages_->currentWidget();QPushButton *active=nullptr;QString context;
        if(page==recentPage_){active=recentNav;context=tr("最近仓库");}
        else if(page==gitHelpWorkbench_){active=gitHelp;context=tr("Git 帮助");}
        else if(page==fetchDiagnosticPage_){active=fetchDiagnosticNav_;context=tr("接收 / 服务端记录");}
        else if(page==spaceWorkbench_.page){active=spaceWorkbench_.nav;context=tr("对象空间统计");}
        else if(page==privacyWorkbench_.page){active=privacyWorkbench_.nav;context=tr("统计诊断包 / 隐私");}
        else if(page==packIndexPage_){active=packIndexNav_;context=tr("读取包索引");}
        else if(page==maintenanceWorkbench_){active=maintenanceWorkbenchNav_;context=tr("包校验 / 静态元数据");}
        else if(page==integrityWorkbench_){active=integrityWorkbenchNav_;context=tr("仓库完整性");}
        else if(page==attributesPage_){active=attributesPageNav_;context=tr("文件属性");}
        else if(page==localPreviewPage_){active=localPreviewNav_;context=tr("本地网页预览");}
        else if(page==rewriteWorkbench_){active=rewriteWorkbenchNav_;context=tr("旧版历史改写");}
        else if(page==cvsWorkbench_){active=cvsWorkbenchNav_;context=tr("CVS 兼容服务 / 本地诊断");}
        else if(page==webWorkbench_){active=webWorkbenchNav_;context=tr("仓库网页视图");}
        else if(page==identityPage_){active=identityPageNav_;context=tr("Git 逻辑变量");}
        else if(page==referenceWorkbench_){active=referenceWorkbenchNav_;context=page->accessibleName();}
        else if(page==gitkWorkbench_){active=gitkWorkbenchNav_;context=tr("外部历史浏览器");}
        else if(page==daemonWorkbench_){active=daemonWorkbenchNav_;context=tr("Git 服务状态");}
        else if(page==archWorkbench_){active=archWorkbenchNav_;context=tr("GNU Arch 依赖预检");}
        else if(page==checkoutStatePage_){active=checkoutStateNav_;context=tr("当前检出状态核对");}
        else if(page==commitSignaturePage_){active=commitSignatureNav_;context=tr("提交签名元数据");}
        else if(page==liveIgnoreWorkbenchPage_){active=liveIgnoreWorkbenchNav_;context=tr("当前路径忽略规则");}
        else if(page==tagManagementPage_){active=tagManagementNav_;context=tr("标签管理");}
        else if(page==lfsPointerPage_){active=lfsPointerNav_;context=tr("大文件所选对象");}
        else if(page==missingObjectsPage_){active=missingObjectsNav_;context=tr("缺失对象本地扫描");}
        else if(page==streamTargetPage_){active=streamTargetNav_;context=tr("历史流目标预检");}
        else if(page==cvsExportPage_){active=cvsExportNav_;context=tr("CVS 导出预检");}
        else if(page==indexExportPage_){active=indexExportNav_;context=tr("导出索引文件");}
        else if(page==extractPage_){active=extractNav_;context=tr("提取临时文件");}
        else if(page==mailParsePage_){active=mailParseNav_;context=tr("解析单封邮件");}
        else if(page==trailerPage_){active=trailerNav_;context=tr("提交附加信息");}
        else if(page==fixedTreeWorkbenchPage_){active=historyNav_;context=tr("固定提交文件树");}
        else if(page==stripspacePage_){active=stripspaceNav_;context=tr("规范提交说明");}
        else if(page==hookReviewPage_){active=hookReviewNav_;context=tr("钩子管理");}
        else if(page==patchFileComparePage_){active=patchFileCompareNav_;context=tr("稳定补丁 · 文件比较");}
        else if(page==patchStablePage_){active=patchStableNav_;context=tr("稳定补丁标识");}
        else if(page==mailmapPagePage_){active=mailmapPageNav_;context=tr("作者身份映射");}
        else if(page==registeredWorktreePage_){active=registeredWorktreeNav_;context=tr("关联工作树核对");}
        else if(page==graphVerifyPage_){active=graphVerifyNav_;context=tr("提交图索引验证");}
        else if(page==midxVerifyPage_){active=midxVerifyNav_;context=tr("多包索引验证");}
        else if(page==writeOccupancyPage_){active=writeOccupancyNav_;context=tr("仓库写入占用（只读）");}
        else if(page==archiveSourcePage_){active=archiveSourceNav_;context=tr("归档来源查询");}
        else if(page==submoduleComponentPage_){active=submoduleComponentNav_;context=tr("子模块处理诊断");}
        else if(page==bisectWorkbenchPage_){active=bisectWorkbenchNav_;context=tr("二分定位判定草稿");}
        else if(page==initCompatPage_){active=initCompatNav_;context=tr("初始化兼容入口");}
        else if(page==archiveWriter_.page){active=archiveWriter_.nav;context=tr("归档写入诊断");}
        else if(page==graphicalPrompt_.page){active=graphicalPrompt_.nav;context=tr("图形确认诊断");}
        else if(page==scriptLocalePage_){active=scriptLocaleNav_;context=tr("脚本语言环境");}
        else if(page==legacyHttpFetchPage_){active=legacyHttpFetchNav_;context=tr("旧式 HTTP 获取");}
        else if(page==httpsRemotePage_){active=httpsRemoteNav_;context=tr("HTTPS 远程助手");}
        else if(page==ftpsRemotePage_){active=ftpsRemoteNav_;context=tr("FTPS 兼容助手");}
        else if(page==legacyHttpPushPage_){active=legacyHttpPushNav_;context=tr("旧式 HTTP 推送");}
        else if(page==urlWorkbench_){active=urlWorkbenchNav_;context=tr("解析远程地址");}
        else if(page==revisionFormatWorkbench_){active=revisionFormatWorkbenchNav_;context=tr("格式化修订");}
        else if(page==revisionResolveWorkbench_){active=revisionResolveWorkbenchNav_;context=tr("解析修订表达式");}
        else if(page==revisionRangeWorkbench_){active=revisionRangeWorkbenchNav_;context=tr("提交遍历");}
        else if(page==refUpdateWorkbench_){active=refUpdateWorkbenchNav_;context=tr("引用更新复核");}
        else if(page==symbolicWorkbench_){active=symbolicWorkbenchNav_;context=tr("符号引用");}
        else if(page==liveRefsPage_){active=liveRefsPageNav_;context=tr("远程引用 / 受控读取");}
        else if(page==pullReviewPage_){active=pullReviewPageNav_;context=tr("拉取整合 / 本地复核");}
        else if(page==fetchReviewPage_){active=fetchReviewPageNav_;context=tr("抓取更新 / 本地复核");}
        else if(page==remoteConfigPage_){active=remoteConfigPageNav_;context=tr("远程仓库 / 配置复核");}
        else if(page==replacementPage_){active=replacementPageNav_;context=tr("对象替换 / 私有复核");}
        else if(page==objectQueryPage_){active=objectQueryNav_;context=tr("对象检查器");}
        else if(page==branchManagementPage_){active=branchManagementNav_;context=tr("本地分支管理");}
        else if(page==lineAttributionPage_){active=lineAttributionNav_;context=page->accessibleName();}
        else if(page==contributorWorkbench_){active=contributorWorkbenchNav_;context=tr("贡献者统计");}
        else if(page==treeCompareWorkbench_){active=treeCompareWorkbenchNav_;context=tr("树对象比较");}
        else if(page==versionWorkbench_){active=versionWorkbenchNav_;context=tr("版本描述");}
        else if(page==historyComparisonPage_){active=historyComparisonNav_;context=page->accessibleName();}
        else if(page==batchPage_){active=batchPageNav_;context=tr("批量检查仓库");}
        else if(page==storagePackPage_){active=storagePackPageNav_;context=tr("对象包 / 索引");}
        else if(page==authDiagnosticPage_){active=authDiagnosticNav_;context=tr("HTTP / 受限登录");}
        else if(page==pushDiagnosticPage_){active=pushDiagnosticNav_;context=tr("推送诊断");}
        else if(page==historyPage_){active=historyNav_;context=tr("提交历史");}
        else if(page==unbornGuidePage_){active=historyNav_;context=tr("空仓库起步");}
        else if(page==structurePage_){active=repoOverview_;context=tr("仓库结构");}
        else if(page==workspacePage_||page==worktreePage_){active=workspaceNav_;context=page==worktreePage_?tr("文件状态"):tr("工作区");}
        else if(page==previewPage_)context=tr("文件预览");
        else if(page==recoveryPage_)context=tr("恢复现场");
        else if(page)context=page->accessibleName();
        for(auto *entry:{recentNav,gitHelp,historyNav_,repoOverview_,workspaceNav_,hookReviewNav_,objectQueryNav_,historyComparisonNav_,contributorWorkbenchNav_,treeCompareWorkbenchNav_,versionWorkbenchNav_,lineAttributionNav_,batchPageNav_,fetchDiagnosticNav_,pushDiagnosticNav_,branchManagementNav_,storagePackPageNav_,maintenanceWorkbenchNav_,integrityWorkbenchNav_,packIndexNav_,attributesPageNav_,authDiagnosticNav_,webWorkbenchNav_,identityPageNav_,referenceWorkbenchNav_,spaceWorkbench_.nav,privacyWorkbench_.nav,symbolicWorkbenchNav_,replacementPageNav_,localPreviewNav_,refUpdateWorkbenchNav_,revisionRangeWorkbenchNav_, remoteConfigPageNav_, rewriteWorkbenchNav_,revisionResolveWorkbenchNav_, fetchReviewPageNav_,revisionFormatWorkbenchNav_,pullReviewPageNav_,urlWorkbenchNav_, liveRefsPageNav_,daemonWorkbenchNav_, cvsWorkbenchNav_,gitkWorkbenchNav_, archWorkbenchNav_,checkoutStateNav_,commitSignatureNav_,archiveWriter_.nav,graphicalPrompt_.nav,scriptLocaleNav_,legacyHttpPushNav_,legacyHttpFetchNav_,httpsRemoteNav_,ftpsRemoteNav_,cvsExportNav_,bisectWorkbenchNav_,patchStableNav_,patchFileCompareNav_,mailmapPageNav_,registeredWorktreeNav_,graphVerifyNav_,midxVerifyNav_,writeOccupancyNav_,archiveSourceNav_,submoduleComponentNav_,stripspaceNav_,trailerNav_,mailParseNav_,extractNav_,indexExportNav_,streamTargetNav_,missingObjectsNav_,tagManagementNav_,lfsPointerNav_,liveIgnoreWorkbenchNav_,initCompatNav_}){
            const bool selected=entry==active;
            if(entry->property("shellNavActive").isNull()||entry->property("shellNavActive").toBool()!=selected){
                entry->setProperty("shellNavActive",selected);entry->style()->unpolish(entry);entry->style()->polish(entry);entry->update();
            }
        }
        pageContext->setText(context);pageContext->setVisible(!context.isEmpty());
    };
    connect(pages_,&QStackedWidget::currentChanged,this,[syncNavigation]{syncNavigation();});
    pages_->setCurrentWidget(recentPage_);syncNavigation();
}
void MainWindow::loadRecents() {
    const auto selected=recents_->currentItem()?recents_->currentItem()->data(Qt::UserRole).toString():QString();
    recents_->clearContents();recents_->setRowCount(0);QSettings st;
    const auto paths=st.value("recents").toStringList().mid(0,40);
    const auto favorites=st.value("recentFavorites").toStringList();const auto metadata=st.value("recentObserved").toMap();
    QStringList ordered;for(const auto &p:paths)if(favorites.contains(p)&&!ordered.contains(p))ordered<<p;
    for(const auto &p:paths)if(!ordered.contains(p))ordered<<p;
    int chosen=-1;
    for(const auto &path:ordered) {
        const auto meta=metadata.value(path).toMap();
        const QString name=(favorites.contains(path)?QStringLiteral("★ "):QString())+visiblePath(QFileInfo(path).fileName());
        const QString branch=meta.isEmpty()?tr("未知"):meta.value("branch").toString();
        const QString state=!QFileInfo(path).isDir()?tr("目录失效"):meta.isEmpty()?tr("待验证"):tr("上次已验证");
        const int row=recents_->rowCount();recents_->insertRow(row);if(path==selected)chosen=row;
        const QStringList values{name,branch,state};
        for(int col=0;col<values.size();++col){
            auto *item=new QTableWidgetItem(values[col]);item->setData(Qt::UserRole,path);
            item->setToolTip(col==0?visiblePath(path):col==2?meta.value("sequence").toString():values[col]);
            recents_->setItem(row,col,item);
        }
    }
    recentCount_->setText(QString::number(recents_->rowCount()));
    if(recents_->rowCount())recents_->setCurrentCell(chosen>=0?chosen:0,0);
    else {setHeaderIdentity(recentPath_,tr("请选择本地目录。"));recentObserved_->setText(tr("尚无经过验证的记录。"));setHeaderIdentity(recentWorktree_,tr("尚未选择"));recentOperation_->setText(tr("尚未选择"));QSignalBlocker block(recentFavorite_);recentFavorite_->setChecked(false);}
    updateControls();
}
void MainWindow::saveRecent(const QString &path) {
    // Only a successfully validated Open response reaches this method.
    QSettings st;auto list=st.value("recents").toStringList();auto favorites=st.value("recentFavorites").toStringList();
    auto metadata=st.value("recentObserved").toMap();
    if(!relocateFrom_.isEmpty()&&relocateFrom_!=path){
        list.removeAll(relocateFrom_);metadata.remove(relocateFrom_);
        if(favorites.removeAll(relocateFrom_)>0&&!favorites.contains(path))favorites.prepend(path);
    }
    relocateFrom_.clear();
    list.removeAll(path);list.prepend(path);
    QStringList retained;int recentCount=0;
    for(const auto &entry:list)if(!retained.contains(entry)&&(favorites.contains(entry)||recentCount++<20))retained<<entry;
    list=retained.mid(0,40);
    metadata[path]=QVariantMap{{"branch",branchName_->text()},{"type",repo_.bare()?tr("裸库"):tr("工作树")},
        {"sequence",repo_.sequence().empty()?tr("未检测到未完成操作"):qs(repo_.sequence())},{"openedAt",QDateTime::currentDateTimeUtc().toString(Qt::ISODateWithMs)},{"repoId",qs(repo_.repo_id())},{"treeId",qs(repo_.tree_id())}};
    for(auto it=metadata.begin();it!=metadata.end();){if(!list.contains(it.key()))it=metadata.erase(it);else++it;}
    for(auto it=favorites.begin();it!=favorites.end();){if(!list.contains(*it))it=favorites.erase(it);else++it;}
    st.setValue("recents",list);st.setValue("recentFavorites",favorites);st.setValue("recentObserved",metadata);loadRecents();
}
void MainWindow::showInitForm(){showInitFormWithDirectory({});}
void MainWindow::showInitFormWithDirectory(const QString &initialDirectory){
    if(active_||pendingInit_)return;
    QDialog dialog(this);dialog.setWindowTitle(tr("初始化仓库 · GD-012"));
    auto *outer=column(&dialog);
    outer->addWidget(label(tr("选择已有源码目录，检查分支、目录边界和对象格式。预检不创建仓库。"),"info"));
    auto *body=new QHBoxLayout;outer->addLayout(body);
    auto *form=new QFormLayout;body->addLayout(form,1);
    auto *path=new QLineEdit(&dialog);path->setObjectName("initPath");path->setText(initialDirectory);
    auto *choose=button(tr("选择目录…"));auto *pathRow=new QHBoxLayout;pathRow->addWidget(path);pathRow->addWidget(choose);
    form->addRow(tr("本地目录"),pathRow);
    connect(choose,&QPushButton::clicked,&dialog,[&]{auto dir=QFileDialog::getExistingDirectory(&dialog,tr("选择已有源码目录"));if(!dir.isEmpty())path->setText(dir);});
    auto *branch=new QLineEdit("main",&dialog);branch->setObjectName("initBranch");form->addRow(tr("初始分支"),branch);
    auto *format=new QComboBox(&dialog);format->setObjectName("initFormat");format->addItem(tr("默认（不读取用户配置）"),"default");format->addItem("SHA-1","sha1");format->addItem("SHA-256","sha256");form->addRow(tr("对象格式"),format);
    auto *bare=new QCheckBox(tr("创建裸仓库"),&dialog);bare->setObjectName("initBare");form->addRow(bare);
    body->addWidget(label(tr("目录预览须通过核心实际扫描。\n检查文件、目录、大小、已有仓库标记和路径边界。\n裸仓库及生产写入暂未通过安全验收。"),"info"),1);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&dialog);outer->addWidget(buttons);
    auto *preview=buttons->addButton(tr("检查目录（只读）"),QDialogButtonBox::AcceptRole);preview->setObjectName("initCheck");
    auto *open=buttons->addButton(tr("打开现有仓库"),QDialogButtonBox::ActionRole);
    bool openExisting=false;
    connect(open,&QPushButton::clicked,&dialog,[&]{openExisting=true;dialog.accept();});
    connect(buttons,&QDialogButtonBox::accepted,&dialog,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);
    dialog.resize(760,320);
    if(dialog.exec()!=QDialog::Accepted||active_)return;
    if(!QDir::isAbsolutePath(path->text())){setStatus(tr("请选择绝对路径。"));return;}
    if(openExisting){authorizeOpen(path->text());return;}
    QString git=handshaken_?observedGitPath_:QStandardPaths::findExecutable("git");
    git=QFileInfo(git).canonicalFilePath();
    if(git.isEmpty()){setStatus(tr("未找到可信 Git；无法预检。"));return;}
    QMessageBox trust(QMessageBox::Question,tr("确认只读预检"),
        tr("读取所选目录的有限文件内容，检查变更与覆盖风险，不显示内容、不创建仓库。\n目录：%1\nGit：%2").arg(visiblePath(path->text()),visiblePath(git)),QMessageBox::Yes|QMessageBox::Cancel,this);
    trust.setObjectName("initPreflightConsent");trust.setTextFormat(Qt::PlainText);trust.setDefaultButton(QMessageBox::Cancel);
    if(trust.exec()!=QMessageBox::Yes||active_)return;
    gitdock::v1::Request request;auto *q=request.mutable_init_preflight();
    q->set_directory(utf8(path->text()));q->set_branch(utf8(branch->text()));q->set_object_format(utf8(format->currentData().toString()));
    q->set_bare(bare->isChecked());q->set_trusted(true);
    if(handshaken_)queue({Kind::InitPreflight,std::move(request)});
    else{
        gitPath_=git;pendingInit_=std::move(request);
        if(!core_.ready())core_.start();else beginHello();
    }
}
void MainWindow::showInitPreflight(const gitdock::v1::InitPreflight &r){
    using namespace gitdock::v1;
    const bool existing=r.state()==INIT_PREFLIGHT_EXISTING_DIRECT_MARKER,conflict=r.state()==INIT_PREFLIGHT_TARGET_CONFLICT;
    const auto gen=generation_;const auto selected=qs(r.directory());
    const auto validSeal=[](const std::string &s){return s.size()==64&&s.find_first_not_of("0123456789abcdef")==std::string::npos;};
    const bool fresh=r.state()==INIT_PREFLIGHT_SOURCE_OBSERVED;
    if(!QDir::isAbsolutePath(selected)||(!fresh&&!existing&&!conflict)||
       (conflict?(!validSeal(r.previous_snapshot_id())||!r.snapshot_id().empty()):!validSeal(r.snapshot_id()))||
       (existing?(!r.previous_snapshot_id().empty()||r.observed_head().empty()||r.observed_head().size()>1024):!r.observed_head().empty())||
       ((existing||conflict)&&(r.entries_size()||r.files()||r.directories()||r.total_bytes()||r.preview_truncated()))||
       (fresh&&!r.previous_snapshot_id().empty()&&r.previous_snapshot_id()!=r.snapshot_id())){
        offline(tr("初始化预检证据不一致；没有创建仓库。"));return;
    }
    setStatus(existing?tr("目标已有直接仓库标记；禁止重新初始化。"):conflict?tr("目标已变化或无法重新核对；阻止覆盖。"):tr("已完成只读初始化预检；未创建仓库。"));
    QDialog dialog(this);dialog.setWindowTitle(existing?tr("已有仓库 · 初始化已阻止"):conflict?tr("初始化目标冲突 · 未修改"):tr("初始化预检 · 只读"));
    auto *outer=column(&dialog);
    auto *body=new QHBoxLayout;outer->addLayout(body);
    auto *left=new QVBoxLayout;body->addLayout(left,1);
    left->addWidget(label(tr("仓库位置"),"section"));
    auto *target=label(tr("目录：%1").arg(visiblePath(selected)),"initObservedDirectory");target->setAccessibleDescription(selected);left->addWidget(target);
    left->addWidget(label(tr("拟初始化分支：%1").arg(qs(r.branch()))));
    left->addWidget(label(tr("拟初始化对象格式：%1").arg(qs(r.object_format()))));
    if(existing){
        auto *observed=label(tr("已观察直接 .git/HEAD：\n%1").arg(qs(r.observed_head())),"initObservedExistingHead");observed->setAccessibleDescription(qs(r.observed_head()));left->addWidget(observed);
        left->addWidget(label(tr("已独立观察 .git、HEAD、objects、refs 的直接目录/文件身份。现有仓库的实际对象格式及引用须单独可信打开后核验；不会重新初始化。"),"info"));
    }else if(conflict){
        left->addWidget(label(tr("冲突目标：原观察已失效；目录内容、身份或仓库标记变化，或无法安全重新读取。禁止覆盖，也不会删除任何现有文件。"),"initConflictState"));
    }else{
        left->addWidget(label(tr("%1 文件、%2 子目录，%3 字节；未修改").arg(r.files()).arg(r.directories()).arg(r.total_bytes()),"info"));
        if(!r.previous_snapshot_id().empty())left->addWidget(label(tr("重新核对与原只读观察一致；不是写入许可证。"),"initRecheckedState"));
    }
    left->addWidget(label(tr("生产初始化未通过安全验收，不提供写入授权"),"info"));
    left->addStretch();
    auto *right=new QVBoxLayout;body->addLayout(right,1);
    right->addWidget(label(tr("目录预览"),"section"));
    auto *table=new QTableWidget(r.entries_size()+1,3,&dialog);table->setObjectName("initPreviewRows");
    table->setHorizontalHeaderLabels({tr("项目"),tr("类型"),tr("处理方式")});
    table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    auto row=[&](int i,const QString &name,const QString &type,const QString &effect){
        table->setItem(i,0,new QTableWidgetItem(name));table->setItem(i,1,new QTableWidgetItem(type));table->setItem(i,2,new QTableWidgetItem(effect));
    };
    if(existing)row(0,".git",tr("已有直接仓库标记"),tr("保留（禁止重新初始化）"));
    else if(conflict)row(0,visiblePath(selected),tr("冲突目标目录"),tr("保留（禁止覆盖或清理）"));
    else row(0,".git",tr("仓库目录"),tr("未创建（写入已阻止）"));
    for(int i=0;i<r.entries_size();++i){
        const auto &e=r.entries(i);row(i+1,visiblePath(qs(e.display_name())),e.directory()?tr("已有目录"):tr("已有文件"),tr("保留"));
    }
    right->addWidget(table);
    if(r.preview_truncated())right->addWidget(label(tr("仅显示前 100 个一级项目；上方统计为本次完整有界扫描。"),"info"));
    auto *actions=new QHBoxLayout;outer->addLayout(actions);actions->addStretch();int next=0;
    if(existing){auto *open=button(tr("打开现有仓库"),true);open->setObjectName("initOpenExistingVerified");actions->addWidget(open);connect(open,&QPushButton::clicked,&dialog,[&]{next=1;dialog.accept();});}
    if(fresh){auto *recheck=button(tr("重新核对原目标（只读）"));recheck->setObjectName("initRecheckSnapshot");actions->addWidget(recheck);connect(recheck,&QPushButton::clicked,&dialog,[&]{next=2;dialog.accept();});}
    auto *close=button(tr("关闭"));close->setObjectName("initPreviewClose");actions->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    dialog.resize(920,460);
    if(dialog.exec()!=QDialog::Accepted||active_||!handshaken_||generation_!=gen||pages_->currentWidget()!=recentPage_)return;
    if(next==2){
        Request req;auto *q=req.mutable_init_preflight();q->set_directory(r.directory());q->set_branch(r.branch());q->set_object_format(r.object_format());q->set_trusted(true);q->set_previous_snapshot_id(r.snapshot_id());
        queue({Kind::InitPreflight,std::move(req)});
    }else if(next==1){
        QMessageBox trust(QMessageBox::Warning,tr("确认打开现有仓库"),tr("只读打开已观察的直接仓库目录；Git 将读取其本地配置。\n目录：%1\nGit：%2\n若目录或标记变化，停止；不打开祖先或其他仓库，不重新初始化。").arg(visiblePath(selected),visiblePath(observedGitPath_)),QMessageBox::Yes|QMessageBox::Cancel,this);
        trust.setObjectName("initExistingOpenConsent");trust.setTextFormat(Qt::PlainText);trust.setDefaultButton(QMessageBox::Cancel);
        if(trust.exec()!=QMessageBox::Yes||active_||generation_!=gen||pages_->currentWidget()!=recentPage_)return;
        relocateFrom_.clear();openTrusted(selected,qs(r.snapshot_id()));
    }
}
void MainWindow::chooseDirectory() {
    const auto dir=QFileDialog::getExistingDirectory(this,tr("选择 Git 仓库目录"),authorizedPath_);
    if(!dir.isEmpty()) authorizeOpen(dir);
}
void MainWindow::authorizeOpen(const QString &path,const QString &replaceRecent) {
    if(path.isEmpty() || !QDir::isAbsolutePath(path)) { setStatus(tr("请选择绝对路径。")); return; }
    QString selectedPath=path;
    if(!replaceRecent.isEmpty()){
        // A relocation authorizes replacement of one existing preference,
        // not discovery of an arbitrary ancestor or a claim of same repo.
        if(active_||!QSettings().value("recents").toStringList().contains(replaceRecent)||!QFileInfo(path).isDir()){
            setStatus(tr("最近记录或目标目录已变化；没有修改最近记录。"));return;
        }
        selectedPath=QFileInfo(path).canonicalFilePath();
        if(selectedPath.isEmpty()){setStatus(tr("无法核对重新定位的规范目录。"));return;}
    }
    QString git=gitPath_;
    if(git.isEmpty()) git=QStandardPaths::findExecutable("git");
    if(git.isEmpty() || !QFileInfo(git).isFile()) {
        git=QFileDialog::getOpenFileName(this,tr("选择本地 Git 可执行程序"));
        if(git.isEmpty()) {setStatus(tr("未选择 Git；未运行任何仓库命令。"));return;}
    }
    git=QFileInfo(git).canonicalFilePath();
    if(git.isEmpty()) {setStatus(tr("无法定位 Git。"));return;}
    auto prompt=tr("仓库：%1\nGit：%2\n\n仅在信任这两个来源时继续。Git 会读取本地仓库配置；P0 禁止写入、外部差异工具和联网。").arg(visiblePath(selectedPath),visiblePath(git));
    if(!replaceRecent.isEmpty())prompt+=tr("\n\n旧最近记录：%1\n新规范目录：%2\n只在所选目录本身成功验证为仓库根目录后替换这条记录，并迁移其收藏设置。尚未证明新旧为同一仓库，取消或不匹配均保留旧记录，不删除磁盘文件。").arg(visiblePath(replaceRecent),visiblePath(selectedPath));
    QMessageBox box(QMessageBox::Warning,tr("确认可信仓库与程序"),prompt,QMessageBox::Yes|QMessageBox::Cancel,this);
    box.setObjectName("trustedRepositoryProgramNotice");
    box.setTextFormat(Qt::PlainText);box.setDefaultButton(QMessageBox::Cancel);
    if(box.exec()!=QMessageBox::Yes) return;
    if(!replaceRecent.isEmpty()&&(!QSettings().value("recents").toStringList().contains(replaceRecent)||
        QFileInfo(selectedPath).canonicalFilePath()!=selectedPath)){
        setStatus(tr("重新定位确认期间记录或规范目录已变化。未修改最近记录。"));return;
    }
    pendingInit_.reset();relocateFrom_=replaceRecent;
    gitPath_=git;
    if(!handshaken_) {
        pendingOpen_=selectedPath;
        if(!core_.ready()) core_.start(); else if(!active_) beginHello();
        setStatus(tr("正在启动只读核心并检测 Git…"));
    } else openTrusted(selectedPath);
}
void MainWindow::beginHello() {
    if(gitPath_.isEmpty() || (pendingOpen_.isEmpty()&&!pendingInit_)) return;
    gitdock::v1::Request request;auto *h=request.mutable_hello();h->set_major(1);h->set_git_executable(utf8(gitPath_));
    queue({Kind::Hello,std::move(request)});
}
void MainWindow::openTrusted(const QString &path,const QString &initMarkerSeal) {
    firstCommitRemotePending_.reset();
    retireOrderedCherryReceipt();
    if(structurePanel_||structurePending_)retireRepositoryStructure(true);
    for(auto *receipt:findChildren<QDialog*>("privateIndexRetainedReadback"))receipt->close();
    // The retained archive read belongs to the now-offline repository.
    // Reject only its exact dialog; normal exec cleanup retires its sink.
    for(auto *review:findChildren<QDialog*>("archiveOriginReview",Qt::FindDirectChildrenOnly))review->reject();
    unbornGuideAutoPending_=!hasRepo_||path!=authorizedPath_||pages_->currentWidget()==unbornGuidePage_;unbornGuideObserved_=false;unbornGuideShownSnapshot_.clear();
    clearComponentIntegrityReports();componentModules_.reset();componentModulePath_.clear();
    unbornStageAuditedHook_=false;ordinaryIgnoreAuditedHook_=false;
    ordinaryUnstageLinesReview_.Clear();ordinaryUnstageLinesBackup_.Clear();ordinaryUnstageLinesConfirmed_=false;
    ordinaryUnstageReview_.Clear();ordinaryUnstageBackup_.Clear();ordinaryUnstageConfirmed_=false;
    ordinaryConflictIndexReview_.Clear();ordinaryConflictIndexBackup_.Clear();ordinaryManualConflictReview_.Clear();
    ordinaryRestoreReview_.Clear();ordinaryRestoreBackup_.Clear();ordinaryRestoreConfirmed_=false;
    ordinaryFileDeleteReview_.Clear();ordinaryFileDeleteBackup_.Clear();ordinaryCleanReview_.Clear();ordinaryCleanBackup_.Clear();
    ordinaryUntrackReview_.Clear();ordinaryUntrackBackup_.Clear();ordinaryUntrackConfirmed_=false;ordinaryStageIntent_.reset();
    ordinaryStagePublicationReview_.reset();ordinaryStagePublicationConfirmed_=false;
    ordinaryFileInput_.Clear();ordinaryMoveResume_.reset();ordinaryStashOid_.clear();ordinaryApplySelected_=false;
    ignoreEditorState_.Clear();ignoreEditorDraft_.Clear();fileOperationState_.Clear();fileOperationOriginal_.Clear();recoveryLabSnapshot_.Clear();recoveryAutoPending_=false;recoveryPendingOp_=gitdock::v1::RECOVERY_LAB_OPERATION_UNSPECIFIED;
    replaySelection_.reset();rememberedSearch_.reset();if(path!=authorizedPath_){commitMessageDraft_.clear();mergeMessageDraft_.clear();mergeMessageTree_.clear();mergeMessageLeft_.clear();mergeMessageRight_.clear();}
    hasRepo_=false;listedDetailOid_.clear();more_=false;offset_=0;indexId_=0;indexScope_.clear();repo_.Clear();model_.setBranchLabels({});model_.clear();clearDetail();clearStaged();stagedFilter_->clear();branches_->clear();
    setHeaderIdentity(repoName_,tr("正在打开…"));setHeaderIdentity(branchName_,QStringLiteral("—"));
    pages_->setCurrentWidget(recentPage_);
    authorizedPath_=path;
    gitdock::v1::Request r;
    if(initMarkerSeal.isEmpty()){auto *o=r.mutable_open();o->set_directory(utf8(path));o->set_trusted(true);}
    else{auto *o=r.mutable_init_existing_open();o->set_directory(utf8(path));o->set_marker_snapshot_id(utf8(initMarkerSeal));o->set_trusted(true);}
    queue({Kind::Open,std::move(r)});
}
// The visible job retains its original typed selector for all existing
// validation. Only an explicitly opted-in phase is wrapped on the wire;
// unwrap only its matching type and never fall back to a generic response.
static bool wrapAuditedUnborn(const gitdock::v1::Request &original,gitdock::v1::Request &wire){
    using R=gitdock::v1::Request;auto *q=wire.mutable_audited_unborn_operation();q->set_explicitly_preserve_fixed_commit_msg(true);
    switch(original.action_case()){
    case R::kUnbornStagePreview:*q->mutable_stage_preview()=original.unborn_stage_preview();break;
    case R::kUnbornUnstagePreview:*q->mutable_unstage_preview()=original.unborn_unstage_preview();break;
    case R::kUnbornStageReview:*q->mutable_stage_review()=original.unborn_stage_review();break;
    case R::kUnbornUnstageReview:*q->mutable_unstage_review()=original.unborn_unstage_review();break;
    case R::kUnbornSharedRuleReview:*q->mutable_shared_rule_review()=original.unborn_shared_rule_review();break;
    case R::kUnbornStageBackup:*q->mutable_stage_backup()=original.unborn_stage_backup();break;
    case R::kUnbornUnstageBackup:*q->mutable_unstage_backup()=original.unborn_unstage_backup();break;
    case R::kUnbornStageConfirm:*q->mutable_stage_confirm()=original.unborn_stage_confirm();break;
    case R::kUnbornUnstageConfirm:*q->mutable_unstage_confirm()=original.unborn_unstage_confirm();break;
    case R::kUnbornStageStatus:*q->mutable_stage_status()=original.unborn_stage_status();break;
    case R::kUnbornUnstageStatus:*q->mutable_unstage_status()=original.unborn_unstage_status();break;
    case R::kOrdinaryIgnoreCreatePrepare:*q->mutable_ignore_prepare()=original.ordinary_ignore_create_prepare();break;
    case R::kOrdinaryIgnoreCreateConfirm:*q->mutable_ignore_confirm()=original.ordinary_ignore_create_confirm();break;
    default:return false;
    }return true;
}
static bool unwrapAuditedUnborn(const gitdock::v1::Request &original,const gitdock::v1::Response &wire,gitdock::v1::Response &out){
    using R=gitdock::v1::Request;if(!wire.has_audited_unborn_operation())return false;const auto &r=wire.audited_unborn_operation();if(!r.presence_only_profile())return false;
    switch(original.action_case()){
    case R::kUnbornStagePreview:if(!r.has_stage_preview())return false;*out.mutable_unborn_stage_preview()=r.stage_preview();break;
    case R::kUnbornUnstagePreview:if(!r.has_unstage_preview())return false;*out.mutable_unborn_unstage_preview()=r.unstage_preview();break;
    case R::kUnbornStageReview:if(!r.has_stage_review())return false;*out.mutable_unborn_stage_review()=r.stage_review();break;
    case R::kUnbornUnstageReview:if(!r.has_unstage_review())return false;*out.mutable_unborn_unstage_review()=r.unstage_review();break;
    case R::kUnbornSharedRuleReview:if(!r.has_shared_rule_review())return false;*out.mutable_unborn_shared_rule_review()=r.shared_rule_review();break;
    case R::kUnbornStageBackup:if(!r.has_stage_backup())return false;*out.mutable_unborn_stage_backup()=r.stage_backup();break;
    case R::kUnbornUnstageBackup:if(!r.has_unstage_backup())return false;*out.mutable_unborn_unstage_backup()=r.unstage_backup();break;
    case R::kUnbornStageConfirm:if(!r.has_stage_confirm())return false;*out.mutable_unborn_stage_confirm()=r.stage_confirm();break;
    case R::kUnbornUnstageConfirm:if(!r.has_unstage_confirm())return false;*out.mutable_unborn_unstage_confirm()=r.unstage_confirm();break;
    case R::kUnbornStageStatus:if(!r.has_stage_status())return false;*out.mutable_unborn_stage_status()=r.stage_status();break;
    case R::kUnbornUnstageStatus:if(!r.has_unstage_status())return false;*out.mutable_unborn_unstage_status()=r.unstage_status();break;
    case R::kOrdinaryIgnoreCreatePrepare:if(!r.has_ignore_prepare())return false;*out.mutable_ordinary_ignore_create_prepare()=r.ignore_prepare();break;
    case R::kOrdinaryIgnoreCreateConfirm:if(!r.has_ignore_confirm())return false;*out.mutable_ordinary_ignore_create_confirm()=r.ignore_confirm();break;
    default:return false;
    }return true;
}
void MainWindow::queue(Job job) {
    if(job.kind==Kind::MaintenancePrunePacked&&job.request.maintenance_prune_packed().bind_observation())job.maintenancePruneNavigation=maintenancePruneNavigation_;
    const auto gen=++generation_;job.request.set_generation(gen);
    using R=gitdock::v1::Request;switch(job.request.action_case()){
    case R::kUnbornStagePreview:case R::kUnbornUnstagePreview:case R::kUnbornStageReview:case R::kUnbornUnstageReview:case R::kUnbornSharedRuleReview:case R::kUnbornStageBackup:case R::kUnbornUnstageBackup:case R::kUnbornStageConfirm:case R::kUnbornUnstageConfirm:case R::kUnbornStageStatus:case R::kUnbornUnstageStatus:job.auditedHookPresence=unbornStageAuditedHook_;break;
    case R::kOrdinaryIgnoreCreatePrepare:case R::kOrdinaryIgnoreCreateConfirm:job.auditedHookPresence=ordinaryIgnoreAuditedHook_;break;
    default:break;
    }
    if(active_) {pending_=std::move(job);cancelActive();}
    else dispatch(std::move(job));
    updateControls();
}
void MainWindow::dispatch(Job job) {
    if(job.kind==Kind::MigrationBridge&&job.request.has_migration_bridge()&&job.request.migration_bridge().kind()==gitdock::v1::MIGRATION_BRIDGE_KIND_CVS){
        // The form authorized this exact history presentation after its page
        // selection. Never rebind a queued older choice to a newer view.
        if(!migrationCvsImportPresentationCurrent(job)){setStatus(tr("原 CVS 选择已失效；未启动预检"));return;}
        job.migrationCvsImportSelection->presentationEpoch=migrationCvsImportPresentationEpoch_;
    }
    job.request.set_request_id(++id_);
    if(job.kind==Kind::CherryPickPreview&&job.request.has_cherry_pick_preview()&&job.request.cherry_pick_preview().explicitly_preview_ordered_pair()&&hasRepo_){
        // A newly dispatched, separately authorized preview replaces the
        // previous session receipt. Merely viewing a receipt never queues.
        orderedCherryReceipt_=OrderedCherryReceipt{job.request,repo_.repo_id(),OrderedCherryReceiptState::Running,{}};
    }
    active_=std::move(job);cancelSent_=false;
    auto wire=active_->request;if(active_->auditedHookPresence&&!wrapAuditedUnborn(active_->request,wire)){offline(tr("固定钩子保留请求不一致；未执行。"));return;}
    if(!core_.send(wire)) {offline(tr("无法向核心提交查询；请重新打开仓库。"));return;}
    setStatus(active_->kind==Kind::Index ? tr("正在建立私有历史索引，可取消…") : tr("正在查询…"));
    if(sparseIndexJob(*active_))active_->sparseIndexStatusEpoch=sparseIndexStatusEpoch_;
}
void MainWindow::cancelActive() {
    if(!active_ || cancelSent_) return;
    gitdock::v1::Request r;r.set_request_id(++id_);r.set_generation(generation_);
    r.mutable_cancel()->set_target_request_id(active_->request.request_id());
    cancelSent_=true;
    const bool ordered=active_->kind==Kind::CherryPickPreview&&active_->request.has_cherry_pick_preview()&&active_->request.cherry_pick_preview().explicitly_preview_ordered_pair();
    if(ordered&&orderedCherryReceiptScope()&&orderedCherryReceipt_->request.SerializeAsString()==active_->request.SerializeAsString()){
        orderedCherryReceipt_->cancelRequest=r.request_id();orderedCherryReceipt_->cancelGeneration=r.generation();
        // The toolbar advances generation before requesting cancellation.
        // That retires implicit presentation, but not its unchanged view's
        // ownership of the exact cancellation/terminal status.
        if(!orderedCherryViewScope(active_->request))orderedCherryReceipt_->implicitRetired=true;
    }
    const bool sparse=sparseIndexJob(*active_);
    if(sparse){active_->sparseIndexCancelId=r.request_id();active_->sparseIndexCancelGeneration=r.generation();}
    const bool ownStatus=(!ordered||orderedCherryStatusOwned(active_->request,true))&&
        (!sparse||(!pending_&&sparseIndexViewOwns(*active_)&&sparseIndexStatusOwns(*active_)&&r.generation()==active_->request.generation()+1));
    if(!core_.send(r)) offline(tr("无法发送取消请求；请重新打开仓库。"));
    else if(ownStatus){setStatus(tr("取消已请求，等待核心确认…"));if(sparse&&active_)active_->sparseIndexStatusEpoch=sparseIndexStatusEpoch_;}
    if(ordered)updateOrderedCherryReceipt();
}
void MainWindow::retireScopedReadReceipt(quint64 requestId) {
    if(active_||requestId==0)return;
    gitdock::v1::Request r;r.set_request_id(++id_);r.set_generation(generation_);
    r.mutable_cancel()->set_target_request_id(requestId);
    if(!core_.send(r))offline(tr("无法取消所选只读核验；请重新打开仓库。"));
}
// Only display a retained staging name if it is the exact generated sibling
// of the immutable selected parent and core independently rechecked identity.
static bool verifiedRestoreStage(const gitdock::v1::DurableRestoreTargetQuery &q,const gitdock::v1::DurableRestoreTargetResult &r){
    const auto path=QString::fromStdString(r.staging_path());
    const auto name=QFileInfo(path).fileName();
    return r.staging_identity_verified()&&!r.destination_created()&&!r.destination_verified()&&
        QRegularExpression(QStringLiteral("^\\.gitdock-restore-[0-9a-f]{32}$")).match(name).hasMatch()&&
        QDir(QString::fromStdString(q.target_parent())).filePath(name)==path;
}
static bool validRestorePartialPhase(const gitdock::v1::DurableRestoreTargetResult &r){
    using namespace gitdock::v1;
    return r.failure_phase()>=DURABLE_RESTORE_FAILURE_PHASE_STAGING_IDENTITY&&r.failure_phase()<=DURABLE_RESTORE_FAILURE_PHASE_PUBLICATION;
}
static bool exactRestoreFailurePath(const gitdock::v1::DurableRestoreTargetResult &r){
    using namespace gitdock::v1;
    if(r.failure_relative_path().empty())return true;
    if(r.failure_phase()!=DURABLE_RESTORE_FAILURE_PHASE_COPIED_CATALOG&&r.failure_phase()!=DURABLE_RESTORE_FAILURE_PHASE_STAGING_READBACK)return false;
    const auto path=QString::fromStdString(r.failure_relative_path());
    if(path.size()>512)return false;
    for(const auto &part:path.split('/'))if(part.size()>120||part=="."||part==".."||!QRegularExpression("^[A-Za-z0-9._-]+$").match(part).hasMatch())return false;
    return true;
}
void MainWindow::result(const gitdock::v1::Response &wire) {
    gitdock::v1::Response normalized;const gitdock::v1::Response *view=&wire;
    const bool retiredSparseWire=active_&&sparseIndexJob(*active_)&&
        (cancelSent_||wire.generation()!=active_->request.generation()||wire.generation()!=generation_||!sparseIndexViewOwns(*active_)||!sparseIndexStatusOwns(*active_));
    if(!retiredSparseWire&&active_&&wire.request_id()==active_->request.request_id()&&!wire.has_cancel()&&!wire.has_failure()){
        if(active_->auditedHookPresence){normalized=wire;if(!unwrapAuditedUnborn(active_->request,wire,normalized)){offline(tr("固定钩子保留回应不一致；请核对实际结果，不重试。"));return;}view=&normalized;}
        else if(wire.has_audited_unborn_operation()){offline(tr("未请求的固定钩子保留回应；未核验结果。"));return;}
    }
    const auto &r=*view;
    if(r.has_cancel()) {
        if(active_ && r.cancel().target_request_id()==active_->request.request_id() && r.cancel().accepted()&&
           (active_->kind!=Kind::AdvancedLog||advancedLogCancelAckMayUpdateStatus(r))&&
           (active_->kind!=Kind::ConnectionSecurity||active_->request.connection_security().kind()!=4||browserDiagnosticCancelAckMayUpdateStatus(r))&&
           (!sparseIndexJob(*active_)||sparseIndexCancelAckMayUpdateStatus(r))){
            const bool ordered=active_->kind==Kind::CherryPickPreview&&active_->request.has_cherry_pick_preview()&&active_->request.cherry_pick_preview().explicitly_preview_ordered_pair();
            if(!ordered||(cancelSent_&&r.request_id()==id_&&r.generation()==generation_&&orderedCherryReceiptScope()&&orderedCherryReceipt_->cancelRequest==r.request_id()&&
                orderedCherryReceipt_->cancelGeneration==r.generation()&&orderedCherryStatusOwned(active_->request,true)))
                {setStatus(tr("核心已受理取消；等待查询进程退出…"));
                if(sparseIndexJob(*active_))active_->sparseIndexStatusEpoch=sparseIndexStatusEpoch_;}
        }
        return;
    }
    if(!active_ || r.request_id()!=active_->request.request_id()) return;
    const auto finished=std::move(*active_);
    const bool cancellationRequested=cancelSent_;
    const auto kind=finished.kind;active_.reset();cancelSent_=false;
    const auto &completedRequest=finished.request;
    const bool explicitMutation=
        (kind==Kind::OrdinaryFileDeleteBackup&&completedRequest.ordinary_file_delete_backup().explicitly_create_backup())||
        (kind==Kind::OrdinaryMoveBackup&&completedRequest.ordinary_move_backup().explicitly_create_backup())||
        (kind==Kind::OrdinaryFileDeleteCancel&&completedRequest.ordinary_file_delete_cancel().explicitly_cancel())||
        (kind==Kind::OrdinaryCleanBackup&&completedRequest.ordinary_clean_backup().explicitly_create_backup())||
        (kind==Kind::OrdinaryCleanCancel&&completedRequest.ordinary_clean_cancel().explicitly_cancel())||
        (kind==Kind::DurableRestoreTarget&&completedRequest.durable_restore_target().execute()&&completedRequest.durable_restore_target().explicitly_selected())||
        (kind==Kind::StorageStaticExport&&completedRequest.storage_static_export().explicitly_publish_local())||
        (kind==Kind::StorageStreamPublish&&completedRequest.storage_stream_publish().explicitly_publish_local())||
        (kind==Kind::StoragePackPublish&&completedRequest.storage_pack_publish().explicitly_publish_local())||
        (kind==Kind::PatchInput&&completedRequest.patch_input().explicitly_publish_split())||
        (kind==Kind::DurableBackupExport&&completedRequest.durable_backup_export().explicitly_selected())||
        (kind==Kind::OrdinaryUntrackBackup&&completedRequest.ordinary_untrack_backup().explicitly_create_backup())||
        (kind==Kind::OrdinaryUntrackConfirm&&completedRequest.ordinary_untrack_confirm().explicitly_confirmed())||
        (kind==Kind::RebaseAbortDraftBackup&&completedRequest.rebase_abort_draft_backup().explicitly_create_backup())||
        (kind==Kind::OrdinaryConflictIndexBackup&&completedRequest.ordinary_conflict_index_backup().explicitly_create_backup())||
        (kind==Kind::OrdinaryManualConflictBackup&&completedRequest.ordinary_manual_conflict_backup().explicitly_create_backup())||
        (kind==Kind::OrdinaryManualConflictConfirm&&completedRequest.ordinary_manual_conflict_confirm().explicitly_confirmed()&&completedRequest.ordinary_manual_conflict_confirm().explicitly_recheck_selected()&&completedRequest.ordinary_manual_conflict_confirm().explicitly_publish_new_blob())||
        (kind==Kind::OrdinaryConflictIndexConfirm&&completedRequest.ordinary_conflict_index_confirm().explicitly_confirmed()&&completedRequest.ordinary_conflict_index_confirm().explicitly_recheck_selected())||
        (kind==Kind::OrdinaryRestoreBackup&&completedRequest.ordinary_restore_backup().explicitly_create_backup()&&completedRequest.ordinary_restore_backup().explicitly_recheck_selected())||
        (kind==Kind::OrdinaryRestoreConfirm&&completedRequest.ordinary_restore_confirm().explicitly_confirmed()&&completedRequest.ordinary_restore_confirm().explicitly_recheck_selected())||
        (kind==Kind::OrdinaryUnstageBackup&&completedRequest.ordinary_unstage_backup().explicitly_create_backup()&&completedRequest.ordinary_unstage_backup().explicitly_recheck_selected())||
        (kind==Kind::OrdinaryUnstageConfirm&&completedRequest.ordinary_unstage_confirm().explicitly_confirmed()&&completedRequest.ordinary_unstage_confirm().explicitly_recheck_selected())||
        (kind==Kind::OrdinaryUnstageLinesBackup&&completedRequest.ordinary_unstage_lines_backup().explicitly_create_backup()&&completedRequest.ordinary_unstage_lines_backup().explicitly_recheck_selected())||
        (kind==Kind::OrdinaryUnstageLinesConfirm&&completedRequest.ordinary_unstage_lines_confirm().explicitly_confirmed()&&completedRequest.ordinary_unstage_lines_confirm().explicitly_recheck_selected())||
        (kind==Kind::OrdinaryCleanBackup&&completedRequest.ordinary_clean_backup().explicitly_create_backup())||
        (kind==Kind::OrdinaryCleanCancel&&completedRequest.ordinary_clean_cancel().explicitly_cancel())||
        (kind==Kind::UnbornStageBackup&&completedRequest.unborn_stage_backup().explicitly_create_backup()&&completedRequest.unborn_stage_backup().explicitly_recheck_selected())||
        (kind==Kind::UnbornUnstageBackup&&completedRequest.unborn_unstage_backup().explicitly_create_backup()&&completedRequest.unborn_unstage_backup().explicitly_recheck_selected())||
        (kind==Kind::UnbornStageConfirm&&completedRequest.unborn_stage_confirm().explicitly_confirmed()&&completedRequest.unborn_stage_confirm().explicitly_recheck_selected())||
        (kind==Kind::UnbornUnstageConfirm&&completedRequest.unborn_unstage_confirm().explicitly_confirmed()&&completedRequest.unborn_unstage_confirm().explicitly_recheck_selected())||
        (kind==Kind::OrdinaryStagePublicationBackup&&completedRequest.ordinary_stage_publication_backup().explicitly_create_backup()&&completedRequest.ordinary_stage_publication_backup().explicitly_recheck_selected())||
        (kind==Kind::OrdinaryStagePublicationConfirm&&completedRequest.ordinary_stage_publication_confirm().explicitly_confirmed()&&completedRequest.ordinary_stage_publication_confirm().explicitly_recheck_selected())||
        (kind==Kind::OrdinaryRenameBackup&&completedRequest.ordinary_rename_backup().explicitly_selected())||
        (kind==Kind::OrdinaryRenamePrepare&&completedRequest.ordinary_rename_prepare().explicit_backup_and_vault()&&completedRequest.ordinary_rename_prepare().ref_only())||
        (kind==Kind::OrdinaryRenameConfirm&&completedRequest.ordinary_rename_confirm().explicitly_confirmed())||
        (kind==Kind::OrdinaryDeleteBackup&&completedRequest.ordinary_delete_backup().explicitly_selected()&&completedRequest.ordinary_delete_backup().local_only())||
        (kind==Kind::OrdinaryDeletePrepare&&completedRequest.ordinary_delete_prepare().explicit_backup_and_vault()&&completedRequest.ordinary_delete_prepare().local_only())||
        (kind==Kind::OrdinaryDeleteConfirm&&completedRequest.ordinary_delete_confirm().explicitly_confirmed()&&completedRequest.ordinary_delete_confirm().local_only())||
        (kind==Kind::OrdinaryIgnoreCreatePrepare&&completedRequest.ordinary_ignore_create_prepare().explicitly_approve_vault()&&completedRequest.ordinary_ignore_create_prepare().missing_shared_only())||
        (kind==Kind::OrdinaryIgnoreCreateConfirm&&completedRequest.ordinary_ignore_create_confirm().explicitly_confirmed()&&completedRequest.ordinary_ignore_create_confirm().missing_shared_only())||
        (kind==Kind::OrdinarySameTipSwitchBackup&&completedRequest.ordinary_same_tip_switch_backup().explicitly_selected()&&completedRequest.ordinary_same_tip_switch_backup().same_tip_only())||
        (kind==Kind::OrdinaryTagDetachPrepare&&completedRequest.ordinary_tag_detach_prepare().explicit_backup_and_vault()&&completedRequest.ordinary_tag_detach_prepare().explicitly_same_commit_detach())||
        (kind==Kind::OrdinaryTagDetachConfirm&&completedRequest.ordinary_tag_detach_confirm().explicitly_confirmed()&&completedRequest.ordinary_tag_detach_confirm().explicitly_same_commit_detach())||
        (kind==Kind::OrdinarySameTipSwitchPrepare&&completedRequest.ordinary_same_tip_switch_prepare().explicit_backup_and_vault()&&completedRequest.ordinary_same_tip_switch_prepare().same_tip_only())||
        (kind==Kind::OrdinarySameTipSwitchConfirm&&completedRequest.ordinary_same_tip_switch_confirm().explicitly_confirmed()&&completedRequest.ordinary_same_tip_switch_confirm().same_tip_only())||
        (kind==Kind::OrdinaryDetachedBackup&&completedRequest.ordinary_detached_backup().explicitly_selected())||
        (kind==Kind::OrdinaryDetachedPrepare&&completedRequest.ordinary_detached_prepare().explicit_backup_and_vault()&&completedRequest.ordinary_detached_prepare().attach_only())||
        (kind==Kind::OrdinaryDetachedConfirm&&completedRequest.ordinary_detached_confirm().explicitly_confirmed())||
        (kind==Kind::OrdinaryBranchPrepare&&completedRequest.ordinary_branch_prepare().explicit_backup_and_vault()&&completedRequest.ordinary_branch_prepare().create_only())||
        (kind==Kind::OrdinaryBranchConfirm&&completedRequest.ordinary_branch_confirm().explicitly_confirmed())||
        (kind==Kind::OrdinaryLightweightTagPrepare&&completedRequest.ordinary_lightweight_tag_prepare().explicit_backup_and_vault()&&completedRequest.ordinary_lightweight_tag_prepare().create_only())||
        (kind==Kind::OrdinaryLightweightTagConfirm&&completedRequest.ordinary_lightweight_tag_confirm().explicitly_confirmed())||
        (kind==Kind::OrdinaryNotePrepare&&completedRequest.ordinary_note_prepare().explicitly_first_default_note()&&completedRequest.ordinary_note_prepare().explicit_backup_and_vault())||
        (kind==Kind::OrdinaryNoteConfirm&&completedRequest.ordinary_note_confirm().explicitly_confirmed())||
        (kind==Kind::OrdinaryAnnotatedTagPrepare&&completedRequest.ordinary_annotated_tag_prepare().explicitly_first_unsigned_annotated_tag()&&completedRequest.ordinary_annotated_tag_prepare().explicit_backup_and_vault())||
        (kind==Kind::OrdinaryAnnotatedTagConfirm&&completedRequest.ordinary_annotated_tag_confirm().explicitly_confirmed())||
        (kind==Kind::OrdinaryHistoricalBranchPrepare&&completedRequest.ordinary_historical_branch_prepare().explicitly_selected_reflog()&&completedRequest.ordinary_historical_branch_prepare().explicit_backup_and_vault())||
        (kind==Kind::OrdinaryHistoricalBranchConfirm&&completedRequest.ordinary_historical_branch_confirm().explicitly_confirmed())||

        (kind==Kind::LiveFetchPublishPrepare&&completedRequest.live_fetch_publish_prepare().explicitly_review())||
        (kind==Kind::ControlledImportPrepare&&completedRequest.controlled_import_prepare().explicitly_review()&&completedRequest.controlled_import_prepare().explicitly_approve_vault())||
        (kind==Kind::ControlledImportConfirm&&completedRequest.controlled_import_confirm().explicitly_confirmed())||
        (kind==Kind::OrdinaryReceiverImportPrepare&&completedRequest.ordinary_receiver_import_prepare().explicitly_review()&&completedRequest.ordinary_receiver_import_prepare().explicitly_approve_vault())||
        (kind==Kind::OrdinaryReceiverImportConfirm&&completedRequest.ordinary_receiver_import_confirm().explicitly_confirmed())||
        (kind==Kind::OrdinaryLocalPublishPrepare&&completedRequest.ordinary_local_publish_prepare().explicitly_review()&&completedRequest.ordinary_local_publish_prepare().explicitly_approve_vault())||
        (kind==Kind::OrdinaryLocalPublishConfirm&&completedRequest.ordinary_local_publish_confirm().explicitly_confirmed())||
        (kind==Kind::OrdinaryTrackingPrepare&&completedRequest.ordinary_tracking_prepare().explicitly_review()&&completedRequest.ordinary_tracking_prepare().explicitly_approve_vault())||
        (kind==Kind::OrdinaryTrackingConfirm&&completedRequest.ordinary_tracking_confirm().explicitly_confirmed())||
        (kind==Kind::LiveFetchPublishConfirm&&completedRequest.live_fetch_publish_confirm().explicitly_confirmed());
    const bool requestBound=r.generation()==completedRequest.generation();
    // A cancel can be requested without changing generation, for example
    // the explicit Stop action. Its durable receipt is observable but must
    // never flow through the normal challenge/next-action UI.
    const bool current=requestBound&&!(cancellationRequested&&explicitMutation)&&
        (r.generation()==generation_||(kind==Kind::OpenRelatedWorktree&&r.has_repository()));
    if(firstCommitRemotePending_&&(!current||cancellationRequested||pending_||
        finished.request.request_id()!=firstCommitRemotePending_->request||finished.request.generation()!=firstCommitRemotePending_->generation||
        firstCommitRemotePending_->navigation!=firstCommitRemoteNavigation_||
        (firstCommitRemotePending_->history?kind!=Kind::History:kind!=Kind::Open)))
        firstCommitRemotePending_.reset();
    if(kind==Kind::AdvancedLog)recordAdvancedLog(finished,r);
    const bool orderedTerminal=kind==Kind::CherryPickPreview&&completedRequest.has_cherry_pick_preview()&&completedRequest.cherry_pick_preview().explicitly_preview_ordered_pair();
    if(orderedTerminal)completeOrderedCherryReceipt(completedRequest,r);

    // A request to cancel/navigate is not a rollback. The core preserves
    // terminal results for explicit mutations, even after cancellation.
    // Never feed those old responses into current view state or reuse a
    // prior plan; display a detached, non-actionable receipt instead.
    QString staleMutationNotice;
    if(!current){
        if(finished.storageWorkbench&&requestBound&&!pending_&&
           ((r.has_storage_pack()&&r.storage_pack().export_plan_id().size()==32)||(r.has_storage_index()&&r.storage_index().export_plan_id().size()==32)))
            retireScopedReadReceipt(r.request_id());
        const auto &q=finished.request;
        const bool boundGeneration=requestBound;
        const auto uncertain=tr("原操作已结束，但实际写入状态未完整核验。请检查原目标和持久收据，不要自动重试。");
        // A matched handler owns this response even if a modal changes state.
        // Keep independent guarded blocks: MSVC C1061 rejects the unbounded else-if chain.
        bool staleMatched=false;
        if(kind==Kind::StorageStaticExport&&q.storage_static_export().explicitly_publish_local()){staleMatched=true;
            const auto &input=q.storage_static_export();staleMutationNotice=uncertain+tr("\n本机静态元数据目标：%1").arg(visiblePath(qs(input.destination_path())));
            if(boundGeneration&&r.has_storage_static_export()){const auto &v=r.storage_static_export();
                if(v.tree_id()==input.tree_id()&&v.export_plan_id()==input.export_plan_id()&&v.destination_created()&&v.published_verified()&&v.source_snapshot_rechecked()&&v.zip_bytes()==input.expected_zip_bytes()&&v.zip_sha256()==input.expected_zip_sha256()&&v.zip_bytes()>0&&v.zip_bytes()<=64*1024&&QRegularExpression("^[0-9a-f]{64}$").match(qs(v.zip_sha256())).hasMatch())
                    staleMutationNotice=tr("原本机静态元数据 ZIP 已实际发布并读回；不会重放。\n目标：%1").arg(visiblePath(qs(input.destination_path())));
            }
        }
        if(!staleMatched&&(kind==Kind::StorageStreamPublish&&q.storage_stream_publish().explicitly_publish_local())){staleMatched=true;
            const auto &input=q.storage_stream_publish();staleMutationNotice=uncertain+tr("\n原历史流目标：%1；不得作为已核验迁移源。").arg(visiblePath(qs(input.destination_path())));
            if(boundGeneration&&r.has_failure()&&r.failure().code()==gitdock::v1::CANCELED)staleMutationNotice=tr("历史流输出已在公布前取消；不完整候选不得作为有效迁移源。不会重放。");
            if(boundGeneration&&r.has_storage_stream_publish()){const auto &v=r.storage_stream_publish();if(v.tree_id()==input.tree_id()&&v.export_plan_id()==input.export_plan_id()&&v.destination_created()&&v.published_verified()&&v.source_snapshot_rechecked()&&v.sha256()==input.expected_sha256()&&v.bytes()==input.expected_bytes()&&v.bytes()>0&&v.bytes()<=384*1024)
                staleMutationNotice=tr("原本机历史流已读回核验；不会重放。\n目标：%1").arg(visiblePath(qs(input.destination_path())));}
        }
        if(!staleMatched&&(kind==Kind::StoragePackPublish&&q.storage_pack_publish().explicitly_publish_local())){staleMatched=true;
            const auto &input=q.storage_pack_publish();staleMutationNotice=uncertain+tr("\n原本机包输出目录：%1").arg(visiblePath(qs(input.destination_directory())));
            if(boundGeneration&&r.has_storage_pack_publish()&&exactStoragePackReceipt(r.storage_pack_publish(),input))staleMutationNotice=tr("原本机对象包输出已独立读回核验；不会重放。\n目标：%1").arg(visiblePath(qs(input.destination_directory())));
        }
        if(!staleMatched&&(kind==Kind::PatchInput&&q.patch_input().explicitly_publish_split())){staleMatched=true;
            const auto &input=q.patch_input();staleMutationNotice=uncertain+tr("\n原拆分邮件另存目录：%1").arg(visiblePath(qs(input.destination_directory())));
            if(boundGeneration&&r.has_patch_input()&&exactSplitPublication(r.patch_input(),input))staleMutationNotice=splitPublicationSummary(r.patch_input().split_publication())+tr("\n原另存目录：%1；不会重放。").arg(visiblePath(qs(input.destination_directory())));
        }
        if(!staleMatched&&kind==Kind::OrdinaryMoveBackup){staleMatched=true;staleMutationNotice=uncertain+tr("\n原私有移动备份，请核对保管目录；没有源移动。");}
        if(!staleMatched&&(kind==Kind::OrdinaryFileDeleteBackup&&q.ordinary_file_delete_backup().explicitly_create_backup())){staleMatched=true;
            const auto &input=q.ordinary_file_delete_backup();ordinaryFileDeleteReview_.Clear();ordinaryFileDeleteBackup_.Clear();
            staleMutationNotice=uncertain+tr("\n原文件删除预演备份目录：%1").arg(visiblePath(qs(input.vault_directory())));
            if(boundGeneration&&r.has_ordinary_file_delete_backup()){
                const auto &v=r.ordinary_file_delete_backup();if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.vault_directory()==input.vault_directory()&&v.independently_verified()&&v.private_delete_verified())
                    staleMutationNotice=tr("原文件删除预演备份已独立核验并保留；真实工作文件未删除。\n备份目录：%1").arg(visiblePath(qs(input.vault_directory())));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryFileDeleteCancel&&q.ordinary_file_delete_cancel().explicitly_cancel())){staleMatched=true;
            ordinaryFileDeleteReview_.Clear();ordinaryFileDeleteBackup_.Clear();staleMutationNotice=tr("原删除预演已取消；没有真实删除入口，请核查所选备份目录。");
        }
        if(!staleMatched&&(kind==Kind::OrdinaryCleanBackup&&q.ordinary_clean_backup().explicitly_create_backup())){staleMatched=true;
            const auto &input=q.ordinary_clean_backup();ordinaryCleanReview_.Clear();ordinaryCleanBackup_.Clear();
            staleMutationNotice=uncertain+tr("\n原清理备份目录：%1").arg(visiblePath(qs(input.vault_directory())));
            if(boundGeneration&&r.has_ordinary_clean_backup()){
                const auto &v=r.ordinary_clean_backup();if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.vault_directory()==input.vault_directory()&&v.independently_verified())
                    staleMutationNotice=tr("原清理备份已独立核验并保留；未删除任何路径。\n备份目录：%1").arg(visiblePath(qs(input.vault_directory())));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryCleanCancel&&q.ordinary_clean_cancel().explicitly_cancel())){staleMatched=true;
            ordinaryCleanReview_.Clear();ordinaryCleanBackup_.Clear();staleMutationNotice=tr("原清理复核已取消，没有删除入口；核查所选持久备份目录。");
        }
        if(!staleMatched&&(kind==Kind::DurableRestoreTarget&&q.durable_restore_target().execute()&&q.durable_restore_target().explicitly_selected())){staleMatched=true;
            const auto &input=q.durable_restore_target();const auto target=QDir(qs(input.target_parent())).filePath(qs(input.target_leaf()));
            staleMutationNotice=uncertain+tr("\n原恢复目标：%1").arg(visiblePath(target));
            if(boundGeneration&&r.has_durable_restore_target()){
                const auto &v=r.durable_restore_target();
                if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.lease()==input.expected_lease()&&qs(v.target_path())==target){
                    if(v.status()=="published_verified"&&v.destination_created()&&v.destination_verified()&&v.archive_unchanged()&&v.logical_verified()&&v.raw_index_verified())
                        staleMutationNotice=tr("原恢复任务已经实际创建全新目录，并完成独立回读。\n目标：%1").arg(visiblePath(target));
                    else if(v.status()=="partial_staging_retained"&&verifiedRestoreStage(input,v)&&validRestorePartialPhase(v)&&exactRestoreFailurePath(v))
                        staleMutationNotice=tr("原恢复未确认发布至最终目标；已复核暂存目录身份，不要自动清理或重试。\n目标：%1\n暂存目录：%2").arg(visiblePath(target),visiblePath(qs(v.staging_path())));
                    else if(v.status()=="published_unverified"&&v.destination_created())
                        staleMutationNotice=tr("原恢复目录可能已经创建，但未确认完整回读；不要覆盖或重试。\n目标：%1").arg(visiblePath(target));
                }
            }
        }
        if(!staleMatched&&(kind==Kind::DurableBackupExport&&q.durable_backup_export().explicitly_selected())){staleMatched=true;
            const auto &input=q.durable_backup_export();
            staleMutationNotice=uncertain+tr("\n原备份文件：%1").arg(visiblePath(qs(input.destination_path())));
            if(boundGeneration&&r.has_durable_backup_export()){
                const auto &v=r.durable_backup_export();
                if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.status()=="published_verified"&&v.raw_index_verified()&&v.logical_restore_verified())
                    staleMutationNotice=tr("原备份已实际发布并回读；%1。\n文件：%2").arg(v.source_match_at_readback()?tr("原源状态也已复核"):tr("原源状态最终未确认"),visiblePath(qs(input.destination_path())));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryUntrackConfirm&&q.ordinary_untrack_confirm().explicitly_confirmed())){staleMatched=true;
            const auto &input=q.ordinary_untrack_confirm();
            staleMutationNotice=uncertain+tr("\n原计划：%1").arg(QString::fromLatin1(QByteArray::fromStdString(input.plan_id()).toHex()));
            if(boundGeneration&&r.has_ordinary_untrack_confirm()){
                const auto &v=r.ordinary_untrack_confirm();
                if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.phase()==gitdock::v1::ORDINARY_UNTRACK_PHASE_COMPLETED&&v.durable_backup_verified()&&v.readback_verified()&&v.index_only()&&v.working_file_retained())
                    staleMutationNotice=tr("原停止跟踪事务已读回确认：索引更新，工作文件保留。不会重放原计划。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryUntrackBackup&&q.ordinary_untrack_backup().explicitly_create_backup())){staleMatched=true;
            const auto &input=q.ordinary_untrack_backup();
            if(ordinaryUntrackReview_.tree_id()==input.tree_id()&&ordinaryUntrackReview_.plan_id()==input.plan_id()){
                ordinaryUntrackReview_.Clear();ordinaryUntrackBackup_.Clear();ordinaryUntrackConfirmed_=false;
            }
            staleMutationNotice=uncertain+tr("\n原备份目录：%1").arg(visiblePath(qs(input.vault_directory())));
            if(boundGeneration&&r.has_ordinary_untrack_backup()){
                const auto &v=r.ordinary_untrack_backup();
                if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.vault_directory()==input.vault_directory()&&v.independently_verified())
                    staleMutationNotice=tr("原持久备份已经创建并独立核验；没有重新授权写入索引。\n目录：%1").arg(visiblePath(qs(input.vault_directory())));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryManualConflictBackup||kind==Kind::OrdinaryManualConflictConfirm)){staleMatched=true;
            staleMutationNotice=uncertain+tr("\n原手工稿确认已失效；新对象可能已存在，禁止自动重试或清理。");
            ordinaryManualConflictReview_.Clear();
        }
        if(!staleMatched&&(kind==Kind::OrdinaryConflictIndexConfirm&&q.ordinary_conflict_index_confirm().explicitly_confirmed())){staleMatched=true;
            const auto &input=q.ordinary_conflict_index_confirm();staleMutationNotice=uncertain;
            if(boundGeneration&&r.has_ordinary_conflict_index_confirm()){
                const auto &v=r.ordinary_conflict_index_confirm();
                if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.phase()==gitdock::v1::ORDINARY_CONFLICT_INDEX_COMPLETED&&v.readback_verified()&&v.durable_backup_verified()&&v.working_file_retained()&&v.index_only())
                    staleMutationNotice=tr("原索引冲突解决已实际完成并读回；工作文件保持，未继续变基。不会重放。");
            }
            ordinaryConflictIndexReview_.Clear();ordinaryConflictIndexBackup_.Clear();ordinaryManualConflictReview_.Clear();
        }
        if(!staleMatched&&(kind==Kind::RebaseAbortDraftBackup&&q.rebase_abort_draft_backup().explicitly_create_backup())){staleMatched=true;
            staleMutationNotice=uncertain+tr("\n变基草稿备份目录：%1").arg(visiblePath(qs(q.rebase_abort_draft_backup().vault_directory())));
            if(boundGeneration&&r.has_rebase_abort_draft_backup()&&r.rebase_abort_draft_backup().has_query()&&r.rebase_abort_draft_backup().query().SerializeAsString()==q.rebase_abort_draft_backup().SerializeAsString()&&r.rebase_abort_draft_backup().independently_verified()&&!r.rebase_abort_draft_backup().publication_uncertain()&&r.rebase_abort_draft_backup().source_unchanged())staleMutationNotice=tr("变基草稿已独立备份；没有执行中止。请检查所选目录。");
        }
        if(!staleMatched&&(kind==Kind::OrdinaryConflictIndexBackup&&q.ordinary_conflict_index_backup().explicitly_create_backup())){staleMatched=true;
            staleMutationNotice=uncertain;
            if(boundGeneration&&r.has_ordinary_conflict_index_backup()&&r.ordinary_conflict_index_backup().independently_verified())staleMutationNotice=tr("原冲突索引持久备份已核验；旧确认已失效，不会重放。");
            ordinaryConflictIndexReview_.Clear();ordinaryConflictIndexBackup_.Clear();ordinaryManualConflictReview_.Clear();
        }
        if(!staleMatched&&(kind==Kind::OrdinaryRestoreConfirm&&q.ordinary_restore_confirm().explicitly_confirmed())){staleMatched=true;
            const auto &input=q.ordinary_restore_confirm();
            staleMutationNotice=uncertain+tr("\n原恢复计划：%1").arg(QString::fromLatin1(QByteArray::fromStdString(input.plan_id()).toHex()));
            if(boundGeneration&&r.has_ordinary_restore_confirm()){
                const auto &v=r.ordinary_restore_confirm();
                if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.phase()==gitdock::v1::ORDINARY_RESTORE_PHASE_COMPLETED&&
                   v.durable_backup_verified()&&v.readback_verified()&&v.working_file_restored()&&v.index_unchanged())
                    staleMutationNotice=tr("原缺失文件已实际恢复并独立读回，索引保持原样；不会重放。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryRestoreBackup&&q.ordinary_restore_backup().explicitly_create_backup())){staleMatched=true;
            const auto &input=q.ordinary_restore_backup();
            if(ordinaryRestoreReview_.tree_id()==input.tree_id()&&ordinaryRestoreReview_.plan_id()==input.plan_id()){
                ordinaryConflictIndexReview_.Clear();ordinaryConflictIndexBackup_.Clear();ordinaryManualConflictReview_.Clear();
    ordinaryRestoreReview_.Clear();ordinaryRestoreBackup_.Clear();ordinaryRestoreConfirmed_=false;
            }
            staleMutationNotice=uncertain+tr("\n原备份目录：%1").arg(visiblePath(qs(input.vault_directory())));
            if(boundGeneration&&r.has_ordinary_restore_backup()){
                const auto &v=r.ordinary_restore_backup();
                if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.vault_directory()==input.vault_directory()&&v.independently_verified())
                    staleMutationNotice=tr("原缺失文件持久备份已创建并独立核验；没有重新授权文件创建。\n目录：%1").arg(visiblePath(qs(input.vault_directory())));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryUnstageConfirm&&q.ordinary_unstage_confirm().explicitly_confirmed())){staleMatched=true;
            const auto &input=q.ordinary_unstage_confirm();
            staleMutationNotice=uncertain+tr("\n原取消暂存计划：%1").arg(QString::fromLatin1(QByteArray::fromStdString(input.plan_id()).toHex()));
            if(boundGeneration&&r.has_ordinary_unstage_confirm()){
                const auto &v=r.ordinary_unstage_confirm();
                if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.phase()==gitdock::v1::ORDINARY_UNSTAGE_PHASE_COMPLETED&&v.durable_backup_verified()&&
                   v.readback_verified()&&v.working_file_retained()&&v.index_only()&&!v.verified_candidate_oid().empty())
                    staleMutationNotice=tr("原取消暂存事务已实际完成并核验；工作文件保持原样，不会重放。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryUnstageBackup&&q.ordinary_unstage_backup().explicitly_create_backup())){staleMatched=true;
            const auto &input=q.ordinary_unstage_backup();
            if(ordinaryUnstageReview_.tree_id()==input.tree_id()&&ordinaryUnstageReview_.plan_id()==input.plan_id()){
                ordinaryUnstageReview_.Clear();ordinaryUnstageBackup_.Clear();ordinaryUnstageConfirmed_=false;
            }
            staleMutationNotice=uncertain+tr("\n原备份目录：%1").arg(visiblePath(qs(input.vault_directory())));
            if(boundGeneration&&r.has_ordinary_unstage_backup()){
                const auto &v=r.ordinary_unstage_backup();
                if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.vault_directory()==input.vault_directory()&&v.independently_verified())
                    staleMutationNotice=tr("原取消暂存持久备份已创建并独立核验；没有重新授权索引写入。\n目录：%1").arg(visiblePath(qs(input.vault_directory())));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryUnstageLinesConfirm&&q.ordinary_unstage_lines_confirm().explicitly_confirmed())){staleMatched=true;
            const auto &input=q.ordinary_unstage_lines_confirm();
            staleMutationNotice=uncertain+tr("\n原选行取消暂存计划：%1").arg(QString::fromLatin1(QByteArray::fromStdString(input.plan_id()).toHex()));
            if(boundGeneration&&r.has_ordinary_unstage_lines_confirm()){
                const auto &v=r.ordinary_unstage_lines_confirm();
                if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.phase()==gitdock::v1::ORDINARY_UNSTAGE_PHASE_COMPLETED&&v.durable_backup_verified()&&
                   v.readback_verified()&&v.working_file_retained()&&v.index_only()&&!v.verified_candidate_oid().empty())
                    staleMutationNotice=tr("原选行取消暂存实际完成并核验；未选暂存行和工作文件保持原样，不会重放。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryUnstageLinesBackup&&q.ordinary_unstage_lines_backup().explicitly_create_backup())){staleMatched=true;
            const auto &input=q.ordinary_unstage_lines_backup();
            if(ordinaryUnstageLinesReview_.tree_id()==input.tree_id()&&ordinaryUnstageLinesReview_.plan_id()==input.plan_id()){
                ordinaryUnstageLinesReview_.Clear();ordinaryUnstageLinesBackup_.Clear();ordinaryUnstageLinesConfirmed_=false;
            }
            staleMutationNotice=uncertain+tr("\n原备份目录：%1").arg(visiblePath(qs(input.vault_directory())));
            if(boundGeneration&&r.has_ordinary_unstage_lines_backup()){
                const auto &v=r.ordinary_unstage_lines_backup();
                if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.vault_directory()==input.vault_directory()&&v.independently_verified())
                    staleMutationNotice=tr("原选行取消暂存持久备份已创建并独立核验；不会恢复旧确认。\n目录：%1").arg(visiblePath(qs(input.vault_directory())));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryCleanBackup&&q.ordinary_clean_backup().explicitly_create_backup())){staleMatched=true;
            const auto &input=q.ordinary_clean_backup();
            if(ordinaryCleanReview_.plan_id()==input.plan_id()){ordinaryCleanReview_.Clear();ordinaryCleanBackup_.Clear();}
            staleMutationNotice=uncertain+tr("\n原备份目录：%1").arg(visiblePath(qs(input.vault_directory())));
            if(boundGeneration&&r.has_ordinary_clean_backup()){
                const auto &v=r.ordinary_clean_backup();
                if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.vault_directory()==input.vault_directory()&&v.independently_verified())
                    staleMutationNotice=tr("原清理复核备份已独立核验；没有删除任何文件。\n目录：%1").arg(visiblePath(qs(input.vault_directory())));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryCleanCancel&&q.ordinary_clean_cancel().explicitly_cancel())){staleMatched=true;
            const auto &input=q.ordinary_clean_cancel();staleMutationNotice=tr("清理请求取消；没有删除权限，原备份状态请单独核验。");
            if(boundGeneration&&r.has_ordinary_clean_cancel()){
                const auto &v=r.ordinary_clean_cancel();
                if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.backup_retained()&&!v.execution_allowed()&&!v.cancel_relative_path().empty())
                    staleMutationNotice=tr("原清理复核已取消，持久备份与取消记录保留，没有文件删除。");
            }
        }
        if(!staleMatched&&((kind==Kind::OrdinaryStagePublicationConfirm&&q.ordinary_stage_publication_confirm().explicitly_confirmed())||(kind==Kind::UnbornStageConfirm&&q.unborn_stage_confirm().explicitly_confirmed())||(kind==Kind::UnbornUnstageConfirm&&q.unborn_unstage_confirm().explicitly_confirmed()))){staleMatched=true;
            const auto &input=kind==Kind::UnbornUnstageConfirm?q.unborn_unstage_confirm():kind==Kind::UnbornStageConfirm?q.unborn_stage_confirm():q.ordinary_stage_publication_confirm();
            staleMutationNotice=uncertain+tr("\n原暂存计划：%1").arg(QString::fromLatin1(QByteArray::fromStdString(input.plan_id()).toHex()));
            if(boundGeneration&&((kind==Kind::UnbornUnstageConfirm&&r.has_unborn_unstage_confirm())||(kind==Kind::UnbornStageConfirm&&r.has_unborn_stage_confirm())||(kind==Kind::OrdinaryStagePublicationConfirm&&r.has_ordinary_stage_publication_confirm()))){
                const auto &v=kind==Kind::UnbornUnstageConfirm?r.unborn_unstage_confirm():kind==Kind::UnbornStageConfirm?r.unborn_stage_confirm():r.ordinary_stage_publication_confirm();
                if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.phase()==gitdock::v1::ORDINARY_STAGE_PUBLICATION_PHASE_COMPLETED&&v.durable_backup_verified()&&
                   v.readback_verified()&&v.working_file_retained()&&(input.explicitly_publish_new_blob()==!v.index_only())&&
                   (v.index_only()?(!v.new_blob_may_exist()&&!v.new_blob_verified()):(v.new_blob_may_exist()&&v.new_blob_verified()))&&
                   (v.verified_candidate_oid().size()==40||v.verified_candidate_oid().size()==64)&&v.verified_candidate_oid().find_first_not_of("0123456789abcdef")==std::string::npos)
                    staleMutationNotice=tr("原选行暂存事务已实际完成并核验；工作文件保持原样，不会重放。");
                else if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.new_blob_may_exist())
                    staleMutationNotice=uncertain+tr(" 原源对象可能已保留；不得自动清理或重放。");
            }
        }
        if(!staleMatched&&((kind==Kind::OrdinaryStagePublicationBackup&&q.ordinary_stage_publication_backup().explicitly_create_backup())||(kind==Kind::UnbornStageBackup&&q.unborn_stage_backup().explicitly_create_backup())||(kind==Kind::UnbornUnstageBackup&&q.unborn_unstage_backup().explicitly_create_backup()))){staleMatched=true;
            const auto &input=kind==Kind::UnbornUnstageBackup?q.unborn_unstage_backup():kind==Kind::UnbornStageBackup?q.unborn_stage_backup():q.ordinary_stage_publication_backup();
            staleMutationNotice=uncertain+tr("\n原备份目录：%1").arg(visiblePath(qs(input.vault_directory())));
            if(boundGeneration&&((kind==Kind::UnbornUnstageBackup&&r.has_unborn_unstage_backup())||(kind==Kind::UnbornStageBackup&&r.has_unborn_stage_backup())||(kind==Kind::OrdinaryStagePublicationBackup&&r.has_ordinary_stage_publication_backup()))){
                const auto &v=kind==Kind::UnbornUnstageBackup?r.unborn_unstage_backup():kind==Kind::UnbornStageBackup?r.unborn_stage_backup():r.ordinary_stage_publication_backup();
                if(v.tree_id()==input.tree_id()&&v.plan_id()==input.plan_id()&&v.vault_directory()==input.vault_directory()&&v.independently_verified())
                    staleMutationNotice=tr("原选行暂存持久备份已创建并独立核验；没有重新授权索引写入。\n目录：%1").arg(visiblePath(qs(input.vault_directory())));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryIgnoreCreatePrepare&&q.ordinary_ignore_create_prepare().explicitly_approve_vault()&&q.ordinary_ignore_create_prepare().missing_shared_only())){staleMatched=true;
            const auto &input=q.ordinary_ignore_create_prepare();staleMutationNotice=uncertain+tr("\n原规则备份目录：%1").arg(visiblePath(qs(input.vault_path())));
            if(boundGeneration&&r.has_ordinary_ignore_create_prepare()){
                const auto &v=r.ordinary_ignore_create_prepare();if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.independent_absence_restore()&&v.private_match_verified()&&v.index_unchanged()&&v.backup_digest().size()==32)
                    staleMutationNotice=tr("原规则缺失备份及私有预演已核验；旧确认授权不会恢复。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryIgnoreCreateConfirm&&q.ordinary_ignore_create_confirm().explicitly_confirmed()&&q.ordinary_ignore_create_confirm().missing_shared_only())){staleMatched=true;
            const auto &input=q.ordinary_ignore_create_confirm();staleMutationNotice=uncertain;
            if(boundGeneration&&r.has_ordinary_ignore_create_confirm()){
                const auto &v=r.ordinary_ignore_create_confirm();if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.status()=="completed"&&v.confirmed_created()&&v.only_shared_rule_added()&&v.real_match_verified()&&v.backup_retained()&&v.result_digest().size()==32)
                    staleMutationNotice=tr("原共享规则已实际首次创建并核验，索引未变化；不会重放。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryTagDetachPrepare||kind==Kind::OrdinaryTagDetachConfirm)){
            staleMatched=true;staleMutationNotice=uncertain+tr("\n原同一提交的轻量标签检出任务；检查实际 HEAD、原标签与持久保管目录，不要自动重试。");
        }
        if(!staleMatched&&(kind==Kind::OrdinarySameTipSwitchBackup&&q.ordinary_same_tip_switch_backup().explicitly_selected()&&q.ordinary_same_tip_switch_backup().same_tip_only())){staleMatched=true;
            const auto &input=q.ordinary_same_tip_switch_backup();staleMutationNotice=uncertain+tr("\n原同尖端切换备份：%1").arg(visiblePath(qs(input.destination_path())));
            if(boundGeneration&&r.has_ordinary_same_tip_switch_backup()){
                const auto &v=r.ordinary_same_tip_switch_backup();
                if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.status()=="published_verified"&&v.independent_two_ref_restore()&&v.source_match_verified())
                    staleMutationNotice=tr("原同尖端切换双引用备份已独立核验；旧确认授权不会恢复。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinarySameTipSwitchPrepare&&q.ordinary_same_tip_switch_prepare().explicit_backup_and_vault()&&q.ordinary_same_tip_switch_prepare().same_tip_only())){staleMatched=true;
            const auto &input=q.ordinary_same_tip_switch_prepare();staleMutationNotice=uncertain+tr("\n原批准的任务目录：%1").arg(visiblePath(qs(input.vault_path())));
            if(boundGeneration&&r.has_ordinary_same_tip_switch_prepare()){
                const auto &v=r.ordinary_same_tip_switch_prepare();
                if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.independent_two_ref_restore()&&v.source_match_verified()&&v.same_tip_review()&&v.plan_id().size()==32&&v.receipt_digest().size()==32&&v.challenge().size()==32)
                    staleMutationNotice=tr("原同尖端切换备份及收据已核验；旧确认权限已取消。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinarySameTipSwitchConfirm&&q.ordinary_same_tip_switch_confirm().explicitly_confirmed()&&q.ordinary_same_tip_switch_confirm().same_tip_only())){staleMatched=true;
            const auto &input=q.ordinary_same_tip_switch_confirm();staleMutationNotice=uncertain;
            if(boundGeneration&&r.has_ordinary_same_tip_switch_confirm()){
                const auto &v=r.ordinary_same_tip_switch_confirm();
                if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.task_id()>0&&v.state()=="completed"&&v.confirmed_switched()&&v.refs_index_worktree_objects_unchanged()&&v.post_switch_independent_restore()&&v.verified_oid()==input.target_oid()&&v.verified_head_ref()=="refs/heads/"+input.target_name())
                    staleMutationNotice=tr("原同尖端切换已实际附接目标分支并独立恢复核验备份；不会重放。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryDetachedBackup&&q.ordinary_detached_backup().explicitly_selected())){staleMatched=true;
            const auto &input=q.ordinary_detached_backup();staleMutationNotice=uncertain+tr("\n原分离提交备份文件：%1").arg(visiblePath(qs(input.destination_path())));
            if(boundGeneration&&r.has_ordinary_detached_backup()){
                const auto &v=r.ordinary_detached_backup();if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.status()=="published_verified"&&v.independent_restore_verified()&&v.source_match_verified())
                    staleMutationNotice=tr("原分离提交独立备份已完成；旧确认授权不会恢复。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryDetachedPrepare&&q.ordinary_detached_prepare().explicit_backup_and_vault()&&q.ordinary_detached_prepare().attach_only())){staleMatched=true;
            const auto &input=q.ordinary_detached_prepare();staleMutationNotice=uncertain+tr("\n原批准的 vault：%1").arg(visiblePath(qs(input.vault_path())));
            if(boundGeneration&&r.has_ordinary_detached_prepare()){
                const auto &v=r.ordinary_detached_prepare();if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.independent_restore_verified()&&v.source_match_verified()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)
                    staleMutationNotice=tr("原分离提交持久备份和收据已核验；旧确认授权不会恢复。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryDetachedConfirm&&q.ordinary_detached_confirm().explicitly_confirmed())){staleMatched=true;
            const auto &input=q.ordinary_detached_confirm();staleMutationNotice=uncertain;
            if(boundGeneration&&r.has_ordinary_detached_confirm()){
                const auto &v=r.ordinary_detached_confirm();if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.state()=="completed"&&v.confirmed_attached()&&v.index_worktree_objects_unchanged()&&v.verified_oid()==input.detached_oid()&&v.verified_head_ref()=="refs/heads/"+input.new_name())
                    staleMutationNotice=tr("原分离提交已实际创建保留分支并附接 HEAD；不会重放。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryDeleteBackup&&q.ordinary_delete_backup().explicitly_selected()&&q.ordinary_delete_backup().local_only())){staleMatched=true;
            const auto &input=q.ordinary_delete_backup();staleMutationNotice=uncertain+tr("\n原备份文件：%1").arg(visiblePath(qs(input.destination_path())));
            if(boundGeneration&&r.has_ordinary_delete_backup()){
                const auto &v=r.ordinary_delete_backup();
                if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.status()=="published_verified"&&v.independent_two_ref_restore())
                    staleMutationNotice=tr("原删除复核的两引用备份已发布并独立核验；旧授权不会恢复。\n文件：%1").arg(visiblePath(qs(input.destination_path())));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryDeletePrepare&&q.ordinary_delete_prepare().explicit_backup_and_vault()&&q.ordinary_delete_prepare().local_only())){staleMatched=true;
            const auto &input=q.ordinary_delete_prepare();staleMutationNotice=uncertain+tr("\n原任务目录：%1").arg(visiblePath(qs(input.vault_path())));
            if(boundGeneration&&r.has_ordinary_delete_prepare()){
                const auto &v=r.ordinary_delete_prepare();
                if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.independent_two_ref_restore()&&v.source_match_verified()&&v.same_tip_merged())
                    staleMutationNotice=tr("原本地分支删除备份和回执已核验；旧确认权限已取消。\n目录：%1").arg(visiblePath(qs(input.vault_path())));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryDeleteConfirm&&q.ordinary_delete_confirm().explicitly_confirmed()&&q.ordinary_delete_confirm().local_only())){staleMatched=true;
            const auto &input=q.ordinary_delete_confirm();staleMutationNotice=uncertain+tr("\n原本地分支：%1").arg(qs(input.old_name()));
            if(boundGeneration&&r.has_ordinary_delete_confirm()){
                const auto &v=r.ordinary_delete_confirm();
                if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.state()=="completed"&&v.confirmed_deleted()&&v.verified_old_absent()&&
                   v.index_head_worktree_unchanged()&&v.verified_old_oid()==input.target_oid())
                    staleMutationNotice=tr("原本地已核验分支删除实际完成并读回；不会重复执行。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryRenameBackup&&q.ordinary_rename_backup().explicitly_selected())){staleMatched=true;
            const auto &input=q.ordinary_rename_backup();staleMutationNotice=uncertain+tr("\n原备份文件：%1").arg(visiblePath(qs(input.destination_path())));
            if(boundGeneration&&r.has_ordinary_rename_backup()){
                const auto &v=r.ordinary_rename_backup();
                if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.status()=="published_verified"&&v.independent_two_ref_restore())
                    staleMutationNotice=tr("原两引用备份已实际发布并独立核验；不会恢复旧确认。\n文件：%1").arg(visiblePath(qs(input.destination_path())));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryRenamePrepare&&q.ordinary_rename_prepare().explicit_backup_and_vault()&&q.ordinary_rename_prepare().ref_only())){staleMatched=true;
            const auto &input=q.ordinary_rename_prepare();staleMutationNotice=uncertain+tr("\n原任务目录：%1").arg(visiblePath(qs(input.vault_path())));
            if(boundGeneration&&r.has_ordinary_rename_prepare()){
                const auto &v=r.ordinary_rename_prepare();
                if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.independent_two_ref_restore()&&v.source_match_verified())
                    staleMutationNotice=tr("原重命名备份和持久回执已独立核验；不会恢复旧确认。\n目录：%1").arg(visiblePath(qs(input.vault_path())));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryRenameConfirm&&q.ordinary_rename_confirm().explicitly_confirmed())){staleMatched=true;
            const auto &input=q.ordinary_rename_confirm();staleMutationNotice=uncertain+tr("\n原新分支名：%1").arg(qs(input.new_name()));
            if(boundGeneration&&r.has_ordinary_rename_confirm()){
                const auto &v=r.ordinary_rename_confirm();
                if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.state()=="completed"&&v.confirmed_renamed()&&
                   v.verified_old_absent()&&v.index_head_worktree_unchanged()&&v.verified_oid()==input.target_oid())
                    staleMutationNotice=tr("原本地非当前分支重命名已发布并核验；不会重放。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryBranchPrepare&&q.ordinary_branch_prepare().explicit_backup_and_vault()&&q.ordinary_branch_prepare().create_only())){staleMatched=true;
            const auto &input=q.ordinary_branch_prepare();
            staleMutationNotice=uncertain+tr("\n原任务目录：%1").arg(visiblePath(qs(input.vault_path())));
            if(boundGeneration&&r.has_ordinary_branch_prepare()){
                const auto &v=r.ordinary_branch_prepare();
                if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.independent_restore_verified()&&v.source_match_verified())
                    staleMutationNotice=tr("原分支事务备份和回执已独立核验，取消的确认权限不会恢复。\n原任务目录：%1").arg(visiblePath(qs(input.vault_path())));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryBranchConfirm&&q.ordinary_branch_confirm().explicitly_confirmed())){staleMatched=true;
            const auto &input=q.ordinary_branch_confirm();
            staleMutationNotice=uncertain+tr("\n原分支：%1").arg(qs(input.name()));
            if(boundGeneration&&r.has_ordinary_branch_confirm()){
                const auto &v=r.ordinary_branch_confirm();
                if(v.has_query()&&v.query().SerializeAsString()==input.SerializeAsString()&&v.confirmed_created()&&v.state()=="completed"&&v.index_head_worktree_unchanged()&&v.verified_oid()==input.target_oid())
                    staleMutationNotice=tr("原本地非当前分支已创建并核验：%1；不会重放。").arg(qs(v.verified_ref()));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryHistoricalBranchPrepare||kind==Kind::OrdinaryHistoricalBranchConfirm)){
            staleMatched=true;staleMutationNotice=uncertain+tr("\n原历史恢复分支任务；核对实际引用和保管目录，不要自动重试。");
        }
        if(!staleMatched&&(kind==Kind::OrdinaryAnnotatedTagPrepare||kind==Kind::OrdinaryAnnotatedTagConfirm)){
            staleMatched=true;staleMutationNotice=uncertain+tr("\n原附注标签任务；检查实际引用与保管目录，不要自动重试。");
        }
        if(!staleMatched&&(kind==Kind::OrdinaryNotePrepare||kind==Kind::OrdinaryNoteConfirm)){
            staleMatched=true;staleMutationNotice=uncertain+tr("\n原默认注释任务；检查实际引用与保管目录，不要自动重试。");
        }
        if(!staleMatched&&(kind==Kind::OrdinaryLightweightTagPrepare||kind==Kind::OrdinaryLightweightTagConfirm)){
            // Never surface a stale confirmation as a reusable authorization.
            staleMatched=true;staleMutationNotice=uncertain+tr("\n原轻量标签任务；请检查实际引用和保管目录，不要自动重试。");
        }
        if(!staleMatched&&(kind==Kind::ControlledImportPrepare&&q.controlled_import_prepare().explicitly_review()&&q.controlled_import_prepare().explicitly_approve_vault())){staleMatched=true;
            const auto &input=q.controlled_import_prepare();
            staleMutationNotice=uncertain;
            if(boundGeneration&&r.has_controlled_import_publication()){
                const auto &v=r.controlled_import_publication();
                if(v.tree_id()==input.tree_id()&&v.workspace_id()==input.workspace_id()&&v.remote_name()==input.remote_name()&&v.plan_ready()&&v.exact_backup_and_material()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)
                    staleMutationNotice=tr("原对象导入备份已核验；旧确认授权已取消。原计划：%1").arg(QString::fromLatin1(QByteArray::fromStdString(v.plan_id()).toHex()));
            }
        }
        if(!staleMatched&&(kind==Kind::ControlledImportConfirm&&q.controlled_import_confirm().explicitly_confirmed())){staleMatched=true;
            const auto &input=q.controlled_import_confirm();
            staleMutationNotice=uncertain+tr("\n原对象导入计划：%1").arg(QString::fromLatin1(QByteArray::fromStdString(input.plan_id()).toHex()));
            if(boundGeneration&&r.has_controlled_import_publication()){
                const auto &v=r.controlled_import_publication();
                if(v.tree_id()==input.tree_id()&&v.workspace_id()==input.workspace_id()&&v.remote_name()==input.remote_name()&&v.plan_id()==input.plan_id()&&v.completed()&&!v.unknown()&&v.pack_present_verified()&&v.index_present_verified()&&v.source_object_closure_verified()&&v.source_config_head_verified()&&v.receiver_unchanged()&&v.observed_tracking_oid()==v.candidate_oid())
                    staleMutationNotice=tr("原受控对象文件与跟踪引用已独立核验；不会重放。");
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryReceiverImportConfirm&&q.ordinary_receiver_import_confirm().explicitly_confirmed())){staleMatched=true;
            const auto &input=q.ordinary_receiver_import_confirm();staleMutationNotice=uncertain+tr("\n原对象材料计划：%1；可能部分导入，只读核验，不会清理或重放。").arg(QString::fromLatin1(QByteArray::fromStdString(input.plan_id()).toHex()));
        }
        if(!staleMatched&&(kind==Kind::OrdinaryReceiverImportPrepare&&q.ordinary_receiver_import_prepare().explicitly_review()&&q.ordinary_receiver_import_prepare().explicitly_approve_vault())){staleMatched=true;
            staleMutationNotice=tr("原对象材料预核验已取消，不会重新启用确认。");
        }
        if(!staleMatched&&(kind==Kind::OrdinaryLocalPublishConfirm&&q.ordinary_local_publish_confirm().explicitly_confirmed())){staleMatched=true;
            const auto &input=q.ordinary_local_publish_confirm();staleMutationNotice=uncertain+tr("\n原登记计划：%1；仅重新只读核验，不会重放。").arg(QString::fromLatin1(QByteArray::fromStdString(input.plan_id()).toHex()));
        }
        if(!staleMatched&&(kind==Kind::OrdinaryLocalPublishPrepare&&q.ordinary_local_publish_prepare().explicitly_review()&&q.ordinary_local_publish_prepare().explicitly_approve_vault())){staleMatched=true;
            staleMutationNotice=tr("原发布预核验已取消；即使持久收据存在，也不会重新启用确认。");
        }
        if(!staleMatched&&(kind==Kind::OrdinaryTrackingPrepare&&q.ordinary_tracking_prepare().explicitly_review()&&q.ordinary_tracking_prepare().explicitly_approve_vault())){staleMatched=true;
            const auto &input=q.ordinary_tracking_prepare();
            staleMutationNotice=uncertain+tr("\n原远端：%1").arg(qs(input.remote_name()));
            if(boundGeneration&&r.has_ordinary_tracking_publication()){
                const auto &v=r.ordinary_tracking_publication();
                if(v.tree_id()==input.tree_id()&&v.workspace_id()==input.workspace_id()&&v.remote_name()==input.remote_name()&&
                   (v.expected_old_oid().empty()?v.absence_backed_up():(v.exact_old_ref_backed_up()&&v.fast_forward_verified()))&&
                   v.plan_ready()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)
                    staleMutationNotice=tr("原跟踪引用备份和持久收据已创建；旧授权已取消，不会重新启用确认。\n原计划：%1").arg(QString::fromLatin1(QByteArray::fromStdString(v.plan_id()).toHex()));
            }
        }
        if(!staleMatched&&(kind==Kind::OrdinaryTrackingConfirm&&q.ordinary_tracking_confirm().explicitly_confirmed())){staleMatched=true;
            const auto &input=q.ordinary_tracking_confirm();
            staleMutationNotice=uncertain+tr("\n原计划：%1").arg(QString::fromLatin1(QByteArray::fromStdString(input.plan_id()).toHex()));
            if(boundGeneration&&r.has_ordinary_tracking_publication()){
                const auto &v=r.ordinary_tracking_publication();
                if(v.tree_id()==input.tree_id()&&v.workspace_id()==input.workspace_id()&&v.remote_name()==input.remote_name()&&v.plan_id()==input.plan_id()&&
                   v.completed()&&!v.unknown()&&v.source_config_head_verified()&&v.receiver_unchanged()&&v.only_tracking_written_by_core()&&v.observed_tracking_oid()==v.candidate_oid()&&
                   (v.expected_old_oid().empty()?v.absence_backed_up():(v.exact_old_ref_backed_up()&&v.fast_forward_verified())))
                    staleMutationNotice=tr("原普通仓库跟踪引用已发布并独立核验；不会重放。");
            }
        }
        if(!staleMatched&&(kind==Kind::LiveFetchPublishPrepare&&q.live_fetch_publish_prepare().explicitly_review())){staleMatched=true;
            const auto &input=q.live_fetch_publish_prepare();
            staleMutationNotice=uncertain;
            if(boundGeneration&&r.has_live_fetch_publication()){
                const auto &v=r.live_fetch_publication();
                if(v.tree_id()==input.tree_id()&&v.workspace_id()==input.workspace_id()&&v.absence_backed_up()&&v.plan_ready()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)
                    staleMutationNotice=tr("原受控跟踪引用备份和持久收据已创建；旧授权已取消，不会重新启用确认。\n原计划：%1").arg(QString::fromLatin1(QByteArray::fromStdString(v.plan_id()).toHex()));
            }
        }
        if(!staleMatched&&(kind==Kind::LiveFetchPublishConfirm&&q.live_fetch_publish_confirm().explicitly_confirmed())){staleMatched=true;
            const auto &input=q.live_fetch_publish_confirm();
            staleMutationNotice=uncertain+tr("\n原计划：%1").arg(QString::fromLatin1(QByteArray::fromStdString(input.plan_id()).toHex()));
            if(boundGeneration&&r.has_live_fetch_publication()){
                const auto &v=r.live_fetch_publication();
                if(v.tree_id()==input.tree_id()&&v.workspace_id()==input.workspace_id()&&v.plan_id()==input.plan_id()&&v.completed()&&!v.unknown()&&v.other_source_bytes_unchanged()&&v.receiver_unchanged())
                    staleMutationNotice=tr("原本地跟踪引用发布已实际完成并核验；不会重放。");
            }
        }
    }

    if(kind==Kind::PackIndexCatalog||kind==Kind::PackIndexRead){
        completePackIndexWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::CommitSignatureWorkbench){
        completeCommitSignatureWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::LiveIgnoreWorkbench){
        completeLiveIgnoreWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::TagManagementCatalog||kind==Kind::TagManagementRead){
        completeTagManagementWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::LfsCatalogWorkbench||kind==Kind::LfsPointerWorkbench){
        completeLfsPointerWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::MissingObjectsWorkbench){
        completeMissingObjectsWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::StreamTargetWorkbench){
        completeStreamTargetWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::CvsExportWorkbench){
        completeCvsExportWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::IndexExportWorkbench){
        completeIndexExportWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::ExtractWorkbench){
        completeExtractWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::MailParseWorkbench){
        completeMailParseWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::TrailerWorkbench){
        completeTrailerWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::FixedTreeWorkbench){
        completeFixedTreeWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::StripspaceWorkbench){
        completeStripspaceWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::HookReviewWorkbench){
        completeHookReviewWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::PatchFileCompareWorkbench){
        completePatchFileCompareWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::PatchStableWorkbench){
        completePatchStableWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::MailmapWorkbench){
        completeMailmapWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::RegisteredWorktreeCatalog||kind==Kind::RegisteredWorktreeWorkbench){
        completeRegisteredWorktreeWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::GraphVerifyWorkbench){
        completeGraphVerifyWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::MidxVerifyWorkbench){
        completeMidxVerifyWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::WriteOccupancyWorkbench){
        completeWriteOccupancyWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::ArchiveSourceWorkbench){
        completeArchiveSourceWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::SubmoduleComponentCatalog||kind==Kind::SubmoduleComponentWorkbench){
        completeSubmoduleComponentWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::BisectWorkbench){
        completeBisectWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::InitCompatWorkbench){
        completeInitCompatWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::PassiveComponentWorkbench){
        completePassiveComponentWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::RepositoryStructureCatalogPage){
        completeRepositoryStructureCatalogPage(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::ScriptLocaleWorkbench){
        completeScriptLocaleWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::LegacyHttpFetchWorkbench){
        completeLegacyHttpFetchWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::HttpsRemoteWorkbench){
        completeHttpsRemoteWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::FtpsRemoteWorkbench){
        completeFtpsRemoteWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::LegacyHttpPushWorkbench){
        completeLegacyHttpPushWorkbench(finished,r,current&&!cancellationRequested);
    } else if(finished.maintenanceReportWorkbench){
        completeReportWorkbench(finished,r,current&&!cancellationRequested);
    } else if(finished.liveRefsWorkbench){
        completeLiveRefsPage(finished,r,current&&!cancellationRequested);
    } else if(finished.pullReviewWorkbench){
        completePullReviewPage(finished,r,current&&!cancellationRequested);
    } else if(finished.fetchReviewWorkbench){
        completeFetchReviewPage(finished,r,current&&!cancellationRequested);
    } else if(finished.remoteConfigWorkbench){
        completeRemoteConfigPage(finished,r,current&&!cancellationRequested);
    } else if(finished.replacementWorkbench){
        completeReplacementPage(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::IntegrityWorkbench){
        completeIntegrityWorkbench(finished,r,current&&!cancellationRequested);
    } else if(finished.maintenanceWorkbench){
        completeMaintenanceWorkbench(finished,r,current&&!cancellationRequested);
        if(requestBound&&r.has_storage_static_info()&&completedRequest.has_storage_static_info()&&r.storage_static_info().tree_id()==completedRequest.storage_static_info().tree_id()&&r.storage_static_info().export_plan_id().size()==32)retireScopedReadReceipt(r.request_id());
    } else if(finished.rewriteWorkbench){
        completeRewriteWorkbench(finished,r,current&&!cancellationRequested);
    } else if(finished.localPreviewWorkbench){
        completeLocalPreviewWorkbench(finished,r,current&&!cancellationRequested);
    } else if(finished.contributorWorkbench){
        completeContributorWorkbench(finished,r,current&&!cancellationRequested);
    } else if(finished.treeCompareWorkbench){
        completeTreeCompareWorkbench(finished,r,current&&!cancellationRequested);
    } else if(finished.versionWorkbench){
        completeVersionWorkbench(finished,r,current&&!cancellationRequested);
    } else if(finished.cvsWorkbench){
        completeCvsWorkbench(finished,r,current&&!cancellationRequested);
    } else if(finished.webWorkbench){
        completeWebWorkbench(finished,r,current&&!cancellationRequested);
    } else if(kind==Kind::ColumnReviewOwned){
        if(columnReviewSink_)columnReviewSink_(finished.request,r,current&&!cancellationRequested);
        else if(!active_&&!pending_&&requestBound&&
            (status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))
            setStatus(tr("原排版查询已结束，未应用旧结果。"));
    } else if(kind==Kind::ArchiveOrigin){
        // An archive read belongs only to its retained input session. A
        // closed or changed selection must never open a detached result.
        if(archiveOriginSink_)archiveOriginSink_(finished.request,r,current&&!cancellationRequested);
        else if(!active_&&!pending_&&requestBound&&
            (status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))
            setStatus(tr("原归档来源查询已结束，未应用旧结果。"));
    } else if(kind==Kind::MigrationBridge&&completedRequest.has_migration_bridge()&&completedRequest.migration_bridge().kind()==gitdock::v1::MIGRATION_BRIDGE_KIND_CVS&&
        (!current||cancellationRequested||!migrationCvsImportPresentationCurrent(finished))){
        // An old native terminal may finish the original task audit, never
        // that newer history presentation. Leave newer distinct status alone.
        if(requestBound&&!active_&&!pending_&&(status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))
            setStatus(tr("原 CVS 预检已结束，旧结果未应用。"));
    } else if(kind==Kind::AdvancedLog&&(!current||cancellationRequested||!advancedLogPresentationCurrent(finished))&&
        (r.has_failure()||(r.has_advanced_log()&&r.advanced_log().session_id()==finished.request.advanced_log().session_id()&&r.advanced_log().tree_id()==finished.request.advanced_log().tree_id()))) {
        // Native terminal results were retained by recordAdvancedLog above.
        // Do not open the old output or replace the new view with its failure.
        // Cancellation can advance generation without losing the original
        // session binding. Leave any newer, distinct status untouched.
        if(requestBound&&!active_&&!pending_&&(status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))
            setStatus(tr("原只读日志查询已结束，结果保留于原会话。"));
    } else if(kind==Kind::ConnectionSecurity&&finished.request.connection_security().kind()==4&&
        (!current||cancellationRequested||!browserDiagnosticPresentationCurrent(finished))) {
        // The read-only audit already owns its native terminal. A retired
        // browser view must not open a modal or replace a newer page status.
        if(requestBound&&!pending_&&(status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))
            setStatus(tr("原浏览器只读观察已结束；未打开浏览器或旧结果。"));
    } else if(sparseIndexJob(finished)&&(!current||cancellationRequested||!sparseIndexViewOwns(finished)||!sparseIndexStatusOwns(finished))) {
        // Own *every* retired terminal; malformed old payloads cannot enter
        // the generic matched/offline paths or replace a distinct new status.
        const bool exactTerminal=(r.has_failure()&&r.failure().code()>=gitdock::v1::INVALID_REQUEST&&r.failure().code()<=gitdock::v1::UNSUPPORTED&&!r.failure().message().empty())||
            (r.has_collaboration_local()&&sparseIndexResultValid(finished.request.collaboration_local(),r.collaboration_local()));
        if(requestBound&&exactTerminal&&!active_&&!pending_&&sparseIndexStatusOwns(finished))
            setStatus(tr("原暂存例外观察已退出；当前例外未知，请重新检查。"));
    } else if(orderedTerminal) {
        // The receipt owns the terminal even if the page was closed or the
        // query superseded. Never let its failure/cancel or old result enter
        // another page's generic status or implicit result modal.
        if(current){
            const auto &q=completedRequest.cherry_pick_preview();
            if(!orderedCherryReceiptScope()||orderedCherryReceipt_->request.SerializeAsString()!=completedRequest.SerializeAsString()||
                (r.has_failure()&&orderedCherryReceipt_->state!=(r.failure().code()==gitdock::v1::CANCELED?OrderedCherryReceiptState::Canceled:OrderedCherryReceiptState::Failed))||
                (!r.has_failure()&&(!r.has_cherry_pick_preview()||!orderedCherryResultValid(q,r.cherry_pick_preview())||
                    orderedCherryReceipt_->state!=OrderedCherryReceiptState::Verified))){
                offline(tr("双项私有预演当前响应不一致，请重新打开仓库。"));return;
            }
        }
        // Only this exact original request or its known cancel control may
        // replace an unchanged old spinner/status with its actual terminal.
        // This is intentionally independent of modal authorization.
        if(requestBound&&orderedCherryStatusOwned(completedRequest,cancellationRequested)){
            switch(orderedCherryReceipt_->state){
            case OrderedCherryReceiptState::Verified:setStatus(tr("原私有预演终态已核对"));break;
            case OrderedCherryReceiptState::Canceled:setStatus(tr("原私有预演已取消"));break;
            case OrderedCherryReceiptState::Failed:setStatus(r.has_failure()&&!r.failure().message().empty()?qs(r.failure().message()):tr("原私有预演失败"));break;
            case OrderedCherryReceiptState::Unknown:setStatus(tr("原私有预演终态无法核验"));break;
            case OrderedCherryReceiptState::Running:break;
            }
        }
        if(current&&!cancellationRequested&&r.has_cherry_pick_preview()&&orderedCherryImplicitView(completedRequest))
            showOrderedCherryPair(completedRequest.cherry_pick_preview(),r.cherry_pick_preview());
    } else if(current) {
        // A matched handler owns this response even if a modal changes state.
        // Keep independent guarded blocks: MSVC C1061 rejects the unbounded else-if chain.
        bool responseMatched=false;
        if(r.has_failure()) {responseMatched=true;
            setStatus(qs(r.failure().message()));
            if(kind==Kind::CollaborationLocal&&finished.request.collaboration_local().observe_sparse_index())setStatus(tr("暂存例外未核验（未知），未应用规则或删除文件：%1").arg(qs(r.failure().message())));
            if(kind==Kind::OrdinaryRenameConfirm&&finished.request.ordinary_rename_confirm().explicitly_declined()&&hasRepo_&&pages_->currentWidget()==historyPage_){
                setStatus(tr("重命名已拒绝，不启动源任务；保留原备份，取消凭据未能核验。不要重试旧计划。"));
            }
            if(kind==Kind::SelectedPackUnpack&&!cancellationRequested&&r.failure().code()==gitdock::v1::STALE_CONTEXT&&hasRepo_&&pages_->currentWidget()==historyPage_){
                const auto &q=finished.request.selected_pack_unpack();
                if(q.tree_id()==repo_.tree_id()&&q.explicitly_read_selected()&&!q.expected_observation_id().empty())showSelectedPackUnpackStale(q);
            }
            if(kind==Kind::MergeMessage&&hasRepo_&&pages_->currentWidget()==historyPage_&&finished.request.merge_message().tree_id()==repo_.tree_id())showMergeMessageFailure(qs(r.failure().message()),finished.mergeMessageCandidate);
            if(finished.storageWorkbench)showStoragePackPage(finished.request,r,cancellationRequested);
            if(kind==Kind::RefLookupPage&&pages_->currentWidget()==referenceWorkbench_)failReferenceWorkbench(finished.request.ref_lookup(),r.failure());
            if(kind==Kind::LiveAttributesPage&&pages_->currentWidget()==attributesPage_){attributesPending_.reset();clearAttributesPageResult();attributesStatus_->setText(qs(r.failure().message()));}
            if(kind==Kind::ObjectInspect&&pages_->currentWidget()==objectQueryPage_)failObjectQueryPage(finished.request.object_inspect(),r.failure());
            if(kind==Kind::ObjectPrefix&&pages_->currentWidget()==objectQueryPage_)failObjectPrefixPage(finished.request.object_prefix(),r.failure());
            if((kind==Kind::BranchComparison||kind==Kind::CherryReview||kind==Kind::PatchRange)&&pages_->currentWidget()==historyComparisonPage_)failHistoryComparisonPage(finished.request,r.failure());
            if((kind==Kind::CommitLineScope||kind==Kind::CommitBlame)&&pages_->currentWidget()==lineAttributionPage_)failLineAttribution(finished.request,r.failure());
            if(kind==Kind::IdentityVariablePage&&pages_->currentWidget()==identityPage_)showIdentityVariablePage(finished.request.identity_variable(),nullptr,qs(r.failure().message()));
            if(kind==Kind::IdentityVariable&&identityVariableSink_)identityVariableSink_(finished.request.identity_variable(),nullptr,qs(r.failure().message()));

            if((kind==Kind::GitkWorkbenchCapability||kind==Kind::GitkWorkbenchFileHistory)&&pages_->currentWidget()==gitkWorkbench_)failGitkWorkbench();
            if(kind==Kind::CheckoutStateWorkbench&&pages_->currentWidget()==checkoutStatePage_)failCheckoutStateWorkbench(finished.request.ordinary_batch_status(),r.failure());
            if(kind==Kind::ArchWorkbench&&pages_->currentWidget()==archWorkbench_)failArchWorkbench(finished.request.migration_bridge());
            if(kind==Kind::DaemonWorkbench&&pages_->currentWidget()==daemonWorkbench_)failDaemonWorkbench(finished.request.storage_capability());
            if(kind==Kind::UrlWorkbench&&pages_->currentWidget()==urlWorkbench_)failUrlWorkbench(finished.request.text_presentation());
            if(kind==Kind::RevisionFormatWorkbench&&pages_->currentWidget()==revisionFormatWorkbench_)failRevisionFormatWorkbench(finished.request.revision_format(),r.failure());
            if(kind==Kind::RevisionResolveWorkbench&&pages_->currentWidget()==revisionResolveWorkbench_)failRevisionResolveWorkbench(finished.request.revision_resolve(),r.failure());
            if(kind==Kind::RevisionRangeWorkbench&&pages_->currentWidget()==revisionRangeWorkbench_)failRevisionRangeWorkbench(finished.request.revision_range(),r.failure());
            if(kind==Kind::RefUpdateWorkbench&&pages_->currentWidget()==refUpdateWorkbench_)failRefUpdateWorkbench(finished.request.ref_update_review(),r.failure());
            if(kind==Kind::SymbolicQueryPage&&pages_->currentWidget()==symbolicWorkbench_)failSymbolicWorkbench(finished.request.symbolic_query(),r.failure());
            if(kind==Kind::RevisionRange||kind==Kind::RevisionResolve||kind==Kind::SymbolicQuery)completeRevisionQueryInput(finished,cancellationRequested,r.failure().message().empty()?tr("查询未完成，请重新运行。"):qs(r.failure().message()));
            if(kind==Kind::BinaryStageExportVerify||kind==Kind::BinaryStageExportCopy||kind==Kind::BinaryStageExportAfter)binaryStageExportUnavailable();
            if(kind==Kind::PrivateExport&&hasRepo_&&pages_->currentWidget()==historyPage_&&r.failure().code()!=gitdock::v1::CANCELED){
                const auto &q=finished.request.private_export();const auto &oid=q.blob_oid();const auto len=repo_.object_format()=="sha256"?64u:40u;
                if(q.tree_id()==repo_.tree_id()&&q.mode()=="blob"&&q.confirm_private()&&!q.external_destination()&&!q.auto_open()&&oid.size()==len&&oid.find_first_not_of("0123456789abcdef")==std::string::npos&&oid.find_first_not_of('0')!=std::string::npos){
                    const auto gen=generation_;QDialog dlg(this);dlg.setWindowTitle(tr("临时提取未完成"));auto *l=column(&dlg);
                    auto *detail=label(qs(r.failure().message()));detail->setObjectName("privateExtractFailure");detail->setWordWrap(true);l->addWidget(detail);
                    l->addWidget(label(tr("未取得有效临时副本回执，不调用外部程序。可另行只读检查所选对象。")));
                    auto *inspect=button(tr("改用对象检查器"));inspect->setObjectName("privateExtractInspect");l->addWidget(inspect);connect(inspect,&QPushButton::clicked,&dlg,&QDialog::accept);
                    auto *close=button(tr("取消"));close->setDefault(true);l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
                    if(dlg.exec()==QDialog::Accepted&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==q.tree_id()&&pages_->currentWidget()==historyPage_){gitdock::v1::Request req;auto *next=req.mutable_object_inspect();next->set_tree_id(q.tree_id());next->set_oid(oid);queue({Kind::ObjectInspect,std::move(req)});}
                }
            }
            if(kind==Kind::CommitConstruct&&hasRepo_&&pages_->currentWidget()==historyPage_&&finished.request.commit_construct().tree_id()==repo_.tree_id()){
                QDialog dlg(this);dlg.setWindowTitle(tr("私有对象校验未通过"));auto *l=column(&dlg);
                auto *detail=label(qs(r.failure().message()));detail->setObjectName("commitConstructError");detail->setWordWrap(true);l->addWidget(detail);
                l->addWidget(label(tr("未取得经过复核的对象；不进入引用更新。请修正输入后重新选择。")));
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);dlg.exec();
            }
            if(kind==Kind::StorageStaticExport&&hasRepo_&&pages_->currentWidget()==historyPage_&&finished.request.storage_static_export().tree_id()==repo_.tree_id()){
                const auto &q=finished.request.storage_static_export();
                QDialog report(this);report.setWindowTitle(tr("GD-147 · 所选输出未通过"));report.resize(780,350);auto *layout=column(&report);
                auto *reason=label(qs(r.failure().message()));reason->setObjectName("storageStaticRefusalReason");reason->setTextFormat(Qt::PlainText);reason->setWordWrap(true);layout->addWidget(reason);
                auto *target=new QPlainTextEdit(visiblePath(qs(q.destination_path())),&report);target->setObjectName("storageStaticRefusalTarget");target->setReadOnly(true);target->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);target->setAccessibleName(tr("本次原选输出目标"));layout->addWidget(target);
                auto *state=label(tr("本次未取得已核验输出回执。不切换目标，不自动重试或清理；原计划已失效。需要继续时，关闭后重新核验和明确选择。"));state->setObjectName("storageStaticRefusalState");state->setWordWrap(true);layout->addWidget(state);
                auto *close=button(tr("关闭"));close->setObjectName("storageStaticRefusalClose");layout->addWidget(close);connect(close,&QPushButton::clicked,&report,&QDialog::reject);report.exec();
            }
            if(kind==Kind::StorageStreamPublish)setStatus(qs(r.failure().message())+tr("\n未完成本次有效迁移流输出；任何不完整候选不得使用。"));
            if(kind==Kind::MaintenancePrunePacked&&!cancellationRequested&&hasRepo_&&pages_->currentWidget()==historyPage_){
                const auto &q=finished.request.maintenance_prune_packed();
                if(q.bind_observation()&&!pending_&&finished.maintenancePruneNavigation==maintenancePruneNavigation_&&q.tree_id()==repo_.tree_id()&&QRegularExpression("^[0-9a-f]{64}$").match(qs(q.expected_observation_id())).hasMatch())showMaintenancePruneObservationStale(q);
            }
            if(kind==Kind::SelectedStreamTarget&&r.failure().code()==gitdock::v1::STALE_CONTEXT&&!finished.request.selected_stream_target().expected_observation_id().empty()&&hasRepo_&&finished.request.selected_stream_target().tree_id()==repo_.tree_id()&&pages_->currentWidget()==historyPage_)
                showSelectedStreamTargetStale(finished.request.selected_stream_target());

            if(kind==Kind::AdvancedLog&&advancedLogPresentationCurrent(finished))
                showTerminalSessions(finished.request.advanced_log().session_id());
            if(kind==Kind::LinkedStageGuard&&hasRepo_&&finished.request.linked_stage_guard().tree_id()==repo_.tree_id()){
                QDialog blocker(this);blocker.setWindowTitle(tr("关联工作树暂存请求已阻止"));blocker.resize(660,300);
                auto *layout=column(&blocker);auto *text=label(
                    r.failure().code()==gitdock::v1::BUSY?tr("当前工作树索引占用，持有者无法核实。没有暂存，不自动删除锁。外部释放后重新读取并选择；不会重放。"):
                    r.failure().code()==gitdock::v1::STALE_CONTEXT?tr("选区已失效。重新读取索引和文件并选择；不会重放。"):
                    tr("关联工作树暂存写入尚不支持，未执行。这里只提供原始字节选区及占用核查。"));
                text->setObjectName("linkedStageBlockerText");text->setWordWrap(true);layout->addWidget(text);layout->addStretch();
                auto *close=button(tr("返回（需重新读取）"));close->setObjectName("linkedStageBlockerClose");layout->addWidget(close);connect(close,&QPushButton::clicked,&blocker,&QDialog::accept);blocker.exec();
            }
            if(kind==Kind::TextConflict&&hasRepo_&&(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)&&finished.request.text_conflict().tree_id()==repo_.tree_id()&&
                finished.request.text_conflict().choice()==gitdock::v1::TEXT_CONFLICT_MANUAL)showTextConflictFailure(finished.request.text_conflict(),qs(r.failure().message()));
            if(kind==Kind::OrdinaryManualConflictReview&&hasRepo_&&(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)&&finished.request.ordinary_manual_conflict_review().tree_id()==repo_.tree_id()){
                gitdock::v1::TextConflictQuery retained;retained.set_draft(finished.request.ordinary_manual_conflict_review().draft_utf8_lf());showTextConflictFailure(retained,qs(r.failure().message()));
            }
            if(kind==Kind::RawWorktreePrepare)ordinaryStageIntent_.reset();
            if(kind==Kind::OrdinaryTwoLayerPrepare||kind==Kind::OrdinaryTwoLayerRead){ordinaryTwoLayerEpoch_=0;ordinaryTwoLayerIndexOid_.clear();}
            if((kind==Kind::UnbornStageConfirm||kind==Kind::UnbornUnstageConfirm)&&r.failure().code()==gitdock::v1::CANCELED&&hasRepo_&&!pending_&&unbornStageReview_&&unbornStageConfirmed_){
                const auto &previous=kind==Kind::UnbornUnstageConfirm?finished.request.unborn_unstage_confirm():finished.request.unborn_stage_confirm();
                if(previous.tree_id()==repo_.tree_id()&&previous.plan_id()==unbornStageReview_->plan_id()){
                    gitdock::v1::Request status;auto *q=kind==Kind::UnbornUnstageConfirm?status.mutable_unborn_unstage_status():status.mutable_unborn_stage_status();q->set_tree_id(previous.tree_id());q->set_plan_id(previous.plan_id());queue({kind==Kind::UnbornUnstageConfirm?Kind::UnbornUnstageStatus:Kind::UnbornStageStatus,std::move(status)});return;
                }
            }
            if(kind==Kind::OrdinaryStagePublicationConfirm&&r.failure().code()==gitdock::v1::CANCELED&&hasRepo_&&!pending_&&ordinaryStagePublicationReview_&&ordinaryStagePublicationConfirmed_){
                const auto &q=finished.request.ordinary_stage_publication_confirm();
                if(q.tree_id()==repo_.tree_id()&&q.plan_id()==ordinaryStagePublicationReview_->plan_id()){
                    // Same-generation canceled actual write: independently
                    // read its durable terminal outcome, never reopen consent.
                    gitdock::v1::Request status;auto *v=status.mutable_ordinary_stage_publication_status();v->set_tree_id(q.tree_id());v->set_plan_id(q.plan_id());
                    queue({Kind::OrdinaryStagePublicationStatus,std::move(status)});
                }
            }
            if((kind==Kind::PreviewOldObjectMetadata||kind==Kind::PreviewNewObjectMetadata)&&pages_->currentWidget()==previewPage_&&!previewStaged_&&previewMetadataChange_){
                auto *side=kind==Kind::PreviewNewObjectMetadata?previewNewMetadata_:previewOldMetadata_;
                side->setText(tr("未核验对象大小；没有读取或展示正文。可重新核对。"));
            }
            if(kind==Kind::RepositoryStructure&&pages_->currentWidget()==structurePage_){if(finished.request.repository_structure().capture_associated_catalog())structureCatalogStale_=true;retireRepositoryStructure(false,false);structureStatus_->setText(qs(r.failure().message()));}
            if(kind==Kind::Hello) {handshaken_=false;pendingOpen_.clear();pendingInit_.reset();relocateFrom_.clear();}
            if(kind==Kind::Open) {firstCommitRemotePending_.reset();relocateFrom_.clear();hasRepo_=false;setHeaderIdentity(repoName_,tr("未打开仓库"));setHeaderIdentity(branchName_,QStringLiteral("—"));}
            if(kind==Kind::History) {
                firstCommitRemotePending_.reset();historyBanner_->setText(qs(r.failure().message()));
                if(r.failure().code()==gitdock::v1::STALE_CONTEXT) more_=false;
            }
            if(kind==Kind::Index) historyBanner_->setText(qs(r.failure().message()));
            if(kind==Kind::Detail) detailDirection_->setText(qs(r.failure().message()));
            if(kind==Kind::HistoryEditPreview&&pages_->currentWidget()==historyPage_)QMessageBox::information(this,tr("拆分预览不可用"),qs(r.failure().message())+tr("。当前未更改任何引用；可使用分支比较中的交互式变基草稿。"));
            if((kind==Kind::ReplayBasePreview||kind==Kind::ReplayRangePreview)&&pages_->currentWidget()==historyPage_)showReplayFailure(qs(r.failure().message()));
            if((kind==Kind::NativeHistorySplit||kind==Kind::NativeReplay)&&pages_->currentWidget()==historyPage_)QMessageBox::information(this,tr("私有实验性预演未完成"),qs(r.failure().message())+tr("。没有可应用的结果；未开放源仓库写入。"));
            if(kind==Kind::Staged) {
                stagedBanner_->setText(qs(r.failure().message()));
                // The explicit guide index query independently rechecks live
                // HEAD. An externally created first commit makes that old
                // unborn snapshot invalid; only reopen/read, never write.
                if(r.failure().code()==gitdock::v1::STALE_CONTEXT&&unbornGuideObserved_&&unbornGuideEligible()&&pages_->currentWidget()==unbornGuidePage_&&!pending_){
                    openTrusted(authorizedPath_);return;
                }
            }
            if(kind==Kind::History){unbornGuideAutoPending_=false;unbornGuideObserved_=false;}
            if(kind==Kind::CommitReview && pages_->currentWidget()==workspacePage_) {
                stagedBanner_->setText(qs(r.failure().message())+tr("。草稿保留在本次会话内，请刷新暂存区后重试。"));
                if(r.failure().code()==gitdock::v1::STALE_CONTEXT)stagedList_.Clear();
            }
            if(kind==Kind::StageCandidate)stageCandidateFailure(finished.request.stage_candidate(),r.failure());
            if(kind==Kind::RefreshInventory || kind==Kind::Tracked || kind==Kind::WorktreePreview || kind==Kind::WorktreeStatus)
                worktreeFailure(finished,r.failure());
            const bool canSuspend=kind==Kind::UnstageDraft || kind==Kind::UnstageRecheck ||
                (kind==Kind::StagedPreview && finished.request.has_unstage_preview() &&
                 finished.request.unstage_preview().offset()!=0);
            if(canSuspend && r.failure().code()==gitdock::v1::BUSY && currentDraft() && previewModel_.suspendDraft()) {
                draftResult_->clear();
                previewStatus_->setText(tr("索引被占用，已保留当前选区。请等待其他操作结束，再点击「重新检查索引」。不会自动移除锁。"));
            } else if(kind==Kind::UnstageDraft && r.failure().code()==gitdock::v1::INVALID_REQUEST) {
                draftResult_->setText(qs(r.failure().message()));
            } else if(kind==Kind::Preview||kind==Kind::StagedPreview||kind==Kind::UnstageDraft||kind==Kind::UnstageRecheck) {
                if(kind!=Kind::Preview||r.failure().code()==gitdock::v1::STALE_CONTEXT) resetPreviewRows();
                if(kind!=Kind::Preview&&(r.failure().code()==gitdock::v1::STALE_CONTEXT||
                        r.failure().code()==gitdock::v1::BUSY)){
                    clearStaged();previewStagedSnapshot_.clear();
                    previewBack_->setText(tr("返回工作区"));
                    previewStatus_->setText(qs(r.failure().message())+tr("。请返回工作区重新刷新。"));
                } else previewStatus_->setText(qs(r.failure().message()));
            }
        }
        if(!responseMatched&&(kind==Kind::EnrollmentPreflight&&r.has_enrollment_preflight()&&hasRepo_&&r.enrollment_preflight().tree_id()==repo_.tree_id())){responseMatched=true;
            showEnrollmentPreflight(r.enrollment_preflight());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryAssociationPrepare&&r.has_ordinary_association_plan()&&hasRepo_&&r.ordinary_association_plan().tree_id()==repo_.tree_id()&&r.ordinary_association_plan().tree_id()==finished.request.ordinary_association_prepare().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showOrdinaryAssociationPlan(r.ordinary_association_plan(),finished.request.ordinary_association_prepare(),r.request_id());
            else if(r.ordinary_association_plan().receipt_id().size()==32)retireScopedReadReceipt(r.request_id());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryAssociationRead&&r.has_ordinary_association_observation()&&hasRepo_&&r.ordinary_association_observation().tree_id()==repo_.tree_id()&&r.ordinary_association_observation().tree_id()==finished.request.ordinary_association_read().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showOrdinaryAssociationObservation(r.ordinary_association_observation(),finished.request.ordinary_association_read());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryUpstreamPrepare&&r.has_ordinary_upstream_plan()&&hasRepo_&&r.ordinary_upstream_plan().tree_id()==repo_.tree_id()&&r.ordinary_upstream_plan().tree_id()==finished.request.ordinary_upstream_prepare().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showOrdinaryUpstreamPlan(r.ordinary_upstream_plan(),finished.request.ordinary_upstream_prepare(),r.request_id());
            else if(r.ordinary_upstream_plan().receipt_id().size()==32)retireScopedReadReceipt(r.request_id());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryUpstreamRead&&r.has_ordinary_upstream_observation()&&hasRepo_&&r.ordinary_upstream_observation().tree_id()==repo_.tree_id()&&r.ordinary_upstream_observation().tree_id()==finished.request.ordinary_upstream_read().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showOrdinaryUpstreamObservation(r.ordinary_upstream_observation(),finished.request.ordinary_upstream_read());
        }
        if(!responseMatched&&(kind==Kind::SelectedAuthPrepare&&r.has_selected_auth_plan()&&hasRepo_&&r.selected_auth_plan().tree_id()==repo_.tree_id()&&r.selected_auth_plan().tree_id()==finished.request.selected_auth_prepare().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showSelectedAuthPlan(r.selected_auth_plan(),finished.request.selected_auth_prepare());
        }
        if(!responseMatched&&(kind==Kind::SelectedAuthRun&&r.has_selected_auth_observation()&&hasRepo_&&r.selected_auth_observation().tree_id()==repo_.tree_id()&&r.selected_auth_observation().tree_id()==finished.request.selected_auth_run().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showSelectedAuthObservation(r.selected_auth_observation(),finished.request.selected_auth_run());
        }
        if(!responseMatched&&(kind==Kind::PrivateAuth&&r.has_private_auth()&&hasRepo_&&r.private_auth().tree_id()==repo_.tree_id()&&r.private_auth().tree_id()==finished.request.private_auth().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showPrivateAuth(r.private_auth());
        }
        if(!responseMatched&&(kind==Kind::TransportSecurity&&r.has_transport_security()&&hasRepo_&&
                  r.transport_security().tree_id()==repo_.tree_id()&&
                  r.transport_security().tree_id()==finished.request.transport_security().tree_id()&&
                  r.transport_security().kind()==finished.request.transport_security().kind()&&
                  r.transport_security().remote_name()==finished.request.transport_security().remote_name())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showTransportSecurity(r.transport_security());
        }
        if(!responseMatched&&(kind==Kind::ConnectionSecurity&&r.has_connection_security()&&hasRepo_&&
                  r.connection_security().tree_id()==repo_.tree_id()&&
                  r.connection_security().tree_id()==finished.request.connection_security().tree_id()&&
                  r.connection_security().kind()==finished.request.connection_security().kind()&&
                  r.connection_security().cache_draft_seconds()==finished.request.connection_security().cache_draft_seconds()&&
                  r.connection_security().has_component_cache_scope()==finished.request.connection_security().verify_component_cache_scope())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_&&(!cancellationRequested||(!finished.componentCredentialSettings&&r.connection_security().kind()>2)))showConnectionSecurity(r.connection_security(),finished.componentCacheReturn);
        }
        if(!responseMatched&&(kind==Kind::UnbornUnstagePreview&&r.has_unborn_unstage_preview())){responseMatched=true;
            if(!unbornStageRemoving_)return;gitdock::v1::UnbornStagePreviewQuery q;*q.mutable_selection()=finished.request.unborn_unstage_preview().selection();q.set_explicitly_read_new_file(finished.request.unborn_unstage_preview().explicitly_read_staged_and_live());showUnbornStagePreview(r.unborn_unstage_preview(),q,r.request_id());
        }
        if(!responseMatched&&(kind==Kind::UnbornUnstageReview&&r.has_unborn_unstage_review())){responseMatched=true;
            if(unbornStageRemoving_)showUnbornStageReview(r.unborn_unstage_review(),finished.request.unborn_unstage_review());
        }
        if(!responseMatched&&(kind==Kind::UnbornUnstageBackup&&r.has_unborn_unstage_backup())){responseMatched=true;
            if(unbornStageRemoving_)showUnbornStageBackup(r.unborn_unstage_backup(),finished.request.unborn_unstage_backup());
        }
        if(!responseMatched&&(kind==Kind::UnbornUnstageConfirm&&r.has_unborn_unstage_confirm())){responseMatched=true;
            const auto &q=finished.request.unborn_unstage_confirm();if(unbornStageRemoving_)showUnbornStageStatus(r.unborn_unstage_confirm(),q.tree_id(),q.plan_id());
        }
        if(!responseMatched&&(kind==Kind::UnbornUnstageStatus&&r.has_unborn_unstage_status())){responseMatched=true;
            const auto &q=finished.request.unborn_unstage_status();if(unbornStageRemoving_)showUnbornStageStatus(r.unborn_unstage_status(),q.tree_id(),q.plan_id());
        }
        if(!responseMatched&&(kind==Kind::UnbornSharedRuleReview&&r.has_unborn_shared_rule_review())){responseMatched=true;
            showUnbornSharedRuleReview(r.unborn_shared_rule_review(),finished.request.unborn_shared_rule_review(),r.request_id());
        }
        if(!responseMatched&&(kind==Kind::UnbornStagePreview&&r.has_unborn_stage_preview())){responseMatched=true;
            if(!unbornStageRemoving_)showUnbornStagePreview(r.unborn_stage_preview(),finished.request.unborn_stage_preview(),r.request_id());
        }
        if(!responseMatched&&(kind==Kind::UnbornStageReview&&r.has_unborn_stage_review())){responseMatched=true;
            if(!unbornStageRemoving_)showUnbornStageReview(r.unborn_stage_review(),finished.request.unborn_stage_review());
        }
        if(!responseMatched&&(kind==Kind::UnbornStageBackup&&r.has_unborn_stage_backup())){responseMatched=true;
            if(!unbornStageRemoving_)showUnbornStageBackup(r.unborn_stage_backup(),finished.request.unborn_stage_backup());
        }
        if(!responseMatched&&(kind==Kind::UnbornStageConfirm&&r.has_unborn_stage_confirm())){responseMatched=true;
            const auto &q=finished.request.unborn_stage_confirm();if(!unbornStageRemoving_)showUnbornStageStatus(r.unborn_stage_confirm(),q.tree_id(),q.plan_id());
        }
        if(!responseMatched&&(kind==Kind::UnbornStageStatus&&r.has_unborn_stage_status())){responseMatched=true;
            const auto &q=finished.request.unborn_stage_status();if(!unbornStageRemoving_)showUnbornStageStatus(r.unborn_stage_status(),q.tree_id(),q.plan_id());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryStagePreview&&r.has_ordinary_stage_preview())){responseMatched=true;
            showOrdinaryStagePreview(r.ordinary_stage_preview(),finished.request.ordinary_stage_preview(),r.request_id());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryStageBuild&&r.has_ordinary_stage_candidate())){responseMatched=true;
            showOrdinaryStageCandidate(r.ordinary_stage_candidate(),finished.request.ordinary_stage_build());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryStagePublicationReview&&r.has_ordinary_stage_publication_review())){responseMatched=true;
            showOrdinaryStagePublicationReview(r.ordinary_stage_publication_review(),finished.request.ordinary_stage_publication_review());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryStagePublicationBackup&&r.has_ordinary_stage_publication_backup())){responseMatched=true;
            showOrdinaryStagePublicationBackup(r.ordinary_stage_publication_backup(),finished.request.ordinary_stage_publication_backup());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryStagePublicationConfirm&&r.has_ordinary_stage_publication_confirm())){responseMatched=true;
            const auto &q=finished.request.ordinary_stage_publication_confirm();showOrdinaryStagePublicationStatus(r.ordinary_stage_publication_confirm(),q.tree_id(),q.plan_id());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryStagePublicationStatus&&r.has_ordinary_stage_publication_status())){responseMatched=true;
            const auto &q=finished.request.ordinary_stage_publication_status();showOrdinaryStagePublicationStatus(r.ordinary_stage_publication_status(),q.tree_id(),q.plan_id());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryTwoLayerPrepare&&r.has_raw_worktree_plan())){responseMatched=true;
            showOrdinaryTwoLayerPlan(r.raw_worktree_plan(),finished.request.raw_worktree_prepare(),r.request_id());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryTwoLayerRead&&r.has_ordinary_two_layer())){responseMatched=true;
            showOrdinaryTwoLayerRead(r.ordinary_two_layer(),finished.request.ordinary_two_layer());
        }
        if(!responseMatched&&(kind==Kind::RawWorktreePrepare&&r.has_raw_worktree_plan())){responseMatched=true;
            showRawWorktreePlan(r.raw_worktree_plan(),finished.request.raw_worktree_prepare(),r.request_id());
        }
        if(!responseMatched&&(kind==Kind::RawWorktreeRead&&r.has_raw_worktree_read())){responseMatched=true;
            showRawWorktreeRead(r.raw_worktree_read(),finished.request.raw_worktree_read());
        }
        if(!responseMatched&&(kind==Kind::StageCandidate&&r.has_stage_candidate()&&pages_->currentWidget()==worktreePage_&&hasRepo_)){responseMatched=true;
            showStageCandidate(r.stage_candidate(),finished.request.stage_candidate());
        }
        if(!responseMatched&&(kind==Kind::BackupInspect&&r.has_backup_inspect()&&hasRepo_&&
                  r.backup_inspect().tree_id()==repo_.tree_id()&&r.backup_inspect().tree_id()==finished.request.backup_inspect().tree_id())){responseMatched=true;
            showBackupInspection(r.backup_inspect(),finished.request.backup_inspect());
        }
        if(!responseMatched&&(kind==Kind::BackupRestorePrecheck&&r.has_backup_restore_precheck()&&hasRepo_&&
                  r.backup_restore_precheck().has_backup()&&r.backup_restore_precheck().backup().tree_id()==repo_.tree_id()&&
                  r.backup_restore_precheck().backup().tree_id()==finished.request.backup_restore_precheck().tree_id()&&
                  r.backup_restore_precheck().backup().manifest_digest()==finished.request.backup_restore_precheck().expected_manifest_digest())){responseMatched=true;
            showBackupPrecheck(r.backup_restore_precheck());
        }
        if(!responseMatched&&(kind==Kind::WriteOccupancy && r.has_write_occupancy() && hasRepo_ &&
                  r.write_occupancy().tree_id()==repo_.tree_id()&&r.write_occupancy().tree_id()==finished.request.write_occupancy().tree_id())){responseMatched=true;
            const auto &v=r.write_occupancy();QString reason;
            switch(v.state()){
            case gitdock::v1::WRITE_OCCUPANCY_STATE_ABSENT:
                reason=tr("本次检查未检测到索引锁。请重新读取索引与文件、重新确认原操作；本检查不会自动继续写入。");break;
            case gitdock::v1::WRITE_OCCUPANCY_STATE_PRESENT:
                reason=v.regular_lock_file()?tr("当前工作树检测到 index.lock 文件；无法据此判断持有进程或锁是否陈旧。"):
                    tr("当前工作树检测到 index.lock 路径，类型不是普通文件；不跟随或读取。");
                reason+=tr("\n继续阻止写入，请等待并重新检查。GitDock 不删除锁文件。");break;
            default:reason=tr("未能核实索引锁状态。继续暂停；请重新打开仓库或重新检查，不会自动修改。");break;
            }
            QMessageBox::information(this,tr("仓库写入占用"),reason);
        }
        if(!responseMatched&&((kind==Kind::TrackingDraft && r.has_tracking_draft())||(kind==Kind::CommitAncestors && r.has_commit_ancestors()))){responseMatched=true;
            showFixedGraph(finished.request,r);
        }
        if(!responseMatched&&(kind==Kind::MaintenanceSpace&&r.has_maintenance_space()&&r.maintenance_space().tree_id()==repo_.tree_id()&&r.maintenance_space().tree_id()==finished.request.maintenance_space().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMaintenanceSpace(r.maintenance_space());
        }
        if(!responseMatched&&((kind==Kind::IgnoreEditorOpen&&r.has_ignore_editor_open())||(kind==Kind::IgnoreEditorAdvance&&r.has_ignore_editor_advance()))){responseMatched=true;
            const auto &v=kind==Kind::IgnoreEditorOpen?r.ignore_editor_open():r.ignore_editor_advance();
            const bool same=v.tree_id()==repo_.tree_id()&&!v.session_id().empty()&&!v.snapshot().empty()&&
                (kind==Kind::IgnoreEditorOpen?v.tree_id()==finished.request.ignore_editor_open().tree_id():v.session_id()==finished.request.ignore_editor_advance().session_id());
            if(same){if(ignoreEditorDraft_.session_id()!=v.session_id())ignoreEditorDraft_.Clear();ignoreEditorState_=v;if(pages_->currentWidget()==historyPage_)showIgnoreEditor(v);}
        }
        if(!responseMatched&&(kind==Kind::IgnoreEditorPreview&&r.has_ignore_editor_preview()&&r.ignore_editor_preview().tree_id()==repo_.tree_id()&&r.ignore_editor_preview().session_id()==finished.request.ignore_editor_preview().session_id()&&r.ignore_editor_preview().snapshot()==finished.request.ignore_editor_preview().snapshot()&&r.ignore_editor_preview().target()==finished.request.ignore_editor_preview().target())){responseMatched=true;
            ignoreEditorDraft_=finished.request.ignore_editor_preview();if(pages_->currentWidget()==historyPage_)showIgnoreEditorPreview(r.ignore_editor_preview());
        }
        if(!responseMatched&&(kind==Kind::IgnoreEditorSave&&r.has_ignore_editor_save()&&r.ignore_editor_save().tree_id()==repo_.tree_id()&&r.ignore_editor_save().session_id()==finished.request.ignore_editor_save().input().session_id()&&r.ignore_editor_save().plan_digest()==finished.request.ignore_editor_save().plan_digest()&&r.ignore_editor_save().has_state())){responseMatched=true;
            ignoreEditorState_=r.ignore_editor_save().state();ignoreEditorDraft_.Clear();if(pages_->currentWidget()==historyPage_)showIgnoreEditorSave(r.ignore_editor_save());
        }
        if(!responseMatched&&(kind==Kind::UndoPreflight&&r.has_undo_preflight()&&r.undo_preflight().tree_id()==repo_.tree_id()&&r.undo_preflight().kind()==finished.request.undo_preflight().kind()&&r.undo_preflight().commit_oid()==finished.request.undo_preflight().commit_oid()&&r.undo_preflight().head_oid()==finished.request.undo_preflight().head_oid())){responseMatched=true;
            const auto &v=r.undo_preflight();const auto &q=finished.request.undo_preflight();
            if(pages_->currentWidget()==historyPage_){if(q.expected_digest().empty())showUndoPreflight(v);
                else if(v.digest()==q.expected_digest()&&v.preview_available()&&v.has_preview()&&v.preview().head_oid()==repo_.head_oid())showCommitReplayPreview(v.preview(),true);}
        }
        if(!responseMatched&&(kind==Kind::UndoBackup&&r.has_undo_backup()&&r.undo_backup().tree_id()==repo_.tree_id()&&r.undo_backup().tree_id()==finished.request.undo_backup().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showUndoBackup(r.undo_backup());
        }
        if(!responseMatched&&(kind==Kind::Flow10StashChoices&&r.has_ordinary_stash_choices()&&r.ordinary_stash_choices().tree_id()==repo_.tree_id()&&r.ordinary_stash_choices().tree_id()==finished.request.ordinary_stash_choices().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showFlow10StashChoices(r.ordinary_stash_choices());
        }
        if(!responseMatched&&(kind==Kind::Flow10StashPreview&&r.has_flow10_stash_preview())){responseMatched=true;
            showFlow10StashPreview(finished.request.flow10_stash_preview(),r.flow10_stash_preview());
        }
        if(!responseMatched&&(kind==Kind::Flow08Review&&r.has_flow08_review())){responseMatched=true;
            showFlow08Review(finished.request.flow08_review(),r.flow08_review());
        }
        if(!responseMatched&&(kind==Kind::LinkedStagePreview&&r.has_linked_stage_preview()&&r.linked_stage_preview().tree_id()==repo_.tree_id()&&r.linked_stage_preview().path_key()==finished.request.linked_stage_preview().path_key())){responseMatched=true;
            const auto &v=r.linked_stage_preview();
            if(v.preview_id()==r.request_id()&&v.raw_only()&&!v.execution_allowed()&&v.total_rows()>0&&v.total_rows()<=200&&v.lines_size()==int(v.total_rows())&&pages_->currentWidget()==historyPage_)showLinkedStagePreview(v);
        }
        if(!responseMatched&&(kind==Kind::LinkedStageGuard&&r.has_linked_stage_guard())){responseMatched=true;
            offline(tr("关联工作树写入请求返回了不支持的结果；请重新打开，未确认任何写入"));return;
        }
        if(!responseMatched&&(kind==Kind::OrdinaryUnstageLinesPreview&&r.has_ordinary_unstage_lines_preview()&&r.ordinary_unstage_lines_preview().tree_id()==repo_.tree_id()&&r.ordinary_unstage_lines_preview().path_key()==finished.request.ordinary_unstage_lines_preview().path_key())){responseMatched=true;
            const auto &v=r.ordinary_unstage_lines_preview();
            if(v.preview_id().size()==32&&v.raw_only()&&!v.execution_allowed()&&v.total_rows()>=2&&v.total_rows()<=200&&v.lines_size()==int(v.total_rows())&&pages_->currentWidget()==historyPage_)showOrdinaryUnstageLinesPreview(v);
        }
        if(!responseMatched&&(kind==Kind::OrdinaryUnstageLinesBuild&&r.has_ordinary_unstage_lines_build()&&r.ordinary_unstage_lines_build().tree_id()==repo_.tree_id()&&r.ordinary_unstage_lines_build().preview_id()==finished.request.ordinary_unstage_lines_build().preview_id())){responseMatched=true;
            const auto &v=r.ordinary_unstage_lines_build();
            if(v.plan_id().size()==32&&v.candidate_verified()&&v.source_candidate_exists()&&v.working_file_retained()&&v.selected_rows()==finished.request.ordinary_unstage_lines_build().selected_size()&&v.selected_rows()>0&&v.unselected_rows()>0&&v.selected_rows()+v.unselected_rows()==finished.request.ordinary_unstage_lines_build().total_rows()){
                ordinaryUnstageLinesReview_=v;ordinaryUnstageLinesBackup_.Clear();ordinaryUnstageLinesConfirmed_=false;if(pages_->currentWidget()==historyPage_)showOrdinaryUnstageLinesReview(v);
            }
        }
        if(!responseMatched&&(kind==Kind::OrdinaryUnstageLinesBackup&&r.has_ordinary_unstage_lines_backup()&&r.ordinary_unstage_lines_backup().tree_id()==repo_.tree_id()&&r.ordinary_unstage_lines_backup().plan_id()==finished.request.ordinary_unstage_lines_backup().plan_id())){responseMatched=true;
            const auto &v=r.ordinary_unstage_lines_backup();if(v.independently_verified()&&v.challenge().size()==32&&v.receipt_digest().size()==32&&v.backup_digest().size()==32){
                ordinaryUnstageLinesBackup_=v;if(pages_->currentWidget()==historyPage_)showOrdinaryUnstageLinesBackup(v);}
        }
        if(!responseMatched&&((kind==Kind::OrdinaryUnstageLinesConfirm&&r.has_ordinary_unstage_lines_confirm())||(kind==Kind::OrdinaryUnstageLinesStatus&&r.has_ordinary_unstage_lines_status()))){responseMatched=true;
            const auto &v=kind==Kind::OrdinaryUnstageLinesConfirm?r.ordinary_unstage_lines_confirm():r.ordinary_unstage_lines_status();
            const auto &id=kind==Kind::OrdinaryUnstageLinesConfirm?finished.request.ordinary_unstage_lines_confirm().plan_id():finished.request.ordinary_unstage_lines_status().plan_id();
            if(v.tree_id()==repo_.tree_id()&&v.plan_id()==id&&v.plan_id()==ordinaryUnstageLinesReview_.plan_id()&&pages_->currentWidget()==historyPage_)showOrdinaryUnstageLinesStatus(v);
        }
        if(!responseMatched&&(kind==Kind::OrdinaryUnstageReview&&r.has_ordinary_unstage_review()&&r.ordinary_unstage_review().tree_id()==repo_.tree_id()&&r.ordinary_unstage_review().path_key()==finished.request.ordinary_unstage_review().path_key())){responseMatched=true;
            const auto &v=r.ordinary_unstage_review();
            if(v.plan_id().size()==32&&v.existing_head_blob_verified()&&v.entries_before()==v.entries_after()&&!v.candidate_oid().empty()&&v.candidate_oid()!=v.index_oid()&&v.candidate_verified()&&v.working_file_retained()){
                ordinaryUnstageReview_=v;ordinaryUnstageBackup_.Clear();ordinaryUnstageConfirmed_=false;if(pages_->currentWidget()==historyPage_)showOrdinaryUnstageReview(v);
            }
        }
        if(!responseMatched&&(kind==Kind::OrdinaryUnstageBackup&&r.has_ordinary_unstage_backup()&&r.ordinary_unstage_backup().tree_id()==repo_.tree_id()&&r.ordinary_unstage_backup().plan_id()==finished.request.ordinary_unstage_backup().plan_id())){responseMatched=true;
            const auto &v=r.ordinary_unstage_backup();if(v.independently_verified()&&v.challenge().size()==32&&v.receipt_digest().size()==32&&v.backup_digest().size()==32){
                ordinaryUnstageBackup_=v;if(pages_->currentWidget()==historyPage_)showOrdinaryUnstageBackup(v);}
        }
        if(!responseMatched&&((kind==Kind::OrdinaryUnstageConfirm&&r.has_ordinary_unstage_confirm())||(kind==Kind::OrdinaryUnstageStatus&&r.has_ordinary_unstage_status()))){responseMatched=true;
            const auto &v=kind==Kind::OrdinaryUnstageConfirm?r.ordinary_unstage_confirm():r.ordinary_unstage_status();
            const auto &id=kind==Kind::OrdinaryUnstageConfirm?finished.request.ordinary_unstage_confirm().plan_id():finished.request.ordinary_unstage_status().plan_id();
            if(v.tree_id()==repo_.tree_id()&&v.plan_id()==id&&v.plan_id()==ordinaryUnstageReview_.plan_id()&&pages_->currentWidget()==historyPage_)showOrdinaryUnstageStatus(v);
        }
        if(!responseMatched&&(kind==Kind::OrdinaryMoveReview&&r.has_ordinary_move_review())){responseMatched=true;showOrdinaryMoveReview(finished.request.ordinary_move_review(),r.ordinary_move_review());}
        if(!responseMatched&&(kind==Kind::OrdinaryMoveBackup&&r.has_ordinary_move_backup())){responseMatched=true;showOrdinaryMoveBackup(finished.request.ordinary_move_backup(),r.ordinary_move_backup());}
        if(!responseMatched&&(kind==Kind::OrdinaryMoveRecheck&&r.has_ordinary_move_recheck())){responseMatched=true;showOrdinaryMoveRecheck(finished.request.ordinary_move_recheck(),r.ordinary_move_recheck());}
        if(!responseMatched&&(kind==Kind::OrdinaryFileDeleteReview&&r.has_ordinary_file_delete_review())){responseMatched=true;
            const auto &v=r.ordinary_file_delete_review();const auto &q=finished.request.ordinary_file_delete_review();
            if(v.has_query()&&v.query().SerializeAsString()==q.SerializeAsString()&&q.tree_id()==repo_.tree_id()&&v.plan_id().size()==32&&v.index_live_equal()&&v.private_delete_verified()&&v.raw_index_unchanged()&&!v.execution_allowed()){
                ordinaryFileDeleteReview_=v;ordinaryFileDeleteBackup_.Clear();if(pages_->currentWidget()==historyPage_)showOrdinaryFileDeleteReview(v);
            }
        }
        if(!responseMatched&&(kind==Kind::OrdinaryFileDeleteBackup&&r.has_ordinary_file_delete_backup())){responseMatched=true;
            const auto &v=r.ordinary_file_delete_backup();const auto &q=finished.request.ordinary_file_delete_backup();
            if(v.tree_id()==repo_.tree_id()&&v.tree_id()==q.tree_id()&&v.plan_id()==q.plan_id()&&v.plan_id()==ordinaryFileDeleteReview_.plan_id()&&v.vault_directory()==q.vault_directory()&&v.independently_verified()&&v.private_delete_verified()&&v.receipt_digest().size()==32&&v.backup_digest().size()==32){
                ordinaryFileDeleteBackup_=v;if(pages_->currentWidget()==historyPage_)showOrdinaryFileDeleteBackup(v);
            }
        }
        if(!responseMatched&&(kind==Kind::OrdinaryFileDeleteRecheck&&r.has_ordinary_file_delete_recheck())){responseMatched=true;
            const auto &v=r.ordinary_file_delete_recheck();const auto &q=finished.request.ordinary_file_delete_recheck();
            if(v.tree_id()==repo_.tree_id()&&v.tree_id()==q.tree_id()&&v.plan_id()==q.plan_id()&&v.plan_id()==ordinaryFileDeleteBackup_.plan_id()&&v.backup_verified()&&!v.execution_allowed()&&pages_->currentWidget()==historyPage_)showOrdinaryFileDeleteRecheck(v);
        }
        if(!responseMatched&&(kind==Kind::OrdinaryFileDeleteCancel&&r.has_ordinary_file_delete_cancel())){responseMatched=true;
            const auto &v=r.ordinary_file_delete_cancel();const auto &q=finished.request.ordinary_file_delete_cancel();
            if(v.tree_id()==q.tree_id()&&v.plan_id()==q.plan_id()&&v.backup_retained()&&!v.execution_allowed()&&!v.cancel_relative_path().empty())showOrdinaryFileDeleteCanceled(v);
        }
        if(!responseMatched&&(kind==Kind::OrdinaryCleanReview&&r.has_ordinary_clean_review())){responseMatched=true;
            const auto &v=r.ordinary_clean_review();if(v.has_query()&&v.query().SerializeAsString()==finished.request.ordinary_clean_review().SerializeAsString()&&v.query().tree_id()==repo_.tree_id()&&!v.execution_allowed()&&v.plan_id().size()==32&&v.rows_size()<=128){
                ordinaryCleanReview_=v;ordinaryCleanBackup_.Clear();if(pages_->currentWidget()==historyPage_)showOrdinaryCleanReview(v);
            }
        }
        if(!responseMatched&&(kind==Kind::OrdinaryCleanBackup&&r.has_ordinary_clean_backup())){responseMatched=true;
            const auto &v=r.ordinary_clean_backup();const auto &q=finished.request.ordinary_clean_backup();
            if(v.tree_id()==repo_.tree_id()&&v.tree_id()==q.tree_id()&&v.plan_id()==q.plan_id()&&v.plan_id()==ordinaryCleanReview_.plan_id()&&v.vault_directory()==q.vault_directory()&&v.independently_verified()&&v.receipt_digest().size()==32&&v.backup_digest().size()==32){
                ordinaryCleanBackup_=v;if(pages_->currentWidget()==historyPage_)showOrdinaryCleanBackup(v);
            }
        }
        if(!responseMatched&&(kind==Kind::OrdinaryCleanRecheck&&r.has_ordinary_clean_recheck())){responseMatched=true;
            const auto &v=r.ordinary_clean_recheck();const auto &q=finished.request.ordinary_clean_recheck();
            if(v.tree_id()==repo_.tree_id()&&v.tree_id()==q.tree_id()&&v.plan_id()==q.plan_id()&&v.plan_id()==ordinaryCleanBackup_.plan_id()&&v.backup_verified()&&!v.execution_allowed()&&v.rows_size()<=128&&v.added_size()<=128&&v.removed_size()<=128&&v.changed_size()<=128&&pages_->currentWidget()==historyPage_)showOrdinaryCleanRecheck(v);
        }
        if(!responseMatched&&(kind==Kind::OrdinaryCleanCancel&&r.has_ordinary_clean_cancel())){responseMatched=true;
            const auto &v=r.ordinary_clean_cancel();const auto &q=finished.request.ordinary_clean_cancel();
            if(v.tree_id()==q.tree_id()&&v.plan_id()==q.plan_id()&&v.backup_retained()&&!v.execution_allowed()&&!v.cancel_relative_path().empty())showOrdinaryCleanCanceled(v);
        }
        if(!responseMatched&&(kind==Kind::OrdinaryUntrackReview&&r.has_ordinary_untrack_review()&&r.ordinary_untrack_review().tree_id()==repo_.tree_id()&&r.ordinary_untrack_review().path_key()==finished.request.ordinary_untrack_review().path_key())){responseMatched=true;
            const auto &v=r.ordinary_untrack_review();
            if(v.plan_id().size()==32&&v.raw_equal_head_index_live()&&v.candidate_verified()&&v.working_file_retained()){
                ordinaryUntrackReview_=v;ordinaryUntrackBackup_.Clear();ordinaryUntrackConfirmed_=false;if(pages_->currentWidget()==historyPage_)showOrdinaryUntrackReview(v);
            }
        }
        if(!responseMatched&&(kind==Kind::OrdinaryUntrackBackup&&r.has_ordinary_untrack_backup()&&r.ordinary_untrack_backup().tree_id()==repo_.tree_id()&&r.ordinary_untrack_backup().plan_id()==finished.request.ordinary_untrack_backup().plan_id())){responseMatched=true;
            const auto &v=r.ordinary_untrack_backup();if(v.independently_verified()&&v.challenge().size()==32&&v.receipt_digest().size()==32&&v.backup_digest().size()==32){
                ordinaryUntrackBackup_=v;if(pages_->currentWidget()==historyPage_)showOrdinaryUntrackBackup(v);}
        }
        if(!responseMatched&&((kind==Kind::OrdinaryUntrackConfirm&&r.has_ordinary_untrack_confirm())||(kind==Kind::OrdinaryUntrackStatus&&r.has_ordinary_untrack_status()))){responseMatched=true;
            const auto &v=kind==Kind::OrdinaryUntrackConfirm?r.ordinary_untrack_confirm():r.ordinary_untrack_status();
            const auto &id=kind==Kind::OrdinaryUntrackConfirm?finished.request.ordinary_untrack_confirm().plan_id():finished.request.ordinary_untrack_status().plan_id();
            if(v.tree_id()==repo_.tree_id()&&v.plan_id()==id&&v.plan_id()==ordinaryUntrackReview_.plan_id()&&pages_->currentWidget()==historyPage_)showOrdinaryUntrackStatus(v);
        }
        if(!responseMatched&&(kind==Kind::OrdinaryManualConflictReview&&r.has_ordinary_manual_conflict_review())){responseMatched=true;
            const auto &v=r.ordinary_manual_conflict_review();const auto &q=finished.request.ordinary_manual_conflict_review();
            const auto len=repo_.object_format()=="sha256"?64u:40u;
            bool exact=v.tree_id()==repo_.tree_id()&&v.tree_id()==q.tree_id()&&v.snapshot_id()==q.snapshot_id()&&v.path_key()==q.path_key()
                &&v.expected_stage_oids_size()==3&&q.expected_stage_oids_size()==3&&v.plan_id().size()==32&&v.live_exact()&&v.candidate_verified()&&v.new_blob_required()
                &&v.sha256()==QCryptographicHash::hash(QByteArray::fromStdString(q.draft_utf8_lf()),QCryptographicHash::Sha256).toStdString()&&v.bytes()==q.draft_utf8_lf().size()
                &&v.head_oid()==repo_.head_oid()&&v.candidate_oid().size()==len&&v.candidate_oid().find_first_not_of("0123456789abcdef")==std::string::npos
                &&(v.mode()==0644||v.mode()==0755)&&v.conflicts_before()>0&&v.conflicts_after()==v.conflicts_before()-1;
            for(int i=0;exact&&i<3;++i)exact=v.expected_stage_oids(i)==q.expected_stage_oids(i);
            if(!exact){offline(tr("实际手工稿索引候选响应不一致"));return;}
            ordinaryConflictIndexReview_.Clear();ordinaryConflictIndexBackup_.Clear();ordinaryManualConflictReview_=v;
            if(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)showOrdinaryManualConflictReview(v);
        }
        if(!responseMatched&&(kind==Kind::OrdinaryManualConflictBackup&&r.has_ordinary_manual_conflict_backup())){responseMatched=true;
            const auto &v=r.ordinary_manual_conflict_backup();const auto &q=finished.request.ordinary_manual_conflict_backup();
            if(v.tree_id()!=repo_.tree_id()||v.tree_id()!=q.tree_id()||v.plan_id()!=q.plan_id()||v.plan_id()!=ordinaryManualConflictReview_.plan_id()
                ||!v.independently_verified()||v.challenge().size()!=32||v.receipt_digest().size()!=32||v.backup_digest().size()!=32||v.vault_directory()!=q.vault_directory()){
                offline(tr("实际手工稿备份响应不一致"));return;
            }
            if(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)showOrdinaryManualConflictBackup(v);
        }
        if(!responseMatched&&((kind==Kind::OrdinaryManualConflictConfirm&&r.has_ordinary_manual_conflict_confirm())||(kind==Kind::OrdinaryManualConflictStatus&&r.has_ordinary_manual_conflict_status()))){responseMatched=true;
            const auto &v=kind==Kind::OrdinaryManualConflictConfirm?r.ordinary_manual_conflict_confirm():r.ordinary_manual_conflict_status();
            const auto &id=kind==Kind::OrdinaryManualConflictConfirm?finished.request.ordinary_manual_conflict_confirm().plan_id():finished.request.ordinary_manual_conflict_status().plan_id();
            if(!v.has_index_status()||v.index_status().tree_id()!=repo_.tree_id()||v.index_status().plan_id()!=id||v.index_status().index_only()
                ||(v.new_blob_verified()&&!v.new_blob_may_exist())){offline(tr("手工稿发布终态响应不一致"));return;}
            const auto &state=v.index_status();
            if(state.phase()==gitdock::v1::ORDINARY_CONFLICT_INDEX_COMPLETED&&(!v.new_blob_verified()||!state.durable_backup_verified()||!state.readback_verified()||!state.working_file_retained()
                ||ordinaryManualConflictReview_.plan_id()!=id||state.verified_candidate_oid()!=ordinaryManualConflictReview_.candidate_oid()||state.conflicts_after()!=ordinaryManualConflictReview_.conflicts_after())){
                offline(tr("手工稿成功终态与明确候选不一致；保留备份，禁止重放"));return;
            }
            if(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)showOrdinaryManualConflictStatus(v);
        }
        if(!responseMatched&&(kind==Kind::OrdinaryConflictIndexReview&&r.has_ordinary_conflict_index_review())){responseMatched=true;
            const auto &v=r.ordinary_conflict_index_review();const auto &q=finished.request.ordinary_conflict_index_review();
            if(v.has_query()&&v.query().SerializeAsString()==q.SerializeAsString()&&q.tree_id()==repo_.tree_id()&&v.plan_id().size()==32&&v.live_exact()&&v.candidate_verified()&&v.sha256().size()==32&&v.head_oid()==repo_.head_oid()&&v.conflicts_before()>0&&v.conflicts_after()==v.conflicts_before()-1){
                ordinaryManualConflictReview_.Clear();ordinaryConflictIndexReview_=v;ordinaryConflictIndexBackup_.Clear();if(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)showOrdinaryConflictIndexReview(v);
            }else{offline(tr("实际冲突索引复核响应不一致"));return;}
        }
        if(!responseMatched&&(kind==Kind::OrdinaryConflictIndexBackup&&r.has_ordinary_conflict_index_backup())){responseMatched=true;
            const auto &v=r.ordinary_conflict_index_backup();const auto &q=finished.request.ordinary_conflict_index_backup();
            if(v.tree_id()==repo_.tree_id()&&v.tree_id()==q.tree_id()&&v.plan_id()==q.plan_id()&&v.plan_id()==ordinaryConflictIndexReview_.plan_id()&&v.independently_verified()&&v.challenge().size()==32&&v.receipt_digest().size()==32&&v.backup_digest().size()==32&&v.vault_directory()==q.vault_directory()){
                ordinaryConflictIndexBackup_=v;if(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)showOrdinaryConflictIndexBackup(v);
            }else{offline(tr("实际冲突索引备份响应不一致"));return;}
        }
        if(!responseMatched&&((kind==Kind::OrdinaryConflictIndexConfirm&&r.has_ordinary_conflict_index_confirm())||(kind==Kind::OrdinaryConflictIndexStatus&&r.has_ordinary_conflict_index_status()))){responseMatched=true;
            const auto &v=kind==Kind::OrdinaryConflictIndexConfirm?r.ordinary_conflict_index_confirm():r.ordinary_conflict_index_status();
            const auto &id=kind==Kind::OrdinaryConflictIndexConfirm?finished.request.ordinary_conflict_index_confirm().plan_id():finished.request.ordinary_conflict_index_status().plan_id();
            if(v.tree_id()==repo_.tree_id()&&v.plan_id()==id&&v.index_only()&&(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_))showOrdinaryConflictIndexStatus(v);
        }
        if(!responseMatched&&(kind==Kind::OrdinaryRestoreReview&&r.has_ordinary_restore_review()&&r.ordinary_restore_review().tree_id()==repo_.tree_id()&&r.ordinary_restore_review().path_key()==finished.request.ordinary_restore_review().path_key())){responseMatched=true;
            const auto &v=r.ordinary_restore_review();
            if(v.plan_id().size()==32&&v.target_missing()&&v.candidate_verified()&&!v.working_file_restored()){
                ordinaryRestoreReview_=v;ordinaryRestoreBackup_.Clear();ordinaryRestoreConfirmed_=false;if(pages_->currentWidget()==historyPage_)showOrdinaryRestoreReview(v);
            }
        }
        if(!responseMatched&&(kind==Kind::OrdinaryRestoreBackup&&r.has_ordinary_restore_backup()&&r.ordinary_restore_backup().tree_id()==repo_.tree_id()&&r.ordinary_restore_backup().plan_id()==finished.request.ordinary_restore_backup().plan_id())){responseMatched=true;
            const auto &v=r.ordinary_restore_backup();if(v.independently_verified()&&v.challenge().size()==32&&v.receipt_digest().size()==32&&v.backup_digest().size()==32){
                ordinaryRestoreBackup_=v;if(pages_->currentWidget()==historyPage_)showOrdinaryRestoreBackup(v);}
        }
        if(!responseMatched&&((kind==Kind::OrdinaryRestoreConfirm&&r.has_ordinary_restore_confirm())||(kind==Kind::OrdinaryRestoreStatus&&r.has_ordinary_restore_status()))){responseMatched=true;
            const auto &v=kind==Kind::OrdinaryRestoreConfirm?r.ordinary_restore_confirm():r.ordinary_restore_status();
            const auto &id=kind==Kind::OrdinaryRestoreConfirm?finished.request.ordinary_restore_confirm().plan_id():finished.request.ordinary_restore_status().plan_id();
            if(v.tree_id()==repo_.tree_id()&&v.plan_id()==id&&v.plan_id()==ordinaryRestoreReview_.plan_id()&&pages_->currentWidget()==historyPage_)showOrdinaryRestoreStatus(v);
        }
        if(!responseMatched&&((kind==Kind::FileOperationPlan&&r.has_file_operation_plan())||(kind==Kind::FileOperationRead&&r.has_file_operation_read())||(kind==Kind::FileOperationExecute&&r.has_file_operation_execute()))){responseMatched=true;
            const auto &v=kind==Kind::FileOperationPlan?r.file_operation_plan():kind==Kind::FileOperationRead?r.file_operation_read():r.file_operation_execute();
            bool same=v.tree_id()==repo_.tree_id()&&!v.session_id().empty()&&!v.snapshot().empty();
            if(kind==Kind::FileOperationPlan)same=same&&v.tree_id()==finished.request.file_operation_plan().tree_id()&&v.kind()==finished.request.file_operation_plan().kind();
            else if(kind==Kind::FileOperationRead)same=same&&v.session_id()==finished.request.file_operation_read().session_id();
            else same=same&&v.session_id()==finished.request.file_operation_execute().session_id();
            if(same){fileOperationState_=v;if(kind==Kind::FileOperationPlan)fileOperationOriginal_=v;if(pages_->currentWidget()==historyPage_)showFileOperation(v);}
        }
        if(!responseMatched&&(kind==Kind::FileOperationBackup&&r.has_file_operation_backup()&&r.file_operation_backup().tree_id()==repo_.tree_id()&&r.file_operation_backup().session_id()==finished.request.file_operation_backup().session_id()&&r.file_operation_backup().snapshot()==finished.request.file_operation_backup().snapshot())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showFileOperationBackup(r.file_operation_backup());
        }
        if(!responseMatched&&(kind==Kind::FileOperationCleanRecheck&&r.has_file_operation_clean_recheck()&&r.file_operation_clean_recheck().tree_id()==repo_.tree_id()&&r.file_operation_clean_recheck().session_id()==finished.request.file_operation_clean_recheck().session_id()&&r.file_operation_clean_recheck().snapshot()==finished.request.file_operation_clean_recheck().snapshot())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showFileOperationCleanRecheck(r.file_operation_clean_recheck());
        }
        if(!responseMatched&&kind==Kind::LiveIgnore&&r.has_live_ignore()){
            const auto &v=r.live_ignore();const auto &q=finished.request.live_ignore();
            if(v.has_selection()&&v.selection().tree_id()==repo_.tree_id()&&v.selection().tree_id()==q.tree_id()&&v.selection().path()==q.path()&&v.selection().ignore_index()==q.ignore_index()&&v.selection().explicitly_local_rules_only()&&v.external_rules_excluded()&&v.source_unchanged()&&v.head_oid()==repo_.head_oid()&&v.unborn()==repo_.head_oid().empty()&&
               (v.index_present()?v.raw_index_sha256().size()==64:v.raw_index_sha256().empty())&&v.ignored()==(v.ignored_by_rule()&&(q.ignore_index()||!v.tracked()))&&
               (v.matched_rule()?(!v.rule_file().empty()&&v.rule_line()>0&&v.rule_file_sha256().size()==64):(!v.ignored_by_rule()&&v.rule_file().empty()&&v.rule_line()==0))){
                responseMatched=true;if(pages_->currentWidget()==historyPage_)showLiveIgnore(v);
            }
        }
        if(!responseMatched&&(kind==Kind::CommitIgnore&&r.has_commit_ignore()&&r.commit_ignore().tree_id()==repo_.tree_id()&&r.commit_ignore().oid()==finished.request.commit_ignore().oid()&&r.commit_ignore().path()==finished.request.commit_ignore().path())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showCommitIgnore(r.commit_ignore());
        }
        if(!responseMatched&&(kind==Kind::RebaseAbortDraftBackup&&r.has_rebase_abort_draft_backup())){responseMatched=true;showRebaseAbortDraftBackup(finished.request.rebase_abort_draft_backup(),r.rebase_abort_draft_backup());
        }
        if(!responseMatched&&(kind==Kind::RebaseAbortCapture&&r.has_rebase_abort_capture())){responseMatched=true;showRebaseAbortReceipt(finished.request.rebase_abort_capture(),r.rebase_abort_capture());
        }
        if(!responseMatched&&(kind==Kind::RebaseAbortReview&&r.has_rebase_abort_review())){responseMatched=true;showRebaseAbortReview(finished.request.rebase_abort_review(),r.rebase_abort_review());
        }
        if(!responseMatched&&(kind==Kind::RebaseCompletionCapture&&r.has_rebase_completion_capture())){responseMatched=true;showRebaseCompletionReceipt(finished.request.rebase_completion_capture(),r.rebase_completion_capture());
        }
        if(!responseMatched&&(kind==Kind::RebaseCompletionReview&&r.has_rebase_completion_review())){responseMatched=true;showRebaseCompletionReview(finished.request.rebase_completion_review(),r.rebase_completion_review());
        }
        if(!responseMatched&&(kind==Kind::RebaseStagedContinue&&r.has_rebase_staged_continue())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)showRebaseStagedContinue(r.rebase_staged_continue(),finished.request.rebase_staged_continue());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryRebaseAction&&r.has_ordinary_rebase_action()&&r.ordinary_rebase_action().has_query()&&r.ordinary_rebase_action().query().tree_id()==repo_.tree_id())) {responseMatched=true;
            showOrdinaryRebaseAction(r.ordinary_rebase_action());
        }
        if(!responseMatched&&(kind==Kind::RecoveryLive&&r.has_recovery_live()&&r.recovery_live().tree_id()==repo_.tree_id()&&r.recovery_live().tree_id()==finished.request.recovery_live().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)showRecoveryLive(r.recovery_live());
        }
        if(!responseMatched&&((kind==Kind::RecoveryLabStart&&r.has_recovery_lab_start())||(kind==Kind::RecoveryLabQuery&&r.has_recovery_lab_query())||
                  (kind==Kind::RecoveryLabResolve&&r.has_recovery_lab_resolve())||(kind==Kind::RecoveryLabAction&&r.has_recovery_lab_action()))){responseMatched=true;
            const auto &v=kind==Kind::RecoveryLabStart?r.recovery_lab_start():kind==Kind::RecoveryLabQuery?r.recovery_lab_query():kind==Kind::RecoveryLabResolve?r.recovery_lab_resolve():r.recovery_lab_action();
            bool same=v.tree_id()==repo_.tree_id()&&!v.session_id().empty()&&!v.snapshot().empty();
            if(kind==Kind::RecoveryLabStart)same=same&&v.tree_id()==finished.request.recovery_lab_start().tree_id();
            else if(kind==Kind::RecoveryLabQuery)same=same&&v.session_id()==finished.request.recovery_lab_query().session_id();
            else if(kind==Kind::RecoveryLabResolve)same=same&&v.session_id()==finished.request.recovery_lab_resolve().session_id();
            else if(kind==Kind::RecoveryLabAction)same=same&&v.session_id()==finished.request.recovery_lab_action().session_id();
            if(same){recoveryLabSnapshot_=v;if(pages_->currentWidget()==historyPage_)showRecoveryLab(v);}
        }
        if(!responseMatched&&(kind==Kind::RecoveryLabBackup&&r.has_recovery_lab_backup()&&r.recovery_lab_backup().tree_id()==repo_.tree_id()&&r.recovery_lab_backup().session_id()==finished.request.recovery_lab_backup().session_id()&&r.recovery_lab_backup().snapshot()==finished.request.recovery_lab_backup().snapshot())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showRecoveryLabBackup(r.recovery_lab_backup());
        }
        if(!responseMatched&&(kind==Kind::RecoveryLabOutcome&&r.has_recovery_lab_outcome()&&r.recovery_lab_outcome().tree_id()==repo_.tree_id()&&r.recovery_lab_outcome().session_id()==finished.request.recovery_lab_outcome().session_id()&&r.recovery_lab_outcome().snapshot()==finished.request.recovery_lab_outcome().snapshot())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showRecoveryLabOutcome(r.recovery_lab_outcome());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryMoveConflictRead&&r.has_ordinary_move_conflict_read()&&
            r.ordinary_move_conflict_read().has_query()&&r.ordinary_move_conflict_read().query().SerializeAsString()==finished.request.ordinary_move_conflict_read().SerializeAsString()&&
            r.ordinary_move_conflict_read().query().has_input()&&r.ordinary_move_conflict_read().query().input().tree_id()==repo_.tree_id())){responseMatched=true;
            if(!cancellationRequested&&pages_->currentWidget()==historyPage_){ordinaryFileInput_=finished.request.ordinary_move_conflict_read().input();showOrdinaryMoveConflictRead(r.ordinary_move_conflict_read());}
        }
        if(!responseMatched&&(kind==Kind::OrdinaryFileKeys&&r.has_ordinary_file_keys()&&r.ordinary_file_keys().tree_id()==repo_.tree_id()&&r.ordinary_file_keys().tree_id()==finished.request.ordinary_file_keys().tree_id())){responseMatched=true;
            if(!cancellationRequested&&pages_->currentWidget()==historyPage_)showOrdinaryFileKeys(r.ordinary_file_keys());
        }
        if(!responseMatched&&((kind==Kind::OrdinaryFilePlan&&r.has_ordinary_file_plan())||(kind==Kind::OrdinaryFileRecheck&&r.has_ordinary_file_recheck()))){responseMatched=true;
            const auto &v=kind==Kind::OrdinaryFilePlan?r.ordinary_file_plan():r.ordinary_file_recheck();
            const auto &q=kind==Kind::OrdinaryFilePlan?finished.request.ordinary_file_plan():finished.request.ordinary_file_recheck().input();
            if(v.execution_allowed()||v.semantic_status_known()){offline(tr("普通文件预检响应不符合只读范围，请重新打开。"));return;}
            if(v.tree_id()==repo_.tree_id()&&v.tree_id()==q.tree_id()&&v.kind()==q.kind()&&v.plan_id().size()==64&&
                (kind==Kind::OrdinaryFilePlan||v.plan_id()==finished.request.ordinary_file_recheck().plan_id())){
                if(q.kind()==gitdock::v1::ORDINARY_FILE_KIND_MOVE&&(!v.has_target()||v.target().path_key()!=q.target_key()||q.selected_keys_size()!=1||v.rows_size()!=1||v.rows(0).path_key()!=q.selected_keys(0))){
                    offline(tr("移动预检返回了不同源或目标路径。未执行。"));return;
                }
                ordinaryFileInput_=q;if(!cancellationRequested&&pages_->currentWidget()==historyPage_)showOrdinaryFilePlan(v);
            }
        }
        if(!responseMatched&&(kind==Kind::OrdinaryStashChoices&&r.has_ordinary_stash_choices()&&r.ordinary_stash_choices().tree_id()==repo_.tree_id()&&r.ordinary_stash_choices().tree_id()==finished.request.ordinary_stash_choices().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showOrdinaryStashChoices(r.ordinary_stash_choices());
        }
        if(!responseMatched&&(kind==Kind::MigrationTargetReview&&r.has_migration_target_review())){responseMatched=true;
            const auto &v=r.migration_target_review();const auto &q=finished.request.migration_target_review();
            if(v.execution_allowed()||v.remote_access_checked()||v.target_write_permission_verified()){offline(tr("迁移预检响应超出只读范围，请重新打开。"));return;}
            if(v.has_selection()&&v.selection().tree_id()==repo_.tree_id()&&v.selection().SerializeAsString()==q.SerializeAsString()&&v.observation_id().size()==64){
                if(pages_->currentWidget()==historyPage_)showMigrationTargetReview(v);
            }
        }
        if(!responseMatched&&(kind==Kind::CheckoutStateWorkbench&&r.has_ordinary_batch_status()&&r.ordinary_batch_status().tree_id()==repo_.tree_id()&&r.ordinary_batch_status().tree_id()==finished.request.ordinary_batch_status().tree_id()&&r.ordinary_batch_status().head_oid()==finished.request.ordinary_batch_status().head_oid())){responseMatched=true;
            if(pages_->currentWidget()==checkoutStatePage_)showCheckoutStateWorkbench(finished.request.ordinary_batch_status(),r.ordinary_batch_status(),cancellationRequested);
        }
        if(!responseMatched&&(kind==Kind::ArchWorkbench&&r.has_migration_bridge()&&r.migration_bridge().tree_id()==repo_.tree_id()&&r.migration_bridge().tree_id()==finished.request.migration_bridge().tree_id()&&r.migration_bridge().kind()==finished.request.migration_bridge().kind()&&r.migration_bridge().mode()==finished.request.migration_bridge().mode()&&r.migration_bridge().source()==finished.request.migration_bridge().source())){responseMatched=true;
            if(pages_->currentWidget()==archWorkbench_)showArchWorkbench(finished.request.migration_bridge(),r.migration_bridge(),cancellationRequested);
        }
        if(!responseMatched&&(kind==Kind::MigrationBridge&&r.has_migration_bridge()&&r.migration_bridge().tree_id()==repo_.tree_id()&&r.migration_bridge().tree_id()==finished.request.migration_bridge().tree_id()&&r.migration_bridge().kind()==finished.request.migration_bridge().kind()&&r.migration_bridge().mode()==finished.request.migration_bridge().mode()&&r.migration_bridge().source()==finished.request.migration_bridge().source())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_&&(r.migration_bridge().kind()!=gitdock::v1::MIGRATION_BRIDGE_KIND_CVS||(!cancellationRequested&&migrationCvsImportPresentationCurrent(finished))))showMigrationBridge(r.migration_bridge(),finished);
        }
        if(!responseMatched&&(kind==Kind::MigrationQuilt&&r.has_migration_quilt()&&r.migration_quilt().tree_id()==repo_.tree_id()&&r.migration_quilt().tree_id()==finished.request.migration_quilt().tree_id()&&r.migration_quilt().base_oid()==finished.request.migration_quilt().base_oid()&&r.migration_quilt().skip_empty()==finished.request.migration_quilt().skip_empty())){responseMatched=true;
            if(!cancellationRequested&&pages_->currentWidget()==historyPage_)showMigrationQuilt(r.migration_quilt(),finished);
        }
        if(!responseMatched&&(kind==Kind::MigrationCvs&&r.has_migration_cvs()&&r.migration_cvs().tree_id()==repo_.tree_id()&&r.migration_cvs().tree_id()==finished.request.migration_cvs().tree_id()&&r.migration_cvs().commit_oid()==finished.request.migration_cvs().commit_oid())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMigrationCvs(r.migration_cvs());
        }
        if(!responseMatched&&(kind==Kind::GitkWorkbenchCapability&&r.has_migration_tool()&&r.migration_tool().tree_id()==repo_.tree_id()&&r.migration_tool().tree_id()==finished.request.migration_tool().tree_id()&&r.migration_tool().kind()==finished.request.migration_tool().kind())){responseMatched=true;
            if(pages_->currentWidget()==gitkWorkbench_)showGitkCapability(finished.request.migration_tool(),r.migration_tool(),cancellationRequested);
        }
        if(!responseMatched&&(kind==Kind::MigrationTool&&r.has_migration_tool()&&r.migration_tool().tree_id()==repo_.tree_id()&&r.migration_tool().tree_id()==finished.request.migration_tool().tree_id()&&r.migration_tool().kind()==finished.request.migration_tool().kind())){responseMatched=true;
            if(pages_->currentWidget()==migrationToolOrigin_&&migrationToolScope_==scope_->currentData().toString()&&migrationToolDetail_==detailOid_&&migrationToolBase_==baseOid_)showMigrationTool(r.migration_tool());
        }
        if(!responseMatched&&(kind==Kind::MigrationWeb&&r.has_migration_web()&&r.migration_web().tree_id()==repo_.tree_id()&&r.migration_web().tree_id()==finished.request.migration_web().tree_id()&&r.migration_web().port()==finished.request.migration_web().port())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMigrationWeb(r.migration_web());
        }
        if(!responseMatched&&(kind==Kind::StorageStream&&r.has_storage_stream()&&r.storage_stream().tree_id()==repo_.tree_id()&&r.storage_stream().tree_id()==finished.request.storage_stream().tree_id()&&r.storage_stream().commit_oid()==finished.request.storage_stream().commit_oid()&&r.storage_stream().anonymize()==finished.request.storage_stream().anonymize())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showStorageStream(r.storage_stream(),r.request_id());else if(r.storage_stream().export_plan_id().size()==32)retireScopedReadReceipt(r.request_id());
        }
        if(!responseMatched&&(kind==Kind::StorageStreamPublish&&r.has_storage_stream_publish()&&r.storage_stream_publish().tree_id()==finished.request.storage_stream_publish().tree_id()&&r.storage_stream_publish().export_plan_id()==finished.request.storage_stream_publish().export_plan_id())){responseMatched=true;
            const auto &v=r.storage_stream_publish();const auto &q=finished.request.storage_stream_publish();
            const bool done=v.destination_created()&&v.published_verified()&&v.source_snapshot_rechecked()&&v.bytes()==q.expected_bytes()&&v.sha256()==q.expected_sha256()&&v.bytes()>0&&v.bytes()<=384*1024&&QRegularExpression("^[0-9a-f]{64}$").match(qs(v.sha256())).hasMatch();
            QDialog report(this);report.setWindowTitle(tr("GD-140 · 历史流输出结果"));report.resize(880,510);auto *layout=column(&report);
            auto *status=label(done?tr("已生成本机历史流并独立读回校验：%1\nSHA-256: %2\n%3 字节；源对象及引用再次核验不变。").arg(visiblePath(qs(q.destination_path())),qs(v.sha256())).arg(v.bytes()):tr("文件可能已产生，但完整读回或源快照未确认；不得作为已核验迁移源，不自动删除或重试。\n%1").arg(visiblePath(qs(q.destination_path()))));
            status->setTextFormat(Qt::PlainText);status->setWordWrap(true);status->setObjectName("storageStreamPublishResult");layout->addWidget(status);layout->addStretch();auto *close=button(tr("关闭"));layout->addWidget(close);connect(close,&QPushButton::clicked,&report,&QDialog::reject);report.exec();
        }
        if(!responseMatched&&(kind==Kind::StorageStreamImport&&r.has_storage_stream_import()&&r.storage_stream_import().tree_id()==repo_.tree_id()&&r.storage_stream_import().tree_id()==finished.request.storage_stream_import().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showStorageStreamImport(r.storage_stream_import(),finished.request.storage_stream_import());
        }
        if(!responseMatched&&(kind==Kind::SelectedStreamTarget&&r.has_selected_stream_target()&&r.selected_stream_target().has_selection()&&r.selected_stream_target().selection().tree_id()==repo_.tree_id()&&r.selected_stream_target().selection().SerializeAsString()==finished.request.selected_stream_target().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showSelectedStreamTarget(r.selected_stream_target());
        }
        if(!responseMatched&&(kind==Kind::StorageStaticInfo&&r.has_storage_static_info()&&r.storage_static_info().tree_id()==repo_.tree_id()&&r.storage_static_info().tree_id()==finished.request.storage_static_info().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showStorageStaticInfo(r.storage_static_info(),r.request_id());else if(r.storage_static_info().export_plan_id().size()==32)retireScopedReadReceipt(r.request_id());
        }
        if(!responseMatched&&(kind==Kind::StorageStaticExport&&r.has_storage_static_export()&&r.storage_static_export().tree_id()==finished.request.storage_static_export().tree_id()&&r.storage_static_export().export_plan_id()==finished.request.storage_static_export().export_plan_id())){responseMatched=true;
            const auto &v=r.storage_static_export();const auto &q=finished.request.storage_static_export();
            const bool done=v.destination_created()&&v.published_verified()&&v.source_snapshot_rechecked()&&v.zip_bytes()==q.expected_zip_bytes()&&v.zip_sha256()==q.expected_zip_sha256()&&v.zip_bytes()>0&&v.zip_bytes()<=64*1024&&QRegularExpression("^[0-9a-f]{64}$").match(qs(v.zip_sha256())).hasMatch();
            QDialog report(this);report.setWindowTitle(tr("GD-147 · 本机静态元数据输出结果"));report.resize(720,330);auto *layout=column(&report);
            auto *status=label(done?tr("已生成新 ZIP 并独立读回核验：%1\nSHA-256: %2\n%3 字节；源对象和引用目录再次核验不变。").arg(visiblePath(qs(q.destination_path())),qs(v.zip_sha256())).arg(v.zip_bytes()):tr("可能已输出，但完整读回或源快照不明；检查原目标，不自动删除或重试。\n%1").arg(visiblePath(qs(q.destination_path()))));
            status->setTextFormat(Qt::PlainText);status->setObjectName("storageStaticExportResult");layout->addWidget(status);layout->addStretch();auto *close=button(tr("关闭"));layout->addWidget(close);connect(close,&QPushButton::clicked,&report,&QDialog::reject);report.exec();
        }
        if(!responseMatched&&(kind==Kind::DaemonWorkbench&&r.has_storage_capability()&&r.storage_capability().tree_id()==repo_.tree_id()&&r.storage_capability().tree_id()==finished.request.storage_capability().tree_id()&&r.storage_capability().kind()==finished.request.storage_capability().kind()&&r.storage_capability().listener_port()==finished.request.storage_capability().listener_port())){responseMatched=true;
            if(pages_->currentWidget()==daemonWorkbench_)showDaemonWorkbench(finished.request.storage_capability(),r.storage_capability(),cancellationRequested);
        }
        if(!responseMatched&&(kind==Kind::StorageCapability&&r.has_storage_capability()&&r.storage_capability().tree_id()==repo_.tree_id()&&r.storage_capability().tree_id()==finished.request.storage_capability().tree_id()&&r.storage_capability().kind()==finished.request.storage_capability().kind()&&r.storage_capability().listener_port()==finished.request.storage_capability().listener_port()&&(!r.storage_capability().ipv4_listening()||r.storage_capability().ipv4_observed())&&(!r.storage_capability().ipv6_listening()||r.storage_capability().ipv6_observed()))){responseMatched=true;
            if(pages_->currentWidget()==historyPage_&&(r.storage_capability().kind()!=gitdock::v1::STORAGE_COMPONENT_KIND_UPLOAD_ARCHIVE||(!cancellationRequested&&finished.storageArchiveDetail==detailOid_&&finished.storageArchiveScope==scope_->currentData().toString())))showStorageCapability(r.storage_capability(),finished);
        }
        if(!responseMatched&&(kind==Kind::StoragePack&&r.has_storage_pack()&&r.storage_pack().tree_id()==repo_.tree_id()&&r.storage_pack().tree_id()==finished.request.storage_pack().tree_id())){responseMatched=true;
            const auto &v=r.storage_pack();const auto &q=finished.request.storage_pack();bool same=v.commit_oids_size()==q.commit_oids_size();
            for(int i=0;same&&i<v.commit_oids_size();++i)same=v.commit_oids(i)==q.commit_oids(i);
            if(!same){offline(tr("对象包输入与响应不一致"));return;}
            if(finished.storageWorkbench)showStoragePackPage(finished.request,r,cancellationRequested);
            else if(pages_->currentWidget()==historyPage_)showStoragePack(v,r.request_id());else if(v.export_plan_id().size()==32)retireScopedReadReceipt(r.request_id());
        }
        if(!responseMatched&&(kind==Kind::StorageIndex&&r.has_storage_index()&&r.storage_index().tree_id()==repo_.tree_id()&&r.storage_index().tree_id()==finished.request.storage_index().tree_id())){responseMatched=true;
            if(finished.storageWorkbench)showStoragePackPage(finished.request,r,cancellationRequested);
            else if(pages_->currentWidget()==historyPage_)showStorageIndex(r.storage_index(),finished.request.storage_index(),r.request_id());else if(r.storage_index().export_plan_id().size()==32)retireScopedReadReceipt(r.request_id());
        }
        if(!responseMatched&&(kind==Kind::StoragePackPublish&&r.has_storage_pack_publish()&&r.storage_pack_publish().tree_id()==finished.request.storage_pack_publish().tree_id()&&r.storage_pack_publish().export_plan_id()==finished.request.storage_pack_publish().export_plan_id()&&r.storage_pack_publish().pack_id()==finished.request.storage_pack_publish().pack_id())){responseMatched=true;
            showStoragePackPublish(r.storage_pack_publish(),finished.request.storage_pack_publish());
        }
        if(!responseMatched&&(kind==Kind::SelectedPackUnpack&&r.has_selected_pack_unpack()&&r.selected_pack_unpack().has_selection()&&r.selected_pack_unpack().selection().tree_id()==repo_.tree_id()&&r.selected_pack_unpack().selection().SerializeAsString()==finished.request.selected_pack_unpack().SerializeAsString())){responseMatched=true;
            if(!cancellationRequested&&pages_->currentWidget()==historyPage_)showSelectedPackUnpack(r.selected_pack_unpack());
        }
        if(!responseMatched&&(kind==Kind::StorageUnpack&&r.has_storage_unpack()&&r.storage_unpack().tree_id()==repo_.tree_id()&&r.storage_unpack().tree_id()==finished.request.storage_unpack().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showStorageUnpack(r.storage_unpack(),finished.request.storage_unpack());
        }
        if(!responseMatched&&(kind==Kind::MaintenanceTask&&r.has_maintenance_task()&&r.maintenance_task().tree_id()==repo_.tree_id()&&r.maintenance_task().tree_id()==finished.request.maintenance_task().tree_id()&&r.maintenance_task().kind()==finished.request.maintenance_task().kind())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMaintenanceTask(r.maintenance_task());
        }
        if(!responseMatched&&(kind==Kind::MaintenanceDiagnosticArchive&&r.has_maintenance_diagnostic_archive()&&r.maintenance_diagnostic_archive().tree_id()==repo_.tree_id()&&r.maintenance_diagnostic_archive().tree_id()==finished.request.maintenance_diagnostic_archive().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMaintenanceDiagnosticArchive(r.maintenance_diagnostic_archive());
        }
        if(!responseMatched&&(kind==Kind::MaintenanceIssueDraft&&r.has_maintenance_issue_draft()&&r.maintenance_issue_draft().tree_id()==repo_.tree_id()&&r.maintenance_issue_draft().tree_id()==finished.request.maintenance_issue_draft().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMaintenanceIssueDraft(r.maintenance_issue_draft());
        }
        if(!responseMatched&&(kind==Kind::MaintenanceExpiry&&r.has_maintenance_expiry()&&r.maintenance_expiry().tree_id()==repo_.tree_id()&&r.maintenance_expiry().tree_id()==finished.request.maintenance_expiry().tree_id()&&r.maintenance_expiry().expire_days()==finished.request.maintenance_expiry().expire_days())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMaintenanceExpiry(r.maintenance_expiry());
        }
        if(!responseMatched&&(kind==Kind::MaintenanceGcPlan&&r.has_maintenance_gc_plan()&&r.maintenance_gc_plan().tree_id()==repo_.tree_id()&&r.maintenance_gc_plan().tree_id()==finished.request.maintenance_gc_plan().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMaintenanceGcPlan(r.maintenance_gc_plan());
        }
        if(!responseMatched&&(kind==Kind::MaintenanceRedundant&&r.has_maintenance_redundant()&&r.maintenance_redundant().tree_id()==repo_.tree_id()&&r.maintenance_redundant().tree_id()==finished.request.maintenance_redundant().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMaintenanceRedundant(r.maintenance_redundant());
        }
        if(!responseMatched&&(kind==Kind::MaintenanceRepackPreview&&r.has_maintenance_repack_preview()&&r.maintenance_repack_preview().tree_id()==repo_.tree_id()&&r.maintenance_repack_preview().tree_id()==finished.request.maintenance_repack_preview().tree_id())){responseMatched=true;
            if(!cancellationRequested&&pages_->currentWidget()==historyPage_)showMaintenanceRepackPreview(r.maintenance_repack_preview());
        }
        if(!responseMatched&&(kind==Kind::MaintenancePackRefsPreview&&r.has_maintenance_pack_refs_preview()&&r.maintenance_pack_refs_preview().tree_id()==repo_.tree_id()&&r.maintenance_pack_refs_preview().tree_id()==finished.request.maintenance_pack_refs_preview().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMaintenancePackRefsPreview(r.maintenance_pack_refs_preview());
        }
        if(!responseMatched&&(kind==Kind::MaintenanceIntegrity&&r.has_maintenance_integrity()&&r.maintenance_integrity().tree_id()==repo_.tree_id()&&r.maintenance_integrity().tree_id()==finished.request.maintenance_integrity().tree_id()&&r.maintenance_integrity().ignore_reflogs()==finished.request.maintenance_integrity().ignore_reflogs()&&r.maintenance_integrity().reachability()==finished.request.maintenance_integrity().reachability())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_){
                const auto &report=r.maintenance_integrity();
                if(!cancellationRequested)retainComponentIntegrityReport(finished,r,0);
                showMaintenanceIntegrity(report);
            }
        }
        if(!responseMatched&&(kind==Kind::MaintenanceGraph&&r.has_maintenance_graph()&&r.maintenance_graph().tree_id()==repo_.tree_id()&&r.maintenance_graph().tree_id()==finished.request.maintenance_graph().tree_id()&&r.maintenance_graph().top_only()==finished.request.maintenance_graph().top_only())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMaintenanceDerived(r.maintenance_graph(),true);
        }
        if(!responseMatched&&(kind==Kind::MaintenanceMidx&&r.has_maintenance_midx()&&r.maintenance_midx().tree_id()==repo_.tree_id()&&r.maintenance_midx().tree_id()==finished.request.maintenance_midx().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMaintenanceDerived(r.maintenance_midx(),false);
        }
        if(!responseMatched&&(kind==Kind::MaintenancePrunePacked&&r.has_maintenance_prune_packed()&&r.maintenance_prune_packed().tree_id()==repo_.tree_id()&&r.maintenance_prune_packed().tree_id()==finished.request.maintenance_prune_packed().tree_id())){responseMatched=true;
            const auto &v=r.maintenance_prune_packed();const auto &q=finished.request.maintenance_prune_packed();
            const bool binding=q.bind_observation()?v.verified()&&QRegularExpression("^[0-9a-f]{64}$").match(qs(v.observation_id())).hasMatch()&&(q.expected_observation_id().empty()||q.expected_observation_id()==v.observation_id()):v.observation_id().empty();
            if(!binding||(q.bind_observation()&&(cancellationRequested||finished.maintenancePruneNavigation!=maintenancePruneNavigation_||pending_)))setStatus(tr("未取得当前只读观察；不提供旧候选。"));
            else if(pages_->currentWidget()==historyPage_)showMaintenancePrunePacked(v);
        }
        if(!responseMatched&&(kind==Kind::MaintenanceIndex&&r.has_maintenance_index()&&r.maintenance_index().tree_id()==repo_.tree_id()&&r.maintenance_index().tree_id()==finished.request.maintenance_index().tree_id()&&r.maintenance_index().pack_id()==finished.request.maintenance_index().pack_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMaintenanceIndex(r.maintenance_index());
        }
        if(!responseMatched&&(kind==Kind::MaintenancePack&&r.has_maintenance_pack()&&r.maintenance_pack().tree_id()==repo_.tree_id()&&r.maintenance_pack().tree_id()==finished.request.maintenance_pack().tree_id()&&r.maintenance_pack().pack_id()==finished.request.maintenance_pack().pack_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMaintenancePack(r.maintenance_pack());
        }
        if(!responseMatched&&kind==Kind::ExternalDiffConfig&&r.has_local_config()&&finished.externalDiffScope&&
           r.local_config().tree_id()==repo_.tree_id()&&r.local_config().tree_id()==finished.request.local_config().tree_id()){
            responseMatched=true;
            if(!cancellationRequested)showExternalDiffConfig(r.local_config(),*finished.externalDiffScope);
        }
        if(!responseMatched&&(kind==Kind::LocalConfig && r.has_local_config()&&
                  r.local_config().tree_id()==repo_.tree_id()&&r.local_config().tree_id()==finished.request.local_config().tree_id())) {responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showLocalConfig(r.local_config());
        }
        if(!responseMatched&&(kind==Kind::ConfigDraft && r.has_config_draft()&&r.config_draft().tree_id()==repo_.tree_id()&&r.config_draft().tree_id()==finished.request.config_draft().tree_id()&&r.config_draft().target()==finished.request.config_draft().target()&&r.config_draft().remove()==finished.request.config_draft().remove()&&
            r.config_draft().explicitly_compare_direct_boolean()==finished.request.config_draft().explicitly_compare_direct_boolean()&&
            r.config_draft().previous_observation_request_id()==finished.request.config_draft().previous_observation_request_id()&&
            r.config_draft().observation_request_id()==(finished.request.config_draft().explicitly_compare_direct_boolean()?r.request_id():0))){responseMatched=true;
            if(!cancellationRequested&&pages_->currentWidget()==historyPage_)showConfigDraft(r.config_draft(),finished.request.config_draft());
        }
        if(!responseMatched&&(kind==Kind::MaintenanceRegistration&&r.has_maintenance_registration()&&r.maintenance_registration().has_query()&&
            r.maintenance_registration().query().SerializeAsString()==finished.request.maintenance_registration().SerializeAsString()&&
            r.maintenance_registration().query().tree_id()==repo_.tree_id()&&r.maintenance_registration().query().selected_root()==repo_.root())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMaintenanceRegistration(r.maintenance_registration());
        }
        if(!responseMatched&&(kind==Kind::MaintenanceConfig&&r.has_maintenance_config()&&r.maintenance_config().tree_id()==repo_.tree_id()&&r.maintenance_config().tree_id()==finished.request.maintenance_config().tree_id())) {responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMaintenanceConfig(r.maintenance_config());
        }
        if(!responseMatched&&(kind==Kind::AliasConfig && r.has_alias_config()&&
                  r.alias_config().tree_id()==repo_.tree_id()&&r.alias_config().tree_id()==finished.request.alias_config().tree_id())) {responseMatched=true;
            if(!cancellationRequested&&pages_->currentWidget()==historyPage_)showAliasConfig(r.alias_config());
        }
        if(!responseMatched&&((kind==Kind::ControlledImportPrepare||kind==Kind::ControlledImportConfirm||kind==Kind::ControlledImportRecheck)&&r.has_controlled_import_publication()&&r.controlled_import_publication().tree_id()==repo_.tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showControlledImportPublication(r.controlled_import_publication(),finished.request);
        }
        if(!responseMatched&&(kind==Kind::OrdinaryReceiverImportPrepare&&r.has_ordinary_receiver_import_plan()&&hasRepo_&&r.ordinary_receiver_import_plan().tree_id()==repo_.tree_id()&&r.ordinary_receiver_import_plan().tree_id()==finished.request.ordinary_receiver_import_prepare().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showOrdinaryReceiverImportPlan(r.ordinary_receiver_import_plan(),finished.request.ordinary_receiver_import_prepare(),r.request_id());else retireScopedReadReceipt(r.request_id());
        }
        if(!responseMatched&&((kind==Kind::OrdinaryReceiverImportConfirm||kind==Kind::OrdinaryReceiverImportRecheck)&&r.has_ordinary_receiver_import_observation()&&hasRepo_&&r.ordinary_receiver_import_observation().tree_id()==repo_.tree_id()&&r.ordinary_receiver_import_observation().tree_id()==(kind==Kind::OrdinaryReceiverImportConfirm?finished.request.ordinary_receiver_import_confirm().tree_id():finished.request.ordinary_receiver_import_recheck().tree_id()))){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showOrdinaryReceiverImportObservation(r.ordinary_receiver_import_observation(),finished.request);
        }
        if(!responseMatched&&(kind==Kind::OrdinaryLocalPublishPrepare&&r.has_ordinary_local_publish_plan()&&hasRepo_&&r.ordinary_local_publish_plan().tree_id()==repo_.tree_id()&&r.ordinary_local_publish_plan().tree_id()==finished.request.ordinary_local_publish_prepare().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showOrdinaryLocalPublishPlan(r.ordinary_local_publish_plan(),finished.request.ordinary_local_publish_prepare(),r.request_id());else retireScopedReadReceipt(r.request_id());
        }
        if(!responseMatched&&((kind==Kind::OrdinaryLocalPublishConfirm||kind==Kind::OrdinaryLocalPublishRecheck)&&r.has_ordinary_local_publish_observation()&&hasRepo_&&r.ordinary_local_publish_observation().tree_id()==repo_.tree_id()&&r.ordinary_local_publish_observation().tree_id()==(kind==Kind::OrdinaryLocalPublishConfirm?finished.request.ordinary_local_publish_confirm().tree_id():finished.request.ordinary_local_publish_recheck().tree_id()))){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showOrdinaryLocalPublishObservation(r.ordinary_local_publish_observation(),finished.request);
        }
        if(!responseMatched&&((kind==Kind::OrdinaryTrackingPrepare||kind==Kind::OrdinaryTrackingConfirm||kind==Kind::OrdinaryTrackingRecheck)&&r.has_ordinary_tracking_publication()&&r.ordinary_tracking_publication().tree_id()==repo_.tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showOrdinaryTrackingPublication(r.ordinary_tracking_publication(),finished.request);
        }
        if(!responseMatched&&((kind==Kind::LiveFetchPublishPrepare||kind==Kind::LiveFetchPublishConfirm||kind==Kind::LiveFetchPublishRecheck)&&r.has_live_fetch_publication()&&r.live_fetch_publication().tree_id()==repo_.tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showLiveFetchPublication(r.live_fetch_publication(),finished.request);
        }
        if(!responseMatched&&(kind==Kind::LiveFetchPreview&&r.has_live_fetch_observation()&&r.live_fetch_observation().tree_id()==repo_.tree_id()&&r.live_fetch_observation().tree_id()==finished.request.live_fetch_preview().tree_id()&&r.live_fetch_observation().remote_name()==finished.request.live_fetch_preview().remote_name()&&r.live_fetch_observation().workspace_id()==finished.request.live_fetch_preview().workspace_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showLiveFetchObservation(r.live_fetch_observation(),finished.request.live_fetch_preview());
        }
        if(!responseMatched&&(kind==Kind::LiveRemotePrepare && r.has_live_remote_plan()&&r.live_remote_plan().tree_id()==repo_.tree_id()&&r.live_remote_plan().tree_id()==finished.request.live_remote_prepare().tree_id()&&r.live_remote_plan().remote_name()==finished.request.live_remote_prepare().remote_name())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showLiveRemotePlan(r.live_remote_plan(),finished.request.live_remote_prepare());
        }
        if(!responseMatched&&(kind==Kind::LiveRemoteRead && r.has_live_remote_observation()&&r.live_remote_observation().tree_id()==repo_.tree_id()&&r.live_remote_observation().tree_id()==finished.request.live_remote_read().tree_id()&&r.live_remote_observation().remote_name()==finished.request.live_remote_read().remote_name()&&r.live_remote_observation().workspace_id()==finished.request.live_remote_read().workspace_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showLiveRemoteObservation(r.live_remote_observation(),finished.request.live_remote_read());
        }
        if(!responseMatched&&(kind==Kind::RemoteEndpointDraft && r.has_remote_endpoint_draft()&&r.remote_endpoint_draft().tree_id()==repo_.tree_id()&&r.remote_endpoint_draft().tree_id()==finished.request.remote_endpoint_draft().tree_id()&&r.remote_endpoint_draft().remote_name()==finished.request.remote_endpoint_draft().remote_name()&&r.remote_endpoint_draft().operation()==finished.request.remote_endpoint_draft().operation())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showRemoteEndpointDraft(r.remote_endpoint_draft(),finished.request.remote_endpoint_draft());
        }
        if(!responseMatched&&(kind==Kind::RemoteReview && r.has_remote_review()&&r.remote_review().tree_id()==repo_.tree_id()&&r.remote_review().tree_id()==finished.request.remote_review().tree_id()&&r.remote_review().remote_name()==finished.request.remote_review().remote_name())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showRemoteReview(r.remote_review(),finished.request.remote_review());
        }
        if(!responseMatched&&(kind==Kind::RemoteConfig && r.has_remote_config()&&
                  r.remote_config().tree_id()==repo_.tree_id()&&r.remote_config().tree_id()==finished.request.remote_config().tree_id())) {responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showRemoteConfig(r.remote_config());
        }
        if(!responseMatched&&(kind==Kind::ExactRefs && r.has_exact_refs() &&
                  r.exact_refs().tree_id()==repo_.tree_id()&&r.exact_refs().tree_id()==finished.request.exact_refs().tree_id())) {responseMatched=true;
            const auto &rows=r.exact_refs();const auto &q=finished.request.exact_refs();
            bool valid=rows.rows_size()==q.inputs_size()&&rows.reachable()==q.reachable()&&rows.tags_only()==q.tags_only();
            for(int i=0;valid&&i<rows.rows_size();++i)valid=rows.rows(i).input()==q.inputs(i);
            if(!valid){offline(tr("引用解析响应与请求不一致，请重新打开仓库。"));return;}
            if(pages_->currentWidget()==historyPage_)showExactRefs(rows);
        }
        if(!responseMatched&&(kind==Kind::IndexObject&&r.has_index_object()&&r.index_object().has_selection()&&r.index_object().selection().tree_id()==repo_.tree_id()&&r.index_object().selection().SerializeAsString()==finished.request.index_object().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_){
                const auto &v=r.index_object();const bool readTree=v.selection().mode()=="read_tree";
                const bool slotBlocked=readTree&&v.status()=="private_slot_occupied";
                const auto digest=[](const std::string&x,size_t n){return x.size()==n&&x.find_first_not_of("0123456789abcdef")==std::string::npos;};
                const auto readWidth=repo_.object_format()=="sha256"?64u:repo_.object_format()=="sha1"?40u:0u;
                if(readTree){
                    bool valid=readWidth!=0&&v.private_only()&&v.source_index_observed()&&v.source_index_unchanged()&&digest(v.private_slot_id(),64)&&
                        (v.source_index_present()?digest(v.source_index_digest(),64)&&digest(v.source_index_identity(),64):v.source_index_digest().empty()&&v.source_index_identity().empty())&&
                        v.snapshot_id().empty()&&v.index_identity().empty()&&v.blockers().empty()&&v.content_oid().empty()&&!v.old_mode()&&!v.new_mode()&&!v.live_raw_verified()&&!v.private_mode_candidate_verified()&&v.rows_size()<=512;
                    if(slotBlocked)valid&=!v.private_slot_absent_verified()&&v.private_index_digest().empty()&&v.rows().empty()&&v.tree_oid().empty();
                    else valid&=v.status()=="loaded_private"&&v.private_slot_absent_verified()&&digest(v.private_index_digest(),64)&&digest(v.tree_oid(),readWidth)&&v.tree_oid()==v.selection().tree_oid();
                    QSet<QByteArray> seen;for(const auto &row:v.rows()){const auto key=QByteArray::fromStdString(row.path_key());valid&=!key.isEmpty()&&!key.contains('\0')&&!seen.contains(key)&&row.stages_size()==1;seen.insert(key);for(const auto &stage:row.stages())valid&=stage.stage()==0&&digest(stage.oid(),readWidth);}
                    if(!valid){offline(tr("临时索引来源或回读不一致，未应用。"));return;}
                }
                if(v.status()=="conflict"){showIndexTreeConflict(v);}else if(v.selection().explicitly_verify_live()){showGuardedIndexMode(v);}else{const auto gen=generation_;QDialog dlg(this);dlg.setWindowTitle(tr("私有索引模拟结果"));dlg.resize(readTree?1000:850,readTree?640:500);auto *l=column(&dlg);
                const QString state=slotBlocked?tr("临时索引位置已占用；未运行载入，请分配新位置"):v.status()=="loaded_private"?tr("已载入独立临时索引"):v.status()=="private_tree"?tr("已生成私有树对象"):v.status()=="mode_simulated_live_unverified"?tr("私有索引模式已模拟；实时内容未核验"):v.status()=="conflict"?tr("存在未合并项，禁止生成树"):v.status()=="unsupported_index_flags"?tr("存在未支持索引标志，已停止"):tr("实际索引不存在");
                auto *status=label(tr("仅私有模拟：%1；对象：%2；原模式 %3 → 新模式 %4").arg(state,qs(v.tree_oid())).arg(v.old_mode(),0,8).arg(v.new_mode(),0,8));status->setObjectName("indexObjectStatus");l->addWidget(status);
                auto *table=new QTableWidget(0,4);table->setObjectName("indexObjectRows");table->setHorizontalHeaderLabels({tr("路径"),tr("阶段"),tr("模式"),tr("对象")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);
                for(const auto &row:v.rows())for(const auto &stage:row.stages()){const int n=table->rowCount();table->insertRow(n);const QStringList cols={qs(row.display_path()),QString::number(stage.stage()),QString::number(stage.mode(),8),qs(stage.oid())};for(int c=0;c<4;c++)table->setItem(n,c,new QTableWidgetItem(cols[c]));}
                table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table,1);
                if(readTree){
                    auto *slot=new QLineEdit(qs(v.private_slot_id()));slot->setReadOnly(true);slot->setObjectName("privateIndexSlotId");slot->setAccessibleName(tr("本次应用生成的临时位置标识（不是路径）"));slot->setToolTip(slot->text());l->addWidget(label(tr("独立临时任务标识（不可作为路径）")));l->addWidget(slot);
                    auto *proof=label(tr("实际索引前后独立核对一致：%1。%2；不切换至实际索引，不验证实时工作树字节。").arg(v.source_index_present()?qs(v.source_index_digest()):tr("两次均缺失"),slotBlocked?tr("已停止，未载入临时索引"):tr("私有索引独立回读 SHA-256：%1").arg(qs(v.private_index_digest()))),"info");proof->setObjectName("privateIndexIsolationProof");l->addWidget(proof);
                }else l->addWidget(label(tr("实际索引未改变；未验证实时工作树内容。")));
                auto *copy=button(tr("复制私有树标识"));copy->setEnabled(!v.tree_oid().empty());l->addWidget(copy);connect(copy,&QPushButton::clicked,&dlg,[&v]{QApplication::clipboard()->setText(qs(v.tree_oid()));});
                int next=0;
                auto *continueCommit=button(tr("由此暂存树生成私有提交"));continueCommit->setObjectName("privateIndexCommitContinue");
                const auto hex=[](const std::string &x){return x.find_first_not_of("0123456789abcdef")==std::string::npos&&x.find_first_not_of('0')!=std::string::npos;};
                const size_t oidWidth=repo_.object_format()=="sha256"?64u:repo_.object_format()=="sha1"?40u:0u;
                continueCommit->setEnabled(v.private_only()&&v.status()=="private_tree"&&v.selection().mode()=="write_tree"&&oidWidth!=0&&v.tree_oid().size()==oidWidth&&hex(v.tree_oid())&&v.snapshot_id().size()==64&&hex(v.snapshot_id()));
                l->addWidget(continueCommit);connect(continueCommit,&QPushButton::clicked,&dlg,[&]{next=1;dlg.accept();});
                if(slotBlocked){auto *fresh=button(tr("分配新的独立位置并重试"),true);fresh->setObjectName("privateIndexFreshSlot");l->addWidget(fresh);connect(fresh,&QPushButton::clicked,&dlg,[&]{next=2;dlg.accept();});}
                if(readTree&&!slotBlocked&&!repo_.bare()){
                    auto *parallel=button(tr("保留只读回执并查看实际暂存区"),true);parallel->setObjectName("privateIndexParallelRead");l->addWidget(parallel);connect(parallel,&QPushButton::clicked,&dlg,[&]{next=3;dlg.accept();});
                }
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::accept);
                const auto outcome=dlg.exec();const bool current=hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==v.selection().tree_id()&&pages_->currentWidget()==historyPage_;
                if(outcome==QDialog::Accepted&&next==2&&current&&slotBlocked){gitdock::v1::Request fresh;*fresh.mutable_index_object()=v.selection();queue({Kind::IndexObject,std::move(fresh)});}
                else if(outcome==QDialog::Accepted&&next==3&&current&&readTree&&!slotBlocked&&!repo_.bare()){
                    for(auto *old:findChildren<QDialog*>("privateIndexRetainedReadback"))old->close();
                    auto *receipt=new QDialog(this);receipt->setObjectName("privateIndexRetainedReadback");receipt->setWindowTitle(tr("原临时索引回执（只读快照）"));receipt->setAttribute(Qt::WA_DeleteOnClose);receipt->setWindowModality(Qt::NonModal);receipt->resize(880,530);auto *rl=column(receipt,16);
                    auto *notice=label(tr("已结束的独立临时任务；仅保留原回读记录，绝不作为实际暂存区。主窗口可刷新真实索引，原回执不会随之改变。"),"info");notice->setObjectName("privateIndexRetainedNotice");rl->addWidget(notice);
                    auto *scope=label(tr("原固定树：%1\n原实际索引核对：%2\n原临时索引回读：%3").arg(qs(v.tree_oid()),v.source_index_present()?qs(v.source_index_digest()):tr("缺失"),qs(v.private_index_digest())));scope->setObjectName("privateIndexRetainedScope");rl->addWidget(scope);
                    auto *slot=new QLineEdit(qs(v.private_slot_id()),receipt);slot->setReadOnly(true);slot->setObjectName("privateIndexRetainedSlotId");rl->addWidget(slot);
                    auto *rows=new QTableWidget(0,4,receipt);rows->setObjectName("privateIndexRetainedRows");rows->setHorizontalHeaderLabels({tr("临时路径"),tr("阶段"),tr("模式"),tr("对象")});rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->horizontalHeader()->setStretchLastSection(true);
                    for(const auto &row:v.rows())for(const auto &stage:row.stages()){const int n=rows->rowCount();rows->insertRow(n);const QStringList cells={qs(row.display_path()),QString::number(stage.stage()),QString::number(stage.mode(),8),qs(stage.oid())};for(int i=0;i<cells.size();++i){auto *item=new QTableWidgetItem(cells[i]);item->setToolTip(visiblePath(cells[i]).toHtmlEscaped());rows->setItem(n,i,item);}}
                    rl->addWidget(rows,1);auto *dismiss=button(tr("关闭原回执"));dismiss->setObjectName("privateIndexRetainedClose");rl->addWidget(dismiss);connect(dismiss,&QPushButton::clicked,receipt,&QDialog::close);
                    pages_->setCurrentWidget(workspacePage_);loadStaged();receipt->show();
                }
                else if(outcome==QDialog::Accepted&&next==1&&current){
                    const auto tree=repo_.tree_id();QDialog form(this);form.setWindowTitle(tr("由暂存快照生成私有提交"));auto *fl=column(&form);
                    auto *object=new QLineEdit(qs(v.tree_oid()));object->setObjectName("privateIndexCommitTree");object->setReadOnly(true);fl->addWidget(object);
                    auto *snapshot=new QLineEdit(qs(v.snapshot_id()));snapshot->setObjectName("privateIndexCommitSnapshot");snapshot->setReadOnly(true);fl->addWidget(snapshot);
                    auto *parent=new QLineEdit(qs(repo_.head_oid()));parent->setObjectName("privateIndexCommitParents");parent->setPlaceholderText(tr("父提交完整标识，以空格分隔"));fl->addWidget(parent);
                    auto *root=new QCheckBox(tr("明确生成根提交"));fl->addWidget(root);
                    auto *message=new QTextEdit;message->setObjectName("privateIndexCommitMessage");message->setPlaceholderText(tr("提交说明"));fl->addWidget(message);
                    fl->addWidget(label(tr("重新核验原暂存索引、树标识及同一仓库身份。不使用实时内容、真实作者或签名，不发布对象。")));
                    auto *run=button(tr("核对并生成私有提交"));run->setObjectName("privateIndexCommitRun");fl->addWidget(run);connect(run,&QPushButton::clicked,&form,&QDialog::accept);
                    auto *cancel=button(tr("取消"));cancel->setDefault(true);fl->addWidget(cancel);connect(cancel,&QPushButton::clicked,&form,&QDialog::reject);
                    if(form.exec()==QDialog::Accepted&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==tree&&pages_->currentWidget()==historyPage_){
                        gitdock::v1::Request req;auto *q=req.mutable_commit_construct();q->set_tree_id(tree);q->set_mode("commit");q->set_tree_oid(v.tree_oid());q->set_from_private_index(true);q->set_expected_index_snapshot(v.snapshot_id());q->set_allow_root(root->isChecked());q->set_message(utf8(message->toPlainText()));for(const auto &p:parent->text().split(' ',Qt::SkipEmptyParts))q->add_parents(utf8(p));queue({Kind::CommitConstruct,std::move(req)});
                    }
                }
                }
            }
        }
        if(!responseMatched&&(kind==Kind::BinaryStageExportCopy&&r.has_private_export()&&r.private_export().has_selection()&&r.private_export().selection().tree_id()==repo_.tree_id()&&r.private_export().selection().SerializeAsString()==finished.request.private_export().SerializeAsString())){responseMatched=true;
            if(finished.binaryStageExport)completeBinaryStageExportCopy(*finished.binaryStageExport,r.private_export(),cancellationRequested);else binaryStageExportUnavailable();
        }
        if(!responseMatched&&(kind==Kind::PrivateExport&&r.has_private_export()&&r.private_export().has_selection()&&r.private_export().selection().tree_id()==repo_.tree_id()&&r.private_export().selection().SerializeAsString()==finished.request.private_export().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_){
                const auto &v=r.private_export();if(v.status()=="object_type_not_blob"){
                    const auto &q=v.selection();const auto len=repo_.object_format()=="sha256"?64u:40u;
                    const auto &oid=q.blob_oid();const auto &kind=v.observed_object_type();
                    if(!v.private_only()||q.mode()!="blob"||!q.confirm_private()||q.external_destination()||q.auto_open()||q.all()||!q.paths().empty()||!q.expected_snapshot().empty()||!q.expected_index_identity().empty()||
                        oid.size()!=len||oid.find_first_not_of("0123456789abcdef")!=std::string::npos||oid.find_first_not_of('0')==std::string::npos||(kind!="tree"&&kind!="commit"&&kind!="tag")||
                        v.private_output_verified()||!v.output_path().empty()||!v.rows().empty()||!v.conflicts().empty()||!v.blockers().empty()||!v.snapshot_id().empty()||!v.index_identity().empty()){
                        offline(tr("临时提取类型回执不一致"));return;
                    }
                    const auto gen=generation_;QDialog dlg(this);dlg.setWindowTitle(tr("临时提取 · 类型阻止"));auto *l=column(&dlg);
                    auto *state=label(tr("实际对象类型：%1。只有 blob 可提取文件；未创建临时副本，不调用外部程序。").arg(qs(kind)));state->setObjectName("privateExtractTypeBlocker");l->addWidget(state);
                    auto *id=new QLineEdit(qs(oid));id->setReadOnly(true);id->setObjectName("privateExtractBlockedOid");l->addWidget(id);
                    auto *inspect=button(tr("改用对象检查器"));inspect->setObjectName("privateExtractInspect");l->addWidget(inspect);connect(inspect,&QPushButton::clicked,&dlg,&QDialog::accept);
                    auto *close=button(tr("取消"));close->setDefault(true);l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
                    if(dlg.exec()==QDialog::Accepted&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==q.tree_id()&&pages_->currentWidget()==historyPage_){
                        gitdock::v1::Request req;auto *next=req.mutable_object_inspect();next->set_tree_id(q.tree_id());next->set_oid(oid);queue({Kind::ObjectInspect,std::move(req)});
                    }
                }else if(v.status()=="blocked_special_or_conflict"){showPrivateExportBlocked(v);}else{if(!exactPrivateExportOutput(v,repo_.object_format()=="sha256"?64u:40u)){offline(tr("私有导出回读证据不一致"));return;}QDialog dlg(this);dlg.setWindowTitle(tr("临时副本结果"));dlg.setMinimumSize(560,440);dlg.resize(880,620);auto *l=column(&dlg,14);l->setSpacing(8);l->addWidget(label(v.selection().mode()=="blob"?tr("对象检查 / GD-105 · 私有临时提取"):tr("索引检查 · 私有临时导出"),"section"));
                const QString stateText=v.status()=="private_exported"?tr("已创建私有临时副本并逐项回读核验"):v.status()=="blocked_special_or_conflict"?tr("存在未合并或特殊条目，已停止"):tr("没有可导出条目");
                auto *state=label(tr("状态：%1；临时副本关闭仓库后清理").arg(stateText));state->setObjectName("privateExportStatus");l->addWidget(state);
                l->addWidget(label(tr("实际私有临时路径")));
                auto *path=new QLineEdit(qs(v.output_path()));path->setObjectName("privateExportPath");path->setReadOnly(true);path->setToolTip(path->text());path->setAccessibleName(tr("完整私有临时路径（可选择复制）"));l->addWidget(path);
                l->addWidget(label(tr("实际回读成员"),"section"));auto *list=new QListWidget;list->setObjectName("privateExportRows");list->setTextElideMode(Qt::ElideNone);list->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);list->setHorizontalScrollBarPolicy(Qt::ScrollBarAsNeeded);
                for(const auto &row:v.rows()){
                    auto *item=new QListWidgetItem(qs(row.display_path())+tr(" · %1 字节 · 已回读").arg(qulonglong(row.size())));
                    const auto proof=tr("成员：%1\n对象类型：blob\n完整对象：%2\nSHA-256：%3\n实际大小：%4 字节 · 已回读核验").arg(qs(row.display_path()),qs(row.oid()),qs(row.sha256())).arg(qulonglong(row.size()));
                    item->setToolTip(proof);item->setData(Qt::AccessibleTextRole,proof);list->addItem(item);
                }
                for(const auto &conflict:v.conflicts()){auto *item=new QListWidgetItem(tr("阻止：%1").arg(qs(conflict)));item->setToolTip(item->text());list->addItem(item);}l->addWidget(list,1);
                l->addWidget(label(tr("所选成员 · 完整回读证据（可选择复制）")));
                auto *selected=new QPlainTextEdit;selected->setObjectName("privateExportSelectedEvidence");selected->setReadOnly(true);selected->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);selected->setAccessibleName(tr("所选完整成员和回读摘要"));selected->setMinimumHeight(selected->fontMetrics().lineSpacing()*5+16);selected->setMaximumHeight(selected->fontMetrics().lineSpacing()*8+20);l->addWidget(selected);
                connect(list,&QListWidget::currentItemChanged,&dlg,[selected](QListWidgetItem *current,QListWidgetItem *){selected->setPlainText(current?current->toolTip():QString());selected->setToolTip(selected->toPlainText());});if(list->count())list->setCurrentRow(0);
                auto *actions=new QHBoxLayout;actions->addStretch();l->addLayout(actions);
                auto *copy=button(tr("复制临时路径"));copy->setObjectName("privateExportCopyPath");copy->setEnabled(!v.output_path().empty());actions->addWidget(copy);connect(copy,&QPushButton::clicked,&dlg,[&v]{QApplication::clipboard()->setText(qs(v.output_path()));});
                bool another=false;const auto gen=generation_;
                auto *close=button(tr("关闭"));actions->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::accept);
                if(v.selection().mode()=="blob"&&v.private_output_verified()){auto *fresh=button(tr("重新选择并创建另一份独立临时副本"),true);fresh->setObjectName("privateExtractNewLocation");actions->addWidget(fresh);connect(fresh,&QPushButton::clicked,&dlg,[&]{another=true;dlg.accept();});}
                dlg.exec();if(another&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==v.selection().tree_id()&&pages_->currentWidget()==historyPage_){
                    if(auto *action=findChild<QPushButton*>("blobExtractButton"))action->click();
                }
                }
            }
        }
        if(!responseMatched&&(kind==Kind::TreeConstruct&&r.has_tree_construct()&&r.tree_construct().tree_id()==repo_.tree_id()&&r.tree_construct().tree_id()==finished.request.tree_construct().tree_id())){responseMatched=true;
            const auto &v=r.tree_construct();const auto &q=finished.request.tree_construct();
            const bool blocked=v.issues_size()>0;const size_t width=repo_.object_format()=="sha256"?64u:repo_.object_format()=="sha1"?40u:0u;
            const auto fullOid=[width](const std::string &oid){return width!=0&&oid.size()==width&&oid.find_first_not_of("0123456789abcdef")==std::string::npos&&oid.find_first_not_of('0')!=std::string::npos;};
            const auto kindForMode=[](uint32_t mode)->std::string {switch(mode){case 0100644:case 0100755:case 0120000:return "blob";case 0040000:return "tree";case 0160000:return "commit";default:return {};}};
            bool exact=v.private_only()&&!q.production_write()&&!q.allow_missing();
            if(blocked){
                exact=exact&&v.tree_oid().empty()&&v.members_size()==0&&!v.object_readback_verified();
                uint32_t last=0;for(const auto &issue:v.issues()){
                    if(issue.row()<=last||issue.row()>uint32_t(q.members_size())){exact=false;break;}last=issue.row();const auto kind=kindForMode(q.members(int(last-1)).mode());
                    const std::string reason=issue.reason();
                    if(reason=="type_mismatch")exact=exact&&!kind.empty()&&issue.expected_type()==kind&&issue.actual_type()!=kind&&(issue.actual_type()=="blob"||issue.actual_type()=="tree"||issue.actual_type()=="commit"||issue.actual_type()=="tag");
                    else if(reason=="invalid_oid")exact=exact&&!kind.empty()&&issue.expected_type()==kind&&issue.actual_type().empty();
                    else exact=exact&&(reason=="invalid_name"||reason=="invalid_mode"||reason=="duplicate_name")&&issue.expected_type().empty()&&issue.actual_type().empty();
                }
            }else{
                exact=exact&&v.object_readback_verified()&&v.members_size()==q.members_size()&&fullOid(v.tree_oid());
                QSet<QString> seen;for(const auto &row:v.members()){
                    int matches=0;for(const auto &input:q.members())if(input.name()==row.name()&&input.mode()==row.mode()&&input.oid()==row.oid())matches++;
                    exact=exact&&matches==1&&fullOid(row.oid())&&!seen.contains(qs(row.name()));seen.insert(qs(row.name()));
                }
            }
            if(!exact){offline(tr("私有树响应与请求不一致，请重新打开仓库。"));return;}
            if(pages_->currentWidget()==historyPage_){
                const auto gen=generation_;QDialog dlg(this);dlg.setWindowTitle(tr("构建目录树结果"));dlg.setMinimumSize(560,440);dlg.resize(880,590);auto *l=column(&dlg,14);l->setSpacing(8);
                l->addWidget(label(tr("对象检查 / GD-102 · 构建目录树"),"section"));
                auto *status=label(blocked?tr("严格校验未通过；未生成树。请修正所列清单行后重新核对。"):tr("已在私有对象库构建并独立核对标识及成员；未发布到实际仓库。"),"info");
                status->setObjectName("treeConstructStatus");l->addWidget(status);
                l->addWidget(label(tr("构建结果 · 完整树标识")));
                auto *id=new QLineEdit(qs(v.tree_oid()));id->setObjectName("treeConstructOid");id->setReadOnly(true);id->setToolTip(id->text());id->setAccessibleName(tr("完整树标识（仅私有核验）"));id->setPlaceholderText(tr("未生成树"));l->addWidget(id);
                l->addWidget(label(blocked?tr("需要修正的实际清单行"):tr("已核验树成员"),"section"));
                auto *list=new QListWidget;list->setObjectName("treeConstructRows");list->setTextElideMode(Qt::ElideNone);list->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);list->setHorizontalScrollBarPolicy(Qt::ScrollBarAsNeeded);
                if(blocked){for(const auto &issue:v.issues()){
                    const auto reason=issue.reason();QString why;
                    if(reason=="type_mismatch")why=tr("类型不符：需要 %1，实际 %2").arg(qs(issue.expected_type()),qs(issue.actual_type()));
                    else if(reason=="invalid_name")why=tr("名称无效");
                    else if(reason=="invalid_mode")why=tr("模式无效");
                    else if(reason=="invalid_oid")why=tr("完整对象标识无效");
                    else why=tr("重复或大小写冲突的名称");
                    list->addItem(tr("非空清单第 %1 行：%2").arg(issue.row()).arg(why));
                }}else for(const auto &row:v.members())list->addItem(qs(row.name())+" "+QString::number(row.mode(),8)+" "+qs(row.oid()));
                for(int i=0;i<list->count();++i){auto *item=list->item(i);item->setToolTip(item->text());item->setData(Qt::AccessibleTextRole,item->text());}
                l->addWidget(list,1);
                l->addWidget(label(tr("所选清单行 · 完整内容（可选择复制）")));
                auto *selected=new QPlainTextEdit;selected->setObjectName("treeConstructSelectedRow");selected->setReadOnly(true);selected->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);selected->setAccessibleName(tr("所选完整清单行"));selected->setFixedHeight(selected->fontMetrics().lineSpacing()*3+16);l->addWidget(selected);
                connect(list,&QListWidget::currentItemChanged,&dlg,[selected](QListWidgetItem *current,QListWidgetItem *){selected->setPlainText(current?current->text():QString());selected->setToolTip(selected->toPlainText());});if(list->count())list->setCurrentRow(0);
                auto *actions=new QHBoxLayout;actions->addStretch();l->addLayout(actions);
                auto *close=button(tr("关闭"));actions->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
                auto *copy=button(tr("复制完整树标识"),true);copy->setObjectName("treeConstructCopy");copy->setEnabled(!blocked);actions->addWidget(copy);connect(copy,&QPushButton::clicked,&dlg,&QDialog::accept);
                if(dlg.exec()==QDialog::Accepted&&!blocked&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==v.tree_id()&&pages_->currentWidget()==historyPage_)QApplication::clipboard()->setText(qs(v.tree_oid()));
            }
        }
        if(!responseMatched&&(kind==Kind::CommitConstruct&&r.has_commit_construct()&&r.commit_construct().tree_id()==repo_.tree_id()&&r.commit_construct().tree_id()==finished.request.commit_construct().tree_id()&&r.commit_construct().mode()==finished.request.commit_construct().mode())){responseMatched=true;
            const auto &selection=finished.request.commit_construct();const auto &response=r.commit_construct();
            const size_t width=repo_.object_format()=="sha256"?64u:repo_.object_format()=="sha1"?40u:0u;
            const auto hex=[](const std::string &x,size_t n){return n!=0&&x.size()==n&&x.find_first_not_of("0123456789abcdef")==std::string::npos&&x.find_first_not_of('0')!=std::string::npos;};
            bool exact=response.private_only()&&response.object_readback_verified()&&hex(response.raw_sha256(),64)&&hex(response.oid(),width)&&response.identity()=="GitDock Preview (synthetic)"&&!selection.production_write()&&!selection.sign();
            if(selection.mode()=="commit"){exact=exact&&hex(response.tree_oid(),width)&&response.tree_oid()==selection.tree_oid()&&response.parents_size()==selection.parents_size();for(int i=0;exact&&i<response.parents_size();++i)exact=hex(response.parents(i),width)&&response.parents(i)==selection.parents(i);}
            else exact=exact&&selection.mode()=="tag"&&hex(response.target_oid(),width)&&response.target_oid()==selection.target_oid()&&response.tag_name()==selection.tag_name()&&(response.target_type()=="commit"||response.target_type()=="tree"||response.target_type()=="blob"||response.target_type()=="tag")&&(selection.expected_target_type().empty()||response.target_type()==selection.expected_target_type());
            if(!exact){offline(tr("私有对象响应与请求不一致，请重新打开仓库。"));return;}
            if(pages_->currentWidget()==historyPage_){
                const auto &v=r.commit_construct();const auto gen=generation_;QDialog dlg(this);dlg.setWindowTitle(tr("私有对象生成结果"));auto *l=column(&dlg);
                auto *id=new QLineEdit(qs(v.oid()));id->setObjectName("commitConstructOid");id->setReadOnly(true);l->addWidget(id);
                auto *proof=label(tr("对象原始字节及完整标识已独立核对；SHA-256：%1").arg(qs(v.raw_sha256())));proof->setObjectName("commitConstructReadback");proof->setWordWrap(true);l->addWidget(proof);
                if(v.mode()=="tag"){auto *target=label(tr("目标 %1：%2；标签名称：%3；尚未建立标签引用。").arg(qs(v.target_type()),qs(v.target_oid()),qs(v.tag_name())));target->setObjectName("commitConstructTarget");target->setWordWrap(true);l->addWidget(target);}
                l->addWidget(label(tr("对象类型：%1；合成身份：%2；未发布对象或建立引用。").arg(qs(v.mode()),qs(v.identity()))));
                int next=0;
                auto *copy=button(tr("复制完整对象标识"));copy->setObjectName("commitConstructCopy");l->addWidget(copy);connect(copy,&QPushButton::clicked,&dlg,[&]{next=1;dlg.accept();});
                if(selection.from_private_index()){
                    l->addWidget(label(tr("来源：独立复核的暂存快照 %1。候选提交未发布，不能直接更新真实引用。").arg(qs(selection.expected_index_snapshot()))));
                    auto *review=button(tr("复核指定测试引用（只读）"));review->setObjectName("privateCommitRefReview");l->addWidget(review);connect(review,&QPushButton::clicked,&dlg,[&]{next=2;dlg.accept();});
                }
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
                if(dlg.exec()==QDialog::Accepted&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==v.tree_id()&&pages_->currentWidget()==historyPage_){
                    if(next==1)QApplication::clipboard()->setText(qs(v.oid()));
                    else if(next==2){
                        QDialog form(this);form.setWindowTitle(tr("私有候选的真实引用只读复核"));auto *fl=column(&form);
                        auto *name=new QLineEdit("refs/heads/review");name->setObjectName("privateCommitRefName");fl->addWidget(name);
                        auto *old=new QLineEdit;old->setObjectName("privateCommitRefOld");old->setPlaceholderText(tr("指定引用的预期完整旧值"));fl->addWidget(old);
                        auto *target=new QLineEdit(qs(v.oid()));target->setReadOnly(true);fl->addWidget(target);
                        fl->addWidget(label(tr("候选未发布到真实对象库，更新实际引用仍禁用。仅核对观察到的旧值、对象与占用。")));
                        auto *run=button(tr("只读核对"));run->setObjectName("privateCommitRefRun");fl->addWidget(run);connect(run,&QPushButton::clicked,&form,&QDialog::accept);
                        auto *cancel=button(tr("取消"));cancel->setDefault(true);fl->addWidget(cancel);connect(cancel,&QPushButton::clicked,&form,&QDialog::reject);
                        if(form.exec()==QDialog::Accepted&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==v.tree_id()&&pages_->currentWidget()==historyPage_){
                            gitdock::v1::Request req;auto *q=req.mutable_ref_update_review();q->set_tree_id(v.tree_id());q->set_name(utf8(name->text()));q->set_expected_old(utf8(old->text()));q->set_target_oid(v.oid());queue({Kind::RefUpdateReview,std::move(req)});
                        }
                    }
                }
            }
        }
        if(!responseMatched&&(kind==Kind::TreeIndexDiff&&r.has_tree_index_diff()&&r.tree_index_diff().has_selection()&&r.tree_index_diff().selection().tree_id()==repo_.tree_id()&&r.tree_index_diff().selection().SerializeAsString()==finished.request.tree_index_diff().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_){
                const auto &v=r.tree_index_diff();QDialog dlg(this);dlg.setWindowTitle(tr("树/索引比较结果"));dlg.resize(950,550);auto *l=column(&dlg);
                const QString state=v.status()=="invalid_left"?tr("原始端不是有效树"):v.status()=="invalid_right"?tr("目标端不是有效树"):v.status()=="conflict"?tr("存在未合并索引项"):v.status()=="empty"?tr("没有差异"):v.status()=="ok"?tr("比较完成"):tr("索引不存在");
                const auto leftShown=v.left_tree().empty()?qs(v.selection().left_tree()):qs(v.left_tree());const auto rightShown=v.right_tree().empty()?qs(v.selection().right_tree()):qs(v.right_tree());
                auto *status=label(tr("状态：%1；原始树：%2；目标树：%3").arg(state,leftShown,rightShown));status->setObjectName("treeDiffStatus");l->addWidget(status);
                auto *table=new QTableWidget(v.rows_size(),4);table->setObjectName("treeDiffRows");table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("文件"),tr("类型"),tr("新增"),tr("删除")});
                for(int i=0;i<v.rows_size();i++){const auto &row=v.rows(i);const auto &c=row.change();const QString type=c.kind()==gitdock::v1::STAGED_ADDED?tr("新增"):c.kind()==gitdock::v1::STAGED_DELETED?tr("删除"):c.kind()==gitdock::v1::STAGED_MODIFIED?tr("修改"):tr("类型变化");const QStringList cols={qs(c.display_path()),type,row.has_stat()?(row.stat().binary()?tr("二进制"):QString::number(qulonglong(row.stat().added()))):tr("未知"),row.has_stat()?(row.stat().binary()?tr("二进制"):QString::number(qulonglong(row.stat().deleted()))):tr("未知")};for(int j=0;j<4;j++)table->setItem(i,j,new QTableWidgetItem(cols[j]));}
                table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table);
                if(!v.patch().empty()){auto *patch=new QTextEdit;patch->setObjectName("treeDiffPatch");patch->setReadOnly(true);patch->setPlainText(qs(v.patch()));l->addWidget(patch);}
                for(const auto &conflict:v.conflicts())l->addWidget(label(tr("未合并：%1").arg(qs(conflict))));
                int action=0;auto *open=button(tr("查看差异块"));open->setEnabled(false);l->addWidget(open);connect(table,&QTableWidget::currentCellChanged,open,[open](int row,int,int,int){open->setEnabled(row>=0);});connect(open,&QPushButton::clicked,&dlg,[&]{action=1;dlg.accept();});
                auto *swap=button(tr("交换两端"));swap->setEnabled(v.selection().mode()=="tree"&&!v.left_tree().empty()&&!v.right_tree().empty());l->addWidget(swap);connect(swap,&QPushButton::clicked,&dlg,[&]{action=2;dlg.accept();});
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
                if(dlg.exec()==QDialog::Accepted&&hasRepo_&&repo_.tree_id()==v.selection().tree_id()&&pages_->currentWidget()==historyPage_){
                    gitdock::v1::Request req;auto *q=req.mutable_tree_index_diff();*q=v.selection();q->set_expected_snapshot(v.snapshot_id());
                    if(action==1&&table->currentRow()>=0)q->set_path_key(v.rows(table->currentRow()).change().path_key());else if(action==2){q->set_left_tree(v.right_tree());q->set_right_tree(v.left_tree());q->clear_path_key();}else return;
                    queue({Kind::TreeIndexDiff,std::move(req)});
                }
            }
        }
        if(!responseMatched&&(kind==Kind::AdvancedLog&&r.has_advanced_log()&&r.advanced_log().session_id()==finished.request.advanced_log().session_id()&&r.advanced_log().tree_id()==finished.request.advanced_log().tree_id())){responseMatched=true;
            if(advancedLogPresentationCurrent(finished))showTerminalSessions(r.advanced_log().session_id());
        }
        if(!responseMatched&&(kind==Kind::PrivateClone&&r.has_private_clone()&&hasRepo_&&r.private_clone().tree_id()==repo_.tree_id()&&r.private_clone().tree_id()==finished.request.private_clone().tree_id()&&r.private_clone().branch()==finished.request.private_clone().branch())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showPrivateClone(r.private_clone());
        }
        if(!responseMatched&&(kind==Kind::CollaborationLocal&&r.has_collaboration_local()&&r.collaboration_local().tree_id()==repo_.tree_id()&&r.collaboration_local().screen()==finished.request.collaboration_local().screen())){responseMatched=true;
            const auto &v=r.collaboration_local();const auto &q=finished.request.collaboration_local();
            if(v.has_sparse_index_review()!=q.observe_sparse_index()){offline(tr("暂存例外观察范围不一致"));return;}
            if(q.observe_sparse_index()&&!sparseIndexResultValid(q,v)){offline(tr("固定 HEAD、规则或暂存例外观察结果不一致"));return;}
            if(v.recursive_local_observed()!=q.observe_recursive_local()){offline(tr("本机递归模块观察范围不一致"));return;}
            if(q.observe_recursive_local()){
                bool valid=v.screen()==54&&v.status()=="recursive_local_preflight"&&v.resolved_oid()==repo_.head_oid()&&v.rows_size()>=1&&v.rows_size()<=2&&v.total()==uint(v.rows_size())&&!v.truncated()&&v.rows(0).path_key()==q.path_key();
                const auto len=repo_.object_format()=="sha256"?64u:40u;auto oidOk=[len](const std::string &id){return id.size()==len&&id.find_first_not_of("0123456789abcdef")==std::string::npos&&id.find_first_not_of('0')!=std::string::npos;};
                for(int i=0;valid&&i<v.rows_size();++i){const auto &row=v.rows(i);const auto state=row.local_observation();
                    const bool unknown=state=="unavailable_or_unsafe",observed=state=="head_matches_recorded"||state=="head_differs_recorded";
                    valid=row.state()=="gitlink"&&oidOk(row.oid())&&((unknown&&row.local_head_oid().empty()&&row.staged_observation()=="unknown"&&row.working_observation()=="unknown")||
                        (observed&&oidOk(row.local_head_oid())&&((state=="head_matches_recorded")== (row.local_head_oid()==row.oid()))&&(row.staged_observation()=="index_inventory_matches_head"||row.staged_observation()=="index_inventory_differs_head"||row.staged_observation()=="unknown")&&
                         (row.working_observation()=="unknown"||row.working_observation()=="tracked_raw_difference"||row.working_observation()=="tracked_raw_match_cleanliness_unknown")));
                    if(i==1){const auto prefix=q.path_key()+"/";valid=valid&&row.path_key().compare(0,prefix.size(),prefix)==0&&row.path_key().size()>prefix.size()&&row.path_key().find('/',prefix.size())==std::string::npos&&v.rows(0).local_observation()=="head_matches_recorded";}
                }if(!valid){offline(tr("所选模块及嵌套观察结果不一致"));return;}
            }
            if(q.observe_sparse_index())setStatus(tr("暂存例外观察完成；仅为查询时快照，未应用规则。"));
            if(pages_->currentWidget()==historyPage_)showLocalCollaboration(v);
        }
        if(!responseMatched&&(kind==Kind::SnapshotExport&&r.has_snapshot_export()&&r.snapshot_export().tree_id()==repo_.tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showSnapshotExport(r.snapshot_export());
        }
        if(!responseMatched&&(kind==Kind::WorktreeAddReview&&r.has_worktree_add_review()&&r.worktree_add_review().tree_id()==repo_.tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showWorktreeAddReview(r.worktree_add_review());
        }
        if(!responseMatched&&(kind==Kind::OpenRelatedWorktree&&r.has_repository())){responseMatched=true;
            if(r.repository().common_dir()!=repo_.common_dir()){offline(tr("工作树公共库响应不一致"));return;}
            // Related-worktree open constructs a new core Context too.
            // Do not carry a previous ordinary authorization/selection back
            // if the user switches away and later returns to the same tree.
            ordinaryUnstageLinesReview_.Clear();ordinaryUnstageLinesBackup_.Clear();ordinaryUnstageLinesConfirmed_=false;
            ordinaryFileDeleteReview_.Clear();ordinaryFileDeleteBackup_.Clear();ordinaryCleanReview_.Clear();ordinaryCleanBackup_.Clear();
            ordinaryUnstageReview_.Clear();ordinaryUnstageBackup_.Clear();ordinaryUnstageConfirmed_=false;
            ordinaryConflictIndexReview_.Clear();ordinaryConflictIndexBackup_.Clear();ordinaryManualConflictReview_.Clear();
    ordinaryRestoreReview_.Clear();ordinaryRestoreBackup_.Clear();ordinaryRestoreConfirmed_=false;
            ordinaryUntrackReview_.Clear();ordinaryUntrackBackup_.Clear();ordinaryUntrackConfirmed_=false;ordinaryStageIntent_.reset();
            ordinaryFileInput_.Clear();ordinaryMoveResume_.reset();ordinaryStashOid_.clear();ordinaryApplySelected_=false;
            authorizedPath_=qs(r.repository().root());commitMessageDraft_.clear();listedDetailOid_.clear();more_=false;indexId_=0;indexScope_.clear();model_.clear();clearDetail();clearStaged();stagedFilter_->clear();branches_->clear();showRepository(r.repository());
        }
        if(!responseMatched&&(kind==Kind::ComponentDiagnostic&&r.has_component_diagnostic()&&r.component_diagnostic().screen()==finished.request.component_diagnostic().screen()&&r.component_diagnostic().tree_id()==finished.request.component_diagnostic().tree_id())){responseMatched=true;
            const auto &v=r.component_diagnostic();
            if(v.screen()==190&&(cancellationRequested||!finished.legacyLineDiagnosticSelection||!legacyLineDiagnosticSelectionCurrent(*finished.legacyLineDiagnosticSelection)))
                setStatus(tr("旧版行追溯的原诊断选择已失效；不打开新文件或其他任务，请重新选择。"));
            else if(((v.screen()!=197&&v.screen()!=193&&v.screen()!=196&&v.screen()!=189)||!cancellationRequested)&&componentSourcePage_==pages_->currentWidget()&&v.context_verified()==hasRepo_&&v.tree_id()==(hasRepo_?repo_.tree_id():std::string()))showInternalComponent(v,finished);
        }
        if(!responseMatched&&(kind==Kind::ObjectPairDiff&&r.has_object_pair_diff()&&r.object_pair_diff().tree_id()==repo_.tree_id()&&r.object_pair_diff().tree_id()==finished.request.object_pair_diff().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_){
                const auto &v=r.object_pair_diff();QDialog dlg(this);dlg.setWindowTitle(tr("对象对比较结果"));dlg.resize(950,550);auto *l=column(&dlg);
                auto *status=label(v.status()=="invalid_record"?tr("第 %1 对无效；起始字节 %2").arg(v.failed_pair()).arg(v.failed_offset()):tr("状态：%1").arg(qs(v.status())));status->setObjectName("objectPairStatus");l->addWidget(status);
                auto *table=new QTableWidget(v.rows_size(),4);table->setObjectName("objectPairRows");table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("顺序"),tr("路径"),tr("新增"),tr("删除")});
                for(int i=0;i<v.rows_size();i++){const auto &row=v.rows(i);const QStringList cols={QString::number(row.line()),qs(row.display_path()),row.has_stat()?(row.stat().binary()?tr("二进制"):QString::number(qulonglong(row.stat().added()))):tr("未知"),row.has_stat()?(row.stat().binary()?tr("二进制"):QString::number(qulonglong(row.stat().deleted()))):tr("未知")};for(int j=0;j<4;j++)table->setItem(i,j,new QTableWidgetItem(cols[j]));}
                table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table);auto *patch=new QTextEdit;patch->setObjectName("objectPairPatch");patch->setReadOnly(true);l->addWidget(patch);
                connect(table,&QTableWidget::currentCellChanged,patch,[&](int row,int,int,int){patch->setPlainText(row>=0?qs(v.rows(row).patch()):QString());});if(v.rows_size()>0)table->setCurrentCell(0,0);
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::accept);dlg.exec();
            }
        }
        if(!responseMatched&&(kind==Kind::RevisionFormatWorkbench&&r.has_revision_format()&&r.revision_format().tree_id()==repo_.tree_id()&&r.revision_format().tree_id()==finished.request.revision_format().tree_id()&&r.revision_format().full_oid()==finished.request.revision_format().full_oid())){responseMatched=true;
            if(pages_->currentWidget()==revisionFormatWorkbench_)showRevisionFormatWorkbench(finished.request.revision_format(),r.revision_format(),cancellationRequested);
        }
        if(!responseMatched&&(kind==Kind::RevisionFormat&&r.has_revision_format()&&r.revision_format().tree_id()==repo_.tree_id()&&r.revision_format().tree_id()==finished.request.revision_format().tree_id()&&r.revision_format().full_oid()==finished.request.revision_format().full_oid())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_){
                const auto &v=r.revision_format();QDialog dlg(this);dlg.setWindowTitle(tr("格式化修订结果"));dlg.resize(850,490);auto *l=column(&dlg);
                auto *state=label(v.status()=="ok"?tr("完整预览，共 %1 条").arg(v.total()):v.status()=="invalid_record"?tr("第 %1 行无效；%2 条尚未处理，未生成完整预览").arg(v.failed_line()).arg(v.unprocessed()):tr("原生格式化能力不可用或执行失败，未返回完整预览"));
                state->setObjectName("revisionFormatStatus");l->addWidget(state);auto *table=new QTableWidget(v.rows_size(),3);table->setObjectName("revisionFormatRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("行号"),tr("对象"),tr("提交标题")});
                QStringList output;for(int i=0;i<v.rows_size();i++){const auto &row=v.rows(i);table->setItem(i,0,new QTableWidgetItem(QString::number(row.line())));auto *id=new QTableWidgetItem(qs(row.display_oid()));id->setToolTip(qs(row.oid()));table->setItem(i,1,id);table->setItem(i,2,new QTableWidgetItem(qs(row.subject())));output.append(qs(row.display_oid())+" "+qs(row.subject()));}
                table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table);auto *copy=button(tr("复制格式化文本"));copy->setEnabled(v.status()=="ok");l->addWidget(copy);connect(copy,&QPushButton::clicked,&dlg,[output]{QApplication::clipboard()->setText(output.join(QStringLiteral("\n")));});
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::accept);dlg.exec();
            }
        }
        if(!responseMatched&&(kind==Kind::IdentityLocalDraftRead&&r.has_identity_local_draft_read()&&
            r.identity_local_draft_read().tree_id()==repo_.tree_id()&&r.identity_local_draft_read().tree_id()==finished.request.identity_local_draft_read().tree_id()&&
            finished.request.identity_local_draft_read().explicitly_read_direct_identity())){responseMatched=true;
            if(!cancellationRequested&&pages_->currentWidget()==historyPage_)showLocalIdentityDraft(r.identity_local_draft_read());
        }
        if(!responseMatched&&kind==Kind::IdentityVariablePage&&r.has_identity_variable()&&r.identity_variable().tree_id()==repo_.tree_id()&&r.identity_variable().tree_id()==finished.request.identity_variable().tree_id()&&r.identity_variable().role()==finished.request.identity_variable().role()){
            responseMatched=true;if(pages_->currentWidget()==identityPage_)showIdentityVariablePage(finished.request.identity_variable(),cancellationRequested?nullptr:&r.identity_variable(),cancellationRequested?tr("原查询已取消。"):QString{});
        }
        if(!responseMatched&&(kind==Kind::IdentityVariable&&r.has_identity_variable()&&r.identity_variable().tree_id()==repo_.tree_id()&&r.identity_variable().tree_id()==finished.request.identity_variable().tree_id())){responseMatched=true;
            if(identityVariableSink_){if(cancellationRequested)identityVariableSink_(finished.request.identity_variable(),nullptr,tr("原查询已取消。"));else identityVariableSink_(finished.request.identity_variable(),&r.identity_variable(),{});}
            else if(pages_->currentWidget()==historyPage_){
                const auto &v=r.identity_variable();QDialog dlg(this);dlg.setWindowTitle(tr("Git 逻辑变量结果"));auto *l=column(&dlg);
                auto *state=label(v.status()=="local_pair_verified"?tr("本地身份对通过隔离原生校验；有效环境身份未观察"):v.status()=="missing"?tr("本地身份缺少必要配置"):v.status()=="ambiguous"?tr("本地身份配置重复"):tr("本地身份对未通过校验"));state->setObjectName("identityVariableStatus");l->addWidget(state);
                auto *table=new QTableWidget(3,3);table->setObjectName("identityVariableRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("字段"),tr("内容"),tr("来源")});
                const QStringList f={tr("姓名"),tr("邮箱"),tr("有效身份")},values={qs(v.display_name()),v.email_configured()?tr("已配置（原值隐藏）"):tr("缺少"),tr("未观察外部或环境身份")},sources={tr("本地 user.name"),tr("本地 user.email"),tr("未读取")};
                for(int i=0;i<3;i++){table->setItem(i,0,new QTableWidgetItem(f[i]));table->setItem(i,1,new QTableWidgetItem(values[i]));table->setItem(i,2,new QTableWidgetItem(sources[i]));}table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table);
                if(v.include_present())l->addWidget(label(tr("存在外部配置引用；未读取外部文件。")));
                auto *settings=button(tr("查看仓库配置与身份"));l->addWidget(settings);connect(settings,&QPushButton::clicked,&dlg,&QDialog::accept);auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
                if(dlg.exec()==QDialog::Accepted&&hasRepo_&&repo_.tree_id()==v.tree_id()&&pages_->currentWidget()==historyPage_)localConfig_->click();
            }
        }
        if(!responseMatched&&(kind==Kind::UrlWorkbench&&r.has_text_presentation()&&r.text_presentation().tree_id()==repo_.tree_id()&&r.text_presentation().tree_id()==finished.request.text_presentation().tree_id()&&r.text_presentation().mode()=="url"&&finished.request.text_presentation().mode()=="url")){responseMatched=true;
            if(pages_->currentWidget()==urlWorkbench_)showUrlWorkbench(finished.request.text_presentation(),r.text_presentation(),cancellationRequested);
        }
        if(!responseMatched&&(kind==Kind::TextPresentation&&r.has_text_presentation()&&r.text_presentation().tree_id()==repo_.tree_id()&&r.text_presentation().tree_id()==finished.request.text_presentation().tree_id()&&r.text_presentation().mode()==finished.request.text_presentation().mode())){responseMatched=true;
            if(r.text_presentation().mode()=="column"&&columnReviewSink_)setStatus(tr("其他排版查询已结束，未应用到当前选择。"));
            else if(pages_->currentWidget()==historyPage_){
                const auto &v=r.text_presentation();QDialog dlg(this);dlg.setWindowTitle(v.mode()=="url"?tr("解析远程地址结果"):tr("多列文本排版结果"));dlg.resize(800,450);auto *l=column(&dlg);
                QString copyText;
                if(v.mode()=="url"){
                    auto *state=label(v.local()?tr("本地来源，无主机名"):v.native_confirmed()?tr("已通过原生主机解析；未联网"):tr("严格本地语法解析；原生解析器不可用"));state->setObjectName("urlParseStatus");l->addWidget(state);
                    auto *host=new QLineEdit(qs(v.host()));host->setObjectName("urlParsedHost");host->setReadOnly(true);l->addWidget(host);
                    l->addWidget(label(tr("协议：%1；端口：%2；路径：%3").arg(qs(v.scheme()),qs(v.port()),qs(v.path_hint()))));
                    if(v.credentials_hidden())l->addWidget(label(tr("认证或敏感成分已隐藏。")));copyText=qs(v.host());
                }else{
                    auto *preview=new QTextEdit;preview->setObjectName("textColumnOutput");preview->setReadOnly(true);preview->setLineWrapMode(QTextEdit::NoWrap);preview->setPlainText(v.status()=="sensitive_hidden"?tr("已存储文本包含疑似敏感内容，未展示或复制。"):qs(v.output()));l->addWidget(preview);copyText=qs(v.output());
                }
                auto *copy=button(v.mode()=="url"?tr("复制主机名"):tr("复制排版文本"));copy->setEnabled(!copyText.isEmpty());l->addWidget(copy);connect(copy,&QPushButton::clicked,&dlg,&QDialog::accept);
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
                if(dlg.exec()==QDialog::Accepted&&hasRepo_&&repo_.tree_id()==v.tree_id()&&pages_->currentWidget()==historyPage_&&!copyText.isEmpty())QApplication::clipboard()->setText(copyText);
            }
        }
        if(!responseMatched&&(kind==Kind::RefUpdateWorkbench&&r.has_ref_update_review()&&r.ref_update_review().has_selection()&&r.ref_update_review().selection().tree_id()==repo_.tree_id()&&r.ref_update_review().selection().SerializeAsString()==finished.request.ref_update_review().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==refUpdateWorkbench_)showRefUpdateWorkbench(finished.request.ref_update_review(),r.ref_update_review(),cancellationRequested);
        }
        if(!responseMatched&&(kind==Kind::RefUpdateReview&&r.has_ref_update_review()&&r.ref_update_review().has_selection()&&r.ref_update_review().selection().tree_id()==repo_.tree_id()&&r.ref_update_review().selection().SerializeAsString()==finished.request.ref_update_review().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_){
                const auto &v=r.ref_update_review();QDialog dlg(this);dlg.setWindowTitle(tr("更新指定引用复核"));dlg.resize(850,450);auto *l=column(&dlg);
                const QString state=v.status()=="review_ready"?tr("旧值匹配，仅满足当前复核条件"):v.status()=="stale_old"?tr("旧值不匹配，禁止无条件重试"):v.status()=="checked_out"?tr("分支已检出"):v.status()=="occupancy_unknown"?tr("工作树占用无法确认"):v.status()=="invalid_target"&&!v.target_exists()?tr("真实对象库不存在目标对象，禁止更新引用"):tr("引用或目标对象不满足条件");
                auto *status=label(state);status->setObjectName("refUpdateReviewStatus");l->addWidget(status);
                auto *table=new QTableWidget(4,2);table->setObjectName("refUpdateReviewRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("条件"),tr("观察值")});
                const QStringList fields={tr("预期旧值"),tr("当前旧值"),tr("目标值"),tr("占用")};const QStringList values={qs(v.selection().expected_old()),qs(v.current_oid()),qs(v.selection().target_oid()),v.checked_out()?tr("已检出"):v.occupancy_known()?tr("未检出"):tr("未知")};
                for(int i=0;i<4;i++){table->setItem(i,0,new QTableWidgetItem(fields[i]));table->setItem(i,1,new QTableWidgetItem(values[i]));}table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table);
                auto *disabled=button(tr("更新引用（未通过事务安全验收）"));disabled->setEnabled(false);l->addWidget(disabled);
                auto *close=button(tr("取消"));close->setDefault(true);l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);dlg.exec();
            }
        }
        if(!responseMatched&&(kind==Kind::SymbolicQueryPage&&r.has_symbolic_query()&&r.symbolic_query().has_selection()&&r.symbolic_query().selection().tree_id()==repo_.tree_id()&&r.symbolic_query().selection().SerializeAsString()==finished.request.symbolic_query().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==symbolicWorkbench_)showSymbolicWorkbench(finished.request.symbolic_query(),r.symbolic_query(),cancellationRequested);
        }
        if(!responseMatched&&(kind==Kind::SymbolicQuery&&r.has_symbolic_query()&&r.symbolic_query().has_selection()&&r.symbolic_query().selection().tree_id()==repo_.tree_id()&&r.symbolic_query().selection().SerializeAsString()==finished.request.symbolic_query().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_&&completeRevisionQueryInput(finished,cancellationRequested)){
                const auto gen=generation_;const auto &v=r.symbolic_query();QDialog dlg(this);dlg.setWindowTitle(tr("符号引用结果"));dlg.resize(820,450);auto *l=column(&dlg);
                const QString state=v.status()=="detached"?tr("分离 HEAD，提交仍可保留"):v.status()=="resolved"?tr("已解析"):v.status()=="symbolic"?tr("仅直接目标"):v.status()=="dangling"?tr("目标尚不存在或悬空"):v.status()=="cycle"?tr("引用循环"):v.status()=="missing_object"?tr("引用记录的对象尚不可读取"):v.status()=="missing"?tr("所选引用不存在"):v.status()=="depth_limit"?tr("符号引用超过查询深度"):tr("无法解析引用");
                auto *scope=label(tr("所选引用：%1 · %2").arg(v.steps_size()?qs(v.steps(0).name()):visiblePath(qs(v.selection().name())),v.selection().recursive()?tr("递归解析"):tr("仅直接目标")));scope->setObjectName("symbolicSelectedScope");l->addWidget(scope);
                auto *status=label(state+tr("；短名称：%1；对象：%2").arg(qs(v.short_name()),v.oid().empty()?tr("未知 / 未解析"):qs(v.oid())));status->setObjectName("symbolicStatus");l->addWidget(status);
                auto *table=new QTableWidget(v.steps_size(),3);table->setObjectName("symbolicSteps");table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("节点"),tr("解析结果"),tr("类型")});
                for(int i=0;i<v.steps_size();i++){const auto &step=v.steps(i);table->setItem(i,0,new QTableWidgetItem(qs(step.name())));table->setItem(i,1,new QTableWidgetItem(qs(step.target())));table->setItem(i,2,new QTableWidgetItem(qs(step.kind())));}
                table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table);
                const auto width=repo_.object_format()=="sha256"?64u:40u;const bool full=v.oid().size()==width&&v.oid().find_first_not_of("0123456789abcdef")==std::string::npos&&v.oid().find_first_not_of('0')!=std::string::npos;
                const bool actionable=(v.status()=="resolved"||v.status()=="detached")&&v.object_type()=="commit"&&full;bool openRequested=false;
                auto *open=button(v.status()=="detached"?tr("查看提交和保留分支草稿入口"):tr("查看目标提交"));open->setObjectName("symbolicOpenTarget");open->setEnabled(actionable);l->addWidget(open);connect(open,&QPushButton::clicked,&dlg,[&]{if(actionable){openRequested=true;dlg.accept();}});
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
                if(dlg.exec()==QDialog::Accepted&&hasRepo_&&!active_&&!pending_&&generation_==gen&&repo_.tree_id()==v.selection().tree_id()&&pages_->currentWidget()==historyPage_&&actionable&&openRequested)openListedDetail(qs(v.oid()));
            }
        }
        if(!responseMatched&&(kind==Kind::ReplayBasePreview&&r.has_revision_resolve()&&r.revision_resolve().has_selection()&&r.revision_resolve().selection().SerializeAsString()==finished.request.revision_resolve().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showReplayBase(r.revision_resolve());
        }
        if(!responseMatched&&(kind==Kind::ReplayRangePreview&&r.has_revision_range()&&r.revision_range().has_selection()&&r.revision_range().selection().SerializeAsString()==finished.request.revision_range().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showReplayRange(r.revision_range());
        }
        if(!responseMatched&&(kind==Kind::RevisionResolveWorkbench&&r.has_revision_resolve()&&r.revision_resolve().has_selection()&&r.revision_resolve().selection().tree_id()==repo_.tree_id()&&r.revision_resolve().selection().SerializeAsString()==finished.request.revision_resolve().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==revisionResolveWorkbench_)showRevisionResolveWorkbench(finished.request.revision_resolve(),r.revision_resolve(),cancellationRequested);
        }
        if(!responseMatched&&(kind==Kind::RevisionResolve&&r.has_revision_resolve()&&r.revision_resolve().has_selection()&&r.revision_resolve().selection().tree_id()==repo_.tree_id()&&r.revision_resolve().selection().SerializeAsString()==finished.request.revision_resolve().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_&&completeRevisionQueryInput(finished,cancellationRequested)){
                const auto gen=generation_;const auto &v=r.revision_resolve();QDialog dlg(this);dlg.setWindowTitle(tr("解析修订表达式结果"));
                // Stable product-owned readout: the abbreviated SHA-1 layout
                // formerly auto-sized to 423 px, clipping the result surface
                // below the documented capture and reading width.
                dlg.resize(760,350);auto *l=column(&dlg);
                const QString state=v.status()=="resolved"?tr("解析成功"):v.status()=="ambiguous"?tr("名称有歧义，请选择完整名称或对象标识"):v.status()=="type_mismatch"?tr("对象类型不匹配"):v.status()=="expression_invalid"?tr("父级表达式无法解析"):tr("对象或引用无法解析");
                auto *status=label(state);status->setObjectName("revisionResolveStatus");l->addWidget(status);
                auto *base=label(tr("基础对象：%1；最终类型：%2").arg(qs(v.base_oid()),qs(v.object_type())));base->setTextFormat(Qt::PlainText);base->setWordWrap(true);base->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(base);
                auto *oid=new QLineEdit(qs(v.oid()));oid->setObjectName("revisionResolvedOid");oid->setReadOnly(true);oid->setAccessibleName(tr("完整解析对象标识"));l->addWidget(oid);
                setStatus(tr("当前修订解析：%1；未修改仓库。").arg(state));
                auto *list=new QListWidget;list->setObjectName("revisionCandidates");for(const auto &c:v.candidates())list->addItem(qs(c));list->setVisible(v.candidates_size()>0);l->addWidget(list);
                const auto width=repo_.object_format()=="sha256"?64u:40u;const bool full=v.oid().size()==width&&v.oid().find_first_not_of("0123456789abcdef")==std::string::npos&&v.oid().find_first_not_of('0')!=std::string::npos;bool copyRequested=false;
                auto *copy=button(tr("复制完整标识"));copy->setObjectName("revisionResolvedCopy");copy->setEnabled(v.status()=="resolved"&&full);l->addWidget(copy);connect(copy,&QPushButton::clicked,&dlg,[&]{copyRequested=true;dlg.accept();});
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
                if(dlg.exec()==QDialog::Accepted&&hasRepo_&&!active_&&!pending_&&generation_==gen&&repo_.tree_id()==v.selection().tree_id()&&pages_->currentWidget()==historyPage_&&v.status()=="resolved"&&full&&copyRequested)QApplication::clipboard()->setText(qs(v.oid()));
            }
        }
        if(!responseMatched&&(kind==Kind::RevisionRangeWorkbench&&r.has_revision_range()&&r.revision_range().has_selection()&&r.revision_range().selection().tree_id()==repo_.tree_id()&&r.revision_range().selection().SerializeAsString()==finished.request.revision_range().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==revisionRangeWorkbench_)showRevisionRangeWorkbench(finished.request.revision_range(),r.revision_range(),cancellationRequested);
        }
        if(!responseMatched&&(kind==Kind::RevisionRange&&r.has_revision_range()&&r.revision_range().has_selection()&&r.revision_range().selection().tree_id()==repo_.tree_id()&&r.revision_range().selection().SerializeAsString()==finished.request.revision_range().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_&&completeRevisionQueryInput(finished,cancellationRequested)){
                const auto gen=generation_;const auto &v=r.revision_range();QDialog dlg(this);dlg.setWindowTitle(tr("提交遍历结果"));dlg.resize(900,520);auto *l=column(&dlg);
                const QString state=v.status()=="invalid_start"?tr("排除端无法解析"):v.status()=="invalid_end"?tr("包含端无法解析"):v.status()=="unrelated"?tr("两端无共同历史"):v.status()=="empty"?tr("提交范围为空"):v.status()=="bounded"?tr("达到范围预算，请缩小范围"):tr("拓扑结果");
                auto *status=label(state+tr("；排除：%1；包含：%2").arg(qs(v.start_oid()),qs(v.end_oid())));status->setObjectName("revisionRangeStatus");l->addWidget(status);
                setStatus(tr("当前提交遍历：%1；未修改仓库。").arg(state));
                auto *table=new QTableWidget(v.rows_size(),3);table->setObjectName("revisionRangeRows");table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("对象"),tr("父对象"),tr("顺序")});
                for(int i=0;i<v.rows_size();i++){const auto &row=v.rows(i);QStringList parents;for(const auto &p:row.parents())parents.append(qs(p));
                    table->setItem(i,0,new QTableWidgetItem(qs(row.oid())));table->setItem(i,1,new QTableWidgetItem(parents.join(" ")));table->setItem(i,2,new QTableWidgetItem(QString::number(v.selection().offset()+i+1)));}
                table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table);
                int action=0;auto *open=button(tr("在提交图中查看"));open->setObjectName("revisionRangeOpen");open->setEnabled(false);l->addWidget(open);connect(table,&QTableWidget::currentCellChanged,open,[open](int row,int,int,int){open->setEnabled(row>=0);});
                connect(open,&QPushButton::clicked,&dlg,[&]{action=1;dlg.accept();});
                auto *more=button(tr("下一页"));more->setEnabled(v.more());l->addWidget(more);connect(more,&QPushButton::clicked,&dlg,[&]{action=2;dlg.accept();});
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
                if(dlg.exec()==QDialog::Accepted&&hasRepo_&&!active_&&!pending_&&generation_==gen&&repo_.tree_id()==v.selection().tree_id()&&pages_->currentWidget()==historyPage_){
                    if(action==1&&table->currentRow()>=0&&table->currentRow()<v.rows_size()&&!table->selectedItems().isEmpty())openListedDetail(qs(v.rows(table->currentRow()).oid()));
                    if(action==2&&v.more()){gitdock::v1::Request req;auto *q=req.mutable_revision_range();*q=v.selection();q->set_offset(v.next_offset());q->set_pinned_start(v.start_oid());q->set_pinned_end(v.end_oid());queue({Kind::RevisionRange,std::move(req)});}
                }
            }
        }
        if(!responseMatched&&(kind==Kind::RefStorage&&r.has_ref_storage()&&r.ref_storage().tree_id()==repo_.tree_id()&&r.ref_storage().tree_id()==finished.request.ref_storage().tree_id()&&r.ref_storage().strict()==finished.request.ref_storage().strict())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_){
                const auto &v=r.ref_storage();QDialog dlg(this);dlg.setWindowTitle(tr("引用存储检查结果"));dlg.resize(850,470);auto *l=column(&dlg);
                const QString status=!v.available()?tr("当前 Git 校验器不可用，未验证"):v.status()=="passed"?tr("通过"):v.status()=="warnings"?tr("有警告"):tr("校验失败");
                auto *state=label(tr("实际后端：%1；观察元数据文件：%2；结果：%3").arg(qs(v.backend())).arg(v.observed_files()).arg(status));state->setObjectName("refStorageStatus");l->addWidget(state);
                auto *table=new QTableWidget(v.issues_size(),3);table->setObjectName("refStorageIssues");table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("引用"),tr("严重程度"),tr("诊断类别")});
                for(int i=0;i<v.issues_size();++i){const auto &issue=v.issues(i);table->setItem(i,0,new QTableWidgetItem(qs(issue.display_name())));table->setItem(i,1,new QTableWidgetItem(qs(issue.severity())));table->setItem(i,2,new QTableWidgetItem(qs(issue.diagnostic_code())));}
                table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table);l->addWidget(label(tr("仅显示已分类的诊断，不回显损坏引用原始内容。")));
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::accept);dlg.exec();
            }
        }
        if(!responseMatched&&((kind==Kind::RefLookup||kind==Kind::RefLookupPage)&&r.has_ref_lookup()&&r.ref_lookup().has_selection()&&r.ref_lookup().selection().tree_id()==repo_.tree_id()&&
                  r.ref_lookup().selection().SerializeAsString()==finished.request.ref_lookup().SerializeAsString())){responseMatched=true;
            if(kind==Kind::RefLookupPage&&pages_->currentWidget()==referenceWorkbench_)showReferenceWorkbench(finished.request.ref_lookup(),r.ref_lookup(),cancellationRequested);
            else if(kind==Kind::RefLookup&&pages_->currentWidget()==historyPage_)showReferenceLookupResult(r.ref_lookup());
        }
        if(!responseMatched&&kind==Kind::ObjectPrefix&&r.has_object_prefix()&&r.object_prefix().has_selection()&&
            r.object_prefix().selection().SerializeAsString()==finished.request.object_prefix().SerializeAsString()&&
            r.object_prefix().selection().tree_id()==repo_.tree_id()&&r.object_prefix().selection().object_format()==repo_.object_format()){
            responseMatched=true;if(pages_->currentWidget()==objectQueryPage_){
                if(cancellationRequested){gitdock::v1::Failure canceled;canceled.set_message(utf8(tr("原查询已取消，不显示旧候选。")));failObjectPrefixPage(finished.request.object_prefix(),canceled);}
                else showObjectPrefixPage(r.object_prefix());
            }
        }
        if(!responseMatched&&(kind==Kind::ObjectInspect&&r.has_object_inspect()&&r.object_inspect().has_selection()&&r.object_inspect().selection().tree_id()==repo_.tree_id()&&
            r.object_inspect().selection().SerializeAsString()==finished.request.object_inspect().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==objectQueryPage_)showObjectQueryPage(r.object_inspect());
            else if(pages_->currentWidget()==historyPage_){
                const auto &v=r.object_inspect();const auto &selection=v.selection();QDialog dlg(this);dlg.setWindowTitle(tr("对象检查器结果"));dlg.resize(900,550);auto *l=column(&dlg);
                l->addWidget(label(tr("对象：%1；类型：%2；大小：%3 字节").arg(qs(selection.oid()),qs(v.kind())).arg(qulonglong(v.size()))));
                auto *table=new QTableWidget(v.fields_size(),3);table->setObjectName("objectInspectFields");table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);table->setEditTriggers(QAbstractItemView::NoEditTriggers);
                table->setHorizontalHeaderLabels({tr("字段"),tr("值"),tr("对象类型")});
                for(int i=0;i<v.fields_size();i++){const auto &f=v.fields(i);table->setItem(i,0,new QTableWidgetItem(qs(f.name())));table->setItem(i,1,new QTableWidgetItem(qs(f.value())));table->setItem(i,2,new QTableWidgetItem(qs(f.kind())));}
                table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table);
                gitdock::v1::ObjectInspectQuery next=selection;auto *open=button(tr("进入所选对象"));open->setEnabled(false);l->addWidget(open);
                connect(table,&QTableWidget::currentCellChanged,open,[&](int row,int,int,int){open->setEnabled(row>=0&&!v.fields(row).target_oid().empty()&&selection.trail_size()<12);});
                connect(open,&QPushButton::clicked,&dlg,[&]{const int row=table->currentRow();if(row<0||v.fields(row).target_oid().empty())return;next.add_trail(selection.oid());next.set_oid(v.fields(row).target_oid());dlg.accept();});
                auto *back=button(tr("返回上一对象"));back->setEnabled(selection.trail_size()>0);l->addWidget(back);connect(back,&QPushButton::clicked,&dlg,[&]{if(next.trail_size()>0){next.set_oid(next.trail(next.trail_size()-1));next.mutable_trail()->RemoveLast();dlg.accept();}});
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
                if(dlg.exec()==QDialog::Accepted&&hasRepo_&&pages_->currentWidget()==historyPage_&&repo_.tree_id()==selection.tree_id()){
                    gitdock::v1::Request req;*req.mutable_object_inspect()=next;queue({Kind::ObjectInspect,std::move(req)});
                }
            }
        }
        if(!responseMatched&&(kind==Kind::IndexInspect&&r.has_index_inspect()&&r.index_inspect().tree_id()==repo_.tree_id()&&r.index_inspect().tree_id()==finished.request.index_inspect().tree_id()&&
            r.index_inspect().path_prefix()==finished.request.index_inspect().path_prefix()&&r.index_inspect().conflicts_only()==finished.request.index_inspect().conflicts_only())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_){
                const auto &v=r.index_inspect();if(!exactIndexInventory(v,repo_.object_format()=="sha256"?64u:40u)){offline(tr("索引实际条目响应不一致"));return;}QDialog dlg(this);dlg.setWindowTitle(tr("索引文件结果"));dlg.resize(900,560);auto *l=column(&dlg);
                auto *inventoryStatus=label(v.index_present()?tr("固定索引快照，%1 个路径。缺失阶段不代表空文件；阶段 1/2/3 分别为共同祖先及 Git 原始两侧，不猜测分支。").arg(v.rows_size()):tr("索引不存在。"));inventoryStatus->setObjectName("indexInspectMissingMeaning");l->addWidget(inventoryStatus);
                auto *table=new QTableWidget(0,4);table->setObjectName("indexInspectRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("文件"),tr("阶段"),tr("模式"),tr("对象")});
                for(const auto &row:v.rows()){
                    bool unmerged=row.stages_size()>0&&row.stages(0).stage()!=0;
                    for(int stage=unmerged?1:0;stage<=(unmerged?3:0);stage++){
                        const gitdock::v1::IndexStage *item=nullptr;for(const auto &s:row.stages())if(s.stage()==unsigned(stage))item=&s;
                        const int n=table->rowCount();table->insertRow(n);
                        const QStringList cols={qs(row.display_path()),stage==0?tr("0 正常"):stage==1?tr("1 共同祖先"):stage==2?tr("2 我方"):tr("3 对方"),
                          item?QString::number(item->mode(),8):tr("缺失"),item?qs(item->oid()):tr("该阶段不存在")};
                        for(int col=0;col<4;col++)table->setItem(n,col,new QTableWidgetItem(cols[col]));
                        if(unmerged)table->item(n,0)->setData(Qt::UserRole,QByteArray(row.path_key().data(),int(row.path_key().size())));
                        if(!item){for(int col=0;col<4;++col)table->item(n,col)->setToolTip(missingIndexMeaning(unsigned(stage)));}
                        if(!unmerged&&item&&(item->mode()==0100644||item->mode()==0100755)){
                            const auto raw=QByteArray::fromStdString(row.path_key());const auto display=qs(row.display_path());
                            if(QString::fromUtf8(raw)==display&&display.toUtf8()==raw){table->item(n,0)->setData(Qt::UserRole+1,raw);table->item(n,0)->setData(Qt::UserRole+2,item->mode());}
                        }

                    }
                }
                table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table);
                auto *inspect=button(tr("复核所选冲突路径"));inspect->setObjectName("indexInspectConflictRun");inspect->setEnabled(false);l->addWidget(inspect);
                auto *modeReview=button(tr("所选普通路径 · 核验内容后模拟模式"));modeReview->setObjectName("indexInspectModeRun");modeReview->setEnabled(false);l->addWidget(modeReview);
                QByteArray chosen,modeChosen;QString modeDisplay;uint oldMode=0;
                connect(table,&QTableWidget::currentCellChanged,&dlg,[&](int row,int,int,int){
                    auto *item=row<0?nullptr:table->item(row,0);chosen=item?item->data(Qt::UserRole).toByteArray():QByteArray();inspect->setEnabled(!chosen.isEmpty()&&v.snapshot_id().size()==64);
                    modeChosen=item?item->data(Qt::UserRole+1).toByteArray():QByteArray();modeDisplay=item?item->text():QString();oldMode=item?item->data(Qt::UserRole+2).toUInt():0u;
#ifdef Q_OS_LINUX
                    modeReview->setEnabled(!modeChosen.isEmpty()&&v.snapshot_id().size()==64&&v.index_identity().size()==64);
#endif
                });
                bool inspectRequested=false,modeRequested=false;
                connect(modeReview,&QPushButton::clicked,&dlg,[&]{if(modeReview->isEnabled()){modeRequested=true;dlg.accept();}});
                connect(inspect,&QPushButton::clicked,&dlg,[&]{if(inspect->isEnabled()&&!chosen.isEmpty()){inspectRequested=true;dlg.accept();}});
                auto *close=button(tr("关闭"));close->setObjectName("indexInspectClose");l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);const auto gen=generation_;
                if(dlg.exec()==QDialog::Accepted&&hasRepo_&&!active_&&gen==generation_&&v.tree_id()==repo_.tree_id()&&pages_->currentWidget()==historyPage_){
                    if(inspectRequested&&!chosen.isEmpty()){gitdock::v1::Request req;auto *q=req.mutable_index_conflict();q->set_tree_id(v.tree_id());q->set_snapshot_id(v.snapshot_id());q->set_expected_index_identity(v.index_identity());q->set_path_key(chosen.constData(),chosen.size());queue({Kind::IndexConflict,std::move(req)});}
                    else if(modeRequested&&!modeChosen.isEmpty())openSelectedIndexMode(v,modeChosen,modeDisplay,oldMode);
                }
            }
        }
        if(!responseMatched&&(kind==Kind::TextConflict&&r.has_text_conflict()&&r.text_conflict().has_query()&&r.text_conflict().query().SerializeAsString()==finished.request.text_conflict().SerializeAsString()&&r.text_conflict().query().tree_id()==repo_.tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)showTextConflictPreview(r.text_conflict());
        }
        if(!responseMatched&&((kind==Kind::BinaryStageExportVerify||kind==Kind::BinaryStageExportAfter)&&r.has_binary_conflict()&&r.binary_conflict().has_query()&&r.binary_conflict().query().SerializeAsString()==finished.request.binary_conflict().SerializeAsString()&&r.binary_conflict().query().tree_id()==repo_.tree_id())){responseMatched=true;
            if(finished.binaryStageExport)completeBinaryStageExportObservation(*finished.binaryStageExport,r.binary_conflict(),kind==Kind::BinaryStageExportAfter,cancellationRequested);else binaryStageExportUnavailable();
        }
        if(!responseMatched&&(kind==Kind::BinaryConflict&&r.has_binary_conflict()&&r.binary_conflict().has_query()&&
                  r.binary_conflict().query().SerializeAsString()==finished.request.binary_conflict().SerializeAsString()&&r.binary_conflict().query().tree_id()==repo_.tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)showBinaryConflictPreview(r.binary_conflict());
        }
        if(!responseMatched&&(kind==Kind::IndexConflict&&r.has_index_conflict())){responseMatched=true;
            const auto &v=r.index_conflict();const auto &q=finished.request.index_conflict();const auto len=repo_.object_format()=="sha256"?64u:40u;
            auto valid=[len](const std::string &oid){return oid.size()==len&&oid.find_first_not_of("0123456789abcdef")==std::string::npos&&oid.find_first_not_of('0')!=std::string::npos;};
            if(!v.has_query()||v.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||v.sides_size()!=3||q.check_draft()!=!v.candidate_oid().empty()||(!v.candidate_oid().empty()&&!valid(v.candidate_oid()))){offline(tr("冲突索引复核响应不一致"));return;}
            if(pages_->currentWidget()==historyPage_){
                QDialog dlg(this);dlg.resize(1080,680);dlg.setWindowTitle(tr("固定冲突索引复核"));auto *l=column(&dlg);
                auto *head=label(tr("路径：%1\n索引快照：%2\n检测到的操作：%3\n阶段2/3为Git原始编号；变基中不直接等同当前分支/合入分支。").arg(qs(q.path_key()),qs(q.snapshot_id()),v.sequence().empty()?tr("未检测到"):qs(v.sequence())));head->setTextFormat(Qt::PlainText);l->addWidget(head);
                auto *t=new QTableWidget(3,5,&dlg);t->setObjectName("indexConflictStages");t->setHorizontalHeaderLabels({tr("阶段"),tr("模式"),tr("对象"),tr("状态"),tr("字节")});t->setEditTriggers(QAbstractItemView::NoEditTriggers);t->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);l->addWidget(t);
                bool editable=false,all=true;uint count=0;
                for(int i=0;i<3;++i){const auto &s=v.sides(i);const bool missing=s.status()=="missing",text=s.status()=="text";
                    if(s.stage()!=uint(i+1)||(!missing&&!valid(s.oid()))||(missing&&(!s.oid().empty()||s.mode()!=0||s.byte_length()!=0||s.total_lines()!=0))||(!text&&s.lines_size())||(text&&s.lines_size()!=int(std::min(200u,s.total_lines())))||(!missing&&!text&&s.status()!="metadata")){offline(tr("冲突阶段响应不一致"));return;}
                    for(int j=0;j<s.lines_size();++j)if(s.lines(j).line()!=uint(j+1)){offline(tr("冲突阶段行号不一致"));return;}
                    if(!missing){editable=true;all&=text;}count=std::max(count,uint(s.lines_size()));
                    const QStringList row={QString::number(i+1),missing?tr("—"):QString::number(s.mode(),8),missing?tr("—"):qs(s.oid()),missing?tr("缺失 · 不是空文件"):text?(s.byte_length()==0?tr("文本 · 存在空 blob"):tr("文本")):tr("仅元数据 / 非普通文本"),missing?tr("—"):QString::number(qulonglong(s.byte_length()))};for(int j=0;j<5;++j){auto *item=new QTableWidgetItem(row[j]);if(missing)item->setToolTip(missingIndexMeaning(unsigned(i+1)));t->setItem(i,j,item);}
                }
                if(v.can_edit()!=(editable&&all&&v.sides(1).status()=="text"&&v.sides(2).status()=="text")){offline(tr("草稿资格响应不一致"));return;}
                auto *source=new QTableWidget(count,4,&dlg);source->setObjectName("indexConflictText");source->setHorizontalHeaderLabels({tr("原始行"),tr("阶段1"),tr("阶段2"),tr("阶段3")});source->setEditTriggers(QAbstractItemView::NoEditTriggers);for(int j=1;j<=3;++j)source->horizontalHeader()->setSectionResizeMode(j,QHeaderView::Stretch);
                for(uint i=0;i<count;++i){source->setItem(i,0,new QTableWidgetItem(QString::number(i+1)));for(int j=0;j<3;++j)if(int(i)<v.sides(j).lines_size())source->setItem(i,j+1,new QTableWidgetItem(qs(v.sides(j).lines(i).text())));}l->addWidget(source,1);
                auto *edit=new QTextEdit(&dlg);edit->setObjectName("indexConflictDraft");edit->setPlaceholderText(v.can_edit()?tr("手动输入候选内容；只验证快照并计算候选对象标识，不应用、不标记解决"):tr("存在缺失侧或非普通文本；请选择整份保留或移除，不生成文本冲突标记。"));edit->setPlainText(qs(q.draft()));edit->setEnabled(v.can_edit());l->addWidget(edit,1);
                if(q.check_draft())l->addWidget(label(tr("候选对象标识：%1。当前冲突仍未解决；未写对象、索引或文件。").arg(qs(v.candidate_oid()))));
                auto *b=new QDialogButtonBox(QDialogButtonBox::Close,&dlg);auto *check=b->addButton(tr("复核候选并计算对象标识"),QDialogButtonBox::ActionRole);check->setObjectName("indexConflictCheckRun");check->setEnabled(v.can_edit());
                bool checkRequested=false,wholeRequested=false,textRequested=false;connect(check,&QPushButton::clicked,&dlg,[&]{if(check->isEnabled()){checkRequested=true;dlg.accept();}});
                auto *whole=b->addButton(tr("整份版本 · 私有索引复核"),QDialogButtonBox::ActionRole);whole->setObjectName("indexConflictWholeRun");
                connect(whole,&QPushButton::clicked,&dlg,[&]{wholeRequested=true;dlg.accept();});
                auto *liveText=b->addButton(tr("实际文本冲突 · 私有候选"),QDialogButtonBox::ActionRole);liveText->setObjectName("indexConflictLiveTextRun");liveText->setEnabled(v.can_edit());
                connect(liveText,&QPushButton::clicked,&dlg,[&]{if(liveText->isEnabled()){textRequested=true;dlg.accept();}});
                connect(b,&QDialogButtonBox::rejected,&dlg,&QDialog::reject);l->addWidget(b);const auto gen=generation_;
                if(dlg.exec()==QDialog::Accepted&&hasRepo_&&!active_&&gen==generation_&&q.tree_id()==repo_.tree_id()&&pages_->currentWidget()==historyPage_){
                    if(checkRequested&&v.can_edit()){
                        gitdock::v1::Request req;*req.mutable_index_conflict()=q;req.mutable_index_conflict()->set_check_draft(true);req.mutable_index_conflict()->set_draft(utf8(edit->toPlainText()));queue({Kind::IndexConflict,std::move(req)});
                    }else if(textRequested){
                        gitdock::v1::Request req;auto *next=req.mutable_text_conflict();next->set_tree_id(q.tree_id());next->set_snapshot_id(q.snapshot_id());next->set_path_key(q.path_key());next->set_explicitly_read_selected(true);queue({Kind::TextConflict,std::move(req)});
                    }else if(wholeRequested){
                        gitdock::v1::Request req;auto *next=req.mutable_binary_conflict();next->set_tree_id(q.tree_id());next->set_snapshot_id(q.snapshot_id());next->set_path_key(q.path_key());next->set_explicit_review(true);queue({Kind::BinaryConflict,std::move(req)});
                    }
                }
            }
        }
        if(!responseMatched&&(kind==Kind::SelectedLiveHashPrepare&&r.has_selected_live_hash_plan()&&hasRepo_&&r.selected_live_hash_plan().tree_id()==repo_.tree_id()&&r.selected_live_hash_plan().tree_id()==finished.request.selected_live_hash_prepare().tree_id()&&r.selected_live_hash_plan().path_key()==finished.request.selected_live_hash_prepare().path_key())){responseMatched=true;
            const auto &p=r.selected_live_hash_plan();const auto len=repo_.object_format()=="sha256"?64u:40u;
            auto oid=[&](const std::string &v){return v.size()==len&&v.find_first_not_of("0123456789abcdef")==std::string::npos&&v.find_first_not_of('0')!=std::string::npos;};
            if(pages_->currentWidget()==historyPage_&&p.receipt_id().size()==32&&p.head_oid()==repo_.head_oid()&&p.object_format()==repo_.object_format()&&oid(p.head_oid())&&oid(p.head_blob_oid())&&oid(p.index_oid())&&p.index_snapshot().size()==64&&p.max_bytes()==4*1024*1024){
                QDialog dlg(this);dlg.setWindowTitle(tr("实时文件标识 · 明确读取确认"));auto *l=column(&dlg);
                l->addWidget(label(tr("选中路径：%1\n已提交 blob：%2\n实际索引 blob：%3").arg(qs(p.path_key()),qs(p.head_blob_oid()),qs(p.index_oid()))));
                l->addWidget(label(tr("已核实该路径在私有复制的实际索引中为普通 stage 0 项，且在固定 HEAD 中为普通文件。尚未读取实时文件字节。仅本次计算 4 MiB 内的选中文件，不执行过滤器、不写对象库。")));
                auto *consent=new QCheckBox(tr("明确授权读取这一个实时文件的原始字节，仅返回标识和大小"));consent->setObjectName("selectedLiveHashConsent");l->addWidget(consent);
                auto *run=button(tr("计算实际实时文件完整标识"));run->setObjectName("selectedLiveHashRead");run->setEnabled(false);l->addWidget(run);connect(consent,&QCheckBox::toggled,run,&QPushButton::setEnabled);connect(run,&QPushButton::clicked,&dlg,&QDialog::accept);
                auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
                const auto gen=generation_;if(dlg.exec()==QDialog::Accepted&&consent->isChecked()&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){
                    gitdock::v1::Request req;auto *next=req.mutable_selected_live_hash_read();next->set_tree_id(p.tree_id());next->set_path_key(p.path_key());next->set_receipt_id(p.receipt_id());next->set_explicitly_read_raw(true);queue({Kind::SelectedLiveHashRead,std::move(req)});
                }else if(!active_&&gen==generation_)retireScopedReadReceipt(r.request_id());
            }else if(p.receipt_id().size()==32)retireScopedReadReceipt(r.request_id());
        }
        if(!responseMatched&&(kind==Kind::SelectedLiveHashRead&&r.has_selected_live_hash_observation()&&hasRepo_&&r.selected_live_hash_observation().tree_id()==repo_.tree_id()&&r.selected_live_hash_observation().tree_id()==finished.request.selected_live_hash_read().tree_id()&&r.selected_live_hash_observation().path_key()==finished.request.selected_live_hash_read().path_key()&&r.selected_live_hash_observation().receipt_id()==finished.request.selected_live_hash_read().receipt_id())){responseMatched=true;
            const auto &v=r.selected_live_hash_observation();const auto len=repo_.object_format()=="sha256"?64u:40u;auto oid=[&](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
            if(pages_->currentWidget()==historyPage_&&v.receipt_id().size()==32&&v.receipt_consumed()&&v.source_rechecked()&&v.no_filters()&&!v.source_write_performed()&&v.head_oid()==repo_.head_oid()&&v.object_format()==repo_.object_format()&&oid(v.head_oid())&&oid(v.head_blob_oid())&&oid(v.index_oid())&&oid(v.oid())&&v.index_snapshot().size()==64&&v.size()<=4*1024*1024){
                QDialog dlg(this);dlg.setWindowTitle(tr("实时文件对象标识结果"));dlg.resize(760,360);dlg.setMinimumWidth(580);auto *l=column(&dlg);
                l->addWidget(label(tr("真实实时文件：%1；对象格式：%2；大小：%3 字节").arg(qs(v.path_key()),qs(v.object_format())).arg(qulonglong(v.size()))));
                auto *id=new QLineEdit(qs(v.oid()));id->setReadOnly(true);id->setObjectName("selectedLiveHashOid");
                id->setAccessibleName(tr("实际实时文件完整对象标识"));id->setToolTip(id->text());id->setCursorPosition(0);
                // Reserve the complete native SHA-1/SHA-256 text at the
                // active font. Very large fonts keep line-edit scrolling
                // and explicit full copy rather than forcing huge geometry.
                id->setMinimumWidth(std::clamp(id->fontMetrics().horizontalAdvance(id->text())+32,0,840));l->addWidget(id);
                l->addWidget(label(tr("实际索引与固定 HEAD 已核实；所选实时字节在计算后复核，不执行过滤器、不写入。此为一次性观察，不保证之后文件不再变化。")));
                auto *copy=button(tr("复制完整标识"));l->addWidget(copy);connect(copy,&QPushButton::clicked,&dlg,&QDialog::accept);
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
                const auto gen=generation_;if(dlg.exec()==QDialog::Accepted&&hasRepo_&&gen==generation_&&pages_->currentWidget()==historyPage_&&repo_.tree_id()==v.tree_id())QApplication::clipboard()->setText(qs(v.oid()));
            }
        }
        if(!responseMatched&&(kind==Kind::FileHash&&r.has_file_hash()&&r.file_hash().tree_id()==repo_.tree_id()&&r.file_hash().tree_id()==finished.request.file_hash().tree_id()&&
                  r.file_hash().path_key()==finished.request.file_hash().path_key()&&r.file_hash().committed_only()==finished.request.file_hash().committed_only())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_){
                const auto &v=r.file_hash();QDialog dlg(this);dlg.setWindowTitle(tr("文件对象标识结果"));auto *l=column(&dlg);
                l->addWidget(label(tr("类型：blob；对象格式：%1；大小：%2 字节").arg(qs(v.object_format())).arg(qulonglong(v.size()))));
                auto *id=new QLineEdit(qs(v.oid()));id->setReadOnly(true);id->setObjectName("fileHashOid");l->addWidget(id);
                l->addWidget(label(tr("已计算原始字节标识。未写入、未执行过滤器。此结果来自已打开的固定提交版本，不代表实时文件。")));
                auto *copy=button(tr("复制完整标识"));l->addWidget(copy);connect(copy,&QPushButton::clicked,&dlg,&QDialog::accept);
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
                if(dlg.exec()==QDialog::Accepted&&hasRepo_&&pages_->currentWidget()==historyPage_&&repo_.tree_id()==v.tree_id())QApplication::clipboard()->setText(qs(v.oid()));
            }
        }
        if(!responseMatched&&(kind==Kind::RefNameCheck&&r.has_ref_name_check()&&r.ref_name_check().tree_id()==repo_.tree_id()&&
            r.ref_name_check().tree_id()==finished.request.ref_name_check().tree_id()&&r.ref_name_check().name()==finished.request.ref_name_check().name()&&r.ref_name_check().branch()==finished.request.ref_name_check().branch())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_){
                const auto &v=r.ref_name_check();QDialog dlg(this);dlg.setWindowTitle(tr("引用名称检查结果"));auto *l=column(&dlg);
                auto *table=new QTableWidget(3,3);table->setObjectName("refNameRules");table->setEditTriggers(QAbstractItemView::NoEditTriggers);
                table->setHorizontalHeaderLabels({tr("规则"),tr("当前值"),tr("结果")});
                QStringList rules={tr("命名格式"),tr("完整引用"),tr("本地唯一性")};
                QStringList values={v.valid()?tr("合法"):tr("非法（不自动更名）"),qs(v.canonical()),v.collision()=="none"?tr("未发现冲突"):v.collision()=="exact"?tr("同名引用"):v.collision()=="case"?tr("大小写冲突"):v.collision()=="hierarchy"?tr("层级冲突"):tr("未检查")};
                for(int i=0;i<3;i++){table->setItem(i,0,new QTableWidgetItem(rules[i]));table->setItem(i,1,new QTableWidgetItem(values[i]));table->setItem(i,2,new QTableWidgetItem(i<2?(v.valid()?tr("通过"):tr("拒绝")):(v.collision()=="none"?tr("通过"):tr("不可创建"))));}
                table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table);
                auto *raw=new QTextEdit;raw->setReadOnly(true);raw->setPlainText(values.join("\n"));raw->hide();l->addWidget(raw);
                auto *output=button(tr("原始输出（安全摘要）"));l->addWidget(output);connect(output,&QPushButton::clicked,raw,[raw]{raw->setVisible(raw->isHidden());});
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::accept);dlg.exec();
            }
        }
        if(!responseMatched&&(kind==Kind::Replacements&&r.has_replacements()&&r.replacements().tree_id()==repo_.tree_id()&&r.replacements().tree_id()==finished.request.replacements().tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_){
                const auto &v=r.replacements();QDialog dialog(this);dialog.setWindowTitle(tr("对象替换映射（只读）"));dialog.resize(1160,650);auto *l=column(&dialog);l->addWidget(label(tr("对象替换 · 实际映射核对（只读）"),"title"));
                l->addWidget(label(tr("当前直接观察：共 %1 个映射，显示 %2 个；未应用替换。").arg(v.total()).arg(v.rows_size())));
                auto *table=new QTableWidget(v.rows_size(),5,&dialog);table->setObjectName("replacementRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);
                table->setHorizontalHeaderLabels({tr("原始对象"),tr("原始类型"),tr("替换对象"),tr("替换类型"),tr("诊断")});
                for(int i=0;i<v.rows_size();++i){const auto &row=v.rows(i);
                    const bool missing=row.original_type().empty()||row.replacement_type().empty();
                    const QStringList cols={qs(row.original()),row.original_type().empty()?tr("缺失"):qs(row.original_type()),qs(row.replacement()),row.replacement_type().empty()?tr("缺失"):qs(row.replacement_type()),
                      missing?tr("对象缺失"):row.original_type()!=row.replacement_type()?tr("类型不匹配"):tr("类型一致")};
                    for(int j=0;j<cols.size();++j){auto *item=new QTableWidgetItem(cols[j]);table->setItem(i,j,item);}
                }
                table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);table->horizontalHeader()->setStretchLastSection(true);auto *split=new QSplitter(Qt::Horizontal);split->setObjectName("replacementMappingSplit");split->addWidget(table);
                auto *checks=new QWidget;auto *cl=column(checks,14);cl->addWidget(label(tr("所选现有映射"),"section"));auto *original=label(tr("尚未选择映射"),"info");original->setObjectName("replacementSelectedOriginal");original->setMinimumHeight(78);cl->addWidget(original);auto *replacement=label(tr("尚未选择映射"),"info");replacement->setObjectName("replacementSelectedTarget");replacement->setMinimumHeight(78);cl->addWidget(replacement);auto *status=label(tr("选择实际观察行后检查类型。"),"info");status->setObjectName("replacementSelectedStatus");status->setMinimumHeight(76);cl->addWidget(status);
                auto *make=blocked(tr("创建或覆盖替换引用（未开放）"));make->setObjectName("replacementWriteBlocked");cl->addWidget(make);
                cl->addWidget(label(tr("首次映射 · 私有原生预演"),"section"));
                auto *from=new QLineEdit(checks);from->setObjectName("replacementOriginalOid");from->setPlaceholderText(tr("原对象完整 ID"));from->setText(detailOid_);cl->addWidget(from);
                auto *to=new QLineEdit(checks);to->setObjectName("replacementTargetOid");to->setPlaceholderText(tr("替代对象完整 ID"));cl->addWidget(to);
                auto *privateOnly=new QCheckBox(tr("仅预演：复制对象到独立私有仓库，不创建来源引用"),checks);privateOnly->setObjectName("replacementPrivateConsent");cl->addWidget(privateOnly);
                auto *review=button(tr("核验类型并准备私有映射"));review->setObjectName("replacementPrivatePreview");cl->addWidget(review);
                const auto width=int(repo_.head_oid().size());const auto validId=[width](const QString &s){return (width==40||width==64)&&s.size()==width&&QRegularExpression(QStringLiteral("^[0-9a-f]+$")).match(s).hasMatch()&&s!=QString(width,'0');};
                bool submitted=false;auto refresh=[&]{review->setEnabled(!submitted&&validId(from->text())&&validId(to->text())&&privateOnly->isChecked());};
                connect(from,&QLineEdit::textChanged,&dialog,[&]{refresh();});connect(to,&QLineEdit::textChanged,&dialog,[&]{refresh();});connect(privateOnly,&QCheckBox::toggled,&dialog,[&]{refresh();});refresh();
                gitdock::v1::Request privateRequest;
                connect(review,&QPushButton::clicked,&dialog,[&]{if(submitted||!review->isEnabled())return;submitted=true;review->setEnabled(false);auto *q=privateRequest.mutable_replacement_private();q->set_tree_id(repo_.tree_id());q->set_original_oid(from->text().toStdString());q->set_replacement_oid(to->text().toStdString());q->set_explicitly_private_only(true);q->set_prepare_only(true);dialog.accept();});
                cl->addStretch();split->addWidget(checks);split->setSizes({760,370});split->setStretchFactor(0,1);l->addWidget(split,1);
                connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&]{const int i=table->currentRow();if(i<0||i>=v.rows_size()||table->selectedItems().isEmpty()){original->setText(tr("尚未选择映射"));replacement->setText(tr("尚未选择映射"));status->setText(tr("选择实际观察行后检查类型。"));return;}const auto &row=v.rows(i);original->setText(tr("原始对象：%1\n类型：%2").arg(qs(row.original()),qs(row.original_type())));replacement->setText(tr("替代对象：%1\n类型：%2").arg(qs(row.replacement()),qs(row.replacement_type())));status->setText(row.original_type().empty()||row.replacement_type().empty()?tr("对象缺失；不可写入。"):row.original_type()!=row.replacement_type()?tr("类型不匹配；不能默认应用。此处未验证循环风险。") :tr("已观察类型一致；已有映射，未验证覆盖、循环与引用影响。"));});
                auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::accept);const auto selectionGeneration=generation_;dialog.exec();
                if(hasRepo_&&!active_&&generation_==selectionGeneration&&pages_->currentWidget()==historyPage_&&privateRequest.has_replacement_private()&&privateRequest.replacement_private().tree_id()==repo_.tree_id())queue({Kind::ReplacementPrivate,std::move(privateRequest)});
            }
        }
        if(!responseMatched&&kind==Kind::ReplacementPrivate&&r.has_replacement_private()){
            const auto &v=r.replacement_private();const auto &q=finished.request.replacement_private();
            if(v.has_selection()&&v.selection().SerializeAsString()==q.SerializeAsString()&&q.tree_id()==repo_.tree_id()&&q.explicitly_private_only()&&v.source_unchanged()&&!v.source_execution_allowed()&&v.source_snapshot_sha256().size()==64){
                const bool ready=q.prepare_only()&&q.expected_plan_id().empty()&&v.status()=="private_ready"&&v.plan_id().size()==32&&!v.one_shot_consumed()&&!v.private_native_ref_verified()&&v.private_ref().empty()&&v.private_ref_target().empty()&&v.original_objects_verified()&&v.existing_mapping_count()==0&&v.occupied_target_oid().empty()&&!v.cycle_risk()&&v.original_type()==v.replacement_type();
                const bool positive=!q.prepare_only()&&q.expected_plan_id().size()==32&&v.plan_id()==q.expected_plan_id()&&v.one_shot_consumed()&&v.status()=="private_only"&&v.private_native_ref_verified()&&v.original_objects_verified()&&v.existing_mapping_count()==0&&!v.cycle_risk()&&v.original_type()==v.replacement_type()&&v.private_ref()=="refs/replace/"+q.original_oid()&&v.private_ref_target()==q.replacement_oid();
                const bool refusal=q.prepare_only()&&v.plan_id().empty()&&!v.one_shot_consumed()&&(v.status()=="occupied"||v.status()=="cycle"||v.status()=="missing"||v.status()=="type_mismatch"||v.status()=="existing_mappings")&&!v.private_native_ref_verified()&&v.private_ref().empty()&&v.private_ref_target().empty();
                if(ready||positive||refusal){responseMatched=true;if(cancellationRequested||pages_->currentWidget()!=historyPage_){if(ready)retireScopedReadReceipt(r.request_id());}else{QDialog dialog(this);dialog.setWindowTitle(tr("对象替换 · 私有原生复核"));dialog.resize(820,520);auto *l=column(&dialog);
                    const QString status=ready?tr("来源范围与原始对象已核验；尚未创建私有映射。"):positive?tr("私有映射已实际创建并回读；来源仓库完全未变。"):v.status()=="occupied"?tr("已有选定映射；禁止覆盖。"):v.status()=="cycle"?tr("检测到循环风险；未创建映射。"):v.status()=="missing"?tr("对象缺失；未创建映射。"):v.status()=="type_mismatch"?tr("类型不一致；未创建映射。"):tr("已存在其他映射；仅支持首次私有预演。");
                    auto *finding=label(status,"title");finding->setObjectName("replacementPrivateFinding");l->addWidget(finding);auto *proof=label(tr("原对象：%1\n原类型：%2 / %3 字节\n原始内容 SHA-256：%4\n替代对象：%5\n替代类型：%6 / %7 字节\n替代内容 SHA-256：%8\n现有映射：%9")
                        .arg(qs(q.original_oid()),qs(v.original_type())).arg(v.original_bytes()).arg(qs(v.original_raw_sha256()),qs(q.replacement_oid()),qs(v.replacement_type())).arg(v.replacement_bytes()).arg(qs(v.replacement_raw_sha256())).arg(v.existing_mapping_count()),"info");proof->setTextFormat(Qt::PlainText);proof->setWordWrap(true);l->addWidget(proof);
                    auto *mapping=label(ready?tr("待创建私有引用：%1\n目标：%2").arg(qs("refs/replace/"+q.original_oid()),qs(q.replacement_oid())):positive?tr("私有引用：%1\n目标：%2").arg(qs(v.private_ref()),qs(v.private_ref_target())):tr("已有目标：%1").arg(qs(v.occupied_target_oid())),"info");mapping->setTextFormat(Qt::PlainText);mapping->setWordWrap(true);l->addWidget(mapping);
                    l->addWidget(label(ready?tr("仅一次确认；先核对相同来源快照，再在独立私有仓库创建。不会创建来源引用。"):tr("不会在来源仓库创建、覆盖或应用映射。私有仓库已释放；不能作为持久化执行计划。"),"info"));
                    const auto gen=generation_;bool requested=false;
                    if(ready){auto *go=button(tr("确认仅创建一次私有映射"));go->setObjectName("replacementPrivateConfirm");l->addWidget(go);connect(go,&QPushButton::clicked,&dialog,[&]{if(requested||!go->isEnabled())return;requested=true;go->setEnabled(false);dialog.accept();});}
                    auto *close=button(ready?tr("取消"):tr("关闭"));close->setObjectName("replacementPrivateClose");l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
                    if(ready){
                        if(requested&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==q.tree_id()&&pages_->currentWidget()==historyPage_){gitdock::v1::Request req;auto *next=req.mutable_replacement_private();*next=q;next->set_prepare_only(false);next->set_expected_plan_id(v.plan_id());queue({Kind::ReplacementPrivate,std::move(req)});}
                        else retireScopedReadReceipt(r.request_id());
                    }
                    }

                }
            }
        }
        if(!responseMatched&&(kind==Kind::CommitNote&&r.has_commit_note()&&r.commit_note().tree_id()==repo_.tree_id()&&
                  r.commit_note().tree_id()==finished.request.commit_note().tree_id()&&r.commit_note().oid()==finished.request.commit_note().oid())){responseMatched=true;
            const auto &n=r.commit_note();
            if(pages_->currentWidget()==historyPage_&&qs(n.oid())==detailOid_){
                QDialog dialog(this);dialog.setWindowTitle(tr("提交注释（只读）"));auto *layout=column(&dialog);
                layout->addWidget(label(tr("默认注释引用：refs/notes/commits")));
                layout->addWidget(label(tr("提交：%1").arg(qs(n.oid()))));
                auto *body=new QTextEdit(&dialog);body->setObjectName("commitNoteText");body->setReadOnly(true);
                body->setPlainText(n.blob_oid().empty()?tr("此提交没有默认注释。"):n.masked()?tr("敏感注释已隐藏。"):qs(n.text()));layout->addWidget(body);
                auto *copy=button(tr("复制注释"));copy->setEnabled(!n.masked()&&!n.blob_oid().empty());layout->addWidget(copy);
                connect(copy,&QPushButton::clicked,&dialog,&QDialog::accept);
                auto *close=button(tr("关闭"));layout->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
                if(!n.notes_tip().empty()&&!n.blob_oid().empty()&&!repo_.bare()&&repo_.sequence().empty()){
                    auto *compare=button(tr("原注释与草稿对照（不覆盖）"));compare->setObjectName("existingNoteCompare");layout->addWidget(compare);connect(compare,&QPushButton::clicked,&dialog,[&]{dialog.done(44);});
                }
#ifdef Q_OS_LINUX
                if(n.notes_tip().empty()&&n.blob_oid().empty()&&n.oid()==repo_.head_oid()&&repo_.head_ref()=="refs/heads/main"&&!repo_.shallow()&&!repo_.bare()&&repo_.sequence().empty()){
                    auto *add=button(tr("添加首次默认注释 · 选择备份"));add->setObjectName("ordinaryNoteCreate");layout->addWidget(add);
                    connect(add,&QPushButton::clicked,&dialog,[&]{dialog.done(42);});
                }else layout->addWidget(label(tr("已有默认注释引用或当前状态不适用；不会覆盖或追加。"),"info"));
#endif
                const auto generation=generation_;const auto choice=dialog.exec();
                if(choice==42&&generation_==generation&&hasRepo_&&n.tree_id()==repo_.tree_id()&&qs(n.oid())==detailOid_)prepareOrdinaryNote(n);
                if(choice==44&&generation_==generation&&hasRepo_&&n.tree_id()==repo_.tree_id()&&qs(n.oid())==detailOid_)reviewExistingNote(n);
                if(choice==QDialog::Accepted&&!n.masked()&&!n.blob_oid().empty()&&hasRepo_&&pages_->currentWidget()==historyPage_&&
                   n.tree_id()==repo_.tree_id()&&qs(n.oid())==detailOid_)QApplication::clipboard()->setText(qs(n.text()));
            }
        }
        if(!responseMatched&&kind==Kind::ExistingNoteCompare&&r.has_existing_note_compare()){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showExistingNoteCompare(finished.request.existing_note_compare(),r.existing_note_compare());
        }
        if(!responseMatched&&(kind==Kind::TagSignatureReview&&r.has_tag_signature_review())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showTagSignatureReview(finished.request.tag_signature_review(),r.tag_signature_review());
        }
        if(!responseMatched&&(kind==Kind::SignatureMetadata && r.has_signature_metadata() &&
                  r.signature_metadata().tree_id()==repo_.tree_id()&&r.signature_metadata().tree_id()==finished.request.signature_metadata().tree_id()&&
                  r.signature_metadata().oid()==finished.request.signature_metadata().oid())) {responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showSignature(r.signature_metadata());
        }
        if(!responseMatched&&(kind==Kind::Mailmap && r.has_mailmap())) {responseMatched=true;
            const auto &v=r.mailmap();const auto &q=finished.request.mailmap();
            const auto len=repo_.object_format()=="sha256"?64u:40u;const auto &blob=v.mailmap_blob();
            if(!v.has_query()||v.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||v.mapped()!=(v.normalized()!=q.identity())||
                (v.mapped()&&blob.empty())||(!blob.empty()&&(blob.size()!=len||blob.find_first_not_of("0123456789abcdef")!=std::string::npos||blob.find_first_not_of('0')==std::string::npos))){offline(tr("身份映射响应不一致"));return;}
            if(pages_->currentWidget()==historyPage_&&detailOid_==qs(q.oid())){
                QDialog dlg(this);dlg.setWindowTitle(tr("作者身份映射结果"));auto *l=column(&dlg);
                auto *state=label(v.mailmap_blob().empty()?tr("未映射；固定提交无 .mailmap，保留原身份"):v.mapped()?tr("已映射"):tr("未映射（未观察到规范化变化）；保留原身份"));state->setObjectName("mailmapStatus");state->setTextFormat(Qt::PlainText);l->addWidget(state);
                auto *source=label(tr("固定提交：%1\n.mailmap 对象：%2").arg(qs(q.oid()),qs(v.mailmap_blob())));source->setObjectName("mailmapSource");source->setTextFormat(Qt::PlainText);l->addWidget(source);
                auto *table=new QTableWidget(1,2,&dlg);table->setObjectName("mailmapResults");table->setHorizontalHeaderLabels({tr("原身份"),tr("规范身份")});table->setItem(0,0,new QTableWidgetItem(qs(q.identity())));table->setItem(0,1,new QTableWidgetItem(qs(v.normalized())));table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);l->addWidget(table);
                auto *close=new QDialogButtonBox(QDialogButtonBox::Close,&dlg);l->addWidget(close);connect(close,&QDialogButtonBox::rejected,&dlg,&QDialog::reject);dlg.resize(800,320);dlg.exec();
            }
        }
        if(!responseMatched&&(kind==Kind::Contributors && r.has_contributors() &&
                  r.contributors().tree_id()==repo_.tree_id() && r.contributors().tree_id()==finished.request.contributors().tree_id() &&
                  r.contributors().scope()==finished.request.contributors().scope()&&r.contributors().base_oid()==finished.request.contributors().base_oid()&&r.contributors().tip_oid()==finished.request.contributors().tip_oid()&&r.contributors().committer()==finished.request.contributors().committer()&&r.contributors().sample_limit()==finished.request.contributors().sample_limit())) {responseMatched=true;
            if(!cancellationRequested&&pages_->currentWidget()==historyPage_&&(!r.contributors().base_oid().empty()||r.contributors().scope()==utf8(scope_->currentData().toString())))showContributors(r.contributors(),finished.request.contributors());
        }
        if(!responseMatched&&(kind==Kind::VersionDescription && r.has_version_description() &&
                  r.version_description().tree_id()==repo_.tree_id() && r.version_description().tree_id()==finished.request.version_description().tree_id() &&
                  r.version_description().oid()==finished.request.version_description().oid()&&r.version_description().annotated_only()==finished.request.version_description().annotated_only()&&r.version_description().force_long()==finished.request.version_description().force_long())) {responseMatched=true;
            if(pages_->currentWidget()==historyPage_&&r.version_description().oid()==utf8(detailOid_))showVersion(r.version_description());
        }
        if(!responseMatched&&(kind==Kind::Hello && r.has_hello() && r.hello().major()==1 && r.hello().read_only())) {responseMatched=true;
            observedGitPath_=qs(finished.request.hello().git_executable());observedProtocol_=r.hello().major();
            handshaken_=true;gitVersion_->setText(qs(r.hello().git_version()));
            auto dir=pendingOpen_;pendingOpen_.clear();if(!dir.isEmpty()) openTrusted(dir);
            else if(pendingInit_){auto q=std::move(*pendingInit_);pendingInit_.reset();queue({Kind::InitPreflight,std::move(q)});}
        }
        if(!responseMatched&&(kind==Kind::RepositoryStructure && r.has_repository_structure() && r.repository_structure().tree_id()==finished.request.repository_structure().tree_id())){responseMatched=true;
            if(!cancellationRequested&&repositoryStructureScope()&&structurePending_&&structureSubmitted_&&
               structureRequest_==r.request_id()&&structureGeneration_==r.generation()&&structureSubmittedEpoch_==structureEpoch_&&
               structureSubmitted_->SerializeAsString()==finished.request.repository_structure().SerializeAsString())
                showRepositoryStructure(r.repository_structure(),finished.request.repository_structure());
            else if(repositoryStructureScope()){retireRepositoryStructure(false,false);structureStatus_->setText(tr("结构查询已过期；请明确重新观察当前选择。"));}
        }
        if(!responseMatched&&(kind==Kind::InitPreflight && r.has_init_preflight() &&
                  r.init_preflight().directory()==finished.request.init_preflight().directory() &&
                  r.init_preflight().branch()==finished.request.init_preflight().branch() &&
                  r.init_preflight().object_format()==finished.request.init_preflight().object_format() &&
                  r.init_preflight().previous_snapshot_id()==finished.request.init_preflight().previous_snapshot_id() &&
                  r.init_preflight().read_only()&&!r.init_preflight().production_create_available()&&r.init_preflight().entries_size()<=100)){responseMatched=true;
            if(!cancellationRequested&&pages_->currentWidget()==recentPage_)showInitPreflight(r.init_preflight());
        }
        if(!responseMatched&&(kind==Kind::Open && r.has_repository())) {responseMatched=true;
            if(finished.request.has_init_existing_open()){
                const auto &q=finished.request.init_existing_open();
                if(r.repository().bare()||r.repository().root()!=q.directory()||qs(q.directory())!=authorizedPath_||qs(r.repository().git_dir())!=QDir(authorizedPath_).filePath(".git")||r.repository().common_dir()!=r.repository().git_dir()){
                    offline(tr("已观察的直接仓库打开结果不一致；没有更新最近列表。"));return;
                }
            }
            if(!relocateFrom_.isEmpty()){
                const auto selected=QFileInfo(qs(finished.request.open().directory())).canonicalFilePath();
                const auto root=QFileInfo(qs(r.repository().root())).canonicalFilePath();
                // A normal Open may discover an ancestor repository, but a
                // recent replacement is authorized only for the exact
                // selected root. Neither a mismatch nor an obsolete
                // preference is allowed to persist any newly opened record.
                if(selected.isEmpty()||root.isEmpty()||selected!=root||selected!=authorizedPath_||
                    !QSettings().value("recents").toStringList().contains(relocateFrom_)){
                    relocateFrom_.clear();hasRepo_=false;setHeaderIdentity(repoName_,tr("未打开仓库"));setHeaderIdentity(branchName_,QStringLiteral("—"));
                    setStatus(tr("重新定位未完成：所选目录不是实际仓库根目录或旧记录已变化。原最近记录和收藏未修改。"));
                    updateControls();return;
                }
            }
            const bool firstRemote=firstCommitRemotePending_&&!firstCommitRemotePending_->history&&
                finished.request.has_open()&&finished.request.open().trusted()&&finished.request.open().directory()==firstCommitRemotePending_->receipt.source.root()&&
                pages_->currentWidget()==recentPage_&&firstCommitRemotePending_->receipt.matchesBorn(r.repository());
            if(!firstRemote)firstCommitRemotePending_.reset();
            showRepository(r.repository());
            if(firstRemote&&firstCommitRemotePending_){
                if(active_&&!pending_&&active_->kind==Kind::History&&pages_->currentWidget()==historyPage_&&firstCommitRemotePending_->receipt.matchesBorn(repo_)){
                    firstCommitRemotePending_->history=true;firstCommitRemotePending_->request=active_->request.request_id();
                    firstCommitRemotePending_->generation=active_->request.generation();firstCommitRemotePending_->navigation=firstCommitRemoteNavigation_;
                }else firstCommitRemotePending_.reset();
            }
        }
        if(!responseMatched&&(kind==Kind::Index && r.has_history_index() &&
                  r.history_index().tree_id()==repo_.tree_id() &&
                  r.history_index().index_id()==r.request_id() &&
                  r.history_index().scope()==utf8(scope_->currentData().toString()))) {responseMatched=true;
            indexId_=r.history_index().index_id();indexScope_=qs(r.history_index().scope());
            resetHistory();
        }
        if(!responseMatched&&(kind==Kind::History && r.has_history() && r.history().tree_id()==repo_.tree_id() &&
                  r.history().index_id()==indexId_)) {responseMatched=true;
            const auto &b=r.history();
            if(b.next_offset()!=offset_+static_cast<uint32_t>(b.revisions_size()) || !model_.append(b)) {
                historyBanner_->setText(tr("批次不一致；请刷新仓库。"));more_=false;unbornGuideObserved_=false;unbornGuideAutoPending_=false;firstCommitRemotePending_.reset();
            } else {
                offset_=b.next_offset();more_=b.has_more() && offset_<HistoryModel::Limit;
                history_->setColumnWidth(0,std::max(100,30+14*model_.widestLane()));
                QString msg=(!repo_.bare()&&repo_.head_oid().empty()&&model_.rowCount()==0) ? tr("空仓库起步：尚无首次提交。可查看工作区与暂存草稿；不会自动提交或推送。") : tr("已加载 %1 条提交").arg(model_.rowCount());
                if(b.has_more() && !more_) msg+=tr(" · 已达 P0 5000 条显示上限");
                if(model_.degraded()) msg+=tr(" · 拓扑宽度超预算，后续仅显示摘要");
                if(indexId_) msg+=tr(" · 私有索引");
                if(repo_.shallow()) msg+=tr(" · 浅克隆历史边界");
                if(!repo_.sequence().empty()) msg+=tr(" · 未完成序列：%1（只读）").arg(qs(repo_.sequence()));
                const auto &requested=finished.request.history();
                if(requested.offset()==0&&requested.scope().empty()&&!requested.index_id()){
                    unbornGuideObserved_=unbornGuideEligible()&&b.revisions_size()==0&&b.next_offset()==0&&!b.has_more()&&model_.rowCount()==0;
                    const bool enter=unbornGuideAutoPending_;unbornGuideAutoPending_=false;
                    if(unbornGuideObserved_&&enter&&pages_->currentWidget()==historyPage_)showUnbornGuide();
                }
                if(model_.rowCount()==0) msg=unbornGuideObserved_?(pages_->currentWidget()==unbornGuidePage_?tr("已进入空仓库起步引导；不会自动提交或发布。"):tr("已核对当前空历史。请打开空仓库起步引导；不会自动提交或发布。")):tr("当前选定范围没有提交；不代表整个仓库没有历史。");
                historyBanner_->setText(unbornGuideObserved_?tr("已核对当前空历史。请打开空仓库起步引导；不会自动提交或发布。"):msg);setStatus(msg);
                if(firstCommitRemotePending_&&firstCommitRemotePending_->history){
                    // Consume the exact user-selected handoff only after
                    // real reopen and the first root commit history read.
                    const auto receipt=firstCommitRemotePending_->receipt;firstCommitRemotePending_.reset();
                    if(!active_&&!pending_&&pages_->currentWidget()==historyPage_&&requested.offset()==0&&requested.scope().empty()&&!requested.index_id()&&
                       b.revisions_size()==1&&b.revisions(0).oid()==receipt.verifiedCommit&&!b.revisions(0).parents_size()&&b.next_offset()==1&&!b.has_more()&&receipt.matchesBorn(repo_))
                        openFirstCommitRemoteConfigPage(receipt);
                }
            }
        }
        if(!responseMatched&&(kind==Kind::HistorySearch && r.has_history_search() &&
                  r.history_search().tree_id()==repo_.tree_id() &&
                  r.history_search().scope()==finished.request.history_search().scope())) {responseMatched=true;
            if(pages_->currentWidget()==historyPage_) showSearchResults(r.history_search());
        }
        if(!responseMatched&&(kind==Kind::RefList && r.has_ref_list() &&
                  r.ref_list().tree_id()==repo_.tree_id() && r.ref_list().kind()==finished.request.ref_list().kind())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showRefs(r.ref_list());
        }
        if(!responseMatched&&kind==Kind::BranchSelection&&r.has_branch_selection()){
            const auto &v=r.branch_selection();const auto &q=finished.request.branch_selection();responseMatched=true;
            if(v.has_selection()&&v.selection().SerializeAsString()==q.SerializeAsString()&&v.source_unchanged()&&v.local_only()&&!v.last_fetch_known())showBranchSelection(v);
        }
        if(!responseMatched&&(kind==Kind::BranchComparison && r.has_branch_comparison() &&
                  r.branch_comparison().tree_id()==repo_.tree_id()&&
                  r.branch_comparison().head_reflog_row()==finished.request.branch_comparison().head_reflog_row()&&
                  r.branch_comparison().left_oid()==finished.request.branch_comparison().left_oid()&&
                  r.branch_comparison().right_oid()==finished.request.branch_comparison().right_oid())){responseMatched=true;
            if(pages_->currentWidget()==historyComparisonPage_)showHistoryComparisonPage(finished.request,r,cancellationRequested);
            else if(pages_->currentWidget()==historyPage_)showBranchComparison(r.branch_comparison());
        }
        if(!responseMatched&&(kind==Kind::SwitchRisk&&r.has_switch_risk()&&r.switch_risk().has_impact()&&
                  r.switch_risk().impact().tree_id()==repo_.tree_id()&&r.switch_risk().impact().head_oid()==repo_.head_oid()&&
                  r.switch_risk().impact().target_oid()==finished.request.switch_risk().target_oid()&&r.switch_risk().local_branch()==finished.request.switch_risk().local_branch())){responseMatched=true;
            if(!cancellationRequested&&pages_->currentWidget()==historyPage_)showSwitchRisk(r.switch_risk());
        }
        if(!responseMatched&&(kind==Kind::TagDraft && r.has_tag_draft()&&r.tag_draft().tree_id()==repo_.tree_id()&&
                  r.tag_draft().target_oid()==finished.request.tag_draft().target_oid()&&
                  r.tag_draft().name()==finished.request.tag_draft().name()&&r.tag_draft().annotated()==finished.request.tag_draft().annotated())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_&&qs(r.tag_draft().target_oid())==detailOid_)showTagDraft(r.tag_draft(),finished.request.tag_draft().message());
        }
        if(!responseMatched&&(kind==Kind::DurableRestoreTarget&&r.has_durable_restore_target())){responseMatched=true;showDurableRestoreTarget(finished.request.durable_restore_target(),r.durable_restore_target());
        }
        if(!responseMatched&&(kind==Kind::DurableBackupExport&&r.has_durable_backup_export())){responseMatched=true;showDurableBackupExport(finished.request.durable_backup_export(),r.durable_backup_export());
        }
        if(!responseMatched&&(kind==Kind::DurableBackupRestore&&r.has_durable_backup_restore())){responseMatched=true;showDurableBackupRestore(finished.request.durable_backup_restore(),r.durable_backup_restore());
        }
        if(!responseMatched&&(kind==Kind::ResetReadbackPrepare&&r.has_reset_readback_prepare())){responseMatched=true;showResetReadbackPrepared(finished.request.reset_readback_prepare(),r.reset_readback_prepare(),r.request_id());
        }
        if(!responseMatched&&(kind==Kind::ResetReadback&&r.has_reset_readback())){responseMatched=true;showResetReadback(finished.request.reset_readback(),r.reset_readback());
        }
        if(!responseMatched&&(kind==Kind::ResetRehearsal&&r.has_reset_rehearsal())){responseMatched=true;showResetRehearsal(finished.request.reset_rehearsal(),r.reset_rehearsal());
        }
        if(!responseMatched&&(kind==Kind::ResetRisk && r.has_reset_risk()&&r.reset_risk().tree_id()==repo_.tree_id()&&
                  r.reset_risk().head_oid()==repo_.head_oid()&&r.reset_risk().target_oid()==finished.request.reset_risk().target_oid())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_&&qs(r.reset_risk().target_oid())==detailOid_)showResetRisk(r.reset_risk());
        }
        if(!responseMatched&&(kind==Kind::RebasePlan && r.has_rebase_plan() &&
                  r.rebase_plan().tree_id()==repo_.tree_id() &&
                  r.rebase_plan().target_oid()==finished.request.rebase_plan().target_oid() &&
                  r.rebase_plan().source_oid()==finished.request.rebase_plan().source_oid())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showRebasePlan(r.rebase_plan());
        }
        if(!responseMatched&&(kind==Kind::RebaseReview && r.has_rebase_review() &&
                  r.rebase_review().tree_id()==repo_.tree_id() &&
                  r.rebase_review().plan_digest()==finished.request.rebase_review().plan_digest())){responseMatched=true;
            const auto &review=r.rebase_review();
            if(review.digest().size()!=64 || review.digest().find_first_not_of("0123456789abcdef")!=std::string::npos ||
                static_cast<quint64>(review.groups())+review.dropped()>static_cast<quint64>(finished.request.rebase_review().steps_size())){
                offline(tr("变基复核响应不一致，请重新打开仓库。")); return;
            }
            if(pages_->currentWidget()==historyPage_)QMessageBox::information(this,tr("变基草稿复核"),
                tr("保留 %1 组，丢弃 %2 项。\n草稿摘要：%3\n仅复核步骤；未预测冲突，未执行变基。").arg(review.groups()).arg(review.dropped()).arg(qs(review.digest())));
        }
        if(!responseMatched&&(kind==Kind::BranchProtection&&r.has_branch_protection())){responseMatched=true;showBranchProtection(finished.request.branch_protection(),r.branch_protection());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryIgnoreCreatePrepare&&r.has_ordinary_ignore_create_prepare())){responseMatched=true;showOrdinaryIgnoreCreatePlan(finished.request.ordinary_ignore_create_prepare(),r.ordinary_ignore_create_prepare());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryIgnoreCreateConfirm&&r.has_ordinary_ignore_create_confirm())){responseMatched=true;showOrdinaryIgnoreCreateResult(finished.request.ordinary_ignore_create_confirm(),r.ordinary_ignore_create_confirm());
        }
        if(!responseMatched&&kind==Kind::OrdinaryTagDetachPrepare&&r.has_ordinary_tag_detach_prepare()){responseMatched=true;showOrdinaryTagDetachPlan(finished.request.ordinary_tag_detach_prepare(),r.ordinary_tag_detach_prepare());}
        if(!responseMatched&&kind==Kind::OrdinaryTagDetachConfirm&&r.has_ordinary_tag_detach_confirm()){responseMatched=true;showOrdinaryTagDetachResult(finished.request.ordinary_tag_detach_confirm(),r.ordinary_tag_detach_confirm());}
        if(!responseMatched&&(kind==Kind::OrdinarySameTipSwitchBackup&&r.has_ordinary_same_tip_switch_backup())){responseMatched=true;showOrdinarySameTipSwitchBackup(finished.request.ordinary_same_tip_switch_backup(),r.ordinary_same_tip_switch_backup());
        }
        if(!responseMatched&&(kind==Kind::OrdinarySameTipSwitchPrepare&&r.has_ordinary_same_tip_switch_prepare())){responseMatched=true;showOrdinarySameTipSwitchPlan(finished.request.ordinary_same_tip_switch_prepare(),r.ordinary_same_tip_switch_prepare());
        }
        if(!responseMatched&&(kind==Kind::OrdinarySameTipSwitchConfirm&&r.has_ordinary_same_tip_switch_confirm())){responseMatched=true;showOrdinarySameTipSwitchResult(finished.request.ordinary_same_tip_switch_confirm(),r.ordinary_same_tip_switch_confirm());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryDetachedBackup&&r.has_ordinary_detached_backup())){responseMatched=true;showOrdinaryDetachedBackup(finished.request.ordinary_detached_backup(),r.ordinary_detached_backup());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryDetachedPrepare&&r.has_ordinary_detached_prepare())){responseMatched=true;showOrdinaryDetachedPlan(finished.request.ordinary_detached_prepare(),r.ordinary_detached_prepare());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryDetachedConfirm&&r.has_ordinary_detached_confirm())){responseMatched=true;showOrdinaryDetachedResult(finished.request.ordinary_detached_confirm(),r.ordinary_detached_confirm());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryDeleteBackup&&r.has_ordinary_delete_backup())){responseMatched=true;showOrdinaryDeleteBackup(finished.request.ordinary_delete_backup(),r.ordinary_delete_backup());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryDeletePrepare&&r.has_ordinary_delete_prepare())){responseMatched=true;showOrdinaryDeletePlan(finished.request.ordinary_delete_prepare(),r.ordinary_delete_prepare());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryDeleteConfirm&&r.has_ordinary_delete_confirm())){responseMatched=true;showOrdinaryDeleteResult(finished.request.ordinary_delete_confirm(),r.ordinary_delete_confirm());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryRenameBackup&&r.has_ordinary_rename_backup())){responseMatched=true;showOrdinaryRenameBackup(finished.request.ordinary_rename_backup(),r.ordinary_rename_backup());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryRenamePrepare&&r.has_ordinary_rename_prepare())){responseMatched=true;showOrdinaryRenamePlan(finished.request.ordinary_rename_prepare(),r.ordinary_rename_prepare());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryRenameConfirm&&r.has_ordinary_rename_confirm())){responseMatched=true;showOrdinaryRenameResult(finished.request.ordinary_rename_confirm(),r.ordinary_rename_confirm());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryBranchPrepare&&r.has_ordinary_branch_prepare())){responseMatched=true;showOrdinaryBranchPlan(finished.request.ordinary_branch_prepare(),r.ordinary_branch_prepare());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryBranchConfirm&&r.has_ordinary_branch_confirm())){responseMatched=true;showOrdinaryBranchResult(finished.request.ordinary_branch_confirm(),r.ordinary_branch_confirm());
        }
        if(!responseMatched&&(kind==Kind::OrdinaryHistoricalBranchPrepare&&r.has_ordinary_historical_branch_prepare())){responseMatched=true;showOrdinaryHistoricalBranchPlan(finished.request.ordinary_historical_branch_prepare(),r.ordinary_historical_branch_prepare());}
        if(!responseMatched&&(kind==Kind::OrdinaryHistoricalBranchConfirm&&r.has_ordinary_historical_branch_confirm())){responseMatched=true;showOrdinaryHistoricalBranchResult(finished.request.ordinary_historical_branch_confirm(),r.ordinary_historical_branch_confirm());}
        if(!responseMatched&&(kind==Kind::OrdinaryAnnotatedTagPrepare&&r.has_ordinary_annotated_tag_prepare())){responseMatched=true;showOrdinaryAnnotatedTagPlan(finished.request.ordinary_annotated_tag_prepare(),r.ordinary_annotated_tag_prepare());}
        if(!responseMatched&&(kind==Kind::OrdinaryAnnotatedTagConfirm&&r.has_ordinary_annotated_tag_confirm())){responseMatched=true;showOrdinaryAnnotatedTagResult(finished.request.ordinary_annotated_tag_confirm(),r.ordinary_annotated_tag_confirm());}
        if(!responseMatched&&(kind==Kind::OrdinaryNotePrepare&&r.has_ordinary_note_prepare())){responseMatched=true;showOrdinaryNotePlan(finished.request.ordinary_note_prepare(),r.ordinary_note_prepare());}
        if(!responseMatched&&(kind==Kind::OrdinaryNoteConfirm&&r.has_ordinary_note_confirm())){responseMatched=true;showOrdinaryNoteResult(finished.request.ordinary_note_confirm(),r.ordinary_note_confirm());}
        if(!responseMatched&&(kind==Kind::OrdinaryLightweightTagPrepare&&r.has_ordinary_lightweight_tag_prepare())){responseMatched=true;showOrdinaryBranchPlan(finished.request.ordinary_lightweight_tag_prepare(),r.ordinary_lightweight_tag_prepare(),true);
        }
        if(!responseMatched&&(kind==Kind::OrdinaryLightweightTagConfirm&&r.has_ordinary_lightweight_tag_confirm())){responseMatched=true;showOrdinaryBranchResult(finished.request.ordinary_lightweight_tag_confirm(),r.ordinary_lightweight_tag_confirm(),true);
        }
        if(!responseMatched&&(kind==Kind::BranchDraft && r.has_branch_draft()&&
                  r.branch_draft().tree_id()==repo_.tree_id()&&
                  r.branch_draft().target_oid()==finished.request.branch_draft().target_oid()&&
                  r.branch_draft().name()==finished.request.branch_draft().name())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showBranchDraft(r.branch_draft());
        }
        if(!responseMatched&&(kind==Kind::CommitContentSearch && r.has_commit_content_search()&&
                  r.commit_content_search().tree_id()==repo_.tree_id()&&r.commit_content_search().oid()==finished.request.commit_content_search().oid()&&r.commit_content_search().has_query()&&r.commit_content_search().query().SerializeAsString()==finished.request.commit_content_search().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showCommitContentSearch(r.commit_content_search());
        }
        if(!responseMatched&&(kind==Kind::CommitFileContext && r.has_commit_file_context()&&
                  r.commit_file_context().tree_id()==repo_.tree_id()&&r.commit_file_context().oid()==finished.request.commit_file_context().oid()&&
                  r.commit_file_context().path_key()==finished.request.commit_file_context().path_key())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showCommitFileContext(r.commit_file_context(),finished.request.commit_file_context());
        }
        if(!responseMatched&&(kind==Kind::CommitTree && r.has_commit_tree()&&
                  r.commit_tree().tree_id()==repo_.tree_id()&&r.commit_tree().oid()==finished.request.commit_tree().oid()&&
                  r.commit_tree().directory()==finished.request.commit_tree().directory()&&r.commit_tree().offset()==finished.request.commit_tree().offset()&&
                  (finished.request.commit_tree().expected_directory_oid().empty()?!r.commit_tree().missing_directory():r.commit_tree().directory_oid()==finished.request.commit_tree().expected_directory_oid()))){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showCommitTree(r.commit_tree());
        }
        if(!responseMatched&&(kind==Kind::CherryReview&&r.has_cherry_review())){responseMatched=true;
            if(pages_->currentWidget()==historyComparisonPage_)showHistoryComparisonPage(finished.request,r,cancellationRequested);
            else showCherryReview(finished.request.cherry_review(),r.cherry_review());
        }
        if(!responseMatched&&(kind==Kind::HistoricalChanges&&r.has_historical_changes())){responseMatched=true;showHistoricalChanges(finished.request.historical_changes(),r.historical_changes());
        }
        if(!responseMatched&&(kind==Kind::LastModified&&r.has_last_modified())){responseMatched=true;showLastModified(finished.request.last_modified(),r.last_modified());
        }
        if(!responseMatched&&((kind==Kind::CommitLineScope||kind==Kind::CommitTreeFileOpenScope)&&r.has_commit_line_scope())){responseMatched=true;
            if(finished.legacyLineDiagnosticSelection&&(cancellationRequested||!legacyLineDiagnosticSelectionCurrent(*finished.legacyLineDiagnosticSelection)))setStatus(tr("旧版行追溯的原文件选择已失效；未显示旧范围，请重新选择。"));
            else if(kind==Kind::CommitLineScope&&pages_->currentWidget()==lineAttributionPage_)showLineAttribution(finished.request,r,cancellationRequested);
            else if(pages_->currentWidget()==historyPage_&&!cancellationRequested)showCommitLineScope(finished.request.commit_line_scope(),r.commit_line_scope(),kind==Kind::CommitTreeFileOpenScope);
        }
        if(!responseMatched&&(kind==Kind::CommitBlame && r.has_commit_blame()&&
                  r.commit_blame().tree_id()==repo_.tree_id()&&r.commit_blame().oid()==finished.request.commit_blame().oid()&&
                  r.commit_blame().path_key()==finished.request.commit_blame().path_key()&&
                  r.commit_blame().start_line()==finished.request.commit_blame().start_line()&&r.commit_blame().end_line()==finished.request.commit_blame().end_line()&&r.commit_blame().ignore_whitespace()==finished.request.commit_blame().ignore_whitespace())){responseMatched=true;
            if(pages_->currentWidget()==lineAttributionPage_)showLineAttribution(finished.request,r,cancellationRequested);
            else if(pages_->currentWidget()==historyPage_)showCommitBlame(r.commit_blame());
        }
        if(!responseMatched&&(kind==Kind::LargeFiles&&r.has_large_files()&&r.large_files().tree_id()==repo_.tree_id()&&r.large_files().oid()==finished.request.large_files().oid())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showLargeFiles(r.large_files());
        }
        if(!responseMatched&&(kind==Kind::LiveAttributes||kind==Kind::LiveAttributesPage)&&r.has_live_attributes()){
            const auto &v=r.live_attributes();const auto &q=finished.request.live_attributes();
            if(v.has_selection()&&v.selection().SerializeAsString()==q.SerializeAsString()&&q.tree_id()==repo_.tree_id()&&v.head_oid()==repo_.head_oid()&&v.unborn()==repo_.head_oid().empty()&&v.source_unchanged()&&v.external_rules_excluded()&&v.worktree_checked()!=q.staged_only()&&
               v.staged_size()<=265&&v.working_size()<=265&&v.rule_sources_size()<=33&&v.staged_specified()<=uint(v.staged_size())&&v.working_specified()<=uint(v.working_size())&&(!q.staged_only()||v.working_size()==0)&&
               (v.index_present()?v.raw_index_sha256().size()==64:v.raw_index_sha256().empty())){responseMatched=true;if(!cancellationRequested&&kind==Kind::LiveAttributesPage&&pages_->currentWidget()==attributesPage_)showAttributesPage(v);else if(kind==Kind::LiveAttributes&&pages_->currentWidget()==historyPage_)showLiveAttributes(v);}
        }
        if(!responseMatched&&(kind==Kind::CommitAttributes&&r.has_commit_attributes()&&r.commit_attributes().tree_id()==repo_.tree_id()&&r.commit_attributes().oid()==finished.request.commit_attributes().oid()&&r.commit_attributes().path_key()==finished.request.commit_attributes().path_key())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showCommitAttributes(r.commit_attributes());
        }
        if(!responseMatched&&((kind==Kind::PreviewOldObjectMetadata||kind==Kind::PreviewNewObjectMetadata)&&r.has_object_metadata()&&r.object_metadata().tree_id()==repo_.tree_id()&&r.object_metadata().oid()==finished.request.object_metadata().oid()&&finished.request.object_metadata().has_preview()&&r.object_metadata().has_preview()&&r.object_metadata().preview().SerializeAsString()==finished.request.object_metadata().preview().SerializeAsString())){responseMatched=true;
            if(!cancellationRequested&&pages_->currentWidget()==previewPage_&&!previewStaged_)showPreviewObjectMetadata(r.object_metadata(),kind==Kind::PreviewNewObjectMetadata);
        }
        if(!responseMatched&&(kind==Kind::ObjectMetadata&&r.has_object_metadata()&&!r.object_metadata().has_preview()&&!finished.request.object_metadata().has_preview()&&r.object_metadata().tree_id()==repo_.tree_id()&&r.object_metadata().oid()==finished.request.object_metadata().oid())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showObjectMetadata(r.object_metadata());
        }
        if(!responseMatched&&((kind==Kind::BisectDraft||kind==Kind::BisectBoundaryReview) && r.has_bisect_draft() && r.bisect_draft().tree_id()==repo_.tree_id() &&
                  r.bisect_draft().explicitly_review_save_scope()==(kind==Kind::BisectBoundaryReview)&&
                  r.bisect_draft().explicitly_review_save_scope()==finished.request.bisect_draft().explicitly_review_save_scope()&&
                  r.bisect_draft().good_oid()==finished.request.bisect_draft().good_oid() && r.bisect_draft().bad_oid()==finished.request.bisect_draft().bad_oid()&&r.bisect_draft().skipped_oids_size()==finished.request.bisect_draft().skipped_oids_size()&&std::equal(r.bisect_draft().skipped_oids().begin(),r.bisect_draft().skipped_oids().end(),finished.request.bisect_draft().skipped_oids().begin()))){responseMatched=true;
            if(!cancellationRequested&&pages_->currentWidget()==historyPage_){
                if(kind==Kind::BisectBoundaryReview)showBisectBoundary(&r.bisect_draft());
                else showBisectDraft(r.bisect_draft());
            }
        }
        if(!responseMatched&&((kind==Kind::CherryPickPreview&&r.has_cherry_pick_preview())||
                  (kind==Kind::RevertPreview&&r.has_revert_preview()))){responseMatched=true;
            bool revert=kind==Kind::RevertPreview;
            const auto &p=revert?r.revert_preview():r.cherry_pick_preview();
            const auto &q=revert?finished.request.revert_preview():finished.request.cherry_pick_preview();
            if(q.explicitly_preview_ordered_pair()){
                offline(tr("未匹配的双项私有预演响应，请重新打开仓库。"));return;
            }else{
            if(p.ordered_private_preview_verified()||p.ordered_steps_size()!=0||p.tree_id()!=repo_.tree_id()||p.head_oid()!=repo_.head_oid()||p.commit_oid()!=q.commit_oid()||
               p.mainline_index()!=q.mainline_index()||(q.mainline_index()!=0&&(!revert||!p.native_private_verified()||p.parent_oid()!=q.mainline_parent_oid()))||
               (q.mainline_index()==0&&(p.native_private_verified()||!p.candidate_tree_oid().empty()||!p.private_commit_oid().empty()||p.conflict_stages_size()!=0))){
                offline(tr("单提交模拟响应不一致，请重新打开仓库。"));return;}
            if(pages_->currentWidget()==historyPage_&&qs(p.commit_oid())==detailOid_)showCommitReplayPreview(p,revert);
            }
        }
        if(!responseMatched&&(kind==Kind::MergeStrategy&&r.has_merge_strategy())){responseMatched=true;showMergeStrategy(finished.request.merge_strategy(),r.merge_strategy());
        }
        if(!responseMatched&&(kind==Kind::MergePreview && r.has_merge_preview()&&
                  r.merge_preview().tree_id()==repo_.tree_id()&&r.merge_preview().left_oid()==finished.request.merge_preview().left_oid()&&
                  r.merge_preview().right_oid()==finished.request.merge_preview().right_oid())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMergePreview(r.merge_preview(),finished.mergeDraftMode);
        }
        if(!responseMatched&&(kind==Kind::WorktreeList && r.has_worktree_list()&&r.worktree_list().tree_id()==repo_.tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showWorktrees(r.worktree_list());
        }
        if(!responseMatched&&(kind==Kind::SubmoduleList && r.has_submodule_list()&&r.submodule_list().tree_id()==repo_.tree_id()&&
                  r.submodule_list().oid()==finished.request.submodule_list().oid())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showSubmodules(r.submodule_list());
        }
        if(!responseMatched&&(kind==Kind::GitkWorkbenchFileHistory&&r.has_file_history()&&r.file_history().tree_id()==repo_.tree_id()&&r.file_history().tree_id()==finished.request.file_history().tree_id()&&r.file_history().oid()==finished.request.file_history().oid()&&r.file_history().path_key()==finished.request.file_history().path_key())){responseMatched=true;
            if(pages_->currentWidget()==gitkWorkbench_)showGitkFileHistory(finished.request.file_history(),r.file_history(),cancellationRequested);
        }
        if(!responseMatched&&(kind==Kind::FileHistory && r.has_file_history()&&r.file_history().tree_id()==repo_.tree_id()&&
                  r.file_history().oid()==finished.request.file_history().oid()&&r.file_history().path_key()==finished.request.file_history().path_key())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showFileHistory(r.file_history());
        }
        if(!responseMatched&&(kind==Kind::PatchExport&&r.has_patch_export())){responseMatched=true;showPatchExport(finished.request.patch_export(),r.patch_export());
        }
        if(!responseMatched&&(kind==Kind::PatchInput&&r.has_patch_input())){responseMatched=true;
            if(cancellationRequested&&finished.request.patch_input().mode()==gitdock::v1::PATCH_APPLY_CHECK)setStatus(tr("旧补丁检查已失效；请重新检查当前输入。未应用任何补丁。"));
            else showPatchInput(finished.request.patch_input(),r.patch_input(),finished.patchApplySelectedPath,finished.patchApplyCanonical,finished.patchApplyFileIdentity);
        }
        if(!responseMatched&&(kind==Kind::ThreeWayFile&&r.has_three_way_file())){responseMatched=true;showThreeWayFile(finished.request.three_way_file(),r.three_way_file());
        }
        if(!responseMatched&&(kind==Kind::MergeMessage&&r.has_merge_message())){responseMatched=true;if(!cancellationRequested)showMergeMessage(finished.request.merge_message(),r.merge_message(),finished.mergeMessageCandidate);else setStatus(tr("合并说明查询已取消，保留原手工说明。"));
        }
        if(!responseMatched&&(kind==Kind::MergeConflict && r.has_merge_conflict()&&r.merge_conflict().tree_id()==repo_.tree_id()&&
                  r.merge_conflict().left_oid()==finished.request.merge_conflict().left_oid()&&r.merge_conflict().right_oid()==finished.request.merge_conflict().right_oid()&&
                  r.merge_conflict().base_oid()==finished.request.merge_conflict().base_oid()&&r.merge_conflict().path_key()==finished.request.merge_conflict().path_key()&&
                  r.merge_conflict().offset()==finished.request.merge_conflict().offset())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showMergeConflict(r.merge_conflict(),cancellationRequested?0:finished.request.request_id(),finished.request.generation());
        }
        if(!responseMatched&&(kind==Kind::PatchRange && r.has_patch_range()&&r.patch_range().has_query()&&
                  r.patch_range().query().SerializeAsString()==finished.request.patch_range().SerializeAsString()&&
                  r.patch_range().query().tree_id()==repo_.tree_id())){responseMatched=true;
            if(pages_->currentWidget()==historyComparisonPage_)showHistoryComparisonPage(finished.request,r,cancellationRequested);
            else if(pages_->currentWidget()==historyPage_)presentPatchRange(r.patch_range());
        }
        if(!responseMatched&&(kind==Kind::PatchIdentity && r.has_patch_identity()&&
                  r.patch_identity().tree_id()==repo_.tree_id()&&r.patch_identity().oid()==finished.request.patch_identity().oid())){responseMatched=true;
            presentPatch(r.patch_identity(),nullptr);
        }
        if(!responseMatched&&(kind==Kind::PatchEquivalence && r.has_patch_equivalence()&&r.patch_equivalence().has_left()&&r.patch_equivalence().has_right()&&
                  r.patch_equivalence().left().tree_id()==repo_.tree_id()&&r.patch_equivalence().right().tree_id()==repo_.tree_id()&&
                  r.patch_equivalence().left().oid()==finished.request.patch_equivalence().left_oid()&&r.patch_equivalence().right().oid()==finished.request.patch_equivalence().right_oid()&&
                  r.patch_equivalence().equivalent()==(r.patch_equivalence().left().stable_id()==r.patch_equivalence().right().stable_id()))){responseMatched=true;
            presentPatch(r.patch_equivalence().left(),&r.patch_equivalence().right());
        }
        if(!responseMatched&&(kind==Kind::NativeHistorySplit&&r.has_native_history_split()&&r.native_history_split().has_selection()&&r.native_history_split().selection().SerializeAsString()==finished.request.native_history_split().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_&&qs(r.native_history_split().selection().commit_oid())==detailOid_)showNativeHistorySplit(r.native_history_split());
        }
        if(!responseMatched&&(kind==Kind::NativeReplay&&r.has_native_replay()&&r.native_replay().has_selection()&&r.native_replay().selection().SerializeAsString()==finished.request.native_replay().SerializeAsString())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_)showNativeReplay(r.native_replay());
        }
        if(!responseMatched&&(kind==Kind::HistoryEditPreview&&r.has_detail()&&r.detail().has_revision()&&r.detail().tree_id()==finished.request.detail().tree_id()&&r.detail().tree_id()==repo_.tree_id()&&r.detail().revision().oid()==finished.request.detail().oid()&&finished.request.detail().base_oid().empty())){responseMatched=true;
            if(pages_->currentWidget()==historyPage_&&qs(r.detail().revision().oid())==detailOid_)showHistoryEditPreview(r.detail());
        }
        if(!responseMatched&&(kind==Kind::Detail && r.has_detail() && r.detail().has_revision()&&r.detail().tree_id()==repo_.tree_id()&&r.detail().tree_id()==finished.request.detail().tree_id()&&r.detail().revision().oid()==finished.request.detail().oid()&&
              (finished.request.detail().base_oid().empty()?r.detail().base_oid()==(r.detail().revision().parents_size()?r.detail().revision().parents(0):std::string()):r.detail().base_oid()==finished.request.detail().base_oid()))) {responseMatched=true;
            showDetail(r.detail());setStatus(tr("已读取提交差异统计"));
        }
        if(!responseMatched&&(kind==Kind::Preview && r.has_file_preview() && !previewStaged_)) {responseMatched=true;
            showPreview(r.file_preview());
        }
        if(!responseMatched&&(kind==Kind::StagedPreview && r.has_staged_preview() && previewStaged_ && !drafting())) {responseMatched=true;
            showStagedPreview(r.staged_preview());
        }
        if(!responseMatched&&(kind==Kind::StagedPreview && r.has_unstage_preview() && drafting())) {responseMatched=true;
            showStagedPreview(r.unstage_preview());
        }
        if(!responseMatched&&(kind==Kind::UnstageDraft && r.has_unstage_draft() && drafting())) {responseMatched=true;
            showDraft(r.unstage_draft());
        }
        if(!responseMatched&&(kind==Kind::UnstageRecheck && r.has_unstage_rechecked() && drafting())) {responseMatched=true;
            showDraftRecheck(r.unstage_rechecked(),finished.request.unstage_recheck());
        }
        if(!responseMatched&&(kind==Kind::AmendDraft && r.has_amend_draft() &&
                  r.amend_draft().tree_id()==finished.request.amend_draft().tree_id() &&
                  r.amend_draft().head_oid()==finished.request.amend_draft().head_oid() &&
                  r.amend_draft().staged_snapshot_id()==finished.request.amend_draft().staged_snapshot_id())){responseMatched=true;
            if(pages_->currentWidget()==workspacePage_)showCommitReview(r.amend_draft(),true,qs(finished.request.amend_draft().message()));
        }
        if(!responseMatched&&(kind==Kind::CommitReview && r.has_commit_review() &&
                  r.commit_review().tree_id()==finished.request.commit_review().tree_id() &&
                  r.commit_review().staged_snapshot_id()==finished.request.commit_review().staged_snapshot_id())) {responseMatched=true;
            if(pages_->currentWidget()==workspacePage_)showCommitReview(r.commit_review());
        }
        if(!responseMatched&&(kind==Kind::Tracked && r.has_tracked())) {responseMatched=true;
            showTrackedFiles(r.tracked(),r.request_id(),finished.request.tracked().include_untracked());
        }
        if(!responseMatched&&(kind==Kind::WorktreePreview && r.has_worktree_preview())) {responseMatched=true;
            showWorktreePreview(r.worktree_preview(),finished.request.worktree_preview());
        }
        if(!responseMatched&&(kind==Kind::WorktreeStatus && r.has_worktree_status())) {responseMatched=true;
            showWorktreeStatus(r.worktree_status(),finished.request.worktree_status());
        }
        if(!responseMatched&&((kind==Kind::Staged || kind==Kind::RefreshInventory) &&
                  r.has_staged() && r.staged().tree_id()==repo_.tree_id() &&
                  r.staged().head_oid()==repo_.head_oid() && r.staged().snapshot_id().size()==64 && r.staged().files_size()<=1000)) {responseMatched=true;
            showStaged(r.staged());
            if(kind==Kind::RefreshInventory && hasRepo_ && pages_->currentWidget()==worktreePage_)
                loadTrackedFiles(false);
        }
        if(!responseMatched) { offline(tr("响应与当前请求不匹配，请重新打开仓库。")); return; }
    } else if(!pending_) {
        if(kind==Kind::PatchInput&&finished.request.patch_input().mode()==gitdock::v1::PATCH_APPLY_CHECK&&hasRepo_&&
           finished.request.patch_input().tree_id()==repo_.tree_id()&&pages_->currentWidget()==historyPage_)setStatus(tr("旧补丁检查已失效；请重新检查当前输入。未应用任何补丁。"));
        else setStatus(tr("旧查询已结束，结果未应用。"));
        if(kind==Kind::RepositoryStructure&&pages_->currentWidget()==structurePage_){retireRepositoryStructure(false,false);structureStatus_->setText(tr("结构查询已取消或过期，请明确重新观察。"));}
        if(kind==Kind::Hello) {offline(tr("握手已取消，请重新打开仓库。"));return;}
        if(kind==Kind::Open) {relocateFrom_.clear();setHeaderIdentity(repoName_,tr("未打开仓库"));setHeaderIdentity(branchName_,QStringLiteral("—"));}
        if(kind==Kind::Staged || kind==Kind::RefreshInventory)
            stagedBanner_->setText(tr("查询已结束，旧结果未应用。请刷新。"));
        if((kind==Kind::Preview||kind==Kind::StagedPreview||kind==Kind::UnstageDraft||kind==Kind::UnstageRecheck)&&pages_->currentWidget()==previewPage_)
            previewStatus_->setText(tr("查询已取消，旧结果未应用。"));
    }
    if(!staleMutationNotice.isEmpty()){
        // Detached receipt must survive newer navigation and must never
        // dispatch a follow-up action or resurrect an obsolete plan.
        QMessageBox notice(QMessageBox::Information,tr("原写入任务结果"),staleMutationNotice,QMessageBox::Close,this);notice.setObjectName("detachedMutationReceipt");
        notice.setTextFormat(Qt::PlainText);notice.exec();
    }
    if(!active_ && pending_) {auto job=std::move(*pending_);pending_.reset();dispatch(std::move(job));}
    if(!active_&&recoveryAutoPending_){
        recoveryAutoPending_=false;
        // Opening a repository with an interrupted sequence now deliberately
        // lands on GD202's recovery page, not on history. The automatic
        // read-only rebase observation must follow that page as well. Do
        // not interrupt navigation to unrelated pages.
        if(hasRepo_&&(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_))queryRecoveryLive();
    }
    updateControls();
}
void MainWindow::offline(const QString &message) {
    firstCommitRemotePending_.reset();
    retireOrderedCherryReceipt();
    if(structurePanel_||structurePending_)retireRepositoryStructure(true,false);
    if(revisionQueryInput_)revisionQueryInput_->reject();
    for(auto *receipt:findChildren<QDialog*>("privateIndexRetainedReadback"))receipt->close();
    // The retained archive read belongs to the now-offline repository.
    // Reject only its exact dialog; normal exec cleanup retires its sink.
    for(auto *review:findChildren<QDialog*>("archiveOriginReview",Qt::FindDirectChildrenOnly))review->reject();
    unbornGuideObserved_=false;unbornGuideAutoPending_=false;unbornGuideShownSnapshot_.clear();
    clearComponentIntegrityReports();componentModules_.reset();componentModulePath_.clear();
    unbornStageAuditedHook_=false;ordinaryIgnoreAuditedHook_=false;
    ordinaryUnstageLinesReview_.Clear();ordinaryUnstageLinesBackup_.Clear();ordinaryUnstageLinesConfirmed_=false;
    ordinaryUnstageReview_.Clear();ordinaryUnstageBackup_.Clear();ordinaryUnstageConfirmed_=false;
    ordinaryConflictIndexReview_.Clear();ordinaryConflictIndexBackup_.Clear();ordinaryManualConflictReview_.Clear();
    ordinaryRestoreReview_.Clear();ordinaryRestoreBackup_.Clear();ordinaryRestoreConfirmed_=false;
    ordinaryFileDeleteReview_.Clear();ordinaryFileDeleteBackup_.Clear();ordinaryCleanReview_.Clear();ordinaryCleanBackup_.Clear();
    ordinaryUntrackReview_.Clear();ordinaryUntrackBackup_.Clear();ordinaryUntrackConfirmed_=false;ordinaryStageIntent_.reset();
    ordinaryFileInput_.Clear();ordinaryMoveResume_.reset();ordinaryStashOid_.clear();ordinaryApplySelected_=false;
    for(auto &session:querySessions_)if(!session.finished){session.finished=true;session.error=tr("核心离线，未收到进程退出结果。");}
    ignoreEditorState_.Clear();ignoreEditorDraft_.Clear();fileOperationState_.Clear();fileOperationOriginal_.Clear();recoveryLabSnapshot_.Clear();recoveryAutoPending_=false;recoveryPendingOp_=gitdock::v1::RECOVERY_LAB_OPERATION_UNSPECIFIED;
    replaySelection_.reset();rememberedSearch_.reset();core_.closeSession();
    ++generation_;active_.reset();pending_.reset();pendingOpen_.clear();pendingInit_.reset();relocateFrom_.clear();handshaken_=false;hasRepo_=false;
    cancelSent_=false;listedDetailOid_.clear();commitMessageDraft_.clear();more_=false;indexId_=0;indexScope_.clear();repo_.Clear();model_.setBranchLabels({});model_.clear();clearDetail();clearStaged();stagedFilter_->clear();branches_->clear();
    setHeaderIdentity(repoName_,tr("核心离线"));setHeaderIdentity(branchName_,QStringLiteral("—"));gitVersion_->setText(tr("Git 尚未检测"));
    pages_->setCurrentWidget(recentPage_);setStatus(message);updateControls();
}
void MainWindow::showRepository(const gitdock::v1::Repository &repo) {
    retireOrderedCherryReceipt();
    // Only an accepted native repository receipt retires the stale context,
    // never closing or reopening the checkout-state page.
    checkoutStateReopenRequired_=false;invalidateCheckoutStateWorkbench();
    clearComponentIntegrityReports();componentModules_.reset();componentModulePath_.clear();
    repo_=repo;hasRepo_=true;recoveryAutoPending_=repo.sequence()=="rebase"||repo.sequence()=="rebase/apply";
    QHash<QString,QStringList> branchLabels;
    auto addBranch=[&](QString name,const QString &oid){if(name.startsWith("refs/heads/"))name=name.mid(11);if(!name.isEmpty()&&!oid.isEmpty()&&!branchLabels[oid].contains(name))branchLabels[oid]<<name;};
    if(!repo.head_ref().empty())addBranch(qs(repo.head_ref()),qs(repo.head_oid()));
    for(const auto &branch:repo.branches())addBranch(qs(branch.name()),qs(branch.oid()));
    model_.setBranchLabels(branchLabels);
    const auto projectPath=qs(repo.root());
    const auto projectName=QFileInfo(qs(repo.root())).fileName();
    setHeaderIdentity(repoName_,visiblePath(projectName.isEmpty()?projectPath:projectName),projectPath);
    const auto ref=qs(repo.head_ref());
    auto branch=ref.isEmpty()?tr("分离 HEAD"):ref.startsWith("refs/heads/")?ref.mid(11):ref;
    if(repo.head_oid().empty())branch+=tr("（未提交）");
    setHeaderIdentity(branchName_,visiblePath(branch),ref.isEmpty()?qs(repo.head_oid()):ref);
    saveRecent(qs(repo.root()));
    branchSelection_.Clear();if(branchSelectionStatus_)branchSelectionStatus_->setText(tr("选择分支以查看本地详情；选择不会切换分支。"));
    {QSignalBlocker block(scope_),branchBlock(branches_);scope_->clear();scope_->addItem(tr("当前 HEAD"),QString());
        if(!repo.branches_truncated()) scope_->addItem(tr("全部本地分支"),"*");
        for(const auto &b:repo.branches()) {
            auto name=qs(b.name());if(name.startsWith("refs/heads/")) name=name.mid(11);
            scope_->addItem(name,qs(b.oid()));
            auto *item=new QListWidgetItem(name);item->setData(Qt::UserRole,qs(b.oid()));item->setData(Qt::UserRole+1,qs(b.name()));if(b.name()==repo.head_ref()){auto f=item->font();f.setBold(true);item->setFont(f);item->setToolTip(tr("当前分支"));}branches_->addItem(item);
        }
    }
    if(repo.branches_truncated()) branches_->setToolTip(tr("仅加载前 100 个分支；P0 预算限制"));
    else branches_->setToolTip({});
    if(repo.sequence().empty())pages_->setCurrentWidget(historyPage_);
    else{
        recoveryObserved_->setText(tr("当前工作树：%1\nGit 元数据：%2\n未完成操作：%3").arg(visiblePath(qs(repo.root())),visiblePath(qs(repo.git_dir())),qs(repo.sequence())));
        pages_->setCurrentWidget(recoveryPage_);
    }
    resetHistory();
}
bool MainWindow::unbornGuideEligible() const {
    return hasRepo_&&!repo_.bare()&&!repo_.shallow()&&repo_.sequence().empty()&&repo_.head_oid().empty()&&
        repo_.head_ref().rfind("refs/heads/",0)==0&&repo_.head_ref().size()>11&&repo_.branches_size()==0&&!repo_.branches_truncated()&&repo_.git_dir()==repo_.common_dir();
}
void MainWindow::buildUnbornGuidePage(){
    unbornGuidePage_=new QWidget;unbornGuidePage_->setObjectName("unbornGuidePage");unbornGuidePage_->setAccessibleName(tr("空仓库起步"));auto *page=column(unbornGuidePage_,16);page->setSpacing(10);
    auto *header=new QHBoxLayout;header->addWidget(label(tr("空仓库起步"),"title"));header->addWidget(label(tr("GD-217 · 首次提交引导"),"info"));header->addStretch();
    unbornGuideRefresh_=button(tr("重新核对仓库"));unbornGuideRefresh_->setObjectName("unbornGuideRefresh");header->addWidget(unbornGuideRefresh_);page->addLayout(header);
    auto *steps=new QHBoxLayout;
    for(const auto &caption:{tr("1  空仓库（当前）"),tr("2  忽略规则（另行授权）"),tr("3  暂存（另行复核）"),tr("4  首次提交（另行确认）")}){auto *step=label(caption,"info");steps->addWidget(step,1);}page->addLayout(steps);
    auto *split=new QSplitter(Qt::Horizontal,unbornGuidePage_);split->setObjectName("unbornGuideSplit");split->setChildrenCollapsible(false);page->addWidget(split,1);
    auto *left=new QWidget(split);auto *info=column(left,12);info->setSpacing(9);left->setMinimumWidth(240);
    info->addWidget(label(tr("实际仓库上下文"),"section"));unbornGuideContext_=label({},"info");unbornGuideContext_->setObjectName("unbornGuideContext");info->addWidget(unbornGuideContext_);
    info->addWidget(label(tr("没有可比较的父提交。历史差异、分支比较、修订及重放不适用；不会创建提交或发布。"),"info"));
    info->addWidget(label(tr("身份与忽略规则"),"section"));auto *identity=button(tr("查看实际仓库配置与身份"));identity->setObjectName("unbornGuideIdentity");info->addWidget(identity);
    connect(identity,&QPushButton::clicked,this,[this]{if(unbornGuideEligible()&&unbornGuideObserved_&&!active_&&localConfig_->isEnabled())localConfig_->click();});
    info->addWidget(label(tr("工作树未跟踪候选、有效身份与忽略建议尚未核对。可按需进入已有只读检查入口；此引导不选中或创建任何文件。")));info->addStretch();
    split->addWidget(left);
    auto *right=new QWidget(split);auto *rows=column(right,12);right->setMinimumWidth(440);rows->setSpacing(8);
    auto *title=new QHBoxLayout;title->addWidget(label(tr("已暂存范围 · 实际索引"),"section"));title->addStretch();unbornGuideRead_=button(tr("读取暂存清单"));unbornGuideRead_->setObjectName("unbornGuideRead");title->addWidget(unbornGuideRead_);rows->addLayout(title);
    unbornGuideSummary_=label(tr("尚未读取索引；未跟踪文件未查询。"),"info");unbornGuideSummary_->setObjectName("unbornGuideSummary");rows->addWidget(unbornGuideSummary_);
    unbornGuideRows_=new QTableWidget(0,2,right);unbornGuideRows_->setObjectName("unbornGuideRows");unbornGuideRows_->setHorizontalHeaderLabels({tr("实际已暂存文件"),tr("索引状态")});unbornGuideRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);unbornGuideRows_->setSelectionBehavior(QAbstractItemView::SelectRows);unbornGuideRows_->setSelectionMode(QAbstractItemView::SingleSelection);reviewPathTable(unbornGuideRows_);unbornGuideRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);unbornGuideRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);rows->addWidget(unbornGuideRows_,1);
    rows->addWidget(label(tr("高亮文件仅用于查看已观察的路径，不改变索引、暂存选区或下一步授权。未跟踪文件必须从工作区另行明确查询。"),"info"));
    split->addWidget(right);split->setStretchFactor(0,1);split->setStretchFactor(1,2);split->setSizes({310,700});
    auto *actions=new QHBoxLayout;page->addLayout(actions);auto *back=button(tr("放弃当前步骤 / 返回空历史"));back->setObjectName("unbornGuideBack");back->setToolTip(tr("放弃当前高亮和未授权输入，不修改索引、工作树或配置。"));actions->addWidget(back);
    unbornGuideWorkspace_=button(tr("查看工作区候选"));unbornGuideWorkspace_->setObjectName("unbornGuideWorkspace");actions->addWidget(unbornGuideWorkspace_);actions->addStretch();
    unbornGuideIgnore_=button(tr("编辑共享忽略规则（另行授权）"),true);unbornGuideIgnore_->setObjectName("unbornGuideIgnore");actions->addWidget(unbornGuideIgnore_);
    connect(back,&QPushButton::clicked,this,[this]{if(!active_&&hasRepo_){unbornGuideRows_->clearSelection();unbornGuideRows_->setCurrentCell(-1,-1);pages_->setCurrentWidget(historyPage_);}});
    connect(unbornGuideRefresh_,&QPushButton::clicked,this,[this]{if(unbornGuideEligible()&&!active_)openTrusted(authorizedPath_);});
    connect(unbornGuideRead_,&QPushButton::clicked,this,[this]{if(unbornGuideEligible()&&unbornGuideObserved_&&!active_&&pages_->currentWidget()==unbornGuidePage_)loadStaged();});
    connect(unbornGuideWorkspace_,&QPushButton::clicked,this,[this]{if(unbornGuideEligible()&&unbornGuideObserved_&&!active_&&workspaceNav_->isEnabled())workspaceNav_->click();});
    connect(unbornGuideIgnore_,&QPushButton::clicked,this,[this]{if(unbornGuideEligible()&&unbornGuideObserved_&&!active_&&pages_->currentWidget()==unbornGuidePage_)if(auto *entry=findChild<QPushButton*>("ordinaryIgnoreCreate");entry&&entry->isEnabled())entry->click();});
    pages_->addWidget(unbornGuidePage_);
}
void MainWindow::showUnbornGuide(){
    if(!unbornGuideEligible()||!unbornGuideObserved_||active_||!unbornGuidePage_)return;
    unbornGuideRows_->clearSelection();unbornGuideRows_->setCurrentCell(-1,-1);
    updateUnbornGuide();pages_->setCurrentWidget(unbornGuidePage_);
}
void MainWindow::updateUnbornGuide(){
    if(!unbornGuidePage_)return;const bool observed=unbornGuideEligible()&&unbornGuideObserved_;
    const bool ready=observed&&!active_;
    unbornGuideRead_->setEnabled(ready);unbornGuideRefresh_->setEnabled(ready);unbornGuideWorkspace_->setEnabled(ready);
    if(auto *identity=unbornGuidePage_->findChild<QPushButton*>("unbornGuideIdentity"))identity->setEnabled(ready&&localConfig_->isEnabled());
    if(auto *back=unbornGuidePage_->findChild<QPushButton*>("unbornGuideBack"))back->setEnabled(ready);
    auto *ignore=findChild<QPushButton*>("ordinaryIgnoreCreate");unbornGuideIgnore_->setEnabled(ready&&ignore&&ignore->isEnabled());
    unbornGuideIgnore_->setToolTip(unbornGuideIgnore_->isEnabled()?tr("进入现有独立忽略规则预检和确认；不自动写入。"):tr("当前平台或仓库状态尚不支持共享规则的受限首次创建。"));
    unbornGuideContext_->setText(observed?tr("仓库：%1\n初始分支：%2\n对象格式：%3\n打开时 HEAD：未出生（已核对空历史快照）").arg(visiblePath(qs(repo_.root())),visiblePath(qs(repo_.head_ref())),qs(repo_.object_format())):tr("当前没有已核对的空历史仓库。"));
    const bool staged=observed&&stagedList_.tree_id()==repo_.tree_id()&&stagedList_.head_oid().empty()&&stagedList_.snapshot_id().size()==64;
    if(!staged){unbornGuideRows_->setRowCount(0);unbornGuideShownSnapshot_.clear();unbornGuideSummary_->setText(active_&&active_->kind==Kind::Staged&&observed&&pages_->currentWidget()==unbornGuidePage_?tr("正在读取已授权索引快照…"):tr("尚未读取索引；未跟踪文件未查询。"));return;}
    unbornGuideSummary_->setText(tr("已观察索引快照：暂存 %1 项 · 未跟踪文件未查询。暂存不等于提交。").arg(stagedList_.files_size()));
    if(unbornGuideShownSnapshot_==stagedList_.snapshot_id())return;
    unbornGuideShownSnapshot_=stagedList_.snapshot_id();unbornGuideRows_->setRowCount(stagedList_.files_size());
    for(int i=0;i<stagedList_.files_size();++i){const auto &f=stagedList_.files(i);auto *path=new QTableWidgetItem(qs(f.display_path()));path->setData(Qt::UserRole,QByteArray(f.path_key().data(),static_cast<qsizetype>(f.path_key().size())));path->setToolTip(QStringLiteral("<qt>%1</qt>").arg(path->text().toHtmlEscaped()));unbornGuideRows_->setItem(i,0,path);unbornGuideRows_->setItem(i,1,new QTableWidgetItem(f.kind()==gitdock::v1::STAGED_ADDED?tr("新增（已暂存）"):f.kind()==gitdock::v1::STAGED_UNMERGED?tr("冲突（摘要）"):tr("其他索引变更"))); }
}
void MainWindow::prepareIndex() {
    if(!hasRepo_ || active_ || indexId_ || repo_.shallow()) return;
    const auto selectedScope=scope_->currentData().toString();
    QMessageBox prompt(QMessageBox::Question,tr("建立私有历史索引（预览）"),
        tr("仅在系统临时目录生成当前范围的索引，不写入原仓库。\n"
           "最多 100 万条可达提交、128 MiB 索引，至少 1.5 GiB 可用内存；构建期间可取消。"
           "\n内存采样不是操作系统硬配额。刷新仓库后须重新建立索引。是否继续？"),
        QMessageBox::Yes|QMessageBox::Cancel,this);
    prompt.setTextFormat(Qt::PlainText);prompt.setDefaultButton(QMessageBox::Cancel);
    if(prompt.exec()!=QMessageBox::Yes || !hasRepo_ || active_ || selectedScope!=scope_->currentData().toString()) return;
    gitdock::v1::Request r;auto *q=r.mutable_prepare_history_index();
    q->set_tree_id(repo_.tree_id());q->set_scope(utf8(selectedScope));
    queue({Kind::Index,std::move(r)});
}
void MainWindow::resetHistory() {
    setCommitFilesFocus(false);
    if(!hasRepo_)return;
    if(indexScope_!=scope_->currentData().toString()) {indexId_=0;indexScope_.clear();}
    {QSignalBlocker block(history_->selectionModel());model_.clear();}
    offset_=0;more_=true;listedDetailOid_.clear();clearDetail();
    QString msg=tr("正在加载历史快照（以打开时完整对象 ID 为准）…");
    if(!repo_.sequence().empty()) msg+=tr(" · 检测到未完成序列；P0 禁止写入。");
    historyBanner_->setText(msg);
    loadPage();
}
void MainWindow::loadPage() {
    if(!hasRepo_ || !more_ || offset_>=HistoryModel::Limit) return;
    gitdock::v1::Request r;auto *h=r.mutable_history();h->set_tree_id(repo_.tree_id());
    h->set_scope(utf8(scope_->currentData().toString()));h->set_offset(offset_);h->set_limit(200);h->set_index_id(indexId_);
    queue({Kind::History,std::move(r)});
}
void MainWindow::selectionChanged() { if(!hasRepo_) return;listedDetailOid_.clear();swap_=false;requestDetail(); }
void MainWindow::setCommitFilesFocus(bool focused) {
    if(!historyCenterViews_||!detailFileSection_||!detailToolPane_)return;
    if(focused&&(!hasRepo_||active_||detailOid_.isEmpty()||pages_->currentWidget()!=historyPage_))return;
    auto *target=focused?historyFilesCenter_:historyGraphCenter_;
    if(historyCenterViews_->currentWidget()==target)return;
    auto *old=detailFileSection_->parentWidget();
    if(old&&old->layout())old->layout()->removeWidget(detailFileSection_);
    if(focused){qobject_cast<QVBoxLayout*>(historyFilesCenter_->layout())->addWidget(detailFileSection_,1);}
    else {auto *layout=qobject_cast<QVBoxLayout*>(detailToolPane_->layout());layout->insertWidget(detailFileSectionIndex_,detailFileSection_,1);}
    detailFileSection_->show();detailMeta_->setVisible(!focused);detailFocusedMeta_->setVisible(focused);
    historyCenterViews_->setCurrentWidget(target);
    if(focused){if(auto *scroll=historyPage_->findChild<QScrollArea*>("commitDetailScroll"))scroll->verticalScrollBar()->setValue(0);files_->setFocus();}
}
void MainWindow::clearDetail() {
    clearPreview();
    if(pages_->currentWidget()==previewPage_) pages_->setCurrentWidget(historyPage_);
    detailOid_.clear();baseOid_.clear();detailTitle_->setText(tr("请选择提交"));detailMeta_->clear();if(detailFocusedMeta_){detailFocusedMeta_->clear();detailFocusedMeta_->setToolTip({});}
    detailDirection_->clear();detailDirection_->setToolTip({});detailMeta_->setToolTip({});detailFileCount_->setText(tr("变更文件"));detailStatBar_->hide();files_->setRowCount(0);
    QSignalBlocker block(parents_);parents_->clear();updateControls();
}
void MainWindow::requestDetail(const QString &base) {
    if(!hasRepo_) return;
    auto selected=history_->selectionModel()->selectedRows();
    std::sort(selected.begin(),selected.end(),[](const QModelIndex &a,const QModelIndex &b){return a.row()<b.row();});
    // Only identical, still-current in-flight reads can be coalesced.
    // In particular, a canceled A cannot satisfy a later A after A -> B -> A.
    auto submit=[&](const std::string &oid,const QString &compare,const QString &title){
        gitdock::v1::Request r;auto *d=r.mutable_detail();d->set_tree_id(repo_.tree_id());
        d->set_oid(oid);d->set_base_oid(utf8(compare));
        const auto same=[&](const Job &job){return job.kind==Kind::Detail&&job.request.generation()==generation_&&
            job.request.detail().SerializeAsString()==d->SerializeAsString();};
        if((pending_&&same(*pending_))||(!pending_&&active_&&!cancelSent_&&same(*active_)))return;
        clearDetail();detailTitle_->setText(title);detailMeta_->setText(tr("正在加载…"));
        queue({Kind::Detail,std::move(r)});
    };
    if(selected.isEmpty() && !listedDetailOid_.isEmpty()) {
        const QString target=listedDetailOid_;
        submit(utf8(target),base,tr("列表结果：%1").arg(target));return;
    }
    if(selected.isEmpty() || selected.size()>2) {
        pending_.reset();++generation_;cancelActive();clearDetail();
        if(selected.size()>2) detailTitle_->setText(tr("最多选择两个提交进行比较"));
        return;
    }
    const auto *target=model_.revision(selected[swap_ && selected.size()==2?1:0].row());
    const auto *other=selected.size()==2?model_.revision(selected[swap_?0:1].row()):nullptr;
    if(!target||(selected.size()==2&&!other)){
        pending_.reset();++generation_;cancelActive();clearDetail();return;
    }
    submit(target->oid(),other?qs(other->oid()):base,qs(target->subject()));
}
void MainWindow::showDetail(const gitdock::v1::CommitDetail &detail) {
    if(!detail.has_revision()) return;
    const auto &r=detail.revision();detailOid_=qs(r.oid());baseOid_=qs(detail.base_oid());
    detailTitle_->setText(qs(r.subject()));
    const auto fullMeta=tr("作者：%1\n时间：%2\n提交者：%3\n提交时间：%4\n对象：%5").arg(qs(r.author()),qs(r.authored_at()),qs(r.committer()),qs(r.committed_at()),detailOid_);
    const auto stamp=QDateTime::fromString(qs(r.authored_at()),Qt::ISODate);
    detailMeta_->setText(tr("作者：%1\n时间：%2\n提交：%3").arg(qs(r.author()),stamp.isValid()?stamp.toLocalTime().toString("yyyy-MM-dd HH:mm"):qs(r.authored_at()),detailOid_.left(12)));
    detailMeta_->setToolTip(QStringLiteral("<qt>%1</qt>").arg(fullMeta.toHtmlEscaped().replace("\n","<br>")));
    const auto fullDirection=tr("%1 → %2").arg(baseOid_.isEmpty()?tr("空树"):baseOid_,detailOid_);
    detailDirection_->setText(tr("%1 → %2").arg(baseOid_.isEmpty()?tr("空树"):baseOid_.left(12),detailOid_.left(12)));
    detailDirection_->setToolTip(QStringLiteral("<qt>%1</qt>").arg(fullDirection.toHtmlEscaped()));
    if(detailFocusedMeta_){detailFocusedMeta_->setPlainText(fullMeta+tr("\n比较基准：%1").arg(baseOid_.isEmpty()?tr("空树"):baseOid_));detailFocusedMeta_->setToolTip(QStringLiteral("<qt>%1</qt>").arg(detailFocusedMeta_->toPlainText().toHtmlEscaped().replace("\n","<br>")));}
    {QSignalBlocker block(parents_);parents_->clear();if(r.parents().empty()) parents_->addItem(tr("空树"),QString());
        for(const auto &p:r.parents()) {parents_->addItem(qs(p).left(12),qs(p));parents_->setItemData(parents_->count()-1,qs(p),Qt::ToolTipRole);}
        auto i=parents_->findData(baseOid_);if(i>=0) parents_->setCurrentIndex(i);else parents_->setCurrentIndex(-1);
    }
    files_->setRowCount(detail.files_size());
    quint64 adds=0,deletes=0;
    for(int i=0;i<detail.files_size();++i) {
        const auto &f=detail.files(i);adds+=f.added();deletes+=f.deleted();
        const auto a=!detail.stats_available()?QStringLiteral("—"):f.binary()?tr("二进制"):QString::number(static_cast<qulonglong>(f.added()));
        const auto d=(!detail.stats_available()||f.binary())?QStringLiteral("—"):QString::number(static_cast<qulonglong>(f.deleted()));
        auto *path=new QTableWidgetItem(qs(f.display_path()));path->setData(Qt::UserRole,QByteArray(f.path_key().data(),static_cast<qsizetype>(f.path_key().size())));path->setToolTip(QStringLiteral("<qt>%1</qt>").arg(qs(f.display_path()).toHtmlEscaped()));
        files_->setItem(i,0,path);auto *add=new QTableWidgetItem(a);add->setForeground(QColor("#087850"));files_->setItem(i,1,add);
        auto *del=new QTableWidgetItem(d);del->setForeground(QColor("#BD3443"));files_->setItem(i,2,del);
        const auto status=f.status()=="A"?tr("新增"):f.status()=="D"?tr("删除"):f.status()=="M"?tr("修改"):f.status()=="T"?tr("类型改变"):tr("未知");
        files_->setItem(i,3,new QTableWidgetItem(status));
    }
    if (detail.stats_available()) {
        detailFileCount_->setText(tr("变更文件  %1    +%2  −%3").arg(detail.files_size()).arg(adds).arg(deletes));
        const double total=double(adds)+double(deletes);
        if(total>0){detailStatBar_->setValue(int(double(adds)/total*1000.0));detailStatBar_->setToolTip(tr("新增 %1；删除 %2").arg(adds).arg(deletes));detailStatBar_->show();}else detailStatBar_->hide();
    }
    else {
        detailFileCount_->setText(tr("变更文件  %1 · 仅路径摘要").arg(detail.files_size()));
        detailDirection_->setText(detailDirection_->text()+QStringLiteral("\n")+qs(detail.notice()));
    }
    updateControls();
}
bool MainWindow::drafting() const {
    return previewStaged_ && draftMode_->isChecked();
}
void MainWindow::resetPreviewRows() {
    {QSignalBlocker block(draftReview_);draftReview_->setChecked(false);}
    QScopedValueRollback<bool> changing(previewRelayout_,true);
    previewModel_.clear(drafting());
    previewSnapshot_.clear();previewAnchor_.reset();previewOffset_=previewTotal_=0;
    previewMetadataChange_.reset();previewMetadataScope_.reset();previewMetadataPanel_->hide();previewOldMetadata_->clear();previewNewMetadata_->clear();previewView_->show();
    previewAnchorNotice_->clear();previewAnchorNotice_->hide();
    previewObjects_->clear();previewFileStats_->clear();previewFileStats_->hide();draftResult_->clear();
}
void MainWindow::clearPreview() {
    workspaceView_.reset();
    if(!previewFiles_)return;
    {QSignalBlocker block(previewFiles_);previewFiles_->clear();}
    {QSignalBlocker block(draftMode_);draftMode_->setChecked(false);}
    previewStaged_=false;previewStagedSnapshot_.clear();previewBack_->setText(tr("返回提交历史"));
    resetPreviewRows();previewPath_.clear();previewVersions_->clear();previewTitle_->clear();previewListSummary_->clear();previewListSummary_->hide();
    previewStatus_->setText(tr("请选择文件。"));
}
void MainWindow::leavePreview() {
    if(!previewPage_||pages_->currentWidget()!=previewPage_)return;
    const bool staged=previewStaged_;
    auto isPreview=[](Kind kind){return kind==Kind::Preview||kind==Kind::StagedPreview||
        kind==Kind::UnstageDraft||kind==Kind::UnstageRecheck||kind==Kind::ExternalDiffConfig||kind==Kind::PreviewOldObjectMetadata||kind==Kind::PreviewNewObjectMetadata;};
    if((active_&&isPreview(active_->kind))||(pending_&&isPreview(pending_->kind))) {
        pending_.reset();++generation_;cancelActive();
    }
    clearPreview();pages_->setCurrentWidget(staged?workspacePage_:historyPage_);updateControls();
}
void MainWindow::openFilePreview() {
    const int selected=files_->currentRow();
    if(!hasRepo_||detailOid_.isEmpty()||selected<0||!files_->item(selected,0))return;
    clearPreview();
    previewVersions_->setText(tr("原版本：%1\n新版本：%2").arg(baseOid_.isEmpty()?tr("空树"):baseOid_,detailOid_));
    previewListSummary_->setText(detailFileCount_->text());previewListSummary_->show();
    {QSignalBlocker block(previewFiles_);
        for(int i=0;i<files_->rowCount();++i){const auto *path=files_->item(i,0);if(!path)continue;
            const auto *a=files_->item(i,1),*d=files_->item(i,2),*state=files_->item(i,3);
            const QString added=a?a->text():QStringLiteral("—"),deleted=d?d->text():QStringLiteral("—");
            const auto stats=added==tr("二进制")?tr("%1 · 二进制（行数未知）").arg(state?state->text():tr("未知")):
                added==QStringLiteral("—")||deleted==QStringLiteral("—")?tr("%1 · 行数未知").arg(state?state->text():tr("未知")):
                tr("%1 · +%2 −%3").arg(state?state->text():tr("未知"),added,deleted);
            auto *item=new QListWidgetItem(path->text()+"\n"+stats);item->setData(Qt::UserRole,path->data(Qt::UserRole));
            item->setData(Qt::UserRole+1,path->text());item->setData(Qt::UserRole+2,stats);
            item->setData(Qt::AccessibleTextRole,path->text()+"；"+stats);item->setToolTip(QStringLiteral("<qt>%1<br>%2</qt>").arg(path->text().toHtmlEscaped(),stats.toHtmlEscaped()));previewFiles_->addItem(item);}
        previewFiles_->setCurrentRow(selected);
    }
    pages_->setCurrentWidget(previewPage_);selectPreviewFile();
}
void MainWindow::openStagedPreview() {
    const int selected=stagedFiles_->currentRow();
    if(!hasRepo_||repo_.bare()||active_||pages_->currentWidget()!=workspacePage_||
       stagedList_.tree_id()!=repo_.tree_id()||stagedList_.head_oid()!=repo_.head_oid()||
       stagedList_.snapshot_id().size()!=64||selected<0||stagedFiles_->isRowHidden(selected)||
       !stagedFiles_->item(selected,0))return;
    clearPreview();
    previewStaged_=true;previewStagedSnapshot_=stagedList_.snapshot_id();
    previewBack_->setText(tr("返回工作区"));
    {QSignalBlocker block(previewFiles_);
        int previewRow = -1;
        for(int i=0;i<stagedFiles_->rowCount();++i){
            const auto *path=stagedFiles_->item(i,0);
            if (!path || stagedFiles_->isRowHidden(i)) continue;
            if (i == selected) previewRow = previewFiles_->count();
            auto *item=new QListWidgetItem(path->text());item->setData(Qt::UserRole,path->data(Qt::UserRole));
            previewFiles_->addItem(item);
        }
        previewFiles_->setCurrentRow(previewRow);
    }
    pages_->setCurrentWidget(previewPage_);
    previewBack_->setFocus();
    selectPreviewFile();
}
void MainWindow::selectPreviewFile() {
    if(!hasRepo_||pages_->currentWidget()!=previewPage_)return;
    const auto *item=previewFiles_->currentItem();
    resetPreviewRows();
    if(!item) {
        previewPath_.clear();previewTitle_->clear();
        previewStatus_->setText(tr("请选择文件。"));
        pending_.reset();++generation_;cancelActive();updateControls();return;
    }
    if(previewStaged_) {
        const auto head=repo_.head_oid().empty()?tr("空树（尚无提交）"):qs(repo_.head_oid());
        previewVersions_->setText(drafting()
            ? tr("索引 → HEAD（%1）\n勾选或按空格选择变更行。核对草稿不会写入索引或工作区。").arg(head)
            : tr("原版本：%1\n新版本：已暂存索引（只读快照，每页重新核对）").arg(head));
    }
    previewPath_=item->data(Qt::UserRole).toByteArray();previewTitle_->setText(item->data(Qt::UserRole+1).isValid()?item->data(Qt::UserRole+1).toString():item->text());previewObjects_->clear();
    previewFileStats_->setText(item->data(Qt::UserRole+2).toString());previewFileStats_->setVisible(!previewFileStats_->text().isEmpty());
    loadPreviewPage();updateControls();
}
void MainWindow::retryPreview() {
    if(active_) return;
    if(!previewModel_.draftSuspended()) {selectPreviewFile();return;}
    if(!currentDraft()) return;
    gitdock::v1::Request r;
    auto *q=r.mutable_unstage_recheck();
    q->set_tree_id(repo_.tree_id());
    q->set_staged_snapshot_id(previewStagedSnapshot_);
    q->set_path_key(previewPath_.toStdString());
    q->set_previous_snapshot_id(previewSnapshot_);
    q->set_shown(previewOffset_);
    q->set_total(previewTotal_);
    previewStatus_->setText(tr("正在重新检查索引、HEAD 和原始差异…"));
    queue({Kind::UnstageRecheck,std::move(r)});
}
void MainWindow::showDraftRecheck(const gitdock::v1::UnstageRechecked &result,
                                  const gitdock::v1::UnstageRecheckQuery &query) {
    if(!currentDraft() || !result.has_previous() || result.previous().SerializeAsString()!=query.SerializeAsString() ||
       query.staged_snapshot_id()!=previewStagedSnapshot_ || query.previous_snapshot_id()!=previewSnapshot_ ||
       query.shown()!=previewOffset_ || query.total()!=previewTotal_ || !previewModel_.resumeDraft(result)) {
        offline(tr("索引重查响应与原差异不一致，请重新打开仓库。"));return;
    }
    previewSnapshot_=result.snapshot_id();
    draftResult_->clear();
    previewStatus_->setText(tr("原差异未变，已恢复 %1 / %2 条变更行。请复核选区后再点击「核对草稿」。")
                            .arg(previewOffset_).arg(previewTotal_));
    setStatus(tr("选区已恢复，草稿尚未核对。"));
}
void MainWindow::loadPreviewPage() {
    if(!hasRepo_||pages_->currentWidget()!=previewPage_||previewPath_.isEmpty()||previewModel_.draftSuspended()||
        (previewOffset_>0&&(previewSnapshot_.empty()||previewOffset_>=previewTotal_)))return;
    const std::string path(previewPath_.constData(),static_cast<size_t>(previewPath_.size()));
    gitdock::v1::Request r;
    if(previewStaged_) {
        if(previewStagedSnapshot_.size()!=64||stagedList_.snapshot_id()!=previewStagedSnapshot_||
           stagedList_.tree_id()!=repo_.tree_id()||stagedList_.head_oid()!=repo_.head_oid()){
            previewStatus_->setText(tr("暂存快照已失效，请返回工作区刷新。"));return;
        }
        previewStatus_->setText(tr("正在重新核对 HEAD 与暂存索引快照…"));
        draftResult_->clear();
        auto *q=drafting()?r.mutable_unstage_preview():r.mutable_staged_preview();
        q->set_tree_id(repo_.tree_id());
        q->set_staged_snapshot_id(previewStagedSnapshot_);q->set_path_key(path);
        q->set_offset(previewOffset_);q->set_limit(200);q->set_snapshot_id(previewSnapshot_);
        queue({Kind::StagedPreview,std::move(r)});
    }else{
        if(detailOid_.isEmpty())return;
        previewStatus_->setText(tr("正在读取不可变提交对象…"));
        auto *q=r.mutable_file_preview();q->set_tree_id(repo_.tree_id());
        q->set_oid(utf8(detailOid_));q->set_base_oid(utf8(baseOid_));q->set_path_key(path);
        q->set_offset(previewOffset_);q->set_limit(200);q->set_snapshot_id(previewSnapshot_);
        queue({Kind::Preview,std::move(r)});
    }
}
void MainWindow::restorePreviewPosition(const std::optional<FilePreviewModel::Anchor> &top) {
    QScopedValueRollback<bool> changing(previewRelayout_,true);
    if(top){const auto idx=previewModel_.locate(*top);if(idx.isValid())previewView_->scrollTo(idx,QAbstractItemView::PositionAtTop);}
    previewAnchorNotice_->hide();
    if(previewAnchor_){
        const auto idx=previewModel_.locate(*previewAnchor_);
        if(idx.isValid()){previewView_->setCurrentIndex(idx);previewView_->scrollTo(idx,QAbstractItemView::EnsureVisible);}
        else{
            previewView_->setCurrentIndex(QModelIndex{});previewView_->clearSelection();
            previewAnchorNotice_->setText(tr("原选中行在当前显示过滤中不可见；取消过滤后可恢复定位。"));
            previewAnchorNotice_->setVisible(previewModel_.loaded()>0);
        }
    }
}
void MainWindow::layoutPreview() {
    if(!previewView_)return;
    const auto top=previewModel_.anchor(previewView_->indexAt(QPoint(10,2)));
    if(!previewAnchor_)if(auto anchor=previewModel_.anchor(previewView_->currentIndex()))previewAnchor_=anchor;
    QScopedValueRollback<bool> changing(previewRelayout_,true);
    previewModel_.setLayout(previewMode_->currentData().toBool(),previewHideWhitespace_->isChecked(),
                            draftReview_->isChecked());
    auto *hh=previewView_->horizontalHeader();hh->setSectionResizeMode(QHeaderView::Interactive);
    if(previewModel_.split()) {
        hh->setSectionResizeMode(1,QHeaderView::Stretch);hh->setSectionResizeMode(3,QHeaderView::Stretch);
        previewView_->setColumnWidth(0,64);previewView_->setColumnWidth(2,64);
    } else {hh->setSectionResizeMode(2,QHeaderView::Stretch);previewView_->setColumnWidth(0,64);previewView_->setColumnWidth(1,64);}
    restorePreviewPosition(top);
    updateDraftControls();
}
void MainWindow::showStagedPreview(const gitdock::v1::StagedPreview &preview) {
    if(!previewStaged_||previewStagedSnapshot_.size()!=64||
        preview.staged_snapshot_id()!=previewStagedSnapshot_||stagedList_.snapshot_id()!=previewStagedSnapshot_||
        !preview.has_page()||preview.page().cached_page()||!preview.page().has_change()){
        offline(tr("暂存差异响应与当前快照不一致，请重新打开仓库。"));return;
    }
    const auto &change=preview.page().change();
    const auto &files=stagedList_.files();
    const auto it=std::find_if(files.begin(),files.end(),[&](const auto &f){return f.path_key()==change.path_key();});
    const bool reverse=drafting();
    auto kind=change.kind();
    if(reverse && kind==gitdock::v1::STAGED_ADDED) kind=gitdock::v1::STAGED_DELETED;
    else if(reverse && kind==gitdock::v1::STAGED_DELETED) kind=gitdock::v1::STAGED_ADDED;
    if(it==files.end() || it->kind()!=kind ||
       it->old_mode()!=(reverse?change.new_mode():change.old_mode()) ||
       it->new_mode()!=(reverse?change.old_mode():change.new_mode()) ||
       it->old_oid()!=(reverse?change.new_oid():change.old_oid()) ||
       it->new_oid()!=(reverse?change.old_oid():change.new_oid())){
        offline(tr("暂存差异对象与摘要不一致，请重新打开仓库。"));return;
    }
    showPreview(preview.page());
}
void MainWindow::showPreview(const gitdock::v1::FilePreview &page) {
    const std::string path(previewPath_.constData(),static_cast<size_t>(previewPath_.size()));
    const bool versions=drafting()?(page.base_oid().empty()&&page.oid()==repo_.head_oid()):
        previewStaged_?(page.oid().empty()&&page.base_oid()==repo_.head_oid()):
        (page.oid()==utf8(detailOid_)&&page.base_oid()==utf8(baseOid_));
    if(pages_->currentWidget()!=previewPage_||page.tree_id()!=repo_.tree_id()||!versions||
       !page.has_change()||page.change().path_key()!=path||
       page.snapshot_id().size()!=64||page.offset()!=previewOffset_||
       (!previewSnapshot_.empty()&&previewSnapshot_!=page.snapshot_id())) {
        offline(tr("差异响应与当前选择不一致，请重新打开仓库。"));return;
    }
    const auto &change=page.change();
    auto mode=[](quint32 value){return value?QString::number(value,8):QStringLiteral("—");};
    auto object=[](quint32 value,const std::string &oid){return value?qs(oid):QObject::tr("不存在");};
    previewObjects_->setText(tr("原对象：%1 · %2\n新对象：%3 · %4").arg(object(change.old_mode(),change.old_oid()),mode(change.old_mode()),
                          object(change.new_mode(),change.new_oid()),mode(change.new_mode())));
    if(page.metadata_only()) {
        if(page.offset()!=0||page.lines_size()!=0||page.total_edits()!=0||page.next_offset()!=0||page.notice().empty()){
            offline(tr("元数据摘要格式无效，请重新打开仓库。"));return;}
        previewStatus_->setText(qs(page.notice()));previewSnapshot_.clear();previewOffset_=previewTotal_=0;
        if(!previewStaged_){
            previewMetadataChange_=change;gitdock::v1::PreviewObjectScope scope;scope.set_snapshot_id(page.snapshot_id());scope.set_target_oid(page.oid());scope.set_base_oid(page.base_oid());scope.set_path_key(change.path_key());previewMetadataScope_=std::move(scope);
            previewView_->hide();previewMetadataPanel_->show();
            previewOldMetadata_->setText(previewObjectMetadataAvailable(false)?tr("对象大小尚未核验"):tr("没有可按需核对的普通原对象"));
            previewNewMetadata_->setText(previewObjectMetadataAvailable(true)?tr("对象大小尚未核验"):tr("没有可按需核对的普通新对象"));
        }
        setStatus(tr("已读取文件元数据"));return;
    }
    const auto top=previewModel_.anchor(previewView_->indexAt(QPoint(10,2)));
    if(!previewAnchor_)if(auto anchor=previewModel_.anchor(previewView_->currentIndex()))previewAnchor_=anchor;
    QScopedValueRollback<bool> changing(previewRelayout_,true);
    if(!previewModel_.append(page)){offline(tr("差异分页不一致，请重新打开仓库。"));return;}
    previewSnapshot_=page.snapshot_id();previewOffset_=page.next_offset();previewTotal_=page.total_edits();
    previewStatus_->setText(tr("已读取 %1 / %2 条变更行 · 只显示变更行，不含未变上下文；长行及敏感内容受限。")
        .arg(previewOffset_).arg(previewTotal_));
    restorePreviewPosition(top);setStatus(tr("已读取只读文件差异"));
}
bool MainWindow::previewObjectMetadataAvailable(bool newer) const {
    if(!previewMetadataChange_||!previewMetadataScope_||previewStaged_||!hasRepo_||pages_->currentWidget()!=previewPage_||detailOid_.isEmpty()||
       previewMetadataChange_->path_key()!=previewPath_.toStdString()||previewMetadataScope_->path_key()!=previewPath_.toStdString()||
       previewMetadataScope_->target_oid()!=utf8(detailOid_)||previewMetadataScope_->base_oid()!=utf8(baseOid_)||
       previewMetadataScope_->snapshot_id().size()!=64)return false;
    const auto &c=*previewMetadataChange_;const auto mode=newer?c.new_mode():c.old_mode();const auto &oid=newer?c.new_oid():c.old_oid();
    const auto width=repo_.object_format()=="sha256"?64u:40u;
    return (mode==0100644||mode==0100755)&&oid.size()==width&&oid.find_first_not_of("0123456789abcdef")==std::string::npos&&oid.find_first_not_of('0')!=std::string::npos;
}
void MainWindow::requestPreviewObjectMetadata(bool newer){
    if(active_||!previewObjectMetadataAvailable(newer))return;
    const auto &c=*previewMetadataChange_;const auto &oid=newer?c.new_oid():c.old_oid();
    (newer?previewNewMetadata_:previewOldMetadata_)->setText(tr("正在按需核对实际类型和对象大小（不加载正文）…"));
    gitdock::v1::Request r;auto *q=r.mutable_object_metadata();q->set_tree_id(repo_.tree_id());q->set_oid(oid);*q->mutable_preview()=*previewMetadataScope_;q->mutable_preview()->set_newer(newer);
    queue({newer?Kind::PreviewNewObjectMetadata:Kind::PreviewOldObjectMetadata,std::move(r)});
}
void MainWindow::showPreviewObjectMetadata(const gitdock::v1::ObjectMetadata &m,bool newer){
    if(!previewObjectMetadataAvailable(newer))return;
    const auto &c=*previewMetadataChange_;const auto &oid=newer?c.new_oid():c.old_oid();
    auto scope=*previewMetadataScope_;scope.set_newer(newer);
    if(m.tree_id()!=repo_.tree_id()||m.oid()!=oid||m.object_type()!="blob"||!m.has_preview()||m.preview().SerializeAsString()!=scope.SerializeAsString()){offline(tr("所选差异对象元数据与请求不一致"));return;}
    (newer?previewNewMetadata_:previewOldMetadata_)->setText(tr("blob · %1 字节（实际未压缩大小）\n完整对象：%2\n正文未加载。").arg(qulonglong(m.size())).arg(qs(m.oid())));
    setStatus(tr("已按需核对对象元数据；未读取正文。"));
}
void MainWindow::updateDraftControls() {
    const bool available=previewStaged_ && previewStagedSnapshot_.size()==64 &&
        stagedList_.snapshot_id()==previewStagedSnapshot_;
    const bool verifying=active_ && active_->kind==Kind::UnstageDraft;
    const bool suspended=previewModel_.draftSuspended();
    const bool reviewing=drafting() && draftReview_->isChecked();
    draftMode_->setVisible(previewStaged_);
    draftMode_->setEnabled(available);
    previewView_->setEnabled(!verifying);
    previewView_->setAccessibleName(suspended?tr("索引待重新检查，选区只读"):reviewing?tr("草稿已选行，只读"):
        drafting()?tr("取消暂存草稿，空格勾选变更行"):tr("只读差异内容"));
    previewHideWhitespace_->setEnabled(!reviewing);
    const bool visible=drafting() && available && previewModel_.loaded()>0;
    draftCount_->setVisible(visible);
    draftReview_->setVisible(visible);
    draftHunk_->setVisible(visible && !reviewing);
    draftClear_->setVisible(visible);
    draftVerify_->setVisible(visible);
    draftResult_->setVisible(visible && !draftResult_->text().isEmpty());
    const auto counts=previewModel_.selection();
    const int selected=counts.removed+counts.restored;
    const auto h=previewModel_.hunkSelection(previewView_->currentIndex());
    draftHunk_->setEnabled(visible && h && h->complete && !verifying);
    draftHunk_->setText(!h ? tr("选择本块") : !h->complete ? tr("本块未读完") :
        h->checked==h->end-h->first ? tr("取消本块选择") : tr("选择本块（%1 行）").arg(h->end-h->first));
    draftHunk_->setToolTip(h && !h->complete ? tr("请加载下一批，读完整个变更块后再选择。") :
        tr("先定位一行，再选择此变更块中的全部移除行和恢复行。"));
    draftReview_->setEnabled(visible && selected);
    draftClear_->setEnabled(visible && selected && !verifying && !suspended);
    draftVerify_->setEnabled(visible && selected && !active_ && !suspended && !previewSnapshot_.empty());
    QString text=tr("已选 %1 行 · 移除 %2 · 恢复 %3").arg(selected).arg(counts.removed).arg(counts.restored);
    if(counts.hidden) text+=tr(" · 含隐藏行 %1").arg(counts.hidden);
    if(counts.limited) text+=tr(" · 显示受限 %1").arg(counts.limited);
    draftCount_->setText(text);
}
bool MainWindow::currentDraft() const {
    const auto *item=previewFiles_->currentItem();
    return drafting() && hasRepo_ && pages_->currentWidget()==previewPage_ &&
        item && item->data(Qt::UserRole).toByteArray()==previewPath_ &&
        previewStagedSnapshot_.size()==64 && previewStagedSnapshot_==stagedList_.snapshot_id() &&
        previewSnapshot_.size()==64 && stagedList_.tree_id()==repo_.tree_id() &&
        stagedList_.head_oid()==repo_.head_oid();
}
bool MainWindow::fillDraft(gitdock::v1::UnstageDraftQuery &q) const {
    if(!currentDraft()) return false;
    q.set_tree_id(repo_.tree_id());
    q.set_staged_snapshot_id(previewStagedSnapshot_);
    q.set_path_key(previewPath_.toStdString());
    q.set_snapshot_id(previewSnapshot_);
    return previewModel_.fillDraft(q);
}
void MainWindow::verifyDraft() {
    gitdock::v1::Request r;
    if(active_ || !fillDraft(*r.mutable_unstage_draft())) return;
    draftResult_->setText(tr("正在重新核对 HEAD、索引和选区…"));
    queue({Kind::UnstageDraft,std::move(r)});
}
void MainWindow::showDraft(const gitdock::v1::UnstageDraft &draft) {
    gitdock::v1::UnstageDraftQuery current;
    if(!draft.has_selection() || !fillDraft(current) ||
       draft.selection().SerializeAsString()!=current.SerializeAsString()) {
        offline(tr("草稿响应与当前选区不一致，请重新打开仓库。"));return;
    }
    const auto &files=stagedList_.files();
    const auto file=std::find_if(files.begin(),files.end(),[&](const auto &f){return f.path_key()==current.path_key();});
    const auto &oid=draft.result_oid();
    const bool all=static_cast<quint32>(current.selected_size())==previewTotal_;
    const auto mode=draft.result_mode();
    const bool regular=(mode==0100644 || mode==0100755) &&
        oid.size()==(repo_.object_format()=="sha256"?64u:40u) &&
        oid.find_first_not_of("0123456789abcdef")==std::string::npos &&
        oid.find_first_not_of('0')!=std::string::npos &&
        draft.result_bytes()<=4*1024*1024 && draft.result_lines()<=100000 &&
        draft.result_lines()<=draft.result_bytes() && (draft.result_lines()==0)==(draft.result_bytes()==0);
    const bool missing=!mode && oid.empty() && !draft.result_bytes() && !draft.result_lines();
    if(file==files.end() || (!missing && !regular) ||
       mode!=(all || !file->new_mode()?file->old_mode():file->new_mode()) ||
       (all && mode && oid!=file->old_oid()) || (mode && oid==file->new_oid())) {
        offline(tr("草稿结果与当前文件不一致，请重新打开仓库。"));return;
    }
    draftResult_->setText(missing
        ? tr("草稿已核对 · 预计从索引移除此文件。索引和工作区均未改动。")
        : tr("草稿已核对 · 预计索引内容为 %1 行，%2 字节 · 未写入\n对象 %3")
            .arg(draft.result_lines()).arg(draft.result_bytes()).arg(qs(oid)));
    setStatus(tr("已核对取消暂存草稿，索引和工作区均未改动"));
}
void MainWindow::filterStagedFiles() {
    const QString needle = stagedFilter_->text();
    const QSignalBlocker blocker(stagedFiles_);
    const int selected = stagedFiles_->currentRow();
    const int total = stagedFiles_->rowCount();
    int visible = 0;
    for (int row = 0; row < total; ++row) {
        const auto *path = stagedFiles_->item(row, 0);
        const bool matches = path && path->text().contains(needle, Qt::CaseInsensitive);
        stagedFiles_->setRowHidden(row, !matches);
        visible += matches;
    }
    if (selected >= 0 && stagedFiles_->isRowHidden(selected)) {
        stagedFiles_->clearSelection();
        stagedFiles_->setCurrentCell(-1, -1);
    }
    if (total || !stagedList_.snapshot_id().empty()) {
        stagedCount_->setText(needle.isEmpty() ? tr("已暂存变更  %1").arg(total)
                                             : tr("匹配 %1 / %2 个暂存文件").arg(visible).arg(total));
    }
    updateControls();
}

void MainWindow::clearStaged() {
    workspaceView_.reset();
    if(!stagedFiles_) return;
    stagedList_.Clear();{QSignalBlocker block(stagedFiles_);stagedFiles_->setRowCount(0);}
    stagedCount_->setText(tr("已暂存变更"));
    stagedBanner_->setText(tr("尚未读取暂存区。"));
}
void MainWindow::loadStaged() {
    if(!hasRepo_ || repo_.bare()) return;
    clearStaged();
    stagedBanner_->setText(tr("正在读取 HEAD 与索引的差异…"));
    gitdock::v1::Request r;r.mutable_staged()->set_tree_id(repo_.tree_id());
    queue({Kind::Staged,std::move(r)});
}
void MainWindow::showStaged(const gitdock::v1::StagedList &list) {
    for(const auto &f:list.files()){
        if(f.path_key().empty()||f.path_key().size()>4096||f.path_key().find('\0')!=std::string::npos){
            offline(tr("暂存文件路径标识无效，请重新打开仓库。"));return;
        }
    }
    stagedList_=list;
    QSignalBlocker block(stagedFiles_);stagedFiles_->setRowCount(list.files_size());
    for(int i=0;i<list.files_size();++i) {
        const auto &f=list.files(i);
        QString status;
        switch(f.kind()) {
        case gitdock::v1::STAGED_ADDED: status=tr("新增");break;
        case gitdock::v1::STAGED_MODIFIED: status=tr("修改");break;
        case gitdock::v1::STAGED_DELETED: status=tr("删除");break;
        case gitdock::v1::STAGED_TYPE_CHANGED: status=tr("类型变化");break;
        case gitdock::v1::STAGED_UNMERGED: status=tr("冲突（摘要）");break;
        default: status=tr("未知");break;
        }
        auto mode=[](quint32 v){return v==0?QStringLiteral("—"):QString::number(v,8);};
        const QString modes=mode(f.old_mode())+QStringLiteral(" → ")+mode(f.new_mode());
        auto *path=new QTableWidgetItem(qs(f.display_path()));
        path->setData(Qt::UserRole,QByteArray(f.path_key().data(),static_cast<qsizetype>(f.path_key().size())));
        path->setToolTip(QStringLiteral("<qt>%1</qt>").arg(qs(f.display_path()).toHtmlEscaped()));
        stagedFiles_->setItem(i,0,path);
        stagedFiles_->setItem(i,1,new QTableWidgetItem(status));
        stagedFiles_->setItem(i,2,new QTableWidgetItem(modes));
    }
    filterStagedFiles();
    const QString msg=list.files_size()==0?tr("当前 HEAD 与索引无差异。未暂存状态未读取。"):
        tr("已读取 %1 项索引差异（只读快照）。").arg(list.files_size());
    stagedBanner_->setText(msg);setStatus(msg);updateControls();
}
void MainWindow::reviewCommit(bool amend) {
    if(!hasRepo_||active_||repo_.bare()||pages_->currentWidget()!=workspacePage_||
        stagedList_.tree_id()!=repo_.tree_id()||stagedList_.head_oid()!=repo_.head_oid()||
        stagedList_.snapshot_id().size()!=64)return;
    if(amend&&repo_.head_oid().empty())return;
    const auto snapshot=stagedList_.snapshot_id();const auto tree=repo_.tree_id();const auto head=repo_.head_oid();
    bool ok=false;
    const auto message=QInputDialog::getMultiLineText(this,amend?tr("修订 HEAD 说明草稿（只读）"):tr("提交说明草稿（只读）"),
        amend?tr("拟替换 HEAD：%1。输入完整新说明；使用固定暂存区（无暂存变更时仅拟改说明）。真实修订将改写历史，可能影响已共享提交。此处只做复核。").arg(qs(head)):
        tr("输入拟提交的说明。此步骤只重新核对暂存快照、可能敏感的文件名和有限文本标记，不执行提交、钩子或签名。"),amend?QString():commitMessageDraft_,&ok);
    if(!ok||!hasRepo_||active_||pages_->currentWidget()!=workspacePage_||
        tree!=repo_.tree_id()||head!=repo_.head_oid()||snapshot!=stagedList_.snapshot_id())return;
    if(!amend)commitMessageDraft_=message;
    if(message.trimmed().isEmpty()||utf8(message).size()>4096){setStatus(tr("提交说明不能为空且不得超过 4096 UTF-8 字节。"));return;}
    if(amend){gitdock::v1::Request r;auto *q=r.mutable_amend_draft();q->set_tree_id(tree);q->set_head_oid(head);
        q->set_staged_snapshot_id(snapshot);q->set_message(utf8(message));queue({Kind::AmendDraft,std::move(r)});return;}
    gitdock::v1::Request r;auto *q=r.mutable_commit_review();q->set_tree_id(tree);
    q->set_staged_snapshot_id(snapshot);q->set_message(utf8(message));
    queue({Kind::CommitReview,std::move(r)});
}
void MainWindow::showCommitReview(const gitdock::v1::CommitReview &review,bool amend,const QString &amendMessage) {
    if((amend&&review.first_commit())||review.tree_id()!=repo_.tree_id()||review.staged_snapshot_id()!=stagedList_.snapshot_id()||
        review.head_oid()!=repo_.head_oid()||review.first_commit()!=repo_.head_oid().empty()||
        review.file_count()!=static_cast<uint32_t>(stagedList_.files_size())||review.issues_size()>4003||
        review.content_scanned()>review.file_count()||review.content_unchecked()>review.file_count()||
        review.content_scanned()+review.content_unchecked()>review.file_count()||
        review.draft_digest().size()!=64||review.draft_digest().find_first_not_of("0123456789abcdef")!=std::string::npos) {
        offline(tr("提交草稿复核响应不一致，请重新打开仓库。"));return;
    }
    uint32_t candidates=0,uncheckedHints=0,sensitiveHints=0;
    for(const auto &f:stagedList_.files())if(f.new_mode()!=0||f.kind()==gitdock::v1::STAGED_UNMERGED)++candidates;
    if(review.content_scanned()+review.content_unchecked()!=candidates){offline(tr("内容抽查计数不一致，请重新打开仓库。"));return;}
    QStringList hints;QSet<quint64> seen;
    for(const auto &issue:review.issues()) {
        const uint32_t row=issue.file_index();const auto kind=issue.kind();
        const bool global=kind==gitdock::v1::COMMIT_REVIEW_EMPTY||kind==gitdock::v1::COMMIT_REVIEW_SEQUENCE||kind==gitdock::v1::COMMIT_REVIEW_SENSITIVE_MESSAGE;
        const quint64 key=(static_cast<quint64>(row)<<32)|static_cast<quint32>(kind);
        if((global&&row!=0)||(!global&&(row==0||row>review.file_count()))||seen.contains(key)){
            offline(tr("提交草稿复核项目不一致，请重新打开仓库。"));return;
        }
        seen.insert(key);QString hint;
        switch(kind){
        case gitdock::v1::COMMIT_REVIEW_EMPTY:hint=amend?tr("没有已暂存变更；仅拟修改说明。"):tr("没有已暂存的变更。");break;
        case gitdock::v1::COMMIT_REVIEW_SEQUENCE:hint=tr("检测到未结束的 Git 操作序列，需先核实实际状态。");break;
        case gitdock::v1::COMMIT_REVIEW_CONFLICT:hint=tr("索引冲突：");break;
        case gitdock::v1::COMMIT_REVIEW_SPECIAL_MODE:hint=tr("符号链接、子模块或特殊模式：");break;
        case gitdock::v1::COMMIT_REVIEW_SENSITIVE_NAME:hint=tr("可能敏感的文件名，请人工复查：");break;
        case gitdock::v1::COMMIT_REVIEW_SENSITIVE_CONTENT:++sensitiveHints;hint=tr("暂存文本中发现可能敏感的标记，请人工复查：");break;
        case gitdock::v1::COMMIT_REVIEW_CONTENT_UNCHECKED:++uncheckedHints;hint=tr("内容未检查（类型、大小、不可读或预算限制）：");break;
        case gitdock::v1::COMMIT_REVIEW_SENSITIVE_MESSAGE:hint=tr("提交说明草稿存在可能敏感的标记，请人工复查。");break;
        default:offline(tr("未识别的提交草稿复核项目，请重新打开仓库。"));return;
        }
        if(row)hint+=qs(stagedList_.files(static_cast<int>(row-1)).display_path());
        if(issue.sensitive_line_hints_size()>64||((issue.sensitive_line_hints_size()||issue.more_line_hints())&&kind!=gitdock::v1::COMMIT_REVIEW_SENSITIVE_CONTENT)){
            offline(tr("提交复核敏感行标识无效。"));return;}
        QStringList locations;uint32_t previousLine=0;
        for(auto n:issue.sensitive_line_hints()){if(n<=previousLine||n>131072){offline(tr("提交复核敏感行标识无效。"));return;}previousLine=n;locations.append(QString::number(n));}
        if(!locations.isEmpty())hint+=tr(" · 第 %1 行%2（原值已隐藏；请返回暂存差异复核）").arg(locations.join(", "),issue.more_line_hints()?tr(" 等"):QString{});
        hints.append(hint);
    }
    if(uncheckedHints!=review.content_unchecked()||sensitiveHints>review.content_scanned()){
        offline(tr("内容抽查提示不一致，请重新打开仓库。"));return;
    }
    QString configHint;
    switch(review.local_identity()){
    case gitdock::v1::LOCAL_IDENTITY_BOTH_SET:configHint=tr("仓库直接配置：姓名、邮箱均有单个非空值。");break;
    case gitdock::v1::LOCAL_IDENTITY_MISSING:configHint=tr("仓库直接配置：姓名或邮箱未设置（可能由其他配置提供）。");break;
    case gitdock::v1::LOCAL_IDENTITY_AMBIGUOUS:configHint=tr("仓库直接配置：姓名或邮箱重复、无效或不明确。");break;
    default:offline(tr("未识别的本地身份提示，请重新打开仓库。"));return;
    }
    switch(review.local_signing()){
    case gitdock::v1::LOCAL_SIGNING_NOT_SET:configHint+=tr("\n直接签名配置未设置。");break;
    case gitdock::v1::LOCAL_SIGNING_ENABLED:configHint+=tr("\n直接签名配置已开启；未执行签名验证。");break;
    case gitdock::v1::LOCAL_SIGNING_DISABLED:configHint+=tr("\n直接签名配置已关闭（不代表有效策略）。");break;
    case gitdock::v1::LOCAL_SIGNING_AMBIGUOUS:configHint+=tr("\n直接签名配置不明确。");break;
    default:offline(tr("未识别的本地签名提示，请重新打开仓库。"));return;
    }
    configHint+=review.local_hooks_path_set()?tr("\n仓库设置了自定义钩子路径；未访问、未运行钩子。"):tr("\n未设置直接钩子路径，不代表不存在默认钩子。");
    if(review.local_include_or_worktree_config())configHint+=tr("\n检测到包含文件或工作树配置设置，未读取其内容。");
    configHint+=tr("\n未解析全局、系统、包含文件和工作树专用配置，以上不是实际提交身份或策略证明。");
    QDialog dialog(this);dialog.setWindowTitle(amend?tr("修订 HEAD 草稿复核（只读）"):(review.first_commit()?tr("首次提交前复核（只读）"):tr("提交前复核（只读）")));
    dialog.resize(790,600);auto *layout=column(&dialog,20);
    layout->addWidget(label(tr("当前已重新核对 %1 项暂存变更；草稿仅保留于本次会话。\n这是复核记录，不是写入许可。不会生成提交、修改索引或工作树。").arg(review.file_count())));
    if(amend)layout->addWidget(label(tr("拟修订 HEAD：%1\n草稿摘要：%2\n真实修订会改变提交标识，并可能影响共享历史、签名及后继提交；未检查远端传播、未确认写入。").arg(qs(review.head_oid()),qs(review.draft_digest()))));
    auto *list=new QListWidget(&dialog);list->setAccessibleName(tr("提交复核提示"));
    if(hints.isEmpty())list->addItem(tr("未发现上述元数据提示。这不代表内容安全或可以提交。"));
    else list->addItems(hints);
    layout->addWidget(list,1);
    layout->addWidget(label(configHint));
    layout->addWidget(label(tr("抽查 %1 个小文本，%2 个新内容未检查。最多尝试 32 个文件、单个 128 KiB、合计 1 MiB；仅识别少量常见标记，不能证明内容安全。有效提交者身份、钩子、签名、完整索引及真实写入门禁仍未核对。").arg(review.content_scanned()).arg(review.content_unchecked())));
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);
    connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    bool ordinary=false,multiOrdinary=false,bornOrdinary=false,amendOrdinary=false;
    if(amend&&repo_.head_ref()=="refs/heads/main"&&!repo_.head_oid().empty()){
        auto *further=buttons->addButton(tr("进一步复核仅修订 HEAD 说明（保留暂存区）"),QDialogButtonBox::ActionRole);
        connect(further,&QPushButton::clicked,&dialog,[&]{amendOrdinary=true;dialog.accept();});
    }
    if(!amend&&review.first_commit()&&stagedList_.files_size()==1&&
        (stagedList_.files(0).new_mode()==0100644||stagedList_.files(0).new_mode()==0100755)){
        auto *next=buttons->addButton(tr("进一步复核严格首次提交"),QDialogButtonBox::ActionRole);next->setObjectName("ordinaryFirstStrictReviewOpen");
        connect(next,&QPushButton::clicked,&dialog,[&]{ordinary=true;dialog.accept();});
    }
    std::vector<std::string> ordinaryPaths;
    if(!amend&&review.first_commit()&&stagedList_.files_size()>=1&&stagedList_.files_size()<=4){
        bool regular=true;for(const auto &file:stagedList_.files()){
            if(file.new_mode()!=0100644&&file.new_mode()!=0100755){regular=false;break;}
            ordinaryPaths.push_back(file.path_key());
        }
        if(regular){auto *multi=buttons->addButton(tr("复核全部暂存文件（保留未暂存内容）"),QDialogButtonBox::ActionRole);multi->setObjectName("ordinaryFirstMultiReviewOpen");
            connect(multi,&QPushButton::clicked,&dialog,[&]{multiOrdinary=true;dialog.accept();});}
    }
    std::vector<std::string> bornPaths;
    if(!amend&&!review.first_commit()&&repo_.head_ref()=="refs/heads/main"&&stagedList_.files_size()>=1&&stagedList_.files_size()<=4){
        bool regular=true;for(const auto &file:stagedList_.files()){
            if((file.new_mode()!=0100644&&file.new_mode()!=0100755)||file.old_mode()!=file.new_mode()){regular=false;break;}
            bornPaths.push_back(file.path_key());
        }
        if(regular){auto *born=buttons->addButton(tr("复核严格普通后续提交"),QDialogButtonBox::ActionRole);
            connect(born,&QPushButton::clicked,&dialog,[&]{bornOrdinary=true;dialog.accept();});}
    }
    setStatus(tr("已核对提交草稿（只读）；未进行任何写入。"));dialog.exec();
    if((ordinary||multiOrdinary)&&hasRepo_&&!active_){
        const auto root=qs(repo_.root());const auto gen=generation_,request=id_,navigation=firstCommitRemoteNavigation_;
        auto authority=FirstCommitRemoteReview::capture(repo_);
        const bool changed=ordinary?showOrdinaryFirstDialog(this,gitPath_,root,stagedList_.files(0).path_key(),commitMessageDraft_,authority?&*authority:nullptr):
            showOrdinaryFirstMultiDialog(this,gitPath_,root,ordinaryPaths,commitMessageDraft_,authority?&*authority:nullptr);
        if(changed){
            const bool wanted=authority&&!authority->verifiedCommit.empty()&&hasRepo_&&!active_&&!pending_&&generation_==gen&&id_==request&&
                firstCommitRemoteNavigation_==navigation&&authority->matchesUnborn(repo_)&&authority->headCurrent(authority->verifiedCommit);
            openTrusted(root);
            if(wanted&&active_&&!pending_&&active_->kind==Kind::Open&&active_->request.has_open()&&active_->request.open().directory()==authority->source.root())
                firstCommitRemotePending_=FirstCommitRemotePending{*authority,active_->request.request_id(),active_->request.generation(),firstCommitRemoteNavigation_,false};
        }
    }
    else if(amendOrdinary&&hasRepo_&&!active_){const auto root=qs(repo_.root());if(showOrdinaryBornDialog(this,gitPath_,root,{},qs(repo_.head_oid()),amendMessage,true))openTrusted(root);}
    else if(bornOrdinary&&hasRepo_&&!active_){const auto root=qs(repo_.root());if(showOrdinaryBornDialog(this,gitPath_,root,bornPaths,qs(repo_.head_oid()),commitMessageDraft_))openTrusted(root);}
}
void MainWindow::search() {
    if(!hasRepo_) return;
    const auto row=model_.nextMatch(search_->text().trimmed(),history_->currentIndex().row());
    if(row<0) {setStatus(tr("已加载记录中未找到；可继续加载下一批。"));return;}
    history_->clearSelection();history_->selectRow(row);history_->scrollTo(model_.index(row,1));
}
void MainWindow::searchMessages() {
    if(!hasRepo_ || active_ || pages_->currentWidget()!=historyPage_) return;
    const auto literal=search_->text().trimmed();
    if(literal.isEmpty() || utf8(literal).size()>256) {setStatus(tr("请输入不超过 256 UTF-8 字节的提交说明关键词。"));return;}
    gitdock::v1::Request r;auto *q=r.mutable_history_search();q->set_tree_id(repo_.tree_id());
    q->set_scope(utf8(scope_->currentData().toString()));q->set_literal(utf8(literal));
    queue({Kind::HistorySearch,std::move(r)});
}
void MainWindow::showSearchResults(const gitdock::v1::HistorySearchResults &results) {
    // The filtered set must not enter HistoryModel, whose topology assumes
    // unfiltered traversal. Treat the result as a flat, bounded list.
    const auto len=repo_.object_format()=="sha256"?64u:40u;
    QSet<QString> seen;
    if(results.revisions_size()>100 || (results.has_more() && results.revisions_size()!=100)) {
        offline(tr("搜索结果超过预算或不一致，请重新打开仓库。"));return;
    }
    for(const auto &r:results.revisions()) {
        const auto oid=qs(r.oid());
        if(r.oid().size()!=len || r.oid().find_first_not_of("0123456789abcdef")!=std::string::npos || seen.contains(oid)) {
            offline(tr("搜索结果对象标识不一致，请重新打开仓库。"));return;
        }
        seen.insert(oid);
    }
    QString summary=tr("在固定分支范围内找到 %1 条提交。匹配提交说明，不是文件内容。").arg(results.revisions_size());
    if(results.has_more())summary+=tr(" 仅显示前 100 条，请缩小关键词。");
    if(repo_.shallow())summary+=tr(" 浅克隆：仅搜索本机可用历史。");
    setStatus(summary);
    if(results.revisions_size()==0)return;
    QDialog dialog(this);dialog.setWindowTitle(tr("提交说明搜索结果"));dialog.resize(900,560);
    auto *layout=column(&dialog,16);layout->addWidget(label(summary));
    auto *table=new QTableWidget(results.revisions_size(),4,&dialog);
    table->setAccessibleName(tr("搜索命中的提交"));table->setHorizontalHeaderLabels({tr("说明"),tr("作者"),tr("时间"),tr("完整对象标识")});
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);
    table->setSelectionMode(QAbstractItemView::SingleSelection);table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);
    table->setColumnWidth(1,140);table->setColumnWidth(2,180);table->setColumnWidth(3,190);
    for(int i=0;i<results.revisions_size();++i) {
        const auto &r=results.revisions(i);
        table->setItem(i,0,new QTableWidgetItem(qs(r.subject())));
        table->setItem(i,1,new QTableWidgetItem(qs(r.author())));
        table->setItem(i,2,new QTableWidgetItem(qs(r.authored_at())));
        auto *id=new QTableWidgetItem(qs(r.oid()));id->setToolTip(qs(r.oid()));table->setItem(i,3,id);
    }
    layout->addWidget(table,1);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);
    auto *open=buttons->addButton(tr("查看详情"),QDialogButtonBox::AcceptRole);open->setEnabled(false);
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,[=]{open->setEnabled(table->currentRow()>=0&&!table->selectedItems().isEmpty());});
    connect(buttons,&QDialogButtonBox::accepted,&dialog,&QDialog::accept);
    connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);
    connect(table,&QTableWidget::cellDoubleClicked,&dialog,[&dialog](int,int){dialog.accept();});
    layout->addWidget(buttons);
    if(dialog.exec()!=QDialog::Accepted || table->currentRow()<0 || !hasRepo_ ||
        results.tree_id()!=repo_.tree_id() || results.scope()!=utf8(scope_->currentData().toString())) return;
    const auto oid=qs(results.revisions(table->currentRow()).oid());
    openListedDetail(oid);
}
void MainWindow::openListedDetail(const QString &oid){
    {QSignalBlocker block(history_->selectionModel());history_->clearSelection();}
    swap_=false;listedDetailOid_=oid;requestDetail();
}
void MainWindow::browseRefs(gitdock::v1::RefListKind kind){
    if(!hasRepo_||active_)return;
    leavePreview();pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request r;auto *q=r.mutable_ref_list();q->set_tree_id(repo_.tree_id());q->set_kind(kind);
    queue({Kind::RefList,std::move(r)});
}
void MainWindow::showRefs(const gitdock::v1::RefList &refs){
    const auto len=repo_.object_format()=="sha256"?64u:40u;
    const auto validOid=[len](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos;};
    const bool stash=refs.kind()==gitdock::v1::REF_LIST_STASH;
    if(refs.refs_size()>200||(refs.truncated()&&refs.refs_size()!=200)||
        (refs.kind()!=gitdock::v1::REF_LIST_TAGS&&refs.kind()!=gitdock::v1::REF_LIST_REMOTE_TRACKING&&refs.kind()!=gitdock::v1::REF_LIST_HEAD_REFLOG&&!stash)){
        offline(tr("引用结果不一致，请重新打开仓库。"));return;
    }
    for(const auto &r:refs.refs()){
        if(!validOid(r.oid())||(!r.commit_oid().empty()&&!validOid(r.commit_oid()))||
            (r.object_type()!="commit"&&r.object_type()!="tag"&&r.object_type()!="tree"&&r.object_type()!="blob")||
            (r.object_type()=="commit"&&r.commit_oid()!=r.oid())||
            (r.object_type()!="commit"&&r.object_type()!="tag"&&!r.commit_oid().empty())){
            offline(tr("引用对象标识不一致，请重新打开仓库。"));return;
        }
        if(!r.exact_tag_ref().empty()&&(refs.kind()!=gitdock::v1::REF_LIST_TAGS||!r.symbolic_target().empty()||
            r.exact_tag_ref()!="refs/tags/"+r.display_name()||r.exact_tag_ref().size()>240||
            r.exact_tag_ref().find_first_not_of("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789/_-.")!=std::string::npos)){
            offline(tr("标签精确引用与显示选择不一致"));return;}
        if((!stash&&r.stash_parents_size())||(stash&&r.stash_parents_size()&&r.stash_parents_size()!=2&&r.stash_parents_size()!=3)){
            offline(tr("贮藏父级结构不一致，请重新打开仓库。"));return;}
        QSet<QString> parents;for(const auto &parent:r.stash_parents()){
            if(!validOid(parent)||parent==r.oid()||parents.contains(qs(parent))){offline(tr("贮藏父级对象不一致，请重新打开仓库。"));return;}
            parents.insert(qs(parent));
        }
    }
    const bool remote=refs.kind()==gitdock::v1::REF_LIST_REMOTE_TRACKING;
    const bool log=refs.kind()==gitdock::v1::REF_LIST_HEAD_REFLOG||stash;
    QString title=stash?tr("本地贮藏记录（只读）"):log?tr("本地 HEAD 引用日志"):remote?tr("本地远程跟踪引用（不联网）"):tr("本地标签");
    QString summary=stash?tr("本机当前保留的 refs/stash 日志。按已知提交与常规父级结构查看快照；非标准或不完整结构只打开记录提交。不创建、应用、弹出或删除贮藏。"):log?tr("本机当前保留的 HEAD 日志。已清理记录不可见；仅完整日志、可读取旧祖先及独立备份可进一步复核新恢复分支，不执行重置。"):remote?tr("仅展示本机保存的引用，不代表远程服务器当前状态。"):tr("标签可能指向提交、其他对象或注释标签；仅核实的当前同一提交唯一直接轻量标签可进入受限分离 HEAD 复核，其他对象仅查看。");
    summary+=tr(" 当前读取 %1 条。").arg(refs.refs_size());if(refs.truncated())summary+=tr(" 达到 200 条显示上限。");
    setStatus(summary);
    if(refs.refs_size()==0)return;
    const bool recovery=refs.kind()==gitdock::v1::REF_LIST_HEAD_REFLOG;const auto observedGeneration=generation_;
    const bool exactRecovery=recovery&&!refs.truncated()&&refs.head_reflog_sha256().size()==32&&!repo_.bare()&&!repo_.shallow()&&repo_.head_ref()=="refs/heads/main"&&repo_.branches_size()==1&&!repo_.branches_truncated()&&repo_.sequence().empty();
    QDialog dialog(this);dialog.setWindowTitle(title);dialog.resize(recovery?1200:940,recovery?680:580);auto *layout=column(&dialog,16);layout->addWidget(label(summary));
    auto *table=new QTableWidget(refs.refs_size(),stash?5:4,&dialog);table->setAccessibleName(title);
    if(stash)table->setHorizontalHeaderLabels({tr("日志时间"),tr("贮藏说明"),tr("完整对象标识"),tr("操作者"),tr("父级结构")});
    else if(log)table->setHorizontalHeaderLabels({tr("日志时间"),tr("操作"),tr("完整对象标识"),tr("操作者")});
    else table->setHorizontalHeaderLabels({tr("引用"),tr("对象类型"),tr("完整对象标识"),tr("符号指向")});
    table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);
    table->setColumnWidth(1,118);table->setColumnWidth(2,220);table->setColumnWidth(3,200);
    for(int i=0;i<refs.refs_size();++i){const auto &r=refs.refs(i);
        table->setItem(i,0,new QTableWidgetItem(qs(r.display_name())));
        table->setItem(i,1,new QTableWidgetItem(log?qs(r.reflog_message()):qs(r.object_type())));
        auto *id=new QTableWidgetItem(qs(r.oid()));id->setToolTip(qs(r.oid()));table->setItem(i,2,id);
        table->setItem(i,3,new QTableWidgetItem(log?qs(r.reflog_actor()):qs(r.symbolic_target())));
        if(stash)table->setItem(i,4,new QTableWidgetItem(r.stash_parents_size()?tr("%1 个父级").arg(r.stash_parents_size()):tr("非标准或不完整")));
    }
    QLineEdit *recoveryName=nullptr;QLineEdit *reflogSearch=nullptr;QLabel *recoveryTarget=nullptr;QLabel *recoveryArgs=nullptr;
    QPushButton *recoveryCheck=nullptr,*recoveryCopy=nullptr,*recoveryCompare=nullptr;
    bool recoveryRequested=false,comparisonRequested=false;
    const auto comparisonHead=repo_.head_oid();
    if(recovery){
        auto *split=new QSplitter(Qt::Horizontal);split->setObjectName("reflogRecoverySplit");auto *timeline=new QWidget;auto *timelineLayout=column(timeline,8);
        timelineLayout->addWidget(label(tr("本地 HEAD · 实际日志记录"),"section"));reflogSearch=new QLineEdit;reflogSearch->setObjectName("reflogSearch");reflogSearch->setPlaceholderText(tr("搜索操作、时间或完整对象标识"));reflogSearch->setClearButtonEnabled(true);timelineLayout->addWidget(reflogSearch);table->setObjectName("reflogTimeline");table->setColumnWidth(1,180);table->setColumnWidth(2,180);table->setColumnWidth(3,130);timelineLayout->addWidget(table,1);split->addWidget(timeline);
        auto *draftPane=new QWidget;auto *draftLayout=column(draftPane,16);draftLayout->addWidget(label(tr("恢复方案（只读）"),"section"));draftLayout->addWidget(label(tr("来源：HEAD · 本机日志"),"info"));
        recoveryTarget=label(tr("请选择可读的日志记录"));recoveryTarget->setObjectName("reflogRecoveryTarget");recoveryTarget->setMinimumHeight(76);draftLayout->addWidget(recoveryTarget);
        auto *headContext=label(validOid(comparisonHead)?tr("对照基准：打开仓库时固定的 HEAD\n%1").arg(qs(comparisonHead)):tr("未取得可用的打开时 HEAD；不能对照"));headContext->setObjectName("reflogComparisonHead");if(validOid(comparisonHead)){headContext->setToolTip(qs(comparisonHead));headContext->setAccessibleDescription(qs(comparisonHead));}draftLayout->addWidget(headContext);
        auto *readActions=new QHBoxLayout;draftLayout->addLayout(readActions);
        recoveryCopy=button(tr("复制完整 OID"));recoveryCopy->setObjectName("reflogRecoveryCopyOid");recoveryCopy->setEnabled(false);readActions->addWidget(recoveryCopy);
        recoveryCompare=button(tr("对照打开时 HEAD"));recoveryCompare->setObjectName("reflogRecoveryCompare");recoveryCompare->setToolTip(tr("对照固定提交，只读取历史，不移动当前分支"));recoveryCompare->setEnabled(false);readActions->addWidget(recoveryCompare,1);
        draftLayout->addWidget(label(tr("恢复方式"),"section"));
        auto *branchMode=new QRadioButton(tr("新建本地恢复分支（推荐，仅核对草稿）"));branchMode->setObjectName("reflogRecoveryBranchMode");branchMode->setChecked(true);draftLayout->addWidget(branchMode);
        auto *pickMode=new QRadioButton(tr("拣选到当前分支（不可用）"));pickMode->setObjectName("reflogRecoveryPickBlocked");pickMode->setEnabled(false);draftLayout->addWidget(pickMode);
        auto *resetMode=new QRadioButton(tr("重置当前分支（不可用）"));resetMode->setObjectName("reflogRecoveryResetBlocked");resetMode->setEnabled(false);draftLayout->addWidget(resetMode);
        draftLayout->addWidget(label(tr("分支名称")));
        recoveryName=new QLineEdit;recoveryName->setObjectName("reflogRecoveryName");recoveryName->setMaxLength(240);recoveryName->setAccessibleName(tr("恢复分支名称"));draftLayout->addWidget(recoveryName);
        recoveryArgs=label(tr("分支名称与完整对象将由实际 Git 核对。"),"info");recoveryArgs->setObjectName("reflogRecoveryArguments");recoveryArgs->setMinimumHeight(80);draftLayout->addWidget(recoveryArgs);
        recoveryCheck=button(tr("核对恢复分支草稿"),true);recoveryCheck->setObjectName("reflogRecoveryCheck");recoveryCheck->setEnabled(false);draftLayout->addWidget(recoveryCheck);
        draftLayout->addWidget(label(tr("先核对完整提交对象及命名冲突；严格历史恢复分支仍需独立备份及单独确认。拣选、重置未开放。当前分支和工作区不变。"),"info"));draftLayout->addStretch();auto *draftScroll=new QScrollArea;draftScroll->setObjectName("reflogRecoveryScroll");draftScroll->setWidget(draftPane);draftScroll->setWidgetResizable(true);draftScroll->setFrameShape(QFrame::NoFrame);draftScroll->setFocusPolicy(Qt::NoFocus);sizeToolScroll(draftScroll,270,420);split->addWidget(draftScroll);split->setSizes({750,420});split->setStretchFactor(0,1);layout->addWidget(split,1);
    }else layout->addWidget(table,1);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);
    auto *open=buttons->addButton(stash?tr("查看记录提交"):tr("查看提交详情"),QDialogButtonBox::AcceptRole);open->setEnabled(false);
    const auto validRow=[&]{const auto row=table->currentRow();return row>=0&&row<refs.refs_size()&&!table->isRowHidden(row)&&!refs.refs(row).commit_oid().empty();};
    if(recovery){
        const auto selected=[&]{return validRow()&&!table->selectedItems().isEmpty();};
        auto checkName=[&,selected]{const bool available=selected()&&!recoveryName->text().isEmpty()&&utf8(recoveryName->text()).size()<=240;recoveryCheck->setEnabled(available);
            recoveryCopy->setEnabled(selected());recoveryCompare->setEnabled(selected()&&validOid(comparisonHead));
            recoveryArgs->setText(available?tr("拟核对参数：\n分支 %1\n目标 %2").arg(recoveryName->text(),qs(refs.refs(table->currentRow()).commit_oid())):tr("分支名称与完整对象将由实际 Git 核对。"));};
        connect(reflogSearch,&QLineEdit::textChanged,&dialog,[&](const QString &query){table->clearSelection();for(int i=0;i<table->rowCount();++i){bool match=query.isEmpty();for(int j=0;j<table->columnCount();++j)match|=table->item(i,j)->text().contains(query,Qt::CaseInsensitive);table->setRowHidden(i,!match);}});
        connect(recoveryName,&QLineEdit::textChanged,&dialog,checkName);
        connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&,checkName]{
            if(validRow()&&!table->selectedItems().isEmpty()){const auto &r=refs.refs(table->currentRow());const auto id=qs(r.commit_oid());recoveryTarget->setText(tr("目标提交：\n%1\n%2").arg(id,qs(r.reflog_message())));recoveryTarget->setToolTip(id);recoveryTarget->setAccessibleDescription(id);recoveryName->setText((exactRecovery?QStringLiteral("recovery-%1"):QStringLiteral("recovery/%1")).arg(id.left(12)));}
            else{recoveryTarget->setText(tr("请选择可读的日志记录"));recoveryTarget->setToolTip({});recoveryTarget->setAccessibleDescription({});recoveryName->clear();}checkName();
        });
        connect(recoveryCheck,&QPushButton::clicked,&dialog,[&]{if(validRow()&&recoveryCheck->isEnabled()){recoveryRequested=true;dialog.accept();}});
        connect(recoveryCopy,&QPushButton::clicked,&dialog,[&]{if(validRow()&&recoveryCopy->isEnabled()&&!table->selectedItems().isEmpty())QApplication::clipboard()->setText(qs(refs.refs(table->currentRow()).commit_oid()));});
        connect(recoveryCompare,&QPushButton::clicked,&dialog,[&]{if(validRow()&&recoveryCompare->isEnabled()&&!table->selectedItems().isEmpty()){comparisonRequested=true;dialog.accept();}});
    }
    int chosenParent=-1;QList<QPushButton*> layerButtons;
    QPushButton *tagSignature=nullptr,*tagDetach=nullptr;
    int signatureRow=-1,detachRow=-1;
    auto canDetach=[&]{
        if(refs.kind()!=gitdock::v1::REF_LIST_TAGS||refs.truncated()||refs.refs_size()!=1||table->selectedItems().isEmpty()||table->currentRow()!=0||repo_.head_ref()!="refs/heads/main"||repo_.branches_size()!=1||repo_.branches_truncated()||repo_.bare()||repo_.shallow()||!repo_.sequence().empty())return false;
        const auto &row=refs.refs(0);return row.object_type()=="commit"&&row.oid()==repo_.head_oid()&&row.commit_oid()==repo_.head_oid()&&row.exact_tag_ref().rfind("refs/tags/",0)==0&&!qs(row.exact_tag_ref()).mid(10).contains('/');
    };
    if(refs.kind()==gitdock::v1::REF_LIST_TAGS){
        tagSignature=buttons->addButton(tr("所选标签详情 / 签名存在性（未验证）"),QDialogButtonBox::ActionRole);tagSignature->setObjectName("tagSignatureReviewButton");tagSignature->setEnabled(false);
        tagSignature->setToolTip(tr("仅可核对真实、明确且未遮蔽的直接标签引用；不会把轻量标签当作签名对象。"));
#ifdef Q_OS_LINUX
        tagDetach=buttons->addButton(tr("检出同一提交的轻量标签 · 分离 HEAD"),QDialogButtonBox::ActionRole);tagDetach->setObjectName("ordinaryTagDetachSelected");tagDetach->setEnabled(false);
        connect(tagDetach,&QPushButton::clicked,&dialog,[&]{if(canDetach()){detachRow=table->currentRow();dialog.accept();}});
#endif
        connect(tagSignature,&QPushButton::clicked,&dialog,[&]{
            const int i=table->currentRow();if(i<0||i>=refs.refs_size()||table->selectedItems().isEmpty()||refs.refs(i).exact_tag_ref().empty())return;
            signatureRow=i;dialog.accept();
        });
    }
    if(stash){
        const QStringList names={tr("第一父级（常规基准）"),tr("第二父级（常规索引）"),tr("第三父级（常规未跟踪）")};
        for(int i=0;i<names.size();++i){auto *button=buttons->addButton(names[i],QDialogButtonBox::ActionRole);button->setEnabled(false);layerButtons.append(button);
            connect(button,&QPushButton::clicked,&dialog,[&,i]{if(validRow()&&refs.refs(table->currentRow()).stash_parents_size()>i){chosenParent=i;dialog.accept();}});}
    }
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&]{
        const bool selected=validRow()&&!table->selectedItems().isEmpty();open->setEnabled(selected);
        if(tagDetach)tagDetach->setEnabled(canDetach());
        if(tagSignature)tagSignature->setEnabled(table->currentRow()>=0&&table->currentRow()<refs.refs_size()&&!table->selectedItems().isEmpty()&&!refs.refs(table->currentRow()).exact_tag_ref().empty());
        for(int i=0;i<layerButtons.size();++i)layerButtons[i]->setEnabled(selected&&refs.refs(table->currentRow()).stash_parents_size()>i);
    });
    connect(table,&QTableWidget::cellDoubleClicked,&dialog,[&](int,int){if(validRow())dialog.accept();});
    connect(buttons,&QDialogButtonBox::accepted,&dialog,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);
    layout->addWidget(buttons);
    const auto accepted=dialog.exec()==QDialog::Accepted;
    if(comparisonRequested){
        if(accepted&&validRow()&&!table->selectedItems().isEmpty()&&hasRepo_&&!active_&&refs.tree_id()==repo_.tree_id()&&observedGeneration==generation_&&pages_->currentWidget()==historyPage_&&repo_.head_oid()==comparisonHead&&validOid(comparisonHead)){
            gitdock::v1::Request req;auto *q=req.mutable_branch_comparison();q->set_tree_id(refs.tree_id());
            q->set_left_oid(comparisonHead);q->set_right_oid(refs.refs(table->currentRow()).commit_oid());q->set_head_reflog_row(static_cast<unsigned>(table->currentRow()+1));
            queue({Kind::BranchComparison,std::move(req)});
        }
        return;
    }
    if(accepted&&recoveryRequested&&validRow()&&hasRepo_&&!active_&&refs.tree_id()==repo_.tree_id()&&observedGeneration==generation_&&pages_->currentWidget()==historyPage_){
        const auto target=refs.refs(table->currentRow()).commit_oid();const auto name=utf8(recoveryName->text());
        if(name.empty()||name.size()>240)return;gitdock::v1::Request req;auto *q=req.mutable_branch_draft();q->set_tree_id(refs.tree_id());q->set_target_oid(target);q->set_name(name);
        reflogDraftTarget_=qs(target);reflogDraftGeneration_=generation_+1;
        reflogDraftDigest_=exactRecovery?refs.head_reflog_sha256():std::string();reflogDraftRow_=static_cast<quint32>(table->currentRow());
        queue({Kind::BranchDraft,std::move(req)});return;
    }else if(recoveryRequested)return;
    if(detachRow>=0){if(accepted&&canDetach()&&hasRepo_&&!active_&&refs.tree_id()==repo_.tree_id()&&generation_==observedGeneration&&pages_->currentWidget()==historyPage_)openOrdinaryTagDetach(refs.refs(detachRow));return;}
    if(signatureRow>=0){
        if(!accepted||signatureRow>=refs.refs_size()||signatureRow!=table->currentRow()||table->selectedItems().isEmpty()||
            !hasRepo_||active_||refs.tree_id()!=repo_.tree_id()||generation_!=observedGeneration||pages_->currentWidget()!=historyPage_)return;
        const auto &row=refs.refs(signatureRow);if(row.exact_tag_ref().empty())return;
        gitdock::v1::Request req;auto *q=req.mutable_tag_signature_review();q->set_tree_id(refs.tree_id());q->set_exact_ref(row.exact_tag_ref());q->set_expected_oid(row.oid());q->set_expected_type(row.object_type());q->set_expected_commit_oid(row.commit_oid());
        queue({Kind::TagSignatureReview,std::move(req)});return;
    }
    if(dialog.result()==QDialog::Accepted&&validRow()&&hasRepo_&&!active_&&refs.tree_id()==repo_.tree_id()){
        const auto &row=refs.refs(table->currentRow());
        if(chosenParent>=0&&row.stash_parents_size()>chosenParent)openListedDetail(qs(row.stash_parents(chosenParent)));
        else if(chosenParent<0)openListedDetail(qs(row.commit_oid()));
    }
}
void MainWindow::browseWorktrees(){
    if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request r;r.mutable_worktree_list()->set_tree_id(repo_.tree_id());queue({Kind::WorktreeList,std::move(r)});
}
void MainWindow::showWorktrees(const gitdock::v1::WorktreeList &list){
    const auto len=repo_.object_format()=="sha256"?64u:40u;
    auto valid=[len](const std::string &id){return id.size()==len&&id.find_first_not_of("0123456789abcdef")==std::string::npos&&id.find_first_not_of('0')!=std::string::npos;};
    if(!list.total()||list.total()>10000||list.entries_size()!=static_cast<int>(std::min(200u,list.total()))||list.truncated()!=(list.total()>200)){
        offline(tr("工作树列表范围不一致，请重新打开仓库。"));return;}
    QSet<QByteArray> seen;int current=0;
    for(const auto &entry:list.entries()){
        const QByteArray key(entry.path_key().data(),static_cast<qsizetype>(entry.path_key().size()));
        if(key.isEmpty()||key.size()>8192||key.contains('\0')||seen.contains(key)||
            (!entry.locked()&&!entry.lock_reason().empty())||(!entry.prunable()&&!entry.prunable_reason().empty())||
            (entry.bare()?(!entry.head_oid().empty()||!entry.branch().empty()||entry.detached()||entry.unborn()):
                (entry.unborn()?(!entry.head_oid().empty()||entry.detached()||entry.branch().empty()):
                    (!valid(entry.head_oid())||entry.detached()!=entry.branch().empty())))){
            offline(tr("工作树元数据不一致，请重新打开仓库。"));return;}
        seen.insert(key);if(entry.current_path())++current;
    }
    if(current>1){offline(tr("无法区分当前工作树路径，请重新打开仓库。"));return;}
    QDialog dialog(this);dialog.setWindowTitle(tr("本地关联工作树（只读）"));dialog.resize(1130,620);auto *layout=column(&dialog,16);
    QString summary=tr("本机 Git 注册的工作树共 %1 项。锁和可能失效状态是 Git 当前报告；只有明确选择且确认可信后才验证并打开关联工作树；不会切换分支、清理或移除。").arg(list.total());
    if(list.truncated())summary+=tr(" 仅显示前 200 项。");layout->addWidget(label(summary));setStatus(summary);
    auto *table=new QTableWidget(list.entries_size(),5,&dialog);table->setAccessibleName(tr("本地注册工作树条目"));
    table->setHorizontalHeaderLabels({tr("注册路径"),tr("分支/状态"),tr("HEAD"),tr("锁"),tr("可能失效")});
    table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);table->setColumnWidth(1,180);table->setColumnWidth(2,145);table->setColumnWidth(3,150);table->setColumnWidth(4,150);
    for(int i=0;i<list.entries_size();++i){const auto &entry=list.entries(i);QString state=entry.bare()?tr("裸库"):entry.detached()?tr("分离 HEAD"):qs(entry.branch());
        if(entry.unborn())state+=tr("（未提交）");if(entry.current_path())state+=tr(" · 当前路径");
        table->setItem(i,0,new QTableWidgetItem(qs(entry.display_path())));table->setItem(i,1,new QTableWidgetItem(state));
        auto *oid=new QTableWidgetItem(entry.head_oid().empty()?tr("—"):qs(entry.head_oid()).left(12));oid->setToolTip(qs(entry.head_oid()));table->setItem(i,2,oid);
        table->setItem(i,3,new QTableWidgetItem(entry.locked()?tr("已锁定：%1").arg(qs(entry.lock_reason())):tr("—")));
        table->setItem(i,4,new QTableWidgetItem(entry.prunable()?tr("可能失效：%1").arg(qs(entry.prunable_reason())):tr("—")));
    }
    auto *filter=new QLineEdit;filter->setObjectName("worktreePathFilter");filter->setPlaceholderText(tr("工作树名称或路径"));layout->addWidget(filter);
    connect(filter,&QLineEdit::textChanged,table,[table](const QString &text){for(int i=0;i<table->rowCount();++i)table->setRowHidden(i,!table->item(i,0)->text().contains(text,Qt::CaseInsensitive)&&!table->item(i,1)->text().contains(text,Qt::CaseInsensitive));table->clearSelection();});
    layout->addWidget(table,1);auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);auto *open=buttons->addButton(tr("查看记录的 HEAD 提交"),QDialogButtonBox::AcceptRole);open->setEnabled(false);
    auto selected=[&]{const auto row=table->currentRow();return row>=0&&row<list.entries_size()&&!list.entries(row).head_oid().empty()&&!table->selectedItems().isEmpty();};
    int action=0;auto *switchTree=buttons->addButton(tr("打开工作树"),QDialogButtonBox::ActionRole);switchTree->setObjectName("openRegisteredWorktree");switchTree->setEnabled(false);
    auto *add=buttons->addButton(tr("添加工作树（私有预检）"),QDialogButtonBox::ActionRole);
    auto canOpen=[&]{const int row=table->currentRow();return row>=0&&row<list.entries_size()&&!table->isRowHidden(row)&&!table->selectedItems().isEmpty()&&!list.entries(row).locked()&&!list.entries(row).prunable()&&!list.entries(row).bare();};
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&]{open->setEnabled(selected());switchTree->setEnabled(canOpen());});
    connect(table,&QTableWidget::cellDoubleClicked,&dialog,[&](int,int){if(selected()){action=1;dialog.accept();}});
    connect(open,&QPushButton::clicked,&dialog,[&]{action=1;dialog.accept();});
    connect(switchTree,&QPushButton::clicked,&dialog,[&]{action=2;dialog.accept();});
    connect(add,&QPushButton::clicked,&dialog,[&]{action=3;dialog.accept();});
    connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||list.tree_id()!=repo_.tree_id())return;
    if(action==1&&selected())openListedDetail(qs(list.entries(table->currentRow()).head_oid()));
    else if(action==3)prepareWorktreeAddReview();
    else if(action==2&&canOpen()){
        const auto key=list.entries(table->currentRow()).path_key();const auto path=qs(key);
        if(utf8(path)!=key||!QDir::isAbsolutePath(path)){setStatus(tr("工作树路径无法无损转换，请重新定位"));return;}
        QMessageBox trust(QMessageBox::Warning,tr("确认可信关联工作树"),tr("仅打开并读取明确选中的路径：%1。不会修改任何索引或分支。").arg(visiblePath(path)),QMessageBox::Yes|QMessageBox::Cancel,this);trust.setObjectName("registeredWorktreeTrustConsent");
        trust.setTextFormat(Qt::PlainText);trust.setDefaultButton(QMessageBox::Cancel);
        if(trust.exec()!=QMessageBox::Yes||active_||!hasRepo_||repo_.tree_id()!=list.tree_id())return;
        gitdock::v1::Request r;auto *q=r.mutable_worktree_open();q->set_tree_id(list.tree_id());q->set_path_key(key);q->set_trusted(true);queue({Kind::OpenRelatedWorktree,std::move(r)});
    }
}
bool MainWindow::repositoryStructureScope() const{
    return structurePage_&&hasRepo_&&handshaken_&&core_.ready()&&pages_->currentWidget()==structurePage_&&
        !structureTree_.empty()&&structureTree_==repo_.tree_id()&&structureRepo_==repo_.repo_id()&&structureHead_==repo_.head_oid();
}
bool MainWindow::repositoryStructureCurrent() const{
    return repositoryStructureScope()&&!active_&&!pending_&&!structurePending_&&structureReceipt_&&structureSubmitted_&&structureResult_&&
        structureSubmittedEpoch_==structureEpoch_&&structureGeneration_==generation_&&
        structureResult_->tree_id()==structureSubmitted_->tree_id()&&structureResult_->selected_path_key()==structureSubmitted_->selected_path_key();
}
bool MainWindow::repositoryStructureCatalogCurrent() const{
    return repositoryStructureScope()&&structurePanel_&&structureIntentInclude_&&structureCatalog_&&!structureCatalogStale_&&structureCatalogGeneration_==generation_&&structureCatalog_->tree_id()==repo_.tree_id();
}
namespace {
bool structureRawKeyBefore(const std::string &a,const std::string &b){
    return std::lexicographical_compare(a.begin(),a.end(),b.begin(),b.end(),[](unsigned char x,unsigned char y){return x<y;});
}
}
bool MainWindow::validRepositoryStructureCatalogPage(const gitdock::v1::WorktreeList &page,quint32 offset,bool catalog)const{
    if(page.tree_id()!=repo_.tree_id()||page.total()==0||page.total()>10000||offset>=page.total()||offset%200||page.page_offset()!=offset||
       page.entries_size()!=int(std::min(200u,page.total()-offset))||page.truncated()!=(offset+quint32(page.entries_size())<page.total())||
       (catalog?page.catalog_snapshot().size()!=32:(!page.catalog_snapshot().empty()||offset!=0)))return false;
    QSet<QByteArray> seen;int currentCount=0;std::string previous;bool havePrevious=false;
    const auto oidWidth=repo_.object_format()=="sha256"?64u:40u;
    for(int i=0;i<page.entries_size();++i){
        const auto &e=page.entries(i);const QByteArray key(e.path_key().data(),qsizetype(e.path_key().size()));
        if(key.isEmpty()||key.size()>8192||key.contains('\0')||seen.contains(key))return false;seen.insert(key);
        if(e.current_path())++currentCount;
        if(!catalog)continue; // preserve existing default legacy validation
        // A verified complete catalog has current first; remaining raw keys
        // use native unsigned byte order, with no repeated key across pages.
        if(e.current_path()!=(offset==0&&i==0)||(!e.locked()&&!e.lock_reason().empty())||(!e.prunable()&&!e.prunable_reason().empty())||
           (e.bare()?(!e.head_oid().empty()||!e.branch().empty()||e.detached()||e.unborn()):
               (e.unborn()?(!e.head_oid().empty()||e.detached()||e.branch().empty()):
                   (e.head_oid().size()!=oidWidth||e.head_oid().find_first_not_of("0123456789abcdef")!=std::string::npos||e.head_oid().find_first_not_of('0')==std::string::npos||e.detached()!=e.branch().empty()))))return false;
        if(havePrevious&&!structureRawKeyBefore(previous,e.path_key()))return false;
        if(!e.current_path()){previous=e.path_key();havePrevious=true;}
    }
    return catalog?currentCount==(offset==0?1:0):currentCount<=1;
}
void MainWindow::clearRepositoryStructureCatalogRequest(){
    structureCatalogSubmitted_.reset();structureCatalogPagePanel_.clear();structureCatalogPageKey_.clear();structureCatalogPageRequest_=structureCatalogPageGeneration_=structureCatalogPageEpoch_=0;
}
void MainWindow::appendRepositoryStructureCatalogRow(QTableWidget *table,int row,const gitdock::v1::WorktreeInfo &e){
    const QByteArray rawKey(e.path_key().data(),qsizetype(e.path_key().size()));const auto decoded=QString::fromUtf8(rawKey);
    auto *pathItem=new QTableWidgetItem(decoded.toUtf8()==rawKey&&QDir::isAbsolutePath(decoded)?visiblePath(decoded):qs(e.display_path()));pathItem->setData(Qt::UserRole,rawKey);pathItem->setData(Qt::UserRole+1,e.current_path());pathItem->setToolTip(QStringLiteral("<qt>%1</qt>").arg(pathItem->text().toHtmlEscaped()));pathItem->setData(Qt::AccessibleTextRole,pathItem->text());table->setItem(row,0,pathItem);
    auto *stateItem=new QTableWidgetItem(e.prunable()?tr("可能失效"):e.bare()?tr("裸库"):e.detached()?tr("分离 HEAD"):qs(e.branch()));
    stateItem->setToolTip(QStringLiteral("<qt>%1</qt>").arg(stateItem->text().toHtmlEscaped()));stateItem->setData(Qt::AccessibleTextRole,stateItem->text());table->setItem(row,1,stateItem);
}
void MainWindow::requestRepositoryStructureCatalogPage(){
    if(!repositoryStructureCatalogCurrent()||active_||pending_||structureCatalogSubmitted_||structureCatalog_->catalog_snapshot().size()!=32||!structureCatalog_->truncated()||structureCatalog_->entries_size()<=0||quint32(structureCatalog_->entries_size())>=structureCatalog_->total()||structureCatalog_->entries_size()%200)return;
    auto *table=structurePanel_->findChild<QTableWidget*>("repositoryStructureWorktrees");if(!table||table->rowCount()!=structureCatalog_->entries_size())return;
    table->setProperty("structurePreserveCatalogScroll",true);
    // A page is another read, not authority over the current selection. The
    // global request generation retires the previous result and receipt.
    retireRepositoryStructure(false);
    gitdock::v1::Request r;auto *q=r.mutable_worktree_list();q->set_tree_id(repo_.tree_id());q->set_capture_catalog(true);q->set_catalog_snapshot(structureCatalog_->catalog_snapshot());q->set_page_offset(quint32(structureCatalog_->entries_size()));
    structureCatalogSubmitted_=*q;structureCatalogPagePanel_=structurePanel_;structureCatalogPageKey_=structureIntentKey_;structureCatalogPageRequest_=id_+1;structureCatalogPageGeneration_=generation_+1;structureCatalogPageEpoch_=structureEpoch_;structureCatalogGeneration_=generation_+1;
    structureStatus_->setText(tr("正在只读核对下一页关联工作树…"));queue({Kind::RepositoryStructureCatalogPage,std::move(r)});
}
void MainWindow::completeRepositoryStructureCatalogPage(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!structureCatalogSubmitted_||!structureCatalogPagePanel_||job.request.request_id()!=structureCatalogPageRequest_){
        if(!active_&&!pending_&&(status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))setStatus(tr("旧目录续页已结束，结果未应用。"));
        return;
    }
    const auto q=*structureCatalogSubmitted_;const auto boundPanel=structureCatalogPagePanel_;const auto key=structureCatalogPageKey_;
    const bool bound=current&&repositoryStructureCatalogCurrent()&&boundPanel==structurePanel_&&structureCatalogPageGeneration_==generation_&&structureCatalogPageEpoch_==structureEpoch_&&key==structureIntentKey_&&r.request_id()==structureCatalogPageRequest_&&r.generation()==structureCatalogPageGeneration_&&job.request.worktree_list().SerializeAsString()==q.SerializeAsString();
    clearRepositoryStructureCatalogRequest();
    if(!bound){if(boundPanel==structurePanel_&&repositoryStructureScope()){structureCatalogStale_=true;structureStatus_->setText(tr("目录续页已过期；请明确刷新当前仓库。"));if(!active_&&!pending_)setStatus(tr("目录续页已过期；未应用旧结果。"));}return;}
    auto stale=[this]{structureCatalogStale_=true;structureStatus_->setText(tr("关联工作树目录已变化或续页无法核验；请明确刷新当前仓库。"));setStatus(tr("关联目录须刷新（只读）"));};
    if(!r.has_worktree_list()){stale();return;}
    const auto &page=r.worktree_list();const int loaded=structureCatalog_->entries_size();
    if(!q.capture_catalog()||q.page_offset()!=quint32(loaded)||q.catalog_snapshot()!=structureCatalog_->catalog_snapshot()||page.catalog_snapshot()!=q.catalog_snapshot()||page.total()!=structureCatalog_->total()||!validRepositoryStructureCatalogPage(page,q.page_offset(),true)){stale();return;}
    // Validate the entire new page, the already loaded model, ordering and
    // exact raw selection before making any visible changes. Never infer a
    // path from labels or accept a duplicate from another page.
    auto *table=structurePanel_->findChild<QTableWidget*>("repositoryStructureWorktrees");if(!table||table->rowCount()!=loaded){stale();return;}
    QSet<QByteArray> seen;for(int i=0;i<loaded;++i){const auto &entry=structureCatalog_->entries(i);const QByteArray raw(entry.path_key().data(),qsizetype(entry.path_key().size()));if(!table->item(i,0)||table->item(i,0)->data(Qt::UserRole).toByteArray()!=raw||seen.contains(raw)){stale();return;}seen.insert(raw);}
    if(loaded<=1||!structureRawKeyBefore(structureCatalog_->entries(loaded-1).path_key(),page.entries(0).path_key())){stale();return;}
    auto next=*structureCatalog_;for(const auto &entry:page.entries()){const QByteArray raw(entry.path_key().data(),qsizetype(entry.path_key().size()));if(seen.contains(raw)){stale();return;}seen.insert(raw);*next.add_entries()=entry;}next.set_truncated(page.truncated());
    const auto selectedRows=table->selectionModel()->selectedRows();const int selected=table->currentRow(),column=table->currentColumn();
    if((key.isEmpty()&&!selectedRows.isEmpty())||(!key.isEmpty()&&(selectedRows.size()!=1||selectedRows.first().row()!=selected||selected<0||selected>=loaded||table->item(selected,0)->data(Qt::UserRole).toByteArray()!=key))){stale();return;}
    const int oldOffset=table->verticalScrollBar()->value();table->setProperty("structurePreserveCatalogScroll",true);const QSignalBlocker blocker(table);table->setUpdatesEnabled(false);
    structureCatalog_=std::move(next);table->setRowCount(structureCatalog_->entries_size());
    for(int row=loaded;row<table->rowCount();++row){appendRepositoryStructureCatalogRow(table,row,structureCatalog_->entries(row));table->resizeRowToContents(row);}
    // Appending must not reset earlier selection, focus, or scroll anchor.
    // Existing row heights are unchanged. Only restore the prior exact row
    // if the native model moved selection while adding rows.
    if(!key.isEmpty()&&(table->currentRow()!=selected||table->currentColumn()!=column||table->selectionModel()->selectedRows().size()!=1||table->selectionModel()->selectedRows().first().row()!=selected))table->setCurrentCell(selected,column,QItemSelectionModel::ClearAndSelect|QItemSelectionModel::Rows);
    else if(key.isEmpty()&&!table->selectionModel()->selectedRows().isEmpty()){table->clearSelection();table->setCurrentCell(-1,-1);}
    table->verticalScrollBar()->setValue(oldOffset);table->setUpdatesEnabled(true);
    structureStatus_->setText(tr("已追加实际目录页；当前仓库未切换。所选结构须明确重新核对。"));setStatus(tr("关联工作树目录已追加（只读）"));
}
bool MainWindow::validRepositoryStructureProbeReceipt(const gitdock::v1::RepositoryStructure &result){
    using namespace gitdock::v1;
    if(!result.has_probe_receipt()||result.root().empty()||result.git_dir().empty()||result.common_dir().empty()||
       (result.object_format()!="sha1"&&result.object_format()!="sha256")||
       (!result.ref_storage().empty()&&result.ref_storage()!="files"&&result.ref_storage()!="reftable")||
       (result.bare()&&(result.root()!=result.git_dir()||!result.index_path().empty())))return false;
    const auto &receipt=result.probe_receipt();
    if(receipt.version()!=1||receipt.observations_size()!=16||receipt.ByteSizeLong()>2048||
       receipt.GetReflection()->GetUnknownFields(receipt).field_count()!=0)return false;
    const StructureProbeKind kinds[]={STRUCTURE_PROBE_KIND_COMMON,STRUCTURE_PROBE_KIND_GIT_DIR,STRUCTURE_PROBE_KIND_BARE,
        STRUCTURE_PROBE_KIND_ROOT,STRUCTURE_PROBE_KIND_OBJECT_FORMAT,STRUCTURE_PROBE_KIND_INDEX,
        STRUCTURE_PROBE_KIND_OBJECTS,STRUCTURE_PROBE_KIND_REF_FORMAT};
    for(int i=0;i<16;++i){
        const auto &row=receipt.observations(i);const auto kind=kinds[i%8];
        if(row.kind()!=kind||row.pass()!=(i<8?STRUCTURE_PROBE_PASS_INITIAL:STRUCTURE_PROBE_PASS_RECHECK)||
           row.GetReflection()->GetUnknownFields(row).field_count()!=0||row.literal_stdout().size()>16)return false;
        const bool bareDerived=result.bare()&&kind==STRUCTURE_PROBE_KIND_ROOT;
        const bool notApplicable=result.bare()&&kind==STRUCTURE_PROBE_KIND_INDEX;
        if(bareDerived||notApplicable){
            if(row.execution()!=STRUCTURE_PROBE_EXECUTION_NOT_RUN||row.has_exit_code()||row.exit_code()!=0||
               row.value()!=(bareDerived?STRUCTURE_PROBE_VALUE_DERIVED_BARE_ROOT:STRUCTURE_PROBE_VALUE_NOT_APPLICABLE)||
               row.output()!=STRUCTURE_PROBE_OUTPUT_NOT_RUN||!row.literal_stdout().empty())return false;
            continue;
        }
        if(row.execution()==STRUCTURE_PROBE_EXECUTION_EXITED){if(!row.has_exit_code())return false;}
        else if(row.execution()==STRUCTURE_PROBE_EXECUTION_NO_EXIT_CODE){if(row.has_exit_code()||row.exit_code()!=0)return false;}
        else return false;
        const bool success=row.has_exit_code()&&row.exit_code()==0;
        const bool optional=kind==STRUCTURE_PROBE_KIND_INDEX||kind==STRUCTURE_PROBE_KIND_OBJECTS||kind==STRUCTURE_PROBE_KIND_REF_FORMAT;
        const bool known=kind==STRUCTURE_PROBE_KIND_INDEX?!result.index_path().empty():kind==STRUCTURE_PROBE_KIND_OBJECTS?!result.object_dir().empty():
                         kind==STRUCTURE_PROBE_KIND_REF_FORMAT?!result.ref_storage().empty():true;
        if(known){if(!success||row.value()!=STRUCTURE_PROBE_VALUE_VALIDATED)return false;}
        else if(!optional||row.value()!=(success?STRUCTURE_PROBE_VALUE_UNKNOWN_UNVERIFIED:STRUCTURE_PROBE_VALUE_UNKNOWN_NATIVE_EXIT))return false;
        const bool path=kind==STRUCTURE_PROBE_KIND_COMMON||kind==STRUCTURE_PROBE_KIND_GIT_DIR||kind==STRUCTURE_PROBE_KIND_ROOT||
                        kind==STRUCTURE_PROBE_KIND_INDEX||kind==STRUCTURE_PROBE_KIND_OBJECTS;
        if(path){if(row.output()!=STRUCTURE_PROBE_OUTPUT_PATH_WITHHELD||!row.literal_stdout().empty())return false;continue;}
        if(row.output()==STRUCTURE_PROBE_OUTPUT_UNAVAILABLE){if(known||!row.literal_stdout().empty())return false;continue;}
        if(row.output()!=STRUCTURE_PROBE_OUTPUT_LITERAL||!known||!success||row.value()!=STRUCTURE_PROBE_VALUE_VALIDATED)return false;
        const std::string expected=kind==STRUCTURE_PROBE_KIND_BARE?(result.bare()?"true":"false"):
            kind==STRUCTURE_PROBE_KIND_OBJECT_FORMAT?result.object_format():result.ref_storage();
        if(kind==STRUCTURE_PROBE_KIND_OBJECT_FORMAT&&expected!="sha1"&&expected!="sha256")return false;
        if(kind==STRUCTURE_PROBE_KIND_REF_FORMAT&&expected!="files"&&expected!="reftable")return false;
        if(row.literal_stdout()!=expected&&row.literal_stdout()!=expected+"\n")return false;
    }
    return true;
}
void MainWindow::showRepositoryStructureProbeReceipt(QWidget *panel){
    using namespace gitdock::v1;
    if(panel!=structurePanel_||!repositoryStructureCurrent()||structureProbeDialog_)return;
    // Copy only the fixed, validated status cells into this dialog. Never
    // expose native path/stderr bytes, or run a second command to disclose.
    const auto epoch=structureEpoch_;const bool available=structureSubmitted_->capture_probe_receipt()&&validRepositoryStructureProbeReceipt(*structureResult_);
    QDialog dialog(this);dialog.setObjectName("repositoryStructureProbeDialog");dialog.setWindowTitle(tr("脱敏探测回执（只读）"));
    dialog.resize(920,560);auto *layout=new QVBoxLayout(&dialog);
    auto *notice=label(tr("仅显示本次固定字段探测的两次实际状态、退出码与允许的安全字面值。PATH_WITHHELD 表示路径类别按规则从不披露，不证明曾存在任何输出字节，也不说明原因。原始路径标准输出与标准错误不可用；\\n 表示实际换行。"));
    notice->setTextInteractionFlags(Qt::NoTextInteraction);layout->addWidget(notice);
    auto *status=label(available?tr("已验证本次脱敏回执（16 项，不是原始输出）"):tr("本次脱敏回执不可用；未显示任何推测记录。"),"repositoryStructureProbeStatus");
    status->setTextInteractionFlags(Qt::NoTextInteraction);layout->addWidget(status);
    auto *table=new QTableWidget(available?16:0,6,&dialog);table->setObjectName("repositoryStructureProbeRows");
    table->setHorizontalHeaderLabels({tr("轮次"),tr("固定探测"),tr("执行"),tr("退出码"),tr("值状态"),tr("脱敏输出状态 / 字面值")});
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionMode(QAbstractItemView::NoSelection);table->setFocusPolicy(Qt::NoFocus);
    table->setContextMenuPolicy(Qt::NoContextMenu);table->verticalHeader()->setVisible(false);table->horizontalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);
    if(available){
        const QStringList names{"rev-parse --path-format=absolute --git-common-dir","rev-parse --absolute-git-dir","rev-parse --is-bare-repository","rev-parse --show-toplevel","rev-parse --show-object-format","rev-parse --path-format=absolute --git-path index","rev-parse --path-format=absolute --git-path objects","rev-parse --show-ref-format"};
        const QStringList executions{"","EXITED","NO_EXIT_CODE","NOT_RUN"};
        const QStringList values{"","VALIDATED","UNKNOWN_NATIVE_EXIT","UNKNOWN_UNVERIFIED","DERIVED_BARE_ROOT","NOT_APPLICABLE"};
        const QStringList outputs{"","LITERAL","PATH_WITHHELD","UNAVAILABLE","NOT_RUN"};
        for(int i=0;i<16;++i){
            const auto &row=structureResult_->probe_receipt().observations(i);
            auto output=outputs.at(int(row.output()));
            if(row.output()==STRUCTURE_PROBE_OUTPUT_LITERAL)output+=QStringLiteral(": ")+qs(row.literal_stdout()).replace("\n","\\n");
            const QStringList cells{i<8?tr("初次"):tr("复核"),names.at(i%8),executions.at(int(row.execution())),
                row.has_exit_code()?QString::number(row.exit_code()):tr("无"),values.at(int(row.value())),output};
            for(int col=0;col<cells.size();++col){auto *item=new QTableWidgetItem(cells.at(col));item->setFlags(Qt::ItemIsEnabled);table->setItem(i,col,item);}
        }
    }
    layout->addWidget(table,1);auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);layout->addWidget(buttons);
    connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);
    if(panel!=structurePanel_||epoch!=structureEpoch_||!repositoryStructureCurrent())return;
    structureProbeDialog_=&dialog;dialog.exec();
    if(structureProbeDialog_==&dialog)structureProbeDialog_.clear();
}
void MainWindow::retireRepositoryStructure(bool discard,bool cancelOwn){
    const bool own=cancelOwn&&structurePending_&&structureSubmitted_&&active_&&!pending_&&active_->kind==Kind::RepositoryStructure&&
        active_->request.request_id()==structureRequest_&&active_->request.generation()==structureGeneration_&&generation_==structureGeneration_&&
        active_->request.repository_structure().SerializeAsString()==structureSubmitted_->SerializeAsString();
    const bool ownPage=cancelOwn&&structureCatalogSubmitted_&&active_&&!pending_&&active_->kind==Kind::RepositoryStructureCatalogPage&&active_->request.request_id()==structureCatalogPageRequest_&&active_->request.generation()==structureCatalogPageGeneration_&&generation_==structureCatalogPageGeneration_&&active_->request.worktree_list().SerializeAsString()==structureCatalogSubmitted_->SerializeAsString();
    clearRepositoryStructureCatalogRequest();
    ++structureEpoch_;structurePending_=false;structureReceipt_=false;structureSubmitted_.reset();structureResult_.reset();structureRequest_=structureGeneration_=structureSubmittedEpoch_=0;
    if(structureProbeDialog_){
        auto *dialog=structureProbeDialog_.data();structureProbeDialog_.clear();
        if(auto *rows=dialog->findChild<QTableWidget*>("repositoryStructureProbeRows")){rows->clearContents();rows->setRowCount(0);}
        dialog->reject();
    }
    if(structurePanel_){
        if(discard){structurePanel_->hide();structurePanel_->deleteLater();structurePanel_=nullptr;}
        else{
            auto *table=structurePanel_->findChild<QTableWidget*>("repositoryStructureRows");
            if(table){table->clearContents();table->setRowCount(0);}
            if(auto *count=structurePanel_->findChild<QLabel*>("repositoryStructureCount"))count->setText("0");
            if(auto *filter=structurePanel_->findChild<QLineEdit*>("repositoryStructureFilter")){const QSignalBlocker blocker(filter);filter->clear();filter->setEnabled(false);}
            if(auto *copy=structurePanel_->findChild<QPushButton*>("repositoryStructureCopy"))copy->setEnabled(false);
            if(auto *copy=structurePanel_->findChild<QAction*>("repositoryStructureCopyRegistration"))copy->setEnabled(false);
            if(auto *raw=structurePanel_->findChild<QCheckBox*>("repositoryStructureRaw"))raw->setEnabled(false);
            if(auto *raw=structurePanel_->findChild<QPushButton*>("repositoryStructureProbeReceipt"))raw->setEnabled(false);
            if(auto *root=structurePanel_->findChild<QLabel*>("repositoryStructureObservedRoot")){
                const QString path=qs(repo_.root());
                setHeaderIdentity(root,tr("当前打开仓库：%1").arg(visiblePath(QFileInfo(path).fileName())),path);
            }
        }
    }
    if(discard){structureTree_.clear();structureRepo_.clear();structureHead_.clear();structureIntentKey_.clear();structureIntentInclude_=true;structureSelectable_=structureCurrentPath_=false;structureCatalog_.reset();structureCatalogStale_=false;structureCatalogGeneration_=0;}
    if(structureStatus_)structureStatus_->setText(tr("旧结构结果已失效；请明确重新观察。"));
    if(own||ownPage){const auto prior=generation_++;if(structureCatalog_&&!structureCatalogStale_&&structureCatalogGeneration_==prior)structureCatalogGeneration_=generation_;cancelActive();}
}
void MainWindow::updateRepositoryStructureControls(){
    if(!structurePage_)return;
    if((structurePanel_||structurePending_)&&!repositoryStructureScope()){retireRepositoryStructure(true);return;}
    if(structureReceipt_&&structureGeneration_!=generation_)retireRepositoryStructure(false);
    if(structureCatalog_&&!structureCatalogStale_&&structureCatalogGeneration_!=generation_){structureCatalogStale_=true;clearRepositoryStructureCatalogRequest();}
    if(structureRetry_)structureRetry_->setEnabled(hasRepo_&&!active_&&!pending_);
    if(!structurePanel_)return;
    const bool scope=repositoryStructureScope(),idle=scope&&!active_&&!pending_,current=repositoryStructureCurrent();
    if(auto *rows=structurePanel_->findChild<QTableWidget*>("repositoryStructureWorktrees"))rows->setEnabled(scope&&structureIntentInclude_);
    if(auto *include=structurePanel_->findChild<QCheckBox*>("repositoryStructureInclude"))include->setEnabled(scope);
    const bool catalog=repositoryStructureCatalogCurrent();
    if(auto *view=structurePanel_->findChild<QPushButton*>("repositoryStructureSelect"))view->setEnabled(idle&&catalog&&structureSelectable_);
    if(auto *count=structurePanel_->findChild<QLabel*>("repositoryStructureCatalogCount")){
        if(!structureIntentInclude_)count->setText(tr("未包含"));else if(!structureCatalog_)count->setText(tr("未知"));else if(structureCatalogStale_)count->setText(tr("%1 / %2（旧目录）").arg(structureCatalog_->entries_size()).arg(structureCatalog_->total()));else count->setText(tr("%1 / %2").arg(structureCatalog_->entries_size()).arg(structureCatalog_->total()));
        count->setToolTip(structureCatalog_&&structureCatalog_->truncated()&&structureCatalog_->catalog_snapshot().empty()?tr("仅有前 200 个旧协议注册项；目录续页不可用。"):QString());
    }
    if(auto *more=structurePanel_->findChild<QPushButton*>("repositoryStructureMore")){const bool pageable=structureCatalog_&&structureCatalog_->total()>200&&structureCatalog_->catalog_snapshot().size()==32;more->setVisible(structureIntentInclude_&&pageable);more->setEnabled(idle&&catalog&&pageable&&structureCatalog_->truncated()&&!structureCatalogSubmitted_);}
    if(auto *refresh=structurePanel_->findChild<QPushButton*>("repositoryStructureRefresh")){
        const bool stale=structureIntentInclude_&&structureCatalogStale_;refresh->setEnabled(idle);
        refresh->setText(stale?tr("刷新当前目录"):tr("刷新结构"));refresh->setToolTip(stale?tr("只刷新当前已打开仓库的关联目录；不读取旧的所选工作树。") : QString());
    }
    if(auto *raw=structurePanel_->findChild<QCheckBox*>("repositoryStructureRaw"))raw->setEnabled(current);
    if(auto *filter=structurePanel_->findChild<QLineEdit*>("repositoryStructureFilter"))filter->setEnabled(current);
    if(auto *raw=structurePanel_->findChild<QPushButton*>("repositoryStructureProbeReceipt"))raw->setEnabled(current);
    if(auto *copy=structurePanel_->findChild<QPushButton*>("repositoryStructureCopy")){
        auto *table=structurePanel_->findChild<QTableWidget*>("repositoryStructureRows");const int row=table?table->currentRow():-1;
        auto *item=row>=0?table->item(row,1):nullptr;copy->setEnabled(current&&row>=0&&!table->isRowHidden(row)&&!table->selectedItems().isEmpty()&&item&&item->isSelected());
    }
    if(auto *copy=structurePanel_->findChild<QAction*>("repositoryStructureCopyRegistration")){
        // The visible registration catalog is an earlier scoped observation,
        // not the selected result. It can be copied without probing a path.
        auto *table=structurePanel_->findChild<QTableWidget*>("repositoryStructureWorktrees");const int row=table?table->currentRow():-1;
        auto *item=table?table->currentItem():nullptr;copy->setEnabled(catalog&&row>=0&&!table->isRowHidden(row)&&item&&item->row()==row&&item->isSelected()&&!item->text().isEmpty());
    }
}
void MainWindow::showRepositoryOverview(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready())return;
    if(!repositoryStructureScope()){
        retireRepositoryStructure(true);structureTree_=repo_.tree_id();structureRepo_=repo_.repo_id();structureHead_=repo_.head_oid();
        pages_->setCurrentWidget(structurePage_);
    }else if(structurePanel_){
        // The top retry means the already trusted current repository, not
        // an implicit query of a different registered worktree.
        auto *rows=structurePanel_->findChild<QTableWidget*>("repositoryStructureWorktrees");
        auto *include=structurePanel_->findChild<QCheckBox*>("repositoryStructureInclude");
        if(rows&&include){
            QSignalBlocker a(rows),b(include);include->setChecked(true);rows->clearSelection();rows->setCurrentCell(-1,-1);
            for(int i=0;i<rows->rowCount();++i){auto *item=rows->item(i,0);if(item&&item->data(Qt::UserRole+1).toBool()){rows->setCurrentCell(i,0);rows->selectRow(i);break;}}
        }
        structureIntentKey_.clear();structureCurrentPath_=true;structureSelectable_=false;structureIntentInclude_=true;
        if(auto *selection=structurePanel_->findChild<QPlainTextEdit*>("repositoryStructureSelection")){
            const auto path=visiblePath(qs(repo_.root()));selection->setPlainText(path);selection->setToolTip(QStringLiteral("<qt>%1</qt>").arg(path.toHtmlEscaped()));selection->setAccessibleDescription(path);
        }
    }
    requestRepositoryStructure(true);
}
void MainWindow::requestRepositoryStructure(bool include,const QByteArray &key,bool trusted){
    if(!repositoryStructureScope()||active_||pending_||include!=structureIntentInclude_||
       (!key.isEmpty()&&(!trusted||!include||!structureSelectable_||structureIntentKey_!=key||!repositoryStructureCatalogCurrent())))return;
    if(!key.isEmpty()){
        bool seen=false;for(const auto &entry:structureCatalog_->entries())if(entry.path_key()==key.toStdString()&&!entry.prunable()&&(!entry.bare()||structureCatalog_->catalog_snapshot().empty()))seen=true;if(!seen)return;
    }else if(structureCatalog_)structureCatalogStale_=true;
    // Keep actual selection controls visible during the pending query. Only the
    // old result rows/receipt are retired; a changed selection may cancel the
    // owned request, but never implicitly issues a replacement request.
    retireRepositoryStructure(false);
    gitdock::v1::Request r;auto *q=r.mutable_repository_structure();
    q->set_tree_id(repo_.tree_id());q->set_include_worktrees(include);
    q->set_selected_path_key(key.constData(),size_t(key.size()));q->set_trust_selected(trusted);q->set_capture_probe_receipt(true);
    if(include&&key.isEmpty()&&!repo_.bare())q->set_capture_associated_catalog(true);
    else if(!key.isEmpty()&&structureCatalog_->catalog_snapshot().size()==32){q->set_capture_associated_catalog(true);q->set_associated_catalog_snapshot(structureCatalog_->catalog_snapshot());}
    if(!key.isEmpty())structureCatalogGeneration_=generation_+1;
    structureSubmitted_=*q;structureSubmittedEpoch_=structureEpoch_;structureRequest_=id_+1;structureGeneration_=generation_+1;structurePending_=true;
    structureStatus_->setText(key.isEmpty()?tr("正在核对当前仓库结构…"):tr("正在只读核对所选注册工作树…"));
    queue({Kind::RepositoryStructure,std::move(r)});
}
void MainWindow::showRepositoryStructure(const gitdock::v1::RepositoryStructure &r,const gitdock::v1::RepositoryStructureQuery &q){
    const auto pathOk=[](const std::string &p){return !p.empty()&&p.size()<=8192&&p.find('\0')==std::string::npos;};
    const bool valid=r.tree_id()==repo_.tree_id()&&r.common_dir()==repo_.common_dir()&&r.selected_path_key()==q.selected_path_key()
        &&r.observed_tree_id()==r.git_dir()&&pathOk(r.root())&&pathOk(r.git_dir())&&pathOk(r.common_dir())
        &&(r.index_path().empty()||pathOk(r.index_path()))&&(r.object_dir().empty()||pathOk(r.object_dir()))
        &&(!r.bare()||r.index_path().empty())&&r.linked()==(r.git_dir()!=r.common_dir())
        &&r.object_format()==repo_.object_format()&&(r.ref_storage().empty()||r.ref_storage()=="files"||r.ref_storage()=="reftable")
        &&(q.include_worktrees()||!r.has_associated());
    if(!valid){offline(tr("结构响应与当前仓库不一致，请重新打开。"));return;}
    bool preserveCatalog=false;
    if(r.has_associated()){
        const auto &a=r.associated();const bool token=!a.catalog_snapshot().empty();
        if(!validRepositoryStructureCatalogPage(a,0,token)||(token&&!q.capture_associated_catalog())){offline(tr("关联工作树范围不一致，请重新打开。"));return;}
        if(!q.associated_catalog_snapshot().empty()){
            if(!repositoryStructureCatalogCurrent()||!token||a.catalog_snapshot()!=q.associated_catalog_snapshot()||a.catalog_snapshot()!=structureCatalog_->catalog_snapshot()||a.total()!=structureCatalog_->total()||a.entries_size()>structureCatalog_->entries_size()){offline(tr("关联目录快照不一致；未应用所选结构。"));return;}
            for(int i=0;i<a.entries_size();++i)if(a.entries(i).SerializeAsString()!=structureCatalog_->entries(i).SerializeAsString()){offline(tr("关联目录首屏与已加载快照不一致。"));return;}
            preserveCatalog=true;
        }
        if(!q.selected_path_key().empty()){
            const auto &entries=preserveCatalog?structureCatalog_->entries():a.entries();bool seen=false;for(const auto &e:entries)if(e.path_key()==q.selected_path_key()&&!e.prunable())seen=true;
            if(!seen){offline(tr("关联路径不在已观察列表。"));return;}
        }
        if(!preserveCatalog)structureCatalog_=a;
    }else if(!q.selected_path_key().empty()){offline(tr("无法核对选中的关联工作树。"));return;}
    else structureCatalog_.reset();
    structureCatalogGeneration_=generation_;structureCatalogStale_=false;
    const auto unknown=tr("未知（本机探测不可用）");
    if(structurePanel_){structurePanel_->hide();structurePanel_->deleteLater();structurePanel_=nullptr;}
    structurePending_=false;structureReceipt_=true;structureResult_=r;
    if(!q.capture_probe_receipt()||!validRepositoryStructureProbeReceipt(r))structureResult_->clear_probe_receipt();
    auto *panel=new QWidget(structureHost_);structurePanel_=panel;structureHost_->layout()->addWidget(panel);
    auto *outer=new QVBoxLayout(panel);outer->setContentsMargins(0,0,0,0);
    auto *body=new QSplitter(Qt::Horizontal);body->setObjectName("repositoryStructureSplit");body->setChildrenCollapsible(false);outer->addWidget(body,1);
    auto *leftPane=new QWidget;auto *left=column(leftPane,6);left->setSpacing(4);
    auto *catalogHeader=new QHBoxLayout;catalogHeader->addWidget(label(tr("查询条件"),"section"));catalogHeader->addStretch();auto *catalogCount=label({},"info");catalogCount->setObjectName("repositoryStructureCatalogCount");catalogHeader->addWidget(catalogCount);
    auto *more=button(tr("加载更多"));more->setObjectName("repositoryStructureMore");more->hide();more->setEnabled(false);catalogHeader->addWidget(more);left->addLayout(catalogHeader);
    connect(more,&QPushButton::clicked,panel,[this,panel]{if(panel==structurePanel_)requestRepositoryStructureCatalogPage();});
    const auto rootName=QFileInfo(qs(r.root())).fileName();
    auto *rootLabel=new HeaderIdentityLabel(tr("仓库 / 工作树"),126);rootLabel->setObjectName("repositoryStructureObservedRoot");rootLabel->setProperty("shellCompactInfo",true);
    setHeaderIdentity(rootLabel,tr("仓库 / 工作树：%1").arg(rootName.isEmpty()?visiblePath(qs(r.root())):visiblePath(rootName)),qs(r.root()));left->addWidget(rootLabel);
    auto *modeRow=new QHBoxLayout;modeRow->addWidget(label(tr("视图")));auto *mode=new QComboBox;mode->setAccessibleName(tr("视图"));mode->addItem(tr("目录结构"));modeRow->addWidget(mode,1);left->addLayout(modeRow);
    auto *include=new QCheckBox(tr("包含关联工作树"));include->setObjectName("repositoryStructureInclude");include->setChecked(q.include_worktrees());left->addWidget(include);
    auto *raw=new QCheckBox(tr("显示已观察原始字段"));raw->setObjectName("repositoryStructureRaw");left->addWidget(raw);
    auto *associated=new QTableWidget(structureCatalog_?structureCatalog_->entries_size():0,2);
    associated->setObjectName("repositoryStructureWorktrees");
    associated->setHorizontalHeaderLabels({tr("注册路径"),tr("分支 / 状态")});associated->setSelectionBehavior(QAbstractItemView::SelectRows);
    associated->setSelectionMode(QAbstractItemView::SingleSelection);associated->setEditTriggers(QAbstractItemView::NoEditTriggers);
    associated->setAccessibleName(tr("关联工作树注册列表"));
    associated->verticalHeader()->hide();associated->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);
    associated->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Fixed);associated->setColumnWidth(1,118);
    const int associatedRow=std::max(42,2*associated->fontMetrics().lineSpacing()+12);
    associated->verticalHeader()->setDefaultSectionSize(associatedRow);associated->setMinimumHeight(84);
    associated->setMaximumHeight(std::max(132,2*associatedRow+associated->horizontalHeader()->sizeHint().height()+2));
    associated->setItemDelegate(new StructureWrapDelegate(associated,0));associated->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);
    associated->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);
    const auto records=structureCatalog_.value_or(gitdock::v1::WorktreeList{});
    if(structureCatalog_){for(int i=0;i<records.entries_size();++i)appendRepositoryStructureCatalogRow(associated,i,records.entries(i));
        if(records.truncated()&&records.catalog_snapshot().empty())left->addWidget(label(tr("仅有前 200 个注册项；续页不可用。")));
    }else if(q.include_worktrees())left->addWidget(label(tr("关联工作树探测未知；仍显示可观察的路径。")));
    associated->setContextMenuPolicy(Qt::ActionsContextMenu);
    auto *copyRegistration=new QAction(tr("复制完整显示路径或引用"),associated);copyRegistration->setObjectName("repositoryStructureCopyRegistration");
    copyRegistration->setShortcut(QKeySequence(QKeySequence::Copy));copyRegistration->setShortcutContext(Qt::WidgetShortcut);associated->addAction(copyRegistration);copyRegistration->setEnabled(false);
    auto registrationCell=[associated]()->QTableWidgetItem*{auto *cell=associated->currentItem();const int row=associated->currentRow();return row>=0&&!associated->isRowHidden(row)&&cell&&cell->row()==row&&cell->isSelected()&&!cell->text().isEmpty()?cell:nullptr;};
    auto updateRegistrationCopy=[this,panel,copyRegistration,registrationCell,include]{copyRegistration->setEnabled(panel==structurePanel_&&repositoryStructureCatalogCurrent()&&include->isChecked()&&registrationCell()!=nullptr);};
    connect(associated,&QTableWidget::itemSelectionChanged,panel,updateRegistrationCopy);
    connect(associated,&QTableWidget::currentCellChanged,panel,[updateRegistrationCopy](int,int,int,int){updateRegistrationCopy();});
    connect(copyRegistration,&QAction::triggered,panel,[this,panel,registrationCell,include]{if(panel==structurePanel_&&repositoryStructureCatalogCurrent()&&include->isChecked())if(auto *cell=registrationCell())QApplication::clipboard()->setText(cell->text());});
    // Keep the selection action above the independently scrollable records
    // when height is constrained. Help text may scroll, controls never vanish.
    auto *view=button(tr("查看选中工作树结构"));view->setObjectName("repositoryStructureSelect");view->setEnabled(false);left->addWidget(view);
    left->addWidget(associated);
    left->addWidget(label(tr("各工作树维护独立索引与 HEAD，可共享公共对象库。仅观察，不切换。"),"info"));left->addStretch();
    auto *leftScroll=new QScrollArea;leftScroll->setObjectName("repositoryStructureQueryScroll");leftScroll->setAccessibleName(tr("仓库结构查询条件"));
    leftScroll->setWidget(leftPane);leftScroll->setWidgetResizable(true);leftScroll->setFrameShape(QFrame::NoFrame);
    // Unlike the global tool sidebar, the query pane is not allowed to
    // demand the width of an arbitrary path or starve the result viewport.
    leftScroll->setMinimumWidth(214);leftScroll->setMaximumWidth(480);leftScroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAsNeeded);
    body->addWidget(leftScroll);new StructureCatalogSizing(associated,leftScroll);
    auto *rightPane=new QWidget;auto *right=column(rightPane,6);right->setSpacing(5);rightPane->setMinimumWidth(280);
    body->addWidget(rightPane);body->setStretchFactor(0,0);body->setStretchFactor(1,1);body->setSizes({300,540});new StructurePaneSizing(body);
    auto *infoHeading=new QHBoxLayout;infoHeading->addWidget(label(tr("仓库信息"),"section"));auto *infoCount=label({},"info");infoCount->setObjectName("repositoryStructureCount");infoHeading->addWidget(infoCount);infoHeading->addStretch();
    auto *filter=new QLineEdit;filter->setObjectName("repositoryStructureFilter");filter->setPlaceholderText(tr("筛选已观察信息"));filter->setClearButtonEnabled(true);filter->setMaximumWidth(180);infoHeading->addWidget(filter,1);
    auto *copy=button(tr("复制所选"));copy->setObjectName("repositoryStructureCopy");copy->setEnabled(false);infoHeading->addWidget(copy);right->addLayout(infoHeading);
    const QList<QPair<QString,QString>> values{
        {tr("仓库根目录"),visiblePath(qs(r.root()))},{tr("独立 Git 元数据目录"),visiblePath(qs(r.git_dir()))},
        {tr("公共目录"),visiblePath(qs(r.common_dir()))},{tr("索引路径"),r.bare()?tr("不适用（裸库）"):r.index_path().empty()?unknown:visiblePath(qs(r.index_path()))},
        {tr("主对象库目录"),r.object_dir().empty()?unknown:visiblePath(qs(r.object_dir()))},{tr("对象格式"),qs(r.object_format())},
        {tr("引用存储类型"),r.ref_storage().empty()?unknown:qs(r.ref_storage())},{tr("工作树类型"),r.bare()?tr("裸库"):r.linked()?tr("关联工作树"):tr("主工作树")}
    };
    infoCount->setText(QString::number(values.size()));
    auto *table=new QTableWidget(values.size(),3);table->setObjectName("repositoryStructureRows");
    table->setHorizontalHeaderLabels({tr("项目"),tr("位置或类型"),tr("状态")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setAccessibleName(tr("仓库结构实际信息"));table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->verticalHeader()->hide();table->verticalHeader()->setDefaultSectionSize(36);table->verticalHeader()->setMinimumSectionSize(30);
    table->horizontalHeader()->setSectionResizeMode(QHeaderView::Fixed);table->horizontalHeader()->setMinimumSectionSize(1);
    table->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);table->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);
    table->setItemDelegate(new StructureWrapDelegate(table,0));new StructureTableSizing(table,[this,panel]{return panel==structurePanel_&&repositoryStructureCurrent();});
    const QStringList fields{"root","git_dir","common_dir","index_path","object_dir","object_format","ref_storage","worktree_type"};
    const QString known=tr("已观察");
    const QStringList states{r.selected_path_key().empty()?tr("当前"):tr("所选"),known,known,
        r.bare()?tr("不适用"):r.index_path().empty()?tr("未知"):tr("工作树独立"),
        r.object_dir().empty()?tr("未知"):r.linked()?tr("共享主对象库"):known,known,
        r.ref_storage().empty()?tr("未知"):known,known};
    auto applyFilter=[this,panel,table,filter,infoCount]{if(panel!=structurePanel_||!repositoryStructureCurrent())return;int shown=0;const auto query=filter->text().trimmed();const int selected=table->currentRow();
        for(int i=0;i<table->rowCount();++i){bool visible=query.isEmpty();for(int j=0;j<table->columnCount()&&!visible;++j)visible=table->item(i,j)&&table->item(i,j)->text().contains(query,Qt::CaseInsensitive);table->setRowHidden(i,!visible);if(visible)++shown;}
        if(selected>=0&&table->isRowHidden(selected)){table->clearSelection();table->setCurrentCell(-1,-1);}
        infoCount->setText(query.isEmpty()?QString::number(table->rowCount()):tr("%1 / %2").arg(shown).arg(table->rowCount()));
    };
    connect(filter,&QLineEdit::textChanged,panel,applyFilter);
    auto populate=[this,panel,table,raw,values,fields,states,applyFilter]{if(panel!=structurePanel_||!repositoryStructureCurrent())return;for(int i=0;i<values.size();++i){
        table->setItem(i,0,new QTableWidgetItem(raw->isChecked()?fields[i]:values[i].first));auto *value=new QTableWidgetItem(values[i].second);
        value->setToolTip(QStringLiteral("<qt>%1</qt>").arg(values[i].second.toHtmlEscaped()));table->setItem(i,1,value);table->setItem(i,2,new QTableWidgetItem(states[i]));
    }applyFilter();};populate();connect(raw,&QCheckBox::toggled,panel,[populate]{populate();});
    right->addWidget(table,1);
    const auto selectedValue=[this,panel,table]()->QTableWidgetItem*{
        if(panel!=structurePanel_||!repositoryStructureCurrent())return nullptr;
        const int row=table->currentRow();if(row<0||table->isRowHidden(row)||table->selectedItems().isEmpty())return nullptr;
        auto *item=table->item(row,1);return item&&item->isSelected()?item:nullptr;
    };
    connect(table,&QTableWidget::itemSelectionChanged,panel,[copy,selectedValue]{copy->setEnabled(selectedValue()!=nullptr);});
    connect(copy,&QPushButton::clicked,panel,[selectedValue]{if(auto *item=selectedValue())QApplication::clipboard()->setText(item->text());});
    outer->addWidget(label(tr("查询命令（固定参数，不执行写入）")));
    auto *footer=new QHBoxLayout;auto *command=commandPreviewLabel("git rev-parse --absolute-git-dir / --git-common-dir / --git-path","repositoryStructureCommand");
    command->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Preferred);command->setWordWrap(true);command->setToolTip(command->text());footer->addWidget(command,1);
    auto *receiptButton=button(tr("脱敏回执"));receiptButton->setObjectName("repositoryStructureProbeReceipt");footer->addWidget(receiptButton);
    connect(receiptButton,&QPushButton::clicked,panel,[this,panel]{showRepositoryStructureProbeReceipt(panel);});
    auto *refresh=button(tr("刷新结构"),true);refresh->setObjectName("repositoryStructureRefresh");footer->addWidget(refresh);outer->addLayout(footer);
    const auto intent=[this,panel,associated,include]{
        const int i=associated->currentRow();const auto selected=associated->selectionModel()->selectedRows();std::tuple<QByteArray,bool,bool> value{};
        if(panel!=structurePanel_||!structureCatalog_||i<0||i>=structureCatalog_->entries_size()||selected.size()!=1||selected.first().row()!=i||!associated->item(i,0))return value;
        const auto &e=structureCatalog_->entries(i);const QByteArray key(e.path_key().data(),qsizetype(e.path_key().size()));if(associated->item(i,0)->data(Qt::UserRole).toByteArray()!=key)return value;
        return std::make_tuple(key,include->isChecked()&&!e.prunable()&&(!e.bare()||structureCatalog_->catalog_snapshot().empty())&&QString::fromUtf8(key).toUtf8()==key&&QDir::isAbsolutePath(QString::fromUtf8(key)),e.current_path());
    };
    // Initial row is merely the current/observed registration. Later input
    // changes retire the selected receipt before any replacement is allowed.
    for(int i=0;i<records.entries_size();++i){
        const auto &entry=records.entries(i);
        if((q.selected_path_key().empty()&&entry.current_path())||(!q.selected_path_key().empty()&&entry.path_key()==q.selected_path_key())){
            associated->setCurrentCell(i,0);associated->selectRow(i);
            associated->scrollToItem(associated->item(i,0),QAbstractItemView::EnsureVisible);break;
        }
    }
    std::tie(structureIntentKey_,structureSelectable_,structureCurrentPath_)=intent();structureIntentInclude_=include->isChecked();
    auto *selection=new QPlainTextEdit;selection->setObjectName("repositoryStructureSelection");selection->setAccessibleName(tr("所选注册目录（尚需明确探测）"));selection->setReadOnly(true);selection->setWordWrapMode(QTextOption::WrapAnywhere);selection->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);selection->setSizeAdjustPolicy(QAbstractScrollArea::AdjustIgnored);selection->setMinimumHeight(48);selection->setMaximumHeight(78);left->insertWidget(left->indexOf(associated)+1,selection);
    auto updateSelection=[this,selection]{const auto context=structureIntentKey_.isEmpty()?tr("当前打开仓库"):visiblePath(QString::fromUtf8(structureIntentKey_));
        selection->setPlainText(context);selection->setToolTip(QStringLiteral("<qt>%1</qt>").arg(context.toHtmlEscaped()));selection->setAccessibleDescription(context);
    };updateSelection();
    auto changed=[this,panel,include,intent,updateSelection]{
        if(panel!=structurePanel_||!repositoryStructureScope())return;
        auto [key,eligible,currentPath]=intent();const bool with=include->isChecked();
        if(key==structureIntentKey_&&eligible==structureSelectable_&&currentPath==structureCurrentPath_&&with==structureIntentInclude_)return;
        structureIntentKey_=key;structureSelectable_=eligible;structureCurrentPath_=currentPath;structureIntentInclude_=with;
        retireRepositoryStructure(false);
        if(panel!=structurePanel_||!repositoryStructureScope())return;
        updateSelection();updateRepositoryStructureControls();
    };
    connect(associated,&QTableWidget::itemSelectionChanged,panel,changed);
    connect(associated,&QTableWidget::currentCellChanged,panel,[changed](int,int,int,int){changed();});
    connect(include,&QCheckBox::toggled,panel,changed);
    const auto expectedTree=r.tree_id();
    const auto originalKey=QByteArray(q.selected_path_key().data(),qsizetype(q.selected_path_key().size()));
    const bool originalTrust=q.trust_selected();
    connect(refresh,&QPushButton::clicked,panel,[this,panel,include,originalKey,originalTrust,expectedTree,view]{
        if(panel!=structurePanel_||!repositoryStructureScope()||active_||pending_||repo_.tree_id()!=expectedTree)return;
        // A stale catalog cannot authorize the old selected worktree. The
        // explicit footer refresh is visibly a fresh current-root directory.
        if(include->isChecked()&&structureCatalogStale_){showRepositoryOverview();return;}
        // Previously consented same selected result can be refreshed. A
        // retired or changed linked selection always needs fresh explicit trust.
        if(repositoryStructureCurrent()&&(originalKey.isEmpty()||structureIntentKey_==originalKey))
            requestRepositoryStructure(include->isChecked(),include->isChecked()?originalKey:QByteArray(),include->isChecked()&&originalTrust);
        else if(!include->isChecked()||structureIntentKey_.isEmpty()||structureCurrentPath_)
            requestRepositoryStructure(include->isChecked());
        else if(view->isEnabled())view->click();
    });
    connect(view,&QPushButton::clicked,panel,[this,panel,expectedTree]{
        if(panel!=structurePanel_||!repositoryStructureCatalogCurrent()||!structureSelectable_||active_||pending_||repo_.tree_id()!=expectedTree)return;
        const auto selected=structureIntentKey_;const auto epoch=structureEpoch_,gen=generation_;
        QMessageBox trust(QMessageBox::Question,tr("确认关联工作树来源"),tr("只读探测此注册目录：%1。不会切换当前工作树或执行写入。").arg(visiblePath(QString::fromUtf8(selected))),QMessageBox::Yes|QMessageBox::Cancel,this);
        trust.setTextFormat(Qt::PlainText);trust.setDefaultButton(QMessageBox::Cancel);
        if(trust.exec()==QMessageBox::Yes&&panel==structurePanel_&&repositoryStructureCatalogCurrent()&&!active_&&!pending_&&repo_.tree_id()==expectedTree&&
           generation_==gen&&structureEpoch_==epoch&&structureSelectable_&&structureIntentInclude_&&structureIntentKey_==selected)
            requestRepositoryStructure(true,selected,true);
    });
    updateRepositoryStructureControls();
    structureStatus_->setText(tr("已重新核对真实仓库路径。未知能力不猜测；当前仓库未切换。"));
    setStatus(tr("仓库结构已读取（只读）"));
}
void MainWindow::browseSubmodules(){
    if(!hasRepo_||active_||repo_.head_oid().empty())return;
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request r;auto *q=r.mutable_submodule_list();
    q->set_tree_id(repo_.tree_id());q->set_oid(repo_.head_oid());queue({Kind::SubmoduleList,std::move(r)});
}
void MainWindow::showSubmodules(const gitdock::v1::SubmoduleList &list,const QByteArray &selectedPath){
    if(list.oid()!=repo_.head_oid()||list.tree_id()!=repo_.tree_id())return;const auto generation=generation_;const auto len=repo_.object_format()=="sha256"?64u:40u;
    if(list.total()>20000||list.entries_size()!=static_cast<int>(std::min(200u,list.total()))||list.truncated()!=(list.total()>200)){
        offline(tr("子模块记录范围不一致，请重新打开仓库。"));return;}
    QSet<QByteArray> seen;
    for(const auto &entry:list.entries()){
        const QByteArray key(entry.path_key().data(),static_cast<qsizetype>(entry.path_key().size()));const auto &id=entry.recorded_oid();
        if(key.isEmpty()||key.size()>4096||key.contains('\0')||seen.contains(key)||id.size()!=len||
            id.find_first_not_of("0123456789abcdef")!=std::string::npos||id.find_first_not_of('0')==std::string::npos){
            offline(tr("子模块记录对象不一致，请重新打开仓库。"));return;}seen.insert(key);
    }
    if(!selectedPath.isEmpty()&&!seen.contains(selectedPath)){setStatus(tr("选定子模块不在固定父仓库记录中。"));return;}
    QDialog dialog(this);dialog.setWindowTitle(tr("固定 HEAD 子模块记录"));dialog.resize(900,540);auto *layout=column(&dialog,16);
    QString summary=tr("固定 HEAD：%1\n已记录 %2 个 gitlink。这里只显示提交树中的路径和对象标识，不读取子模块目录、远程 URL 或当前检出状态，不执行初始化或更新。")
        .arg(qs(list.oid())).arg(list.total());if(list.truncated())summary+=tr(" 仅显示前 200 项。");layout->addWidget(label(summary));setStatus(summary);
    auto *table=new QTableWidget(list.entries_size(),2,&dialog);table->setObjectName("componentSubmoduleRows");table->setAccessibleName(tr("提交子模块记录"));table->setHorizontalHeaderLabels({tr("路径"),tr("记录的提交对象")});
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);table->setColumnWidth(1,300);
    for(int i=0;i<list.entries_size();++i){table->setItem(i,0,new QTableWidgetItem(qs(list.entries(i).display_path())));
        auto *oid=new QTableWidgetItem(qs(list.entries(i).recorded_oid()));oid->setToolTip(oid->text());table->setItem(i,1,oid);}
    layout->addWidget(table,1);auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);auto *copy=buttons->addButton(tr("复制完整对象标识"),QDialogButtonBox::ActionRole);copy->setEnabled(false);
    auto selected=[&]{return table->currentRow()>=0&&table->currentRow()<list.entries_size()&&!table->selectedItems().isEmpty();};
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&]{copy->setEnabled(selected());});
    connect(copy,&QPushButton::clicked,&dialog,[&]{if(selected())QApplication::clipboard()->setText(qs(list.entries(table->currentRow()).recorded_oid()));});
    connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    if(!selectedPath.isEmpty())for(int i=0;i<list.entries_size();++i)if(QByteArray::fromStdString(list.entries(i).path_key())==selectedPath){table->setCurrentCell(i,0);table->selectRow(i);table->scrollToItem(table->item(i,0));break;}
    dialog.exec();
    if(hasRepo_&&!active_&&generation_==generation&&repo_.tree_id()==list.tree_id()&&repo_.head_oid()==list.oid()){
        if(selected()){const auto key=QByteArray::fromStdString(list.entries(table->currentRow()).path_key());if(key==selectedPath||selectedPath.isEmpty()){componentModules_=list;componentModulePath_=key;}}
        else if(selectedPath.isEmpty()){componentModules_.reset();componentModulePath_.clear();}
    }
}
void MainWindow::startBisectDraft(){
    if(!hasRepo_||active_||repo_.shallow())return;
    leavePreview();pages_->setCurrentWidget(historyPage_);
    const auto tree=repo_.tree_id();
    if(bisectSessions_.contains(qs(tree))){gitdock::v1::Request r;*r.mutable_bisect_draft()=bisectSessions_.value(qs(tree));queue({Kind::BisectDraft,std::move(r)});return;}
    showBisectBoundary();
}
void MainWindow::showBisectBoundary(const gitdock::v1::BisectDraft *review){
    const auto tree=repo_.tree_id();const auto selectedGeneration=generation_;
    if(!hasRepo_||active_||pages_->currentWidget()!=historyPage_)return;
    if(review&&(!review->explicitly_review_save_scope()||review->tree_id()!=tree||!bisectBoundary_||bisectBoundaryGeneration_!=selectedGeneration||
        review->good_oid()!=bisectBoundary_->good_oid()||review->bad_oid()!=bisectBoundary_->bad_oid()))return;
    QDialog dialog(this);dialog.setWindowTitle(tr("二分定位：选择边界"));dialog.resize(review?1080:960,review?700:520);
    auto *layout=column(&dialog,20);
    layout->addWidget(label(tr("从已加载历史或固定分支尖端选择两个不同提交。正常提交必须是异常提交的祖先。")));
    auto *good=new QComboBox(&dialog);auto *bad=new QComboBox(&dialog);
    good->setAccessibleName(tr("已知正常提交"));bad->setAccessibleName(tr("已知异常提交"));
    QSet<QString> seen;
    auto add=[&](const std::string &oid,const QString &name){auto id=qs(oid);if(id.isEmpty()||seen.contains(id))return;
        seen.insert(id);for(auto *box:{good,bad})box->addItem(id.left(12)+"  "+name,id);};
    for(int i=0;i<model_.rowCount();++i)if(auto *r=model_.revision(i))add(r->oid(),qs(r->subject()));
    add(repo_.head_oid(),tr("打开时 HEAD"));for(const auto &b:repo_.branches())add(b.oid(),qs(b.name()));
    if(good->count()<2){setStatus(tr("至少需要两个不同提交。请先加载提交历史。"));return;}
    good->setCurrentIndex(1);
    if(bisectBoundary_&&bisectBoundaryGeneration_==selectedGeneration&&bisectBoundary_->tree_id()==tree){
        const auto g=good->findData(qs(bisectBoundary_->good_oid())),b=bad->findData(qs(bisectBoundary_->bad_oid()));
        if(g>=0&&b>=0){good->setCurrentIndex(g);bad->setCurrentIndex(b);}
        else if(review){setStatus(tr("所选二分边界已不在当前历史中；请重新选择。"));return;}
    }
    auto *columns=new QSplitter(Qt::Horizontal);columns->setObjectName("bisectBoundarySplit");auto *paramPane=new QWidget;auto *params=column(paramPane,14);params->addWidget(label(tr("参数配置 · git bisect"),"section"));
    params->addWidget(label(tr("已知异常（bad）")));bad->setObjectName("bisectBad");params->addWidget(bad);params->addWidget(label(tr("已知正常（good）")));good->setObjectName("bisectGood");params->addWidget(good);params->addStretch();columns->addWidget(paramPane);
    auto *protectionPane=new QWidget;auto *protection=column(protectionPane,14);protection->addWidget(label(tr("工作区保护与命令预览"),"section"));
    auto *protectionState=label(tr("真实工作区是否干净、哪些文件需保存尚未核验。没有任何自动贮藏、检出或 Git bisect 会话启动。"),"info");protectionState->setObjectName("bisectProtectionState");protection->addWidget(protectionState);
    auto *reviewFiles=button(tr("核对需保存的文件（只读）"));reviewFiles->setObjectName("bisectReviewFiles");reviewFiles->setToolTip(tr("先验证所选边界；单独核对实际索引，严格受支持范围另读取工作区，不贮藏、不检出。"));protection->addWidget(reviewFiles);
    auto *blockers=new QTableWidget(0,2,&dialog);blockers->setObjectName("bisectBlockingFiles");blockers->setHorizontalHeaderLabels({tr("实际路径"),tr("阻塞原因")});blockers->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);blockers->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);blockers->setEditTriggers(QAbstractItemView::NoEditTriggers);blockers->setSelectionBehavior(QAbstractItemView::SelectRows);blockers->setMinimumHeight(150);protection->addWidget(blockers,1);blockers->hide();
    QMap<QByteArray,QPair<QString,QStringList>> rows;
    bool rawVerified=false,indexVerified=false,reviewValid=true,reviewCurrent=review!=nullptr;
    const auto addRow=[&](const std::string &key,const std::string &name,const QStringList &reasons){
        if(key.empty()||key.size()>4096||key.find('\0')!=std::string::npos||name.empty()||reasons.isEmpty()){reviewValid=false;return;}
        const QByteArray id=QByteArray::fromStdString(key);if(rows.contains(id)){reviewValid=false;return;}
        rows.insert(id,{qs(name),reasons});
    };
    if(review){
        if(review->has_observed_staged_blockers()){
            const auto &v=review->observed_staged_blockers();
            indexVerified=v.tree_id()==tree&&v.head_oid()==repo_.head_oid()&&v.snapshot_id().size()==64&&v.snapshot_id().find_first_not_of("0123456789abcdef")==std::string::npos;
            if(!indexVerified)reviewValid=false;
        }
        if(review->has_observed_raw_blockers()){
            const auto &v=review->observed_raw_blockers();unsigned staged=0,modified=0,missing=0,untracked=0;
            rawVerified=v.tree_id()==tree&&v.head_oid()==repo_.head_oid()&&v.object_format()==repo_.object_format()&&v.independently_rechecked()&&v.tracked_count()<=32&&v.untracked_count()<=128;
            for(const auto &p:v.paths()){
                QStringList reasons;if(p.staged()){++staged;reasons<<tr("已暂存");}if(p.modified()){++modified;reasons<<tr("未暂存修改");}if(p.missing()){++missing;reasons<<tr("工作文件缺失");}if(p.untracked()){++untracked;reasons<<tr("未跟踪");}
                addRow(p.path_key(),p.display_path(),reasons);
            }
            if(!rawVerified||staged!=v.staged_count()||modified!=v.modified_count()||missing!=v.missing_count()||untracked!=v.untracked_count()||modified+missing>v.tracked_count())reviewValid=false;
        }else if(indexVerified){
            for(const auto &p:review->observed_staged_blockers().files())addRow(p.path_key(),p.display_path(),{tr("已暂存")});
        }
        if(!reviewValid){offline(tr("二分工作区阻塞证据不一致，请重新打开仓库。"));return;}
        for(auto i=rows.cbegin();i!=rows.cend();++i){
            const int row=blockers->rowCount();blockers->insertRow(row);auto *path=new QTableWidgetItem(i.value().first);path->setData(Qt::UserRole,i.key());path->setToolTip(i.value().first.toHtmlEscaped());blockers->setItem(row,0,path);blockers->setItem(row,1,new QTableWidgetItem(i.value().second.join(tr("、"))));
        }
        blockers->show();
        protectionState->setText(!rows.isEmpty()?tr("停在起点：观察到 %1 个阻塞路径。没有安全保存授权，未启动二分。%2").arg(rows.size()).arg(rawVerified?tr("严格原始范围已独立核对，忽略文件未检查。"):tr("仅已暂存范围已核对；未暂存与未跟踪状态仍未知。")):
            rawVerified?tr("严格原始范围未观察到非忽略变更；忽略文件未检查，安全保存与实际启动仍未开放。"):
            indexVerified?tr("索引未观察到暂存变更；未暂存与未跟踪仍未知。不能确认工作区干净或启动。"):
            tr("实际工作区与索引无法在支持范围核对；状态未知。不能确认干净、保存或启动。"));
    }
    auto *args=commandPreviewLabel({},"bisectCommandPreview");args->setMinimumHeight(72);auto *argsPane=commandPreviewPane(args,"bisectCommandPreviewScroll");protection->addWidget(argsPane);auto *copy=button(tr("仅复制命令"));copy->setObjectName("bisectCopyCommand");protection->addWidget(copy);
    auto *start=blocked(tr("贮藏并开始（尚未开放）"));start->setObjectName("bisectStartBlocked");protection->addStretch();columns->addWidget(protectionPane);columns->setSizes({470,430});layout->addWidget(columns,1);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&dialog);buttons->addButton(start,QDialogButtonBox::ActionRole);auto *go=buttons->addButton(tr("计算候选提交"),QDialogButtonBox::AcceptRole);
    auto update=[=,&reviewCurrent]{const bool different=good->currentData()!=bad->currentData();go->setEnabled(different);copy->setEnabled(different);reviewFiles->setEnabled(different&&!repo_.bare());args->setText(different?QStringLiteral("git bisect start %1 %2").arg(bad->currentData().toString(),good->currentData().toString()):tr("请选择不同的边界。"));argsPane->horizontalScrollBar()->setValue(0);
        if(reviewCurrent&&(good->currentData().toString()!=qs(review->good_oid())||bad->currentData().toString()!=qs(review->bad_oid()))){reviewCurrent=false;blockers->setRowCount(0);blockers->hide();protectionState->setText(tr("边界已变化；原阻塞观察已失效，请重新核对。未启动。"));}
    };
    bool inspect=false;connect(reviewFiles,&QPushButton::clicked,&dialog,[&]{if(reviewFiles->isEnabled()){inspect=true;dialog.accept();}});
    connect(copy,&QPushButton::clicked,&dialog,[=]{if(copy->isEnabled())QApplication::clipboard()->setText(args->text());});update();
    connect(good,&QComboBox::currentIndexChanged,&dialog,update);connect(bad,&QComboBox::currentIndexChanged,&dialog,update);
    connect(buttons,&QDialogButtonBox::accepted,&dialog,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    const bool accepted=dialog.exec()==QDialog::Accepted;
    if(!hasRepo_||active_||repo_.tree_id()!=tree||generation_!=selectedGeneration||pages_->currentWidget()!=historyPage_)return;
    if(good->currentData()==bad->currentData())return;
    gitdock::v1::Request r;auto *q=r.mutable_bisect_draft();q->set_tree_id(tree);
    q->set_good_oid(utf8(good->currentData().toString()));q->set_bad_oid(utf8(bad->currentData().toString()));
    bisectBoundary_=*q;bisectBoundaryGeneration_=selectedGeneration;
    if(!accepted)return;
    q->set_explicitly_review_save_scope(inspect);
    // queue() advances generation exactly once; retain the exact selected
    // bounds only for this requested read-only blocker receipt.
    if(inspect)bisectBoundaryGeneration_=generation_+1;
    queue({inspect?Kind::BisectBoundaryReview:Kind::BisectDraft,std::move(r)});
}
void MainWindow::showBisectDraft(const gitdock::v1::BisectDraft &d){
    const auto id=qs(d.candidate_oid());const int len=repo_.object_format()=="sha256"?64:40;
    if(id.size()!=len||d.count()==0||d.count()>10000||!std::all_of(id.begin(),id.end(),[](QChar c){
        return (c>=QLatin1Char('0')&&c<=QLatin1Char('9'))||(c>=QLatin1Char('a')&&c<=QLatin1Char('f'));}))return;
    const auto gen=generation_;auto validOid=[len](const std::string&v){return v.size()==static_cast<size_t>(len)&&v.find_first_not_of("0123456789abcdef")==std::string::npos;};
    QSet<QString> unique;QStringList range;for(const auto &v:d.range_oids()){if(!validOid(v)||unique.contains(qs(v))){offline(tr("二分范围不一致"));return;}unique.insert(qs(v));range<<qs(v);}
    if(d.range_oids_size()>500||(!range.isEmpty()&&(range.size()!=static_cast<int>(d.count())||range.last()!=qs(d.bad_oid())))||d.skipped_oids_size()>100||d.possible_oids_size()>500){offline(tr("二分范围不一致"));return;}
    for(const auto &v:d.skipped_oids())if(!unique.contains(qs(v))||v==d.bad_oid()){offline(tr("跳过范围不一致"));return;}
    if((d.ambiguous()&&(d.possible_oids_size()!=range.size()||d.candidate_oid()!=d.bad_oid()))||(!d.ambiguous()&&d.possible_oids_size())){offline(tr("二分终态不一致"));return;}
    for(int i=0;i<d.possible_oids_size();++i)if(qs(d.possible_oids(i))!=range[i]){offline(tr("二分候选不一致"));return;}
    if(!bisectSessions_.contains(qs(d.tree_id()))&&bisectSessions_.size()>=16)bisectSessions_.erase(bisectSessions_.begin());
    auto &session=bisectSessions_[qs(d.tree_id())];session.set_tree_id(d.tree_id());session.set_good_oid(d.good_oid());session.set_bad_oid(d.bad_oid());session.clear_skipped_oids();for(const auto &v:d.skipped_oids())session.add_skipped_oids(v);
    QDialog dialog(this);dialog.setWindowTitle(tr("二分定位草稿（只读）"));auto *layout=column(&dialog,20);
    layout->addWidget(label(tr("范围内共 %1 个提交（包含异常端点，不含正常提交及其祖先）。").arg(d.count())));
    if(d.ambiguous()){QStringList possible;for(const auto &v:d.possible_oids())possible<<qs(v);layout->addWidget(label(tr("跳过导致无法唯一定位；可能异常提交：\n%1").arg(possible.join('\n'))));}
    layout->addWidget(label(d.ambiguous()?tr("无法唯一定位。"):d.count()==1?tr("范围只剩已知异常提交；结论取决于你的边界判断。"):tr("建议下一次独立验证的候选提交：")));
    auto *oidLabel=label(id);oidLabel->setTextInteractionFlags(Qt::TextSelectableByMouse);layout->addWidget(oidLabel);
    layout->addWidget(label(tr("未检出、未运行测试，也未创建 Git bisect 会话。")));
    int mark=0;
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);buttons->addButton(tr("查看候选提交详情"),QDialogButtonBox::AcceptRole);
    auto *finish=buttons->addButton(tr("结束草稿"),QDialogButtonBox::ActionRole);connect(finish,&QPushButton::clicked,&dialog,[&]{mark=4;dialog.accept();});
    if(d.linear()&&d.count()>1&&!d.ambiguous()){
        layout->addWidget(label(tr("若已在其他环境验证候选提交，可用验证结果缩小此草稿范围。")));
        auto *normal=buttons->addButton(tr("已验证正常"),QDialogButtonBox::ActionRole);
        auto *broken=buttons->addButton(tr("已验证异常"),QDialogButtonBox::ActionRole);
        if(!range.isEmpty()&&d.skipped_oids_size()<100){auto *skip=buttons->addButton(tr("跳过候选"),QDialogButtonBox::ActionRole);connect(skip,&QPushButton::clicked,&dialog,[&]{mark=3;dialog.accept();});}
        connect(normal,&QPushButton::clicked,&dialog,[&]{mark=1;dialog.accept();});connect(broken,&QPushButton::clicked,&dialog,[&]{mark=2;dialog.accept();});
    }else if(!d.linear())layout->addWidget(label(tr("此范围含合并提交，仅展示候选；不简化多个分支的判定。")));
    connect(buttons,&QDialogButtonBox::accepted,&dialog,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=d.tree_id()||gen!=generation_||pages_->currentWidget()!=historyPage_)return;
    if(mark==4){bisectSessions_.remove(qs(d.tree_id()));setStatus(tr("已结束只读定位草稿，无需恢复分支。"));return;}
    if(!mark){openListedDetail(id);return;}
    gitdock::v1::Request r;auto *q=r.mutable_bisect_draft();q->set_tree_id(d.tree_id());
    q->set_good_oid(mark==1?d.candidate_oid():d.good_oid());q->set_bad_oid(mark==2?d.candidate_oid():d.bad_oid());
    const auto candidateIndex=range.indexOf(id);for(const auto &v:d.skipped_oids()){auto i=range.indexOf(qs(v));if(mark==3||(mark==1&&i>candidateIndex)||(mark==2&&i<candidateIndex))q->add_skipped_oids(v);}
    if(mark==3)q->add_skipped_oids(d.candidate_oid());
    bisectSessions_[qs(d.tree_id())]=*q;queue({Kind::BisectDraft,std::move(r)});
}

void MainWindow::compareBranches(){
    if(!hasRepo_||active_)return;
    leavePreview();pages_->setCurrentWidget(historyPage_);
    QDialog dialog(this);dialog.setWindowTitle(tr("本地分支比较（只读）"));dialog.resize(680,280);
    auto *layout=column(&dialog,20);layout->addWidget(label(tr("选择打开仓库时固定的 HEAD 或分支尖端。左侧独有、右侧独有意味着各自可达而另一侧不可达的提交数。不会执行合并。")));
    auto *left=new QComboBox(&dialog);auto *right=new QComboBox(&dialog);left->setAccessibleName(tr("左侧分支"));right->setAccessibleName(tr("右侧分支"));
    if(!repo_.head_oid().empty())for(auto *combo:{left,right})combo->addItem(tr("打开时 HEAD (%1)").arg(qs(repo_.head_oid()).left(12)),qs(repo_.head_oid()));
    for(const auto &b:repo_.branches())for(auto *combo:{left,right})combo->addItem(tr("%1 (%2)").arg(qs(b.name()),qs(b.oid()).left(12)),qs(b.oid()));
    if(left->count()<2){setStatus(tr("至少需要两个已知的本地分支或 HEAD 尖端才能比较。"));return;}
    if(right->count()>1)right->setCurrentIndex(1);
    layout->addWidget(label(tr("左侧")));layout->addWidget(left);layout->addWidget(label(tr("右侧")));layout->addWidget(right);
    if(repo_.branches_truncated())layout->addWidget(label(tr("仅提供已读取的前 100 个本地分支。")));
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&dialog);buttons->addButton(tr("开始比较"),QDialogButtonBox::AcceptRole);
    connect(buttons,&QDialogButtonBox::accepted,&dialog,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    const auto tree=repo_.tree_id();
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree)return;
    gitdock::v1::Request r;auto *q=r.mutable_branch_comparison();q->set_tree_id(tree);
    q->set_left_oid(utf8(left->currentData().toString()));q->set_right_oid(utf8(right->currentData().toString()));
    queue({Kind::BranchComparison,std::move(r)});
}
void MainWindow::queryBranchSelection(){
    branchSelection_.Clear();if(branchSelectionStatus_)branchSelectionStatus_->setText(tr("选择分支以查看本地详情；选择不会切换分支。"));updateControls();
    if(!hasRepo_||!branches_||!branches_->currentItem()||repo_.head_oid().empty()||repo_.bare()||!repo_.sequence().empty())return;
    const auto *item=branches_->currentItem();const auto ref=utf8(item->data(Qt::UserRole+1).toString()),oid=utf8(item->data(Qt::UserRole).toString());
    if(ref.empty()||oid.empty())return;
    if(active_&&active_->kind!=Kind::BranchSelection){branchSelectionStatus_->setText(tr("其他任务处理中；完成后复核所选分支。"));return;}
    gitdock::v1::Request r;auto *q=r.mutable_branch_selection();q->set_tree_id(repo_.tree_id());q->set_selected_ref(ref);q->set_expected_tip_oid(oid);q->set_expected_head_oid(repo_.head_oid());
    if(active_&&!pending_&&!cancelSent_&&active_->request.branch_selection().SerializeAsString()==q->SerializeAsString())return;
    branchSelectionStatus_->setText(tr("正在复核 %1 的本地详情与工作树占用…").arg(qs(ref)));queue({Kind::BranchSelection,std::move(r)});
}
void MainWindow::showBranchSelection(const gitdock::v1::BranchSelectionResult &v){
    const auto *item=branches_->currentItem();const auto &q=v.selection();
    if(!hasRepo_||!item||q.tree_id()!=repo_.tree_id()||q.expected_head_oid()!=repo_.head_oid()||v.current_oid()!=repo_.head_oid()||v.current_ref()!=repo_.head_ref()||qs(q.selected_ref())!=item->data(Qt::UserRole+1).toString()||qs(q.expected_tip_oid())!=item->data(Qt::UserRole).toString()||
       v.selected_is_current()!=(q.selected_ref()==v.current_ref())||v.occupied_elsewhere()!=(v.occupied_worktrees_size()>0)||v.occupied_worktrees_size()>200)return;
    for(const auto &w:v.occupied_worktrees())if(w.current_path()||w.branch()!=q.selected_ref()||w.head_oid()!=q.expected_tip_oid()||w.path_key().empty())return;
    QString upstream=v.upstream_state()=="none"?tr("无配置"):v.upstream_state()=="missing"?tr("跟踪引用缺失：%1").arg(qs(v.upstream_ref())):v.upstream_state()=="unsupported"?tr("不支持的配置/符号映射"):v.upstream_state()=="local_tracking"&&v.upstream_counts_known()?tr("%1 · 领先 %2 / 落后 %3").arg(qs(v.upstream_ref())).arg(v.ahead()).arg(v.behind()):QString();
    if(upstream.isEmpty()||(v.upstream_state()!="local_tracking"&&v.upstream_counts_known())||(v.upstream_counts_known()&&v.upstream_oid().size()!=q.expected_tip_oid().size()))return;
    branchSelection_=v;branchManagementGeneration_=generation_;QStringList occupied;for(const auto &w:v.occupied_worktrees())occupied<<qs(w.display_path())+(w.locked()||w.prunable()?tr("（锁定/失效）"):QString());
    branchSelectionStatus_->setText(tr("当前：%1\n所选：%2%3\n最新：%4 · %5\n%6\n相对当前：领先 %7 / 落后 %8\n上游：%9\n最后抓取：未知（仅本地引用）\n工作树：%10")
      .arg(v.current_ref().empty()?tr("分离 HEAD"):qs(v.current_ref()),qs(q.selected_ref()),v.selected_is_current()?tr("（当前）"):QString(),qs(q.expected_tip_oid()).left(12),QDateTime::fromSecsSinceEpoch(v.latest_commit_unix()).toString(Qt::ISODate),qs(v.latest_subject())).arg(v.selected_ahead_current()).arg(v.selected_behind_current()).arg(upstream,occupied.isEmpty()?tr("未发现其他占用"):occupied.join(", ")));
    updateControls();
}
void MainWindow::openSelectedBranchWorktree(){
    if(!branchSelectionOpen_->isEnabled()||!branchSelection_.has_selection()||active_)return;
    const auto view=branchSelection_;QStringList choices;std::vector<int> indices;
    for(int i=0;i<view.occupied_worktrees_size();++i){const auto &w=view.occupied_worktrees(i);if(w.current_path()||w.locked()||w.prunable()||w.bare())continue;const auto path=qs(w.path_key());if(utf8(path)!=w.path_key()||!QDir::isAbsolutePath(path))continue;indices.push_back(i);choices<<tr("%1 · %2").arg(choices.size()+1).arg(visiblePath(path));}
    if(choices.isEmpty())return;int selected=0;
    if(choices.size()>1){bool ok=false;const auto s=QInputDialog::getItem(this,tr("选择已登记工作树"),tr("明确选择要打开的工作树"),choices,0,false,&ok);if(!ok)return;selected=choices.indexOf(s);if(selected<0)return;}
    const auto &w=view.occupied_worktrees(indices.at(size_t(selected)));QMessageBox trust(QMessageBox::Warning,tr("确认可信关联工作树"),tr("仅打开已选分支对应的登记路径：%1。不会修改索引、分支或工作文件。").arg(visiblePath(qs(w.path_key()))),QMessageBox::Yes|QMessageBox::Cancel,this);trust.setTextFormat(Qt::PlainText);trust.setDefaultButton(QMessageBox::Cancel);trust.setObjectName("branchSelectionWorktreeTrust");
    if(trust.exec()!=QMessageBox::Yes||active_||!hasRepo_||view.selection().tree_id()!=repo_.tree_id()||branchSelection_.SerializeAsString()!=view.SerializeAsString())return;
    gitdock::v1::Request r;auto *q=r.mutable_worktree_open();q->set_tree_id(view.selection().tree_id());q->set_path_key(w.path_key());q->set_trusted(true);q->set_expected_branch(view.selection().selected_ref());q->set_expected_head_oid(view.selection().expected_tip_oid());queue({Kind::OpenRelatedWorktree,std::move(r)});
}
void MainWindow::showBranchComparison(const gitdock::v1::BranchComparison &comparison){
    const auto len=repo_.object_format()=="sha256"?64u:40u;
    const auto valid=[len](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos;};
    QSet<QString> seen;
    const bool historical=comparison.head_reflog_row()!=0;
    if((historical&&(comparison.head_reflog_row()>200||(comparison.left_oid()!=repo_.head_oid()&&comparison.right_oid()!=repo_.head_oid())))||comparison.shallow()!=repo_.shallow()||comparison.merge_bases_size()>32||!valid(comparison.left_oid())||!valid(comparison.right_oid())){
        offline(tr("分支比较响应不一致，请重新打开仓库。"));return;}
    for(const auto &base:comparison.merge_bases()){
        if(!valid(base)||seen.contains(qs(base))){offline(tr("共同祖先标识不一致，请重新打开仓库。"));return;}seen.insert(qs(base));
    }
    QString summary=tr("左侧独有提交：%1 ；右侧独有提交：%2\n左侧：%3\n右侧：%4").arg(
        static_cast<qulonglong>(comparison.left_only())).arg(static_cast<qulonglong>(comparison.right_only())).arg(qs(comparison.left_oid()),qs(comparison.right_oid()));
    if(historical)summary+=tr("\nHEAD 日志第 %1 条选中记录：只读历史对照，不提供合并或变基草稿。").arg(comparison.head_reflog_row());
    if(comparison.shallow())summary+=tr("\n浅克隆：只比较本机可见历史，不代表完整分支关系。");
    summary+=comparison.merge_bases_size()?tr("\n共同祖先：%1 个（可选中并查看详情）。").arg(comparison.merge_bases_size()):(comparison.shallow()?tr("\n本机可见历史中没有共同祖先，不能证明历史独立。"):tr("\n没有共同祖先：两个分支属于独立历史。"));
    const auto gen=generation_;
    QDialog dialog(this);dialog.setWindowTitle(tr("分支历史对照"));dialog.resize(1260,690);auto *layout=column(&dialog,16);
    auto *title=label(tr("分支历史对照 · 固定提交可达关系"),"title");layout->addWidget(title);
    auto *scope=label(summary,"branchComparisonScope");scope->setTextFormat(Qt::PlainText);layout->addWidget(scope);
    QSet<QString> membershipSeen;quint64 leftOnly=0,rightOnly=0;for(const auto &row:comparison.membership()){
        if(!valid(row.oid())||(!row.left()&&!row.right())||membershipSeen.contains(qs(row.oid()))){offline(tr("分支提交归属不一致"));return;}membershipSeen.insert(qs(row.oid()));leftOnly+=row.left()&&!row.right();rightOnly+=row.right()&&!row.left();}
    if(comparison.membership_size()>200||(comparison.shallow()&&comparison.membership_size())||(!comparison.shallow()&&!comparison.membership_truncated()&&(leftOnly!=comparison.left_only()||rightOnly!=comparison.right_only()))){offline(tr("分支提交归属超出范围或计数不一致"));return;}
    auto *panes=new QSplitter(Qt::Horizontal,&dialog);panes->setChildrenCollapsible(false);layout->addWidget(panes,1);
    auto *leftPane=new QWidget(panes);auto *ll=column(leftPane,8);ll->addWidget(label(tr("提交归属 · %1 条").arg(comparison.membership_size()),"title"));
    auto *t=new QTableWidget(comparison.membership_size(),3,leftPane);t->setObjectName("branchComparisonMembership");t->setHorizontalHeaderLabels({tr("完整提交 ID"),tr("左侧"),tr("右侧")});t->setEditTriggers(QAbstractItemView::NoEditTriggers);t->setSelectionBehavior(QAbstractItemView::SelectRows);t->setSelectionMode(QAbstractItemView::SingleSelection);reviewPathTable(t);t->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);t->setColumnWidth(1,90);t->setColumnWidth(2,90);
    for(int i=0;i<comparison.membership_size();++i){const auto &r=comparison.membership(i);auto *oid=new QTableWidgetItem(qs(r.oid()));oid->setToolTip(qs(r.oid()));t->setItem(i,0,oid);for(int side=1;side<=2;++side){const bool includes=side==1?r.left():r.right();auto *cell=new QTableWidgetItem(includes?tr("归属"):tr("—"));cell->setTextAlignment(Qt::AlignCenter);cell->setForeground(QColor(includes?"#2458d8":"#75849a"));if(includes)cell->setBackground(QColor("#edf3ff"));t->setItem(i,side,cell);}}
    ll->addWidget(t,1);panes->addWidget(leftPane);
    auto *rightPane=new QWidget(panes);auto *rl=column(rightPane,8);rl->addWidget(label(tr("比较选项"),"title"));
    auto names=[&](const std::string &oid){QStringList names;for(const auto &branch:repo_.branches())if(branch.oid()==oid)names<<qs(branch.name());return names.isEmpty()?tr("未匹配打开时的本地分支名"):names.join(", ");};
    auto *namesLabel=label(tr("左侧打开时匹配：%1\n右侧打开时匹配：%2\n只比较上方完整固定 ID，不宣称当前引用未移动。").arg(names(comparison.left_oid()),names(comparison.right_oid())),"branchComparisonKnownNames");namesLabel->setTextFormat(Qt::PlainText);rl->addWidget(namesLabel);
    auto *common=new QCheckBox(tr("仅显示共同提交"),rightPane);common->setObjectName("branchComparisonOnlyCommon");common->setEnabled(!comparison.shallow());rl->addWidget(common);
    auto *status=label(comparison.shallow()?tr("浅克隆不提供完整提交归属列表。"):comparison.membership_truncated()?tr("有界样本：最多100条独有与100条共有提交；并非全部。"):tr("按固定提交的可达关系分类，不依据提交时间。"),"info");rl->addWidget(status);
    auto *selection=label(tr("尚未选择提交"),"branchComparisonSelectedMembership");selection->setTextFormat(Qt::PlainText);rl->addWidget(selection);
    rl->addWidget(label(tr("共同祖先 · %1 项").arg(comparison.merge_bases_size()),"title"));auto *bases=new QListWidget(rightPane);bases->setObjectName("branchComparisonBases");bases->setAccessibleName(tr("共同祖先"));for(const auto &b:comparison.merge_bases())bases->addItem(qs(b));rl->addWidget(bases,1);panes->addWidget(rightPane);panes->setSizes({790,390});
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);buttons->button(QDialogButtonBox::Close)->setText(tr("关闭"));auto *open=buttons->addButton(tr("查看祖先详情"),QDialogButtonBox::AcceptRole);open->setEnabled(false);
    QString membershipOid;auto *membership=buttons->addButton(tr("查看提交归属"),QDialogButtonBox::ActionRole);membership->setObjectName("branchComparisonOpenMember");membership->setEnabled(false);membership->setProperty("primary",true);
    auto selectedMember=[&]{const int i=t->currentRow();return i>=0&&i<comparison.membership_size()&&!t->isRowHidden(i)&&!t->selectedItems().isEmpty()?i:-1;};
    auto refreshMembership=[&]{const int i=selectedMember();membership->setEnabled(i>=0);selection->setText(i<0?tr("尚未选择提交"):tr("所选完整提交：%1\n左侧：%2 · 右侧：%3").arg(qs(comparison.membership(i).oid()),comparison.membership(i).left()?tr("归属"):tr("不归属"),comparison.membership(i).right()?tr("归属"):tr("不归属")));};
    connect(common,&QCheckBox::toggled,&dialog,[&](bool only){t->clearSelection();for(int i=0;i<comparison.membership_size();++i)t->setRowHidden(i,only&&!(comparison.membership(i).left()&&comparison.membership(i).right()));refreshMembership();});
    connect(t,&QTableWidget::itemSelectionChanged,&dialog,refreshMembership);auto openMember=[&]{const int i=selectedMember();if(i>=0){membershipOid=qs(comparison.membership(i).oid());dialog.accept();}};
    connect(membership,&QPushButton::clicked,&dialog,openMember);connect(t,&QTableWidget::cellDoubleClicked,&dialog,[&](int,int){openMember();});
    bool swap=false;auto *swapSides=buttons->addButton(tr("交换左右分支"),QDialogButtonBox::ActionRole);connect(swapSides,&QPushButton::clicked,&dialog,[&]{swap=true;dialog.accept();});
    bool rebase=false;
    auto *draft=buttons->addButton(tr("变基草稿（右到左）"),QDialogButtonBox::ActionRole);
    draft->setObjectName("branchComparisonRebaseDraft");
    draft->setEnabled(!historical&&!comparison.shallow()&&comparison.merge_bases_size()==1&&comparison.right_only()>0&&comparison.right_only()<=100);
    connect(draft,&QPushButton::clicked,&dialog,[&]{rebase=true;dialog.accept();});
    bool simulate=false;auto *preview=buttons->addButton(tr("合并预览（右到左）"),QDialogButtonBox::ActionRole);
    preview->setObjectName("branchComparisonMergePreview");
    preview->setEnabled(!historical&&!comparison.shallow()&&comparison.merge_bases_size()==1);
    if(!preview->isEnabled())preview->setToolTip(historical?tr("HEAD 日志历史对照仅供读取；不提供合并或变基草稿"):tr("当前预览仅支持完整历史和单一共同祖先"));
    connect(preview,&QPushButton::clicked,&dialog,[&]{simulate=true;dialog.accept();});
    connect(bases,&QListWidget::currentRowChanged,&dialog,[open](int row){open->setEnabled(row>=0);});connect(bases,&QListWidget::itemDoubleClicked,&dialog,[&](QListWidgetItem*){dialog.accept();});
    connect(buttons,&QDialogButtonBox::accepted,&dialog,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    setStatus(tr("已读取固定提交范围的分支分歧和共同祖先（只读）"));
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||comparison.tree_id()!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(!membershipOid.isEmpty())openListedDetail(membershipOid);
    else if(swap){gitdock::v1::Request r;auto *q=r.mutable_branch_comparison();q->set_tree_id(comparison.tree_id());q->set_left_oid(comparison.right_oid());q->set_right_oid(comparison.left_oid());q->set_head_reflog_row(comparison.head_reflog_row());queue({Kind::BranchComparison,std::move(r)});}
    else if(rebase&&!historical){gitdock::v1::Request r;auto *q=r.mutable_rebase_plan();q->set_tree_id(comparison.tree_id());
        q->set_target_oid(comparison.left_oid());q->set_source_oid(comparison.right_oid());queue({Kind::RebasePlan,std::move(r)});}
    else if(simulate&&!historical){gitdock::v1::Request r;auto *q=r.mutable_merge_preview();q->set_tree_id(comparison.tree_id());
        q->set_left_oid(comparison.left_oid());q->set_right_oid(comparison.right_oid());queue({Kind::MergePreview,std::move(r)});}
    else if(bases->currentRow()>=0)openListedDetail(qs(comparison.merge_bases(bases->currentRow())));
}
void MainWindow::showRebasePlan(const gitdock::v1::RebasePlan &p){
    using namespace gitdock::v1;
    const auto hex=[](const std::string &s,size_t len){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos;};
    const size_t len=repo_.object_format()=="sha256"?64:40;
    auto bad=[this]{offline(tr("变基草稿响应不一致，请重新打开仓库。"));};
    if(!hex(p.digest(),64)||!hex(p.base_oid(),len)||!hex(p.target_oid(),len)||p.commits_size()<1||p.commits_size()>100){bad();return;}
    auto prev=p.base_oid();QSet<QString> seen;
    for(const auto &r:p.commits()){
        if(!hex(r.oid(),len)||r.parents_size()!=1||r.parents(0)!=prev||seen.contains(qs(r.oid()))){bad();return;}
        seen.insert(qs(r.oid()));prev=r.oid();
    }
    if(prev!=p.source_oid()){bad();return;}
    const auto gen=generation_;QDialog d(this);d.setWindowTitle(tr("交互式变基草稿（只读）"));d.resize(1160,650);auto *v=column(&d,16);
    v->addWidget(label(tr("源：%1\n目标：%2\n自上而下排列；只验证步骤，不写入仓库或预测冲突。").arg(qs(p.source_oid()),qs(p.target_oid()))));
    auto *split=new QSplitter(Qt::Horizontal);split->setObjectName("rebasePlanSplit");auto *planPane=new QWidget;auto *planLayout=column(planPane,10);planLayout->addWidget(label(tr("提交顺序 · 从旧到新"),"section"));
    auto *list=new QListWidget(&d);list->setObjectName("rebaseSteps");list->setAccessibleName(tr("变基步骤"));planLayout->addWidget(list,1);split->addWidget(planPane);
    auto *resultPane=new QWidget;auto *result=column(resultPane,14);result->addWidget(label(tr("结果预览（分组草稿）"),"section"));auto *summary=label({},"info");summary->setObjectName("rebasePreviewCount");result->addWidget(summary);
    auto *groups=new QTableWidget(0,1);groups->setObjectName("rebasePreviewGroups");groups->setSelectionMode(QAbstractItemView::NoSelection);groups->setEditTriggers(QAbstractItemView::NoEditTriggers);groups->horizontalHeader()->hide();groups->verticalHeader()->hide();groups->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);groups->verticalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);groups->setWordWrap(true);result->addWidget(groups,1);
    result->addWidget(label(tr("只显示拟议分组和原始对象；未产生新提交、未预测冲突或验证已发布范围。"),"info"));auto *start=blocked(tr("开始变基（尚未开放写入）"));start->setObjectName("rebaseExecuteBlocked");result->addWidget(start);split->addWidget(resultPane);split->setSizes({710,420});split->setStretchFactor(0,1);v->addWidget(split,1);
    const QStringList names={"","pick","drop","reword","squash","fixup"};
    auto render=[&](QListWidgetItem *item){
        const auto &r=p.commits(item->data(Qt::UserRole).toInt());const int action=item->data(Qt::UserRole+1).toInt();
        item->setText(names.at(action)+"   "+qs(r.oid()).left(12)+"   "+(action==3?item->data(Qt::UserRole+2).toString():qs(r.subject())));
    };
    for(int i=0;i<p.commits_size();++i){auto *item=new QListWidgetItem(list);item->setData(Qt::UserRole,i);item->setData(Qt::UserRole+1,1);render(item);}
    auto *row=new QHBoxLayout;planLayout->addLayout(row);std::function<void()> refresh;
    auto *up=new QPushButton(tr("上移"),&d),*down=new QPushButton(tr("下移"),&d);row->addWidget(up);row->addWidget(down);auto *reset=new QPushButton(tr("还原排序"));reset->setObjectName("rebaseReset");row->addWidget(reset);
    auto move=[&](int delta){int from=list->currentRow(),to=from+delta;if(from<0||to<0||to>=list->count())return;
        auto *item=list->takeItem(from);list->insertItem(to,item);list->setCurrentItem(item);if(refresh)refresh();};
    connect(up,&QPushButton::clicked,&d,[&]{move(-1);});connect(down,&QPushButton::clicked,&d,[&]{move(1);});
    auto *actions=new QComboBox(&d);actions->setObjectName("rebaseActionChoice");actions->setAccessibleName(tr("步骤动作"));actions->addItems(names.mid(1));row->addWidget(actions);
    auto *apply=new QPushButton(tr("设置动作"),&d);apply->setObjectName("rebaseActionApply");row->addWidget(apply);
    connect(list,&QListWidget::currentItemChanged,&d,[&](QListWidgetItem *item,QListWidgetItem*){if(item)actions->setCurrentIndex(item->data(Qt::UserRole+1).toInt()-1);if(refresh)refresh();});
    list->setCurrentRow(0);
    connect(apply,&QPushButton::clicked,&d,[&]{
        auto *item=list->currentItem();if(!item||!apply->isEnabled())return;int action=actions->currentIndex()+1;QString message;
        if(action==3){bool ok=false;message=QInputDialog::getMultiLineText(&d,tr("改写提交说明草稿"),tr("新说明（最多 4096 UTF-8 字节）"),item->data(Qt::UserRole+2).toString(),&ok);
            if(!ok)return;if(message.trimmed().isEmpty()||message.toUtf8().size()>4096){QMessageBox::warning(&d,tr("说明无效"),tr("请输入 1 到 4096 字节的有效说明。"));return;}}
        item->setData(Qt::UserRole+1,action);item->setData(Qt::UserRole+2,message);render(item);if(refresh)refresh();
    });
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *review=buttons->addButton(tr("复核草稿"),QDialogButtonBox::ActionRole);review->setObjectName("rebaseReviewPlan");v->addWidget(buttons);
    refresh=[&]{groups->setRowCount(0);bool valid=true;int dropped=0;bool prior=false;
        for(int i=0;i<list->count();++i){auto *item=list->item(i);const auto &r=p.commits(item->data(Qt::UserRole).toInt());const auto a=item->data(Qt::UserRole+1).toInt();
            if(i<list->currentRow()&&(a==1||a==3))prior=true;if(a==2){++dropped;continue;}
            if(a==1||a==3){auto text=a==3?item->data(Qt::UserRole+2).toString():qs(r.subject());auto *g=new QTableWidgetItem(text+"  ["+qs(r.oid()).left(12)+"]");const int row=groups->rowCount();groups->insertRow(row);groups->setItem(row,0,g);g->setToolTip(qs(r.oid()));}
            else if(groups->rowCount()==0)valid=false;else{auto *g=groups->item(groups->rowCount()-1,0);g->setText(g->text()+"\n  "+names.at(a)+" "+qs(r.oid()).left(12)+"  "+qs(r.subject()));g->setToolTip(g->toolTip()+"\n"+qs(r.oid()));}}
        review->setEnabled(valid&&groups->rowCount()>0);const int action=actions->currentIndex()+1;apply->setEnabled(list->currentItem()&&((action!=4&&action!=5)||prior));
        summary->setText(valid?tr("%1 → %2 个拟议分组；丢弃 %3 项").arg(p.commits_size()).arg(groups->rowCount()).arg(dropped):tr("首个保留项之前不能 squash / fixup；请调整顺序。"));
    };
    connect(actions,&QComboBox::currentIndexChanged,&d,[&]{refresh();});
    connect(reset,&QPushButton::clicked,&d,[&]{const QSignalBlocker block(list);list->clear();for(int i=0;i<p.commits_size();++i){auto *item=new QListWidgetItem(list);item->setData(Qt::UserRole,i);item->setData(Qt::UserRole+1,1);render(item);}list->setCurrentRow(0);actions->setCurrentIndex(0);refresh();});refresh();
    connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    connect(review,&QPushButton::clicked,&d,[&]{bool hasGroup=false;
        for(int i=0;i<list->count();++i){int a=list->item(i)->data(Qt::UserRole+1).toInt();
            if((a==4||a==5)&&!hasGroup){QMessageBox::warning(&d,tr("步骤无效"),tr("squash / fixup 前必须有保留的提交。"));return;}if(a==1||a==3)hasGroup=true;}
        d.accept();});
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||p.tree_id()!=repo_.tree_id()||gen!=generation_||pages_->currentWidget()!=historyPage_)return;
    Request r;auto *q=r.mutable_rebase_review();q->set_tree_id(p.tree_id());q->set_plan_digest(p.digest());
    for(int i=0;i<list->count();++i){auto *item=list->item(i);auto *s=q->add_steps();s->set_oid(p.commits(item->data(Qt::UserRole).toInt()).oid());
        s->set_action(static_cast<RebaseAction>(item->data(Qt::UserRole+1).toInt()));s->set_message(utf8(item->data(Qt::UserRole+2).toString()));}
    queue({Kind::RebaseReview,std::move(r)});
}
void MainWindow::showCommitReplayPreview(const gitdock::v1::CommitReplayPreview &p,bool revert){
    using namespace gitdock::v1;
    const auto len=repo_.object_format()=="sha256"?64u:40u;
    const auto oid=[len](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos;};
    const bool conflict=p.status()==MERGE_PREVIEW_CONFLICT;
    const auto bad=[this]{offline(tr("单提交模拟路径或状态不一致，请重新打开仓库。"));};
    if(!oid(p.parent_oid())||!oid(p.commit_oid())||!oid(p.head_oid())||
       (!conflict&&p.status()!=MERGE_PREVIEW_CLEAN)||p.total()>6000u||
       (conflict&&p.total()==0)||p.entries_size()!=static_cast<int>(std::min(200u,p.total()))||
       p.truncated()!=(p.total()>200)){bad();return;}
    QSet<QByteArray> seen;
    for(const auto &e:p.entries()){
        auto key=QByteArray(e.path_key().data(),static_cast<qsizetype>(e.path_key().size()));
        if(key.isEmpty()||key.size()>4096||key.contains('\0')||seen.contains(key)||
           (conflict?e.kind()!=MERGE_CHANGE_CONFLICT:e.kind()<MERGE_CHANGE_ADDED||e.kind()>MERGE_CHANGE_TYPE_CHANGED)){bad();return;}
        seen.insert(key);
    }
    const bool mainline=p.mainline_index()!=0;
    if(mainline){
        if(!revert||!p.native_private_verified()||p.mainline_index()>2||
            (conflict?(!p.candidate_tree_oid().empty()||!p.private_commit_oid().empty()||p.conflict_stages_size()==0):
              (!oid(p.candidate_tree_oid())||!oid(p.private_commit_oid())||p.conflict_stages_size()!=0))){bad();return;}
        QSet<QByteArray> stageKeys,stagedPaths;
        for(const auto &s:p.conflict_stages()){
            const QByteArray path(s.path_key().data(),static_cast<qsizetype>(s.path_key().size()));
            const auto key=path+'\0'+QByteArray::number(s.stage());
            if(!seen.contains(path)||s.stage()<1||s.stage()>3||!oid(s.oid())||(s.mode()!=0100644u&&s.mode()!=0100755u)||stageKeys.contains(key)){bad();return;}
            stageKeys.insert(key);stagedPaths.insert(path);
        }
        if(conflict&&stagedPaths!=seen){bad();return;}
    }
    QDialog d(this);d.setWindowTitle(revert?tr("还原提交模拟（只读）"):tr("拣选提交模拟（只读）"));d.resize(1160,660);auto *v=column(&d,16);
    v->addWidget(label(revert?tr("还原一次提交 · 反向隔离模拟"):tr("拣选提交 · 单项隔离模拟"),"title"));
    v->addWidget(label(tr("固定 HEAD：%1\n提交：%2\n父提交：%3\n%4：%5 项").arg(qs(p.head_oid()),qs(p.commit_oid()),qs(p.parent_oid()),
        conflict?tr("冲突路径"):tr("模拟后的变更路径")).arg(p.total())));
    if(mainline)v->addWidget(label(conflict?tr("已在独立对象副本运行原生合并还原，主线 %1；冲突阶段已独立核对，不生成提交。").arg(p.mainline_index()):
        tr("已在独立对象副本运行原生合并还原，主线 %1；私有候选树：%2\n私有候选提交：%3（仅临时标识，不可发布）").arg(p.mainline_index()).arg(qs(p.candidate_tree_oid()),qs(p.private_commit_oid()))));
    else v->addWidget(label(tr("只使用隔离 Git 默认策略，不读取工作树/索引，不执行拣选或还原；实际执行结果仍需验证。%1").arg(p.truncated()?tr("仅显示前 200 项。"):QString())));
    auto *t=new QTableWidget(p.entries_size(),2,&d);t->setObjectName("singleReplayPreviewPaths");t->setAccessibleName(tr("单提交模拟路径"));t->setHorizontalHeaderLabels({tr("路径"),tr("模拟状态")});
    t->setEditTriggers(QAbstractItemView::NoEditTriggers);reviewPathTable(t);t->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);
    for(int i=0;i<p.entries_size();++i){const auto &e=p.entries(i);QString state;
        switch(e.kind()){case MERGE_CHANGE_ADDED:state=tr("新增");break;case MERGE_CHANGE_MODIFIED:state=tr("修改");break;case MERGE_CHANGE_DELETED:state=tr("删除");break;
            case MERGE_CHANGE_TYPE_CHANGED:state=tr("类型变化");break;case MERGE_CHANGE_CONFLICT:state=tr("冲突");break;default:break;}
        auto *path=new QTableWidgetItem(qs(e.display_path()));path->setToolTip(path->text());t->setItem(i,0,path);t->setItem(i,1,new QTableWidgetItem(state));}
    auto *split=new QSplitter(Qt::Horizontal);split->setObjectName("singleReplayPreviewSplit");auto *params=new QWidget;auto *l=column(params,14);l->addWidget(label(revert?tr("还原设置"):tr("拣选设置"),"section"));
    l->addWidget(label(tr("当前打开分支：%1").arg(repo_.head_ref().empty()?tr("分离 HEAD"):qs(repo_.head_ref())),"info"));
    l->addWidget(label(mainline?tr("显式主线 %1，已验证准确父提交。源工作区不参与私有模拟，不授权执行。").arg(p.mainline_index()):tr("已验证单项提交与父级。多项排序、合并提交主线及工作区状态未核对。"),"info"));
    QWidget *revertDraftPane=nullptr;
    if(revert){revertDraftPane=new QWidget;revertDraftPane->setObjectName("revertDraftPane");auto *draft=column(revertDraftPane,0);draft->setSpacing(5);
        auto *editChoice=new QCheckBox(tr("手工编辑拟议还原说明（仅本弹窗）"));editChoice->setObjectName("revertDraftChoice");draft->addWidget(editChoice);
        auto *edit=new QTextEdit;edit->setObjectName("revertTemporaryMessage");edit->setPlaceholderText(tr("输入拟议说明；取消即丢弃，不产生提交。"));edit->setEnabled(false);
        const int lines=edit->fontMetrics().lineSpacing()*3+16;edit->setMinimumHeight(lines);edit->setMaximumHeight(lines+16);draft->addWidget(edit);connect(editChoice,&QCheckBox::toggled,edit,&QTextEdit::setEnabled);
        l->addWidget(label(tr("可在下方完整宽度的临时说明区检查拟议文字；关闭即丢弃。"),"info"));}
    else{auto *commitMode=new QRadioButton(tr("分别创建提交（未开放）"));auto *stageMode=new QRadioButton(tr("仅应用到暂存区（未开放）"));commitMode->setChecked(true);commitMode->setEnabled(false);stageMode->setEnabled(false);l->addWidget(commitMode);l->addWidget(stageMode);auto *record=new QCheckBox(tr("记录来源说明（未开放）"));record->setEnabled(false);l->addWidget(record);}
    auto *blockedWrite=blocked(revert?tr("创建还原提交（未开放）"):tr("拣选提交（未开放）"));blockedWrite->setObjectName("singleReplayWriteBlocked");l->addStretch();auto *ps=new QScrollArea;ps->setWidget(params);ps->setWidgetResizable(true);ps->setFrameShape(QFrame::NoFrame);ps->setFocusPolicy(Qt::NoFocus);sizeToolScroll(ps,260,410);split->addWidget(ps);
    auto *result=new QWidget;auto *rl=column(result,12);rl->addWidget(label(conflict?tr("实际隔离模拟：发现冲突"):tr("实际隔离模拟：未发现冲突"),"section"));rl->addWidget(t,1);
    if(mainline&&conflict){
        auto *stages=new QTableWidget(p.conflict_stages_size(),3,&d);stages->setObjectName("mergeRevertActualConflictStages");
        stages->setHorizontalHeaderLabels({tr("路径"),tr("阶段"),tr("对象 ID")});stages->setEditTriggers(QAbstractItemView::NoEditTriggers);reviewPathTable(stages);
        for(int i=0;i<p.conflict_stages_size();++i){const auto &row=p.conflict_stages(i);stages->setItem(i,0,new QTableWidgetItem(qs(row.path_key())));stages->setItem(i,1,new QTableWidgetItem(QString::number(row.stage())));auto *oidItem=new QTableWidgetItem(qs(row.oid()));oidItem->setToolTip(oidItem->text());stages->setItem(i,2,oidItem);}
        stages->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);rl->addWidget(stages,1);
    }
    rl->addWidget(label(mainline?tr("源历史、索引、工作区和远程未执行写入。候选仅供复核；没有实际继续、提交或推送入口。"):tr("原历史和当前指针仍保持原样；新提交标识尚未生成。没有实际继续或中止序列。"),"info"));split->addWidget(result);split->setSizes({420,710});split->setStretchFactor(1,1);v->addWidget(split,1);if(revertDraftPane)v->addWidget(revertDraftPane);
    auto *close=new QDialogButtonBox(QDialogButtonBox::Close,&d);close->addButton(blockedWrite,QDialogButtonBox::ActionRole);v->addWidget(close);connect(close,&QDialogButtonBox::rejected,&d,&QDialog::reject);d.exec();
}
bool MainWindow::orderedCherryReceiptScope() const {
    if(!orderedCherryReceipt_||!hasRepo_||!handshaken_)return false;
    const auto &entry=*orderedCherryReceipt_;
    const auto &q=entry.request.cherry_pick_preview();
    return q.explicitly_preview_ordered_pair()&&q.ordered_commit_oids_size()==2&&entry.request.request_id()!=0&&
        !entry.repository.empty()&&entry.repository==repo_.repo_id()&&q.tree_id()==repo_.tree_id()&&q.head_oid()==repo_.head_oid();
}
bool MainWindow::orderedCherryViewScope(const gitdock::v1::Request &request) const {
    return orderedCherryReceiptScope()&&!orderedCherryReceipt_->implicitRetired&&!pending_&&
        orderedCherryReceipt_->request.SerializeAsString()==request.SerializeAsString()&&
        pages_->currentWidget()==historyPage_&&qs(request.cherry_pick_preview().ordered_commit_oids(0))==detailOid_;
}
bool MainWindow::orderedCherryImplicitView(const gitdock::v1::Request &request) const {
    return orderedCherryViewScope(request)&&request.generation()==generation_;
}
bool MainWindow::orderedCherryStatusOwned(const gitdock::v1::Request &request,bool cancellationControl) const {
    if(!orderedCherryViewScope(request))return false;
    const auto &entry=*orderedCherryReceipt_;
    const bool exactCancel=cancellationControl&&entry.cancelRequest!=0&&entry.cancelRequest==id_&&entry.cancelGeneration==generation_;
    if(request.generation()!=generation_&&!exactCancel)return false;
    const auto text=status_->text();
    return text==tr("正在查询…")||text==tr("取消已请求，等待核心确认…")||text==tr("核心已受理取消；等待查询进程退出…");
}
void MainWindow::closeOrderedCherryReceiptDialogs(){
    for(auto *d:findChildren<QDialog*>("orderedCherryPairResult",Qt::FindDirectChildrenOnly))d->reject();
    for(auto *d:findChildren<QDialog*>("orderedCherryPairTerminal",Qt::FindDirectChildrenOnly))d->reject();
}
void MainWindow::retireOrderedCherryReceipt(){
    orderedCherryReceipt_.reset();closeOrderedCherryReceiptDialogs();updateOrderedCherryReceipt();
}
void MainWindow::completeOrderedCherryReceipt(const gitdock::v1::Request &request,const gitdock::v1::Response &r){
    if(!orderedCherryReceiptScope()||orderedCherryReceipt_->state!=OrderedCherryReceiptState::Running||
        orderedCherryReceipt_->request.SerializeAsString()!=request.SerializeAsString())return;
    auto &entry=*orderedCherryReceipt_;
    if(r.request_id()!=request.request_id()||r.generation()!=request.generation()){
        entry.state=OrderedCherryReceiptState::Unknown;return;
    }
    if(r.has_failure()){
        entry.state=r.failure().code()==gitdock::v1::CANCELED?OrderedCherryReceiptState::Canceled:OrderedCherryReceiptState::Failed;return;
    }
    if(!r.has_cherry_pick_preview()||!orderedCherryResultValid(request.cherry_pick_preview(),r.cherry_pick_preview())){
        entry.state=OrderedCherryReceiptState::Unknown;return;
    }
    // No durable private object namespace or resumable execution authority
    // is retained. Only the already validated terminal observation.
    entry.preview=r.cherry_pick_preview();
    entry.state=OrderedCherryReceiptState::Verified;
}
void MainWindow::updateOrderedCherryReceipt(){
    if(!orderedCherryReceiptState_||!orderedCherryReceiptOpen_)return;
    const bool scope=orderedCherryReceiptScope();
    orderedCherryReceiptState_->setVisible(scope);orderedCherryReceiptOpen_->setVisible(scope);
    if(!scope){orderedCherryReceiptState_->clear();orderedCherryReceiptOpen_->setEnabled(false);return;}
    const auto &entry=*orderedCherryReceipt_;QString state;
    switch(entry.state){
    case OrderedCherryReceiptState::Running:{
        const bool exactActive=active_&&active_->request.SerializeAsString()==entry.request.SerializeAsString();
        state=!exactActive?tr("尚无可核验终态"):cancelSent_?tr("已请求取消，等待实际终态"):tr("等待实际私有预演终态");break;
    }
    case OrderedCherryReceiptState::Verified:state=tr("原私有预演终态已核对");break;
    case OrderedCherryReceiptState::Failed:state=tr("原私有预演失败");break;
    case OrderedCherryReceiptState::Canceled:state=tr("原私有预演已取消");break;
    case OrderedCherryReceiptState::Unknown:state=tr("原私有预演终态无法核验");break;
    }
    orderedCherryReceiptState_->setText(tr("原请求 %1 · %2").arg(qulonglong(entry.request.request_id())).arg(state));
    orderedCherryReceiptOpen_->setEnabled(pages_->currentWidget()==historyPage_&&!active_&&!pending_&&entry.state!=OrderedCherryReceiptState::Running);
}
void MainWindow::openOrderedCherryReceipt(){
    updateOrderedCherryReceipt();
    if(!orderedCherryReceiptScope()||!orderedCherryReceiptOpen_->isEnabled())return;
    // Copy once so repository retirement while a dialog is open cannot
    // leave a reference into a reset session.
    const auto entry=*orderedCherryReceipt_;const auto &q=entry.request.cherry_pick_preview();
    if(entry.state==OrderedCherryReceiptState::Verified&&entry.preview){showOrderedCherryPair(q,*entry.preview);return;}
    QDialog d(this);d.setObjectName("orderedCherryPairTerminal");d.setWindowTitle(tr("原双项私有预演 · 终态回执"));d.resize(760,380);
    auto *l=column(&d,16);const auto state=entry.state==OrderedCherryReceiptState::Canceled?tr("已取消"):entry.state==OrderedCherryReceiptState::Failed?tr("失败"):tr("无法核验");
    auto *summary=label(tr("原请求：%1\n目标 HEAD：%2\n第 1 项：%3\n第 2 项：%4\n终态：%5\n没有可继续或重放的源仓库序列。").arg(qulonglong(entry.request.request_id())).arg(qs(q.head_oid()),qs(q.ordered_commit_oids(0)),qs(q.ordered_commit_oids(1)),state),"info");
    summary->setTextFormat(Qt::PlainText);summary->setWordWrap(true);l->addWidget(summary);
    auto *close=new QDialogButtonBox(QDialogButtonBox::Close,&d);connect(close,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(close);d.exec();
}
bool MainWindow::orderedCherryResultValid(const gitdock::v1::CommitReplayQuery &q,const gitdock::v1::CommitReplayPreview &p) const{
    using namespace gitdock::v1;
    const auto width=repo_.object_format()=="sha256"?64u:40u;
    auto oid=[width](const std::string &id){return id.size()==width&&id.find_first_not_of("0123456789abcdef")==std::string::npos&&id.find_first_not_of('0')!=std::string::npos;};
    if(!q.explicitly_preview_ordered_pair()||q.tree_id()!=repo_.tree_id()||q.head_oid()!=repo_.head_oid()||!oid(q.head_oid())||p.tree_id()!=q.tree_id()||p.head_oid()!=q.head_oid()||!q.commit_oid().empty()||q.mainline_index()!=0||!q.mainline_parent_oid().empty()||q.explicitly_selected_mainline()||!p.ordered_private_preview_verified()||p.ordered_steps_size()!=2||q.ordered_commit_oids_size()!=2||
        p.native_private_verified()||!p.commit_oid().empty()||!p.parent_oid().empty()||p.mainline_index()!=0||
        p.status()!=MERGE_PREVIEW_UNSPECIFIED||p.total()!=0||p.entries_size()!=0||p.truncated()||!p.candidate_tree_oid().empty()||!p.private_commit_oid().empty()||p.conflict_stages_size()!=0){return false;}
    for(int i=0;i<2;++i){
        const auto &row=p.ordered_steps(i);const bool conflict=row.status()==MERGE_PREVIEW_CONFLICT;
        if(row.original_oid()!=q.ordered_commit_oids(i)||!oid(row.original_oid())||!oid(row.original_parent_oid())||
            row.input_commit_oid()!=(i==0?q.head_oid():p.ordered_steps(0).private_commit_oid())||
            (i==1&&row.original_parent_oid()!=p.ordered_steps(0).original_oid())||
            (conflict?i!=1:row.status()!=MERGE_PREVIEW_CLEAN)||row.entries_size()==0||row.entries_size()>200||
            (conflict?(!row.private_commit_oid().empty()||!row.private_tree_oid().empty()||row.conflict_stages_size()==0):
             (!oid(row.private_commit_oid())||!oid(row.private_tree_oid())||row.private_commit_oid()==row.original_oid()||row.private_commit_oid()==row.input_commit_oid()||row.conflict_stages_size()!=0))){return false;}
        QSet<QByteArray> paths,stageKeys,staged;
        for(const auto &e:row.entries()){
            const QByteArray key(e.path_key().data(),static_cast<qsizetype>(e.path_key().size()));
            if(key.isEmpty()||key.size()>100||key.startsWith('.')||!QRegularExpression("^[A-Za-z0-9._-]+$").match(QString::fromLatin1(key)).hasMatch()||paths.contains(key)||
                (conflict?e.kind()!=MERGE_CHANGE_CONFLICT:e.kind()<MERGE_CHANGE_ADDED||e.kind()>MERGE_CHANGE_TYPE_CHANGED)){return false;}paths.insert(key);
        }
        for(const auto &stage:row.conflict_stages()){
            const QByteArray key(stage.path_key().data(),static_cast<qsizetype>(stage.path_key().size()));const auto unique=key+'\0'+QByteArray::number(stage.stage());
            if(!paths.contains(key)||stageKeys.contains(unique)||stage.stage()<1||stage.stage()>3||!oid(stage.oid())||(stage.mode()!=0100644u&&stage.mode()!=0100755u)){return false;}
            stageKeys.insert(unique);staged.insert(key);
        }
        if(conflict&&staged!=paths){return false;}
    }
    return true;
}
void MainWindow::showOrderedCherryPair(const gitdock::v1::CommitReplayQuery &q,const gitdock::v1::CommitReplayPreview &p){
    using namespace gitdock::v1;
    if(!orderedCherryResultValid(q,p)){offline(tr("双项私有预演顺序、路径或对象不一致；未生成执行入口。"));return;}
    QDialog d(this);d.setObjectName("orderedCherryPairResult");d.setWindowTitle(tr("双项拣选 · 实际私有预演结果"));d.resize(1200,700);auto *v=column(&d,16);
    auto *heading=label(tr("固定目标 HEAD：%1\n独立对象副本中按顺序实际验证；生成标识仅供核对，不能继续、恢复或发布。").arg(qs(p.head_oid())),"info");heading->setWordWrap(true);v->addWidget(heading);
    auto *steps=new QTableWidget(2,6,&d);steps->setObjectName("orderedCherryActualSteps");steps->setHorizontalHeaderLabels({tr("顺序"),tr("来源完整 ID"),tr("来源父级"),tr("输入提交"),tr("私有候选提交"),tr("实际状态")});steps->setEditTriggers(QAbstractItemView::NoEditTriggers);
    for(int i=0;i<2;++i){const auto &r=p.ordered_steps(i);const QStringList fields{QString::number(i+1),qs(r.original_oid()),qs(r.original_parent_oid()),qs(r.input_commit_oid()),r.private_commit_oid().empty()?tr("无（冲突）"):qs(r.private_commit_oid()),r.status()==MERGE_PREVIEW_CONFLICT?tr("冲突（未生成候选）"):tr("已核对私有候选")};for(int j=0;j<fields.size();++j){auto *cell=new QTableWidgetItem(fields[j]);cell->setToolTip(fields[j]);steps->setItem(i,j,cell);}}
    steps->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);v->addWidget(steps,1);
    auto *details=new QTableWidget(&d);details->setObjectName("orderedCherryActualPaths");details->setColumnCount(5);details->setHorizontalHeaderLabels({tr("顺序"),tr("路径"),tr("状态/阶段"),tr("对象 ID"),tr("候选树")});details->setEditTriggers(QAbstractItemView::NoEditTriggers);
    auto add=[&](const QStringList &fields){const int at=details->rowCount();details->insertRow(at);for(int j=0;j<fields.size();++j){auto *cell=new QTableWidgetItem(fields[j]);cell->setToolTip(fields[j]);details->setItem(at,j,cell);}};
    for(int i=0;i<2;++i){const auto &r=p.ordered_steps(i);
        for(const auto &e:r.entries()){const auto state=e.kind()==MERGE_CHANGE_CONFLICT?tr("冲突"):e.kind()==MERGE_CHANGE_ADDED?tr("新增"):e.kind()==MERGE_CHANGE_DELETED?tr("删除"):e.kind()==MERGE_CHANGE_MODIFIED?tr("修改"):tr("类型变化");add({QString::number(i+1),qs(e.path_key()),state,QString(),qs(r.private_tree_oid())});}
        for(const auto &stage:r.conflict_stages())add({QString::number(i+1),qs(stage.path_key()),tr("冲突阶段 %1").arg(stage.stage()),qs(stage.oid()),QString()});}
    details->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);v->addWidget(details,2);
    auto *note=label(tr("源仓库未执行拣选；私有进度不是源仓库的续跑状态。关闭后可在本次打开会话查看原回执，不启动第二条序列。"),"info");note->setWordWrap(true);v->addWidget(note);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *write=blocked(tr("正式拣选 / 继续 / 中止（未开放）"));write->setObjectName("orderedCherryWriteBlocked");buttons->addButton(write,QDialogButtonBox::ActionRole);v->addWidget(buttons);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);d.exec();
}
void MainWindow::startMergeReview(){startMergeReviewWithMode(MergeDraftMode::Commit);}
void MainWindow::startMergeReviewWithMode(MergeDraftMode mode){
    if(!hasRepo_||active_||repo_.shallow()||repo_.head_oid().empty()||repo_.head_ref().empty()){setStatus(tr("合并预览需要已观察的当前本地分支与完整历史。"));return;}
    leavePreview();pages_->setCurrentWidget(historyPage_);
    const auto tree=repo_.tree_id(),target=repo_.head_oid(),targetRef=repo_.head_ref();const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("合并分支 · 只读预览"));d.resize(850,420);auto *layout=column(&d,20);
    auto *row=new QHBoxLayout;auto *sourcePane=new QVBoxLayout;sourcePane->addWidget(label(tr("来源分支"),"section"));auto *source=new QComboBox;source->setObjectName("mergeSourceBranch");sourcePane->addWidget(source);row->addLayout(sourcePane,1);
    row->addWidget(label(tr("→ 合入"),"section"));auto *targetPane=new QVBoxLayout;targetPane->addWidget(label(tr("当前目标分支 · 固定"),"section"));auto *fixed=label(qs(targetRef).remove("refs/heads/")+"\n"+qs(target),"info");fixed->setObjectName("mergeFixedTarget");targetPane->addWidget(fixed);row->addLayout(targetPane,1);layout->addLayout(row);
    for(const auto &b:repo_.branches())if(b.oid()!=target)source->addItem(qs(b.name())+" ("+qs(b.oid()).left(12)+")",qs(b.oid()));
    layout->addWidget(label(tr("合并方式（先选择拟议方案，再核对实际历史）"),"section"));
    auto *requestedMode=new QComboBox(&d);requestedMode->setObjectName("mergeRequestedMode");requestedMode->setAccessibleName(tr("拟议合并方式"));
    requestedMode->addItem(tr("建立合并提交（--no-ff）"),int(MergeDraftMode::Commit));
    requestedMode->addItem(tr("压缩合并（--squash，仅拟议）"),int(MergeDraftMode::Squash));
    requestedMode->addItem(tr("仅快进（--ff-only）"),int(MergeDraftMode::FastForward));
    requestedMode->setCurrentIndex(requestedMode->findData(int(mode)));layout->addWidget(requestedMode);
    layout->addWidget(label(tr("只使用已验证本地分支尖端。未获取服务器最新状态；不读取当前工作区，不执行合并。更换来源需重新计算隔离结果。仅快进如不成立，保留原方式并阻止；不自动改用其他方式。"),"info"));
    if(repo_.branches_truncated())layout->addWidget(label(tr("本地分支清单有界，未列出的分支不可选择。")));
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *go=buttons->addButton(tr("计算合并预览"),QDialogButtonBox::AcceptRole);go->setEnabled(source->count()>0);layout->addWidget(buttons);connect(buttons,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||repo_.head_oid()!=target||repo_.head_ref()!=targetRef||pages_->currentWidget()!=historyPage_||source->currentIndex()<0)return;
    bool modeValid=false;const int selectedMode=requestedMode->currentData().toInt(&modeValid);
    if(!modeValid||requestedMode->currentIndex()<0||selectedMode<int(MergeDraftMode::Commit)||selectedMode>int(MergeDraftMode::FastForward))return;
    gitdock::v1::Request r;auto *q=r.mutable_merge_preview();q->set_tree_id(tree);q->set_left_oid(target);q->set_right_oid(utf8(source->currentData().toString()));
    Job job{Kind::MergePreview,std::move(r)};job.mergeDraftMode=static_cast<MergeDraftMode>(selectedMode);queue(std::move(job));
}
void MainWindow::showMergePreview(const gitdock::v1::MergePreview &preview,MergeDraftMode mode){
    const auto len=repo_.object_format()=="sha256"?64u:40u;
    auto valid=[len](const std::string &id){return id.size()==len&&id.find_first_not_of("0123456789abcdef")==std::string::npos&&id.find_first_not_of('0')!=std::string::npos;};
    const auto status=preview.status();const bool conflict=status==gitdock::v1::MERGE_PREVIEW_CONFLICT;
    if(!valid(preview.left_oid())||!valid(preview.right_oid())||!valid(preview.base_oid())||
        (conflict?!preview.result_tree_oid().empty():!valid(preview.result_tree_oid()))||preview.result_tree_hash_verified()==conflict||preview.relative_changes_verified()==conflict||
        (conflict?preview.file_proofs_size()!=0:preview.file_proofs_size()!=preview.entries_size())||preview.total()>6000||
        preview.entries_size()!=static_cast<int>(std::min(200u,preview.total()))||preview.truncated()!=(preview.total()>200)||
        (status==gitdock::v1::MERGE_PREVIEW_ALREADY_CONTAINED&&(preview.base_oid()!=preview.right_oid()||preview.total()!=0))||
        (status==gitdock::v1::MERGE_PREVIEW_FAST_FORWARD&&(preview.base_oid()!=preview.left_oid()||preview.left_oid()==preview.right_oid()))||
        ((status==gitdock::v1::MERGE_PREVIEW_CLEAN||conflict)&&(preview.base_oid()==preview.left_oid()||preview.base_oid()==preview.right_oid())) ){
        offline(tr("合并预览结果不一致，请重新打开仓库。"));return;
    }
    QString finding;
    switch(status){
    case gitdock::v1::MERGE_PREVIEW_CLEAN:finding=tr("隔离预览未发现冲突");break;
    case gitdock::v1::MERGE_PREVIEW_CONFLICT:finding=preview.total()?tr("隔离预览发现冲突"):tr("隔离预览有冲突但未列出路径，需人工复核");break;
    case gitdock::v1::MERGE_PREVIEW_FAST_FORWARD:finding=tr("固定提交可快进");break;
    case gitdock::v1::MERGE_PREVIEW_ALREADY_CONTAINED:finding=tr("左侧已包含右侧");break;
    default:offline(tr("未知合并预览状态，请重新打开仓库。"));return;
    }
    QSet<QByteArray> seen;
    int proofIndex=0;for(const auto &entry:preview.entries()){
        const QByteArray key(entry.path_key().data(),static_cast<qsizetype>(entry.path_key().size()));
        if(key.isEmpty()||key.size()>4096||key.contains('\0')||seen.contains(key)||
            (conflict?entry.kind()!=gitdock::v1::MERGE_CHANGE_CONFLICT:
                (entry.kind()<gitdock::v1::MERGE_CHANGE_ADDED||entry.kind()>gitdock::v1::MERGE_CHANGE_TYPE_CHANGED))){
            offline(tr("合并预览路径或状态不一致，请重新打开仓库。"));return;
        }seen.insert(key);
        if(!conflict){const auto &p=preview.file_proofs(proofIndex++);auto side=[&](const std::string &oid,uint32_t mode,uint64_t bytes){return oid.empty()?mode==0&&bytes==0:valid(oid)&&(mode==0100644||mode==0100755)&&bytes<=2u*1024u*1024u;};
            const bool old=!p.left_blob_oid().empty(),fresh=!p.result_blob_oid().empty();const auto kind=entry.kind();
            if(p.path_key()!=entry.path_key()||!side(p.left_blob_oid(),p.left_mode(),p.left_bytes())||!side(p.result_blob_oid(),p.result_mode(),p.result_bytes())||
               (kind==gitdock::v1::MERGE_CHANGE_ADDED?old||!fresh:kind==gitdock::v1::MERGE_CHANGE_DELETED?!old||fresh:kind==gitdock::v1::MERGE_CHANGE_MODIFIED?!old||!fresh||(p.left_blob_oid()==p.result_blob_oid()&&(p.left_mode()==p.result_mode()||p.left_bytes()!=p.result_bytes())):true)){
                offline(tr("原生相对目标的树目录核验与路径条目不一致"));return;}
        }
    }
    const auto gen=generation_;QDialog dialog(this);dialog.setWindowTitle(tr("隔离合并预览（只读）"));dialog.resize(1180,720);auto *layout=column(&dialog,16);
    QString summary=tr("%1 · %5：%6 项。\n目标（左）：%2\n来源（右）：%3\n共同祖先：%4")
        .arg(finding,qs(preview.left_oid()),qs(preview.right_oid()),qs(preview.base_oid()),conflict?tr("冲突路径"):tr("相对左侧的变更路径")).arg(preview.total());
    if(preview.truncated())summary+=tr(" 仅显示前 200 项。");
    if(conflict&&!preview.total())summary+=tr("\n路径未列出不等于零冲突。未通过模拟，不能定位具体文件；请人工复核或重新选择来源。");
    if(!conflict)summary+=tr("\n临时树摘要：%1（根树字节重新计算对象标识，并已核对全部相对目标的变更目录；不是持久化提交或执行凭证）").arg(qs(preview.result_tree_oid()));
    layout->addWidget(label(tr("合并分支 · 隔离预览（只读）"),"title"));auto *summaryLabel=label(summary);summaryLabel->setObjectName("mergePreviewFinding");layout->addWidget(summaryLabel);layout->addWidget(label(tr("仅用隔离 Git 默认策略模拟有限的普通文件树（单一共同祖先）；不使用真实仓库的自定义合并驱动、工作区或索引，不创建引用、不执行合并。实际结果仍需重新验证。")));
    auto *table=new QTableWidget(preview.entries_size(),2,&dialog);table->setAccessibleName(tr("合并预览路径"));
    table->setHorizontalHeaderLabels({tr("路径"),tr("预览状态")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);reviewPathTable(table);
    table->setSelectionBehavior(QAbstractItemView::SelectRows);table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);table->setColumnWidth(1,160);
    for(int i=0;i<preview.entries_size();++i){const auto &entry=preview.entries(i);QString kind;
        switch(entry.kind()){case gitdock::v1::MERGE_CHANGE_ADDED:kind=tr("新增");break;case gitdock::v1::MERGE_CHANGE_MODIFIED:kind=tr("修改");break;
            case gitdock::v1::MERGE_CHANGE_DELETED:kind=tr("删除");break;case gitdock::v1::MERGE_CHANGE_TYPE_CHANGED:kind=tr("类型变化");break;default:kind=tr("冲突");break;}
        auto *path=new QTableWidgetItem(qs(entry.display_path()));path->setToolTip(path->text());table->setItem(i,0,path);table->setItem(i,1,new QTableWidgetItem(kind));
    }
    auto *split=new QSplitter(Qt::Horizontal);split->setObjectName("mergePreviewSplit");auto *changes=new QWidget;auto *changesLayout=column(changes,10);changesLayout->addWidget(label(conflict?tr("潜在冲突 · %1").arg(preview.total()):tr("变更文件 · %1").arg(preview.total()),"section"));table->setObjectName("mergePreviewPaths");changesLayout->addWidget(table,1);
    if(!conflict){
        auto *proof=label(tr("实际结果树 · 根对象重新计算与相对目标的全部路径目录核对通过"),"mergeNativeTreeProof");changesLayout->addWidget(proof);
        auto *selectedInfo=new QPlainTextEdit(changes);selectedInfo->setObjectName("mergePreviewSelectedFileProof");selectedInfo->setReadOnly(true);selectedInfo->setMaximumHeight(170);selectedInfo->setMinimumHeight(112);selectedInfo->setPlainText(tr("选择变更路径，查看目标树及临时结果树中的实际对象、模式和大小。临时对象目录已释放，不提供检出、执行或后续对象导航。"));changesLayout->addWidget(selectedInfo);
        connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&,selectedInfo]{const int row=table->currentRow();if(row<0||row>=preview.file_proofs_size()||table->selectedItems().isEmpty()){selectedInfo->setPlainText(tr("请选择变更路径。"));return;}
            const auto &p=preview.file_proofs(row);auto describe=[&](const std::string &oid,uint32_t mode,uint64_t bytes){return oid.empty()?tr("不存在"):tr("对象 %1 · 模式 %2 · %3 字节").arg(qs(oid),QString::number(mode,8)).arg(bytes);};
            selectedInfo->setPlainText(tr("所选路径：%1\n目标（左）：%2\n临时结果：%3\n以上为实际树目录元数据，不是原文差异，也不是执行凭据。").arg(qs(preview.entries(row).display_path()),describe(p.left_blob_oid(),p.left_mode(),p.left_bytes()),describe(p.result_blob_oid(),p.result_mode(),p.result_bytes())));});
    }
    split->addWidget(changes);
    auto *strategy=new QWidget;auto *strategyLayout=column(strategy,16);strategyLayout->addWidget(label(tr("合并方式（方案草稿）"),"section"));
    auto *mergeCommit=new QRadioButton(tr("建立合并提交"));mergeCommit->setObjectName("mergeStrategyCommit");strategyLayout->addWidget(mergeCommit);
    auto *squash=new QRadioButton(tr("压缩合并（仅拟议）"));squash->setObjectName("mergeStrategySquash");strategyLayout->addWidget(squash);
    auto *ff=new QRadioButton(tr("仅快进"));ff->setObjectName("mergeStrategyFF");const bool fastForward=status==gitdock::v1::MERGE_PREVIEW_FAST_FORWARD||status==gitdock::v1::MERGE_PREVIEW_ALREADY_CONTAINED;strategyLayout->addWidget(ff);
    // Preserve the user's already requested ff-only even when native
    // topology rules it out. A blocked selected mode is not a fallback.
    if(mode==MergeDraftMode::FastForward)ff->setChecked(true);else if(mode==MergeDraftMode::Squash)squash->setChecked(true);else mergeCommit->setChecked(true);
    ff->setEnabled(fastForward);
    auto *reason=label({},"info");reason->setObjectName("mergeStrategyStatus");reason->setMinimumHeight(72);strategyLayout->addWidget(reason);
    auto *args=commandPreviewLabel({},"mergeStrategyArgs");args->setMinimumHeight(96);strategyLayout->addWidget(label(tr("拟议参数（不执行）"),"section"));auto *argsPane=commandPreviewPane(args,"mergeCommandPreviewScroll");strategyLayout->addWidget(argsPane);
    auto *start=blocked(tr("开始合并（尚未开放写入）"));start->setObjectName("mergeExecuteBlocked");
    QPushButton *message=nullptr;
    auto selectedMode=[&]{return ff->isChecked()?MergeDraftMode::FastForward:squash->isChecked()?MergeDraftMode::Squash:MergeDraftMode::Commit;};
    auto strategyUpdate=[&]{
        const auto selected=selectedMode();
        const bool denied=selected==MergeDraftMode::FastForward&&!fastForward;
        const auto flag=selected==MergeDraftMode::FastForward?QStringLiteral("--ff-only"):selected==MergeDraftMode::Squash?QStringLiteral("--squash"):QStringLiteral("--no-ff");
        args->setText(tr("git merge %1 %2\n目标为已观察的完整对象 %3").arg(flag,qs(preview.right_oid()),qs(preview.left_oid())));argsPane->horizontalScrollBar()->setValue(0);
        reason->setText(denied?tr("已选择仅快进；固定提交已分叉，共同祖先不是目标提交。禁止执行；保留仅快进，不会自动改成普通合并或压缩合并。"):
            fastForward?tr("固定历史允许快进或已包含；没有实际执行。"):tr("固定提交已分叉，不能仅快进；不会自动改成普通合并。"));
        start->setText(denied?tr("仅快进已阻止（分支分叉）"):tr("开始合并（尚未开放写入）"));start->setToolTip(reason->text());start->setEnabled(false);
        if(message)message->setEnabled(selected!=MergeDraftMode::FastForward&&status!=gitdock::v1::MERGE_PREVIEW_ALREADY_CONTAINED&&(!conflict||preview.total()>0));
    };
    for(auto *b:{mergeCommit,squash,ff})connect(b,&QRadioButton::toggled,&dialog,strategyUpdate);strategyUpdate();
    strategyLayout->addStretch();auto *strategyScroll=new QScrollArea;strategyScroll->setObjectName("mergeStrategyScroll");strategyScroll->setWidget(strategy);strategyScroll->setWidgetResizable(true);strategyScroll->setFrameShape(QFrame::NoFrame);strategyScroll->setFocusPolicy(Qt::NoFocus);sizeToolScroll(strategyScroll,270,430);split->addWidget(strategyScroll);split->setSizes({690,440});split->setStretchFactor(0,1);layout->addWidget(split,1);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);buttons->addButton(start,QDialogButtonBox::ActionRole);int action=0;
    auto *back=buttons->addButton(tr("返回分支对照"),QDialogButtonBox::ActionRole);connect(back,&QPushButton::clicked,&dialog,[&]{action=1;dialog.accept();});
    auto *changeSource=buttons->addButton(tr("重选来源（当前分支）"),QDialogButtonBox::ActionRole);changeSource->setObjectName("mergeReselectSource");changeSource->setEnabled(preview.left_oid()==repo_.head_oid()&&!repo_.head_ref().empty());connect(changeSource,&QPushButton::clicked,&dialog,[&]{action=4;dialog.accept();});
    message=buttons->addButton(tr("生成合并说明草稿"),QDialogButtonBox::ActionRole);message->setObjectName("mergeMessageDraftAction");strategyUpdate();connect(message,&QPushButton::clicked,&dialog,[&]{if(message->isEnabled()){action=3;dialog.accept();}});
    auto *inspect=buttons->addButton(tr("查看冲突三方"),QDialogButtonBox::ActionRole);inspect->setObjectName("mergePreviewInspect");inspect->setEnabled(false);
    auto selected=[&]{return conflict&&table->currentRow()>=0&&table->currentRow()<preview.entries_size()&&!table->selectedItems().isEmpty();};
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&]{inspect->setEnabled(selected());});
    connect(inspect,&QPushButton::clicked,&dialog,[&]{if(selected()){action=2;dialog.accept();}});
    connect(table,&QTableWidget::cellDoubleClicked,&dialog,[&](int,int){if(selected()){action=2;dialog.accept();}});
    connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);setStatus(finding+tr("，未修改源仓库。"));
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||preview.tree_id()!=repo_.tree_id()||gen!=generation_||pages_->currentWidget()!=historyPage_)return;
    if(action==4)startMergeReviewWithMode(selectedMode());
    else if(action==1){gitdock::v1::Request r;auto *q=r.mutable_branch_comparison();q->set_tree_id(preview.tree_id());q->set_left_oid(preview.left_oid());
        q->set_right_oid(preview.right_oid());queue({Kind::BranchComparison,std::move(r)});}
    else if(action==3&&selectedMode()!=MergeDraftMode::FastForward&&status!=gitdock::v1::MERGE_PREVIEW_ALREADY_CONTAINED&&(!conflict||preview.total()>0)){gitdock::v1::Request r;auto *q=r.mutable_merge_message();q->set_tree_id(preview.tree_id());q->set_left_oid(preview.left_oid());q->set_right_oid(preview.right_oid());q->set_base_oid(preview.base_oid());queue({Kind::MergeMessage,std::move(r)});}
    else if(action==2&&selected()){gitdock::v1::Request r;auto *q=r.mutable_merge_conflict();q->set_tree_id(preview.tree_id());q->set_left_oid(preview.left_oid());
        q->set_right_oid(preview.right_oid());q->set_base_oid(preview.base_oid());q->set_path_key(preview.entries(table->currentRow()).path_key());q->set_offset(0);
        queue({Kind::MergeConflict,std::move(r)});}
}
void MainWindow::showMergeConflict(const gitdock::v1::MergeConflictContext &context,quint64 requestId,quint64 requestGeneration){
    const auto len=repo_.object_format()=="sha256"?64u:40u;auto valid=[len](const std::string &id){
        return id.size()==len&&id.find_first_not_of("0123456789abcdef")==std::string::npos&&id.find_first_not_of('0')!=std::string::npos;};
    const auto offset=context.offset();if(context.sides_size()!=3||offset>65536||offset%80||!valid(context.base_oid())||!valid(context.left_oid())||!valid(context.right_oid())){
        offline(tr("冲突三方上下文范围不一致，请重新打开仓库。"));return;}
    const std::string commits[]={context.base_oid(),context.left_oid(),context.right_oid()};uint32_t total=0;QStringList details;
    const QStringList names={tr("共同祖先"),tr("目标左侧"),tr("来源右侧")};
    for(int i=0;i<3;++i){const auto &side=context.sides(i);const auto state=side.state();QString description;
        const bool regular=side.mode()==0100644||side.mode()==0100755;
        const auto expectedLines=side.total_lines()>offset?std::min(80u,side.total_lines()-offset):0u;
        if(side.commit_oid()!=commits[i]||side.total_lines()>65536||side.lines_size()!=static_cast<int>(expectedLines)||
           (state==gitdock::v1::CONFLICT_SIDE_MISSING&&(!side.object_oid().empty()||side.mode()!=0||side.byte_length()!=0||side.total_lines()!=0))||
           (state==gitdock::v1::CONFLICT_SIDE_DIRECTORY&&(!valid(side.object_oid())||side.mode()!=0040000||side.byte_length()!=0||side.total_lines()!=0))||
           (state==gitdock::v1::CONFLICT_SIDE_TEXT&&(!valid(side.object_oid())||!regular||side.byte_length()>128u*1024||((side.byte_length()==0)!=(side.total_lines()==0))))||
           (state==gitdock::v1::CONFLICT_SIDE_METADATA_ONLY&&(!valid(side.object_oid())||(!regular&&side.mode()!=0120000&&side.mode()!=0160000)||side.total_lines()!=0||(side.mode()==0160000&&side.byte_length()!=0)))){
            offline(tr("冲突三方对象不一致，请重新打开仓库。"));return;}
        for(int n=0;n<side.lines_size();++n)if(side.lines(n).line()!=offset+static_cast<uint32_t>(n)+1){
            offline(tr("冲突三方行号不一致，请重新打开仓库。"));return;}
        switch(state){
        case gitdock::v1::CONFLICT_SIDE_MISSING:description=tr("该路径不存在");break;
        case gitdock::v1::CONFLICT_SIDE_DIRECTORY:description=tr("目录（仅对象）");break;
        case gitdock::v1::CONFLICT_SIDE_TEXT:description=tr("%1 字节 / %2 行").arg(static_cast<qulonglong>(side.byte_length())).arg(side.total_lines());break;
        case gitdock::v1::CONFLICT_SIDE_METADATA_ONLY:description=side.mode()==0160000?tr("子模块外部对象标识（未读取子模块）"):side.mode()==0120000?tr("符号链接（%1 字节，未读取目标）").arg(static_cast<qulonglong>(side.byte_length())):tr("%1 字节；二进制、非 UTF-8 或超预算，仅元数据").arg(static_cast<qulonglong>(side.byte_length()));break;
        default:offline(tr("冲突三方状态不一致，请重新打开仓库。"));return;
        }
        details<<tr("%1：%2 · %3 · 模式 %4 · 对象 %5").arg(names[i],qs(side.commit_oid()).left(12),description,QString::number(side.mode(),8),qs(side.object_oid()));
        total=std::max(total,side.total_lines());
    }
    if((offset&&offset>=total)||context.has_more()!=(offset+80<total)){offline(tr("冲突三方分页不一致，请重新打开仓库。"));return;}
    const auto gen=generation_;QDialog dialog(this);dialog.setWindowTitle(tr("隔离合并冲突三方复核"));dialog.resize(1160,680);auto *layout=column(&dialog,16);
    layout->addWidget(label(tr("%1\n%2\n仅按各自原始行号并排；不是自动冲突对齐，不写入或标记已解决。")
        .arg(qs(context.display_path()),details.join("\n"))));
    const auto rows=total>offset?std::min(80u,total-offset):0u;
    auto *table=new QTableWidget(static_cast<int>(rows),4,&dialog);table->setAccessibleName(tr("冲突三方历史文本"));
    table->setHorizontalHeaderLabels({tr("原始行"),tr("共同祖先"),tr("目标左侧"),tr("来源右侧")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setColumnWidth(0,80);for(int i=1;i<=3;++i)table->horizontalHeader()->setSectionResizeMode(i,QHeaderView::Stretch);
    for(uint32_t row=0;row<rows;++row)table->setItem(static_cast<int>(row),0,new QTableWidgetItem(QString::number(offset+row+1)));
    for(int col=0;col<3;++col){const auto &side=context.sides(col);for(int row=0;row<side.lines_size();++row)
        table->setItem(row,col+1,new QTableWidgetItem(qs(side.lines(row).text())));}
    table->setObjectName("conflictObservedSides");layout->addWidget(table,1);
    const bool completeText=!offset&&!context.has_more()&&std::all_of(context.sides().begin(),context.sides().end(),[](const auto &side){return side.state()==gitdock::v1::CONFLICT_SIDE_TEXT&&side.lines_size()==int(side.total_lines());});
    auto *draftHeader=new QHBoxLayout;draftHeader->addWidget(label(tr("合并结果 · 临时文本草稿（不暂存）"),"section"),1);
    auto *left=button(tr("采用左侧显示行"));left->setObjectName("conflictDraftLeft");auto *right=button(tr("采用右侧显示行"));right->setObjectName("conflictDraftRight");auto *reset=button(tr("重置草稿"));reset->setObjectName("conflictDraftReset");for(auto *b:{left,right,reset}){b->setEnabled(completeText);draftHeader->addWidget(b);}layout->addLayout(draftHeader);
    auto *draft=new QTextEdit;draft->setObjectName("conflictTextDraft");draft->setReadOnly(!completeText);draft->setPlaceholderText(completeText?tr("手动编辑临时显示行草稿；取消即丢弃，无法写入原文。"):tr("缺失、二进制、超预算或分段内容不能转为文本草稿。"));draft->setMinimumHeight(100);layout->addWidget(draft,1);
    auto applySide=[&](int index){if(!completeText)return;QStringList lines;for(const auto &l:context.sides(index).lines())lines<<qs(l.text());draft->setPlainText(lines.join('\n'));};
    connect(left,&QPushButton::clicked,&dialog,[&]{applySide(1);});connect(right,&QPushButton::clicked,&dialog,[&]{applySide(2);});connect(reset,&QPushButton::clicked,draft,&QTextEdit::clear);
    auto *draftInfo=label(tr("此处仅为完整显示行的手工草稿，非逐字节文件；原始换行末尾、实时冲突索引及执行前复核均未核验。未标记解决。"),"info");layout->addWidget(draftInfo);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);int action=0;
    auto *mark=buttons->addButton(tr("标记已解决（写入未开放）"),QDialogButtonBox::ActionRole);mark->setObjectName("conflictResolveBlocked");mark->setEnabled(false);
    auto *back=buttons->addButton(tr("返回合并预览"),QDialogButtonBox::ActionRole);auto *prev=buttons->addButton(tr("上一段"),QDialogButtonBox::ActionRole);
    auto *external=buttons->addButton(tr("外部合并工具"),QDialogButtonBox::ActionRole);external->setObjectName("threeWayExternalMergePolicy");
    connect(external,&QPushButton::clicked,&dialog,[&]{
        if(!hasRepo_||active_||pending_||generation_!=gen||repo_.tree_id()!=context.tree_id()||pages_->currentWidget()!=historyPage_)return;
        // Retain only the exact existing redacted upper read request. No
        // inferred business task, historical output or new diagnostic IPC.
        std::optional<TaskAudit::Record> record;auto &audit=core_.taskAudit();
        if(requestId&&requestGeneration==gen&&audit.fetchScopeMatches(context.tree_id())&&!audit.currentRepository().isEmpty()&&!audit.currentTree().isEmpty()){
            int matches=0;for(const auto &row:audit.records())if(row.request==requestId&&row.generation==requestGeneration&&row.action==gitdock::v1::Request::kMergeConflict&&row.repository==audit.currentRepository()&&row.tree==audit.currentTree()){
                ++matches;if(!row.id.isEmpty()&&row.state==TaskAudit::Completed&&row.finished>=row.started)record=row;
            }
            if(matches!=1)record.reset();
        }
        showExternalToolPolicy(true,tr("共同祖先：%1\n目标：%2\n来源：%3\n路径：%4").arg(qs(context.base_oid()),qs(context.left_oid()),qs(context.right_oid()),qs(context.display_path())),nullptr,record);
    });
    const bool threeText=std::all_of(context.sides().begin(),context.sides().end(),[](const auto &side){return side.state()==gitdock::v1::CONFLICT_SIDE_TEXT;});
    if(!threeText){
        auto *why=label(context.sides(0).state()==gitdock::v1::CONFLICT_SIDE_MISSING?tr("共同祖先没有此文件：不能用空文件冒充基准。请返回并选择具有可用基准的版本／冲突路径。"):tr("至少一侧不是可用的普通 UTF-8 文本：文本合并已禁用，请返回并选择三侧及基准均可用的版本／冲突路径。"),"info");why->setObjectName("threeWayFileUnavailable");layout->addWidget(why);
    }
    auto *reuse=buttons->addButton(tr("查看复用候选（只读）"),QDialogButtonBox::ActionRole);reuse->setObjectName("threeWayFileReuse");reuse->setEnabled(threeText);connect(reuse,&QPushButton::clicked,&dialog,[&]{action=5;dialog.accept();});
    auto *simulate=buttons->addButton(tr("生成三方文件结果"),QDialogButtonBox::ActionRole);simulate->setObjectName("threeWayFileSimulate");simulate->setEnabled(threeText);simulate->setToolTip(threeText?tr("在私有文件上模拟，不写原文件"):tr("需三侧普通文本及可用基准"));connect(simulate,&QPushButton::clicked,&dialog,[&]{action=4;dialog.accept();});
    auto *ours=buttons->addButton(tr("冲突偏向目标左侧"),QDialogButtonBox::ActionRole);ours->setObjectName("threeWayFileOurs");ours->setEnabled(threeText);connect(ours,&QPushButton::clicked,&dialog,[&]{action=6;dialog.accept();});
    auto *theirs=buttons->addButton(tr("冲突偏向来源右侧"),QDialogButtonBox::ActionRole);theirs->setObjectName("threeWayFileTheirs");theirs->setEnabled(threeText);connect(theirs,&QPushButton::clicked,&dialog,[&]{action=7;dialog.accept();});
    auto *next=buttons->addButton(tr("下一段"),QDialogButtonBox::ActionRole);prev->setEnabled(offset>0);next->setEnabled(context.has_more());
    connect(back,&QPushButton::clicked,&dialog,[&]{action=1;dialog.accept();});connect(prev,&QPushButton::clicked,&dialog,[&]{action=2;dialog.accept();});
    connect(next,&QPushButton::clicked,&dialog,[&]{action=3;dialog.accept();});connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    setStatus(tr("已复核固定合并冲突路径的三方历史对象，未修改源仓库。"));
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||context.tree_id()!=repo_.tree_id()||gen!=generation_||pages_->currentWidget()!=historyPage_)return;
    if(action==1){gitdock::v1::Request r;auto *q=r.mutable_merge_preview();q->set_tree_id(context.tree_id());q->set_left_oid(context.left_oid());q->set_right_oid(context.right_oid());
        queue({Kind::MergePreview,std::move(r)});}
    else if(action>=4&&action<=7&&threeText){gitdock::v1::Request r;auto *q=r.mutable_three_way_file();q->set_tree_id(context.tree_id());q->set_left_oid(context.left_oid());q->set_right_oid(context.right_oid());q->set_base_oid(context.base_oid());q->set_path_key(context.path_key());q->set_expected_base_blob(context.sides(0).object_oid());q->set_expected_left_blob(context.sides(1).object_oid());q->set_expected_right_blob(context.sides(2).object_oid());q->set_include_reuse(action==5);q->set_preference(action==6?gitdock::v1::CONFLICT_PREFERENCE_TARGET:action==7?gitdock::v1::CONFLICT_PREFERENCE_SOURCE:gitdock::v1::CONFLICT_PREFERENCE_NONE);queue({Kind::ThreeWayFile,std::move(r)});}
    else if((action==2&&offset)||(action==3&&context.has_more())){gitdock::v1::Request r;auto *q=r.mutable_merge_conflict();q->set_tree_id(context.tree_id());
        q->set_left_oid(context.left_oid());q->set_right_oid(context.right_oid());q->set_base_oid(context.base_oid());q->set_path_key(context.path_key());
        q->set_offset(action==2?offset-80:offset+80);queue({Kind::MergeConflict,std::move(r)});}
}
void MainWindow::showResetRisk(const gitdock::v1::ResetRisk &r){
    if(r.worktree_inspected()||r.paths_size()>1000||r.overlap_count()>r.staged_count()){offline(tr("重置草稿无效，请重新打开仓库。"));return;}
    const auto gen=generation_;QDialog dialog(this);dialog.setWindowTitle(tr("重置影响草稿 · 只读"));dialog.resize(1050,710);auto *l=column(&dialog,16);l->addWidget(label(tr("重置当前分支 · 影响复核（只读）"),"title"));
    l->addWidget(label(tr("当前 HEAD：%1\n目标提交：%2").arg(qs(r.head_oid()),qs(r.target_oid()))));
    l->addWidget(label(tr("两个提交间有 %1 个路径变化；观察到 %2 个暂存变更，其中 %3 个路径重合。重合数不是数据损失预测。")
        .arg(r.paths_size()).arg(r.staged_count()).arg(r.overlap_count())));
    auto *split=new QSplitter(Qt::Horizontal);split->setObjectName("resetRiskSplit");auto *params=new QWidget;auto *p=column(params,14);p->addWidget(label(tr("重置方式 · 仅影响说明"),"section"));
    auto *soft=new QRadioButton(tr("软重置 · soft"));soft->setObjectName("resetSoftMode");auto *mixed=new QRadioButton(tr("混合重置 · mixed"));mixed->setObjectName("resetMixedMode");auto *hard=new QRadioButton(tr("硬重置 · hard"));hard->setObjectName("resetHardMode");mixed->setChecked(true);for(auto *mode:{soft,mixed,hard})p->addWidget(mode);
    auto *effects=label({},"info");effects->setObjectName("resetModeEffects");effects->setProperty("semanticInfo",true);auto effectPolicy=effects->sizePolicy();effectPolicy.setHorizontalPolicy(QSizePolicy::Expanding);effectPolicy.setVerticalPolicy(QSizePolicy::Minimum);effectPolicy.setHeightForWidth(true);effects->setSizePolicy(effectPolicy);effects->setMinimumHeight(effects->fontMetrics().lineSpacing()*3+22);
    auto updateMode=[&]{effects->setText(soft->isChecked()?tr("分支/HEAD：拟移动到固定目标。\n索引：保留。\n工作区：保留（未检查实时内容）。"):hard->isChecked()?tr("分支/HEAD：拟移动到固定目标。\n索引：替换为目标树。\n工作区：可能覆盖/删除；实时保护范围未核对，必须先独立核对备份。") :tr("分支/HEAD：拟移动到固定目标。\n索引：拟替换为目标树。\n工作区：保留（未检查实时内容）。"));};
    for(auto *mode:{soft,mixed,hard})connect(mode,&QRadioButton::toggled,&dialog,updateMode);updateMode();auto *write=blocked(tr("确认重置（尚未开放）"));write->setObjectName("resetRiskWriteBlocked");p->addStretch();auto *ps=new QScrollArea;ps->setWidget(params);ps->setWidgetResizable(true);ps->setFrameShape(QFrame::NoFrame);ps->setFocusPolicy(Qt::NoFocus);sizeToolScroll(ps,250,390);split->addWidget(ps);
    auto *pathsPane=new QWidget;auto *pathsLayout=column(pathsPane,12);pathsLayout->addWidget(label(tr("实际提交路径与索引重合"),"section"));auto *files=new QListWidget;files->setObjectName("resetRiskPaths");pathsLayout->addWidget(files,1);split->addWidget(pathsPane);split->setSizes({410,595});split->setStretchFactor(1,1);l->addWidget(split,1);l->addWidget(effects);
    for(const auto &p:r.paths()){
        QString change;
        switch(p.change()){
        case gitdock::v1::STAGED_ADDED:change=tr("新增");break;
        case gitdock::v1::STAGED_DELETED:change=tr("删除");break;
        case gitdock::v1::STAGED_MODIFIED:change=tr("修改");break;
        case gitdock::v1::STAGED_TYPE_CHANGED:change=tr("类型变化");break;
        default:offline(tr("无法识别路径变化。"));return;
        }
        files->addItem(tr("%1  %2%3").arg(change,qs(p.display_path()),p.staged_overlap()?tr("  [暂存重合]"):QString()));
    }
    l->addWidget(label(tr("soft：移动 HEAD（附着时移动当前分支），保留索引与工作树。\nmixed：同时将索引替换为目标树，原暂存状态会丢失，保留工作树。\nhard：还会覆盖或移除受影响的工作树路径，阻挡写入的未跟踪文件也可能被删除。")));
    l->addWidget(label(tr("实时修改、未跟踪与忽略文件均未检查。暂存统计仅反映索引差异，不含 intent-to-add；零重合不代表安全。没有执行重置。")));
    auto *inspect=button(tr("检查已有本地备份（不创建备份、不重置）"));l->addWidget(inspect);
    int action=0;connect(inspect,&QPushButton::clicked,&dialog,[&]{action=1;dialog.accept();});
    auto *rehearse=button(tr("创建并独立校验私有备份预演"));l->addWidget(rehearse);connect(rehearse,&QPushButton::clicked,&dialog,[&]{action=2;dialog.accept();});
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);buttons->addButton(write,QDialogButtonBox::ActionRole);
    connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);l->addWidget(buttons);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==r.tree_id()&&detailOid_==qs(r.target_oid())){
        if(action==1)requestBackupInspection();else if(action==2){gitdock::v1::Request req;auto *q=req.mutable_reset_rehearsal();q->set_tree_id(r.tree_id());q->set_head_oid(r.head_oid());q->set_target_oid(r.target_oid());queue({Kind::ResetRehearsal,std::move(req)});}
    }
}
void MainWindow::requestBackupInspection(){
    if(!hasRepo_||active_){setStatus(tr("请先打开可信仓库并等待当前查询完成。"));return;}
    const auto tree=repo_.tree_id();
    const auto chosen=QFileDialog::getOpenFileName(this,tr("选择已有 GitDock 备份（只读取）"),{},tr("GitDock 备份 (*.gda)"));
    if(chosen.isEmpty())return;
    const QFileInfo info(chosen);const auto path=info.canonicalFilePath();
    if(path.isEmpty()||!info.isFile()||info.isSymLink()){QMessageBox::warning(this,tr("备份未核验"),tr("请选择实际存在的普通 .gda 文件，不接受符号链接。"));return;}
    QMessageBox consent(QMessageBox::Question,tr("允许读取所选备份"),tr("只核验选中的备份文件和内部 SHA-256 校验：\n%1\n不显示备份中的文件内容，不创建恢复目录，也不执行重置。").arg(visiblePath(path)),QMessageBox::Yes|QMessageBox::No,this);consent.setObjectName("durableBackupReadConsent");
    consent.setTextFormat(Qt::PlainText);consent.setDefaultButton(QMessageBox::No);if(consent.exec()!=QMessageBox::Yes)return;
    if(!hasRepo_||active_||tree!=repo_.tree_id())return;
    gitdock::v1::Request r;auto *q=r.mutable_backup_inspect();q->set_tree_id(tree);q->set_archive_path(utf8(path));q->set_explicitly_selected(true);
    queue({Kind::BackupInspect,std::move(r)});
}
void MainWindow::showBackupInspection(const gitdock::v1::BackupInspection &v,const gitdock::v1::BackupInspectQuery &q){
    if(v.manifest_digest().size()!=32||v.independent_restore_proven()||v.source_match_proven()){
        offline(tr("无法识别备份核验范围，请重新打开仓库。"));return;
    }
    QDialog dialog(this);dialog.setWindowTitle(tr("本地备份内容核验 · 只读"));dialog.resize(720,480);auto *l=column(&dialog,16);
    l->addWidget(label(tr("内部文件及内容摘要核验通过。")));
    const QString digest=QString::fromLatin1(QByteArray::fromStdString(v.manifest_digest()).toHex());
    auto *seal=label(tr("清单摘要 (SHA-256)：%1").arg(digest));seal->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(seal);
    l->addWidget(label(tr("清单版本 %1 · 对象格式 %2 · 历史包 %3").arg(v.manifest_version()).arg(qs(v.object_format()),v.history_bundle_present()?tr("存在"):tr("无"))));
    l->addWidget(label(tr("引用 %1 项 · 索引 %2 项 · 工作树 %3 项（普通文件 %4）").arg(v.ref_count()).arg(v.index_count()).arg(v.worktree_count()).arg(v.worktree_file_count())));
    l->addWidget(label(tr("已核验唯一内容 %1 项，共 %2 字节。").arg(v.unique_content_count()).arg(v.verified_content_bytes())));
    l->addWidget(label(tr("当前仓库与备份来源未核对；未独立重建仓库；不能确认所有受影响工作区文件均可恢复。核验不授予硬重置或恢复权限。")));
    l->addWidget(label(v.raw_index_present()?tr("包含原始索引字节；可独立恢复检验。"):tr("未包含原始索引字节；此版本不能通过完整物理索引核验。")));
    int action=0;auto *next=button(tr("预检查新恢复目录（不创建）"));l->addWidget(next);connect(next,&QPushButton::clicked,&dialog,[&]{action=1;dialog.accept();});
    auto *independent=button(tr("独立恢复校验（仅私有临时目录）"));independent->setEnabled(v.raw_index_present());l->addWidget(independent);connect(independent,&QPushButton::clicked,&dialog,[&]{action=2;dialog.accept();});
    auto *restore=button(tr("恢复到全新独立仓库（先复核）"));restore->setEnabled(v.raw_index_present());l->addWidget(restore);connect(restore,&QPushButton::clicked,&dialog,[&]{action=3;dialog.accept();});
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);close->setFocus();
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=q.tree_id())return;
    if(action==2){gitdock::v1::Request req;auto *p=req.mutable_durable_backup_restore();*p->mutable_backup()=q;p->set_expected_manifest_digest(v.manifest_digest());queue({Kind::DurableBackupRestore,std::move(req)});return;}
    if(action!=1&&action!=3)return;
    const auto selectedParent=QFileDialog::getExistingDirectory(this,tr("选择计划恢复目录的现有父目录"));
    if(selectedParent.isEmpty())return;const auto parent=QFileInfo(selectedParent).canonicalFilePath();if(parent.isEmpty())return;
    bool ok=false;
    const auto leaf=QInputDialog::getText(this,tr("新目录名称"),tr("输入尚未存在的目录名称（不会创建）"),QLineEdit::Normal,{},&ok);
    if(!ok||leaf.isEmpty())return;
    const auto branch=QInputDialog::getText(this,tr("恢复分支草稿"),tr("输入计划使用的新本地分支名称"),QLineEdit::Normal,{},&ok);
    if(!ok||branch.isEmpty())return;
    if(!hasRepo_||active_||repo_.tree_id()!=q.tree_id())return;
    if(action==3){gitdock::v1::Request req;auto *p=req.mutable_durable_restore_target();*p->mutable_backup()=q;p->set_expected_manifest_digest(v.manifest_digest());p->set_target_parent(utf8(parent));p->set_target_leaf(utf8(leaf));p->set_branch_name(utf8(branch));p->set_explicitly_selected(true);queue({Kind::DurableRestoreTarget,std::move(req)});return;}
    gitdock::v1::Request r;auto *p=r.mutable_backup_restore_precheck();*p->mutable_backup()=q;p->set_tree_id(q.tree_id());
    p->set_expected_manifest_digest(v.manifest_digest());p->set_target_parent(utf8(parent));p->set_target_leaf(utf8(leaf));p->set_branch_name(utf8(branch));p->set_explicitly_selected(true);
    queue({Kind::BackupRestorePrecheck,std::move(r)});
}
void MainWindow::showBackupPrecheck(const gitdock::v1::BackupRestorePrecheck &v){
    if(v.execution_allowed()||v.backup().independent_restore_proven()||v.backup().source_match_proven()){
        offline(tr("恢复预检查状态无效，请重新打开。"));return;
    }
    QString target;
    switch(v.target_state()){
    case gitdock::v1::BACKUP_TARGET_STATE_AVAILABLE_OBSERVATION:target=tr("观察时目标目录未占用；未证明写权限或空间。");break;
    case gitdock::v1::BACKUP_TARGET_STATE_OCCUPIED:target=tr("目标目录或同名路径已经存在，禁止覆盖。");break;
    case gitdock::v1::BACKUP_TARGET_STATE_OVERLAP:target=tr("目标与原仓库或备份存在重叠风险，禁止恢复。");break;
    default:target=tr("目标目录状态未核实，禁止继续。");break;
    }
    const auto branch=!v.branch_name_eligible()?tr("分支名称不在当前安全子集。"):v.branch_collision_in_archive()?tr("分支与备份中已有引用可能冲突。"):tr("分支名称初步通过；未证明公共仓库可用性。");
    QMessageBox::information(this,tr("独立恢复预检查 · 未执行"),target+"\n"+branch+tr("\n备份摘要已重新核验，但未独立重建，未证明恢复能力。未创建目录或工作树，未修改原仓库。"));
}
void MainWindow::prepareSwitchRisk(){
    if(!hasRepo_||active_||detailOid_.isEmpty()||pages_->currentWidget()!=historyPage_)return;
    const auto tree=repo_.tree_id();const auto detail=detailOid_;const auto head=repo_.head_oid();
    const auto detached=tr("检出当前选择的提交（分离 HEAD）");
    QStringList choices{detached};QList<QString> oids{detail};
    for(const auto &b:repo_.branches()){
        const auto name=qs(b.name());
        if(!name.startsWith("refs/heads/"))continue;
        choices.append(name);oids.append(qs(b.oid()));
    }
    bool ok=false;const auto choice=QInputDialog::getItem(this,tr("检出 / 切换风险草稿"),tr("请选择固定目标，仅只读观察"),choices,0,false,&ok);
    if(!ok||!hasRepo_||active_||repo_.tree_id()!=tree||detailOid_!=detail||repo_.head_oid()!=head||pages_->currentWidget()!=historyPage_)return;
    const int i=choices.indexOf(choice);if(i<0||choices.count(choice)!=1)return;
    gitdock::v1::Request r;auto *q=r.mutable_switch_risk();q->set_tree_id(tree);q->set_head_oid(head);
    q->set_target_oid(utf8(oids.at(i)));if(i>0)q->set_local_branch(utf8(choice.mid(11)));
    queue({Kind::SwitchRisk,std::move(r)});
}
void MainWindow::showSwitchRisk(const gitdock::v1::SwitchRisk &risk){
    const auto &r=risk.impact();
    if(r.worktree_inspected()||r.paths_size()>1000||r.overlap_count()>r.staged_count()){offline(tr("切换草稿无效，请刷新。"));return;}
    const auto count=risk.detached_uncontained_count();const bool verified=risk.detached_branch_reachability_verified(),truncated=risk.detached_count_truncated();
    const bool leaving=repo_.head_ref().empty()&&r.head_oid()!=r.target_oid();
    if(risk.leaving_detached_head()!=leaving||(!verified&&(count||truncated))||(verified&&(!leaving||count>501||truncated!=(count==501)))){
        offline(tr("分离提交复核状态不一致，请刷新。"));return;
    }
    if(verified&&count){
        // First route to the existing GD215 preservation entry, not a
        // continuation of the original checkout/switch request.
        openOrdinaryDetachedPreserveReview(qs(r.target_oid()),count,truncated);return;
    }
    QDialog d(this);d.setWindowTitle(tr("检出 / 切换风险草稿 · 只读"));d.resize(700,520);auto *l=column(&d,16);
    l->addWidget(label(tr("当前 HEAD：%1\n目标：%2\n%3").arg(qs(r.head_oid()),qs(r.target_oid()),
        risk.local_branch().empty()?tr("分离 HEAD 检出"):tr("本地分支：%1").arg(qs(risk.local_branch())))));
    l->addWidget(label(tr("提交树路径变化 %1；暂存变更 %2；精确重合 %3。").arg(r.paths_size()).arg(r.staged_count()).arg(r.overlap_count())));
    auto *files=new QListWidget;l->addWidget(files,1);
    for(const auto &p:r.paths())files->addItem(qs(p.display_path())+(p.staged_overlap()?tr("  [暂存重合]"):QString()));
    if(risk.staged_path_prefix_overlap())l->addWidget(label(tr("发现暂存路径与目标差异有目录/文件前缀重合。")));
    if(risk.other_worktree_uses_branch())l->addWidget(label(tr("目标分支已被其他注册工作树使用，不可据此切换。")));
    if(risk.leaving_detached_head())l->addWidget(label(verified?tr("当前本地分支观察包含分离尖端；并非实际切换许可。"):tr("将离开分离 HEAD；本地分支包含关系未知，请先保留恢复位置。")));
    l->addWidget(label(tr("实时修改、未跟踪/忽略路径、文件系统规则未检查；没有安全切换许可。未执行检出、切换、贮藏、清理或写入。")));
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&d);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(buttons);d.exec();
}
void MainWindow::prepareTagDraft(){
    if(!hasRepo_||active_||detailOid_.isEmpty()||pages_->currentWidget()!=historyPage_)return;
    const auto tree=repo_.tree_id();const auto target=detailOid_;bool ok=false;
    auto name=QInputDialog::getText(this,tr("创建标签草稿（只读）"),tr("输入本地短标签名"),QLineEdit::Normal,QString(),&ok);
    if(!ok)return;
    const QStringList types{tr("附注标签"),tr("轻量标签")};
    const auto type=QInputDialog::getItem(this,tr("标签类型"),tr("选择标签类型（仅草稿）"),types,0,false,&ok);
    if(!ok)return;
    const bool annotated=type==types.first();QString message;
    if(annotated){message=QInputDialog::getMultiLineText(this,tr("标签说明"),tr("输入附注说明"),QString(),&ok);if(!ok)return;}
    if(!hasRepo_||active_||repo_.tree_id()!=tree||detailOid_!=target||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_tag_draft();q->set_tree_id(tree);q->set_target_oid(utf8(target));q->set_name(utf8(name));q->set_annotated(annotated);q->set_message(utf8(message));
    queue({Kind::TagDraft,std::move(r)});
}
void MainWindow::showTagDraft(const gitdock::v1::TagDraft &d,const std::string &message){
    QString finding;
    switch(d.status()){
    case gitdock::v1::TAG_DRAFT_NO_KNOWN_COLLISION:finding=tr("未观察到本地精确、层级或大小写冲突。");break;
    case gitdock::v1::TAG_DRAFT_EXACT_EXISTS:finding=tr("本地标签已存在，不会覆盖。");break;
    case gitdock::v1::TAG_DRAFT_HIERARCHY_EXISTS:finding=tr("标签命名层级冲突。");break;
    case gitdock::v1::TAG_DRAFT_CASE_COLLISION:finding=tr("潜在大小写命名冲突。");break;
    default:offline(tr("未识别标签草稿状态"));return;
    }
    QDialog dialog(this);dialog.setWindowTitle(tr("标签草稿 · 只读"));dialog.resize(640,340);auto *l=column(&dialog,16);
    l->addWidget(label(tr("本地标签：%1\n目标提交：%2\n类型：%3").arg(qs(d.name()),qs(d.target_oid()),d.annotated()?tr("附注标签"):tr("轻量标签"))));
    l->addWidget(label(finding));if(!d.existing_oid().empty())l->addWidget(label(tr("冲突引用对象：%1").arg(qs(d.existing_oid()))));
    l->addWidget(label(d.signing_hint()?tr("检测到本地签名或相关配置提示，实际签名策略未知。"):tr("未检测到本地签名配置提示，实际签名策略仍未知。")));
    l->addWidget(label(tr("当前草稿未创建、签名或推送标签。仅严格普通仓库可进一步复核首次轻量或未签名附注标签；签名暂不开放。")));
    if(d.annotated()){
        auto *draft=new QTextEdit(&dialog);draft->setObjectName("ordinaryAnnotatedTagOriginalDraft");draft->setReadOnly(true);draft->setPlainText(qs(message));draft->setMaximumHeight(90);l->addWidget(draft);
    }
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);l->addWidget(buttons);
#ifdef Q_OS_LINUX
    if(d.annotated()&&!d.signing_hint()&&d.status()==gitdock::v1::TAG_DRAFT_NO_KNOWN_COLLISION&&d.target_oid()==repo_.head_oid()&&!repo_.bare()&&!repo_.shallow()&&repo_.sequence().empty()&&repo_.head_ref()=="refs/heads/main"&&repo_.branches_size()==1&&!repo_.branches_truncated()&&d.name().find('/')==std::string::npos){
        auto *create=buttons->addButton(tr("仅创建未签名附注标签 · 选择备份"),QDialogButtonBox::ActionRole);create->setObjectName("ordinaryAnnotatedTagCreateOnly");connect(create,&QPushButton::clicked,&dialog,[&]{dialog.done(43);});
    }
    if(!d.annotated()&&d.status()==gitdock::v1::TAG_DRAFT_NO_KNOWN_COLLISION&&d.target_oid()==repo_.head_oid()&&!repo_.bare()&&!repo_.shallow()&&repo_.sequence().empty()&&repo_.head_ref()=="refs/heads/main"&&repo_.branches_size()==1&&!repo_.branches_truncated()&&d.name().find('/')==std::string::npos){
        auto *create=buttons->addButton(tr("仅创建轻量标签 · 选择备份及保管目录"),QDialogButtonBox::ActionRole);create->setObjectName("ordinaryLightweightTagCreateOnly");connect(create,&QPushButton::clicked,&dialog,&QDialog::accept);
    }
#endif
    const auto gen=generation_;const auto choice=dialog.exec();
    if(generation_==gen&&hasRepo_&&!active_&&d.tree_id()==repo_.tree_id()&&d.target_oid()==repo_.head_oid()&&pages_->currentWidget()==historyPage_){
        if(choice==QDialog::Accepted&&!d.annotated())prepareOrdinaryRef(d.tree_id(),d.name(),d.target_oid(),true);
        if(choice==43&&d.annotated())prepareOrdinaryAnnotatedTag(d,message);
    }
}
void MainWindow::prepareBranchDraft(){
    if(!hasRepo_||active_||detailOid_.isEmpty()||pages_->currentWidget()!=historyPage_)return;
    const QString target=detailOid_;const auto tree=repo_.tree_id();bool ok=false;
    const auto name=QInputDialog::getText(this,tr("新建/恢复分支草稿（只读）"),
        tr("输入本地短分支名，检查命名与当前引用冲突。不会创建分支、切换工作树或重置提交。"),QLineEdit::Normal,
        QStringLiteral("recovery/%1").arg(target.left(12)),&ok);
    if(!ok||!hasRepo_||active_||repo_.tree_id()!=tree||detailOid_!=target||pages_->currentWidget()!=historyPage_)return;
    if(name.isEmpty()||utf8(name).size()>240){setStatus(tr("请输入不超过 240 UTF-8 字节的本地短分支名。"));return;}
    gitdock::v1::Request r;auto *q=r.mutable_branch_draft();q->set_tree_id(tree);q->set_target_oid(utf8(target));q->set_name(utf8(name));
    queue({Kind::BranchDraft,std::move(r)});
}
void MainWindow::showBranchDraft(const gitdock::v1::BranchDraft &draft){
    const bool boundLog=reflogDraftGeneration_==generation_&&reflogDraftTarget_==qs(draft.target_oid());
    const auto recoveryDigest=boundLog?reflogDraftDigest_:std::string();const auto recoveryRow=reflogDraftRow_;
    reflogDraftTarget_.clear();reflogDraftGeneration_=0;reflogDraftDigest_.clear();reflogDraftRow_=0;
    if(qs(draft.target_oid())!=detailOid_&&!boundLog)return;
    QString finding;
    switch(draft.status()){
    case gitdock::v1::BRANCH_DRAFT_NO_KNOWN_COLLISION:finding=tr("当前未发现精确名称或层级引用冲突。");break;
    case gitdock::v1::BRANCH_DRAFT_EXACT_EXISTS:finding=tr("已有同名本地分支；请重新命名，不会覆盖。");break;
    case gitdock::v1::BRANCH_DRAFT_ANCESTOR_EXISTS:finding=tr("父级名称已被本地分支使用；请更换名称。");break;
    case gitdock::v1::BRANCH_DRAFT_DESCENDANT_EXISTS:finding=tr("本地引用已占用此名称下的子路径；请更换名称。");break;
    default:offline(tr("未识别的分支草稿状态，请重新打开仓库。"));return;
    }
    QDialog dialog(this);dialog.setWindowTitle(tr("分支草稿复核结果"));dialog.resize(640,280);auto *layout=column(&dialog,20);
    layout->addWidget(label(tr("拟建分支：%1\n目标提交：%2").arg(qs(draft.name()),qs(draft.target_oid()))));
    layout->addWidget(label(finding));layout->addWidget(label(tr("仅为只读草稿；大小写、外部并发与文件系统规则仍须真实执行前复核。没有创建或切换分支，也没有修改仓库。")));
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
#ifdef Q_OS_LINUX
    if(boundLog&&recoveryDigest.size()==32&&recoveryRow>0&&draft.target_oid()!=repo_.head_oid()&&draft.status()==gitdock::v1::BRANCH_DRAFT_NO_KNOWN_COLLISION&&!repo_.bare()&&!repo_.shallow()&&repo_.sequence().empty()&&repo_.head_ref()=="refs/heads/main"&&repo_.branches_size()==1&&!repo_.branches_truncated()&&draft.name().find('/')==std::string::npos){
        auto *create=buttons->addButton(tr("新建历史恢复分支 · 选择备份"),QDialogButtonBox::ActionRole);create->setObjectName("ordinaryHistoricalBranchCreateOnly");connect(create,&QPushButton::clicked,&dialog,[&]{dialog.done(44);});
    }
    if(draft.status()==gitdock::v1::BRANCH_DRAFT_NO_KNOWN_COLLISION&&draft.target_oid()==repo_.head_oid()&&!repo_.bare()&&!repo_.shallow()&&repo_.sequence().empty()&&repo_.head_ref()=="refs/heads/main"&&repo_.branches_size()==1&&!repo_.branches_truncated()&&draft.name().find('/')==std::string::npos){
        auto *create=buttons->addButton(tr("仅创建分支 · 选择备份及保管目录"),QDialogButtonBox::ActionRole);create->setObjectName("ordinaryBranchCreateOnly");connect(create,&QPushButton::clicked,&dialog,&QDialog::accept);
    }
#endif
    setStatus(finding+tr(" 未写入仓库。"));const auto gen=generation_;const auto choice=dialog.exec();
    if(choice==QDialog::Accepted)prepareOrdinaryBranch(draft);
    if(choice==44&&generation_==gen&&hasRepo_&&!active_&&draft.tree_id()==repo_.tree_id()&&pages_->currentWidget()==historyPage_)prepareOrdinaryHistoricalBranch(draft,recoveryRow,recoveryDigest);
}
void MainWindow::requestCommitTree(const std::string &directory,uint32_t offset,const std::string &expectedDirectoryOid){
    if(!hasRepo_||active_||detailOid_.isEmpty()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_commit_tree();q->set_tree_id(repo_.tree_id());q->set_oid(utf8(detailOid_));
    q->set_directory(directory);q->set_offset(offset);q->set_expected_directory_oid(expectedDirectoryOid);queue({Kind::CommitTree,std::move(r)});
}
void MainWindow::showCommitTree(const gitdock::v1::CommitTreePage &page){
    if(qs(page.oid())!=detailOid_)return;
    const auto width=repo_.object_format()=="sha256"?64u:40u;
    auto fullOid=[width](const std::string &id){return id.size()==width&&id.find_first_not_of("0123456789abcdef")==std::string::npos&&id.find_first_not_of('0')!=std::string::npos;};
    if(!fullOid(page.oid())||(page.directory().empty()?!page.directory_oid().empty():!fullOid(page.directory_oid()))){offline(tr("固定目录对象标识不一致"));return;}
    if(page.missing_directory()){
        if(page.directory().empty()||page.offset()!=0||page.total()!=0||!page.entries().empty()){offline(tr("缺失目录结果范围不一致"));return;}
        const auto gen=generation_;
        QDialog dialog(this);dialog.setObjectName("commitTreeMissingDirectory");dialog.setWindowTitle(tr("固定提交目录 · 对象不可读取"));dialog.resize(820,400);
        auto *l=column(&dialog);auto *scope=label(tr("固定提交：%1\n目录：%2\n对象：%3").arg(qs(page.oid()),qs(page.display_directory()),qs(page.directory_oid())));
        scope->setObjectName("commitTreeMissingDirectoryScope");l->addWidget(scope);
        auto *state=label(tr("父树记录的目录对象尚不可读取；项目数未知，不会显示成空目录。没有自动下载或以工作区内容替代。"),"info");
        state->setObjectName("commitTreeMissingDirectoryState");l->addWidget(state);
        l->addWidget(label(tr("可另行选择已配置远端并查看抓取前安全复核；不保证该远端包含此对象，不会自动联网。")));
        auto *review=button(tr("选择远端 · 抓取前安全复核（只读）"));review->setObjectName("commitMissingDirectoryFetchReview");l->addWidget(review);
        auto *back=button(tr("返回上级目录"));back->setObjectName("commitMissingDirectoryBack");l->addWidget(back);
        auto *close=button(tr("关闭"));l->addWidget(close);int action=0;
        connect(review,&QPushButton::clicked,&dialog,[&]{action=1;dialog.accept();});connect(back,&QPushButton::clicked,&dialog,[&]{action=2;dialog.accept();});connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);close->setFocus();
        if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=page.tree_id()||detailOid_!=qs(page.oid())||pages_->currentWidget()!=historyPage_)return;
        if(action==1){remoteReviewTab_=1;gitdock::v1::Request r;r.mutable_remote_config()->set_tree_id(page.tree_id());queue({Kind::RemoteConfig,std::move(r)});}
        else if(action==2){const auto split=page.directory().rfind('/');requestCommitTree(split==std::string::npos?std::string{}:page.directory().substr(0,split));}
        return;
    }
    const auto offset=page.offset(),total=page.total();
    if(offset%100||total>10000||offset>total||(offset&&offset==total)||page.entries_size()!=static_cast<int>(std::min(100u,total-offset))){
        offline(tr("文件树结果范围不一致，请重新打开仓库。"));return;}
    const std::string prefix=page.directory().empty()?std::string{}:page.directory()+"/";
    QSet<QByteArray> seen;
    for(const auto &entry:page.entries()){
        const auto &path=entry.path_key(),&id=entry.oid();
        if(path.size()>4096||path.size()<=prefix.size()||path.compare(0,prefix.size(),prefix)!=0||
            path.find('/',prefix.size())!=std::string::npos||path.find('\0')!=std::string::npos||
            path.substr(prefix.size())=="."||path.substr(prefix.size())==".."||id.size()!=page.oid().size()||
            !std::all_of(id.begin(),id.end(),[](char c){return (c>='0'&&c<='9')||(c>='a'&&c<='f');})||
            (entry.mode()!=0040000&&entry.mode()!=0100644&&entry.mode()!=0100755&&entry.mode()!=0120000&&entry.mode()!=0160000)){
            offline(tr("文件树路径或对象类型不一致，请重新打开仓库。"));return;}
        const QByteArray key(path.data(),static_cast<qsizetype>(path.size()));
        if(seen.contains(key)){offline(tr("文件树包含重复路径，请重新打开仓库。"));return;}seen.insert(key);
    }
    const auto gen=generation_;QDialog dialog(this);dialog.setWindowTitle(tr("固定提交文件树"));dialog.resize(1180,650);auto *layout=column(&dialog,16);
    const auto summary=tr("目录：%1\n提交：%2\n本页 %3 至 %4，共 %5 项。仅浏览历史对象，链接和子模块不展开。")
        .arg(qs(page.display_directory()),qs(page.oid())).arg(total?offset+1:0).arg(offset+page.entries_size()).arg(total);
    layout->addWidget(label(tr("列出文件树 · git ls-tree（只读）"),"title"));layout->addWidget(label(summary));setStatus(summary);
    auto *table=new QTableWidget(page.entries_size(),3,&dialog);table->setObjectName("commitTreeResults");table->setAccessibleName(tr("固定提交文件树条目"));
    table->setHorizontalHeaderLabels({tr("路径"),tr("类型"),tr("对象")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);table->setColumnWidth(1,130);table->setColumnWidth(2,180);
    for(int i=0;i<page.entries_size();++i){const auto &entry=page.entries(i);QString type;
        switch(entry.mode()){case 0040000:type=tr("目录");break;case 0100644:type=tr("普通文件");break;case 0100755:type=tr("可执行文件");break;
            case 0120000:type=tr("符号链接（仅元数据）");break;default:type=tr("子模块（仅元数据）");break;}
        table->setItem(i,0,new QTableWidgetItem(qs(entry.display_path())));table->setItem(i,1,new QTableWidgetItem(type));
        auto *object=new QTableWidgetItem(qs(entry.oid()).left(12));object->setToolTip(qs(entry.oid()));table->setItem(i,2,object);
    }
    auto *split=new QSplitter(Qt::Horizontal);split->setObjectName("commitTreeQuerySplit");auto *params=new QWidget;auto *p=column(params,14);p->addWidget(label(tr("参数配置"),"section"));
    p->addWidget(label(tr("版本（固定完整对象）")));auto *version=label(qs(page.oid()),"info");version->setObjectName("commitTreeVersion");p->addWidget(version);
    p->addWidget(label(tr("路径（仅当前树内）")));auto *directory=label(qs(page.display_directory()),"info");directory->setObjectName("commitTreeDirectory");p->addWidget(directory);
    auto *filter=new QLineEdit;filter->setObjectName("commitTreePageFilter");filter->setPlaceholderText(tr("筛选已读取本页路径"));filter->setClearButtonEnabled(true);p->addWidget(filter);
    auto *raw=new QCheckBox(tr("显示完整对象标识与模式"));raw->setObjectName("commitTreeRaw");p->addWidget(raw);
    p->addWidget(label(tr("按目录逐级查询。链接与子模块仅展示元数据；对象大小需显式查询，不猜测。不会获取远端对象或切换工作树。"),"info"));p->addStretch();split->addWidget(params);
    auto *resultPane=new QWidget;auto *resultLayout=column(resultPane,12);resultLayout->addWidget(label(tr("查询结果 · %1 项（本页 %2）").arg(total).arg(page.entries_size()),"section"));resultLayout->addWidget(table,1);split->addWidget(resultPane);split->setSizes({330,820});split->setStretchFactor(1,1);layout->addWidget(split,1);
    connect(raw,&QCheckBox::toggled,&dialog,[&](bool show){int width=180;for(int i=0;i<page.entries_size();++i){const auto &e=page.entries(i);const auto value=show?qs(e.oid())+" / "+QString::number(e.mode(),8):qs(e.oid()).left(12);table->item(i,2)->setText(value);if(show)width=std::max(width,table->fontMetrics().horizontalAdvance(value)+28);}table->setColumnWidth(2,std::min(900,width));});
    connect(filter,&QLineEdit::textChanged,&dialog,[&](const QString&query){table->clearSelection();for(int i=0;i<table->rowCount();++i)table->setRowHidden(i,!table->item(i,0)->text().contains(query,Qt::CaseInsensitive));});
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);int action=0;
    auto *refresh=buttons->addButton(tr("运行当前查询"),QDialogButtonBox::ActionRole);connect(refresh,&QPushButton::clicked,&dialog,[&]{action=8;dialog.accept();});
    auto *up=buttons->addButton(tr("上级目录"),QDialogButtonBox::ActionRole);up->setEnabled(!page.directory().empty());
    auto *prev=buttons->addButton(tr("上一页"),QDialogButtonBox::ActionRole);prev->setEnabled(offset>0);
    auto *next=buttons->addButton(tr("下一页"),QDialogButtonBox::ActionRole);next->setEnabled(offset+page.entries_size()<total);
    auto *open=buttons->addButton(tr("打开选中项"),QDialogButtonBox::ActionRole);open->setObjectName("commitTreeOpenSelected");open->setEnabled(false);
    auto *history=buttons->addButton(tr("选中文件历史"),QDialogButtonBox::ActionRole);history->setEnabled(false);
    auto *lineScope=buttons->addButton(tr("核对行范围 / 追溯"),QDialogButtonBox::ActionRole);lineScope->setObjectName("commitTreeLineScope");lineScope->setEnabled(false);
    auto selectable=[&]{const auto row=table->currentRow();return row>=0&&row<page.entries_size()&&!table->isRowHidden(row)&&!table->selectedItems().isEmpty()&&
        (page.entries(row).mode()==0040000||page.entries(row).mode()==0100644||page.entries(row).mode()==0100755);};
    auto fileSelected=[&]{return selectable()&&page.entries(table->currentRow()).mode()!=0040000&&!repo_.shallow();};
    auto anySelected=[&]{return table->currentRow()>=0&&table->currentRow()<page.entries_size()&&!table->isRowHidden(table->currentRow())&&!table->selectedItems().isEmpty();};
    auto *attrs=buttons->addButton(tr("提交文件属性"),QDialogButtonBox::ActionRole);attrs->setEnabled(false);
    auto *metadata=buttons->addButton(tr("对象元数据"),QDialogButtonBox::ActionRole);metadata->setEnabled(false);
    auto *copy=buttons->addButton(tr("复制对象 ID"),QDialogButtonBox::ActionRole);copy->setEnabled(false);
    auto *copyPath=buttons->addButton(tr("复制路径"),QDialogButtonBox::ActionRole);copyPath->setEnabled(false);
    auto utf8Path=[&]{if(!anySelected())return false;const auto &path=page.entries(table->currentRow()).path_key();return utf8(qs(path))==path;};
    connect(copyPath,&QPushButton::clicked,&dialog,[&]{if(utf8Path())QApplication::clipboard()->setText(qs(page.entries(table->currentRow()).path_key()));});
    auto regular=[&]{return selectable()&&page.entries(table->currentRow()).mode()!=0040000;};
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&]{attrs->setEnabled(regular());metadata->setEnabled(anySelected());copy->setEnabled(anySelected());copyPath->setEnabled(utf8Path());});
    connect(attrs,&QPushButton::clicked,&dialog,[&]{if(regular()){action=6;dialog.accept();}});
    connect(metadata,&QPushButton::clicked,&dialog,[&]{if(anySelected()){action=7;dialog.accept();}});
    connect(copy,&QPushButton::clicked,&dialog,[&]{if(anySelected())QApplication::clipboard()->setText(qs(page.entries(table->currentRow()).oid()));});
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&]{open->setEnabled(selectable());history->setEnabled(fileSelected());lineScope->setEnabled(regular());});
    connect(history,&QPushButton::clicked,&dialog,[&]{if(fileSelected()){action=5;dialog.accept();}});
    connect(lineScope,&QPushButton::clicked,&dialog,[&]{if(regular()){action=9;dialog.accept();}});
    connect(table,&QTableWidget::cellDoubleClicked,&dialog,[&](int,int){if(selectable()){action=4;dialog.accept();}});
    connect(up,&QPushButton::clicked,&dialog,[&]{action=1;dialog.accept();});connect(prev,&QPushButton::clicked,&dialog,[&]{action=2;dialog.accept();});
    connect(next,&QPushButton::clicked,&dialog,[&]{action=3;dialog.accept();});connect(open,&QPushButton::clicked,&dialog,[&]{if(selectable()){action=4;dialog.accept();}});
    connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||page.tree_id()!=repo_.tree_id()||gen!=generation_||qs(page.oid())!=detailOid_||pages_->currentWidget()!=historyPage_)return;
    if(action==8)requestCommitTree(page.directory(),offset,page.directory_oid());
    else if(action==1){const auto split=page.directory().rfind('/');requestCommitTree(split==std::string::npos?std::string{}:page.directory().substr(0,split));}
    else if(action==2)requestCommitTree(page.directory(),offset-100,page.directory_oid());
    else if(action==3)requestCommitTree(page.directory(),offset+100,page.directory_oid());
    else if(action==4&&selectable()){const auto &entry=page.entries(table->currentRow());
        if(entry.mode()==0040000)requestCommitTree(entry.path_key(),0,entry.oid());else{
            // The tree can contain a real entry whose referenced blob is
            // absent. Bind the actual entry OID and classify it before
            // opening content; an absent object is never an empty file.
            gitdock::v1::Request r;auto *q=r.mutable_commit_line_scope();q->set_tree_id(page.tree_id());q->set_oid(page.oid());q->set_path_key(entry.path_key());
            q->set_expected_blob_oid(entry.oid());queue({Kind::CommitTreeFileOpenScope,std::move(r)});
        }
    }else if(action==9&&regular()){
        const auto &entry=page.entries(table->currentRow());gitdock::v1::Request r;auto *q=r.mutable_commit_line_scope();
        q->set_tree_id(page.tree_id());q->set_oid(page.oid());q->set_path_key(entry.path_key());q->set_expected_blob_oid(entry.oid());queue({Kind::CommitLineScope,std::move(r)});
    }else if(action==6&&regular()){
        gitdock::v1::Request r;auto *q=r.mutable_commit_attributes();q->set_tree_id(page.tree_id());q->set_oid(page.oid());q->set_path_key(page.entries(table->currentRow()).path_key());queue({Kind::CommitAttributes,std::move(r)});
    }else if(action==7&&anySelected()){
        gitdock::v1::Request r;auto *q=r.mutable_object_metadata();q->set_tree_id(page.tree_id());q->set_oid(page.entries(table->currentRow()).oid());queue({Kind::ObjectMetadata,std::move(r)});
    }else if(action==5&&fileSelected()){
        gitdock::v1::Request r;auto *q=r.mutable_file_history();q->set_tree_id(page.tree_id());q->set_oid(page.oid());
        q->set_path_key(page.entries(table->currentRow()).path_key());queue({Kind::FileHistory,std::move(r)});
    }
}
void MainWindow::showLargeFiles(const gitdock::v1::LargeFiles &f){
    if(qs(f.oid())!=detailOid_||f.entries_size()>100||f.entries_size()!=int(std::min(f.regular_count(),100u)))return;
    QDialog dialog(this);dialog.setWindowTitle(tr("固定提交大文件检查"));dialog.resize(960,550);auto *layout=column(&dialog,16);
    layout->addWidget(label(tr("普通文件 %1 个，共 %2 字节；其他条目 %3 个（不计入普通文件大小）。显示最大的 %4 个文件。").arg(f.regular_count()).arg(qulonglong(f.logical_bytes())).arg(f.other_count()).arg(f.entries_size())));
    layout->addWidget(label(tr("按路径累计提交逻辑大小，重复 blob 分别计数。不是仓库占用、历史或 LFS 远端大小；没有读取文件正文、没有下载。")));
    auto *table=new QTableWidget(f.entries_size(),3,&dialog);table->setHorizontalHeaderLabels({tr("提交路径"),tr("字节数"),tr("对象 ID")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);
    for(int i=0;i<f.entries_size();++i){const auto &row=f.entries(i);table->setItem(i,0,new QTableWidgetItem(qs(row.display_path())));table->setItem(i,1,new QTableWidgetItem(QString::number(qulonglong(row.size()))));auto *item=new QTableWidgetItem(qs(row.oid()).left(12));item->setToolTip(qs(row.oid()));table->setItem(i,2,item);}
    layout->addWidget(table,1);auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);auto *inspect=buttons->addButton(tr("查看对象元数据"),QDialogButtonBox::AcceptRole);inspect->setEnabled(false);
    auto selected=[&]{return table->currentRow()>=0&&table->currentRow()<f.entries_size()&&!table->selectedItems().isEmpty();};
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&]{inspect->setEnabled(selected());});connect(buttons,&QDialogButtonBox::accepted,&dialog,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    if(dialog.exec()==QDialog::Accepted&&selected()&&hasRepo_&&!active_&&f.tree_id()==repo_.tree_id()&&qs(f.oid())==detailOid_){
        gitdock::v1::Request r;auto *q=r.mutable_object_metadata();q->set_tree_id(f.tree_id());q->set_oid(f.entries(table->currentRow()).oid());queue({Kind::ObjectMetadata,std::move(r)});
    }
}
void MainWindow::showCommitAttributes(const gitdock::v1::CommitAttributes &a){
    if(qs(a.oid())!=detailOid_||a.attributes_size()>256)return;
    QDialog dialog(this);dialog.setWindowTitle(tr("固定提交文件属性"));dialog.resize(680,430);auto *layout=column(&dialog,16);
    layout->addWidget(label(tr("%1\n固定提交 %2，仅读取提交中的属性，不使用工作树或本地属性。").arg(qs(a.display_path()),qs(a.oid()))));
    auto *table=new QTableWidget(a.attributes_size(),2,&dialog);table->setHorizontalHeaderLabels({tr("属性"),tr("值")});
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->horizontalHeader()->setStretchLastSection(true);
    for(int i=0;i<a.attributes_size();++i){const auto &r=a.attributes(i);table->setItem(i,0,new QTableWidgetItem(qs(r.name())));table->setItem(i,1,new QTableWidgetItem(qs(r.value())));}
    if(!a.attributes_size())layout->addWidget(label(tr("未设置属性。")));
    layout->addWidget(table,1);auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);
    auto *inspect=buttons->addButton(tr("查看对象元数据"),QDialogButtonBox::AcceptRole);
    connect(inspect,&QPushButton::clicked,&dialog,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&a.tree_id()==repo_.tree_id()&&qs(a.oid())==detailOid_){
        gitdock::v1::Request r;auto *q=r.mutable_object_metadata();q->set_tree_id(a.tree_id());q->set_oid(a.blob_oid());queue({Kind::ObjectMetadata,std::move(r)});
    }
}
void MainWindow::queryLiveAttributes(const QString &selectedPath,bool stagedOnly){
    if(!hasRepo_||repo_.bare()||pending_)return;
    const bool replacing=active_&&active_->kind==Kind::LiveAttributes&&!cancelSent_&&
        active_->request.generation()==generation_&&active_->request.live_attributes().tree_id()==repo_.tree_id();
    if(active_&&!replacing)return;
    const auto tree=repo_.tree_id();
    QString initialPath=selectedPath;bool initialStaged=stagedOnly;quint64 retiredId=0;
    if(replacing){
        const auto &old=active_->request.live_attributes();
        initialPath=qs(old.path());initialStaged=old.staged_only();retiredId=active_->request.request_id();
        // Opening replacement selection deliberately retires the old read
        // immediately. Even a result arriving in this nested dialog cannot
        // open the old result or become the new selected path.
        ++generation_;setStatus(tr("旧属性查询已失效；请选择新路径并重新授权。"));updateControls();
    }
    const auto selectionGeneration=generation_;
    QDialog d(this);d.resize(730,320);d.setWindowTitle(tr("当前文件属性 · 本地范围"));d.setObjectName("liveAttributesQueryDialog");auto *l=column(&d,16);
    if(replacing){auto *notice=label(tr("原查询已失效。重新选择路径和范围；旧结果不会应用。"),"info");notice->setObjectName("liveAttributesRetiredNotice");l->addWidget(notice);}
    l->addWidget(label(tr("实际读取选定普通路径的暂存区与工作树属性；不会运行属性驱动、过滤器或外部程序。"),"info"));
    auto *path=new QLineEdit(&d);path->setObjectName("liveAttributesPath");path->setPlaceholderText(tr("assets/demo.xlsx（仓库相对路径）"));path->setText(initialPath);l->addWidget(path);
    auto *staged=new QCheckBox(tr("仅检查暂存属性（不读取当前工作树规则文件）"),&d);staged->setObjectName("liveAttributesStagedOnly");staged->setChecked(initialStaged);l->addWidget(staged);
    auto *consent=new QCheckBox(tr("仅本仓库属性；排除用户、系统及外部全局规则"),&d);consent->setObjectName("liveAttributesConsent");l->addWidget(consent);
    auto *run=button(tr("检查属性"),true);run->setObjectName("liveAttributesRun");l->addWidget(run);
    auto refresh=[&]{run->setEnabled(consent->isChecked()&&!path->text().trimmed().isEmpty());};connect(path,&QLineEdit::textChanged,&d,[&]{refresh();});connect(consent,&QCheckBox::toggled,&d,[&]{refresh();});refresh();
    connect(run,&QPushButton::clicked,&d,&QDialog::accept);auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto dialogResult=d.exec();
    const bool retiredStillActive=retiredId&&active_&&active_->kind==Kind::LiveAttributes&&active_->request.request_id()==retiredId;
    if(dialogResult!=QDialog::Accepted||!run->isEnabled()||!hasRepo_||repo_.tree_id()!=tree||
       generation_!=selectionGeneration||pending_||(active_&&!retiredStillActive)){
        if(retiredStillActive&&!pending_)cancelActive();
        updateControls();return;
    }
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request r;auto *q=r.mutable_live_attributes();q->set_tree_id(tree);q->set_path(utf8(path->text()));q->set_staged_only(staged->isChecked());q->set_explicitly_local_rules_only(true);queue({Kind::LiveAttributes,std::move(r)});
}
void MainWindow::showLiveAttributes(const gitdock::v1::LiveAttributesResult &v){
    QDialog d(this);d.resize(1180,720);d.setWindowTitle(tr("当前文件属性 · 实际索引/工作树"));d.setObjectName("liveAttributesResultDialog");auto *l=column(&d,16);l->setSpacing(10);
    auto *heading=new QHBoxLayout;l->addLayout(heading);heading->addWidget(label(tr("文件属性"),"title"));auto *badge=label(tr("git check-attr · 只读"),"info");heading->addWidget(badge);heading->addStretch();
    auto *split=new QSplitter(Qt::Horizontal,&d);split->setObjectName("liveAttributesSplit");split->setChildrenCollapsible(false);l->addWidget(split,1);
    auto *left=new QWidget(split);auto *parameters=column(left,12);parameters->setSpacing(8);left->setMinimumWidth(230);
    parameters->addWidget(label(tr("查询条件 · 已观察"),"section"));parameters->addWidget(label(tr("检查路径")));
    const auto selectedPath=qs(v.selection().path());
    auto exactField=[&](QWidget *parent,const QString &name,const QString &text){auto *f=new QLineEdit(parent);f->setObjectName(name);f->setReadOnly(true);f->setText(text);f->setCursorPosition(0);f->setToolTip(visiblePath(text).toHtmlEscaped());f->setAccessibleDescription(text);f->setMinimumWidth(0);f->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);return f;};
    auto *path=exactField(left,"liveAttributesObservedPath",selectedPath);path->setAccessibleName(tr("已观察仓库相对路径"));parameters->addWidget(path);
    auto *copyPath=button(tr("复制完整路径"));copyPath->setObjectName("liveAttributesCopyPath");parameters->addWidget(copyPath);connect(copyPath,&QPushButton::clicked,&d,[selectedPath]{QApplication::clipboard()->setText(selectedPath);});
    auto *mode=label(v.worktree_checked()?tr("属性范围：索引 / 工作树（仅本地规则）"):tr("属性范围：仅索引（工作树未检查）"),"info");mode->setObjectName("liveAttributesObservedScope");parameters->addWidget(mode);
    auto *title=label(tr("暂存已指定 %1 项；工作树 %2。\n%3；%4").arg(v.staged_specified()).arg(v.worktree_checked()?QString::number(v.working_specified()):tr("未检查"),v.tracked()?tr("已跟踪"):tr("未跟踪"),v.target_present()?tr("目标存在"):tr("目标不存在")),"info");title->setObjectName("liveAttributesResult");parameters->addWidget(title);
    auto *onlySpecified=new QCheckBox(tr("仅查看已指定属性"));onlySpecified->setObjectName("liveAttributesSpecifiedFilter");parameters->addWidget(onlySpecified);
    parameters->addWidget(line());parameters->addWidget(label(tr("所选属性"),"section"));
    auto *selectedName=label(tr("请选择属性。"));selectedName->setObjectName("liveAttributesSelectedName");parameters->addWidget(selectedName);
    auto *selectedIndex=exactField(left,"liveAttributesSelectedIndex",{});selectedIndex->setAccessibleName(tr("选中属性的已观察索引显示值（有界脱敏）"));parameters->addWidget(label(tr("索引显示值（脱敏）")));parameters->addWidget(selectedIndex);
    auto *selectedWorking=exactField(left,"liveAttributesSelectedWorking",{});selectedWorking->setAccessibleName(tr("选中属性的已观察工作树显示值（有界脱敏）"));parameters->addWidget(label(tr("工作树显示值（脱敏）")));parameters->addWidget(selectedWorking);
    auto *selectedMeaning=label(tr("未选择。"));selectedMeaning->setObjectName("liveAttributesSelectedMeaning");parameters->addWidget(selectedMeaning);parameters->addStretch();
    split->addWidget(left);
    auto *right=new QWidget(split);auto *results=column(right,12);results->setSpacing(8);right->setMinimumWidth(520);
    auto *tableHeader=new QHBoxLayout;results->addLayout(tableHeader);tableHeader->addWidget(label(tr("有效属性 · 原生观察"),"section"));auto *count=label({});count->setObjectName("liveAttributesVisibleCount");tableHeader->addWidget(count);tableHeader->addStretch();
    const bool noSpecified=v.staged_specified()==0&&(!v.worktree_checked()||v.working_specified()==0);
    auto *empty=label(tr("没有适用的本地已指定属性；不能由此推断文件一定是文本。"),"info");empty->setObjectName("liveAttributesEmptyState");empty->setVisible(noSpecified);results->addWidget(empty);
    auto *table=new QTableWidget(right);table->setObjectName("liveAttributesTable");table->setColumnCount(4);table->setHorizontalHeaderLabels({tr("属性"),tr("索引显示值"),tr("工作树显示值"),tr("影响解释（未执行）")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);reviewPathTable(table);
    auto *header=table->horizontalHeader();for(int i=0;i<3;++i)header->setSectionResizeMode(i,QHeaderView::Interactive);header->setStretchLastSection(true);table->setColumnWidth(0,130);table->setColumnWidth(1,125);table->setColumnWidth(2,140);
    QMap<QString,QString> staged,working,stagedState,workingState;QSet<QString> specified,maskedStaged,maskedWorking;auto value=[&](const gitdock::v1::LiveAttributeValue &row){if(row.native_state()=="unspecified")return tr("未指定");if(row.masked())return tr("敏感值已隐藏");if(row.native_state()=="native_set_token")return tr("set（原生）");if(row.native_state()=="native_unset_token")return tr("unset（原生）");return qs(row.value());};
    for(const auto &row:v.staged()){const auto n=qs(row.name());staged[n]=value(row);stagedState[n]=qs(row.native_state());if(row.masked())maskedStaged.insert(n);if(row.native_state()!="unspecified")specified.insert(n);}for(const auto &row:v.working()){const auto n=qs(row.name());working[n]=value(row);workingState[n]=qs(row.native_state());if(row.masked())maskedWorking.insert(n);if(row.native_state()!="unspecified")specified.insert(n);}
    QSet<QString> names;for(auto it=staged.cbegin();it!=staged.cend();++it)names.insert(it.key());for(auto it=working.cbegin();it!=working.cend();++it)names.insert(it.key());QStringList keys=names.values();keys.sort();table->setRowCount(keys.size());
    for(int i=0;i<keys.size();++i){const auto &k=keys[i];QString meaning=k=="diff"?tr("差异显示驱动/二进制判断"):k=="text"||k=="binary"?tr("文本/二进制与行结束处理提示"):k=="eol"||k=="crlf"||k=="working-tree-encoding"?tr("字节、编码或换行转换提示"):k=="filter"?tr("清理/检出过滤器声明"):k=="merge"?tr("合并驱动声明"):k=="ident"?tr("标识展开声明"):tr("自定义属性；不推断行为");
        const QStringList cells={k,staged.value(k,tr("未指定")),v.worktree_checked()?working.value(k,tr("未指定")):tr("未检查"),meaning};
        const auto indexState=stagedState.value(k,"unspecified"),workState=v.worktree_checked()?workingState.value(k,"unspecified"):QStringLiteral("unchecked");
        const bool masked=maskedStaged.contains(k)||maskedWorking.contains(k);
        const bool displayDiff=v.worktree_checked()&&!masked&&cells[1]!=cells[2]; // only different visible bounded displays, never a raw-value comparison
        for(int j=0;j<cells.size();++j){auto *item=new QTableWidgetItem(cells[j]);item->setToolTip(visiblePath(cells[j]).toHtmlEscaped());item->setData(Qt::AccessibleTextRole,cells[j]);if(j==1||j==2){const auto state=j==1?indexState:workState;const bool hidden=j==1?maskedStaged.contains(k):maskedWorking.contains(k);if(state=="unspecified"||state=="unchecked"||hidden)item->setForeground(QColor("#697996"));else if(displayDiff)item->setForeground(QColor("#164FEB"));}table->setItem(i,j,item);}}
    results->addWidget(table,1);
    const auto setExact=[](QLineEdit *field,const QString &text){field->setText(text);field->setCursorPosition(0);field->setToolTip(visiblePath(text).toHtmlEscaped());field->setAccessibleDescription(text);};
    const auto updateSelected=[&]{const auto r=table->currentRow();const bool valid=r>=0&&!table->isRowHidden(r)&&!table->selectedItems().isEmpty();selectedName->setText(valid?table->item(r,0)->text():tr("请选择属性。"));setExact(selectedIndex,valid?table->item(r,1)->text():QString{});setExact(selectedWorking,valid?table->item(r,2)->text():QString{});selectedMeaning->setText(valid?table->item(r,3)->text():tr("未选择。"));};
    connect(table,&QTableWidget::itemSelectionChanged,&d,updateSelected);
    const auto filter=[&]{int visible=0;for(int i=0;i<keys.size();++i){const bool hide=onlySpecified->isChecked()&&!specified.contains(keys[i]);table->setRowHidden(i,hide);if(!hide)++visible;}if(table->currentRow()>=0&&table->isRowHidden(table->currentRow()))table->clearSelection();count->setText(tr("显示 %1 / %2 项").arg(visible).arg(keys.size()));updateSelected();};
    connect(onlySpecified,&QCheckBox::toggled,&d,filter);filter();
    auto *caveat=label(tr("属性值为有界脱敏显示，蓝色仅表示可见显示值不同。set/unset 可能与同名显式字符串相同。未执行转换、过滤器或驱动；外部全局属性明确排除。"),"info");results->addWidget(caveat);
    // Rules are the actual bounded sources returned with this observation. A
    // source picker only changes the visible already-read receipt, never runs
    // a query or loads a new rule file.
    auto *rulePanel=new QWidget(right);auto *ruleLayout=column(rulePanel,0);ruleLayout->setSpacing(5);rulePanel->hide();results->addWidget(rulePanel);
    auto *ruleSource=new QComboBox(rulePanel);ruleSource->setObjectName("liveAttributesRuleSource");ruleSource->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);ruleSource->setMinimumContentsLength(16);ruleLayout->addWidget(ruleSource);
    for(int i=0;i<v.rule_sources_size();++i){const auto &r=v.rule_sources(i);const auto name=tr("%1 · %2 · %3").arg(qs(r.path()),qs(r.layer()),r.present()?tr("已观察"):tr("缺失"));ruleSource->addItem(name);ruleSource->setItemData(i,visiblePath(name).toHtmlEscaped(),Qt::ToolTipRole);}
    auto *digestRow=new QHBoxLayout;ruleLayout->addLayout(digestRow);digestRow->addWidget(label(tr("规则 SHA-256")));auto *digest=exactField(rulePanel,"liveAttributesRuleDigest",{});digest->setAccessibleName(tr("所选规则 SHA-256"));digest->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));digestRow->addWidget(digest,1);auto *copyDigest=button(tr("复制"));copyDigest->setObjectName("liveAttributesCopyRuleDigest");digestRow->addWidget(copyDigest);
    auto *blobRow=new QHBoxLayout;ruleLayout->addLayout(blobRow);blobRow->addWidget(label(tr("索引 blob ID")));auto *blob=exactField(rulePanel,"liveAttributesRuleBlob",{});blob->setAccessibleName(tr("所选规则索引 blob ID"));blob->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));blobRow->addWidget(blob,1);auto *copyBlob=button(tr("复制"));copyBlob->setObjectName("liveAttributesCopyRuleBlob");blobRow->addWidget(copyBlob);
    auto *details=new QPlainTextEdit(rulePanel);details->setObjectName("liveAttributesRuleDetails");details->setReadOnly(true);details->setMaximumHeight(100);details->setMinimumHeight(65);ruleLayout->addWidget(details);
    const auto exactHex=[](const std::string &hex,size_t length){return hex.size()==length&&std::all_of(hex.begin(),hex.end(),[](char ch){return (ch>='0'&&ch<='9')||(ch>='a'&&ch<='f');});};
    const auto oidLength=repo_.object_format()=="sha256"?64u:40u;
    const auto ruleProofValid=[&](const gitdock::v1::LiveAttributeRule &r){
        if(r.layer()!="index"&&r.layer()!="worktree"&&r.layer()!="local")return false;
        if(!r.present())return r.raw_sha256().empty()&&r.staged_blob_oid().empty()&&r.redacted_lines_size()==0&&!r.lines_truncated();
        return exactHex(r.raw_sha256(),64)&&(r.layer()=="index"?exactHex(r.staged_blob_oid(),oidLength):r.staged_blob_oid().empty());
    };
    const auto updateRule=[&]{const int i=ruleSource->currentIndex();const bool valid=i>=0&&i<v.rule_sources_size();if(!valid){details->clear();setExact(digest,{});setExact(blob,{});copyDigest->setEnabled(false);copyBlob->setEnabled(false);return;}const auto &r=v.rule_sources(i);
        if(!ruleProofValid(r)){setExact(digest,{});setExact(blob,{});copyDigest->setEnabled(false);copyBlob->setEnabled(false);details->setPlainText(tr("所选规则回读标识不一致；不能复制未核验标识。请选择其他已观察规则或重新查询。"));return;}
        const auto digestValue=r.present()?qs(r.raw_sha256()):QString{};const auto blobValue=qs(r.staged_blob_oid());setExact(digest,digestValue);setExact(blob,blobValue);copyDigest->setEnabled(!digestValue.isEmpty());copyBlob->setEnabled(!blobValue.isEmpty());
        QString block=tr("%1 · %2 · %3").arg(qs(r.path()),qs(r.layer()),r.present()?tr("已观察"):tr("缺失"));for(const auto &line:r.redacted_lines())block+="\n"+qs(line);if(r.lines_truncated())block+="\n"+tr("（仅显示有界行摘录）");details->setPlainText(block);};
    connect(ruleSource,qOverload<int>(&QComboBox::currentIndexChanged),&d,updateRule);connect(copyDigest,&QPushButton::clicked,&d,[&]{const int i=ruleSource->currentIndex();if(i>=0&&i<v.rule_sources_size()){const auto &r=v.rule_sources(i);if(ruleProofValid(r)&&r.present()&&copyDigest->isEnabled())QApplication::clipboard()->setText(qs(r.raw_sha256()));}});
    connect(copyBlob,&QPushButton::clicked,&d,[&]{const int i=ruleSource->currentIndex();if(i>=0&&i<v.rule_sources_size()){const auto &r=v.rule_sources(i);if(ruleProofValid(r)&&r.present()&&!r.staged_blob_oid().empty()&&copyBlob->isEnabled())QApplication::clipboard()->setText(qs(r.staged_blob_oid()));}});updateRule();
    auto *raw=new QPlainTextEdit(right);raw->setObjectName("liveAttributesMaskedOutput");raw->setReadOnly(true);raw->setMaximumHeight(140);raw->hide();QStringList rawRows;
    for(const auto &row:v.staged())rawRows<<tr("索引 | %1 | %2 | %3").arg(selectedPath,qs(row.name()),value(row));
    for(const auto &row:v.working())rawRows<<tr("工作树 | %1 | %2 | %3").arg(selectedPath,qs(row.name()),value(row));
    raw->setPlainText(rawRows.join("\n"));results->addWidget(raw);
    split->addWidget(right);split->setStretchFactor(0,0);split->setStretchFactor(1,1);split->setSizes({280,850});
    auto *footer=new QHBoxLayout;l->addLayout(footer);auto *rawButton=button(tr("原始输出（脱敏）"));rawButton->setObjectName("liveAttributesRawButton");footer->addWidget(rawButton);
    connect(rawButton,&QPushButton::clicked,&d,[raw,rulePanel]{const bool open=!raw->isVisible();rulePanel->hide();raw->setVisible(open);});
    footer->addStretch();auto *again=button(tr("重新选择"));again->setObjectName("liveAttributesReselect");footer->addWidget(again);connect(again,&QPushButton::clicked,&d,&QDialog::accept);auto *close=button(tr("关闭"));footer->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    auto *rules=button(tr("查看属性规则"),true);rules->setObjectName("liveAttributesRules");rules->setEnabled(v.rule_sources_size()>0);footer->addWidget(rules);connect(rules,&QPushButton::clicked,&d,[rulePanel,raw]{const bool open=!rulePanel->isVisible();raw->hide();rulePanel->setVisible(open);});
    const auto result=d.exec();table->disconnect(&d);onlySpecified->disconnect(&d);ruleSource->disconnect(&d);copyDigest->disconnect(&d);copyBlob->disconnect(&d);
    if(result==QDialog::Accepted&&hasRepo_&&!active_&&repo_.tree_id()==v.selection().tree_id())queryLiveAttributes(selectedPath,v.selection().staged_only());
}
void MainWindow::showObjectMetadata(const gitdock::v1::ObjectMetadata &m){
    if(m.object_type()!="commit"&&m.object_type()!="tree"&&m.object_type()!="blob"&&m.object_type()!="tag")return;
    QDialog dialog(this);dialog.setWindowTitle(tr("Git 对象元数据（只读）"));dialog.resize(680,210);auto *layout=column(&dialog,16);
    layout->addWidget(label(tr("完整对象 ID：%1\n类型：%2\n未压缩对象大小：%3 字节\n不读取或展示对象正文。").arg(qs(m.oid()),qs(m.object_type())).arg(qulonglong(m.size()))));
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);auto *copy=buttons->addButton(tr("复制完整对象 ID"),QDialogButtonBox::ActionRole);
    connect(copy,&QPushButton::clicked,&dialog,[&]{QApplication::clipboard()->setText(qs(m.oid()));});connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);dialog.exec();
}

void MainWindow::showFileHistory(const gitdock::v1::FileHistoryResults &history){
    if(qs(history.oid())!=detailOid_)return;
    const auto len=repo_.object_format()=="sha256"?64u:40u;QSet<QString> seen;
    if(history.revisions_size()<1||history.revisions_size()>100||(history.truncated()&&history.revisions_size()!=100)){offline(tr("文件历史范围不一致，请重新打开仓库。"));return;}
    for(const auto &revision:history.revisions()){
        if(revision.oid().size()!=len||revision.oid().find_first_not_of("0123456789abcdef")!=std::string::npos||seen.contains(qs(revision.oid()))){
            offline(tr("文件历史提交标识不一致，请重新打开仓库。"));return;}seen.insert(qs(revision.oid()));
    }
    QDialog dialog(this);dialog.setWindowTitle(tr("固定提交文件历史"));dialog.resize(1050,600);auto *layout=column(&dialog,16);
    QString summary=tr("%1\n从固定提交 %2 追溯 Git 的单路径历史（改名启发式，不保证完整跨合并谱系）。显示 %3 条，不读取工作树。")
        .arg(qs(history.display_path()),qs(history.oid())).arg(history.revisions_size());
    if(history.truncated())summary+=tr(" 已达前 100 条上限。");layout->addWidget(label(summary));setStatus(summary);
    auto *table=new QTableWidget(history.revisions_size(),4,&dialog);table->setAccessibleName(tr("固定文件历史提交"));
    table->setHorizontalHeaderLabels({tr("提交说明"),tr("作者"),tr("时间"),tr("完整对象标识")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);table->setColumnWidth(1,150);table->setColumnWidth(2,200);table->setColumnWidth(3,220);
    for(int i=0;i<history.revisions_size();++i){const auto &r=history.revisions(i);table->setItem(i,0,new QTableWidgetItem(qs(r.subject())));
        table->setItem(i,1,new QTableWidgetItem(qs(r.author())));table->setItem(i,2,new QTableWidgetItem(qs(r.authored_at())));
        auto *id=new QTableWidgetItem(qs(r.oid()));id->setToolTip(id->text());table->setItem(i,3,id);}
    layout->addWidget(table,1);auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);int action=0;
    auto *back=buttons->addButton(tr("返回文件树"),QDialogButtonBox::ActionRole);auto *open=buttons->addButton(tr("打开历史提交"),QDialogButtonBox::ActionRole);open->setEnabled(false);
    auto selected=[&]{return table->currentRow()>=0&&table->currentRow()<history.revisions_size()&&!table->selectedItems().isEmpty();};
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&]{open->setEnabled(selected());});
    connect(back,&QPushButton::clicked,&dialog,[&]{action=1;dialog.accept();});
    connect(open,&QPushButton::clicked,&dialog,[&]{if(selected()){action=2;dialog.accept();}});
    connect(table,&QTableWidget::cellDoubleClicked,&dialog,[&](int,int){if(selected()){action=2;dialog.accept();}});
    connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||history.tree_id()!=repo_.tree_id()||qs(history.oid())!=detailOid_||pages_->currentWidget()!=historyPage_)return;
    if(action==2&&selected())openListedDetail(qs(history.revisions(table->currentRow()).oid()));
    else if(action==1){const auto split=history.path_key().rfind('/');requestCommitTree(split==std::string::npos?std::string{}:history.path_key().substr(0,split));}
}
void MainWindow::searchCommitContents(){
    if(!hasRepo_||active_||detailOid_.isEmpty()||pages_->currentWidget()!=historyPage_)return;
    const auto target=detailOid_;const auto tree=repo_.tree_id();bool ok=false;
    const auto literal=QInputDialog::getText(this,tr("固定提交文件内容搜索"),
        tr("按字面匹配此提交的文本文件，忽略 ASCII 大小写，不读取当前工作树。最多显示 100 个匹配行。"),QLineEdit::Normal,{},&ok);
    if(!ok||!hasRepo_||active_||repo_.tree_id()!=tree||detailOid_!=target||pages_->currentWidget()!=historyPage_)return;
    if(literal.trimmed().isEmpty()||utf8(literal).size()>256){setStatus(tr("请输入不超过 256 UTF-8 字节的关键词。"));return;}
    gitdock::v1::Request r;auto *q=r.mutable_commit_content_search();q->set_tree_id(tree);q->set_oid(utf8(target));q->set_literal(utf8(literal));
    rememberedSearch_.reset();queue({Kind::CommitContentSearch,std::move(r)});
}
void MainWindow::advancedContentSearch(){
    if(!hasRepo_||active_||detailOid_.isEmpty()||pages_->currentWidget()!=historyPage_)return;
    const auto target=detailOid_;const auto tree=repo_.tree_id();const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("仓库内搜索"));auto *l=column(&d);
    auto *pattern=new QLineEdit(&d);auto *path=new QLineEdit(&d);auto *mode=new QComboBox(&d);mode->addItems({tr("字面量"),tr("POSIX 扩展正则")});auto *ignore=new QCheckBox(tr("忽略 ASCII 大小写"),&d);ignore->setChecked(true);
    l->addWidget(label(tr("只读固定提交 %1；索引和实时工作区未授权读取。").arg(target)));l->addWidget(label(tr("搜索文本")));l->addWidget(pattern);l->addWidget(label(tr("文件范围（根留空）")));l->addWidget(path);l->addWidget(mode);l->addWidget(ignore);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel,&d);l->addWidget(buttons);connect(buttons,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id()||target!=detailOid_||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_commit_content_search();q->set_tree_id(tree);q->set_oid(utf8(target));q->set_literal(utf8(pattern->text()));q->set_regex(mode->currentIndex()==1);q->set_case_sensitive(!ignore->isChecked());auto p=path->text();if(p.endsWith('/'))p.chop(1);q->set_path(utf8(p));rememberedSearch_.reset();queue({Kind::CommitContentSearch,std::move(r)});
}
void MainWindow::showCommitContentSearch(const gitdock::v1::CommitContentSearch &results){
    if(qs(results.oid())!=detailOid_)return;
    if(results.hits_size()>100||(results.truncated()&&results.hits_size()!=100)){
        offline(tr("文件搜索结果超预算或不一致，请重新打开仓库。"));return;
    }
    QSet<QPair<QByteArray,quint32>> seen;
    for(const auto &hit:results.hits()){
        const QByteArray key(hit.path_key().data(),static_cast<qsizetype>(hit.path_key().size()));const auto row=qMakePair(key,hit.line());
        if(key.isEmpty()||key.size()>4096||key.contains('\0')||hit.line()==0||seen.contains(row)){
            offline(tr("文件搜索路径或行号不一致，请重新打开仓库。"));return;}
        seen.insert(row);
    }
    QString summary=tr("固定提交 %1：本次找到 %2 个文本匹配行。未搜索工作树，二进制与超预算文件可能不可检查。").arg(detailOid_.left(12)).arg(results.hits_size());
    if(results.truncated())summary+=tr(" 达到前 100 行显示上限，请缩小关键词。");setStatus(summary);
    rememberedSearch_=results;
    QDialog dialog(this);dialog.setWindowTitle(tr("文件内容搜索结果"));dialog.resize(1000,600);auto *layout=column(&dialog,16);layout->addWidget(label(summary));
    auto *table=new QTableWidget(results.hits_size(),3,&dialog);table->setAccessibleName(tr("文件内容命中行"));table->setHorizontalHeaderLabels({tr("文件路径"),tr("行号"),tr("命中摘要")});
    table->setSelectionMode(QAbstractItemView::SingleSelection);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);table->setColumnWidth(0,290);table->setColumnWidth(1,84);
    for(int i=0;i<results.hits_size();++i){const auto &hit=results.hits(i);
        table->setItem(i,0,new QTableWidgetItem(qs(hit.display_path())));table->setItem(i,1,new QTableWidgetItem(QString::number(hit.line())));table->setItem(i,2,new QTableWidgetItem(qs(hit.snippet())));}
    layout->addWidget(table,1);auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);
    auto *open=buttons->addButton(tr("查看命中行上下文"),QDialogButtonBox::AcceptRole);open->setEnabled(false);
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,[=]{open->setEnabled(table->currentRow()>=0&&!table->selectedItems().isEmpty());});
    connect(table,&QTableWidget::cellDoubleClicked,&dialog,[&dialog](int,int){dialog.accept();});
    connect(buttons,&QDialogButtonBox::accepted,&dialog,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    if(dialog.exec()!=QDialog::Accepted||table->currentRow()<0||!hasRepo_||active_||pages_->currentWidget()!=historyPage_||results.tree_id()!=repo_.tree_id()||qs(results.oid())!=detailOid_)return;
    const auto &hit=results.hits(table->currentRow());gitdock::v1::Request r;auto *q=r.mutable_commit_file_context();
    q->set_tree_id(results.tree_id());q->set_oid(results.oid());q->set_path_key(hit.path_key());q->set_center_line(hit.line());q->set_radius(12);queue({Kind::CommitFileContext,std::move(r)});
}
#include "CommitLineScope.inc"
void MainWindow::showCommitFileContext(const gitdock::v1::CommitFileContext &context,const gitdock::v1::CommitFileContextQuery &query){
    if(qs(context.oid())!=detailOid_)return;
    if(context.center_line()!=query.center_line()||!context.center_line()||(context.total_lines()==0?context.center_line()!=1:context.center_line()>context.total_lines())||context.total_lines()>65536||query.radius()>50){
        offline(tr("文件上下文行号不一致，请重新打开仓库。"));return;}
    const auto start=context.center_line()>query.radius()?context.center_line()-query.radius():1u;
    const auto end=std::min(context.total_lines(),context.center_line()+query.radius());const auto gen=generation_;
    if(context.lines_size()!=(context.total_lines()?static_cast<int>(end-start+1):0)){offline(tr("文件上下文范围不一致，请重新打开仓库。"));return;}
    for(int i=0;i<context.lines_size();++i)if(context.lines(i).line()!=start+static_cast<uint32_t>(i)){
        offline(tr("文件上下文行序不一致，请重新打开仓库。"));return;}
    QDialog dialog(this);dialog.setWindowTitle(tr("固定提交文本上下文"));dialog.resize(1000,600);auto *layout=column(&dialog,16);
    layout->addWidget(label(context.total_lines()?tr("%1\n提交：%2\n当前第 %3 行，共 %4 行。仅展示有界文本；敏感内容可能被隐藏。").arg(qs(context.display_path()),qs(context.oid())).arg(context.center_line()).arg(context.total_lines()):tr("%1\n提交：%2\n空文件（0 行）。").arg(qs(context.display_path()),qs(context.oid()))));
    auto *table=new QTableWidget(context.lines_size(),2,&dialog);table->setAccessibleName(tr("固定文件文本上下文"));table->setHorizontalHeaderLabels({tr("行号"),tr("内容")});
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);table->setColumnWidth(0,88);
    for(int i=0;i<context.lines_size();++i){const auto &line=context.lines(i);table->setItem(i,0,new QTableWidgetItem(QString::number(line.line())));table->setItem(i,1,new QTableWidgetItem(qs(line.text())));}
    if(context.total_lines()){const auto center=static_cast<int>(context.center_line()-start);table->selectRow(center);table->scrollToItem(table->item(center,0));}layout->addWidget(table,1);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);int action=0;
    auto *back=buttons->addButton(tr("返回文件树"),QDialogButtonBox::ActionRole);
    auto *searchBack=buttons->addButton(tr("返回命中列表"),QDialogButtonBox::ActionRole);searchBack->setVisible(rememberedSearch_&&rememberedSearch_->tree_id()==context.tree_id()&&rememberedSearch_->oid()==context.oid()&&std::any_of(rememberedSearch_->hits().begin(),rememberedSearch_->hits().end(),[&](const auto &x){return x.path_key()==context.path_key()&&x.line()==context.center_line();}));connect(searchBack,&QPushButton::clicked,&dialog,[&]{action=5;dialog.accept();});
    auto *prev=buttons->addButton(tr("前一段"),QDialogButtonBox::ActionRole);prev->setEnabled(start>1);
    auto *next=buttons->addButton(tr("后一段"),QDialogButtonBox::ActionRole);next->setEnabled(end<context.total_lines());
    auto *blame=buttons->addButton(tr("查看此段行归属"),QDialogButtonBox::ActionRole);blame->setEnabled(context.total_lines()&&!repo_.shallow());
    if(repo_.shallow())blame->setToolTip(tr("浅克隆历史不完整，暂不可查询行归属"));
    auto *rangeButton=buttons->addButton(tr("选择行注释范围"),QDialogButtonBox::ActionRole);rangeButton->setEnabled(blame->isEnabled());
    uint32_t customStart=start,customEnd=end;
    connect(rangeButton,&QPushButton::clicked,&dialog,[&]{
        QDialog range(&dialog);range.setWindowTitle(tr("注释范围"));auto *l=column(&range);
        l->addWidget(label(tr("固定提交：%1\n文件：%2").arg(qs(context.oid()),qs(context.display_path()))));
        const auto controls=addCommitLineRange(&range,l,context.total_lines(),start,end,true);
        connect(controls.go,&QPushButton::clicked,&range,&QDialog::accept);
        auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&range,&QDialog::reject);
        if(range.exec()!=QDialog::Accepted||!controls.valid())return;
        customStart=controls.start->value();customEnd=controls.end->value();action=4;dialog.accept();
    });
    connect(blame,&QPushButton::clicked,&dialog,[&]{action=4;dialog.accept();});
    connect(back,&QPushButton::clicked,&dialog,[&]{action=1;dialog.accept();});connect(prev,&QPushButton::clicked,&dialog,[&]{action=2;dialog.accept();});
    connect(next,&QPushButton::clicked,&dialog,[&]{action=3;dialog.accept();});connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    setStatus(tr("已读取固定提交文本，未读取或修改工作树。"));
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||context.tree_id()!=repo_.tree_id()||qs(context.oid())!=detailOid_||pages_->currentWidget()!=historyPage_)return;
    if(action==5&&rememberedSearch_){const auto copy=*rememberedSearch_;showCommitContentSearch(copy);}
    else if(action==1){const auto split=context.path_key().rfind('/');requestCommitTree(split==std::string::npos?std::string{}:context.path_key().substr(0,split));}
    else if(action==2||action==3){gitdock::v1::Request r;auto *q=r.mutable_commit_file_context();*q=query;
        q->set_center_line(action==2?(start>query.radius()+1?start-query.radius()-1:1u):std::min(context.total_lines(),end+query.radius()+1));
        queue({Kind::CommitFileContext,std::move(r)});
    }else if(action==4&&context.total_lines()&&!repo_.shallow()&&customStart>0&&customEnd>=customStart&&customEnd<=context.total_lines()&&customEnd-customStart<101){
        gitdock::v1::Request r;auto *q=r.mutable_commit_blame();q->set_tree_id(context.tree_id());q->set_oid(context.oid());
        q->set_path_key(context.path_key());q->set_start_line(customStart);q->set_end_line(customEnd);queue({Kind::CommitBlame,std::move(r)});
    }
}
void MainWindow::showCommitBlame(const gitdock::v1::CommitBlame &blame){
    if(qs(blame.oid())!=detailOid_)return;
    const auto start=blame.start_line(),end=blame.end_line();const auto gen=generation_;
    if(!start||end<start||end>65536||end-start+1>101||blame.blocks_size()<1||blame.blocks_size()>101){
        offline(tr("行归属范围不一致，请重新打开仓库。"));return;}
    const auto len=repo_.object_format()=="sha256"?64u:40u;quint64 expected=start;
    for(const auto &block:blame.blocks()){
        if(block.first_line()!=expected||!block.line_count()||!block.original_line()||
            expected+block.line_count()-1>end||quint64(block.original_line())+block.line_count()-1>std::numeric_limits<uint32_t>::max()||
            block.origin_oid().size()!=len||block.origin_oid().find_first_not_of("0123456789abcdef")!=std::string::npos||
            block.origin_oid().find_first_not_of('0')==std::string::npos||block.authored_at()<-62135596800LL||block.authored_at()>253402300799LL){
            offline(tr("行归属条目不一致，请重新打开仓库。"));return;}
        if(block.origin_path_key().empty()||block.origin_path_key().size()>4096){offline(tr("来源路径不一致"));return;}
        if(block.has_previous()){
            const auto &p=block.previous();if(p.oid().size()!=len||p.oid().find_first_not_of("0123456789abcdef")!=std::string::npos||p.path_key().empty()||p.path_key().size()>4096||!p.anchor_line()||p.lines_size()<1||p.lines_size()>7){offline(tr("上一个版本片段不一致"));return;}
            bool anchor=false;uint32_t n=p.lines(0).line();for(const auto &line:p.lines()){if(!n||line.line()!=n++){offline(tr("上一个版本行序不一致"));return;}anchor|=line.line()==p.anchor_line();}if(!anchor){offline(tr("上一个版本锚点不存在"));return;}
        }
        expected+=block.line_count();
    }
    if(blame.source_lines_size()!=static_cast<int>(end-start+1)){offline(tr("行注释原文范围不一致"));return;}
    for(int i=0;i<blame.source_lines_size();++i)if(blame.source_lines(i).line()!=start+static_cast<uint32_t>(i)){offline(tr("行注释行序不一致"));return;}
    if(expected!=quint64(end)+1){offline(tr("行归属没有完整覆盖指定行，请重新打开仓库。"));return;}
    QDialog dialog(this);dialog.setWindowTitle(tr("固定提交行归属"));dialog.resize(1400,760);auto *layout=column(&dialog,16);
    const auto summary=tr("%1\n固定提交：%2\n第 %3 至 %4 行的 Git 归属提交；不代表当前文件作者或工作树状态。")
        .arg(qs(blame.display_path()),qs(blame.oid())).arg(start).arg(end);
    auto *heading=label(tr("逐行追溯 · 固定历史文本"),"commitBlameHeading");auto titleFont=heading->font();titleFont.setBold(true);if(titleFont.pointSizeF()>0)titleFont.setPointSizeF(titleFont.pointSizeF()+3);heading->setFont(titleFont);layout->addWidget(heading);
    auto *scope=label(summary,"commitBlameScope");scope->setTextFormat(Qt::PlainText);layout->addWidget(scope);
    const auto rowHeight=std::max(30,dialog.fontMetrics().height()+12),headerHeight=std::max(32,dialog.fontMetrics().height()+14);
    auto *pane=new QSplitter(Qt::Horizontal,&dialog);pane->setObjectName("commitBlamePanes");pane->setChildrenCollapsible(false);layout->addWidget(pane,1);
    auto *left=new QWidget(pane);auto *leftLayout=column(left,8);leftLayout->addWidget(label(tr("来源归属 · %1 组").arg(blame.blocks_size()),"title"));
    auto *table=new QTableWidget(blame.blocks_size(),6,left);table->setObjectName("commitBlameOrigins");table->setAccessibleName(tr("历史行归属条目"));
    table->setHorizontalHeaderLabels({tr("当前行"),tr("来源行"),tr("作者"),tr("时间 UTC"),tr("提交说明"),tr("来源提交")});
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->verticalHeader()->hide();table->verticalHeader()->setSectionResizeMode(QHeaderView::Fixed);table->verticalHeader()->setMinimumSectionSize(1);table->setShowGrid(false);table->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);table->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);table->horizontalHeader()->setFixedHeight(headerHeight);
    // The complete attribution fields remain in the selected detail. Keep
    // underlying cells for exact IDs/line provenance, but not a cramped six-column view.
    for(int c:{1,3,4,5})table->setColumnHidden(c,true);table->setColumnWidth(0,88);table->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);
    const QList<QColor> bands={QColor("#eee9fc"),QColor("#e0ebff"),QColor("#e5f5ec"),QColor("#fff2e3")};
    for(int i=0;i<blame.blocks_size();++i){const auto &block=blame.blocks(i);
        auto range=[&](uint32_t first){return block.line_count()==1?QString::number(first):tr("%1-%2").arg(first).arg(quint64(first)+block.line_count()-1);};
        table->setItem(i,0,new QTableWidgetItem(range(block.first_line())));table->setItem(i,1,new QTableWidgetItem(range(block.original_line())));
        table->setItem(i,2,new QTableWidgetItem(qs(block.author())));
        table->setItem(i,3,new QTableWidgetItem(QDateTime::fromSecsSinceEpoch(block.authored_at(),QTimeZone::utc()).toString(Qt::ISODate)));
        table->setItem(i,4,new QTableWidgetItem(qs(block.summary())));auto *oid=new QTableWidgetItem(qs(block.origin_oid()).left(12));
        oid->setToolTip(qs(block.origin_oid()));table->setItem(i,5,oid);table->setRowHeight(i,rowHeight*static_cast<int>(block.line_count()));
        for(int j:{0,2}){table->item(i,j)->setBackground(bands.at(i%bands.size()));table->item(i,j)->setTextAlignment(Qt::AlignLeft|Qt::AlignVCenter);}
        table->item(i,2)->setToolTip(tr("%1 · %2 · %3").arg(qs(block.author()),qs(block.origin_oid()),table->item(i,3)->text()));
    }
    leftLayout->addWidget(table,1);pane->addWidget(left);
    auto *center=new QWidget(pane);auto *centerLayout=column(center,8);auto *sourceHeading=label(tr("历史原文 · %1").arg(qs(blame.display_path())),"title");sourceHeading->setTextFormat(Qt::PlainText);sourceHeading->setWordWrap(false);sourceHeading->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Preferred);centerLayout->addWidget(sourceHeading);
    auto *annotations=new QTableWidget(blame.source_lines_size(),3,center);annotations->setObjectName("commitBlameSourceLines");annotations->setHorizontalHeaderLabels({tr("行号"),tr("原文"),tr("提交")});annotations->setEditTriggers(QAbstractItemView::NoEditTriggers);annotations->setSelectionBehavior(QAbstractItemView::SelectRows);annotations->setSelectionMode(QAbstractItemView::SingleSelection);
    annotations->verticalHeader()->hide();annotations->verticalHeader()->setSectionResizeMode(QHeaderView::Fixed);annotations->verticalHeader()->setMinimumSectionSize(1);annotations->setShowGrid(false);annotations->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);annotations->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);annotations->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);annotations->horizontalHeader()->setFixedHeight(headerHeight);annotations->setColumnWidth(0,70);annotations->setColumnHidden(2,true);annotations->setColumnWidth(2,len==64?270:200);annotations->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);
    auto mono=QFontDatabase::systemFont(QFontDatabase::FixedFont);if(qApp->font().pointSizeF()>0)mono.setPointSizeF(qApp->font().pointSizeF());
    QList<int> sourceBlocks;sourceBlocks.reserve(blame.source_lines_size());
    for(int i=0;i<blame.source_lines_size();++i){const auto &src=blame.source_lines(i);annotations->setItem(i,0,new QTableWidgetItem(QString::number(src.line())));auto *text=new QTableWidgetItem(qs(src.text()));text->setFont(mono);if(src.masked())text->setToolTip(tr("受限或脱敏的历史原文"));annotations->setItem(i,1,text);annotations->setRowHeight(i,rowHeight);
        for(int j=0;j<blame.blocks_size();++j){const auto &b=blame.blocks(j);if(src.line()>=b.first_line()&&src.line()<b.first_line()+b.line_count()){sourceBlocks.append(j);auto *id=new QTableWidgetItem(qs(b.origin_oid()));id->setToolTip(qs(b.origin_oid()));id->setFont(mono);annotations->setItem(i,2,id);annotations->item(i,0)->setBackground(bands.at(j%bands.size()));break;}}}
    centerLayout->addWidget(annotations,1);pane->addWidget(center);
    auto *right=new QWidget(pane);auto *rightLayout=column(right,8);rightLayout->addWidget(label(tr("所选行 · 来源详情"),"title"));
    auto *detailTitle=label(tr("请选择历史行"),"commitBlameSelectedTitle");detailTitle->setTextFormat(Qt::PlainText);rightLayout->addWidget(detailTitle);
    auto *detail=new QPlainTextEdit(right);detail->setObjectName("commitBlameSelectedDetail");detail->setReadOnly(true);detail->setLineWrapMode(QPlainTextEdit::WidgetWidth);detail->setAccessibleName(tr("已选行的实际来源和历史原文"));rightLayout->addWidget(detail,1);
    auto *byline=label(tr("作者为 Git 归属证据；此查询没有返回邮箱，不推断身份。上个版本仅为邻近锚点，不代表精确逐行差异。"),"info");byline->setTextFormat(Qt::PlainText);rightLayout->addWidget(byline);pane->addWidget(right);
    pane->setStretchFactor(0,2);pane->setStretchFactor(1,5);pane->setStretchFactor(2,3);pane->setSizes({260,660,420});
    auto *toolbar=new QHBoxLayout;layout->addLayout(toolbar);auto *whitespace=new QCheckBox(tr("忽略空白"),&dialog);whitespace->setChecked(blame.ignore_whitespace());toolbar->addWidget(whitespace);toolbar->addStretch(1);
    auto *toggle=new QPushButton(tr("切换行注释"),&dialog);toggle->setObjectName("commitBlameMode");toolbar->addWidget(toggle);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);buttons->button(QDialogButtonBox::Close)->setText(tr("关闭"));int action=0;
    connect(whitespace,&QCheckBox::toggled,&dialog,[&](bool){action=6;dialog.accept();});
    auto *back=buttons->addButton(tr("返回历史文本"),QDialogButtonBox::ActionRole);auto *open=buttons->addButton(tr("打开来源提交"),QDialogButtonBox::ActionRole);open->setObjectName("commitBlameOpenOrigin");open->setProperty("primary",true);open->setEnabled(false);
    auto *previous=buttons->addButton(tr("追溯上一个版本"),QDialogButtonBox::ActionRole);previous->setObjectName("commitBlamePrevious");previous->setEnabled(false);previous->setToolTip(tr("根提交、无可读取前一版本、二进制或超预算时不可上溯"));
    bool annotated=false,syncing=false;int selectedLine=-1;
    auto selectedBlock=[&]()->int{return selectedLine>=0&&selectedLine<sourceBlocks.size()?sourceBlocks.at(selectedLine):-1;};
    auto refreshSelected=[&]{const auto row=selectedBlock();open->setEnabled(row>=0);previous->setEnabled(row>=0&&blame.blocks(row).has_previous());
        if(row<0){detailTitle->setText(tr("请选择历史行"));detail->clear();return;}const auto &b=blame.blocks(row);const auto &src=blame.source_lines(selectedLine);
        detailTitle->setText(tr("当前第 %1 行 · 来源第 %2 行").arg(src.line()).arg(quint64(b.original_line())+src.line()-b.first_line()));
        const auto path=b.origin_path_key()==blame.path_key()?qs(blame.display_path()):tr("原路径与所选路径不同；已保留来源路径键");
        QString text=tr("提交说明\n%1\n\n来源作者\n%2\n%3\n\n完整来源提交\n%4\n\n来源路径\n%5\n\n所选历史行\n%6")
            .arg(qs(b.summary()),qs(b.author()),table->item(row,3)->text(),qs(b.origin_oid()),path,qs(src.text()));
        if(b.has_previous())text+=tr("\n\n上个版本\n%1\n%2 · 邻近第 %3 行").arg(qs(b.previous().oid()),qs(b.previous().display_path())).arg(b.previous().anchor_line());else text+=tr("\n\n上个版本不可读取或不存在。");
        detail->setPlainText(text);detail->verticalScrollBar()->setValue(0);
    };
    auto syncLine=[&](int row){if(syncing||row<0||row>=sourceBlocks.size())return;QScopedValueRollback<bool> busy(syncing,true);selectedLine=row;const auto block=sourceBlocks.at(row);
        {QSignalBlocker a(annotations),b(table),as(annotations->verticalScrollBar()),bs(table->verticalScrollBar());annotations->setCurrentCell(row,0);annotations->selectRow(row);table->setCurrentCell(block,0);table->selectRow(block);annotations->scrollToItem(annotations->item(row,0),QAbstractItemView::EnsureVisible);if(!annotated)table->verticalScrollBar()->setValue(annotations->verticalScrollBar()->value());}
        refreshSelected();};
    auto clearLine=[&]{if(syncing)return;QScopedValueRollback<bool> busy(syncing,true);selectedLine=-1;{QSignalBlocker a(annotations),b(table);annotations->clearSelection();table->clearSelection();}refreshSelected();};
    connect(annotations,&QTableWidget::itemSelectionChanged,&dialog,[&]{if(syncing)return;if(annotations->selectedItems().isEmpty())clearLine();else syncLine(annotations->currentRow());});
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&]{if(syncing||annotated)return;if(table->selectedItems().isEmpty()){clearLine();return;}const auto row=table->currentRow();if(row<0||row>=blame.blocks_size())return;syncLine(selectedBlock()==row?selectedLine:static_cast<int>(blame.blocks(row).first_line()-start));});
    // The attribution band uses exactly line-count × source row height.
    // Both tables scroll per pixel so a partial visible band stays aligned.
    connect(annotations->verticalScrollBar(),&QScrollBar::valueChanged,&dialog,[&](int value){if(annotated)return;QSignalBlocker b(table->verticalScrollBar());table->verticalScrollBar()->setValue(value);});
    connect(table->verticalScrollBar(),&QScrollBar::valueChanged,&dialog,[&](int value){if(annotated)return;QSignalBlocker b(annotations->verticalScrollBar());annotations->verticalScrollBar()->setValue(value);});
    connect(toggle,&QPushButton::clicked,&dialog,[&]{annotated=!annotated;left->setVisible(!annotated);annotations->setColumnHidden(2,!annotated);annotations->setHorizontalScrollBarPolicy(annotated?Qt::ScrollBarAsNeeded:Qt::ScrollBarAlwaysOff);toggle->setText(annotated?tr("切换逐行追溯"):tr("切换行注释"));dialog.setWindowTitle(annotated?tr("行注释"):tr("固定提交行归属"));heading->setText(annotated?tr("行注释 · 固定历史文本"):tr("逐行追溯 · 固定历史文本"));if(selectedLine>=0)syncLine(selectedLine);});
    connect(previous,&QPushButton::clicked,&dialog,[&]{const auto row=selectedBlock();if(row<0||!blame.blocks(row).has_previous())return;const auto &p=blame.blocks(row).previous();
        QDialog prior(&dialog);prior.resize(1000,560);prior.setWindowTitle(tr("上一个版本"));auto *l=column(&prior);
        auto *priorScope=label(tr("父提交：%1\n原路径：%2\n邻近行锚点：%3（改动前后的行号可能不同，不宣称精确逐行对应）").arg(qs(p.oid()),qs(p.display_path())).arg(p.anchor_line()));priorScope->setTextFormat(Qt::PlainText);l->addWidget(priorScope);
        auto *v=new QTableWidget(p.lines_size(),2,&prior);v->setHorizontalHeaderLabels({tr("行号"),tr("历史原文")});v->setEditTriggers(QAbstractItemView::NoEditTriggers);v->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);for(int i=0;i<p.lines_size();++i){const auto &line=p.lines(i);v->setItem(i,0,new QTableWidgetItem(QString::number(line.line())));v->setItem(i,1,new QTableWidgetItem(qs(line.text())));if(line.line()==p.anchor_line())v->selectRow(i);}l->addWidget(v);
        auto *back=new QPushButton(tr("返回原选区"),&prior);connect(back,&QPushButton::clicked,&prior,&QDialog::accept);l->addWidget(back);prior.exec();
    });
    QString chosen;auto openOrigin=[&]{const auto row=selectedBlock();if(row>=0&&!annotations->selectedItems().isEmpty()&&annotations->currentRow()==selectedLine){chosen=qs(blame.blocks(row).origin_oid());action=2;dialog.accept();}};
    connect(table,&QTableWidget::cellDoubleClicked,&dialog,[&](int row,int){if(row>=0&&row<blame.blocks_size()){syncLine(selectedBlock()==row?selectedLine:static_cast<int>(blame.blocks(row).first_line()-start));openOrigin();}});
    connect(annotations,&QTableWidget::cellDoubleClicked,&dialog,[&](int row,int){syncLine(row);openOrigin();});
    connect(back,&QPushButton::clicked,&dialog,[&]{action=1;dialog.accept();});connect(open,&QPushButton::clicked,&dialog,openOrigin);
    connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);setStatus(summary);syncLine(0);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||blame.tree_id()!=repo_.tree_id()||qs(blame.oid())!=detailOid_||pages_->currentWidget()!=historyPage_)return;
    if(action==6){gitdock::v1::Request r;auto *q=r.mutable_commit_blame();q->set_tree_id(blame.tree_id());q->set_oid(blame.oid());q->set_path_key(blame.path_key());q->set_start_line(start);q->set_end_line(end);q->set_ignore_whitespace(whitespace->isChecked());queue({Kind::CommitBlame,std::move(r)});}
    else if(action==2&&!chosen.isEmpty())openListedDetail(chosen);
    else if(action==1){const auto center=start+(end-start)/2;gitdock::v1::Request r;auto *q=r.mutable_commit_file_context();
        q->set_tree_id(blame.tree_id());q->set_oid(blame.oid());q->set_path_key(blame.path_key());q->set_center_line(center);q->set_radius(std::max(1u,end-center));
        queue({Kind::CommitFileContext,std::move(r)});
    }
}
void MainWindow::setStatus(const QString &text) {++sparseIndexStatusEpoch_;status_->setText(text);}
void MainWindow::updateControls() {
    if(gitHelpWorkbench_)gitHelpWorkbench_->sync();
    const auto *selectedItem=branches_?branches_->currentItem():nullptr;
    const bool selectedVerified=hasRepo_&&selectedItem&&branchSelection_.has_selection()&&branchSelection_.source_unchanged()&&branchSelection_.selection().tree_id()==repo_.tree_id()&&branchSelection_.selection().expected_head_oid()==repo_.head_oid()&&qs(branchSelection_.selection().selected_ref())==selectedItem->data(Qt::UserRole+1).toString()&&qs(branchSelection_.selection().expected_tip_oid())==selectedItem->data(Qt::UserRole).toString();
    if(branchSelectionOpen_){bool can=false;if(selectedVerified&&!active_)for(const auto &w:branchSelection_.occupied_worktrees())can|=!w.current_path()&&!w.bare()&&!w.locked()&&!w.prunable();branchSelectionOpen_->setEnabled(can);}
    if(branchSelectionCompare_)branchSelectionCompare_->setEnabled(selectedVerified&&!active_&&!branchSelection_.selected_is_current());
#ifdef Q_OS_LINUX
    if(auto *b=findChild<QPushButton*>("ordinaryDetachedPreserve")){const bool detached=hasRepo_&&repo_.head_ref().empty()&&!repo_.head_oid().empty();b->setVisible(detached);b->setEnabled(detached&&!active_&&!repo_.bare()&&!repo_.shallow()&&repo_.sequence().empty()&&!repo_.branches_truncated()&&(repo_.branches_size()==0||(repo_.branches_size()==1&&repo_.branches(0).name()=="refs/heads/main"&&repo_.branches(0).oid()!=repo_.head_oid())));}

    if(auto *b=findChild<QPushButton*>("ordinaryRenameSelected")){const auto *item=branches_->currentItem();const auto ref=item?item->data(Qt::UserRole+1).toString():QString();const auto oid=item?item->data(Qt::UserRole).toString():QString();const bool eligible=selectedVerified&&!branchSelection_.occupied_elsewhere()&&hasRepo_&&!active_&&item&&ref.startsWith("refs/heads/")&&ref!="refs/heads/main"&&!ref.mid(11).contains('/')&&oid==qs(repo_.head_oid())&&repo_.head_ref()=="refs/heads/main"&&repo_.branches_size()==2&&!repo_.branches_truncated()&&!repo_.bare()&&!repo_.shallow()&&repo_.sequence().empty();b->setEnabled(eligible);if(auto *del=findChild<QPushButton*>("ordinaryDeleteSelected"))del->setEnabled(eligible);if(auto *sw=findChild<QPushButton*>("ordinarySameTipSwitchSelected"))sw->setEnabled(eligible);}
#endif

    updateObjectQueryPage();
    updateIdentityVariablePage();
    updateReferenceWorkbench();
    updateSymbolicWorkbench();
    updateReplacementPage();
    updateRemoteConfigPage();
    updateFetchReviewPage();
    updatePullReviewPage();
    updateLiveRefsPage();
    updateRefUpdateWorkbench();
    updateRevisionRangeWorkbench();
    updateRevisionResolveWorkbench();
    updateRevisionFormatWorkbench();
    updateUrlWorkbench();
    if(columnReviewRefresh_)columnReviewRefresh_();
    updateDaemonWorkbench();
    updateGitkWorkbench();
    updateArchWorkbench();
    updateCheckoutStateWorkbench();
    updateCommitSignatureWorkbench();
    updateCvsExportWorkbench();
    updateStreamTargetWorkbench();
    updateMissingObjectsWorkbench();
    updateTagManagementWorkbench();
    updateLfsPointerWorkbench();
    updateLiveIgnoreWorkbench();
    updateBisectWorkbench();
    updatePatchStableWorkbench();
    updatePatchFileCompareWorkbench();
    updateHookReviewWorkbench();
    updateMailmapWorkbench();
    updateRegisteredWorktreeWorkbench();
    updateGraphVerifyWorkbench();
    updateMidxVerifyWorkbench();
    updateWriteOccupancyWorkbench();
    updateArchiveSourceWorkbench();
    updateSubmoduleComponentWorkbench();
    updateFixedTreeWorkbench();
    updateStripspaceWorkbench();
    updateTrailerWorkbench();
    updateMailParseWorkbench();
    updateExtractWorkbench();
    updateIndexExportWorkbench();
    updatePassiveComponentWorkbench(194);updatePassiveComponentWorkbench(198);
    updateScriptLocaleWorkbench();
    updateInitCompatWorkbench();
    updateLegacyHttpFetchWorkbench();
    updateHttpsRemoteWorkbench();
    updateFtpsRemoteWorkbench();
    updateLegacyHttpPushWorkbench();
    updateMaintenanceWorkbench();
    updateIntegrityWorkbench();
    updatePackIndexWorkbench();
    updateReportWorkbench(spaceWorkbench_);updateReportWorkbench(privacyWorkbench_);
    updateAttributesPage();
    updateWebWorkbench();
    updateCvsWorkbench();
    updateLocalPreviewWorkbench();
    updateRewriteWorkbench();
    updateBranchManagementPage();
    updateHistoryComparisonPage();
    updateVersionWorkbench();
    updateContributorWorkbench();
    updateTreeCompareWorkbench();
    updateLineAttributionPage();
    updateFetchDiagnosticPage();
    updatePushDiagnosticPage();
    updateStoragePackPage();
    updateAuthDiagnosticPage();
    if(auto *attributes=findChild<QPushButton*>("liveAttributesButton")){
        const bool replace=active_&&active_->kind==Kind::LiveAttributes&&!pending_&&!cancelSent_&&
            active_->request.generation()==generation_&&active_->request.live_attributes().tree_id()==repo_.tree_id();
        attributes->setEnabled(hasRepo_&&!repo_.bare()&&(!active_||replace));
        attributes->setText(replace?tr("重新选择文件属性（旧查询失效）"):tr("当前文件属性 · 索引与工作树"));
    }
    if(!openRecent_) return;
    openRecent_->setEnabled(recents_->currentItem()!=nullptr&&QFileInfo(recents_->currentItem()->data(Qt::UserRole).toString()).isDir());
    recentRemove_->setEnabled(recents_->currentItem()!=nullptr);
    recentRelocate_->setEnabled(recents_->currentItem()!=nullptr&&!active_);recentFavorite_->setEnabled(recents_->currentItem()!=nullptr);
    historyNav_->setEnabled(hasRepo_);refresh_->setEnabled(hasRepo_ && handshaken_);
    tagList_->setEnabled(hasRepo_&&!active_);remoteRefs_->setEnabled(hasRepo_&&!active_);reflog_->setEnabled(hasRepo_&&!active_);stashList_->setEnabled(hasRepo_&&!active_);worktreeList_->setEnabled(hasRepo_&&!active_);submoduleList_->setEnabled(hasRepo_&&!active_&&!repo_.head_oid().empty());
    bisectDraft_->setEnabled(hasRepo_&&!active_&&!repo_.shallow()&&!repo_.head_oid().empty());
    repoOverview_->setEnabled(hasRepo_&&!active_);updateRepositoryStructureControls();topStash_->setEnabled(stashList_->isEnabled());branchCompare_->setEnabled(hasRepo_&&!active_&&!repo_.head_oid().empty()&&!repo_.branches().empty());topMerge_->setEnabled(branchCompare_->isEnabled());
    workspaceNav_->setEnabled(hasRepo_ && !repo_.bare());
    stagedRefresh_->setEnabled(hasRepo_ && !repo_.bare() && !active_);
    inventoryRefresh_->setEnabled(hasRepo_ && !repo_.bare() && !active_ && pages_->currentWidget()==worktreePage_);
    commitReview_->setEnabled(hasRepo_&&!repo_.bare()&&!active_&&stagedList_.snapshot_id().size()==64&&
        stagedList_.tree_id()==repo_.tree_id()&&stagedList_.head_oid()==repo_.head_oid());
    amendDraft_->setEnabled(commitReview_->isEnabled()&&!repo_.head_oid().empty());
    worktreeOpen_->setEnabled(hasRepo_ && !repo_.bare() && !active_ &&
        stagedList_.snapshot_id().size()==64 && stagedList_.tree_id()==repo_.tree_id() &&
        stagedList_.head_oid()==repo_.head_oid());
#if defined(Q_OS_LINUX)
    if(unbornStageOpen_){const bool show=hasRepo_&&!repo_.bare()&&repo_.head_oid().empty()&&repo_.head_ref()=="refs/heads/main";unbornStageOpen_->setVisible(show);unbornStageOpen_->setEnabled(show&&worktreeOpen_->isEnabled());if(unbornUnstageOpen_){unbornUnstageOpen_->setVisible(show);unbornUnstageOpen_->setEnabled(show&&worktreeOpen_->isEnabled());}if(unbornSharedRuleOpen_){unbornSharedRuleOpen_->setVisible(show);unbornSharedRuleOpen_->setEnabled(show&&worktreeOpen_->isEnabled());}}
#endif
    if(workspaceInventoryEntry_)workspaceInventoryEntry_->setEnabled(worktreeOpen_->isEnabled());
    untrackedOpen_->setEnabled(worktreeOpen_->isEnabled() && pages_->currentWidget()==worktreePage_);
    if(stagedPreviewOpen_)stagedPreviewOpen_->setEnabled(hasRepo_&&!repo_.bare()&&!active_&&
        stagedList_.snapshot_id().size()==64&&stagedList_.tree_id()==repo_.tree_id()&&
        stagedList_.head_oid()==repo_.head_oid()&&stagedFiles_->currentRow()>=0&&
        !stagedFiles_->isRowHidden(stagedFiles_->currentRow())&&stagedFiles_->item(stagedFiles_->currentRow(),0));
    if(workspaceSelectionPath_&&workspaceSelectionMeta_&&stagedPreviewOpen_){
        if(stagedPreviewOpen_->isEnabled()){
            const int row=stagedFiles_->currentRow();
            workspaceSelectionPath_->setText(stagedFiles_->item(row,0)->text());workspaceSelectionPath_->setToolTip(stagedFiles_->item(row,0)->toolTip());
            workspaceSelectionMeta_->setText(tr("HEAD → 索引（已暂存）\n状态：%1\n模式：%2")
                .arg(stagedFiles_->item(row,1)->text(),stagedFiles_->item(row,2)->text()));
        }else{
            workspaceSelectionPath_->setText(tr("请选择已暂存文件"));workspaceSelectionPath_->setToolTip({});
            workspaceSelectionMeta_->setText(active_?tr("查询进行中；等待有效索引快照。"):tr("尚未选择有效索引快照中的文件。"));
        }
    }
    cancel_->setEnabled(active_.has_value() && !cancelSent_);moreButton_->setEnabled(hasRepo_ && more_ && !active_);
    scope_->setEnabled(hasRepo_);search_->setEnabled(hasRepo_);
    messageSearch_->setEnabled(hasRepo_&&!active_);
    indexButton_->setEnabled(hasRepo_ && !active_ && !indexId_ && !repo_.shallow() &&
        repo_.git_dir()==repo_.common_dir() && !repo_.head_oid().empty());
    indexButton_->setText(indexId_ ? tr("私有索引已启用") : tr("加速历史（预览）"));
    const bool replacePatch=replaceablePatchInput();patchMailTools_->setEnabled(hasRepo_&&(!active_||replacePatch));
    patchMailTools_->setText(replacePatch?tr("重新选择补丁／说明（旧查询失效）"):tr("本地补丁与邮件"));privateClone_->setEnabled(hasRepo_&&!active_);
    connectionSecurity_->setEnabled(hasRepo_&&!active_);transportSecurity_->setEnabled(hasRepo_&&!active_);privateAuth_->setEnabled(hasRepo_&&!active_);
    trackingGraph_->setEnabled(hasRepo_&&!active_);ancestorGraph_->setEnabled(hasRepo_&&!active_);
    if(auto *realIgnore=findChild<QPushButton*>("ordinaryIgnoreCreate"))realIgnore->setEnabled(hasRepo_&&!active_&&!repo_.bare()&&repo_.head_oid().empty()&&repo_.head_ref()=="refs/heads/main");
    ignoreEditor_->setEnabled(hasRepo_&&!active_);undoPreflight_->setEnabled(hasRepo_&&!active_);
    fileOperation_->setEnabled(hasRepo_&&!active_);commitIgnore_->setEnabled(hasRepo_&&!active_);
    flow10Stash_->setEnabled(hasRepo_&&!active_&&!repo_.bare()&&!repo_.shallow()&&!repo_.head_oid().empty()&&repo_.git_dir()==repo_.common_dir());
    flow08Review_->setEnabled(hasRepo_&&!active_&&!repo_.bare()&&!repo_.shallow()&&!repo_.head_oid().empty());
    linkedStageGuard_->setEnabled(hasRepo_&&!active_&&!repo_.bare()&&repo_.git_dir()!=repo_.common_dir());
    ordinaryUnstageLines_->setEnabled(hasRepo_&&!active_&&!repo_.bare());
    ordinaryUnstage_->setEnabled(hasRepo_&&!active_&&!repo_.bare());
    ordinaryUntrack_->setEnabled(hasRepo_&&!active_&&!repo_.bare());
    ordinaryRestore_->setEnabled(hasRepo_&&!active_&&!repo_.bare());
    ordinaryFileDelete_->setEnabled(hasRepo_&&!active_&&!repo_.bare());ordinaryClean_->setEnabled(hasRepo_&&!active_&&!repo_.bare());
    if(auto *abortLanding=findChild<QPushButton*>("rebaseAbortRecoveryEntry"))abortLanding->setEnabled(hasRepo_&&!active_&&!repo_.bare()&&repo_.sequence()=="rebase");
    if(auto *abortReview=findChild<QPushButton*>("rebaseAbortButton"))abortReview->setEnabled(hasRepo_&&!active_&&!repo_.bare());
    if(auto *completion=findChild<QPushButton*>("rebaseCompletionButton"))completion->setEnabled(hasRepo_&&!active_&&!repo_.bare());
    recoveryLive_->setEnabled(hasRepo_&&!active_&&!repo_.bare());recoveryLab_->setEnabled(hasRepo_&&!active_);
    ordinaryFile_->setEnabled(hasRepo_&&!active_&&!repo_.bare());ordinaryStash_->setEnabled(hasRepo_&&!active_&&!repo_.bare());
    migrationBridge_->setEnabled(hasRepo_&&!active_);migrationQuilt_->setEnabled(hasRepo_&&!active_);migrationCvs_->setEnabled(hasRepo_&&!active_);migrationTool_->setEnabled(hasRepo_&&!active_);migrationWeb_->setEnabled(hasRepo_&&!active_);
    storageStream_->setEnabled(hasRepo_&&!active_);storageStreamImport_->setEnabled(hasRepo_&&!active_);
    storageStatic_->setEnabled(hasRepo_&&!active_);storageCapability_->setEnabled(hasRepo_&&!active_);
    storagePack_->setEnabled(hasRepo_&&!active_);storageIndex_->setEnabled(hasRepo_&&!active_);storageUnpack_->setEnabled(hasRepo_&&!active_);
    maintenanceTask_->setEnabled(hasRepo_&&!active_);
    maintenanceDiagnostic_->setEnabled(hasRepo_&&!active_);maintenanceIssue_->setEnabled(hasRepo_&&!active_);
    maintenanceExpiry_->setEnabled(hasRepo_&&!active_);
    maintenanceGc_->setEnabled(hasRepo_&&!active_);maintenanceRedundant_->setEnabled(hasRepo_&&!active_);
    maintenanceIntegrity_->setEnabled(hasRepo_&&!active_);
    maintenanceSpace_->setEnabled(hasRepo_&&!active_);
    configDraft_->setEnabled(hasRepo_&&!active_);maintenanceConfig_->setEnabled(hasRepo_&&!active_);batchCheck_->setEnabled(!active_);batchPageNav_->setEnabled(!active_);for(auto *b:{fetchReview_,pullReview_,pushReview_})b->setEnabled(hasRepo_&&!active_);localConfig_->setEnabled(hasRepo_&&!active_);aliasConfig_->setEnabled(hasRepo_&&!active_);remoteConfig_->setEnabled(hasRepo_&&!active_);
    replacements_->setEnabled(hasRepo_&&!active_);
    commitNote_->setEnabled(hasRepo_&&!active_&&!detailOid_.isEmpty());
    reachableRefs_->setEnabled(hasRepo_&&!active_&&!repo_.shallow());
    exactRefs_->setEnabled(hasRepo_&&!active_);signature_->setEnabled(hasRepo_&&!active_&&!detailOid_.isEmpty());
    rangeContributors_->setEnabled(hasRepo_&&!active_&&!repo_.shallow()&&!repo_.head_oid().empty());versionOptions_->setEnabled(hasRepo_&&!active_&&!detailOid_.isEmpty());
    contributors_->setEnabled(hasRepo_&&!active_);version_->setEnabled(hasRepo_&&!active_&&!detailOid_.isEmpty());
    cherryReviewButton_->setEnabled(hasRepo_&&!active_&&!repo_.head_oid().empty());
    patchRangeButton_->setEnabled(hasRepo_&&!active_&&!detailOid_.isEmpty());
    patchButton_->setEnabled(hasRepo_&&!active_&&!detailOid_.isEmpty());
    copyOid_->setEnabled(!detailOid_.isEmpty());historyEditPreview_->setEnabled(hasRepo_&&!active_&&!detailOid_.isEmpty()&&repo_.sequence().empty());replayPlan_->setEnabled(hasRepo_&&!active_&&!repo_.head_oid().empty()&&!repo_.shallow()&&repo_.sequence().empty());branchDraft_->setEnabled(hasRepo_&&!active_&&!detailOid_.isEmpty());contentSearch_->setEnabled(hasRepo_&&!active_&&!detailOid_.isEmpty());commitTree_->setEnabled(contentSearch_->isEnabled());resetRisk_->setEnabled(branchDraft_->isEnabled()&&!repo_.head_oid().empty());
    cherryPickPreview_->setEnabled(contentSearch_->isEnabled()&&!repo_.head_oid().empty()&&!repo_.shallow());revertPreview_->setEnabled(cherryPickPreview_->isEnabled());
    updateOrderedCherryReceipt();
    if(auto *ordered=findChild<QPushButton*>("orderedCherryPairOpen")){
#if defined(Q_OS_LINUX)
        ordered->setEnabled(cherryPickPreview_->isEnabled()&&qs(repo_.head_oid())!=detailOid_);
#else
        ordered->setEnabled(false);ordered->setToolTip(tr("当前平台尚未验证独立双项私有预演。"));
#endif
    }
    tagDraft_->setEnabled(branchDraft_->isEnabled());
    historicalChanges_->setEnabled(hasRepo_&&!active_&&!repo_.head_oid().empty());
    lastModified_->setEnabled(hasRepo_&&!active_&&!repo_.head_oid().empty());
    advancedSearch_->setEnabled(contentSearch_->isEnabled());
    largeFiles_->setEnabled(commitTree_->isEnabled());
    switchRisk_->setEnabled(resetRisk_->isEnabled());
    if(detailFilesFocus_)detailFilesFocus_->setEnabled(hasRepo_&&!active_&&!detailOid_.isEmpty());
    if(previewOpen_)previewOpen_->setEnabled(hasRepo_&&!detailOid_.isEmpty()&&files_->currentRow()>=0&&files_->item(files_->currentRow(),0));
    // A confirmed unborn repository cannot supply a parent or selected
    // historical commit. Hide the actual history-detail/compare surfaces,
    // not merely disable a misleading action. Independent object/index
    // diagnostics remain accessible from their existing scoped entries.
    const bool emptyHistory=unbornGuideEligible()&&unbornGuideObserved_;
    if(historyUnbornGuide_){historyUnbornGuide_->setVisible(emptyHistory);historyUnbornGuide_->setEnabled(emptyHistory&&!active_);}
    if(auto *detail=historyPage_->findChild<QScrollArea*>("commitDetailScroll"))detail->setVisible(!emptyHistory);
    for(auto *control:{messageSearch_,indexButton_,rangeContributors_,contributors_,moreButton_,bisectDraft_,branchCompare_,topMerge_,amendDraft_,ancestorGraph_,replayPlan_})if(control)control->setVisible(!emptyHistory);
    search_->setEnabled(hasRepo_&&!emptyHistory);scope_->setEnabled(hasRepo_&&!emptyHistory);
    updateUnbornGuide();
    const bool previewReady=hasRepo_&&!active_&&pages_->currentWidget()==previewPage_&&
        (!previewStaged_||(previewStagedSnapshot_.size()==64&&stagedList_.snapshot_id()==previewStagedSnapshot_));
    if(externalDiffPolicy_)externalDiffPolicy_->setEnabled(previewReady&&externalDiffScope().has_value());
    if(previewOldMetadataLoad_)previewOldMetadataLoad_->setEnabled(previewReady&&previewObjectMetadataAvailable(false));
    if(previewNewMetadataLoad_)previewNewMetadataLoad_->setEnabled(previewReady&&previewObjectMetadataAvailable(true));
    if(previewNext_)previewNext_->setEnabled(previewReady&&!previewModel_.draftSuspended()&&!draftReview_->isChecked()&&
        !previewSnapshot_.empty()&&previewOffset_<previewTotal_);
    if(previewRetry_) {
        previewRetry_->setText(previewModel_.draftSuspended()?tr("重新检查索引"):tr("重新读取"));
        previewRetry_->setEnabled(previewReady&&!previewPath_.isEmpty());
    }
    updateDraftControls();
    const auto n=history_->selectionModel()->selectedRows().size();
    parents_->setEnabled((n==1 || (n==0 && !listedDetailOid_.isEmpty())) && !detailOid_.isEmpty() && parents_->count()>1);
    swapButton_->setEnabled(n==2 && hasRepo_);
}

void MainWindow::inspectPatch(){
    if(!hasRepo_||active_||detailOid_.isEmpty()||pages_->currentWidget()!=historyPage_)return;
    const auto left=detailOid_;const auto tree=repo_.tree_id();bool ok=false;
    const auto right=QInputDialog::getText(this,tr("补丁标识与等价检查"),tr("当前提交：%1\n留空查看稳定补丁标识，或输入另一提交的完整对象 ID 比较。").arg(left),QLineEdit::Normal,{},&ok).trimmed();
    if(!ok||!hasRepo_||active_||repo_.tree_id()!=tree||detailOid_!=left||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;
    if(right.isEmpty()){auto *q=r.mutable_patch_identity();q->set_tree_id(tree);q->set_oid(utf8(left));queue({Kind::PatchIdentity,std::move(r)});return;}
    const auto id=utf8(right);if(id.size()!=(repo_.object_format()=="sha256"?64u:40u)||id.find_first_not_of("0123456789abcdef")!=std::string::npos){
        setStatus(tr("请输入完整的小写十六进制提交对象 ID。"));return;}
    auto *q=r.mutable_patch_equivalence();q->set_tree_id(tree);q->set_left_oid(utf8(left));q->set_right_oid(id);queue({Kind::PatchEquivalence,std::move(r)});
}
void MainWindow::presentPatch(const gitdock::v1::PatchIdentity &left,const gitdock::v1::PatchIdentity *right){
    if(qs(left.oid())!=detailOid_||pages_->currentWidget()!=historyPage_)return;
    auto valid=[&](const std::string &s){return s.size()==(repo_.object_format()=="sha256"?64u:40u)&&s.find_first_not_of("0123456789abcdef")==std::string::npos;};
    auto validPatch=[&](const auto &p){return valid(p.stable_id())&&(p.parent_oid().empty()||valid(p.parent_oid()));};
    if(!validPatch(left)||(right&&!validPatch(*right))){offline(tr("补丁标识格式异常，请重新打开仓库。"));return;}
    auto info=[&](const auto &p){return tr("提交：%1\n基准：%2\n稳定补丁标识：%3").arg(qs(p.oid()),p.parent_oid().empty()?tr("根提交（空树）"):qs(p.parent_oid()),qs(p.stable_id()));};
    QString message=info(left);if(right)message=tr("%1\n\n%2\n\n%3").arg(left.stable_id()==right->stable_id()?tr("补丁等价"):tr("补丁不等价"),message,info(*right));
    message+=tr("\n\n按 Git 稳定补丁标识比较，忽略空白等差异；不表示提交或文件内容完全相同。");
    QMessageBox dialog(QMessageBox::Information,tr("稳定补丁标识"),message,QMessageBox::Close,this);
    dialog.setTextFormat(Qt::PlainText);dialog.setTextInteractionFlags(Qt::TextSelectableByMouse|Qt::TextSelectableByKeyboard);dialog.exec();
}

void MainWindow::showContributors(const gitdock::v1::ContributorStats &stats,const gitdock::v1::ContributorQuery &q){
    const auto width=repo_.object_format()=="sha256"?64u:40u;const auto gen=generation_;
    const auto hex=[](const std::string &s,size_t n){return s.size()==n&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    QSet<QString> seen;int expandedIndex=-1;
    bool valid=stats.sample_limit()==q.sample_limit()&&stats.sample_limit()>0&&stats.sample_limit()<=100&&stats.sampled()<=stats.sample_limit()&&stats.groups_size()<=int(stats.sampled())&&(!stats.truncated()||stats.sampled()==stats.sample_limit())&&hex(stats.sample_id(),64)&&stats.has_expanded_group()==q.has_expansion();
    for(int i=0;i<stats.groups_size();++i){
        const auto &group=stats.groups(i);
        if(!group.commit_oids_size()||group.commit_oids_size()>100){valid=false;break;}
        for(const auto &oid:group.commit_oids()){
            const auto id=qs(oid);if(!hex(oid,width)||seen.contains(id)){valid=false;break;}seen.insert(id);
        }
        if(stats.has_expanded_group()&&group.SerializeAsString()==stats.expanded_group().SerializeAsString()){if(expandedIndex!=-1){valid=false;break;}expandedIndex=i;}
        if(!valid)break;
    }
    if(q.has_expansion()){
        const auto &e=q.expansion();valid=valid&&stats.sample_id()==e.expected_sample_id()&&expandedIndex>=0&&stats.expanded_group().commit_oids_size()==e.expected_group_oids_size();
        for(int i=0;valid&&i<e.expected_group_oids_size();++i)valid=stats.expanded_group().commit_oids(i)==e.expected_group_oids(i);
    }
    if(!valid||seen.size()!=int(stats.sampled())){offline(tr("贡献者样本不一致，请重新打开仓库。"));return;}
    QDialog dialog(this);dialog.setWindowTitle(tr("贡献者统计"));dialog.resize(940,560);
    auto *layout=column(&dialog,18);
    const auto range=stats.base_oid().empty()?scope_->currentText():qs(stats.base_oid())+".."+qs(stats.tip_oid());
    auto *scopeLabel=label(tr("固定范围：%1 · 已统计 %2 次提交%3。按原始%4分组，不使用邮箱或身份映射。")
        .arg(range).arg(stats.sampled()).arg(stats.truncated()?tr("（已截断，不是全部历史）"):QString()).arg(stats.committer()?tr("提交者名"):tr("作者名")));
    scopeLabel->setObjectName("contributorSelectedRange");layout->addWidget(scopeLabel);
    auto *body=new QSplitter(Qt::Horizontal,&dialog);body->setChildrenCollapsible(false);layout->addWidget(body,1);
    auto *left=new QWidget;auto *ll=column(left,8);ll->addWidget(label(tr("贡献者与样本计数"),"section"));
    auto *groups=new QListWidget;groups->setObjectName("contributorGroups");groups->setAccessibleName(tr("贡献者与提交数"));groups->setSelectionMode(QAbstractItemView::SingleSelection);ll->addWidget(groups,1);body->addWidget(left);
    auto *right=new QWidget;auto *rr=column(right,8);rr->addWidget(label(tr("所选贡献者的固定提交"),"section"));
    auto *status=label(tr("点击贡献者行，独立重新核对相同范围和样本计数。"),"info");status->setObjectName("contributorExpansionStatus");rr->addWidget(status);
    auto *commits=new QListWidget;commits->setObjectName("contributorExpandedCommits");commits->setAccessibleName(tr("所选作者在同一样本内的提交"));commits->setSelectionMode(QAbstractItemView::SingleSelection);rr->addWidget(commits,1);body->addWidget(right);body->setSizes({300,600});body->setStretchFactor(1,1);
    auto *footer=new QHBoxLayout;auto *expand=button(tr("核对并展开所选贡献者"),true);expand->setObjectName("contributorExpand");footer->addWidget(expand);
    auto *open=button(tr("查看所选提交"));open->setObjectName("contributorOpenCommit");footer->addWidget(open);footer->addStretch();
    auto *close=button(tr("关闭"));footer->addWidget(close);layout->addLayout(footer);open->setEnabled(false);expand->setEnabled(false);
    bool expandRequested=false;int groupSelected=-2,requestedGroup=-1;QString chosenOid;
    auto current=[&]{return hasRepo_&&!active_&&!pending_&&generation_==gen&&pages_->currentWidget()==historyPage_&&stats.tree_id()==repo_.tree_id()&&(!stats.base_oid().empty()||stats.scope()==utf8(scope_->currentData().toString()));};
    auto selectedGroup=[&]{const auto *item=groups->currentItem();const int i=groups->currentRow();return item&&item->isSelected()&&i>=0&&i<stats.groups_size()?i:-1;};
    auto selectedCommit=[&]()->QString{
        const auto *item=commits->currentItem();const int i=commits->currentRow();
        if(!current()||selectedGroup()!=expandedIndex||expandedIndex<0||!item||!item->isSelected()||i<0||i>=stats.expanded_group().commit_oids_size())return {};
        const auto exact=qs(stats.expanded_group().commit_oids(i));return item->data(Qt::UserRole).toString()==exact?exact:QString{};
    };
    auto refreshOpen=[&]{open->setEnabled(!expandRequested&&chosenOid.isEmpty()&&!selectedCommit().isEmpty());};
    auto update=[&]{
        const int i=selectedGroup();
        if(i==groupSelected){expand->setEnabled(current()&&i>=0&&!expandRequested&&chosenOid.isEmpty());refreshOpen();return;}
        groupSelected=i;commits->clear();open->setEnabled(false);expand->setEnabled(current()&&i>=0&&!expandRequested&&chosenOid.isEmpty());
        if(i>=0&&i==expandedIndex&&current()){
            for(const auto &oid:stats.expanded_group().commit_oids()){auto *item=new QListWidgetItem(qs(oid));item->setData(Qt::UserRole,qs(oid));item->setToolTip(qs(oid));commits->addItem(item);}
            status->setText(tr("同一固定%1已独立复核：所选贡献者 %2 次提交，计数与原结果一致。").arg(stats.truncated()?tr("截断样本"):tr("范围")).arg(commits->count()));commits->setCurrentRow(0);
        }else status->setText(stats.groups_size()?tr("点击贡献者行，独立重新核对相同范围和样本计数。"):tr("该范围没有提交。"));
        refreshOpen();
    };
    // Qt can change the current row and selection in either order. Always
    // derive actionable scope from actual selected items, not a stale row.
    connect(groups,&QListWidget::currentRowChanged,&dialog,[&](int){update();});
    connect(groups,&QListWidget::itemSelectionChanged,&dialog,update);
    connect(commits,&QListWidget::currentRowChanged,&dialog,[&](int){refreshOpen();});
    connect(commits,&QListWidget::itemSelectionChanged,&dialog,refreshOpen);
    auto requestExpand=[&]{if(!expandRequested&&chosenOid.isEmpty()&&current()&&selectedGroup()>=0){expandRequested=true;requestedGroup=selectedGroup();expand->setEnabled(false);open->setEnabled(false);dialog.accept();}};
    connect(expand,&QPushButton::clicked,&dialog,requestExpand);connect(groups,&QListWidget::itemClicked,&dialog,[&](QListWidgetItem*){requestExpand();});
    connect(open,&QPushButton::clicked,&dialog,[&]{if(!expandRequested&&chosenOid.isEmpty()&&open->isEnabled()){const auto exact=selectedCommit();if(!exact.isEmpty()){chosenOid=exact;open->setEnabled(false);expand->setEnabled(false);dialog.accept();}}});
    connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    for(const auto &g:stats.groups())groups->addItem(tr("%1 · %2 次提交 · %3%").arg(qs(g.display_author())).arg(g.commit_oids_size()).arg(100.0*g.commit_oids_size()/std::max(1u,stats.sampled()),0,'f',1));
    if(groups->count())groups->setCurrentRow(expandedIndex>=0?expandedIndex:0);update();
    if(dialog.exec()!=QDialog::Accepted||!current())return;
    if(expandRequested&&requestedGroup>=0&&requestedGroup==selectedGroup()&&requestedGroup<stats.groups_size()){
        gitdock::v1::Request r;auto *next=r.mutable_contributors();*next=q;auto *e=next->mutable_expansion();e->set_expected_sample_id(stats.sample_id());e->clear_expected_group_oids();
        for(const auto &id:stats.groups(requestedGroup).commit_oids())e->add_expected_group_oids(id);queue({Kind::Contributors,std::move(r)});
    }else if(!chosenOid.isEmpty()&&chosenOid==selectedCommit())openListedDetail(chosenOid);
}
void MainWindow::showVersion(const gitdock::v1::VersionDescription &version){
    const auto gen=generation_;const auto &abbr=version.abbreviation();
    const auto text=qs(version.description());const bool tagged=!version.description().empty();
    const auto width=repo_.object_format()=="sha256"?64u:40u;
    const bool identity=version.oid().size()==width&&version.oid().find_first_not_of("0123456789abcdef")==std::string::npos&&
        abbr.size()>=12&&abbr.size()<=width&&version.oid().compare(0,abbr.size(),abbr)==0;
    const auto expected=version.distance()==0&&!version.force_long()?version.tag():version.tag()+"-"+std::to_string(version.distance())+"-g"+abbr;
    if(!identity||text.size()>1024||text.contains(QChar::LineFeed)||
        (tagged?(version.tag().empty()||version.description()!=expected):(!version.tag().empty()||version.distance()!=0))){
        offline(tr("版本描述不一致，请重新打开仓库。"));return;
    }
    QDialog dialog(this);dialog.setWindowTitle(tr("本地版本描述"));dialog.resize(760,420);auto *layout=new QVBoxLayout(&dialog);
    layout->addWidget(label(tr("所选提交：%1").arg(qs(version.oid()))));
    layout->addWidget(label(version.annotated_only()?tr("范围：仅附注标签"):tr("范围：包括轻量和附注标签")));
    auto *status=label(tagged?tr("已有可达本地标签。"):tr("没有可达的本地标签，无法生成标签版本描述。"));status->setObjectName("versionDescriptionStatus");layout->addWidget(status);
    if(tagged)layout->addWidget(label(tr("最近标签：%1\n提交距离：%2\n缩写：%3").arg(qs(version.tag())).arg(version.distance()).arg(qs(version.abbreviation()))));
    // No-tag is distinct from an exact tag or a distance of zero. The
    // independently observed abbreviation is optional, not a fabricated
    // version description, and copying it requires a separate choice.
    auto *fallback=new QCheckBox(tr("另选显示提交缩写（不是标签版本描述）"));fallback->setObjectName("versionAbbreviationChoice");
    fallback->setVisible(!tagged);layout->addWidget(fallback);
    const QString value=qs(tagged?version.description():version.abbreviation());
    auto *output=new QLineEdit(tagged?value:QString{});output->setReadOnly(true);output->setObjectName("versionObservedValue");layout->addWidget(output);
    auto *copy=button(tagged?tr("复制版本描述"):tr("复制提交缩写"));copy->setObjectName("versionObservedCopy");copy->setEnabled(tagged);layout->addWidget(copy);
    connect(fallback,&QCheckBox::toggled,&dialog,[&](bool chosen){if(!tagged){output->setText(chosen?value:QString{});copy->setEnabled(chosen);}});
    connect(copy,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("关闭"));layout->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&generation_==gen&&pages_->currentWidget()==historyPage_&&
       version.tree_id()==repo_.tree_id()&&version.oid()==utf8(detailOid_)&&(tagged||fallback->isChecked())&&output->text()==value)
        QApplication::clipboard()->setText(value);
}

void MainWindow::requestSignature(const std::string &oid){
    if(!hasRepo_||active_||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_signature_metadata();q->set_tree_id(repo_.tree_id());q->set_oid(oid);
    queue({Kind::SignatureMetadata,std::move(r)});
}
#include "SignatureBoundary.inc"

void MainWindow::showExactRefs(const gitdock::v1::ExactRefResults &refs){
    QDialog dialog(this);dialog.setWindowTitle(tr("本地引用解析"));dialog.resize(900,490);auto *layout=column(&dialog);
    layout->addWidget(label(refs.reachable()?tr("在私有对象视图观察本地引用并解析可达名称；不联网。距离为生成名称表达式的父边数。"):tr("仅解析本地精确名称；全 ID 仅查直接关联名称，不搜索祖先或联网。")));
    auto *list=new QListWidget;layout->addWidget(list);QStringList output;
    for(const auto &row:refs.rows()){
        QStringList names;for(const auto &name:row.names())names.append(qs(name));
        QString line=qs(row.input())+QStringLiteral(" → ")+(row.ambiguous()?tr("名称有歧义，指定完整引用"):qs(row.oid()));
        if(refs.reachable())line+=QStringLiteral(" | ")+(row.reachable_name().empty()?tr("无法命名"):tr("%1（距离 %2）").arg(qs(row.reachable_name())).arg(row.distance()));
        else line+=QStringLiteral(" | ")+(names.isEmpty()?tr("无精确名称"):names.join(QStringLiteral(", ")));
        if(row.truncated())line+=tr("（已截断）");
        if(!row.oid().empty()&&row.object_type().empty())line+=tr("（对象缺失）");
        if(!row.commit_oid().empty())line+=tr(" | 提交：%1").arg(qs(row.commit_oid()));
        list->addItem(line);output.append(line);
    }
    auto *copy=button(tr("按原顺序复制"));layout->addWidget(copy);connect(copy,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("关闭"));layout->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&refs.tree_id()==repo_.tree_id())QApplication::clipboard()->setText(output.join('\n'));
}

void MainWindow::showLocalConfig(const gitdock::v1::LocalConfigOverview &config){
    const auto gen=generation_;const auto tree=repo_.tree_id();
    QDialog dialog(this);dialog.setWindowTitle(tr("仓库配置与提交身份（只读）"));dialog.resize(650,360);auto *layout=column(&dialog);
    layout->addWidget(label(tr("仅直接仓库配置，不读取 include、全局/系统设置或计算实际生效身份。不显示身份值、不修改配置。")));
    auto identity=[&](uint32_t count,bool nonempty){
        if(!count)return tr("未在直接配置中出现");
        if(count>1)return tr("%1 条重复配置（不推断实际值）").arg(count);
        return nonempty?tr("存在非空值（已隐藏）"):tr("存在空值");
    };
    layout->addWidget(label(tr("user.name：%1\nuser.email：%2").arg(identity(config.name_count(),config.name_nonempty()),identity(config.email_count(),config.email_nonempty()))));
    layout->addWidget(label(tr("签名设置：%1 条；签名密钥：%2 条；签名程序/信任文件：%3 条。未执行签名程序。")
        .arg(config.signing_count()).arg(config.signing_key_count()).arg(config.signer_program_count())));
    layout->addWidget(label(tr("自定义 hooksPath：%1 条；include：%2 条；worktreeConfig：%3 条。仅数量，不读取指向的文件，也不执行 hooks。")
        .arg(config.hooks_path_count()).arg(config.include_count()).arg(config.worktree_config_count())));
    bool readIdentity=false;auto *identityButton=button(tr("查看本仓库直接提交身份（含个人字段）"));identityButton->setObjectName("localIdentityDraftRead");layout->addWidget(identityButton);
    connect(identityButton,&QPushButton::clicked,&dialog,[&]{readIdentity=true;dialog.accept();});
    auto *close=button(tr("关闭"));layout->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!readIdentity||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
    QMessageBox trust(QMessageBox::Question,tr("确认读取本仓库直接提交身份"),
        tr("仅本次读取所选仓库直接配置的 user.name、user.email 和签名开关；只有唯一受支持的字面姓名/邮箱可显示。不会读取全局、系统、包含配置或实际环境身份，不保存配置。\n仓库：%1").arg(visiblePath(qs(repo_.root()))),
        QMessageBox::Yes|QMessageBox::Cancel,this);
    trust.setObjectName("localIdentityReadConsent");trust.setTextFormat(Qt::PlainText);trust.setDefaultButton(QMessageBox::Cancel);
    if(trust.exec()!=QMessageBox::Yes||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_identity_local_draft_read();q->set_tree_id(tree);q->set_explicitly_read_direct_identity(true);queue({Kind::IdentityLocalDraftRead,std::move(r)});
}
void MainWindow::showLocalIdentityDraft(const gitdock::v1::IdentityLocalDraftReadResult &v){
    using namespace gitdock::v1;
    auto validField=[](int state,uint32_t count,const std::string &value){
        if(state<DIRECT_IDENTITY_MISSING||state>DIRECT_IDENTITY_INVALID)return false;
        if(state==DIRECT_IDENTITY_VALID)return count==1&&!value.empty()&&value.size()<=256&&value.find_first_of("\r\n\t<>")==std::string::npos&&value.find('\0')==std::string::npos;
        if(!value.empty())return false;
        return state==DIRECT_IDENTITY_MISSING?count<=1:state==DIRECT_IDENTITY_AMBIGUOUS?count>1:count==1;
    };
    const bool pair=v.name_state()==DIRECT_IDENTITY_VALID&&v.email_state()==DIRECT_IDENTITY_VALID;
    // Each private native role has its own process observation. Do not
    // present two successes from a missing or contradictory role receipt.
    const auto clean=[](const IdentityNativeObservation &o){return o.exit_observed()&&o.exit_status()==0&&o.stderr_bytes()==0;};
    const auto nativeShape=[&]{
        if(!pair)return v.native_observations_size()==0&&!v.native_check_attempted();
        const auto count=v.native_observations_size();if(count!=1&&count!=3)return false;
        const auto &init=v.native_observations(0);if(init.stage()!="init"||init.stdout_bytes()>2048||init.stderr_bytes()>2048)return false;
        const bool initialized=clean(init)&&init.stdout_bytes()==0;if(initialized!=v.native_check_attempted()||count!=(initialized?3:1))return false;
        if(!initialized)return true;
        const auto role=[&](const IdentityNativeObservation &o,const char *stage,bool verified){
            const auto expected=std::string(v.local_name())+" <"+v.local_email()+"> 1700000000 +0000";const auto bytes=expected.size();
            return o.stage()==stage&&o.stdout_bytes()<=2048&&o.stderr_bytes()<=2048&&(!verified||(clean(o)&&(o.stdout_bytes()==bytes+1||o.stdout_bytes()==bytes+2)));
        };
        return role(v.native_observations(1),"author",v.native_author_verified())&&role(v.native_observations(2),"committer",v.native_committer_verified());
    };
    if(!v.direct_scope_observed()||v.effective_available()||!validField(v.name_state(),v.name_count(),v.local_name())||!validField(v.email_state(),v.email_count(),v.local_email())||!nativeShape()||
        v.signing_state()<DIRECT_IDENTITY_SIGNING_MISSING||v.signing_state()>DIRECT_IDENTITY_SIGNING_OTHER_HIDDEN||
        (v.native_check_attempted()&&!pair)||(!v.native_check_attempted()&&(v.native_author_verified()||v.native_committer_verified()))){
        offline(tr("直接身份观察响应不一致，请重新打开仓库。"));return;
    }
    QDialog d(this);d.setObjectName("localIdentityDraftDialog");d.setWindowTitle(tr("提交身份 · 本仓库直接观察与草稿"));d.resize(1080,610);auto *l=column(&d,16);
    l->addWidget(label(tr("已明确选择本仓库直接身份字段。实际作者/提交者仍可能由全局、包含、环境等决定，本次未读取；不保存、不提交。"),"info"));
    auto *split=new QSplitter(Qt::Horizontal,&d);split->setObjectName("localIdentityDraftSplit");split->setChildrenCollapsible(false);
    auto *inputs=new QWidget(split);auto *left=column(inputs,12);left->addWidget(label(tr("身份表单（仅内存草稿）"),"section"));
    auto *scope=new QCheckBox(tr("仅本仓库 · 直接本地"));scope->setObjectName("identityDraftLocalOnly");scope->setChecked(true);scope->setEnabled(false);left->addWidget(scope);
    auto *source=label(tr("来源：所选仓库直接配置 config"),"info");source->setObjectName("identityDraftSource");const auto path=QDir(qs(repo_.git_dir())).filePath("config");source->setAccessibleDescription(path);source->setToolTip(visiblePath(path).toHtmlEscaped());left->addWidget(source);
    auto fieldState=[&](int s){switch(s){case DIRECT_IDENTITY_VALID:return tr("唯一受支持直接值");case DIRECT_IDENTITY_MISSING:return tr("缺少或为空");case DIRECT_IDENTITY_AMBIGUOUS:return tr("重复，未披露单值");default:return tr("格式不支持，未披露");}};
    auto *name=new QLineEdit(qs(v.local_name()));name->setObjectName("identityDraftName");name->setMaxLength(256);left->addWidget(label(tr("姓名 · %1").arg(fieldState(v.name_state()))));left->addWidget(name);
    auto *email=new QLineEdit(qs(v.local_email()));email->setObjectName("identityDraftEmail");email->setMaxLength(256);left->addWidget(label(tr("电子邮箱 · %1").arg(fieldState(v.email_state()))));left->addWidget(email);
    auto *hint=label(tr("未保存；直接观察值保持不变。"),"info");hint->setObjectName("identityDraftStatus");left->addWidget(hint);left->addStretch();split->addWidget(inputs);
    auto *preview=new QWidget(split);auto *right=column(preview,12);right->addWidget(label(tr("实际直接观察及隔离原生校验"),"section"));
    auto *table=new QTableWidget(4,3,preview);table->setObjectName("identityDraftObservedRows");table->setHorizontalHeaderLabels({tr("身份项目"),tr("直接观察值"),tr("范围 / 校验")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);table->verticalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);table->setWordWrap(true);
    const auto pairText=pair?QStringLiteral("%1 <%2>").arg(qs(v.local_name()),qs(v.local_email())):tr("直接身份对不完整；不推断");
    auto checked=[&](bool ok){return !v.native_check_attempted()?tr("未运行原生身份校验"):ok?tr("隔离原生校验通过（非实际生效）"):tr("隔离原生校验未通过");};
    const auto signing=v.signing_state()==DIRECT_IDENTITY_SIGNING_TRUE?QStringLiteral("true"):v.signing_state()==DIRECT_IDENTITY_SIGNING_FALSE?QStringLiteral("false"):v.signing_state()==DIRECT_IDENTITY_SIGNING_MISSING?tr("未设置"):v.signing_state()==DIRECT_IDENTITY_SIGNING_AMBIGUOUS?tr("重复，不推断"):tr("其他值已隐藏");
    const QStringList names={tr("作者"),tr("提交者"),tr("直接签名开关"),tr("实际生效身份")};
    const QStringList values={pairText,pairText,signing,tr("未知（未读取）")};
    const QStringList checks={checked(v.native_author_verified()),checked(v.native_committer_verified()),tr("直接 commit.gpgsign，不推断有效签名"),tr("不读取全局、系统、包含或环境")};
    for(int i=0;i<4;++i){const QStringList row={names[i],values[i],checks[i]};for(int j=0;j<3;++j){auto *item=new QTableWidgetItem(row[j]);item->setToolTip(row[j].toHtmlEscaped());table->setItem(i,j,item);}}
    table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);table->verticalHeader()->hide();
    table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);table->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);table->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Interactive);table->setColumnWidth(2,155);
    right->addWidget(table,1);
    // An independent source-layer field is useful even if its paired field
    // is missing/ambiguous. These are immutable observed values, not the
    // editable draft, and not the effective author or committer.
    auto *originals=new QFormLayout;
    auto observedField=[&](const char *object,int state,const std::string &value,const QString &title){
        auto *field=new QLineEdit;field->setObjectName(object);field->setReadOnly(true);field->setAccessibleName(title);field->setText(state==DIRECT_IDENTITY_VALID?qs(value):QString());field->setPlaceholderText(fieldState(state));field->setToolTip(fieldState(state));originals->addRow(title,field);return field;
    };
    auto *observedName=observedField("identityObservedName",v.name_state(),v.local_name(),tr("原始直接姓名"));
    auto *observedEmail=observedField("identityObservedEmail",v.email_state(),v.local_email(),tr("原始直接邮箱"));
    right->addLayout(originals);
    auto *copied=new QHBoxLayout;auto *copyName=button(tr("复制原始姓名"));copyName->setObjectName("identityCopyObservedName");copyName->setEnabled(v.name_state()==DIRECT_IDENTITY_VALID);
    auto *copyEmail=button(tr("复制原始邮箱"));copyEmail->setObjectName("identityCopyObservedEmail");copyEmail->setEnabled(v.email_state()==DIRECT_IDENTITY_VALID);copied->addWidget(copyName);copied->addWidget(copyEmail);right->addLayout(copied);
    connect(copyName,&QPushButton::clicked,&d,[&,observedName]{if(v.name_state()==DIRECT_IDENTITY_VALID&&observedName->text()==qs(v.local_name()))QApplication::clipboard()->setText(qs(v.local_name()));});
    connect(copyEmail,&QPushButton::clicked,&d,[&,observedEmail]{if(v.email_state()==DIRECT_IDENTITY_VALID&&observedEmail->text()==qs(v.local_email()))QApplication::clipboard()->setText(qs(v.local_email()));});
    auto *scopeEvidence=label(tr("直接姓名 %1 条，邮箱 %2 条，外部配置引用 %3 条未展开。原生校验只使用明确的同一直接本地身份对和独立私有仓库。").arg(v.name_count()).arg(v.email_count()).arg(v.include_count()),"info");scopeEvidence->setObjectName("identityObservedScopeEvidence");right->addWidget(scopeEvidence);
    split->addWidget(preview);split->setSizes({390,650});split->setStretchFactor(0,2);split->setStretchFactor(1,3);l->addWidget(split,1);
    auto *persist=label(tr("保存未开放：未执行任何字段写入，无成功或部分保存结果。"),"info");persist->setObjectName("identityDraftPersistence");l->addWidget(persist);
    auto *actions=new QHBoxLayout;l->addLayout(actions);actions->addStretch();auto *cancel=button(tr("取消草稿并返回"));cancel->setObjectName("identityDraftCancel");actions->addWidget(cancel);auto *save=blocked(tr("保存身份（未开放）"));save->setObjectName("identityDraftSaveBlocked");actions->addWidget(save);
    const auto update=[&]{
        const auto currentName=name->text(),currentEmail=email->text();
        const bool changed=currentName!=qs(v.local_name())||currentEmail!=qs(v.local_email());
        const bool nameShape=!currentName.trimmed().isEmpty()&&currentName.trimmed()==currentName&&!currentName.contains(QRegularExpression(QStringLiteral("[\\x00-\\x1f<>]")));
        const bool emailShape=QRegularExpression(QRegularExpression::anchoredPattern(QStringLiteral("[A-Za-z0-9._+-]+@[A-Za-z0-9.-]+"))).match(currentEmail).hasMatch();
        hint->setText(!changed?tr("未保存；直接观察值保持不变。"):nameShape&&emailShape?tr("仅修改本次内存草稿；取消即丢弃。原生校验仍对应原观察。"):tr("草稿身份缺少值或格式无效；不会保存或运行。"));
    };
    connect(name,&QLineEdit::textChanged,&d,update);connect(email,&QLineEdit::textChanged,&d,update);connect(cancel,&QPushButton::clicked,&d,&QDialog::reject);update();d.exec();
}
void MainWindow::showEnvironment(){
    QDialog dialog(this);dialog.setWindowTitle(tr("版本与环境"));dialog.resize(960,590);
    dialog.setObjectName("environmentDialog");
    auto *layout=column(&dialog);
    layout->addWidget(label(tr("GitDock %1 · Qt %2 · 窗口平台 %3").arg(QStringLiteral(GITDOCK_APP_VERSION),QString::fromLatin1(qVersion()),QGuiApplication::platformName())));
    // Preserve the actual cached active-session facts. An independent recheck
    // below never replaces them or silently runs a query on opening the dialog.
    layout->addWidget(label(handshaken_?tr("只读握手：协议 %1；%2\nGit 程序：%3").arg(observedProtocol_).arg(gitVersion_->text(),visiblePath(observedGitPath_)):tr("尚未收到只读握手。")));
    layout->addWidget(label(hasRepo_?tr("当前仓库对象格式：%1").arg(qs(repo_.object_format())):tr("尚未打开仓库。")));
    const bool loaded=hasRepo_&&pages_->currentWidget()==worktreePage_&&worktreePane_->hasInventory(QByteArray::fromStdString(repo_.tree_id()),QByteArray::fromStdString(stagedList_.snapshot_id()));
    layout->addWidget(label(loaded?observedCapabilities_:tr("当前未加载有效文件清单，能力未知。")));

    auto *row=new QHBoxLayout;layout->addLayout(row);
    auto *path=new QLineEdit(handshaken_?observedGitPath_:QStandardPaths::findExecutable("git"),&dialog);
    path->setObjectName("envGitPath");path->setAccessibleName(tr("Git 可执行文件绝对路径"));row->addWidget(path,1);
    auto *browse=button(tr("重新选择程序"));browse->setObjectName("envChooseExecutable");row->addWidget(browse);
    connect(browse,&QPushButton::clicked,&dialog,[&]{auto f=QFileDialog::getOpenFileName(&dialog,tr("选择可信 Git 可执行文件"));if(!f.isEmpty())path->setText(f);});
    auto *build=new QCheckBox(tr("显示构建信息"));build->setChecked(true);row->addWidget(build);
    auto *tools=new QCheckBox(tr("检查外部工具路径（不运行）"));row->addWidget(tools);
    auto *check=button(tr("重新检测"));check->setObjectName("envRecheck");row->addWidget(check);
    auto *status=new QLabel(tr("选择程序并确认，只在独立核心中执行固定的版本查询，不打开或改变仓库。"));
    status->setObjectName("envStatus");status->setTextFormat(Qt::PlainText);status->setWordWrap(true);layout->addWidget(status);
    auto *table=new QTableWidget(0,3,&dialog);table->setObjectName("envCapabilities");
    table->setHorizontalHeaderLabels({tr("组件"),tr("检测结果"),tr("影响入口")});
    table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);table->setEditTriggers(QAbstractItemView::NoEditTriggers);layout->addWidget(table,1);
    auto *raw=button(tr("原始输出（已脱敏）"));raw->setObjectName("envRaw");raw->setEnabled(false);layout->addWidget(raw);
    auto *output=new QTextEdit(&dialog);output->setReadOnly(true);output->setObjectName("envOutput");output->hide();layout->addWidget(output);
    connect(raw,&QPushButton::clicked,&dialog,[&]{output->setVisible(!output->isVisible());});
    auto *close=button(tr("关闭"));layout->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::accept);
    CoreClient *probe=nullptr;quint64 epoch=0;
    auto invalidate=[&]{
        ++epoch;
        if(probe){probe->disconnect(&dialog);probe->closeSession();probe->deleteLater();probe=nullptr;}
        table->setRowCount(0);output->clear();output->hide();raw->setEnabled(false);
        status->setText(tr("选择已变化；旧检测结果已失效。请重新检测。"));
    };
    connect(path,&QLineEdit::textChanged,&dialog,invalidate);
    connect(build,&QCheckBox::toggled,&dialog,invalidate);
    connect(tools,&QCheckBox::toggled,&dialog,invalidate);
    auto add=[&](const QString&a,const QString&b,const QString&c){int r=table->rowCount();table->insertRow(r);table->setItem(r,0,new QTableWidgetItem(a));table->setItem(r,1,new QTableWidgetItem(b));table->setItem(r,2,new QTableWidgetItem(c));};
    connect(check,&QPushButton::clicked,&dialog,[&]{
        invalidate();
        const auto literal=path->text();QFileInfo info(literal);const auto exe=info.canonicalFilePath();
        if(!info.isAbsolute()||!info.isFile()||exe.isEmpty()){
            status->setText(tr("程序缺失或路径无效；可重新选择。当前仓库与离线浏览不受影响。"));return;
        }
#ifndef Q_OS_WIN
        if(!QFileInfo(exe).isExecutable()){
            status->setText(tr("程序没有执行权限；未启动检测。可重新选择程序；离线浏览不受影响。"));return;
        }
#endif
        const auto confirmationEpoch=epoch;
        QMessageBox trust(QMessageBox::Question,tr("确认运行可信 Git"),
            tr("独立核心将运行所选可执行文件的固定版本与命令清单查询。不会打开仓库，也不会运行外部工具。\n%1").arg(visiblePath(exe)),
            QMessageBox::Yes|QMessageBox::Cancel,&dialog);
        trust.setObjectName("environmentGitTrustConsent");trust.setTextFormat(Qt::PlainText);trust.setDefaultButton(QMessageBox::Cancel);
        if(trust.exec()!=QMessageBox::Yes||epoch!=confirmationEpoch)return;
        const auto requestEpoch=epoch;const auto includeBuild=build->isChecked();const auto includeTools=tools->isChecked();
        probe=new CoreClient(&dialog);probe->setObjectName("environmentIndependentProbe");auto *session=probe;
        status->setText(tr("正在检测；切换程序会使此结果失效。"));
        auto fail=[&,requestEpoch,session](const QString &msg){if(epoch==requestEpoch&&probe==session)status->setText(msg);};
        connect(session,&CoreClient::offline,&dialog,[fail](const QString &){fail(QObject::tr("检测进程不可用；请重新选择程序。当前仓库不受影响。"));});
        connect(session,&CoreClient::online,&dialog,[&,session,requestEpoch,exe]{
            if(epoch!=requestEpoch||probe!=session)return;
            gitdock::v1::Request q;q.set_request_id(1);q.set_generation(requestEpoch);q.mutable_hello()->set_major(1);q.mutable_hello()->set_git_executable(utf8(exe));
            if(!session->send(q))status->setText(tr("无法发送检测请求。"));
        });
        connect(session,&CoreClient::response,&dialog,[&,session,requestEpoch,includeBuild,includeTools,exe](const gitdock::v1::Response &r){
            if(epoch!=requestEpoch||probe!=session||r.generation()!=requestEpoch)return;
            if(r.has_failure()){
                status->setText(tr("检测失败：%1。可重新选择程序；离线浏览不受影响。").arg(qs(r.failure().message())));
                session->closeSession();return;
            }
            if(r.request_id()==1&&r.has_hello()&&r.hello().read_only()){
                gitdock::v1::Request q;q.set_request_id(2);q.set_generation(requestEpoch);q.mutable_environment()->set_build_options(includeBuild);
                if(!session->send(q))status->setText(tr("无法发送能力检测请求。"));
            }else if(r.request_id()==2&&r.has_environment()){
                // Queue the rendering independently of the transport callback. A selection
                // change between receipt and presentation must invalidate the actual reply.
                const auto readback=r.environment();QPointer<CoreClient> receiptSession(session);
                QTimer::singleShot(0,&dialog,[&,receiptSession,requestEpoch,includeTools,exe,readback]{
                if(!receiptSession||epoch!=requestEpoch||probe!=receiptSession.data())return;
                const auto &v=readback;table->setRowCount(0);
                add(tr("Git"),qs(v.git_version()),visiblePath(exe));
                for(const auto &c:v.capabilities())add(qs(c.command()),c.state()=="builtin"?tr("可用 · 已检测到 Git 内建命令；业务授权另行检查"):tr("未知（未运行外部程序）"),qs(c.entry()));
                if(includeTools)for(const auto &name:{QStringLiteral("ssh"),QStringLiteral("gpg"),QStringLiteral("git-lfs")}){
                    const auto found=QStandardPaths::findExecutable(name);
                    add(name,found.isEmpty()?tr("缺失 · 当前 PATH 未找到（不代表未安装）"):tr("未知 · 当前 PATH 找到，运行能力未验证"),tr("身份与连接 / 存储传输"));
                }
                if(v.build_options_observed()){output->setPlainText(qs(v.redacted_build_output()));raw->setEnabled(true);}
                status->setText(tr("检测完成。未修改仓库，不代表所有业务操作均已获授权。"));receiptSession->closeSession();
                });
            }
        });
        session->start();
    });
    dialog.exec();
    if(probe){probe->disconnect(&dialog);probe->closeSession();}
}
void MainWindow::showAliasConfig(const gitdock::v1::AliasConfigOverview &config){
    const auto validLiteral=[](const QString &literal){
        if(literal.isEmpty())return true;
        if(QStringList{"status","status -s","status --short","log","log --oneline","branch --list","show --stat","diff --stat"}.contains(literal))return true;
        const auto m=QRegularExpression(QRegularExpression::anchoredPattern(QStringLiteral("log -([1-9][0-9]{0,2})(?: --oneline)?"))).match(literal);
        return m.hasMatch()&&m.captured(1).toInt()<=100;
    };
    if(!config.direct_source_observed()||config.aliases_size()>100){offline(tr("直接别名观察不一致，请重新打开仓库。"));return;}
    QSet<QString> visibleNames;
    for(const auto &r:config.aliases()){
        const auto name=qs(r.display_name());const bool hidden=name==QStringLiteral("[名称已隐藏]");
        if((!hidden&&(!QRegularExpression(QRegularExpression::anchoredPattern(QStringLiteral("[A-Za-z0-9_-]{1,64}"))).match(name).hasMatch()||visibleNames.contains(name)))||!r.definitions()||r.empty_count()>r.definitions()||r.shell_like_count()>r.definitions()-r.empty_count()||
            (r.shell_like_count()&&!r.external_possible())||!validLiteral(qs(r.safe_literal_preview()))||
            (!r.safe_literal_preview().empty()&&(r.definitions()!=1||r.empty_count()||r.external_possible()||r.cycle_possible()||r.display_name()=="[名称已隐藏]"))){
            offline(tr("别名风险与字面观察不一致，请重新打开仓库。"));return;
        }
        if(!hidden)visibleNames.insert(name);
    }
    QDialog dialog(this);dialog.setWindowTitle(tr("本地别名元数据（脱敏）"));dialog.resize(1120,620);auto *layout=column(&dialog);
    layout->addWidget(label(tr("仅直接仓库配置，未展开 include（%1 条）。仅少量精确字面值可显示；不展开完整命令、不执行别名。").arg(config.include_count()),"info"));
    auto *split=new QSplitter(Qt::Horizontal,&dialog);split->setObjectName("aliasConfigSplit");split->setChildrenCollapsible(false);
    auto *left=new QWidget(split);auto *list=column(left,8);list->addWidget(label(tr("已配置的直接本地别名"),"section"));
    auto *search=new QLineEdit;search->setObjectName("aliasConfigSearch");search->setPlaceholderText(tr("按已观察别名名称查找"));search->setClearButtonEnabled(true);list->addWidget(search);
    auto *table=new QTableWidget(config.aliases_size(),6,left);table->setObjectName("aliasConfigRows");list->addWidget(table,1);
    table->setHorizontalHeaderLabels({tr("别名"),tr("定义数"),tr("空值"),tr("以 ! 开头"),tr("其他"),tr("风险提示")});
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);for(int c=1;c<5;++c)table->horizontalHeader()->setSectionResizeMode(c,QHeaderView::ResizeToContents);table->horizontalHeader()->setSectionResizeMode(5,QHeaderView::Stretch);
    for(int i=0;i<config.aliases_size();++i){
        const auto &r=config.aliases(i);int j=0;auto *name=new QTableWidgetItem(qs(r.display_name()));name->setToolTip(qs(r.display_name()));table->setItem(i,j++,name);
        for(auto n:{r.definitions(),r.empty_count(),r.shell_like_count(),r.definitions()-r.empty_count()-r.shell_like_count()})
            table->setItem(i,j++,new QTableWidgetItem(QString::number(n)));
        const auto risk=r.external_possible()?tr("高风险：外部解释器"):r.cycle_possible()?tr("可能循环"):r.expansion_unknown()?tr("完整展开未知"):tr("仅字面提示");
        auto *riskItem=new QTableWidgetItem(risk);riskItem->setToolTip(risk);table->setItem(i,5,riskItem);
    }
    if(!config.aliases_size())list->addWidget(label(tr("未发现直接配置的别名。")));
    split->addWidget(left);
    auto *right=new QWidget(split);auto *editor=column(right,12);editor->addWidget(label(tr("所选别名 · 只读观察与草稿"),"section"));
    auto *source=label(tr("来源：当前仓库直接本地配置 config。全局、系统和包含文件未读取。"),"info");source->setObjectName("aliasSelectedSource");
    const auto sourcePath=QDir(qs(repo_.git_dir())).filePath("config");source->setToolTip(visiblePath(sourcePath).toHtmlEscaped());source->setAccessibleDescription(sourcePath);editor->addWidget(source);
    auto *risk=label(tr("请选择直接配置记录。"),"info");risk->setObjectName("aliasSelectedRisk");editor->addWidget(risk);
    auto *local=new QCheckBox(tr("仅本仓库（直接本地）"));local->setObjectName("aliasDraftLocalOnly");local->setChecked(true);local->setEnabled(false);editor->addWidget(local);
    editor->addWidget(label(tr("别名")));auto *name=new QLineEdit;name->setObjectName("aliasSelectedDraftName");name->setReadOnly(true);editor->addWidget(name);
    auto *original=label(tr("直接字面值尚未选择。"));original->setObjectName("aliasObservedLiteral");editor->addWidget(original);
    editor->addWidget(label(tr("拟议展开内容（仅内存草稿）")));auto *value=new QLineEdit;value->setObjectName("aliasSelectedDraftValue");value->setMaxLength(1024);value->setEnabled(false);editor->addWidget(value);
    auto *copy=button(tr("复制已观察的字面值"));copy->setObjectName("aliasCopyObservedLiteral");copy->setEnabled(false);editor->addWidget(copy);
    auto *trial=blocked(tr("试跑（禁止）"));trial->setObjectName("aliasTrialBlocked");editor->addWidget(trial);
    auto *draftStatus=label(tr("未保存；不创建、修改或执行别名。"),"info");draftStatus->setObjectName("aliasDraftStatus");editor->addWidget(draftStatus);editor->addStretch();
    split->addWidget(right);split->setSizes({670,410});split->setStretchFactor(0,3);split->setStretchFactor(1,2);layout->addWidget(split,1);
    auto *actions=new QHBoxLayout;layout->addLayout(actions);actions->addStretch();
    auto *cancel=button(tr("取消草稿并返回"));cancel->setObjectName("aliasDraftCancel");actions->addWidget(cancel);
    auto *save=blocked(tr("保存别名（未开放）"));save->setObjectName("aliasDraftSaveBlocked");actions->addWidget(save);
    QString observedLiteral;bool refreshing=false;
    const auto selection=[&]{
        refreshing=true;observedLiteral.clear();name->clear();value->clear();value->setEnabled(false);copy->setEnabled(false);original->setAccessibleDescription({});original->setText(tr("直接字面值尚未选择。"));risk->setText(tr("请选择直接配置记录。"));draftStatus->setText(tr("未保存；不创建、修改或执行别名。"));
        const int i=table->currentRow();
        if(i>=0&&i<config.aliases_size()&&!table->isRowHidden(i)&&!table->selectedItems().isEmpty()){
            const auto &r=config.aliases(i);const auto n=qs(r.display_name());name->setText(n);
            QStringList reasons;if(r.external_possible())reasons<<tr("高风险：所选直接别名或其首词链可能调用外部解释器，禁止自动展开或试跑。");
            else reasons<<tr("未在已识别首词链发现外部解释器；不代表可执行。");
            if(r.cycle_possible())reasons<<tr("可能循环，不自动展开。");
            if(r.expansion_unknown())reasons<<tr("多值、未知首词/参数或包含项，完整展开与外部程序风险未知。");
            risk->setText(reasons.join(QStringLiteral("\n")));
            observedLiteral=qs(r.safe_literal_preview());
            if(!observedLiteral.isEmpty()){
                original->setText(tr("实际唯一直接字面值：%1（不是有效展开）").arg(observedLiteral));original->setAccessibleDescription(observedLiteral);
                value->setText(observedLiteral);value->setEnabled(true);copy->setEnabled(true);
            }else original->setText(r.definitions()==1&&r.empty_count()==1?tr("已观察直接空值；无可显示字面预览。"):tr("实际展开内容不披露；不是空值证明。"));
        }
        refreshing=false;
    };
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,selection);
    connect(search,&QLineEdit::textChanged,&dialog,[&](const QString&q){table->clearSelection();for(int i=0;i<table->rowCount();++i)table->setRowHidden(i,!table->item(i,0)->text().contains(q,Qt::CaseInsensitive));selection();});
    connect(copy,&QPushButton::clicked,&dialog,[&]{if(copy->isEnabled()&&!observedLiteral.isEmpty())QApplication::clipboard()->setText(observedLiteral);});
    connect(value,&QLineEdit::textChanged,&dialog,[&](const QString&v){if(!refreshing&&value->isEnabled())draftStatus->setText(v==observedLiteral?tr("未保存；直接字面值未改变。"):tr("仅修改本次内存草稿；取消即丢弃。没有保存或试跑。"));});
    connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);
    selection();dialog.exec();
}
void MainWindow::showRemoteConfig(const gitdock::v1::RemoteConfigOverview &config){
    QDialog dialog(this);dialog.setWindowTitle(tr("本地远端配置（脱敏）"));dialog.resize(870,490);auto *layout=column(&dialog);
    if(remoteReviewTab_)layout->addWidget(label(remoteReviewTab_==3?tr("选择远端 · 推送前安全复核"):remoteReviewTab_==2?tr("选择远端 · 拉取前安全复核"):tr("选择远端 · 抓取前安全复核"),"title"));
    layout->addWidget(label(tr("仅直接配置记录，不连接服务器，不显示 URL、凭据、重写规则或 refspec 内容。include %1 条；URL 重写规则：%2。未配置独立推送地址时不推断实际推送 URL。")
        .arg(config.include_count()).arg(config.rewrite_rules_present()?tr("存在"):tr("未在直接配置中发现"))));
    auto *table=new QTableWidget(config.remotes_size(),5);table->setAccessibleName(tr("远端配置元数据"));layout->addWidget(table);
    table->setHorizontalHeaderLabels({tr("远端"),tr("抓取 URL 数/类型"),tr("独立推送 URL 数/类型"),tr("fetch 规则数"),tr("push 规则数")});
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);
    int i=0;
    for(const auto &r:config.remotes()){
        QStringList fetch,push;for(const auto &kind:r.fetch_transports())fetch.append(qs(kind));for(const auto &kind:r.push_transports())push.append(qs(kind));
        table->setItem(i,0,new QTableWidgetItem(qs(r.display_name())));
        table->setItem(i,1,new QTableWidgetItem(tr("%1 / %2").arg(r.fetch_url_count()).arg(fetch.join(", "))));
        table->setItem(i,2,new QTableWidgetItem(tr("%1 / %2").arg(r.push_url_count()).arg(push.join(", "))));
        table->setItem(i,3,new QTableWidgetItem(QString::number(r.fetch_refspec_count())));
        table->setItem(i,4,new QTableWidgetItem(QString::number(r.push_refspec_count())));++i;
    }
    if(!config.remotes_size())layout->addWidget(label(tr("没有直接配置的远端。")));
    table->setSelectionMode(QAbstractItemView::SingleSelection);table->setSelectionBehavior(QAbstractItemView::SelectRows);
    auto *review=button(tr("核对选中远端"));review->setEnabled(false);auto *auth=button(tr("所选远端认证复核"));auth->setObjectName("selectedRemoteAuth");auth->setEnabled(false);
    auto *close=button(tr("关闭"));layout->addWidget(review);layout->addWidget(auth);layout->addWidget(close);
    auto name=[&]{const int r=table->currentRow();return r>=0&&r<config.remotes_size()?qs(config.remotes(r).display_name()):QString();};
    auto eligible=[&]{const auto n=name();return QRegularExpression(QStringLiteral("^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$")).match(n).hasMatch()&&!n.contains("..")&&!n.endsWith('.')&&!n.endsWith(".lock");};
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&]{review->setEnabled(eligible());auth->setEnabled(eligible());});
    bool requested=false,authRequested=false;
    connect(review,&QPushButton::clicked,&dialog,[&]{if(eligible()){requested=true;dialog.accept();}});
    connect(auth,&QPushButton::clicked,&dialog,[&]{if(eligible()){authRequested=true;dialog.accept();}});
    connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    const auto gen=generation_;dialog.exec();
    if(authRequested&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==config.tree_id()&&pages_->currentWidget()==historyPage_&&eligible()){
        openSelectedAuth(utf8(name()),config.tree_id(),remoteReviewTab_==3?gitdock::v1::SELECTED_AUTH_DIRECTION_PUSH:gitdock::v1::SELECTED_AUTH_DIRECTION_FETCH);
    }
    if(requested&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==config.tree_id()&&pages_->currentWidget()==historyPage_&&eligible()){
        gitdock::v1::Request r;auto *q=r.mutable_remote_review();q->set_tree_id(config.tree_id());q->set_remote_name(utf8(name()));queue({Kind::RemoteReview,std::move(r)});
    }
}

void MainWindow::inspectPatchRange(){
    if(!hasRepo_||active_||detailOid_.isEmpty()||pages_->currentWidget()!=historyPage_)return;
    const auto tree=repo_.tree_id();const auto selected=detailOid_;bool ok=false;
    const auto input=QInputDialog::getMultiLineText(this,tr("两轮补丁范围比较"),
        tr("依次输入四个完整提交 ID，每行一个：旧基准、旧末端、新基准、新末端。\n基准不包含在结果中；沿第一父提交，每轮最多 8 条。"),{},&ok);
    if(!ok||!hasRepo_||active_||repo_.tree_id()!=tree||detailOid_!=selected||pages_->currentWidget()!=historyPage_)return;
    const auto lines=input.trimmed().split('\n');const auto len=repo_.object_format()=="sha256"?64u:40u;
    if(lines.size()!=4){setStatus(tr("请输入四行提交 ID。"));return;}
    for(const auto &line:lines){const auto id=utf8(line.trimmed());if(id.size()!=len||id.find_first_not_of("0123456789abcdef")!=std::string::npos){
        setStatus(tr("请输入完整的小写十六进制提交 ID。"));return;}}
    gitdock::v1::Request r;auto *q=r.mutable_patch_range();q->set_tree_id(tree);
    q->set_left_base(utf8(lines[0].trimmed()));q->set_left_tip(utf8(lines[1].trimmed()));
    q->set_right_base(utf8(lines[2].trimmed()));q->set_right_tip(utf8(lines[3].trimmed()));
    queue({Kind::PatchRange,std::move(r)});
}
void MainWindow::presentPatchRange(const gitdock::v1::PatchRangeComparison &result){
    const auto &q=result.query();const auto len=repo_.object_format()=="sha256"?64u:40u;
    auto valid=[&](const auto &entries,const std::string &base,const std::string &tip){
        if(entries.size()>8)return false;auto parent=base;
        for(const auto &p:entries){if(p.tree_id()!=q.tree_id()||p.parent_oid()!=parent||p.oid().size()!=len||p.stable_id().size()!=len||
            p.oid().find_first_not_of("0123456789abcdef")!=std::string::npos||p.stable_id().find_first_not_of("0123456789abcdef")!=std::string::npos)return false;
            parent=p.oid();}return parent==tip;};
    if(!valid(result.left(),q.left_base(),q.left_tip())||!valid(result.right(),q.right_base(),q.right_tip())){
        offline(tr("补丁范围结果不一致，请刷新仓库。"));return;}
    QSet<int> seenLeft,seenRight;for(const auto &v:result.pairs()){
        auto side=[](uint32_t i,const std::string&id,const auto &rows,QSet<int>&seen){if(!i)return id.empty();if(i>static_cast<uint32_t>(rows.size())||seen.contains(i)||rows.Get(i-1).oid()!=id)return false;seen.insert(i);return true;};
        if(!side(v.left_index(),v.left_oid(),result.left(),seenLeft)||!side(v.right_index(),v.right_oid(),result.right(),seenRight)||v.difference_size()>160||
            ((v.relation()=="="||v.relation()=="!")?(!v.left_index()||!v.right_index()):v.relation()=="<"?(!v.left_index()||v.right_index()):v.relation()==">"?(v.left_index()||!v.right_index()):true)){
            offline(tr("两轮提交配对不一致"));return;}
    }
    if(seenLeft.size()!=result.left_size()||seenRight.size()!=result.right_size()){offline(tr("两轮提交配对不完整"));return;}
    QDialog dialog(this);dialog.setWindowTitle(tr("两轮补丁范围结果"));dialog.resize(1300,700);auto *layout=column(&dialog,16);
    layout->addWidget(label(tr("两轮提交对比 · Git range-diff"),"title"));
    auto *scope=label(tr("第一轮：%1 → %2\n第二轮：%3 → %4\n固定第一父范围（不含基准）：第一轮 %5 条 · 第二轮 %6 条。仅作评审参考。")
        .arg(qs(q.left_base()),qs(q.left_tip()),qs(q.right_base()),qs(q.right_tip())).arg(result.left_size()).arg(result.right_size()),"patchRangeFixedScope");scope->setTextFormat(Qt::PlainText);layout->addWidget(scope);
    layout->addWidget(label(tr("< 旧轮移除，> 新轮新增，! 补丁或元数据变化，= 无变化。未匹配项不按相邻行强配。"),"info"));
    auto *filter=new QCheckBox(tr("隐藏未匹配的提交"),&dialog);filter->setObjectName("patchRangeHideUnpaired");layout->addWidget(filter);
    auto *table=new QTableWidget(result.pairs_size(),4,&dialog);table->setObjectName("patchRangePairs");table->setHorizontalHeaderLabels({tr("提交主题"),tr("第一轮"),tr("第二轮"),tr("关系")});
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);reviewPathTable(table);table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);table->setColumnWidth(1,280);table->setColumnWidth(2,280);table->setColumnWidth(3,80);
    for(int i=0;i<result.pairs_size();++i){const auto &v=result.pairs(i);QStringList values={qs(v.subject()),v.left_index()?tr("%1 · %2").arg(v.left_index()).arg(qs(v.left_oid())):tr("未提交"),v.right_index()?tr("%1 · %2").arg(v.right_index()).arg(qs(v.right_oid())):tr("未提交"),qs(v.relation())};for(int col=0;col<values.size();++col){auto *item=new QTableWidgetItem(values[col]);item->setToolTip(values[col]);if(col==3){item->setTextAlignment(Qt::AlignCenter);item->setBackground(QColor(v.relation()=="!"?"#fff1d6":v.relation()=="<"?"#fce7e7":v.relation()==">"?"#e5f5e9":"#edf3ff"));}table->setItem(i,col,item);}}
    connect(filter,&QCheckBox::toggled,&dialog,[&](bool only){table->clearSelection();for(int i=0;i<result.pairs_size();++i)table->setRowHidden(i,only&&(!result.pairs(i).left_index()||!result.pairs(i).right_index()));});
    auto *selected=label(tr("尚未选择配对"),"patchRangeSelectedPair");selected->setTextFormat(Qt::PlainText);layout->addWidget(table,1);layout->addWidget(selected);auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);auto *expand=buttons->addButton(tr("展开内容变化"),QDialogButtonBox::ActionRole);expand->setObjectName("patchRangeExpand");expand->setProperty("primary",true);expand->setEnabled(false);buttons->button(QDialogButtonBox::Close)->setText(tr("关闭"));
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&]{const int row=table->currentRow();const bool visible=row>=0&&row<result.pairs_size()&&!table->isRowHidden(row)&&!table->selectedItems().isEmpty();expand->setEnabled(visible&&result.pairs(row).relation()=="!");selected->setText(visible?tr("所选配对：%1\n第一轮：%2\n第二轮：%3").arg(qs(result.pairs(row).relation()),qs(result.pairs(row).left_oid()),qs(result.pairs(row).right_oid())):tr("尚未选择配对"));});
    connect(expand,&QPushButton::clicked,&dialog,[&]{if(!expand->isEnabled())return;const auto &v=result.pairs(table->currentRow());QDialog diff(&dialog);diff.resize(1000,600);diff.setWindowTitle(tr("两侧补丁之间的差异"));auto *l=column(&diff);l->addWidget(label(tr("第一轮 %1\n第二轮 %2").arg(qs(v.left_oid()),qs(v.right_oid()))));QStringList lines;for(const auto &line:v.difference())lines<<qs(line);if(v.truncated())lines<<tr("[结果超出显示上限，已截断]");auto *text=new QTextEdit(&diff);text->setReadOnly(true);text->setPlainText(lines.join('\n'));l->addWidget(text);auto *b=new QDialogButtonBox(QDialogButtonBox::Close,&diff);connect(b,&QDialogButtonBox::rejected,&diff,&QDialog::reject);l->addWidget(b);diff.exec();});
    connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);dialog.exec();
}

#include "FixedGraph.inc"

#include "LastModified.inc"
#include "Maintenance.inc"

#include "CherryReview.inc"

#include "MergePolicy.inc"
#include "MergeStrategy.inc"
#include "BranchProtection.inc"
#include "ResetRehearsal.inc"
#include "OrdinaryBranch.inc"
#include "OrdinaryNote.inc"
#include "OrdinaryAnnotatedTag.inc"
#include "OrdinaryHistoricalBranch.inc"
#include "OrdinaryRename.inc"
#include "OrdinaryDelete.inc"
#include "OrdinaryDetached.inc"
#include "OrdinarySameTipSwitch.inc"
#include "OrdinaryTagDetach.inc"
#include "MaintenanceExport.inc"

void MainWindow::showEnrollmentPreflight(const gitdock::v1::EnrollmentPreflight &v){
    QString report=v.structural_candidate()?tr("结构预观察一致（不是登记成功）"):tr("当前仓库未满足初始结构要求");
    report+=tr("\n写入授权：未授予\n对象格式：%1\nHEAD 状态：%2\n已观察元数据项：%3")
        .arg(qs(v.object_format()),qs(v.head_kind())).arg(v.metadata_entries());
    const QHash<QString,QString> reasons{{"unsupported_repository_topology",tr("不支持裸仓库、浅克隆、链接工作树或进行中的操作")},
        {"detached_head",tr("分离 HEAD")},{"unsupported_platform",tr("未完成当前平台物理身份核验")},
        {"mount_identity_unverified",tr("无法核验挂载设备身份")},{"metadata_unverified",tr("元数据无法安全读取")},
        {"metadata_changed",tr("元数据已变化，请重新打开")},{"linked_or_foreign_metadata",tr("链接、多重硬链接、异主或可被其他用户修改的元数据")},
        {"observation_budget_exceeded",tr("超过预检读取预算")},{"external_lock_present",tr("检测到外部锁；不会删除")},
        {"unsupported_index_or_object_store",tr("索引或对象存储特性不支持")},{"unsupported_metadata_feature",tr("存在尚未支持的仓库特性")},
        {"hooks_present",tr("存在钩子；不会执行或移除")},{"unsupported_head_name",tr("分支名称超出初始支持范围")},
        {"unsupported_local_configuration",tr("本地配置超出初始最小支持范围")}};
    for(const auto &b:v.blockers())report+="\n• "+reasons.value(qs(b),tr("存在尚未核验的结构条件"));
    report+=tr("\n\n后续仍需：安装 attestation、持久登记、完整索引/对象/工作区备份、独立恢复、外部并发及原子 CAS、耐久回执和读回、平台安全评审。\n本次没有执行 Git 写命令、登记、创建锁或修改仓库，不可作为未来操作许可。");
    QMessageBox::information(this,tr("现有仓库写入登记预检（只读）"),report);
}

#include "IndexModeReview.inc"
#include "IndexBlockerReview.inc"
#include "ObjectQueryPage.inc"
#include "CommitSignatureWorkbench.inc"
#include "IdentityVariablePage.inc"
#include "ReferenceWorkbench.inc"
#include "SymbolicWorkbench.inc"
#include "ReplacementPage.inc"
#include "RemoteConfigPage.inc"
#include "FetchReviewPage.inc"
#include <QStandardItemModel>
#include "PullReviewPage.inc"
#include "LiveRefsPage.inc"
#include "RefUpdateWorkbench.inc"
#include "RevisionRangeWorkbench.inc"
#include "RevisionResolveWorkbench.inc"
#include "RevisionFormatWorkbench.inc"
#include "UrlWorkbench.inc"
#include "DaemonWorkbench.inc"
#include "GitkWorkbench.inc"
#include "ArchWorkbench.inc"
#include "CheckoutStateWorkbench.inc"
#include "ScriptLocaleWorkbench.inc"
#include "PassiveComponentWorkbench.inc"
#include "InitCompatWorkbench.inc"
#include "BisectWorkbench.inc"
#include "PatchStableWorkbench.inc"
#include "PatchFileCompareWorkbench.inc"
#include "HookReviewWorkbench.inc"
#include "MailmapWorkbench.inc"
#include "RegisteredWorktreeWorkbench.inc"
#include "GraphVerifyWorkbench.inc"
#include "MidxVerifyWorkbench.inc"
#include "WriteOccupancyWorkbench.inc"
#include "ArchiveSourceWorkbench.inc"
#include "SubmoduleComponentWorkbench.inc"
#include "FixedTreeWorkbench.inc"
#include "StripspaceWorkbench.inc"
#include "TrailerWorkbench.inc"
#include "ExtractWorkbench.inc"
#include "IndexExportWorkbench.inc"
#include "LegacyHttpPushWorkbench.inc"
#include "LegacyHttpFetchWorkbench.inc"
#include "HttpsRemoteWorkbench.inc"
#include "FtpsRemoteWorkbench.inc"
#include "MaintenanceWorkbench.inc"
#include "IntegrityWorkbench.inc"
#include "IntegrityReportRetention.inc"
#include "PackIndexWorkbench.inc"
#include "ReportWorkbench.inc"
#include "AttributesPage.inc"
#include "WebWorkbench.inc"
#include "CvsWorkbench.inc"
#include "LocalPreviewWorkbench.inc"
#include "RewriteWorkbench.inc"
#include "HistoryComparisonPage.inc"
#include "VersionWorkbench.inc"
#include "ContributorWorkbench.inc"
#include "TreeCompareWorkbench.inc"
#include "LineAttributionPage.inc"
#include "FetchDiagnosticPage.inc"
#include "PushDiagnosticPage.inc"
#include "AuthDiagnosticPage.inc"
#include "RevisionQueryInput.inc"
#include "BranchManagementPage.inc"
#include "ReferenceLookupReview.inc"
#include "ColumnReview.inc"
#include "ArchiveOriginReview.inc"
#include "IdentityVariableReview.inc"
#include "PatchMail.inc"
#include "MailParseWorkbench.inc"
#include "StoragePack.inc"
#include "StoragePackPage.inc"

#include "StorageDiagnostics.inc"

#include "StorageStream.inc"

#include "MigrationPreflight.inc"
#include "CvsExportWorkbench.inc"
#include "StreamTargetWorkbench.inc"
#include "MissingObjectsWorkbench.inc"
#include "TagManagementWorkbench.inc"
#include "LfsPointerWorkbench.inc"
#include "LiveIgnoreWorkbench.inc"
namespace {
// Diagnostic page identities from V3, in source order. These strings label
// controls/relationships; their values are never passed to a command runner.
const QStringList &componentTitles(){
    static const QStringList titles={QStringLiteral("初始化兼容入口"),QStringLiteral("对象校验兼容"),QStringLiteral("旧版行追溯"),
        QStringLiteral("暂存兼容入口"),QStringLiteral("文件监视服务"),QStringLiteral("并行检出任务"),QStringLiteral("归档写入任务"),
        QStringLiteral("子模块处理任务"),QStringLiteral("内存缓存进程"),QStringLiteral("图形认证提示"),QStringLiteral("图形确认提示"),
        QStringLiteral("脚本语言环境"),QStringLiteral("消息变量替换"),QStringLiteral("脚本环境初始化")};return titles;
}
const QStringList &componentNames(){
    static const QStringList names={"init-db","fsck-objects","pickaxe","stage","fsmonitor--daemon","checkout--worker","upload-archive--writer",
        "submodule--helper","credential-cache--daemon","gui--askpass","gui--askyesno","sh-i18n","sh-i18n--envsubst","sh-setup"};return names;
}
}
MainWindow::LegacyLineDiagnosticSelection MainWindow::currentLegacyLineDiagnosticSelection()const{
    LegacyLineDiagnosticSelection selection;selection.page=pages_->currentWidget();selection.epoch=legacyLineDiagnosticEpoch_;
    if(hasRepo_&&selection.page.data()==historyPage_&&queryPageOid(utf8(detailOid_),repo_.object_format())){
        selection.commit=detailOid_;
        const auto rows=files_->selectionModel()->selectedRows(0);const int row=files_->currentRow();
        if(rows.size()==1&&rows.front().row()==row&&row>=0&&files_->item(row,0))selection.path=files_->item(row,0)->data(Qt::UserRole).toByteArray();
    }
    return selection;
}
bool MainWindow::legacyLineDiagnosticSelectionCurrent(const LegacyLineDiagnosticSelection &old)const{
    const auto now=currentLegacyLineDiagnosticSelection();
    return old.page&&old.page.data()==now.page.data()&&old.epoch==now.epoch&&old.commit==now.commit&&old.path==now.path;
}
void MainWindow::chooseInternalComponent(){
    if(active_)return;
    if(!handshaken_){setStatus(tr("Git 能力尚未检测，请等待核心握手。"));return;}
    const auto tree=hasRepo_?repo_.tree_id():std::string();auto *page=pages_->currentWidget();const auto generation=generation_;const auto legacySelection=currentLegacyLineDiagnosticSelection();
    QDialog dlg(this);dlg.setWindowTitle(tr("兼容与内部组件"));dlg.resize(660,560);auto *l=column(&dlg);
    l->addWidget(label(tr("仅查看受支持名称、调用关系与已有观察。不启动内部助手、读取凭据、运行脚本、清理或远程写入。")));
    auto *list=new QListWidget;list->setObjectName("internalComponentList");l->addWidget(list);
    for(int i=0;i<componentTitles().size();++i)list->addItem(QStringLiteral("GD-%1  %2  ·  %3").arg(188+i).arg(componentTitles()[i],componentNames()[i]));
    list->setCurrentRow(0);
    auto *message=new QTextEdit;message->setObjectName("componentMessageTemplate");message->setPlainText(tr("已选择分支 ${branch}"));message->setVisible(false);l->addWidget(message);
    connect(list,&QListWidget::currentRowChanged,message,[message](int row){message->setVisible(row==12);});
    auto *view=button(tr("查看诊断"));view->setObjectName("componentDiagnosticRun");l->addWidget(view);connect(view,&QPushButton::clicked,&dlg,&QDialog::accept);
    auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&dlg,&QDialog::reject);cancel->setFocus();
    if(dlg.exec()!=QDialog::Accepted||active_||generation_!=generation||pages_->currentWidget()!=page||tree!=(hasRepo_?repo_.tree_id():std::string())||list->currentRow()<0)return;
    if(188+list->currentRow()==199){
        // The same actual workbench is used from the component chooser.
        // Opening the page is passive; an explicit read is required.
        if(!hasRepo_||!handshaken_||!core_.ready()||pending_){setStatus(tr("请先打开并核对可信仓库；Git 脚本语言、编码、翻译资源和运行状态未知。"));return;}
        openScriptLocaleWorkbench();return;
    }
    gitdock::v1::Request r;auto *q=r.mutable_component_diagnostic();q->set_screen(188+list->currentRow());q->set_tree_id(tree);
    if(q->screen()==200)q->set_message_template(utf8(message->toPlainText()));
    Job job{Kind::ComponentDiagnostic,std::move(r)};
    if(job.request.component_diagnostic().screen()==190){
        if(!legacyLineDiagnosticSelectionCurrent(legacySelection)){setStatus(tr("旧版行追溯的选择已变化；请重新选择。"));return;}
        job.legacyLineDiagnosticSelection=legacySelection;
    }
    componentSourcePage_=page;queue(std::move(job));
}

void MainWindow::showInternalComponent(const gitdock::v1::ComponentDiagnosticResult &v,const Job &origin){
    if(v.screen()<188||v.screen()>201)return;const int i=int(v.screen())-188;
    // A legacy in-flight reply does not supply a locale workbench receipt.
    // Navigate to the same read-only page, requiring a fresh explicit read.
    if(v.screen()==199&&hasRepo_&&v.context_verified()&&v.tree_id()==repo_.tree_id()&&handshaken_&&core_.ready()&&!active_&&!pending_){
        if(pages_->currentWidget()==scriptLocalePage_){invalidateScriptLocaleWorkbench();updateScriptLocaleWorkbench();}
        else openScriptLocaleWorkbench();
        return;
    }
    const bool repo=hasRepo_&&v.context_verified();const auto tree=v.tree_id();auto *page=pages_->currentWidget();const auto generation=generation_;
    QDialog dlg(this);dlg.setWindowTitle(componentTitles()[i]);if(v.screen()==197){dlg.setObjectName("componentAskpassDiagnostic");dlg.setProperty("componentDiagnosticTree",qs(v.tree_id()));}else if(v.screen()==190){dlg.setObjectName("componentLegacyLineDiagnostic");}dlg.resize(1040,610);auto *layout=column(&dlg);
    layout->addWidget(label(QStringLiteral("GD-%1  %2  ·  %3").arg(v.screen()).arg(componentTitles()[i],componentNames()[i])));
    auto *panes=new QSplitter(Qt::Horizontal);layout->addWidget(panes,1);
    auto *table=new QTableWidget;table->setObjectName("componentObservations");table->setColumnCount(3);
    table->setHorizontalHeaderLabels({tr("检测项"),tr("观察/记录"),tr("结果")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);table->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);panes->addWidget(table);
    auto *right=new QWidget;auto *context=column(right);panes->addWidget(right);panes->setSizes({640,350});
    auto row=[&](QString name,QString value,QString status){int n=table->rowCount();table->insertRow(n);for(int j=0;j<3;j++)table->setItem(n,j,new QTableWidgetItem(QStringList{name,value,status}[j]));};
    const QString unknown=tr("当前没有父任务调用记录");
    const auto catalog=v.catalog_state()=="builtin_listed"?tr("原生内建目录已列出"):v.catalog_state()=="catalog_listed"?tr("命令目录已列出"):v.catalog_state()=="probe_failed"?tr("能力检测失败"):tr("目录未列出（不代表不存在）");
    row(tr("组件目录"),componentNames()[i],catalog);
    context->addWidget(label(tr("调用信息 / 环境"),"section"));
    context->addWidget(label(repo?tr("已核对路径：%1\n对象格式：%2").arg(visiblePath(qs(repo_.root())),qs(repo_.object_format())):tr("尚无可验证的仓库上下文")));
    context->addWidget(label(tr("只读组件关系，不单独启动内部助手。")));
    QString actionText;bool enabled=false;int action=0;
    auto localSetting=[&]{
        const QString s=qs(v.config_state());
        if(s=="local_enabled")return tr("直接仓库配置启用");
        if(s=="local_disabled")return tr("直接仓库配置禁用");
        if(s=="local_missing")return tr("直接仓库配置无此项");
        if(s=="local_multiple")return tr("多个直接配置项（有效值未知）");
        if(s=="local_custom_hidden")return tr("其他配置（原值隐藏）");
        if(s=="effective_unobserved")return tr("含外部配置线索（不读取，实际值未知）");
        if(s=="unavailable")return tr("直接配置不可核对");
        if(s=="local_cache_timeout"||s=="local_cache_default")return tr("直接仓库 cache 帮手配置");
        return tr("未观察");
    };
    QByteArray path;QString selectedOid;std::optional<ComponentCacheReturn> cacheReturn;
    switch(v.screen()){
    case 188:
        row(tr("目标目录"),repo?visiblePath(qs(repo_.root())):tr("无已选目标"),repo?tr("已打开仓库"):tr("未检测"));
        row(tr("初始化"),repo?tr("已有仓库，不允许重复创建"):tr("必须在标准流程明确选择目录"),tr("未运行"));
        actionText=repo?tr("打开现有仓库"):tr("打开初始化页");enabled=repo||(findChild<QPushButton*>("initRepository")!=nullptr);action=1;break;
    case 189:{
        int count=0;if(repo)for(const auto &report:componentIntegrityReports_)if(componentIntegrityReport(report.identity))++count;
        row(tr("最近校验"),count?tr("本次打开期间保留 %1 份已核验报告").arg(count):unknown,count?tr("历史观察"):tr("待运行"));row(tr("对象清理"),tr("不会触发"),tr("禁止"));
        actionText=count?tr("选择已有完整报告"):tr("查看完整性待运行视图");enabled=true;action=2;break;}
    case 190:
        if(repo&&origin.legacyLineDiagnosticSelection&&legacyLineDiagnosticSelectionCurrent(*origin.legacyLineDiagnosticSelection)){
            path=origin.legacyLineDiagnosticSelection->path;selectedOid=origin.legacyLineDiagnosticSelection->commit;
        }
        row(tr("检查文件"),path.isEmpty()?tr("无已选文件"):visiblePath(QString::fromUtf8(path)),path.isEmpty()?tr("待选择"):tr("已选"));
        row(tr("修订"),selectedOid.isEmpty()?tr("无已选修订"):selectedOid,tr("只读"));
        row(tr("意图"),tr("逐行归属不同于历史内容增减搜索"),tr("需要明确选择"));
        actionText=tr("打开逐行追溯");enabled=repo&&!repo_.shallow()&&!selectedOid.isEmpty()&&!path.isEmpty();action=3;break;
    case 191:
        if(repo&&page==workspacePage_&&stagedFiles_->currentRow()>=0&&stagedFiles_->item(stagedFiles_->currentRow(),0))path=stagedFiles_->item(stagedFiles_->currentRow(),0)->data(Qt::UserRole).toByteArray();
        row(tr("暂存文件"),path.isEmpty()?tr("无已选文件"):visiblePath(QString::fromUtf8(path)),tr("须重读差异"));
        row(tr("索引"),tr("不会因跳转而改变"),tr("只读"));actionText=tr("选择差异块");enabled=repo&&!repo_.bare();action=4;break;
    case 192:
        row(tr("启用设置"),localSetting(),tr("非有效状态"));row(tr("守护进程"),tr("未启动也未检查现有进程"),tr("未知"));
        row(tr("常规扫描"),tr("返回工作区可读取已授权索引摘要；未读取实时修改"),tr("不代表无修改"));
        actionText=tr("查看工作区状态");enabled=repo&&!repo_.bare();action=5;break;
    case 193:
        row(tr("主任务"),unknown,tr("未检测"));row(tr("工作单元"),tr("无已采集的失败路径或进度"),tr("未知"));
        row(tr("已打开 HEAD"),repo?qs(repo_.head_oid()):tr("未观察"),tr("上次打开"));actionText=tr("查看当前检出状态（非任务回执）");enabled=repo&&!repo_.bare()&&!repo_.head_oid().empty();action=11;break;
    case 194:
        row(tr("归档会话"),unknown,tr("未知"));row(tr("格式及写入大小"),tr("无已验证会话记录"),tr("未知"));
        row(tr("原始二进制流"),tr("不读取、不加入日志"),tr("禁止"));actionText=tr("查看归档会话");enabled=false;break;
    case 195:
        row(tr("子任务"),unknown,tr("未知"));row(tr("父仓库 HEAD"),repo?qs(repo_.head_oid()):tr("无父仓库"),tr("固定 HEAD"));
        if(repo&&componentModules_&&componentModules_->tree_id()==tree&&componentModules_->oid()==repo_.head_oid()&&!componentModulePath_.isEmpty()){
            for(const auto &e:componentModules_->entries())if(QByteArray::fromStdString(e.path_key())==componentModulePath_){path=componentModulePath_;row(tr("已选模块"),qs(e.display_path()),qs(e.recorded_oid()));break;}
        }
        actionText=path.isEmpty()?tr("打开子模块管理"):tr("返回选定模块");enabled=repo&&!repo_.head_oid().empty();action=6;break;
    case 196:
        row(tr("配置层级"),localSetting(),tr("直接仓库，其他层级未读"));
        row(tr("配置时长"),v.cache_timeout_known()?tr("%1 秒").arg(v.cache_timeout_seconds()):tr("未确认"),v.cache_timeout_known()?tr("直接配置"):tr("未知"));
        row(tr("进程"),tr("未访问缓存或内容"),tr("未知"));actionText=tr("返回缓存设置");enabled=repo;action=9;
        if(repo&&v.cache_timeout_known()&&origin.request.request_id()==id_&&origin.request.generation()==generation&&
           origin.request.has_component_diagnostic()&&origin.request.component_diagnostic().screen()==196&&
           origin.request.component_diagnostic().tree_id()==tree&&componentSourcePage_==page){
            ComponentCacheReturn ret{repo_,page,origin.request.request_id(),origin.request.generation(),v.cache_timeout_seconds(),v.config_state()};
            if(componentCacheSourceCurrent(ret))cacheReturn=std::move(ret);
        }
        break;
    case 197:
        row(tr("认证请求"),unknown,tr("未检测"));row(tr("请求主机及输入"),tr("未读取，凭据不显示、不保存"),tr("隐藏"));
        row(tr("请求取消 / 过期"),tr("无活动父请求；未发送答复，也没有可取消的认证等待"),tr("未知"));
        actionText=tr("查看认证设置");enabled=repo;action=10;break;
    case 198:
        row(tr("确认请求"),unknown,tr("未检测"));row(tr("待确认动作"),tr("没有活动父请求，不会发出答复"),tr("未授权"));
        actionText=tr("查看发起工具");enabled=false;break;
    case 199:
        // Legacy/no-context observation only. No script was executed and
        // no translation fallback or encoding was observed.
        row(tr("系统语言"),boundedLocaleName(QLocale::system().name()),tr("Qt 系统报告"));
        row(tr("Qt 格式语言"),boundedLocaleName(QLocale().name()),tr("应用当前环境（非脚本语言）"));
        row(tr("Git 脚本语言／编码／翻译资源"),tr("未采集；未载入仓库翻译资源，也没有执行内部助手"),tr("未知"));
        row(tr("脚本消息回退／运行状态"),tr("没有已验证脚本消息或父任务记录"),tr("未知"));
        actionText=tr("查看环境信息");enabled=true;action=7;break;
    case 200:{
        row(tr("允许字段"),tr("branch"),tr("固定允许列表"));
        row(tr("已观察分支"),v.display_branch().empty()?tr("未选择或已隐藏"):qs(v.display_branch()),tr("打开时上下文"));
        row(tr("未识别变量"),v.missing_placeholder()?tr("保留占位符，不读取环境值"):tr("无未识别字段"),tr("纯文本"));
        auto *preview=new QTextEdit;preview->setObjectName("componentMessagePreview");preview->setReadOnly(true);preview->setPlainText(qs(v.message_preview()));context->addWidget(preview);
        actionText=tr("查看语言设置");enabled=true;action=7;break;}
    case 201:
        row(tr("仓库根目录"),repo?visiblePath(qs(repo_.root())):tr("无上下文"),repo?tr("路径已核对"):tr("未检测"));
        row(tr("公共目录"),repo?visiblePath(qs(repo_.common_dir())):tr("无上下文"),repo?tr("路径已核对"):tr("未检测"));
        row(tr("脚本执行"),tr("从未启动内部脚本"),tr("禁止"));
        actionText=tr("返回仓库结构");enabled=repo;action=8;break;
    }
    context->addStretch(1);layout->addWidget(label(tr("命令关系仅供说明：%1。诊断不是业务任务，不创建执行记录。").arg(componentNames()[i])));
    auto *buttons=new QDialogButtonBox;auto *go=buttons->addButton(actionText,QDialogButtonBox::AcceptRole);go->setObjectName("componentPrimary");go->setEnabled(enabled);
    auto *logs=buttons->addButton(tr("操作日志（查询记录）"),QDialogButtonBox::ActionRole);logs->setObjectName("componentDiagnosticLog");
    // A parent operation log cannot be invented from a component catalog.
    // Integrator may attach the genuine GD231 entry using its verified name.
    auto *ledger=findChild<QPushButton*>("taskAuditButton");logs->setEnabled(ledger!=nullptr);
    // GD190 must retain its own actual capability observation, not open a
    // generic task list or invent an upper blame/helper execution record.
    auto legacyCurrent=[this,&origin,tree,generation,page]{return origin.legacyLineDiagnosticSelection&&origin.request.generation()==generation&&legacyLineDiagnosticSelectionCurrent(*origin.legacyLineDiagnosticSelection)&&hasRepo_&&core_.ready()&&!active_&&!pending_&&generation_==generation&&repo_.tree_id()==tree&&pages_->currentWidget()==page;};
    std::optional<TaskAudit::Record> exactLegacy;
    if(v.screen()==190&&legacyCurrent()){
        auto &audit=core_.taskAudit();int matches=0;
        if(audit.fetchScopeMatches(tree))for(const auto &r:audit.records())if(r.request==origin.request.request_id()&&r.generation==origin.request.generation()&&r.action==gitdock::v1::Request::kComponentDiagnostic&&r.repository==audit.currentRepository()&&r.tree==audit.currentTree()){
            ++matches;if(!r.id.isEmpty()&&r.state==TaskAudit::Completed&&r.finished>=r.started)exactLegacy=r;
        }
        if(matches!=1)exactLegacy.reset();
    }
    const auto exact189=v.screen()==189?exactIntegrityDiagnosticAudit(origin):std::nullopt;
    auto integrityDiagnosticLog=[this,&origin,tree,generation,page,&exact189]()->std::optional<TaskAudit::Record>{
        if(!exact189||!hasRepo_||!core_.ready()||active_||pending_||generation_!=generation||repo_.tree_id()!=tree||pages_->currentWidget()!=page)return {};
        const auto now=exactIntegrityDiagnosticAudit(origin);
        return now&&now->id==exact189->id&&now->repository==exact189->repository&&now->tree==exact189->tree&&now->state==exact189->state&&now->error==exact189->error&&now->started==exact189->started&&now->finished==exact189->finished?now:std::nullopt;
    };
    if(v.screen()==189){
        logs->setEnabled(integrityDiagnosticLog().has_value());
        auto *note=label(tr("仅查看本次真实诊断记录；已选历史报告另有独立关联记录。不会打开其他任务。"));note->setObjectName("componentIntegrityDiagnosticLogStatus");layout->addWidget(note);
        auto *watch=new QTimer(&dlg);watch->setInterval(250);connect(watch,&QTimer::timeout,&dlg,[&]{if(!integrityDiagnosticLog())logs->setEnabled(false);});watch->start();
    }
    auto legacyLog=[this,legacyCurrent,tree,&exactLegacy]()->std::optional<TaskAudit::Record>{
        if(!legacyCurrent()||!exactLegacy)return {};
        const auto &old=*exactLegacy;auto &audit=core_.taskAudit();if(!audit.fetchScopeMatches(tree)||old.repository!=audit.currentRepository()||old.tree!=audit.currentTree())return {};
        int matches=0;std::optional<TaskAudit::Record> found;
        // Count every record for the original request scope, including a
        // competing ID or nonterminal state; matching the stored ID alone
        // cannot establish that the selected task remains unique.
        for(const auto &r:audit.records())if(r.repository==old.repository&&r.tree==old.tree&&r.request==old.request&&r.generation==old.generation&&r.action==old.action){
            ++matches;
            if(r.id==old.id&&r.state==old.state&&r.error==old.error&&r.started==old.started&&r.finished==old.finished)found=r;
        }
        return matches==1?found:std::nullopt;
    };
    if(v.screen()==190){
        logs->setEnabled(legacyLog().has_value());auto *note=label(logs->isEnabled()?tr("仅关联本次只读能力观察；没有已启动的逐行助手或业务任务。"):tr("无当前可核验的关联诊断记录；不会打开其他任务。"));note->setObjectName("componentLegacyLineLogStatus");layout->addWidget(note);
        auto *watch=new QTimer(&dlg);watch->setInterval(100);connect(watch,&QTimer::timeout,&dlg,[legacyCurrent,legacyLog,go,logs,note]{
            if(!legacyCurrent()){go->setEnabled(false);logs->setEnabled(false);note->setText(tr("原选择已失效；请重新选择。"));}
            else if(logs->isEnabled()&&!legacyLog()){logs->setEnabled(false);note->setText(tr("原诊断记录已失效；不会打开其他任务。"));}
        });watch->start();
    }
    int choice=0;connect(logs,&QPushButton::clicked,&dlg,[&]{if((v.screen()==190&&!legacyLog())||(v.screen()==189&&!integrityDiagnosticLog()))return;choice=2;dlg.accept();});
    connect(go,&QPushButton::clicked,&dlg,[&]{choice=1;dlg.accept();});
    if(v.screen()==190){
        auto *search=buttons->addButton(tr("返回历史筛选"),QDialogButtonBox::ActionRole);search->setEnabled(repo);
        connect(search,&QPushButton::clicked,&dlg,[&]{choice=3;dlg.accept();});
    }
    if(v.screen()==188&&repo){auto *workbench=buttons->addButton(tr("完整工作台（重新核对）"),QDialogButtonBox::ActionRole);workbench->setObjectName("componentInitCompatOpen");connect(workbench,&QPushButton::clicked,&dlg,[&]{choice=4;dlg.accept();});}
    auto *close=buttons->addButton(tr("关闭"),QDialogButtonBox::RejectRole);close->setObjectName("componentDiagnosticClose");connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);close->setDefault(true);close->setFocus();layout->addWidget(buttons);
    if(dlg.exec()!=QDialog::Accepted||active_||generation_!=generation||tree!=(hasRepo_?repo_.tree_id():std::string())||pages_->currentWidget()!=page)return;
    if(v.screen()==190&&!legacyCurrent())return;
    if(choice==2&&v.screen()==190){const auto selected=legacyLog();if(selected)core_.taskAudit().showDialog(this,{}, {},&*selected,[legacyLog]{return legacyLog().has_value();});return;}
    if(choice==2&&v.screen()==189){const auto selected=integrityDiagnosticLog();if(selected)core_.taskAudit().showDialog(this,{}, {},&*selected,[integrityDiagnosticLog]{return integrityDiagnosticLog().has_value();});return;}
    if(choice==2&&ledger){ledger->click();return;}
    if(choice==4&&v.screen()==188&&repo){openInitCompatWorkbench();return;}
    if(choice==3&&repo){leavePreview();pages_->setCurrentWidget(historyPage_);search_->setFocus();setStatus(tr("内容增减搜索需在历史筛选中另选条件；未运行作者统计。"));return;}
    if(choice!=1||!enabled)return;
    switch(action){
    case 1:if(repo)showRepositoryOverview();else if(auto *init=findChild<QPushButton*>("initRepository"))init->click();break;
    case 2:{
        if(repo&&std::any_of(componentIntegrityReports_.cbegin(),componentIntegrityReports_.cend(),[this](const auto &r){return componentIntegrityReport(r.identity)!=nullptr;})){showComponentIntegrityReports(tree,page,generation);break;}
        QDialog pending(this);pending.setWindowTitle(tr("仓库完整性 · 待运行"));auto *l=column(&pending);l->addWidget(label(tr("当前未关联历史报告。未执行任何校验，不能判定通过。")));
        auto *back=button(tr("返回"));l->addWidget(back);connect(back,&QPushButton::clicked,&pending,&QDialog::reject);pending.exec();break;}
    case 3:{
        if(detailOid_!=selectedOid||path.isEmpty()||pages_->currentWidget()!=historyPage_)return;
        if(files_->currentRow()<0||!files_->item(files_->currentRow(),0)||files_->item(files_->currentRow(),0)->data(Qt::UserRole).toByteArray()!=path)return;
        gitdock::v1::Request r;auto *q=r.mutable_commit_line_scope();q->set_tree_id(tree);q->set_oid(utf8(selectedOid));q->set_path_key(path.toStdString());
        Job job{Kind::CommitLineScope,std::move(r)};job.legacyLineDiagnosticSelection=origin.legacyLineDiagnosticSelection;queue(std::move(job));break;}
    case 4:
        // Existing staged coordinates are never reused for a write. A fresh
        // preview query validates the selected snapshot; stale results fail.
        if(page==workspacePage_&&!path.isEmpty()&&stagedFiles_->currentRow()>=0&&stagedFiles_->item(stagedFiles_->currentRow(),0)&&stagedFiles_->item(stagedFiles_->currentRow(),0)->data(Qt::UserRole).toByteArray()==path){openStagedPreview();}
        else workspaceNav_->click();break;
    case 5:workspaceNav_->click();setStatus(tr("监视进程状态未知；只读取授权索引摘要，不代表工作树无修改。"));break;
    case 6:
        if(!path.isEmpty()&&componentModules_&&componentModules_->tree_id()==tree&&componentModules_->oid()==repo_.head_oid()&&componentModulePath_==path){
            const auto retained=*componentModules_;showSubmodules(retained,path);
        }else if(path.isEmpty())browseSubmodules();
        break;
    case 7:showEnvironment();break;
    case 8:showRepositoryOverview();break;
    case 10:if(repo)openConnectionSecurityForm(true);break;
    case 11:openCheckoutStateWorkbench();break;
    case 9:{
        if(cacheReturn){openConnectionSecurityForm(false,cacheReturn);break;}
        // No verified bounded single direct cache setting: keep the
        // legacy honest diagnostic only, with no inferred process state.
        QDialog settings(this);settings.setWindowTitle(tr("凭据缓存设置 · 只读"));auto *l=column(&settings);
        auto *scope=label(tr("配置层级：%1；仅直接仓库配置。").arg(localSetting()));scope->setObjectName("componentCacheScope");l->addWidget(scope);
        auto *timeout=label(v.cache_timeout_known()?tr("配置时长：%1 秒").arg(v.cache_timeout_seconds()):tr("配置时长：未知"));timeout->setObjectName("componentCacheTimeout");l->addWidget(timeout);
        auto *status=label(tr("缓存会话状态：未知。未访问进程、凭据或缓存内容；未清除任何缓存。此观察无法绑定为可编辑的单一直接缓存设置。"));status->setObjectName("componentCacheStatus");l->addWidget(status);
        auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&settings,&QDialog::reject);settings.exec();break;}
    }
}
#include "RecoveryLab.inc"
#include "BinaryStageExport.inc"
#include "RebaseCompletion.inc"
#include "RebaseAbort.inc"

bool MainWindow::sparseIndexJob(const Job &job){
    return job.kind==Kind::CollaborationLocal&&job.request.has_collaboration_local()&&job.request.collaboration_local().observe_sparse_index();
}
bool MainWindow::sparseIndexViewOwns(const Job &job) const{
    return sparseIndexJob(job)&&hasRepo_&&pages_->currentWidget()==historyPage_&&job.sparseIndexPresentationEpoch==sparseIndexPresentationEpoch_&&
        job.request.collaboration_local().tree_id()==repo_.tree_id()&&job.request.collaboration_local().revision()==repo_.head_oid();
}
bool MainWindow::sparseIndexStatusOwns(const Job &job) const{
    return job.sparseIndexStatusEpoch==sparseIndexStatusEpoch_&&(status_->text()==tr("正在查询…")||
        status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…"));
}
bool MainWindow::sparseIndexCancelAckMayUpdateStatus(const gitdock::v1::Response &r) const{
    return active_&&sparseIndexJob(*active_)&&cancelSent_&&!pending_&&r.has_cancel()&&r.cancel().accepted()&&
        r.request_id()==id_&&r.request_id()==active_->sparseIndexCancelId&&r.generation()==generation_&&
        r.generation()==active_->sparseIndexCancelGeneration&&r.generation()==active_->request.generation()+1&&
        r.cancel().target_request_id()==active_->request.request_id()&&sparseIndexViewOwns(*active_)&&sparseIndexStatusOwns(*active_);
}
bool MainWindow::sparseIndexResultValid(const gitdock::v1::CollaborationLocalQuery &q,const gitdock::v1::CollaborationLocalResult &v){
    const auto &review=v.sparse_index_review();const auto &id=review.physical_snapshot_id();
    bool valid=q.screen()==55&&q.observe_sparse_index()&&v.has_sparse_index_review()&&v.tree_id()==q.tree_id()&&!v.recursive_local_observed()&&v.screen()==55&&v.status()=="immutable_rule_preview"&&v.resolved_oid()==q.revision()&&!v.truncated()&&v.total()==uint(v.rows_size())&&v.rows_size()<=200&&review.changes_size()<=200&&review.has_selection()&&review.selection().SerializeAsString()==q.SerializeAsString()&&id.size()==64&&id.find_first_not_of("0123456789abcdef")==std::string::npos&&id.find_first_not_of('0')!=std::string::npos;
    QHash<QByteArray,bool> committed;QSet<QByteArray> changed;
    for(const auto &row:v.rows()){
        const QByteArray key(row.path_key().data(),qsizetype(row.path_key().size()));
        valid=valid&&!key.isEmpty()&&!committed.contains(key)&&(row.state()=="included"||row.state()=="excluded_not_deleted");
        committed.insert(key,row.state()=="included");
    }
    for(const auto &row:review.changes()){
        const QByteArray key(row.path_key().data(),qsizetype(row.path_key().size()));
        const bool included=row.membership()==gitdock::v1::SPARSE_INDEX_INCLUDED;
        valid=valid&&!key.isEmpty()&&key.size()<=512&&!changed.contains(key)&&!row.display_path().empty()&&
            (included||row.membership()==gitdock::v1::SPARSE_INDEX_EXCLUDED)&&
            (row.kind()==gitdock::v1::STAGED_ADDED||row.kind()==gitdock::v1::STAGED_MODIFIED||row.kind()==gitdock::v1::STAGED_DELETED)&&
            (row.kind()==gitdock::v1::STAGED_ADDED?!committed.contains(key):committed.contains(key)&&committed.value(key)==included);
        changed.insert(key);
    }
    return valid;
}
void MainWindow::prepareLocalCollaboration(int screen){
    if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);const auto tree=repo_.tree_id();const auto gen=generation_;const auto sparseEpoch=sparseIndexPresentationEpoch_;
    const QStringList titles={tr("子模块更新范围"),tr("稀疏检出"),tr("补全缺失内容"),tr("大文件管理 · LFS")};
    QDialog d(this);d.setWindowTitle(titles[screen-54]);auto *l=column(&d);
    auto *revision=new QLineEdit(detailOid_.isEmpty()?QStringLiteral("HEAD"):detailOid_);revision->setObjectName("collabRevision");l->addWidget(label(tr("固定版本")));l->addWidget(revision);
    auto *path=new QLineEdit;path->setObjectName("collabPath");path->setPlaceholderText(tr("已提交的确切文件或子模块路径"));path->setVisible(screen==54||screen==57);l->addWidget(path);
    auto *rules=new QTextEdit;rules->setObjectName("collabSparseRules");rules->setPlaceholderText(tr("每行一个目录或匹配规则"));rules->setVisible(screen==55);l->addWidget(rules);
    auto *cone=new QCheckBox(tr("目录模式 cone"));cone->setChecked(true);cone->setVisible(screen==55);l->addWidget(cone);
    auto *from=new QLineEdit;from->setObjectName("collabFrom");from->setPlaceholderText(tr("起始修订（可选）"));from->setVisible(screen==56);l->addWidget(from);
    auto *batch=new QSpinBox;batch->setRange(1,100000);batch->setValue(500);batch->setVisible(screen==56);l->addWidget(batch);
    auto *boundary=new QCheckBox(tr("包含边界提交"));boundary->setVisible(screen==56);l->addWidget(boundary);
    auto *init=new QCheckBox(tr("初始化未检出模块（计划，不执行）"));init->setObjectName("collabInitialize");init->setChecked(true);init->setVisible(screen==54);l->addWidget(init);
    auto *recursive=new QCheckBox(tr("递归更新（计划，不执行）"));recursive->setObjectName("collabRecursive");recursive->setChecked(true);recursive->setVisible(screen==54);l->addWidget(recursive);
    auto *observe=new QCheckBox(tr("另行明确检查所选本机嵌入式仓库及一个嵌套模块（只读）"));observe->setObjectName("collabRecursiveLocalObserve");observe->setVisible(screen==54);
#if !defined(Q_OS_LINUX)
    observe->setEnabled(false);
#endif
    l->addWidget(observe);
    auto *sparseObserve=new QCheckBox(tr("另行核对当前 HEAD 相对暂存索引变化（只读，不读取工作文件）"));sparseObserve->setObjectName("collabSparseIndexObserve");sparseObserve->setVisible(screen==55);l->addWidget(sparseObserve);
    const auto openedHead=qs(repo_.head_oid());QString previousRevision;
    const bool fixedHead=openedHead.size()==(repo_.object_format()=="sha256"?64:40)&&!openedHead.contains(QRegularExpression("[^0-9a-f]"))&&openedHead.contains(QRegularExpression("[1-9a-f]"));
    sparseObserve->setEnabled(fixedHead&&!repo_.bare());
    connect(sparseObserve,&QCheckBox::toggled,&d,[&](bool checked){if(checked){previousRevision=revision->text();revision->setText(openedHead);}else revision->setText(previousRevision);revision->setEnabled(!checked);});
    l->addWidget(label(screen==54?tr("默认仅检查提交记录。另选本机观察仅支持 HEAD、直接目录 .git、一个嵌套 gitlink、受限松散对象和原始索引/跟踪文件；权限不足或未知即停止。不跟随 URL、gitfile，不初始化、不更新、不联网。未检查未跟踪内容，不能判断整体干净。"):tr("只检查固定提交内容、已记录指针和本地能力；不读取实时工作树、不更新、不联网。缺失对象仅估算。")));
    auto *run=button(tr("只读检查"));run->setObjectName("collabRun");l->addWidget(run);connect(run,&QPushButton::clicked,&d,&QDialog::accept);auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&d,&QDialog::reject);
    auto refresh=[&]{run->setEnabled(!observe->isChecked()||(revision->text().trimmed()=="HEAD"&&!path->text().isEmpty()));};
    connect(observe,&QCheckBox::toggled,&d,[&](bool enabled){if(enabled){init->setChecked(false);recursive->setChecked(true);}init->setEnabled(!enabled);recursive->setEnabled(!enabled);refresh();});
    connect(path,&QLineEdit::textChanged,&d,[&]{refresh();});connect(revision,&QLineEdit::textChanged,&d,[&]{refresh();});
    if(d.exec()!=QDialog::Accepted||!run->isEnabled()||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_collaboration_local();q->set_tree_id(tree);q->set_screen(screen);q->set_revision(utf8(revision->text().trimmed()));
    if(screen==54||screen==57)q->set_path_key(utf8(path->text()));
    if(screen==54){q->set_initialize(init->isChecked());q->set_recursive(recursive->isChecked());q->set_observe_recursive_local(observe->isChecked());}
    if(screen==55){q->set_cone(cone->isChecked());for(const auto &rule:rules->toPlainText().split('\n',Qt::SkipEmptyParts))q->add_rules(utf8(rule));
        if(sparseObserve->isChecked()){if(!fixedHead||sparseEpoch!=sparseIndexPresentationEpoch_||q->revision()!=repo_.head_oid())return;q->set_observe_sparse_index(true);}}
    if(screen==56){q->set_from_revision(utf8(from->text().trimmed()));q->set_batch_size(batch->value());q->set_boundary(boundary->isChecked());}
    Job job{Kind::CollaborationLocal,std::move(r)};job.sparseIndexPresentationEpoch=sparseEpoch;queue(std::move(job));
}
void MainWindow::showLocalCollaboration(const gitdock::v1::CollaborationLocalResult &v){
    QDialog d(this);d.setWindowTitle(tr("本地协作检查结果"));d.resize(950,570);auto *l=column(&d);
    auto *state=label(tr("固定提交：%1\n状态：%2；数量 %3%4").arg(qs(v.resolved_oid()),qs(v.status())).arg(v.total()).arg(v.truncated()?tr("（仅前200项）"):QString()));state->setObjectName("collabResultStatus");l->addWidget(state);
    const bool local=v.recursive_local_observed();auto *table=new QTableWidget(v.rows_size(),local?6:3);table->setObjectName("collabResultRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setHorizontalHeaderLabels(local?QStringList{tr("精确路径"),tr("父记录对象"),tr("本机观察"),tr("本机 HEAD"),tr("原始索引"),tr("跟踪文件原始字节")}:QStringList{tr("路径"),tr("完整对象标识"),tr("观察状态")});
    for(int i=0;i<v.rows_size();++i){const auto &row=v.rows(i);table->setItem(i,0,new QTableWidgetItem(qs(row.display_path())));table->setItem(i,1,new QTableWidgetItem(qs(row.oid())));
        if(local){const auto state=row.local_observation(),index=row.staged_observation(),work=row.working_observation();
            table->setItem(i,2,new QTableWidgetItem(state=="head_matches_recorded"?tr("HEAD 与父记录一致"):state=="head_differs_recorded"?tr("HEAD 与父记录不同"):tr("不可访问或不支持")));
            table->setItem(i,3,new QTableWidgetItem(row.local_head_oid().empty()?tr("未知"):qs(row.local_head_oid())));
            table->setItem(i,4,new QTableWidgetItem(index=="index_inventory_matches_head"?tr("索引 Stage 0 记录与 HEAD 一致"):index=="index_inventory_differs_head"?tr("索引 Stage 0 记录有改动"):tr("未知")));
            table->setItem(i,5,new QTableWidgetItem(work=="tracked_raw_difference"?tr("跟踪文件原始内容有差异"):work=="tracked_raw_match_cleanliness_unknown"?tr("所测字节匹配，整体干净未知"):tr("未知")));
            for(int col:{1,3})table->item(i,col)->setToolTip(table->item(i,col)->text());
        }else table->setItem(i,2,new QTableWidgetItem(qs(row.state())));}
    table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table);
    if(v.screen()==54){auto *scope=label(local?tr("提交中的模块地址类型：%1（原值隐藏）。本机观察有严格范围，未核验未跟踪/忽略内容、权限未知或不支持的子项；不是整体干净或递归更新成功。不初始化、不更新、不切换、不联网。").arg(qs(v.transport())):tr("提交中的模块地址类型：%1（原值隐藏）；未观察嵌套工作树或脏文件，未执行初始化/递归更新。").arg(qs(v.transport())));scope->setObjectName("collabRecursiveLocalScope");scope->setWordWrap(true);l->addWidget(scope);}
    if(v.screen()==55){
        if(v.has_sparse_index_review()){
            const auto &review=v.sparse_index_review();int excluded=0;
            auto *changes=new QTableWidget(review.changes_size(),3);changes->setObjectName("collabSparseIndexChanges");changes->setEditTriggers(QAbstractItemView::NoEditTriggers);
            changes->setHorizontalHeaderLabels({tr("精确暂存路径"),tr("相对 HEAD 的索引变化"),tr("规则预览与保护")});
            for(int i=0;i<review.changes_size();++i){
                const auto &row=review.changes(i);const bool outside=row.membership()==gitdock::v1::SPARSE_INDEX_EXCLUDED;if(outside)++excluded;
                auto *name=new QTableWidgetItem(qs(row.display_path()));name->setData(Qt::UserRole,QByteArray(row.path_key().data(),qsizetype(row.path_key().size())));name->setToolTip(QStringLiteral("<qt>%1</qt>").arg(name->text().toHtmlEscaped()));changes->setItem(i,0,name);
                changes->setItem(i,1,new QTableWidgetItem(row.kind()==gitdock::v1::STAGED_ADDED?tr("已暂存新增"):row.kind()==gitdock::v1::STAGED_MODIFIED?tr("已暂存修改"):tr("已暂存删除记录")));
                changes->setItem(i,2,new QTableWidgetItem(outside?tr("规则排除：保留暂存例外（不删除、不收起）"):tr("规则包含（未应用）")));
            }
            changes->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);changes->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);changes->horizontalHeader()->setSectionResizeMode(2,QHeaderView::ResizeToContents);l->addWidget(changes);
            auto *scope=label(tr("查询时快照：已核对暂存变化 %1 项，规则排除中的保护例外 %2 项。索引快照：%3。索引变化后请重新检查。不含意向添加；未观察未暂存、未跟踪或工作文件，实际能否移走未知；未应用规则、未删除任何文件。").arg(review.changes_size()).arg(excluded).arg(qs(review.physical_snapshot_id())));scope->setObjectName("collabSparseIndexStatus");scope->setTextFormat(Qt::PlainText);scope->setWordWrap(true);l->addWidget(scope);
        }else l->addWidget(label(tr("排除仅指规则预览，不表示删除或已移出。当前修改、稀疏索引及生产应用未观察。")));
    }
    if(v.screen()==56)l->addWidget(label(v.local_promisor_configured()?tr("直接配置有 promisor；缺失对象只是在本地估算，未发送请求。"):tr("无法确认部分克隆，禁止补全。")));
    if(v.screen()==57){
        const auto attribute=v.committed_filter()=="lfs"?tr("LFS 跟踪规则"):
            v.committed_filter()=="unspecified"?tr("未指定"):v.committed_filter()=="unset"?tr("明确取消"):
            v.committed_filter()=="set"?tr("已设置但不是 LFS 值"):v.committed_filter()=="other_hidden"?tr("其他值（已隐藏）"):tr("未能核对");
        l->addWidget(label(tr("LFS 目录列出：%1\n指针 SHA256：%2\n指针大小：%3\n本地对象：%4（仅大小元数据，不读取负载）。未下载。\n固定提交 filter 属性：%5")
            .arg(!v.lfs_catalog_known()?tr("未能核对（未知）"):v.lfs_catalog_listed()?tr("是"):tr("未列出"),qs(v.pointer_hash())).arg(qulonglong(v.pointer_size())).arg(qs(v.local_object_state())).arg(attribute)));
    }
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::accept);d.exec();
}
void MainWindow::prepareSnapshotExport(bool bundle,const QString &initialRevision){
    if(!hasRepo_||active_||(bundle&&pending_))return;leavePreview();pages_->setCurrentWidget(historyPage_);const auto tree=repo_.tree_id(),repository=repo_.repo_id();const auto gen=generation_;QDialog d(this);
    const auto bundleScopeCurrent=[&]{return hasRepo_&&!active_&&!pending_&&generation_==gen&&repo_.repo_id()==repository&&repo_.tree_id()==tree&&pages_->currentWidget()==historyPage_;};
    d.setWindowTitle(bundle?tr("离线仓库包"):tr("导出版本快照"));d.setObjectName("snapshotExportForm");d.setProperty("snapshotExportTree",qs(tree));if(!bundle)d.resize(850,480);else d.resize(850,500);auto *l=column(&d);
    auto *revision=new QLineEdit(bundle?QStringLiteral("refs/heads/main"):initialRevision.isEmpty()?QStringLiteral("HEAD"):initialRevision);revision->setObjectName("snapshotExportRevision");l->addWidget(revision);
    auto *all=new QCheckBox(tr("所有直接引用"));if(bundle)all->setObjectName("bundleExportAllRefs");all->setVisible(bundle);all->setChecked(bundle);l->addWidget(all);revision->setEnabled(!bundle);connect(all,&QCheckBox::toggled,revision,[revision](bool v){revision->setEnabled(!v);});
    auto *from=new QLineEdit;from->setObjectName("snapshotExportFrom");from->setPlaceholderText(tr("增量前置修订（仅单一完整引用）"));from->setVisible(bundle);from->setEnabled(!bundle);l->addWidget(from);connect(all,&QCheckBox::toggled,from,[from](bool v){from->setEnabled(!v);});
    auto *prefix=new QLineEdit("export/");prefix->setObjectName("snapshotExportPrefix");prefix->setVisible(!bundle);l->addWidget(prefix);
    auto *name=new QLineEdit(bundle?QStringLiteral("export.bundle"):QStringLiteral("export.zip"));name->setObjectName("snapshotExportName");l->addWidget(name);
    // GD058/GD059 destination review never grants publication. The directory
    // is not included in SnapshotExportQuery; output remains private only.
    auto *target=new QLineEdit;target->setObjectName("snapshotExportTargetDirectory");target->setPlaceholderText(tr("可选：已选择的绝对目录（仅查看同名项）"));target->setVisible(true);
    auto *targetCheck=button(tr("检查同名项（只看元数据）"));targetCheck->setObjectName("snapshotExportTargetCheck");targetCheck->setVisible(true);targetCheck->setEnabled(false);
    auto *targetRow=new QHBoxLayout;targetRow->addWidget(target,1);
    QPushButton *bundleChoose=nullptr,*bundlePrivate=nullptr;
    if(bundle){
        bundleChoose=button(tr("另选目录…（只检查）"));bundleChoose->setObjectName("bundleDestinationChoose");targetRow->addWidget(bundleChoose);
    }
    targetRow->addWidget(targetCheck);l->addLayout(targetRow);
    auto *targetStatus=label(tr("未选择目录，不检查外部路径。"),"info");targetStatus->setObjectName("snapshotExportTargetStatus");targetStatus->setTextFormat(Qt::PlainText);targetStatus->setWordWrap(true);targetStatus->setMinimumHeight(targetStatus->fontMetrics().lineSpacing()*3+16);targetStatus->setVisible(true);l->addWidget(targetStatus);
    if(bundle){bundlePrivate=button(tr("清空目录，转为独立私有候选"));bundlePrivate->setObjectName("bundleDestinationPrivateOnly");bundlePrivate->setEnabled(false);l->addWidget(bundlePrivate);}
    auto *confirm=new QCheckBox(tr("确认创建私有临时候选；不写用户路径、不覆盖文件、不包含本地额外文件"));confirm->setObjectName("snapshotExportConfirm");l->addWidget(confirm);
    l->addWidget(label(tr("实际原生 Git 输出，最多 4 MiB，独立回读校验。候选仅保留至关闭仓库。普通安装未开放向用户目录发布。")));
    auto *run=button(tr("创建并校验私有候选"));run->setObjectName("snapshotExportRun");run->setEnabled(false);l->addWidget(run);
    // A selected destination is only a metadata review. It must be cleared
    // before entering the separate private-only operation. In particular an
    // apparent absence is not proof of writability or permission to publish.
    auto update=[&]{const bool privateOnly=target->text().isEmpty(),current=!bundle||bundleScopeCurrent();confirm->setEnabled(current&&privateOnly);run->setEnabled(current&&privateOnly&&confirm->isChecked());targetCheck->setEnabled(current&&!privateOnly);if(bundlePrivate)bundlePrivate->setEnabled(current&&!privateOnly);if(bundleChoose)bundleChoose->setEnabled(current);};
    auto retire=[&]{confirm->setChecked(false);targetStatus->setText(target->text().isEmpty()?tr("未选择目录，不检查外部路径。"):tr("选择已变更；需要明确重新检查同名项。清空目录才可单独创建私有候选。"));update();};
    connect(confirm,&QCheckBox::toggled,&d,[&]{update();});for(auto *field:{revision,from,prefix,name,target})connect(field,&QLineEdit::textChanged,&d,[&]{retire();});connect(all,&QCheckBox::toggled,&d,[&]{retire();});
    if(bundle){
        connect(bundleChoose,&QPushButton::clicked,&d,[&]{
            if(!bundleScopeCurrent()){targetStatus->setText(tr("原仓库范围已失效；未检查，结果未知。不可发布。"));update();return;}
            // Never navigate to an unverified typed path merely by opening
            // the chooser. Only a separately chosen path is placed in the form.
            const auto selection=QFileDialog::getExistingDirectory(&d,tr("选择本机目录（仅核对同名项）"),{},QFileDialog::ShowDirsOnly|QFileDialog::DontResolveSymlinks);
            if(!bundleScopeCurrent()){targetStatus->setText(tr("原仓库范围已失效；未检查，结果未知。不可发布。"));update();return;}
            if(!selection.isEmpty()){
                // A successful explicit re-selection of the same spelling
                // is also a fresh choice: the physical directory may have
                // changed. Qt emits no textChanged for an equal string.
                if(selection==target->text())retire();else target->setText(selection);
            }
        });
        connect(bundlePrivate,&QPushButton::clicked,&d,[&]{if(!target->text().isEmpty())target->clear();});
    }
    connect(targetCheck,&QPushButton::clicked,&d,[&]{
        if(bundle&&!bundleScopeCurrent()){targetStatus->setText(tr("原仓库范围已失效；未检查，结果未知。不可发布。"));update();return;}
        if(!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        if(bundle){
            using namespace BundleDestinationObservation;
            const auto file=name->text();const auto state=observe(target->text(),file);
            if(state==State::Invalid)targetStatus->setText(tr("Bundle 文件名不符合受限检查规则；未检查目录或同名项。不可发布。"));
            else if(state==State::Unknown)targetStatus->setText(tr("原本机目录或同名项身份无法核验；结果未知。未读取内容、未覆盖。请另选目录或取消；不可发布。"));
            else if(state==State::Present)targetStatus->setText(tr("本次观察到同名项：%1。未读取内容、未覆盖。请改名、另选目录或取消；不可发布。").arg(file));
            else targetStatus->setText(tr("本次未观察到同名项：%1；不是持续不存在或可写的保证。未读取内容、未覆盖；不可发布。").arg(file));
            update();return;
        }
        const auto directory=QDir::fromNativeSeparators(target->text()),file=name->text();
        if(!QDir::isAbsolutePath(directory)||directory.startsWith("//")||directory.startsWith(':')||QDir::cleanPath(directory)!=directory||
           !QRegularExpression("^[A-Za-z0-9_-][A-Za-z0-9_.-]{0,99}$").match(file).hasMatch()||file.contains("..")||!file.endsWith(".zip",Qt::CaseInsensitive)||QRegularExpression("^(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:[.]|$)",QRegularExpression::CaseInsensitiveOption).match(file).hasMatch()){
            targetStatus->setText(tr("目录或 ZIP 文件名不符合受限检查规则；未检查。"));return;
        }
        const QFileInfo parent(directory);const auto canonical=QDir::fromNativeSeparators(parent.canonicalFilePath());
        if(canonical.isEmpty()||canonical!=directory||parent.isSymLink()||!parent.isDir()){
            targetStatus->setText(tr("目录身份未确认；不检查同名项。"));return;
        }
        // No file content, enumeration, creation or deletion. Do not turn a
        // failing metadata lookup into a claim of definite absence.
        const QFileInfo entry(QDir(directory).filePath(file));
        if(entry.isSymLink()||entry.exists()){
            targetStatus->setText(tr("本次观察到同名项：%1。未读取内容、未覆盖。请改名、另选目录或取消。").arg(file));
        }else targetStatus->setText(tr("本次未观察到同名项：%1；是否不存在及是否可写仍未核验。不可发布。").arg(file));
    });
    connect(run,&QPushButton::clicked,&d,&QDialog::accept);update();
    auto *cancel=button(tr("取消"));cancel->setObjectName("snapshotExportCancel");l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&d,&QDialog::reject);cancel->setDefault(true);cancel->setFocus();
    if(d.exec()!=QDialog::Accepted||!confirm->isChecked()||!target->text().isEmpty()||(bundle&&!bundleScopeCurrent())||!hasRepo_||active_||repo_.tree_id()!=tree||generation_!=gen||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_snapshot_export();q->set_tree_id(tree);q->set_mode(bundle?"bundle":"zip");q->set_file_name(utf8(name->text()));q->set_confirm_private(true);
    if(bundle&&all->isChecked())q->set_all_refs(true);else{q->set_revision(utf8(revision->text()));if(bundle)q->set_from_revision(utf8(from->text()));}
    if(!bundle)q->set_prefix(utf8(prefix->text()));queue({Kind::SnapshotExport,std::move(r)});
}
void MainWindow::showSnapshotExport(const gitdock::v1::SnapshotExportResult &v){
    QDialog d(this);d.setWindowTitle(tr("已回读的私有候选"));auto *l=column(&d);
    l->addWidget(label(v.verified()?tr("原生输出与独立校验已通过。仅应用私有候选，不是用户目录发布。"):tr("校验未完成")));
    auto *path=new QLineEdit(qs(v.output_path()));path->setObjectName("snapshotExportPath");path->setReadOnly(true);l->addWidget(path);
    l->addWidget(label(tr("%1 字节 | SHA256 %2").arg(qulonglong(v.size())).arg(qs(v.sha256()))));
    auto *rows=new QListWidget;rows->setObjectName("snapshotExportRows");l->addWidget(rows);
    for(const auto &ref:v.refs())rows->addItem(tr("引用：%1").arg(qs(ref)));
    for(const auto &p:v.prerequisites())rows->addItem(tr("前置对象：%1").arg(qs(p)));
    for(const auto &p:v.archive_paths())rows->addItem(qs(p));
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::accept);d.exec();
}
void MainWindow::prepareWorktreeAddReview(){
    if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);const auto tree=repo_.tree_id();QDialog d(this);d.setWindowTitle(tr("添加工作树 · 私有模拟"));auto *l=column(&d);
    auto *revision=new QLineEdit("HEAD");revision->setObjectName("worktreeReviewRevision");l->addWidget(revision);
    auto *branch=new QLineEdit;branch->setObjectName("worktreeReviewBranch");branch->setPlaceholderText(tr("分支名"));l->addWidget(branch);
    auto *target=new QLineEdit;target->setObjectName("worktreeReviewTarget");target->setPlaceholderText(tr("可选：目标绝对目录（只核对空/占用）"));l->addWidget(target);
    auto *browse=button(tr("选择现有目标目录"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&d,[&]{const auto path=QFileDialog::getExistingDirectory(&d,tr("选择目标目录，仅检查是否为空"));if(!path.isEmpty())target->setText(path);});
    auto *inspect=new QCheckBox(tr("确认只检查该目录是否存在、为空及路径身份，不读取其中内容"));inspect->setObjectName("worktreeReviewInspectTarget");l->addWidget(inspect);
    auto *create=new QCheckBox(tr("创建新分支"));create->setChecked(true);l->addWidget(create);connect(create,&QCheckBox::toggled,revision,&QLineEdit::setEnabled);
    auto *lock=new QCheckBox(tr("登记后锁定"));lock->setObjectName("worktreeReviewLock");l->addWidget(lock);
    auto *confirm=new QCheckBox(tr("确认仅在应用私有目录模拟登记"));confirm->setObjectName("worktreeReviewConfirm");l->addWidget(confirm);
    l->addWidget(label(tr("实际执行 --no-checkout 私有登记并回读，不复制任何原工作区文件。其他真实工作树占用和目标目录写入未授权。")));
    auto *run=button(tr("模拟添加工作树"));run->setEnabled(false);l->addWidget(run);
    auto updateRun=[&]{run->setEnabled(confirm->isChecked()&&(target->text().isEmpty()||inspect->isChecked()));};
    connect(confirm,&QCheckBox::toggled,&d,updateRun);connect(inspect,&QCheckBox::toggled,&d,updateRun);connect(target,&QLineEdit::textChanged,&d,updateRun);
    connect(run,&QPushButton::clicked,&d,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);close->setFocus();
    if(d.exec()!=QDialog::Accepted||!confirm->isChecked()||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_worktree_add_review();q->set_tree_id(tree);q->set_branch(utf8(branch->text()));q->set_new_branch(create->isChecked());if(create->isChecked())q->set_revision(utf8(revision->text()));q->set_lock_after(lock->isChecked());q->set_confirm_private(true);if(!target->text().isEmpty()){if(!inspect->isChecked()){setStatus(tr("目标目录未明确授权检查，未读取。"));return;}q->set_target_directory(utf8(target->text()));q->set_inspect_target(true);}queue({Kind::WorktreeAddReview,std::move(r)});
}
void MainWindow::showWorktreeAddReview(const gitdock::v1::WorktreeAddReviewResult &v){
    QDialog d(this);d.setWindowTitle(tr("工作树登记模拟结果"));auto *l=column(&d);
    const auto target=v.target_state()=="absent"?tr("目标不存在，未创建"):v.target_state()=="empty"?tr("空目录，未写入"):
        v.target_state()=="blocked_nonempty"?tr("目录非空，已阻止"):v.target_state()=="blocked_not_plain_directory"?tr("非普通目录，已阻止"):tr("未核对");
    auto *status=label(tr("状态：%1\n分支：%2\n提交：%3\n私有锁：%4\n目标目录状态：%5\n未创建或修改任何实际工作树，未检出文件。").arg(qs(v.status()),qs(v.branch()),qs(v.oid()),v.locked()?tr("已锁定"):tr("未锁定"),target));status->setObjectName("worktreeReviewStatus");l->addWidget(status);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::accept);d.exec();
}
#include "FileOperations.inc"
#include "IgnoreUndo.inc"
#include "OrdinaryIgnoreCreate.inc"

namespace {
QString advancedDisplay(const QStringList &args){
    QStringList shown{QStringLiteral("git")};
    for(auto token:args){
        const QRegularExpression simple(QStringLiteral("^[A-Za-z0-9_./:=+\\-]+$"));
        if(!simple.match(token).hasMatch()){
#ifdef Q_OS_WIN
            token.replace("'", "''"); // PowerShell literal display
#else
            token.replace("'", "'\\''"); // POSIX literal display
#endif
            token=QStringLiteral("'")+token+QStringLiteral("'");
        }
        shown.append(token);
    }
    return shown.join(' ');
}
QStringList advancedRows(const QString &text){
    auto rows=text.split('\n',Qt::KeepEmptyParts);if(rows.size()>1&&rows.last().isEmpty())rows.removeLast();return rows;
}
}
void MainWindow::prepareAdvancedLog(const QStringList &initial){
    if(!hasRepo_||active_){setStatus(tr("已有查询正在运行或未打开仓库；可查看现有输出会话。"));return;}
    leavePreview();pages_->setCurrentWidget(historyPage_);const auto tree=repo_.tree_id();const auto presentationEpoch=advancedLogPresentationEpoch_;
    QDialog d(this);d.setWindowTitle(tr("高级参数编辑 · 固定只读日志"));d.resize(1030,630);auto *l=column(&d);
    l->addWidget(label(tr("只允许 log、--oneline、--max-count（1–100）、一个修订和 -- 后最多四个完整路径。保持参数顺序、重复项和空格；未知项不会启动命令。")));
    auto *split=new QSplitter(Qt::Horizontal);l->addWidget(split,1);
    auto *raw=new QTextEdit;raw->setObjectName("advancedArgRows");raw->setPlainText((initial.isEmpty()?QStringList{"log","--oneline","--max-count=3","--","docs/export plan.md"}:initial).join('\n'));split->addWidget(raw);
    auto *table=new QTableWidget;table->setObjectName("advancedArgTable");table->setColumnCount(3);table->setHorizontalHeaderLabels({tr("顺序"),tr("类型"),tr("完整参数")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->horizontalHeader()->setStretchLastSection(true);split->addWidget(table);
    auto *preview=label({},"advancedCommandPreview");l->addWidget(preview);
    auto refresh=[&]{const auto args=advancedRows(raw->toPlainText());table->setRowCount(args.size());bool path=false;
        for(int i=0;i<args.size();++i){const auto a=args[i];const auto kind=i==0?tr("命令"):a=="--"&&!path?tr("路径分隔符"):path?tr("路径（单个参数）"):a.startsWith('-')?tr("选项"):tr("修订或参数值");
            table->setItem(i,0,new QTableWidgetItem(QString::number(i+1)));table->setItem(i,1,new QTableWidgetItem(kind));table->setItem(i,2,new QTableWidgetItem(a));if(a=="--")path=true;}
        preview->setText(tr("显示预览（不是 Shell 文本执行）：%1").arg(advancedDisplay(args)));
    };connect(raw,&QTextEdit::textChanged,&d,refresh);refresh();
    auto *controls=new QDialogButtonBox;auto *copy=controls->addButton(tr("复制命令预览"),QDialogButtonBox::ActionRole);connect(copy,&QPushButton::clicked,&d,[&]{QApplication::clipboard()->setText(advancedDisplay(advancedRows(raw->toPlainText())));});
    auto *copyRaw=controls->addButton(tr("复制原始参数（逐行）"),QDialogButtonBox::ActionRole);connect(copyRaw,&QPushButton::clicked,&d,[&]{QApplication::clipboard()->setText(advancedRows(raw->toPlainText()).join('\n'));});
    auto *back=controls->addButton(tr("返回历史"),QDialogButtonBox::RejectRole);connect(back,&QPushButton::clicked,&d,&QDialog::reject);
    auto *run=controls->addButton(tr("执行并查看输出"),QDialogButtonBox::AcceptRole);run->setObjectName("advancedRun");connect(run,&QPushButton::clicked,&d,&QDialog::accept);back->setDefault(true);l->addWidget(controls);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_||presentationEpoch!=advancedLogPresentationEpoch_)return;
    const auto args=advancedRows(raw->toPlainText());
    if(args.size()>16||args.size()<3){setStatus(tr("参数数量不在只读预算，未执行。"));return;}
    for(const auto &arg:args)if(utf8(arg).size()>4096||arg.isEmpty()){setStatus(tr("存在空参数或超出参数预算，未执行。"));return;}
    if(querySessions_.size()>=12)querySessions_.removeFirst();
    const auto sid=++nextQuerySession_;QuerySession session;session.id=sid;session.presentationEpoch=presentationEpoch;session.tree=tree;session.root=visiblePath(qs(repo_.root()));session.branch=qs(repo_.head_ref());session.args=args;querySessions_.append(std::move(session));
    gitdock::v1::Request r;auto *q=r.mutable_advanced_log();q->set_tree_id(tree);q->set_session_id(sid);for(const auto &arg:args)q->add_arguments(utf8(arg));queue({Kind::AdvancedLog,std::move(r)});
}
void MainWindow::recordAdvancedLog(const Job &job,const gitdock::v1::Response &r){
    if(!job.request.has_advanced_log())return;const auto &q=job.request.advanced_log();
    auto it=std::find_if(querySessions_.begin(),querySessions_.end(),[&](const QuerySession &s){return s.id==q.session_id()&&s.tree==q.tree_id();});
    if(it==querySessions_.end())return;
    it->finished=true;
    if(r.request_id()!=job.request.request_id()||r.generation()!=job.request.generation()){
        it->error=tr("会话响应与原请求身份不一致，未应用输出。");return;
    }
    if(r.has_failure()){it->error=qs(r.failure().message());return;}
    if(!r.has_advanced_log()||r.advanced_log().tree_id()!=q.tree_id()||r.advanced_log().session_id()!=q.session_id()||r.advanced_log().argument_count()!=uint32_t(q.arguments_size())){
        it->error=tr("会话响应与原参数身份不一致，未应用输出。");return;
    }
    it->result=r.advanced_log();
}
bool MainWindow::advancedLogPresentationCurrent(const Job &job) const{
    if(!hasRepo_||terminalDialogOpen_||pages_->currentWidget()!=historyPage_||
       job.request.generation()!=generation_||!job.request.has_advanced_log())return false;
    const auto &q=job.request.advanced_log();
    if(q.tree_id()!=repo_.tree_id())return false;
    const auto it=std::find_if(querySessions_.cbegin(),querySessions_.cend(),[&](const QuerySession &s){return s.id==q.session_id()&&s.tree==q.tree_id();});
    return it!=querySessions_.cend()&&it->finished&&it->presentationEpoch==advancedLogPresentationEpoch_;
}
bool MainWindow::advancedLogCancelAckMayUpdateStatus(const gitdock::v1::Response &r) const{
    // During an active query, only cancelActive can increment id_: dispatch
    // waits for the terminal result and receipt retirement requires no active
    // query. Require its exact control ID and the still-current generation.
    return active_&&active_->kind==Kind::AdvancedLog&&cancelSent_&&r.has_cancel()&&r.cancel().accepted()&&
        r.cancel().target_request_id()==active_->request.request_id()&&r.request_id()==id_&&r.generation()==generation_&&
        (status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…"));
}
void MainWindow::showTerminalSessions(quint64 preferred){
    if(terminalDialogOpen_)return;
    // Explicitly viewing/selecting a session supersedes implicit presentation
    // of any previous in-flight query, even if the picker is closed first.
    ++advancedLogPresentationEpoch_;
    terminalDialogOpen_=true;
    QDialog d(this);d.setWindowTitle(tr("仓库终端与输出 · 受控本地查询"));d.resize(1180,690);auto *l=column(&d);
    l->addWidget(label(tr("只展示独立的实际只读 Git 查询会话，不接受交互式 Shell 输入。不保存原始敏感输出；标准错误正文隐藏。")));
    auto *split=new QSplitter(Qt::Horizontal);l->addWidget(split,1);
    auto *sessions=new QListWidget;sessions->setObjectName("terminalSessions");split->addWidget(sessions);
    auto *pane=new QWidget;auto *right=column(pane);split->addWidget(pane);split->setSizes({285,850});
    auto *info=label({},"terminalSessionInfo");right->addWidget(info);auto *state=label({},"terminalExitStatus");right->addWidget(state);
    auto *output=new QTextEdit;output->setObjectName("terminalOutputText");output->setReadOnly(true);right->addWidget(output,1);
    for(const auto &s:querySessions_){
        auto *row=new QListWidgetItem(tr("会话 %1 · %2").arg(s.id).arg(QFileInfo(s.root).fileName()));row->setData(Qt::UserRole,QVariant::fromValue<qulonglong>(s.id));sessions->addItem(row);
        if(s.id==preferred)sessions->setCurrentItem(row);
    }
    if(!sessions->currentItem()&&sessions->count())sessions->setCurrentRow(sessions->count()-1);
    auto *buttons=new QDialogButtonBox;auto *copy=buttons->addButton(tr("复制所选"),QDialogButtonBox::ActionRole);
    auto *clear=buttons->addButton(tr("清空所选会话显示"),QDialogButtonBox::ActionRole);
    auto *stop=buttons->addButton(tr("停止所选查询"),QDialogButtonBox::ActionRole);
    auto *edit=buttons->addButton(tr("编辑参数"),QDialogButtonBox::ActionRole);
    auto *log=buttons->addButton(tr("操作日志（查询记录）"),QDialogButtonBox::ActionRole);auto *audit=findChild<QPushButton*>("taskAuditButton");log->setEnabled(audit!=nullptr);
    auto *back=buttons->addButton(tr("返回图形界面并刷新"),QDialogButtonBox::AcceptRole);
    auto *close=buttons->addButton(tr("关闭"),QDialogButtonBox::RejectRole);l->addWidget(buttons);close->setDefault(true);
    auto selectedId=[&]()->quint64{return sessions->currentItem()?sessions->currentItem()->data(Qt::UserRole).toULongLong():0;};
    auto selected=[&]()->QuerySession*{const auto id=selectedId();auto it=std::find_if(querySessions_.begin(),querySessions_.end(),[id](const QuerySession &s){return s.id==id;});return it==querySessions_.end()?nullptr:&*it;};
    auto refresh=[&]{
        auto *s=selected();
        edit->setEnabled(!active_&&hasRepo_&&(!s||s->tree==repo_.tree_id()));back->setEnabled(!active_&&hasRepo_&&(!s||s->tree==repo_.tree_id()));
        stop->setEnabled(s&&!s->finished&&active_&&active_->kind==Kind::AdvancedLog&&active_->request.advanced_log().session_id()==s->id&&!cancelSent_);
        copy->setEnabled(s&&output->textCursor().hasSelection());clear->setEnabled(s&&s->finished&&!s->cleared);
        if(!s){info->setText(tr("暂无已发起查询"));state->clear();output->clear();return;}
        info->setText(tr("会话 %1 · 源工作树目录：%2\n打开时引用：%3 · 实际 Git 在隔离私有对象视图中运行。").arg(s->id).arg(s->root,s->branch));
        QString text;
        if(!s->finished)state->setText(cancelSent_&&stop->isEnabled()==false?tr("停止已请求，等待真实退出"):tr("等待校验或进程返回，尚无退出码"));
        else if(s->result){
            const auto &v=*s->result;state->setText(v.has_exit_code()?tr("真实退出码：%1%2").arg(v.exit_code()).arg(v.output_redacted()?tr(" · 输出有遮盖"):QString()):tr("进程已终止，没有退出码"));
            text=advancedDisplay(s->args)+tr("\n固定提交：%1\n\n[标准输出，脱敏展示]\n").arg(qs(v.resolved_oid()))+qs(v.stdout_display())+tr("\n[标准错误，正文隐藏]\n")+qs(v.stderr_display());
        }else{state->setText(tr("未收到进程退出码"));text=advancedDisplay(s->args)+QStringLiteral("\n")+s->error;}
        if(s->cleared)text.clear();
        if(output->toPlainText()!=text)output->setPlainText(text);
    };
    connect(sessions,&QListWidget::currentItemChanged,&d,refresh);connect(output,&QTextEdit::selectionChanged,&d,[&]{copy->setEnabled(output->textCursor().hasSelection());});
    connect(copy,&QPushButton::clicked,output,&QTextEdit::copy);connect(clear,&QPushButton::clicked,&d,[&]{if(auto *s=selected())s->cleared=true;refresh();});
    connect(stop,&QPushButton::clicked,&d,[&]{if(stop->isEnabled())cancelActive();refresh();});
    int action=0;QStringList args;
    connect(edit,&QPushButton::clicked,&d,[&]{if(auto *s=selected())args=s->args;action=1;d.accept();});
    connect(log,&QPushButton::clicked,&d,[&]{action=2;d.accept();});connect(back,&QPushButton::clicked,&d,[&]{action=3;d.accept();});
    connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    QTimer timer;timer.setInterval(100);connect(&timer,&QTimer::timeout,&d,refresh);timer.start();refresh();
    d.exec();timer.stop();terminalDialogOpen_=false;
    if(action==1&&!active_&&hasRepo_)prepareAdvancedLog(args);
    else if(action==2&&audit)audit->click();
    else if(action==3&&!active_&&hasRepo_)openTrusted(authorizedPath_);
}

#include "PrivateClone.inc"
#include "HistoryEditReplay.inc"
#include "PrivateAuth.inc"
#include "OrdinaryFilePreflight.inc"
#include "OrdinaryMove.inc"
#include "Flow10StashPreview.inc"
#include "Flow08Review.inc"
#include "LinkedStageGuard.inc"
#include "OrdinaryUnstageLines.inc"
#include "OrdinaryUnstage.inc"
#include "OrdinaryUntrack.inc"

#include "OrdinaryRestore.inc"
#include "OrdinaryClean.inc"

#include "OrdinaryFileDelete.inc"

#include "UnbornStage.inc"
