#include "GitHelpWorkbench.h"
#include "MainWindow.h"
#include <QApplication>
#include <QCheckBox>
#include <QClipboard>
#include <QComboBox>
#include <QFileInfo>
#include <QFontMetrics>
#include <QItemSelectionModel>
#include <QHash>
#include <QHeaderView>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QScrollArea>
#include <QSignalBlocker>
#include <QSplitter>
#include <QStackedWidget>
#include <QTableWidget>
#include <QTextOption>
#include <QTimer>
#include <QVBoxLayout>
#include <algorithm>
#include <tuple>

namespace {
const QStringList nativeTopics={"restore","status","log","diff","switch"};
QLabel *plain(const QString &text,const char *name=nullptr){
    auto *label=new QLabel(text);if(name)label->setObjectName(name);
    label->setTextFormat(Qt::PlainText);label->setWordWrap(true);return label;
}
QPushButton *action(const QString &text,const char *name){auto *b=new QPushButton(text);b->setObjectName(name);b->setAutoDefault(false);return b;}
}

bool GitHelpWorkbench::Scope::operator==(const Scope &o) const{
    return std::tie(generation,hasRepo,handshaken,repo,tree,head,headRef,snapshot,detail,path,exe,version)==
           std::tie(o.generation,o.hasRepo,o.handshaken,o.repo,o.tree,o.head,o.headRef,o.snapshot,o.detail,o.path,o.exe,o.version);
}
GitHelpWorkbench::Scope GitHelpWorkbench::currentScope() const{
    return {owner_->generation_,owner_->hasRepo_,owner_->handshaken_,owner_->repo_.repo_id(),owner_->repo_.tree_id(),owner_->repo_.head_oid(),owner_->repo_.head_ref(),owner_->stagedList_.snapshot_id(),owner_->detailOid_,owner_->authorizedPath_,owner_->observedGitPath_,owner_->gitVersion_->text()};
}
bool GitHelpWorkbench::live() const{return entered_&&owner_->pages_->currentWidget()==this&&currentScope()==bound_;}
const GitHelpWorkbench::Document *GitHelpWorkbench::selection() const{
    const int row=rows_->currentRow();const auto selected=rows_->selectionModel()->selectedRows();
    if(row<0||selected.size()!=1||selected.first().row()!=row||!rows_->item(row,0)||!rows_->item(row,0)->isSelected())return nullptr;
    const QString id=rows_->item(row,0)->data(Qt::UserRole).toString();
    for(const auto &doc:documents_)if(doc.id==id)return &doc;
    return nullptr;
}
bool GitHelpWorkbench::nativeAvailable(const Document *doc) const{
    return doc&&live()&&bound_.handshaken&&!bound_.exe.isEmpty()&&!bound_.version.isEmpty()&&owner_->core_.ready()&&!owner_->active_&&!owner_->pending_&&nativeTopics.contains(doc->topic)&&!doc->guide&&QFileInfo(bound_.exe).isFile()&&QFileInfo(bound_.exe).canonicalFilePath()==bound_.exe;
}
QString GitHelpWorkbench::summary(const Document &doc) const{
    return (doc.guide?doc.topic:QStringLiteral("git ")+doc.topic)+"\n\n"+doc.summaries.join("\n\n")+"\n\n"+tr("来源：GitDock 内置简要说明（非版本专属）；本机完整手册及查看器状态未知。");
}
QString GitHelpWorkbench::officialLink(const Document &doc) const{return "https://git-scm.com/docs/"+(doc.guide?doc.topic:QStringLiteral("git-")+doc.topic);}

