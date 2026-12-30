#include "TaskAudit.h"
#include <google/protobuf/descriptor.h>
#include <QApplication>
#include <QClipboard>
#include <QComboBox>
#include <QCryptographicHash>
#include <QDateTime>
#include <QDialog>
#include <QHeaderView>
#include <QHBoxLayout>
#include <QLabel>
#include <QMessageBox>
#include <QPushButton>
#include <QSettings>
#include <QTableWidget>
#include <QTimer>
#include <QUuid>
#include <QVariantMap>
#include <QVBoxLayout>
#include <algorithm>
#include <optional>
namespace {
constexpr int Limit=256;
const auto Group=QStringLiteral("taskAuditV1");
QString tr(const char *s){return QObject::tr(s);}
qint64 now(){return QDateTime::currentMSecsSinceEpoch();}
bool digest(const QString &s){
    return s.size()==64&&std::all_of(s.begin(),s.end(),[](QChar c){return (c>='0'&&c<='9')||(c>='a'&&c<='f');});
}
QString id(){return QUuid::createUuid().toString(QUuid::WithoutBraces);}
bool validId(const QString &s){return s.size()==36&&!QUuid(s).isNull()&&QUuid(s).toString(QUuid::WithoutBraces)==s;}
const google::protobuf::FieldDescriptor *field(int n){
    const auto *f=gitdock::v1::Request::descriptor()->FindFieldByNumber(n);
    return f&&f->containing_oneof()&&f->containing_oneof()->name()=="action"?f:nullptr;
}
QString fixedAction(int n){
    const auto *f=field(n);return f?QString::fromStdString(f->name()):QString{};
}
bool validState(int n){return n>=TaskAudit::Submitted&&n<=TaskAudit::Unknown;}
QVariantMap encode(const TaskAudit::Record &r){
    return {{"repository",r.repository},{"tree",r.tree},{"request",QVariant::fromValue(r.request)},{"generation",QVariant::fromValue(r.generation)},
        {"action",r.action},{"state",r.state},{"error",r.error},{"started",r.started},{"finished",r.finished}};
}
std::optional<TaskAudit::Record> decode(const QString &id,const QVariantMap &v){
    TaskAudit::Record r;r.id=id;r.repository=v.value("repository").toString();r.tree=v.value("tree").toString();
    r.request=v.value("request").toULongLong();r.generation=v.value("generation").toULongLong();
    r.action=v.value("action").toInt();r.state=v.value("state").toInt();r.error=v.value("error").toInt();
    r.started=v.value("started").toLongLong();r.finished=v.value("finished").toLongLong();
    if(!validId(id)||!digest(r.repository)||!digest(r.tree)||!r.request||!r.generation||!field(r.action)||
       !validState(r.state)||r.error<0||r.error>12||r.started<=0||r.finished<0)return std::nullopt;
    // Other or previous process may still be running. Never mark it completed
    // or offer cancellation based only on a stale, persisted status.
    if(r.state==TaskAudit::Submitted||r.state==TaskAudit::CancelRequested)r.state=TaskAudit::Unknown;
    return r;
}
QString shortScope(const QString &s){return s.isEmpty()?tr("未绑定"):s.left(12);}
QString elapsed(const TaskAudit::Record &r){
    if(!r.finished&&r.state==TaskAudit::Unknown)return tr("未核实");
    return QString::number(std::max<qint64>(0,(r.finished?r.finished:now())-r.started))+tr(" 毫秒");
}
}
TaskAudit::TaskAudit()=default;
QString TaskAudit::scope(const std::string &raw){
    return QString::fromLatin1(QCryptographicHash::hash(QByteArray("gitdock-task-audit-v1:")+QByteArray::fromStdString(raw),QCryptographicHash::Sha256).toHex());
}
bool TaskAudit::retentionEnabled() const {QSettings s;s.sync();return s.value(Group+"/enabled",false).toBool();}
bool TaskAudit::setRetention(bool enabled){
    QSettings s;
    s.setValue(Group+"/enabled",enabled);
    if(!enabled)s.remove(Group+"/records");
    s.sync();storageError_=s.status()!=QSettings::NoError;
    if(!storageError_&&enabled){for(const auto &r:current_)persist(r);}
    return !storageError_;
}
void TaskAudit::persist(const Record &r){
    if(!digest(r.repository)||!digest(r.tree)||!retentionEnabled())return;
    QSettings s;s.beginGroup(Group+"/records");s.setValue(r.id,encode(r));
    // Bounded retention, no shared array read-modify-write. Each record has
    // a unique key. Invalid/unknown entries are never rendered as raw data.
    const auto keys=s.childKeys();
    if(keys.size()>Limit){
        QVector<QPair<qint64,QString>> order;
        for(const auto &key:keys){const auto v=s.value(key).toMap();order.push_back({v.value("started").toLongLong(),key});}
        std::sort(order.begin(),order.end(),[](const auto &a,const auto &b){return a.first<b.first;});
        for(qsizetype i=0;i<order.size()-Limit;++i)s.remove(order[i].second);
    }
    s.endGroup();s.sync();storageError_=s.status()!=QSettings::NoError;
}
void TaskAudit::startSession(){endSession();}
void TaskAudit::endSession(){
    for(auto &r:current_)if(r.state==Submitted||r.state==CancelRequested){r.state=Unknown;r.finished=0;persist(r);}
    pending_.clear();repository_.clear();tree_.clear();treeId_.clear();openRequest_=0;openGeneration_=0;
}
TaskAudit::Record *TaskAudit::find(quint64 request){
    const auto key=pending_.value(request);
    if(key.isEmpty())return nullptr;
    auto i=std::find_if(current_.begin(),current_.end(),[&](const Record &r){return r.id==key;});
    return i==current_.end()?nullptr:&*i;
}
void TaskAudit::add(Record r){
    if(current_.size()>=Limit){
        auto old=std::find_if(current_.begin(),current_.end(),[](const Record &x){return x.state!=Submitted&&x.state!=CancelRequested;});
        if(old==current_.end())return;
        current_.erase(old);
    }
    if(!r.finished)pending_.insert(r.request,r.id);
    current_.push_back(r);persist(r);
}
void TaskAudit::submitted(const gitdock::v1::Request &q){
    using R=gitdock::v1::Request;
    if(q.action_case()==R::kOpen){
        // Only the server's successful trusted Open supplies a repository
        // identity. Never persist an attempted path or scope failure.
        repository_.clear();tree_.clear();treeId_.clear();
        openRequest_=q.open().trusted()?q.request_id():0;openGeneration_=q.generation();openStarted_=now();return;
    }
    if(q.action_case()==R::kCancel){
        if(auto *r=find(q.cancel().target_request_id())){r->state=CancelRequested;persist(*r);}
        return;
    }
    if(treeId_.empty()||!q.request_id()||!q.generation()||q.action_case()==R::ACTION_NOT_SET)return;
    const auto *f=field(q.action_case());if(!f||f->cpp_type()!=google::protobuf::FieldDescriptor::CPPTYPE_MESSAGE)return;
    const auto &action=q.GetReflection()->GetMessage(q,f);
    const auto *t=action.GetDescriptor()->FindFieldByName("tree_id");
    if(!t||t->cpp_type()!=google::protobuf::FieldDescriptor::CPPTYPE_STRING||
       action.GetReflection()->GetString(action,t)!=treeId_)return;
    Record r;r.id=id();r.repository=repository_;r.tree=tree_;r.request=q.request_id();r.generation=q.generation();
    r.action=q.action_case();r.started=now();add(r);
}
void TaskAudit::responded(const gitdock::v1::Response &q){
    if(q.request_id()==openRequest_&&q.generation()==openGeneration_&&q.request_id()){
        openRequest_=0;
        if(q.has_repository()&&!q.repository().repo_id().empty()&&!q.repository().tree_id().empty()){
            repository_=scope(q.repository().repo_id());treeId_=q.repository().tree_id();tree_=scope(treeId_);
            Record r;r.id=id();r.repository=repository_;r.tree=tree_;r.request=q.request_id();r.generation=q.generation();
            r.action=gitdock::v1::Request::kOpen;r.started=openStarted_;r.finished=now();r.state=Completed;add(r);
        }
        return;
    }
    if(q.has_cancel())return;
    auto *r=find(q.request_id());if(!r||r->generation!=q.generation())return;
    r->finished=now();
    if(q.has_failure()){
        const auto code=static_cast<int>(q.failure().code());r->error=code>=0&&code<=12?code:0;
        r->state=q.failure().code()==gitdock::v1::CANCELED?Canceled:Failed;
    }else r->state=q.result_case()==gitdock::v1::Response::RESULT_NOT_SET?Unknown:Completed;
    pending_.remove(q.request_id());persist(*r);
}
QVector<TaskAudit::Record> TaskAudit::records() const{
    QHash<QString,Record> all;
    if(retentionEnabled()){
        QSettings s;s.beginGroup(Group+"/records");
        for(const auto &key:s.childKeys())if(auto r=decode(key,s.value(key).toMap()))all.insert(key,*r);
    }
    for(const auto &r:current_)all.insert(r.id,r);
    QVector<Record> rows;rows.reserve(all.size());for(auto i=all.cbegin();i!=all.cend();++i)rows.push_back(i.value());
    std::sort(rows.begin(),rows.end(),[](const Record &a,const Record &b){return a.started!=b.started?a.started>b.started:a.id>b.id;});
    if(rows.size()>Limit)rows.resize(Limit);
    return rows;
}
QString TaskAudit::actionName(int n){
    using R=gitdock::v1::Request;
    switch(n){case R::kOpen:return tr("打开可信仓库");case R::kHistory:return tr("查询提交历史");case R::kDetail:return tr("查询提交详情");
        case R::kStaged:return tr("读取暂存区");case R::kCommitReview:return tr("提交复核（只读）");case R::kUnstageRecheck:return tr("索引重新检查");
        case R::kBackupInspect:return tr("本地备份内容核验");case R::kBackupRestorePrecheck:return tr("恢复目录预检查");
        case R::kEnrollmentPreflight:return tr("现有仓库登记预检");case R::kStageCandidate:return tr("选行暂存候选复核");case R::kWriteOccupancy:return tr("写入占用检查");default:return fixedAction(n);}
}
QString TaskAudit::stateName(int n){
    switch(n){case Submitted:return tr("已提交");case CancelRequested:return tr("已请求取消");case Completed:return tr("查询完成");case Failed:return tr("查询失败");
        case Canceled:return tr("查询已取消");case Unknown:return tr("结果未核实");default:return tr("未核实");}
}
QString TaskAudit::redacted(const Record &r){
    return tr("任务 %1\n仓库 %2 · 工作树 %3\n操作 %4\n状态 %5 · 错误码 %6\n耗时 %7\n本记录仅为核心查询元数据；未记录参数或输出，不证明写入或远程状态。")
        .arg(r.id,shortScope(r.repository),shortScope(r.tree),actionName(r.action),stateName(r.state),QString::number(r.error),elapsed(r));
}
void TaskAudit::showDialog(QWidget *parent,const std::function<void()> &recheck){
    QDialog dialog(parent);dialog.setWindowTitle(tr("任务与操作日志"));dialog.resize(960,600);
    auto *l=new QVBoxLayout(&dialog);auto *note=new QLabel(tr("真实核心查询记录。仅保留操作类型、范围标识、时间及状态；不会记录路径、参数或 Git 输出。"),&dialog);
    note->setWordWrap(true);l->addWidget(note);
    auto *filters=new QHBoxLayout;auto *scopeFilter=new QComboBox(&dialog);auto *stateFilter=new QComboBox(&dialog);
    scopeFilter->addItem(tr("所有已观察范围"),"");for(const auto &r:records())if(scopeFilter->findData(r.repository)<0)scopeFilter->addItem(shortScope(r.repository),r.repository);
    if(!repository_.isEmpty()&&scopeFilter->findData(repository_)>=0)scopeFilter->setCurrentIndex(scopeFilter->findData(repository_));
    stateFilter->addItem(tr("全部状态"),0);for(int s=Submitted;s<=Unknown;++s)stateFilter->addItem(stateName(s),s);
    filters->addWidget(scopeFilter);filters->addWidget(stateFilter);l->addLayout(filters);
    auto *table=new QTableWidget(0,5,&dialog);table->setObjectName("taskAuditTable");table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("仓库"),tr("操作"),tr("状态"),tr("开始时间"),tr("耗时")});
    table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table,1);
    auto *detail=new QLabel(&dialog);detail->setWordWrap(true);detail->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(detail);
    auto *actions=new QHBoxLayout;auto *copy=new QPushButton(tr("复制脱敏记录"),&dialog);auto *undo=new QPushButton(tr("撤销策略"),&dialog);
    auto *lock=new QPushButton(tr("检查当前工作树写入占用"),&dialog);auto *retention=new QPushButton(&dialog);auto *close=new QPushButton(tr("关闭"),&dialog);
    for(auto *b:{copy,undo,lock,retention,close})actions->addWidget(b);l->addLayout(actions);
    QVector<Record> shown;
    auto selection=[&]()->const Record*{const int row=table->currentRow();return row>=0&&row<shown.size()?&shown[row]:nullptr;};
    auto refreshDetail=[&]{auto r=selection();detail->setText(r?redacted(*r):tr("没有匹配的真实任务记录。"));copy->setEnabled(r);undo->setEnabled(r);
        lock->setEnabled(!tree_.isEmpty()&&(!r||r->tree==tree_));
        retention->setText(retentionEnabled()?tr("停止保存并清除历史"):tr("启用本地脱敏保存"));
        if(storageError_)detail->setText(detail->text()+tr("\n本地保存失败；当前显示仅为已知记录。"));};
    auto refresh=[&]{const QString selected=selection()?selection()->id:QString{};shown.clear();
        for(const auto &r:records())if((scopeFilter->currentData().toString().isEmpty()||scopeFilter->currentData().toString()==r.repository)&&
            (!stateFilter->currentData().toInt()||stateFilter->currentData().toInt()==r.state))shown.push_back(r);
        table->blockSignals(true);table->setRowCount(static_cast<int>(shown.size()));int chosen=-1;
        for(int i=0;i<shown.size();++i){const auto &r=shown[i];if(r.id==selected)chosen=i;
            const QStringList cells={shortScope(r.repository),actionName(r.action),stateName(r.state),QDateTime::fromMSecsSinceEpoch(r.started).toString(Qt::ISODate),elapsed(r)};
            for(int j=0;j<cells.size();++j)table->setItem(i,j,new QTableWidgetItem(cells[j]));}
        if(chosen>=0)table->selectRow(chosen);else if(!shown.isEmpty())table->selectRow(0);else table->clearSelection();
        table->blockSignals(false);refreshDetail();};
    QObject::connect(scopeFilter,qOverload<int>(&QComboBox::currentIndexChanged),&dialog,[&](int){refresh();});
    QObject::connect(stateFilter,qOverload<int>(&QComboBox::currentIndexChanged),&dialog,[&](int){refresh();});
    QObject::connect(table,&QTableWidget::itemSelectionChanged,&dialog,refreshDetail);
    QObject::connect(copy,&QPushButton::clicked,&dialog,[&]{if(auto r=selection())QApplication::clipboard()->setText(redacted(*r));});
    QObject::connect(undo,&QPushButton::clicked,&dialog,[&]{QMessageBox::information(&dialog,tr("撤销策略"),tr("这是一条实际只读查询记录，不存在可撤销的 Git 写入。没有备份与已验证写入证据时，不提供一键恢复或重放。"));});
    bool check=false;QObject::connect(lock,&QPushButton::clicked,&dialog,[&]{auto r=selection();if(!tree_.isEmpty()&&(!r||r->tree==tree_)){check=true;dialog.accept();}});
    QObject::connect(retention,&QPushButton::clicked,&dialog,[&]{const bool enabled=retentionEnabled();
        if(QMessageBox::question(&dialog,tr("本地日志保存"),enabled?tr("停止持久化并清除此前保存的脱敏历史？当前会话记录仍在内存中。"):
            tr("仅在此设备保存最多 256 条脱敏查询记录（包括当前会话）；不保存参数、路径、分支名称或输出。是否启用？"))==QMessageBox::Yes){setRetention(!enabled);refresh();}});
    QObject::connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    QTimer timer;QObject::connect(&timer,&QTimer::timeout,&dialog,refresh);timer.start(500);refresh();dialog.exec();
    if(check&&recheck)recheck();
}
