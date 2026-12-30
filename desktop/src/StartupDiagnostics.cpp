#include "MainWindow.h"
#include <QApplication>
#include <QClipboard>
#include <QPlainTextEdit>
#include <QColor>
#include <QTextOption>
#include <QCheckBox>
#include <QComboBox>
#include <QLineEdit>
#include <QMessageBox>
#include <QDialog>
#include <QDir>
#include <QElapsedTimer>
#include <QFileInfo>
#include <QHeaderView>
#include <QLabel>
#include <QListWidget>
#include <QPushButton>
#include <QTableWidget>
#include <QStackedWidget>
#include <QSplitter>
#include <QScrollArea>
#include <QTimer>
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <memory>
#include <functional>
#include <algorithm>

namespace {
QString text(const std::string &s){return QString::fromStdString(s);}
QLabel *plain(const QString &s){auto *l=new QLabel(s);l->setTextFormat(Qt::PlainText);l->setWordWrap(true);return l;}
// Rust's Windows canonical repository root may be a verbatim local-drive
// path. Compare that spelling with Qt's canonical path without equating
// aliases, changing case, following a changed directory, or accepting device
// or UNC verbatim namespaces. Only conventional local-drive components are
// interchangeable; the original and converted paths must independently
// canonicalize to the same exact directory spelling.
QString batchPathSpelling(const QString &path){
    auto name=QDir::fromNativeSeparators(path);
#ifdef Q_OS_WIN
    if(name.startsWith("//?/")){
        name=name.mid(4);
        if(name.size()<3||!((name[0]>='A'&&name[0]<='Z')||(name[0]>='a'&&name[0]<='z'))||name[1]!=':'||name[2]!='/')return {};
        for(const auto &part:name.mid(3).split('/',Qt::SkipEmptyParts)){
            if(part=="."||part==".."||part.endsWith('.')||part.endsWith(' '))return {};
            for(const auto ch:part)if(ch.unicode()<32||QStringLiteral("<>:\"|?*").contains(ch))return {};
            const auto base=part.section('.',0,0).toUpper();
            if(base=="CON"||base=="PRN"||base=="AUX"||base=="NUL"||base=="CONIN$"||base=="CONOUT$"||
               (base.size()==4&&(base.startsWith("COM")||base.startsWith("LPT"))))return {};
        }
    }else if(name.startsWith("//./"))return {};
#endif
    return QDir::cleanPath(name);
}
QString batchCanonicalPath(const QString &path){
    const auto lexical=batchPathSpelling(path);
    if(lexical.isEmpty()||!QFileInfo(path).isAbsolute()||!QFileInfo(path).isDir()||!QFileInfo(lexical).isDir())return {};
    const auto a=QFileInfo(path).canonicalFilePath(),b=QFileInfo(lexical).canonicalFilePath();
    if(a.isEmpty()||b.isEmpty()||batchPathSpelling(a)!=lexical||batchPathSpelling(b)!=lexical)return {};
    return lexical;
}
// GD-014: only direct local counts are observed. Never imply that scope
// order is an effective-value computation or that unread layers are absent.
QTableWidget *configScopeTable(QWidget *parent, const QString &local, const QString &projection){
    auto *table=new QTableWidget(4,3,parent);
    table->setObjectName("configDraftScopes");
    table->setAccessibleName(QObject::tr("配置来源与观察状态（选择行不改变编辑作用域）"));
    table->setHorizontalHeaderLabels({QObject::tr("配置来源"),QObject::tr("观察值 / 记录"),QObject::tr("作用域状态")});
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setSelectionBehavior(QAbstractItemView::SelectRows);
    table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->setWordWrap(true);
    table->verticalHeader()->hide();
    table->verticalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);
    table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);
    const QStringList names={QObject::tr("本仓库 · 直接本地"),QObject::tr("工作树"),QObject::tr("全局"),QObject::tr("系统")};
    for(int i=0;i<names.size();++i){
        const QStringList cells={names[i],i==0?local:QObject::tr("未知（未读取）"),i==0?projection:QObject::tr("不推断继承 / 生效值")};
        for(int j=0;j<cells.size();++j){auto *item=new QTableWidgetItem(cells[j]);item->setToolTip(cells[j]);table->setItem(i,j,item);}
    }
    table->selectRow(0);
    return table;
}

}