GitHelpWorkbench::GitHelpWorkbench(MainWindow *owner):QWidget(owner),owner_(owner){
    setObjectName("gitHelpWorkbench");setAccessibleName(tr("Git 帮助"));
    // Share the exact existing immutable business-help catalog, but discard
    // all target pointers: document IDs never authorize business execution.
    QHash<QString,int> ids;
    for(const auto &e:owner_->commandCenterEntries()){
        const auto id=(e.guide?QStringLiteral("guide:"):QStringLiteral("command:"))+e.topic;
        if(!ids.contains(id)){ids.insert(id,documents_.size());documents_.append(Document{id,e.topic,e.title,{}, {},e.guide});}
        auto &doc=documents_[ids.value(id)];doc.keywords+=" "+e.title+" "+e.keywords;
        const auto text=e.title+"\n"+e.summary;if(!doc.summaries.contains(text))doc.summaries.append(text);
    }
    auto *outer=new QVBoxLayout(this);outer->setContentsMargins(16,16,16,12);outer->setSpacing(7);
    auto *header=new QHBoxLayout;auto *title=plain(tr("Git 帮助"),"title"),*cap=plain("git help","gitHelpCapability"),*safe=plain(tr("只读帮助"),"gitHelpReadOnly");
    cap->setProperty("queryCapability",true);safe->setProperty("queryReadOnly",true);
    for(auto *badge:{title,cap,safe}){badge->setWordWrap(false);badge->setSizePolicy(QSizePolicy::Minimum,QSizePolicy::Fixed);header->addWidget(badge);}
    header->addStretch();outer->addLayout(header);
    auto *split=new QSplitter(Qt::Horizontal);split->setObjectName("gitHelpSplit");split->setChildrenCollapsible(false);outer->addWidget(split,1);
    auto *query=new QWidget;auto *left=new QVBoxLayout(query);left->setContentsMargins(6,4,6,4);left->setSpacing(5);
    left->addWidget(plain(tr("查询条件"),"section"));left->addWidget(plain(tr("关键词 / 中文意图 / GD 编号")));
    search_=new QLineEdit;search_->setObjectName("gitHelpKeyword");search_->setAccessibleName(tr("帮助关键词"));search_->setClearButtonEnabled(true);left->addWidget(search_);
    scopeChoice_=new QComboBox;scopeChoice_->setObjectName("gitHelpScope");scopeChoice_->setAccessibleName(tr("文档范围"));scopeChoice_->addItems({tr("内置简要（非版本专属）"),tr("本机简明用法（须核对）")});left->addWidget(scopeChoice_);
    guides_=new QCheckBox(tr("包含指南"));guides_->setObjectName("gitHelpGuides");guides_->setChecked(true);left->addWidget(guides_);
    installed_=new QCheckBox(tr("仅显示已安装手册"));installed_->setObjectName("gitHelpInstalledOnly");left->addWidget(installed_);
    source_=plain({},"gitHelpSource");left->addWidget(source_);
    viewer_=action(tr("核对隔离查看器"),"gitHelpViewerObserve");
    viewer_->setToolTip(tr("仅在独立可信 Git 环境中观察 Linux MAN 默认启动器的固定 man 文件元数据；不读取用户配置、启动查看器或验证手册。其他平台未知。"));
    left->addWidget(viewer_);left->addStretch();
    auto *scroll=new QScrollArea;scroll->setObjectName("gitHelpQueryScroll");scroll->setWidgetResizable(true);scroll->setFrameShape(QFrame::NoFrame);scroll->setWidget(query);scroll->setMinimumWidth(230);scroll->setMaximumWidth(440);split->addWidget(scroll);
    auto *results=new QWidget;auto *right=new QVBoxLayout(results);right->setContentsMargins(6,4,6,4);right->setSpacing(5);results->setMinimumWidth(280);split->addWidget(results);split->setStretchFactor(0,0);split->setStretchFactor(1,1);split->setSizes({310,600});
    auto *resultHeading=new QHBoxLayout;resultHeading->addWidget(plain(tr("文档主题"),"section"));count_=plain({},"gitHelpCount");resultHeading->addWidget(count_);resultHeading->addStretch();right->addLayout(resultHeading);
    rows_=new QTableWidget(0,3);rows_->setObjectName("gitHelpRows");rows_->setAccessibleName(tr("实际内置文档主题检索"));rows_->setHorizontalHeaderLabels({tr("主题"),tr("操作"),tr("来源 / 类别")});rows_->setSelectionBehavior(QAbstractItemView::SelectRows);rows_->setSelectionMode(QAbstractItemView::SingleSelection);rows_->setEditTriggers(QAbstractItemView::NoEditTriggers);rows_->setWordWrap(true);rows_->setTextElideMode(Qt::ElideNone);rows_->verticalHeader()->hide();rows_->verticalHeader()->setDefaultSectionSize(42);rows_->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);rows_->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);rows_->setMinimumHeight(rows_->horizontalHeader()->sizeHint().height()+46);right->addWidget(rows_,2);
    connect(rows_->horizontalHeader(),&QHeaderView::sectionResized,rows_,[this]{QTimer::singleShot(0,rows_,[this]{rows_->resizeRowsToContents();});});
    state_=plain({},"gitHelpState");right->addWidget(state_);
    detail_=new QPlainTextEdit;detail_->setObjectName("gitHelpDetail");detail_->setAccessibleName(tr("当前选择的只读说明或实际用法"));detail_->setReadOnly(true);detail_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);detail_->setMinimumHeight(54);right->addWidget(detail_,3);detail_->hide();
    preview_=plain({},"gitHelpPreview");outer->addWidget(preview_);
    auto *footer=new QHBoxLayout;cancel_=action(tr("取消 / 返回来源"),"gitHelpCancel");back_=action(tr("返回检索"),"gitHelpBack");copy_=action(tr("复制官方链接"),"gitHelpCopy");native_=action(tr("读取本机用法"),"gitHelpNativeRead");open_=action(tr("打开帮助"),"gitHelpOpen");
    native_->setToolTip(tr("只读取固定 Git 内建主题的 -h，不启动查看器、别名或外部命令。"));open_->setProperty("primary",true);footer->addWidget(cancel_);footer->addStretch();for(auto *b:{back_,copy_,native_,open_})footer->addWidget(b);outer->addLayout(footer);
    deadline_=new QTimer(this);deadline_->setSingleShot(true);connect(deadline_,&QTimer::timeout,this,[this]{if(!probe_)return;const bool viewer=pendingViewer_;invalidate();state_->setText(viewer?tr("隔离查看器观察超时；未知，未启动查看器。请明确重新核对。"):tr("本机简明用法核对超时；未启动查看器。请明确重新读取。"));refresh();});
    connect(search_,&QLineEdit::textChanged,this,&GitHelpWorkbench::rebuild);connect(scopeChoice_,qOverload<int>(&QComboBox::currentIndexChanged),this,&GitHelpWorkbench::rebuild);connect(guides_,&QCheckBox::toggled,this,&GitHelpWorkbench::rebuild);connect(installed_,&QCheckBox::toggled,this,&GitHelpWorkbench::rebuild);
    connect(rows_,&QTableWidget::itemSelectionChanged,this,[this]{invalidate();refresh();});
    // A keyboard/current-index move may not alter the selected-row set. It
    // still retires the prior exact row authority, including away/back ABA.
    connect(rows_,&QTableWidget::currentCellChanged,this,[this](int row,int,int previousRow,int){if(row!=previousRow){invalidate();refresh();}});connect(open_,&QPushButton::clicked,this,&GitHelpWorkbench::showStatic);connect(native_,&QPushButton::clicked,this,&GitHelpWorkbench::readNative);connect(viewer_,&QPushButton::clicked,this,&GitHelpWorkbench::readViewer);connect(copy_,&QPushButton::clicked,this,&GitHelpWorkbench::copyCurrent);connect(cancel_,&QPushButton::clicked,this,&GitHelpWorkbench::cancel);
    connect(back_,&QPushButton::clicked,this,[this]{invalidate();refresh();rows_->setFocus();});
    for(auto *badge:{title,cap,safe}){badge->ensurePolished();const auto m=badge->fontMetrics();const auto ink=m.boundingRect(badge->text());const auto insets=badge->size()-badge->contentsRect().size();badge->setMinimumSize(badge->sizeHint().expandedTo(QSize(std::max(m.horizontalAdvance(badge->text()),ink.width())+std::max(0,insets.width())+2*badge->margin()+4,std::max(m.height(),ink.height())+std::max(0,insets.height())+2*badge->margin()+2)));}
    rebuild();
}
void GitHelpWorkbench::retireSession(){
    deadline_->stop();if(probe_){auto *old=probe_.data();probe_.clear();old->disconnect(this);old->closeSession();old->deleteLater();}
}
void GitHelpWorkbench::invalidate(){
    ++epoch_;retireSession();helloAccepted_=false;pendingViewer_=false;receipt_.reset();viewerReceipt_.reset();detailMode_=Detail::None;detail_->clear();detail_->hide();copy_->setEnabled(false);back_->setEnabled(false);state_->setAccessibleDescription({});state_->setText(tr("请选择文档主题；本机完整手册及查看器状态未知。"));
}
void GitHelpWorkbench::rebuild(){
    const auto prior=selection()?selection()->id:QString();invalidate();const QSignalBlocker blocked(rows_);rows_->setRowCount(0);
    auto keyword=search_->text().trimmed();if(keyword.startsWith("git ",Qt::CaseInsensitive))keyword=keyword.mid(4).trimmed();int picked=-1;
    for(const auto &doc:documents_){
        if(installed_->isChecked()||(!guides_->isChecked()&&doc.guide)||(scopeChoice_->currentIndex()==1&&(doc.guide||!nativeTopics.contains(doc.topic)))||!QString(doc.topic+" "+doc.keywords).contains(keyword,Qt::CaseInsensitive))continue;
        const int row=rows_->rowCount();rows_->insertRow(row);if(doc.id==prior)picked=row;
        const QStringList cells{doc.guide?doc.topic:QStringLiteral("git ")+doc.topic,doc.title,doc.guide?tr("内置指南"):tr("内置简要")};
        for(int col=0;col<cells.size();++col){auto *item=new QTableWidgetItem(cells[col]);item->setData(Qt::AccessibleTextRole,item->text());item->setToolTip(QStringLiteral("<qt>%1</qt>").arg(item->text().toHtmlEscaped()));if(col==0)item->setData(Qt::UserRole,doc.id);rows_->setItem(row,col,item);}
    }
    if(rows_->rowCount()>0){if(picked<0)picked=0;rows_->setCurrentCell(picked,0,QItemSelectionModel::ClearAndSelect|QItemSelectionModel::Rows);}
    count_->setText(tr("%1 / %2").arg(rows_->rowCount()).arg(documents_.size()));rows_->resizeRowsToContents();refresh();
}
void GitHelpWorkbench::refresh(){
    const auto *doc=selection();const bool valid=live()&&doc;
    source_->setText(bound_.handshaken?tr("实际已握手 Git：%1。简明用法按所选主题明确核对；完整手册与查看器未知。").arg(bound_.version):tr("尚无可信 Git 握手；仅提供内置简要说明。本机手册未知。"));
    open_->setEnabled(valid&&!probe_);native_->setEnabled(nativeAvailable(doc)&&!probe_);viewer_->setEnabled(nativeAvailable(doc)&&!probe_);back_->setEnabled(live()&&detailMode_!=Detail::None);copy_->setEnabled(valid&&!probe_&&(detailMode_==Detail::Static||(detailMode_==Detail::Native&&receipt_.has_value()&&nativeAvailable(doc))||(detailMode_==Detail::Viewer&&viewerReceipt_.has_value()&&nativeAvailable(doc))));
    copy_->setText(detailMode_==Detail::Native?tr("复制完整用法"):tr("复制官方链接"));
    preview_->setText(!doc?tr("无文档主题被选择；不执行命令。"):nativeTopics.contains(doc->topic)&&!doc->guide?tr("固定本机只读：git %1 -h（须明确读取）；不启动查看器").arg(doc->topic):tr("文档主题：%1 · 仅内置说明；不执行命令").arg(doc->guide?doc->topic:QStringLiteral("git ")+doc->topic));
    if(doc&&(detailMode_==Detail::Viewer||(detailMode_==Detail::Pending&&pendingViewer_)))preview_->setText(tr("本次固定只读：内建主题、git %1 -h、版本及执行路径；仅隔离 MAN 元数据，不启动查看器。").arg(doc->topic));
    if(!doc)state_->setText(installed_->isChecked()?tr("本机手册安装状态未知；无已验证手册，清除筛选可阅读内置资料。"):rows_->rowCount()>0?tr("请选择有效文档主题；不会执行命令。"):tr("无匹配主题；未知命令或自由参数不会执行。"));
}
void GitHelpWorkbench::enter(){
    if(owner_->pages_->currentWidget()==this){search_->setFocus();return;}
    origin_=owner_->pages_->currentWidget();originFocus_=origin_?origin_->focusWidget():nullptr;if(!origin_||!originFocus_||!origin_->isAncestorOf(originFocus_))originFocus_.clear();originScope_=currentScope();entered_=true;
    owner_->pages_->setCurrentWidget(this);bound_=currentScope();invalidate();rebuild();search_->setFocus();
}
void GitHelpWorkbench::sync(){
    if(owner_->pages_->currentWidget()!=this){if(entered_){entered_=false;invalidate();refresh();}return;}
    const auto scope=currentScope();if(!(scope==bound_)){invalidate();bound_=scope;}
    if((probe_||receipt_||viewerReceipt_||detailMode_==Detail::Viewer)&&!nativeAvailable(selection()))invalidate();refresh();
}
void GitHelpWorkbench::cancel(){
    if(owner_->pages_->currentWidget()!=this)return;
    const bool same=origin_&&currentScope()==originScope_;auto *next=same?origin_.data():owner_->recentPage_;auto focus=originFocus_;entered_=false;invalidate();owner_->pages_->setCurrentWidget(next);refresh();
    if(same&&focus&&focus->isVisible()&&focus->isEnabled())focus->setFocus();origin_.clear();originFocus_.clear();
}
void GitHelpWorkbench::showStatic(){
    const auto *doc=selection();if(!live()||!doc||probe_)return;invalidate();detailMode_=Detail::Static;detail_->setPlainText(summary(*doc));detail_->show();state_->setText(tr("内置简要说明 · 完整手册未核对；未启动查看器。"));state_->setAccessibleDescription(doc->id);refresh();
}
void GitHelpWorkbench::copyCurrent(){
    const auto *doc=selection();if(!live()||!doc||probe_||!copy_->isEnabled())return;
    if(detailMode_==Detail::Static)QApplication::clipboard()->setText(officialLink(*doc));
    else if(detailMode_==Detail::Viewer&&viewerReceipt_&&nativeAvailable(doc)&&viewerReceipt_->topic()==doc->topic.toStdString()&&viewerReceipt_->git_version()==bound_.version.toStdString())QApplication::clipboard()->setText(officialLink(*doc));
    else if(detailMode_==Detail::Native&&receipt_&&nativeAvailable(doc)&&receipt_->topic()==doc->topic.toStdString()&&receipt_->git_version()==bound_.version.toStdString()&&detail_->toPlainText()==QString::fromStdString(receipt_->usage()))QApplication::clipboard()->setText(detail_->toPlainText());
}
bool GitHelpWorkbench::presentViewerObservation(const gitdock::v1::NativeHelpResult &r,const Document &doc){
    using namespace gitdock::v1;
    // The caller already validated the actual native usage envelope, selected
    // scope and pending epoch. Only an explicit viewer-metadata request reaches
    // here; lack of the optional new field from an older core is Unknown.
    QString headline,observation;
    if(!r.has_manual_viewer_observation()){
        headline=tr("隔离查看器状态未知");
        observation=tr("当前核心未提供隔离查看器观察；不能据此判断固定 man 文件是否存在。");
    }else{
        const auto &o=r.manual_viewer_observation();
        if(o.viewer_execution_attempted())return false;
        const bool noMetadata=o.selected_git_sha256().empty()&&o.lookup_scope_sha256().empty()&&!o.search_directories_checked()&&!o.entire_lookup_observed();
        const bool isolated=o.scope()==NATIVE_MANUAL_SCOPE_ISOLATED_LINUX_DEFAULT_MAN_LOOKUP&&o.configured_viewers_excluded();
        const bool identified=isolated&&r.builtin_listed()&&o.selected_git_sha256().size()==32&&o.lookup_scope_sha256().size()==32&&o.search_directories_checked()>=1&&o.search_directories_checked()<=32;
        if(o.state()==NATIVE_MANUAL_VIEWER_ABSENT_OBSERVED||o.state()==NATIVE_MANUAL_VIEWER_EXECUTABLE_CANDIDATE_OBSERVED){
#ifndef Q_OS_LINUX
            return false;
#endif
            if(!identified)return false;
            if(o.state()==NATIVE_MANUAL_VIEWER_ABSENT_OBSERVED){
                if(o.reason()!=NATIVE_MANUAL_REASON_ALL_ENTRIES_ABSENT||!o.entire_lookup_observed()||o.search_directories_checked()<2)return false;
                headline=tr("隔离观察：未发现固定 man 文件");
                observation=tr("Linux 隔离 MAN 默认启动器搜索：本次完整核对 %1 个目录，均未发现固定 man 文件。").arg(o.search_directories_checked());
            }else{
                if(o.reason()!=NATIVE_MANUAL_REASON_EXECUTABLE_CANDIDATE||o.entire_lookup_observed())return false;
                headline=tr("隔离观察：可执行候选元数据");
                observation=tr("Linux 隔离 MAN 默认启动器搜索：核对 %1 个目录后观察到固定 man 名称的常规文件及执行访问权限。仅为候选元数据，未验证该文件是查看器或能运行。").arg(o.search_directories_checked());
            }
        }else if(o.state()==NATIVE_MANUAL_VIEWER_UNKNOWN&&noMetadata){
            QString why;
            if(o.reason()==NATIVE_MANUAL_REASON_TOPIC_NOT_LISTED){
                if(r.builtin_listed()||r.state()!=NATIVE_HELP_NOT_LISTED||o.scope()!=NATIVE_MANUAL_SCOPE_UNSPECIFIED||o.configured_viewers_excluded())return false;
                why=tr("未列出所选内建主题");
            }else if(o.reason()==NATIVE_MANUAL_REASON_UNSUPPORTED_PLATFORM){
#ifdef Q_OS_LINUX
                return false;
#endif
                if(!r.builtin_listed()||o.scope()!=NATIVE_MANUAL_SCOPE_UNSPECIFIED||o.configured_viewers_excluded())return false;
                why=tr("当前平台尚不支持此隔离 MAN 观察");
            }else{
#ifndef Q_OS_LINUX
                return false;
#endif
                if(!isolated||!r.builtin_listed())return false;
                switch(o.reason()){
                case NATIVE_MANUAL_REASON_PATH_UNAVAILABLE_OR_MALFORMED:why=tr("搜索路径不可核对");break;
                case NATIVE_MANUAL_REASON_EXEC_PATH_UNVERIFIED:why=tr("实际 Git 执行路径不可核对");break;
                case NATIVE_MANUAL_REASON_GIT_IDENTITY_UNVERIFIED:why=tr("所选 Git 身份不可核对");break;
                case NATIVE_MANUAL_REASON_AMBIENT_VIEWER_OVERRIDE_EXCLUDED:why=tr("环境中的查看器覆盖设置不在核对范围");break;
                case NATIVE_MANUAL_REASON_DIRECTORY_UNVERIFIED:why=tr("搜索目录不可核对");break;
                case NATIVE_MANUAL_REASON_CANDIDATE_AMBIGUOUS:why=tr("候选文件类型不明确");break;
                case NATIVE_MANUAL_REASON_CANDIDATE_ACCESS_UNVERIFIED:why=tr("候选文件执行访问权限不可核对");break;
                case NATIVE_MANUAL_REASON_OBSERVATION_CHANGED:why=tr("两次观察不一致");break;
                case NATIVE_MANUAL_REASON_BUDGET_EXCEEDED:why=tr("核对超出安全边界");break;
                case NATIVE_MANUAL_REASON_ISOLATION_UNVERIFIED:why=tr("独立隔离环境不可核对");break;
                default:return false;
                }
            }
            headline=tr("隔离查看器状态未知");observation=tr("隔离观察未知：%1。").arg(why);
        }else return false;
    }
    auto *selected=selection();if(!selected||selected->id!=doc.id||!nativeAvailable(selected))return false;
    viewerReceipt_=r;detailMode_=Detail::Viewer;pendingViewer_=false;
    detail_->setPlainText(tr("所选 Git：%1\n%2\n\n仅限本次独立无仓库观察；不代表用户配置、系统全局状态或查看器功能。完整手册未核对，未启动查看器。\n\n").arg(bound_.version,observation)+summary(doc));detail_->show();
    state_->setText(headline+tr(" · 未启动查看器"));state_->setAccessibleDescription(doc.id);retireSession();refresh();return true;
}
void GitHelpWorkbench::readNative(){readSelected(false);}
void GitHelpWorkbench::readViewer(){readSelected(true);}
void GitHelpWorkbench::readSelected(bool observeViewer){
    const auto *doc=selection();if(!nativeAvailable(doc)||probe_)return;
    const auto id=doc->id,topic=doc->topic,keyword=search_->text();const auto bound=bound_;const int scope=scopeChoice_->currentIndex();const bool guides=guides_->isChecked(),installed=installed_->isChecked();
    if(!QFileInfo(bound.exe).isFile()||QFileInfo(bound.exe).canonicalFilePath()!=bound.exe){invalidate();state_->setText(tr("已可信 Git 路径已变化；请重新检测。"));refresh();return;}
    invalidate();const auto epoch=epoch_;pendingViewer_=observeViewer;probe_=new CoreClient(this);auto *session=probe_.data();session->setObjectName("gitHelpNativeProbe");detailMode_=Detail::Pending;state_->setText(observeViewer?tr("正在核对隔离 MAN 默认启动器元数据…"):tr("正在核对实际内建 %1 -h 用法…").arg(topic));state_->setAccessibleDescription(id);refresh();
    const auto current=[this,session,epoch,id,topic,keyword,bound,scope,guides,installed,observeViewer]{const auto *selected=selection();return probe_==session&&epoch_==epoch&&detailMode_==Detail::Pending&&pendingViewer_==observeViewer&&nativeAvailable(selected)&&selected->id==id&&selected->topic==topic&&bound_==bound&&QFileInfo(bound.exe).isFile()&&QFileInfo(bound.exe).canonicalFilePath()==bound.exe&&search_->text()==keyword&&scopeChoice_->currentIndex()==scope&&guides_->isChecked()==guides&&installed_->isChecked()==installed;};
    const auto fail=[this,current](const QString &why){if(!current())return;invalidate();state_->setText(why);refresh();};
    connect(session,&CoreClient::offline,this,[fail,observeViewer](const QString&){fail(observeViewer?QObject::tr("隔离查看器观察失败；状态未知，未启动查看器。可阅读内置说明。"):QObject::tr("独立本机用法读取失败；未启动查看器。可阅读内置说明。"));});
    connect(session,&CoreClient::online,this,[session,current,fail,epoch,bound]{if(!current())return;gitdock::v1::Request q;q.set_request_id(1);q.set_generation(epoch);q.mutable_hello()->set_major(1);q.mutable_hello()->set_git_executable(bound.exe.toStdString());if(!session->send(q))fail(QObject::tr("无法提交独立 Git 核对。"));});
    connect(session,&CoreClient::response,this,[this,session,current,fail,epoch,topic,id,bound,observeViewer](const gitdock::v1::Response &r){
        if(!current()||r.generation()!=epoch)return;
        if(r.has_failure()){fail(observeViewer?tr("隔离查看器观察未完成；状态未知，未启动查看器。可阅读内置说明。"):tr("本机用法未核对；未启动查看器。可阅读内置说明。"));return;}
        if(!helloAccepted_&&r.request_id()==1&&r.has_hello()&&r.hello().major()==1&&r.hello().read_only()&&QString::fromStdString(r.hello().git_version())==bound.version){helloAccepted_=true;gitdock::v1::Request q;q.set_request_id(2);q.set_generation(epoch);q.mutable_native_help()->set_topic(topic.toStdString());q.mutable_native_help()->set_explicitly_read_builtin_usage(true);if(observeViewer)q.mutable_native_help()->set_capture_manual_viewer_capability(true);if(!session->send(q))fail(tr("无法提交所选用法核对。"));return;}
        if(!helloAccepted_||r.request_id()!=2||!r.has_native_help()){fail(tr("已可信 Git 或响应范围变化；请重新检测。"));return;}
        const auto receipt=r.native_help();QTimer::singleShot(0,this,[this,current,fail,receipt,topic,id,bound,observeViewer]{
            if(!current())return;using namespace gitdock::v1;const auto usage=QString::fromStdString(receipt.usage());
            const bool valid=QString::fromStdString(receipt.topic())==topic&&QString::fromStdString(receipt.git_version())==bound.version&&!receipt.viewer_invoked()&&!receipt.full_manual_verified();
            if(!valid){fail(tr("本机用法响应范围不一致；未应用。"));return;}
            const bool bounded=receipt.stdout_bytes()<=32*1024&&receipt.stderr_bytes()<=32*1024;
            const bool allowedExit=receipt.exit_status_observed()&&(receipt.exit_status()==0||receipt.exit_status()==129);
            const bool singleStream=(receipt.stdout_bytes()>0)!=(receipt.stderr_bytes()>0);
            const auto applyViewer=[this,&receipt,fail]{const auto *selected=selection();if(!selected||!presentViewerObservation(receipt,*selected))fail(tr("隔离查看器观察证据不一致；状态未知，未应用。"));};
            if(receipt.state()==NATIVE_HELP_BUILTIN_USAGE_OBSERVED&&receipt.builtin_listed()&&bounded&&allowedExit&&singleStream&&receipt.unavailable_reason().empty()&&!usage.isEmpty()&&receipt.usage().size()<=32*1024&&usage.toUtf8().toStdString()==receipt.usage()&&usage.startsWith(QStringLiteral("usage: git ")+topic+QStringLiteral(" "))){
                if(observeViewer){applyViewer();return;}
                receipt_=receipt;detailMode_=Detail::Native;detail_->setPlainText(usage);detail_->show();state_->setText(tr("实际 Git %1 · %2 -h 简明用法；完整手册未核对，未启动查看器。").arg(bound.version,topic));state_->setAccessibleDescription(id);retireSession();refresh();return;
            }
            if(receipt.state()==NATIVE_HELP_NOT_LISTED&&!receipt.builtin_listed()&&usage.isEmpty()&&receipt.unavailable_reason().empty()&&!receipt.exit_status_observed()&&!receipt.stdout_bytes()&&!receipt.stderr_bytes()){if(observeViewer)applyViewer();else fail(tr("本机未列出所选内建命令；未启动查看器。可阅读内置说明。"));return;}
            if(receipt.state()==NATIVE_HELP_USAGE_UNAVAILABLE&&receipt.builtin_listed()&&usage.isEmpty()&&bounded){
                const auto reason=QString::fromStdString(receipt.unavailable_reason());QString why;
                if(reason=="unexpected_exit"&&!allowedExit)why=tr("退出状态不符合简明用法");else if(reason=="mixed_output_streams"&&allowedExit&&receipt.stdout_bytes()&&receipt.stderr_bytes())why=tr("输出与诊断流混杂");else if(reason=="empty_output"&&allowedExit&&!receipt.stdout_bytes()&&!receipt.stderr_bytes())why=tr("无用法输出");
                else if(allowedExit&&singleStream){if(reason=="invalid_utf8")why=tr("用法编码无法验证");else if(reason=="wrong_usage_header")why=tr("用法标题与选中命令不一致");else if(reason=="output_bound")why=tr("用法超出安全边界");else if(reason=="invalid_usage_character")why=tr("用法包含不支持的字符");}
                if(!why.isEmpty()){if(observeViewer)applyViewer();else fail(tr("本机所选内建用法不可用（%1）；未启动查看器。可阅读内置说明。").arg(why));return;}
            }
            fail(tr("本机用法证据不一致；未应用。"));
        });
    });
    // Retain the existing 25s concise deadline. The explicit viewer path
    // also performs four fixed <=4s native probes and two bounded metadata
    // passes plus selected executable identity observations in the core.
    deadline_->start(observeViewer?50000:25000);session->start();
}
void MainWindow::openGitHelpWorkbench(){if(gitHelpWorkbench_)gitHelpWorkbench_->enter();}