void MainWindow::showMaintenanceConfig(const gitdock::v1::MaintenanceConfigOverview &c){
    if(c.empty_registration_count()+c.duplicate_registration_count()>c.registration_count())return;
    QDialog dialog(this);dialog.setWindowTitle(tr("大型仓库维护诊断"));auto *v=new QVBoxLayout(&dialog);
    v->addWidget(plain(tr("只读取直接本地配置记录。Scalar 安装状态、全局注册目录和实际后台进程均未知；未运行 Scalar 或 Git maintenance。")));
    auto *table=new QTableWidget(7,2);table->setHorizontalHeaderLabels({tr("本地配置元数据"),tr("数量")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);v->addWidget(table);
    QStringList labels={tr("maintenance.repo 记录"),tr("空记录"),tr("重复非空值（逐字节）"),tr("maintenance.auto"),tr("maintenance.strategy"),tr("其他 maintenance 设置"),tr("未展开 include")};
    QList<quint32> counts={c.registration_count(),c.empty_registration_count(),c.duplicate_registration_count(),c.auto_count(),c.strategy_count(),c.task_setting_count(),c.include_count()};
    for(int i=0;i<labels.size();++i){table->setItem(i,0,new QTableWidgetItem(labels[i]));table->setItem(i,1,new QTableWidgetItem(QString::number(counts[i])));}
    v->addWidget(plain(tr("注册草案：仅当前已授权仓库的直接本地配置，其他登记目录只分类、不访问；全局注册与实际后台维护未知。")));
    const auto tree=repo_.tree_id(),root=repo_.root();const auto generation=generation_;
    auto *target=plain(tr("管理目录：%1\n作用域：本仓库直接本地配置（不展开 include）").arg(text(root)));target->setObjectName("maintenanceRegistrationTarget");v->addWidget(target);
    auto *operation=new QComboBox;operation->setObjectName("maintenanceRegistrationOperation");
    operation->addItem(tr("列出直接登记记录"),gitdock::v1::MAINT_REG_LIST);
    operation->addItem(tr("注册本仓库（草案）"),gitdock::v1::MAINT_REG_REGISTER);
    operation->addItem(tr("移除本仓库登记（草案）"),gitdock::v1::MAINT_REG_REMOVE);v->addWidget(operation);
    auto *actions=new QHBoxLayout;v->addLayout(actions);auto *preview=new QPushButton(tr("查看注册变更"));
    preview->setObjectName("maintenanceRegistrationPreview");preview->setAutoDefault(false);actions->addWidget(preview);
    auto *close=new QPushButton(tr("取消 / 关闭"));close->setAutoDefault(false);actions->addWidget(close);
    bool selected=false;connect(preview,&QPushButton::clicked,&dialog,[&]{selected=true;dialog.accept();});connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    dialog.resize(740,620);
    if(dialog.exec()!=QDialog::Accepted||!selected||active_||!hasRepo_||repo_.tree_id()!=tree||repo_.root()!=root||generation_!=generation||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request req;auto *q=req.mutable_maintenance_registration();q->set_tree_id(tree);q->set_selected_root(root);
    q->set_operation(static_cast<gitdock::v1::MaintenanceRegistrationOperation>(operation->currentData().toInt()));q->set_explicitly_read_local_scope(true);
    queue({Kind::MaintenanceRegistration,std::move(req)});
}

void MainWindow::showMaintenanceRegistration(const gitdock::v1::MaintenanceRegistrationPreview &p){
    using namespace gitdock::v1;
    if(!p.has_query()||p.query().tree_id()!=repo_.tree_id()||p.query().selected_root()!=repo_.root()||!p.query().explicitly_read_local_scope()||
        !p.rechecked()||p.execution_allowed()||p.rows_size()>1024||p.include_count()>1024)return;
    const auto op=p.query().operation();if(op!=MAINT_REG_LIST&&op!=MAINT_REG_REGISTER&&op!=MAINT_REG_REMOVE)return;
    quint32 exact=0;for(int i=0;i<p.rows_size();++i){
        const auto &r=p.rows(i);
        if(r.ordinal()!=quint32(i+1)||r.classification()<MAINT_REG_EXACT_SELECTED||r.classification()>MAINT_REG_EMPTY)return;
        if(r.classification()==MAINT_REG_EXACT_SELECTED){if(r.repeated_exact_value()!=(exact!=0))return;++exact;}
    }
    if(exact!=p.exact_current_count())return;
    std::string expected;quint32 planned=exact;
    if(op==MAINT_REG_LIST)expected="list_only";
    else if(p.include_count()!=0)expected="blocked_include";
    else if(exact>1)expected="blocked_duplicate";
    else if(op==MAINT_REG_REGISTER&&exact==0){expected="local_add_preview";planned=1;}
    else if(op==MAINT_REG_REGISTER)expected="already_exact";
    else if(exact==1){expected="local_remove_preview";planned=0;}
    else expected="not_registered";
    if(p.disposition()!=expected||p.exact_planned_count()!=planned)return;
    const QMap<QString,QString> dispositions{
        {"list_only",tr("仅列表")},{"blocked_include",tr("包含未展开配置，禁止形成变更草案")},
        {"blocked_duplicate",tr("当前目录重复登记，禁止形成变更草案")},{"local_add_preview",tr("草案：新增此直接本地精确值")},
        {"already_exact",tr("当前目录已有精确登记；不新增")},{"local_remove_preview",tr("草案：移除此唯一直接本地精确值")},
        {"not_registered",tr("没有精确登记；不移除")}};
    const auto disposition=dispositions.value(text(p.disposition()));
    QDialog dialog(this);dialog.setWindowTitle(tr("本地注册变更复核"));auto *v=new QVBoxLayout(&dialog);
    v->addWidget(plain(tr("管理目录：%1\n直接本地 maintenance.repo 精确字节计数：%2 → %3\n%4")
        .arg(text(p.query().selected_root())).arg(exact).arg(planned).arg(disposition)));
    auto *rows=new QTableWidget(p.rows_size(),3);rows->setObjectName("maintenanceRegistrationRows");
    rows->setHorizontalHeaderLabels({tr("原记录顺序"),tr("值分类（脱敏）"),tr("重复")});rows->setEditTriggers(QAbstractItemView::NoEditTriggers);
    rows->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);v->addWidget(rows,1);
    QString receipt=tr("本地 maintenance.repo；%1；精确记录 %2 → %3；未展开 include %4。")
        .arg(disposition).arg(exact).arg(planned).arg(p.include_count());
    for(int i=0;i<p.rows_size();++i){
        const auto &r=p.rows(i);QString kind;
        switch(r.classification()){
            case MAINT_REG_EXACT_SELECTED:kind=tr("本仓库规范路径（精确值）");break;
            case MAINT_REG_OTHER_ABSOLUTE:kind=tr("其他绝对路径形值（身份未探测）");break;
            case MAINT_REG_RELATIVE_OR_INVALID:kind=tr("相对或无效形值（未探测）");break;
            case MAINT_REG_EMPTY:kind=tr("空值");break;
            default:return;
        }
        const auto repeated=r.repeated_exact_value()?tr("重复精确值"):tr("首个精确值");
        rows->setItem(i,0,new QTableWidgetItem(QString::number(r.ordinal())));rows->setItem(i,1,new QTableWidgetItem(kind));rows->setItem(i,2,new QTableWidgetItem(repeated));
        receipt+=tr("\n%1：%2；%3").arg(r.ordinal()).arg(kind,repeated);
    }
    v->addWidget(plain(tr("已复核当前直接本地记录。其他目录可能是别名或同一仓库，未解析、未扫描；Scalar 安装、全局登记与后台计划未知。草案不是授权，未启动 Scalar 或写入任何配置。")));
    auto *actions=new QHBoxLayout;v->addLayout(actions);auto *raw=new QPushButton(tr("原始输出（已脱敏记录）"));raw->setObjectName("maintenanceRegistrationRaw");actions->addWidget(raw);
    connect(raw,&QPushButton::clicked,&dialog,[&]{QMessageBox box(QMessageBox::Information,tr("原任务脱敏记录"),receipt,QMessageBox::Close,&dialog);box.setObjectName("maintenanceRegistrationRawReceipt");box.setTextFormat(Qt::PlainText);box.exec();});
    auto *close=new QPushButton(tr("取消 / 关闭（不保存）"));close->setObjectName("maintenanceRegistrationClose");actions->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    dialog.resize(780,590);dialog.exec();
}

namespace {
class BatchRepositoryPanel final : public QWidget {
    QString executable;QStringList paths;std::function<void()> closePanel;
    QPlainTextEdit *selectedPath=nullptr;QPushButton *copyPath=nullptr,*raw=nullptr,*run=nullptr;
    QLabel *selectedSummary=nullptr,*status=nullptr,*checkedCount=nullptr;QTableWidget *table=nullptr;QCheckBox *keepGoing=nullptr;
    std::unique_ptr<CoreClient> client;QTimer deadline;QElapsedTimer elapsed;
    QVector<int> rows;int position=0,current=-1;bool running=false;quint64 epoch=0,requestId=0;
    gitdock::v1::Repository observed;
    std::function<void()> refreshSelected,updateRun,next;std::function<bool(gitdock::v1::Request&)> transfer;std::function<void(bool,const QString&)> finish;
public:
    BatchRepositoryPanel(const QString &gitPath,QStringList selectedPaths,std::function<void()> close,bool persistent,QWidget *parent)
        :QWidget(parent),executable(gitPath),paths(std::move(selectedPaths)),closePanel(std::move(close)){
    setObjectName("batchRepositoryPanel");auto *v=new QVBoxLayout(this);v->setContentsMargins(16,16,16,16);v->setSpacing(10);
    auto *heading=plain(tr("批量检查 · 仅选定仓库"));heading->setObjectName("title");
    if(persistent){auto *top=new QHBoxLayout;top->addWidget(heading);auto *readOnly=plain(tr("只读预览"));readOnly->setProperty("queryReadOnly",true);top->addWidget(readOnly);top->addStretch();v->addLayout(top);}else v->addWidget(heading);
    auto *split=new QSplitter(Qt::Horizontal,this);split->setObjectName("batchRepositorySplit");split->setChildrenCollapsible(false);v->addWidget(split,1);
    auto *left=new QWidget(split);auto *conditions=new QVBoxLayout(left);conditions->setContentsMargins(8,6,8,6);conditions->setSpacing(8);left->setMinimumWidth(persistent?220:250);
    auto *conditionTitle=plain(tr("查询条件"));conditionTitle->setObjectName("section");conditions->addWidget(conditionTitle);
    conditions->addWidget(plain(tr("目录来源：最近仓库（显式勾选）")));
    conditions->addWidget(plain(executable.isEmpty()?tr("尚无通过握手的 Git。请先打开可信仓库。"):tr("使用已验证 Git")));
    auto *gitField=new QLineEdit(left);gitField->setObjectName("batchRepositoryExecutable");gitField->setReadOnly(true);gitField->setText(executable);gitField->setAccessibleDescription(executable);gitField->setToolTip(QStringLiteral("<qt>%1</qt>").arg(executable.toHtmlEscaped()));gitField->setCursorPosition(0);gitField->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);conditions->addWidget(gitField);
    keepGoing=new QCheckBox(tr("出错后继续"));keepGoing->setObjectName("batchRepositoryContinue");conditions->addWidget(keepGoing);
    checkedCount=plain(tr("已勾选 0 个仓库"));checkedCount->setObjectName("batchRepositoryCheckedCount");conditions->addWidget(checkedCount);
    auto *hint=plain(tr("每个目录使用独立只读核心；支持时读取有界原始状态。未读取全局注册配置，不运行 for-each-repo 或维护任务。"));hint->setObjectName("info");conditions->addWidget(hint);
    auto *selectedTitle=plain(tr("高亮目录 · 精确路径"));selectedTitle->setObjectName("section");conditions->addWidget(selectedTitle);
    // Highlighting is inspection only and never checks the row. Native Open
    // still consumes the original exact path held in the immutable path list.
    selectedPath=new QPlainTextEdit(left);selectedPath->setObjectName("batchRepositorySelectedPath");selectedPath->setReadOnly(true);selectedPath->setMaximumHeight(92);selectedPath->setMinimumHeight(72);selectedPath->setPlaceholderText(tr("选择结果行查看完整目录"));selectedPath->setWordWrapMode(QTextOption::WrapAnywhere);conditions->addWidget(selectedPath);
    copyPath=new QPushButton(tr("复制完整目录"));copyPath->setObjectName("batchRepositoryCopyPath");copyPath->setAutoDefault(false);copyPath->setEnabled(false);conditions->addWidget(copyPath);conditions->addStretch();
    if(persistent){auto *conditionsScroll=new QScrollArea;conditionsScroll->setObjectName("batchRepositoryConditionsScroll");conditionsScroll->setWidgetResizable(true);conditionsScroll->setFrameShape(QFrame::NoFrame);conditionsScroll->setMinimumWidth(220);conditionsScroll->setWidget(left);split->addWidget(conditionsScroll);}else split->addWidget(left);
    auto *right=new QWidget(split);auto *results=new QVBoxLayout(right);results->setContentsMargins(8,6,8,6);results->setSpacing(8);right->setMinimumWidth(persistent?260:620);
    auto *resultTitle=plain(tr("检查结果"));resultTitle->setObjectName("section");results->addWidget(resultTitle);
    table=new QTableWidget(0,5,right);table->setObjectName("batchRepositoryResults");table->setHorizontalHeaderLabels({tr("仓库 / 选定目录"),tr("分支"),tr("工作区 / 暂存摘要"),tr("结果"),tr("耗时 ms")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);table->setTextElideMode(Qt::ElideMiddle);table->setWordWrap(true);table->setShowGrid(false);table->verticalHeader()->hide();table->verticalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);
    auto *header=table->horizontalHeader();header->setSectionResizeMode(0,QHeaderView::Interactive);header->setSectionResizeMode(1,QHeaderView::Interactive);header->setSectionResizeMode(2,QHeaderView::Stretch);header->setSectionResizeMode(3,QHeaderView::ResizeToContents);header->setSectionResizeMode(4,QHeaderView::ResizeToContents);table->setColumnWidth(0,190);table->setColumnWidth(1,135);
    results->addWidget(table,1);
    QStringList displayNames;QList<QStringList> parts;for(const auto &path:paths)parts.append(QDir::fromNativeSeparators(path).split('/',Qt::SkipEmptyParts));
    for(int i=0;i<paths.size();++i){
        const auto &segments=parts[i];QString display=segments.isEmpty()?paths[i]:segments.last();
        // A basename is concise; same-basename rows receive the shortest
        // distinguishing parent suffix. Display is never a path authority.
        for(int n=1;n<=segments.size();++n){
            const auto suffix=segments.mid(segments.size()-n).join('/');bool unique=true;
            for(int j=0;j<parts.size();++j)if(i!=j&&parts[j].size()>=n&&parts[j].mid(parts[j].size()-n).join('/')==suffix){unique=false;break;}
            if(unique){if(n>1)display=segments.last()+tr(" · %1").arg(segments.mid(segments.size()-n,n-1).join('/'));break;}
            if(n==segments.size())display+=tr(" · 目录 %1").arg(i+1);
        }
        display.replace('\r',QStringLiteral("\\r")).replace('\n',QStringLiteral("\\n")).replace('\t',QStringLiteral("\\t"));
        // Keep even unusual normalized display collisions distinguishable.
        while(displayNames.contains(display))display+=tr(" · 目录 %1").arg(i+1);
        displayNames.append(display);
        const int row=table->rowCount();table->insertRow(row);auto *pick=new QTableWidgetItem(display);pick->setFlags(Qt::ItemIsEnabled|Qt::ItemIsSelectable|Qt::ItemIsUserCheckable);pick->setCheckState(Qt::Unchecked);pick->setData(Qt::UserRole,paths[i]);pick->setData(Qt::AccessibleTextRole,paths[i]);pick->setToolTip(QStringLiteral("<qt>%1</qt>").arg(paths[i].toHtmlEscaped()));table->setItem(row,0,pick);
        for(int col=1;col<5;++col)table->setItem(row,col,new QTableWidgetItem(tr("未检查")));
    }
    selectedSummary=plain(tr("尚未高亮结果行。"));selectedSummary->setObjectName("batchRepositorySelectedSummary");selectedSummary->setProperty("semanticInfo",true);results->addWidget(selectedSummary);
    split->addWidget(right);split->setStretchFactor(0,0);split->setStretchFactor(1,1);split->setSizes(persistent?QList<int>{430,650}:QList<int>{290,840});
    status=plain(tr("请选择仓库。"));status->setObjectName("batchRepositoryStatus");v->addWidget(status);
    if(persistent){auto *preview=plain(tr("固定只读流程：打开所选仓库 → 暂存摘要 → 有界原始状态"));preview->setObjectName("batchRepositoryCommandScope");preview->setProperty("commandPreview",true);v->addWidget(preview);}
    auto *actions=new QHBoxLayout;v->addLayout(actions);raw=new QPushButton(tr("原始输出（已脱敏）"));raw->setObjectName("batchRepositoryRaw");raw->setAutoDefault(false);raw->setEnabled(false);actions->addWidget(raw);actions->addStretch();
    auto *cancel=new QPushButton(tr("取消 / 关闭"));cancel->setObjectName("batchRepositoryClose");cancel->setAutoDefault(false);actions->addWidget(cancel);
    run=new QPushButton(tr("确认信任并检查选定仓库"));run->setObjectName("batchRepositoryRun");run->setProperty("primary",true);run->setAutoDefault(false);actions->addWidget(run);
    refreshSelected=[this]{const int row=table->currentRow();const bool valid=row>=0&&row<paths.size()&&table->item(row,0)&&table->item(row,0)->data(Qt::UserRole).toString()==paths[row];
        selectedPath->setPlainText(valid?paths[row]:QString{});selectedPath->setAccessibleDescription(valid?paths[row]:QString{});copyPath->setEnabled(valid);raw->setEnabled(valid&&!table->item(row,3)->data(Qt::UserRole).toString().isEmpty());
        selectedSummary->setText(valid?tr("分支：%1\n工作区 / 暂存：%2\n结果：%3 · 耗时 ms：%4").arg(table->item(row,1)->text(),table->item(row,2)->text(),table->item(row,3)->text(),table->item(row,4)->text()):tr("尚未高亮结果行。"));
    };
    connect(table,&QTableWidget::currentCellChanged,this,[this](int,int,int,int){refreshSelected();});
    connect(copyPath,&QPushButton::clicked,this,[this]{const int row=table->currentRow();if(row>=0&&row<paths.size()&&table->item(row,0)->data(Qt::UserRole).toString()==paths[row])QApplication::clipboard()->setText(paths[row]);});
    connect(raw,&QPushButton::clicked,this,[this]{const int row=table->currentRow();if(row<0||row>=paths.size())return;const auto content=table->item(row,3)->data(Qt::UserRole).toString();if(content.isEmpty())return;QMessageBox receipt(QMessageBox::Information,tr("原任务脱敏输出"),content,QMessageBox::Close,this);receipt.setTextFormat(Qt::PlainText);receipt.exec();});
    deadline.setSingleShot(true);
    updateRun=[this]{int checked=0;for(int i=0;i<table->rowCount();++i)if(table->item(i,0)->checkState()==Qt::Checked)++checked;checkedCount->setText(tr("已勾选 %1 / %2 个仓库").arg(checked).arg(paths.size()));run->setEnabled(!running&&!executable.isEmpty()&&checked>0);};
    transfer=[this](gitdock::v1::Request &r){r.set_request_id(++requestId);r.set_generation(epoch);return client&&client->send(r);};
    finish=[this](bool ok,const QString &result){
        if(!running||current<0)return;
        deadline.stop();table->item(current,3)->setText(result);table->item(current,4)->setText(QString::number(elapsed.elapsed()));
        table->item(current,3)->setData(Qt::UserRole,tr("结果：%1\n分支：%2\n观察：%3\n耗时 ms：%4").arg(result,table->item(current,1)->text(),table->item(current,2)->text(),table->item(current,4)->text()));
        table->item(current,3)->setForeground(QColor(ok?"#164FEB":"#B54708"));
        if(table->currentRow()==current)refreshSelected();
        current=-1;if(client)client->closeSession();
        if(!ok&&!keepGoing->isChecked())position=rows.size();
        const auto token=epoch;QTimer::singleShot(0,this,[this,token]{if(running&&epoch==token)next();});
    };
    next=[this]{
        client.reset();
        if(position>=rows.size()){running=false;current=-1;table->setEnabled(true);keepGoing->setEnabled(true);status->setText(tr("检查结束。可重新选择失败项重试；未检查项保留原结果。"));updateRun();return;}
        current=rows[position++];const auto path=paths[current];table->item(current,1)->setText(tr("未知"));table->item(current,2)->setText(tr("未知"));table->item(current,3)->setText(tr("检查中"));table->item(current,3)->setForeground(QColor("#53637F"));table->item(current,3)->setData(Qt::UserRole,QVariant());if(table->currentRow()==current)raw->setEnabled(false);table->item(current,4)->setText("—");elapsed.restart();observed.Clear();requestId=0;++epoch;
        if(!QFileInfo(path).isDir()||!QFileInfo(path).isAbsolute()){finish(false,tr("目录不可达"));return;}
        const auto canonical=batchCanonicalPath(path);
        if(canonical.isEmpty()){finish(false,tr("目录身份已变化或不可达"));return;}
        client=std::make_unique<CoreClient>();const auto token=epoch;
        connect(client.get(),&CoreClient::online,this,[this,token]{if(!running||current<0||token!=epoch)return;gitdock::v1::Request r;r.mutable_hello()->set_major(1);r.mutable_hello()->set_git_executable(executable.toStdString());if(!transfer(r))finish(false,tr("核心握手失败"));});
        connect(client.get(),&CoreClient::offline,this,[this,token](const QString &){if(running&&current>=0&&token==epoch)finish(false,tr("核心离线"));});
        connect(client.get(),&CoreClient::response,this,[this,token,canonical](const gitdock::v1::Response &r){
            if(!running||current<0||epoch!=token)return;
            if(r.generation()!=epoch||r.request_id()!=requestId){finish(false,tr("响应不匹配"));return;}
            if(r.has_failure()){
                if(requestId==4&&(r.failure().code()==gitdock::v1::UNSUPPORTED||r.failure().code()==gitdock::v1::RESOURCE_LIMIT)){
                    table->item(current,2)->setText(table->item(current,2)->text()+tr("（安全条件不支持 / 超限）"));finish(true,tr("索引摘要成功"));return;
                }
                finish(false,tr("查询失败（代码 %1）").arg(r.failure().code()));return;
            }
            if(requestId==1&&r.has_hello()&&r.hello().major()==1&&r.hello().read_only()){
                gitdock::v1::Request q;q.mutable_open()->set_directory(canonical.toStdString());q.mutable_open()->set_trusted(true);if(!transfer(q))finish(false,tr("打开请求失败"));return;
            }
            if(requestId==2&&r.has_repository()){
                observed=r.repository();if(observed.tree_id().empty()||batchCanonicalPath(text(observed.root()))!=canonical){finish(false,tr("仓库根目录不匹配"));return;}
                table->item(current,1)->setText(observed.head_ref().empty()?tr("分离 HEAD"):text(observed.head_ref()));
                if(observed.bare()){table->item(current,2)->setText(tr("裸仓库无工作区"));finish(true,tr("仅仓库元数据"));return;}
                gitdock::v1::Request q;q.mutable_staged()->set_tree_id(observed.tree_id());if(!transfer(q))finish(false,tr("暂存请求失败"));return;
            }
            if(requestId==3&&r.has_staged()&&r.staged().tree_id()==observed.tree_id()&&r.staged().head_oid()==observed.head_oid()&&r.staged().snapshot_id().size()==64&&r.staged().files_size()<=1000){
                table->item(current,2)->setText(tr("%1 条暂存变更；实时工作树未知").arg(r.staged().files_size()));
                gitdock::v1::Request q;auto *check=q.mutable_ordinary_batch_status();check->set_tree_id(observed.tree_id());check->set_head_oid(observed.head_oid());check->set_explicitly_read_selected_repository(true);
                if(!transfer(q))finish(false,tr("工作区请求失败"));return;
            }
            if(requestId==4&&r.has_ordinary_batch_status()){
                const auto &v=r.ordinary_batch_status();
                if(v.tree_id()==observed.tree_id()&&v.head_oid()==observed.head_oid()&&v.object_format()==observed.object_format()&&v.independently_rechecked()&&v.tracked_count()<=32&&v.staged_count()<=512&&v.modified_count()+quint64(v.missing_count())<=v.tracked_count()&&v.untracked_count()<=128){
                    table->item(current,2)->setText(tr("暂存 %1；原始修改 %2；缺失 %3；未跟踪 %4").arg(v.staged_count()).arg(v.modified_count()).arg(v.missing_count()).arg(v.untracked_count()));finish(true,tr("有界原始状态成功"));return;
                }
            }
            finish(false,tr("响应内容不匹配"));
        });
        deadline.start(30000);client->start();
    };
    connect(&deadline,&QTimer::timeout,this,[this]{finish(false,tr("查询超时"));});
    connect(table,&QTableWidget::itemChanged,this,[this](QTableWidgetItem *item){
        if(item->column()==0&&running){
            running=false;++epoch;deadline.stop();
            if(current>=0){table->item(current,1)->setText(tr("未知"));table->item(current,2)->setText(tr("未知"));table->item(current,3)->setText(tr("选择变化，已取消"));table->item(current,4)->setText("—");current=-1;}
            if(client)client->closeSession();keepGoing->setEnabled(true);
            status->setText(tr("已更换选择；原查询失效，确认新选择后重新开始。已结算结果保留。"));
        }
        if(item->row()==table->currentRow())refreshSelected();
        updateRun();
    });
    connect(run,&QPushButton::clicked,this,[this]{
        if(running||executable.isEmpty())return;rows.clear();for(int i=0;i<table->rowCount();++i)if(table->item(i,0)->checkState()==Qt::Checked)rows.append(i);
        if(rows.isEmpty())return;position=0;running=true;keepGoing->setEnabled(false);run->setEnabled(false);status->setText(tr("仅查询选定目录。"));next();
    });
    connect(cancel,&QPushButton::clicked,this,[this]{closePanel();});
    updateRun();
    }
    ~BatchRepositoryPanel() override{retire();}
    void retire(){running=false;++epoch;deadline.stop();if(client){client->disconnect(this);client->closeSession();client.reset();}}
};
}
QStringList MainWindow::batchRepositoryPaths() const{
    QStringList paths;for(int i=0;i<recents_->rowCount()&&paths.size()<20;++i){const auto *item=recents_->item(i,0);if(!item)continue;const auto path=item->data(Qt::UserRole).toString();if(path.isEmpty()||paths.contains(path))continue;paths.append(path);}return paths;
}
void MainWindow::showBatchCheck(){
    if(active_)return;
    QDialog dialog(this);dialog.setObjectName("batchRepositoryDialog");dialog.setWindowTitle(tr("批量检查仓库"));auto *layout=new QVBoxLayout(&dialog);layout->setContentsMargins(0,0,0,0);
    auto *panel=new BatchRepositoryPanel(handshaken_?observedGitPath_:QString(),batchRepositoryPaths(),[&]{dialog.reject();},false,&dialog);
    layout->addWidget(panel);dialog.resize(1180,650);dialog.exec();panel->retire();
}
void MainWindow::buildBatchCheckPage(){
    batchPage_=new QWidget;batchPage_->setObjectName("batchRepositoryPage");batchPage_->setAccessibleName(tr("批量检查仓库"));auto *layout=new QVBoxLayout(batchPage_);layout->setContentsMargins(0,0,0,0);pages_->addWidget(batchPage_);
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{
        if(pages_->currentWidget()!=batchPage_&&batchPanel_){auto *panel=static_cast<BatchRepositoryPanel*>(batchPanel_);panel->retire();batchPage_->layout()->removeWidget(panel);panel->hide();panel->deleteLater();batchPanel_=nullptr;}
    });
}
void MainWindow::openBatchCheckPage(){
    if(active_||!batchPage_||pages_->currentWidget()==batchPage_)return;
    leavePreview();
    auto *panel=new BatchRepositoryPanel(handshaken_?observedGitPath_:QString(),batchRepositoryPaths(),[this]{pages_->setCurrentWidget(hasRepo_?historyPage_:recentPage_);},true,batchPage_);
    batchPanel_=panel;batchPage_->layout()->addWidget(panel);pages_->setCurrentWidget(batchPage_);
}

void MainWindow::openConfigDraft(){
    if(!hasRepo_||active_)return;
    const auto tree=repo_.tree_id();const auto gen=generation_;
    QDialog dialog(this);dialog.setWindowTitle(tr("本地配置编辑草稿"));dialog.setObjectName("configDraftEditor");auto *v=new QVBoxLayout(&dialog);
    v->addWidget(plain(tr("仓库配置 · git config\n作用域：当前仓库直接本地配置。不会修改全局配置或展开 include。此处仅预览拟议变更，不保存或执行。")));
    auto *split=new QSplitter(Qt::Horizontal,&dialog);split->setObjectName("configDraftSplit");split->setChildrenCollapsible(false);
    auto *sources=new QWidget(split);auto *sourceLayout=new QVBoxLayout(sources);sourceLayout->setContentsMargins(0,0,4,0);
    sourceLayout->addWidget(plain(tr("配置来源 · 尚未核对")));
    auto *scopeTable=configScopeTable(sources,tr("待核对（值不披露）"),tr("唯一拟议目标"));
    sourceLayout->addWidget(scopeTable,1);
    sourceLayout->addWidget(plain(tr("本机有效优先级和继承值未知。表格选择不改变编辑作用域；这里只会读取当前仓库的直接记录，不是完整配置链。")));
    auto *editor=new QWidget(split);auto *editLayout=new QVBoxLayout(editor);editLayout->setContentsMargins(4,0,0,0);
    editLayout->addWidget(plain(tr("编辑配置（仅草稿）")));
    auto *key=new QComboBox;key->setObjectName("draftConfigTarget");key->setAccessibleName(tr("配置项"));
    key->addItem("pull.rebase",gitdock::v1::CONFIG_DRAFT_PULL_REBASE);key->addItem("user.name",gitdock::v1::CONFIG_DRAFT_USER_NAME);
    key->addItem("user.email",gitdock::v1::CONFIG_DRAFT_USER_EMAIL);key->addItem("commit.gpgsign",gitdock::v1::CONFIG_DRAFT_SIGNING);
    key->addItem(tr("alias.<name>"),gitdock::v1::CONFIG_DRAFT_ALIAS);
    auto *alias=new QLineEdit;alias->setObjectName("draftAliasName");alias->setMaxLength(64);alias->setPlaceholderText(tr("别名名（字母开头，只含字母、数字、连字符）"));
    auto *candidate=new QLineEdit;candidate->setObjectName("draftConfigValue");candidate->setAccessibleName(tr("拟议本地值"));candidate->setMaxLength(1024);candidate->setPlaceholderText(tr("拟议设定值（不回显在结果中）"));
    auto *local=new QCheckBox(tr("仅本仓库（直接本地）"));local->setObjectName("draftConfigLocalOnly");local->setChecked(true);local->setEnabled(false);
    auto *remove=new QCheckBox(tr("拟议移除该键的所有本地记录"));remove->setObjectName("draftConfigRemove");
    auto *hint=plain(QString());hint->setObjectName("draftConfigHint");
    editLayout->addWidget(plain(tr("配置项")));editLayout->addWidget(key);editLayout->addWidget(alias);
    editLayout->addWidget(plain(tr("拟议本地值（不会预填未知旧值）")));editLayout->addWidget(candidate);
    editLayout->addWidget(local);editLayout->addWidget(remove);editLayout->addWidget(hint);editLayout->addStretch();
    split->addWidget(sources);split->addWidget(editor);split->setStretchFactor(0,3);split->setStretchFactor(1,2);split->setSizes({540,360});v->addWidget(split,1);
    auto *args=plain(QString());args->setObjectName("draftConfigActionPreview");v->addWidget(args);
    auto *actions=new QHBoxLayout;v->addLayout(actions);auto *review=new QPushButton(tr("核对只读草稿"));review->setObjectName("draftConfigReview");auto *compare=new QPushButton(tr("观察直接布尔值与草稿"));compare->setObjectName("draftConfigCompareBoolean");compare->setToolTip(tr("仅直接本地 pull.rebase / commit.gpgsign 的字面 true、false、空值；其他值隐藏，不读取全局、不保存。"));auto *cancel=new QPushButton(tr("取消"));cancel->setObjectName("draftConfigCancel");auto *save=new QPushButton(tr("保存配置（未开放）"));save->setObjectName("draftConfigSaveBlocked");save->setEnabled(false);review->setAutoDefault(false);compare->setAutoDefault(false);cancel->setAutoDefault(false);save->setAutoDefault(false);actions->addStretch();actions->addWidget(review);actions->addWidget(compare);actions->addWidget(cancel);actions->addWidget(save);
    auto refresh=[&]{const auto kind=key->currentData().toInt();const bool isAlias=kind==gitdock::v1::CONFIG_DRAFT_ALIAS;alias->setVisible(isAlias);candidate->setEnabled(!remove->isChecked());
        hint->setText(remove->isChecked()?tr("拟议删除本地覆盖；继承值及全局来源仍未知。"):isAlias?tr("只检查别名首词关联与可能外部程序风险；任何命令都不运行。"):kind==gitdock::v1::CONFIG_DRAFT_PULL_REBASE||kind==gitdock::v1::CONFIG_DRAFT_SIGNING?tr("支持布尔值 true / false。"):tr("身份不能空白或包含控制字符；邮箱需有效基本地址形态。"));
        args->setText(remove->isChecked()?tr("拟议操作：仅本仓库 · 移除所选键的所有记录。不会执行。"):tr("拟议操作：仅本仓库 · 设定所选键。值不在命令预览中回显。不会执行。"));
        review->setEnabled((!isAlias||!alias->text().isEmpty())&&(remove->isChecked()||!candidate->text().trimmed().isEmpty()));
        const bool boolean=kind==gitdock::v1::CONFIG_DRAFT_PULL_REBASE||kind==gitdock::v1::CONFIG_DRAFT_SIGNING;
        compare->setVisible(boolean);compare->setEnabled(boolean&&(remove->isChecked()||candidate->text()==QStringLiteral("true")||candidate->text()==QStringLiteral("false")));
    };
    connect(key,qOverload<int>(&QComboBox::currentIndexChanged),&dialog,refresh);connect(alias,&QLineEdit::textChanged,&dialog,refresh);connect(candidate,&QLineEdit::textChanged,&dialog,refresh);connect(remove,&QCheckBox::toggled,&dialog,refresh);
    bool compareRequested=false;connect(compare,&QPushButton::clicked,&dialog,[&]{if(compare->isEnabled()){compareRequested=true;dialog.accept();}});
    connect(review,&QPushButton::clicked,&dialog,&QDialog::accept);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);refresh();dialog.resize(990,560);
    if(dialog.exec()!=QDialog::Accepted||active_||!hasRepo_||repo_.tree_id()!=tree||generation_!=gen)return;
    gitdock::v1::Request r;auto *q=r.mutable_config_draft();q->set_tree_id(tree);q->set_target(static_cast<gitdock::v1::ConfigDraftTarget>(key->currentData().toInt()));q->set_remove(remove->isChecked());
    if(q->target()==gitdock::v1::CONFIG_DRAFT_ALIAS)q->set_alias_name(alias->text().toStdString());
    if(!q->remove())q->set_candidate(candidate->text().toStdString());
    q->set_explicitly_compare_direct_boolean(compareRequested);
    leavePreview();pages_->setCurrentWidget(historyPage_);queue({Kind::ConfigDraft,std::move(r)});
}

void MainWindow::showConfigDraft(const gitdock::v1::ConfigDraftPreview &p,const gitdock::v1::ConfigDraftQuery &query){
    using namespace gitdock::v1;
    if(p.current_empty_count()>p.current_count()||p.planned_count()!=quint32(!p.remove()))return;
    const bool compare=p.explicitly_compare_direct_boolean();const bool previous=p.previous_observation_request_id()!=0;
    const auto generation=generation_;
    auto validValues=[](const auto &values){return values.size()<=128&&std::all_of(values.begin(),values.end(),[](int n){return n>=DIRECT_BOOLEAN_TRUE&&n<=DIRECT_BOOLEAN_OTHER_HIDDEN;});};
    if(compare){
        if((p.target()!=CONFIG_DRAFT_PULL_REBASE&&p.target()!=CONFIG_DRAFT_SIGNING)||!p.observation_request_id()||
           !validValues(p.current_boolean_values())||!validValues(p.previous_boolean_values())||p.current_boolean_values_size()!=static_cast<int>(p.current_count())||
           std::count(p.current_boolean_values().begin(),p.current_boolean_values().end(),DIRECT_BOOLEAN_EMPTY)!=static_cast<int>(p.current_empty_count())||
           (!previous&&(p.observation_changed()||p.previous_boolean_values_size()))){offline(tr("直接布尔配置观察不一致，请重新打开仓库。"));return;}
    }else if(p.observation_request_id()||previous||p.observation_changed()||p.current_boolean_values_size()||p.previous_boolean_values_size()){
        offline(tr("未请求的配置值观察；请重新打开仓库。"));return;
    }
    QDialog dialog(this);dialog.setWindowTitle(tr("本地配置草稿复核"));dialog.setObjectName("configDraftResult");auto *v=new QVBoxLayout(&dialog);
    const QStringList labels={"?", "pull.rebase", "user.name", "user.email", "commit.gpgsign", "alias"};
    const auto kind=int(p.target());if(kind<=0||kind>=labels.size())return;
    v->addWidget(plain(tr("目标：%1 · 直接本地配置\n核对时记录 %2 条（空值 %3 条），拟议记录 %4 条。%6 未展开 include %5 条。")
        .arg(labels[kind]).arg(p.current_count()).arg(p.current_empty_count()).arg(p.planned_count()).arg(p.include_count()).arg(compare?tr("仅已明确请求的字面布尔值见下方。"):tr("值未披露。"))));
    auto *table=configScopeTable(&dialog,(compare?tr("%1 条（空值 %2 条；字面布尔值见对照）"):tr("%1 条（空值 %2 条；值已隐藏）")).arg(p.current_count()).arg(p.current_empty_count()),
        tr("草稿：%1 → %2 条；未保存").arg(p.current_count()).arg(p.planned_count()));
    v->addWidget(table,1);
    if(p.remove())v->addWidget(plain(tr("移除覆盖草稿：若未来执行，直接本地记录拟为零。实际继承值及来源未读取；不能确定移除后的生效值。")));
    if(p.current_count()>1)v->addWidget(plain(tr("存在多值记录。拟议替换为单值或全部移除；尚未获得逐项写入授权。")));
    if(p.target()==gitdock::v1::CONFIG_DRAFT_ALIAS&&!p.remove()){
        v->addWidget(plain(p.alias_shell_like()?tr("高风险：拟议首词链可能调用外部解释器。"):tr("未在已识别首词链发现 !；这不表示可安全执行。")));
        if(p.alias_cycle_possible())v->addWidget(plain(tr("检测到可能的别名循环；不得自动展开或试跑。")));
        if(p.alias_expansion_unknown())v->addWidget(plain(tr("存在未知、含引号、多值或未展开配置，不能确定完整别名展开。")));
    }
    if(compare){
        auto *state=plain(previous?(p.observation_changed()?tr("配置文件外部变化：已停止保存；原观察失效。请比较当前观察与原草稿。"):tr("重新观察：配置文件身份及内容与上次观察一致。仍未保存。")):tr("已观察直接本地字面布尔值；未读取有效继承值，保存未开放。"));state->setObjectName("draftConfigCompareState");v->addWidget(state);
        auto *compareTable=new QTableWidget(3,2,&dialog);compareTable->setObjectName("draftConfigBooleanComparison");compareTable->setHorizontalHeaderLabels({tr("对照时间 / 范围"),tr("直接值（按观察顺序）")});compareTable->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);compareTable->setEditTriggers(QAbstractItemView::NoEditTriggers);compareTable->setWordWrap(true);
        auto values=[&](const auto &list){QStringList out;for(const auto n:list){switch(n){case DIRECT_BOOLEAN_TRUE:out<<QStringLiteral("true");break;case DIRECT_BOOLEAN_FALSE:out<<QStringLiteral("false");break;case DIRECT_BOOLEAN_EMPTY:out<<tr("空值");break;case DIRECT_BOOLEAN_OTHER_HIDDEN:out<<tr("其他（已隐藏）");break;default:break;}}return out.isEmpty()?tr("未设置"):out.join(QStringLiteral(" / "));};
        const QStringList rowNames={tr("上次直接观察"),tr("当前直接观察"),tr("拟议本地草稿")};
        const QStringList rowValues={previous?values(p.previous_boolean_values()):tr("尚无"),values(p.current_boolean_values()),p.remove()?tr("移除本地覆盖（拟议）"):text(query.candidate())};
        for(int i=0;i<3;++i){compareTable->setItem(i,0,new QTableWidgetItem(rowNames[i]));auto *item=new QTableWidgetItem(rowValues[i]);item->setToolTip(rowValues[i]);compareTable->setItem(i,1,item);}v->addWidget(compareTable,1);
    }
    v->addWidget(plain(tr("当前是只读草稿，不是保存结果、写入权限或当前生效值。即使统计相同也不代表配置值未改变；重新核对可读取新快照。")));
    auto *actions=new QHBoxLayout;v->addLayout(actions);actions->addStretch();bool compareAgain=false;
    if(compare){auto *again=new QPushButton(tr("重新观察并比较（只读）"));again->setObjectName("draftConfigCompareAgain");actions->addWidget(again);connect(again,&QPushButton::clicked,&dialog,[&]{compareAgain=true;dialog.accept();});}
    auto *close=new QPushButton(tr("关闭（不保存）"));close->setObjectName("draftConfigResultClose");actions->addWidget(close);
    auto *save=new QPushButton(tr("保存配置（未开放）"));save->setObjectName("draftConfigSaveBlocked");save->setEnabled(false);actions->addWidget(save);
    connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.resize(950,compare?700:510);
    if(dialog.exec()==QDialog::Accepted&&compareAgain&&hasRepo_&&!active_&&generation_==generation&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){
        Request r;*r.mutable_config_draft()=query;r.mutable_config_draft()->set_previous_observation_request_id(p.observation_request_id());queue({Kind::ConfigDraft,std::move(r)});
    }
}
