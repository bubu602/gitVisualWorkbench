#include <array>
#include "TaskAudit.h"
#include <google/protobuf/descriptor.h>
#include <QApplication>
#include <QClipboard>
#include <QComboBox>
#include <QCryptographicHash>
#include <QDateTime>
#include <QDialog>
#include <QHeaderView>
#include <QItemSelectionModel>
#include <QHBoxLayout>
#include <QLabel>
#include <QMessageBox>
#include <QPushButton>
#include <QSettings>
#include <QSignalBlocker>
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
    const auto *f=field(n);if(!f)return {};
    // Protobuf descriptor names are std::string in older runtimes and
    // absl::string_view in newer Homebrew protobuf. Preserve exact bytes.
    const auto name=f->name();return QString::fromUtf8(name.data(),qsizetype(name.size()));
}
bool validState(int n){return n>=TaskAudit::Submitted&&n<=TaskAudit::Unknown;}
bool validBornOid(const std::string &s){
    return (s.size()==40||s.size()==64)&&s.find_first_not_of("0123456789abcdef")==std::string::npos;
}
std::optional<std::string> selectedSshKeyDigest(const std::string &text){
    const auto raw=QByteArray::fromStdString(text);const QByteArray prefix="ssh-ed25519 ";
    if(!raw.startsWith(prefix)||raw.size()!=prefix.size()+68)return {};
    const auto b64=raw.mid(prefix.size()),key=QByteArray::fromBase64(b64);
    if(key.size()!=51||key.toBase64()!=b64||!key.startsWith(QByteArray("\0\0\0\x0bssh-ed25519\0\0\0\x20",19)))return {};
    return QCryptographicHash::hash(key,QCryptographicHash::Sha256).toHex().toStdString();
}
bool privateConflictShape(const gitdock::v1::BinaryConflictPreview &p,bool manual){
    using namespace gitdock::v1;
    if(!p.has_query()||!p.query().explicit_review()||p.query().path_key().empty()||p.query().snapshot_id().size()!=64||
        p.binding().size()!=32||!validBornOid(p.head_oid())||p.execution_allowed()||!p.source_index_head_rechecked()||
        p.before_conflicts()==0||p.before_conflicts()>512||p.sides_size()!=3)return false;
    for(int i=0;i<3;++i){const auto &s=p.sides(i);if(s.stage()!=unsigned(i+1))return false;
        if(s.status()=="missing"){if(!s.oid().empty()||s.mode()!=0||s.byte_length()!=0||!s.sha256().empty())return false;}
        else if(!validBornOid(s.oid())||s.oid().size()!=p.head_oid().size())return false;
        else if(s.status()=="verified_binary"||s.status()=="verified_whole"){
            if(s.sha256().size()!=32||s.byte_length()>4u*1024u*1024u||(s.mode()!=0100644&&s.mode()!=0100755))return false;
        }else if((s.status()!="unsupported_type"&&s.status()!="over_limit")||!s.sha256().empty())return false;
    }
    const auto choice=p.query().choice();
    if(choice==BINARY_CONFLICT_OBSERVE)return !manual&&!p.candidate_verified()&&!p.other_paths_unchanged()&&!p.deletion()&&p.after_conflicts()==p.before_conflicts()&&p.query().expected_binding().empty()&&p.candidate_oid().empty()&&p.candidate_sha256().empty()&&!p.candidate_mode();
    if(!p.candidate_verified()||!p.other_paths_unchanged()||p.after_conflicts()!=p.before_conflicts()-1||p.query().expected_binding()!=p.binding())return false;
    if(choice==BINARY_CONFLICT_DELETE)return !manual&&p.deletion()&&p.candidate_oid().empty()&&p.candidate_sha256().empty()&&!p.candidate_mode();
    if(choice!=BINARY_CONFLICT_STAGE2&&choice!=BINARY_CONFLICT_STAGE3)return false;
    const auto &s=p.sides(choice==BINARY_CONFLICT_STAGE2?1:2);
    if(p.deletion()||!validBornOid(p.candidate_oid())||p.candidate_oid().size()!=p.head_oid().size()||p.candidate_sha256().size()!=32||p.candidate_mode()!=s.mode()||
        (s.status()!="verified_binary"&&s.status()!="verified_whole"))return false;
    return manual?(choice==BINARY_CONFLICT_STAGE2&&s.status()=="verified_whole"):p.candidate_oid()==s.oid()&&p.candidate_sha256()==s.sha256();
}
bool textConflictShape(const gitdock::v1::TextConflictPreview &v){
    if(v.live_total_lines()==0||v.live_lines_size()!=int(std::min(200u,v.live_total_lines()))||v.text_sides_size()!=3)return false;
    for(int i=0;i<v.live_lines_size();++i)if(v.live_lines(i).line()!=unsigned(i+1))return false;
    quint32 previous=0;for(const auto &b:v.blocks()){
        if(b.start_line()<=previous||b.separator_line()<=b.start_line()||b.end_line()<=b.separator_line()||b.end_line()>v.live_total_lines()||
            (b.base_line()&&(b.base_line()<=b.start_line()||b.base_line()>=b.separator_line())))return false;previous=b.end_line();
    }
    for(int i=0;i<3;++i){const auto &s=v.text_sides(i);
        if(s.stage()!=unsigned(i+1)||s.lines_size()!=int(std::min(200u,s.total_lines()))||(!s.text_available()&&(s.lines_size()||s.total_lines())))return false;
        for(int j=0;j<s.lines_size();++j)if(s.lines(j).line()!=unsigned(j+1))return false;
    }
    return true;
}
bool validBornVault(const std::string &s){
    return s.size()==16&&std::all_of(s.begin(),s.end(),[](unsigned char c){return (c>='0'&&c<='9')||(c>='a'&&c<='z')||(c>='A'&&c<='Z');});
}
bool verifiedBornPlanShape(const gitdock::v1::OrdinaryBornPlan &v,bool amend=false,bool stash=false,bool four=false){
    const auto width=v.candidate_oid().size();
    if(!v.independently_restored()||!v.source_unchanged()||!validBornVault(v.vault_id())||
       v.plan_id().size()!=32||v.receipt_digest().size()!=32||v.challenge().size()!=32||v.raw_index_digest().size()!=32||
       !validBornOid(v.candidate_oid())||!validBornOid(v.expected_old_oid())||!validBornOid(v.tree_oid())||
       v.expected_old_oid().size()!=width||v.tree_oid().size()!=width||v.candidate_oid()==v.expected_old_oid()||
       v.members_size()<1||v.members_size()>4||v.changed_path_keys_size()>v.members_size())return false;
    if(v.exact_fourth_verified()!=four||(four?(v.members_size()!=3||v.kept_path().empty()||(v.kept_mode()!=0600&&v.kept_mode()!=0644)||v.kept_bytes()>65536):(!v.kept_path().empty()||v.kept_mode()!=0||v.kept_bytes()!=0)))return false;
    if(stash){
        if(!v.stash_keeps_index()||!validBornOid(v.stash_index_oid())||v.stash_index_oid().size()!=width||
           v.stash_index_oid()==v.candidate_oid()||v.stash_index_oid()==v.expected_old_oid()||v.changed_path_keys_size()<1||
           v.amend_preserves_index()||!v.amend_original_tree_oid().empty()||v.amend_preserved_parent_oids_size()!=0)return false;
    }else if(v.stash_keeps_index()||!v.stash_index_oid().empty())return false;
    if(!amend&&!v.amend_preserved_author_header().empty())return false;
    if(amend){
        if(v.amend_preserved_author_header().rfind("author ",0)!=0||v.amend_preserved_author_header().size()>512||!v.amend_preserves_index()||v.amend_original_tree_oid()!=v.tree_oid()||
           v.amend_preserved_parent_oids_size()>1||v.changed_path_keys_size()!=0||
           (v.amend_preserved_parent_oids_size()==1&&(!validBornOid(v.amend_preserved_parent_oids(0))||
            v.amend_preserved_parent_oids(0).size()!=width)))return false;
    }else if(v.changed_path_keys_size()<1||v.amend_preserves_index()||!v.amend_original_tree_oid().empty()||
             v.amend_preserved_parent_oids_size()!=0)return false;
    // Observe shape only, never persist member paths, identities, messages or
    // vault/receipt material in an audit record.
    for(int i=0;i<v.members_size();++i){
        const auto &m=v.members(i);
        if(m.path_key().empty()||(i&&v.members(i-1).path_key()>=m.path_key())||!validBornOid(m.staged_oid())||
           m.staged_oid().size()!=width||m.staged_bytes()>65536||m.live_bytes()>65536||(stash&&(m.live_differs()||m.staged_bytes()!=m.live_bytes())))return false;
    }
    for(int i=0;i<v.changed_path_keys_size();++i){
        const auto &path=v.changed_path_keys(i);
        if(path.empty()||(i&&v.changed_path_keys(i-1)>=path))return false;
        if(std::none_of(v.members().begin(),v.members().end(),[&](const auto &m){return m.path_key()==path;}))return false;
    }
    return true;
}
bool verifiedBornStatus(const gitdock::v1::OwnedFirstStatus &v){
    return v.state()==gitdock::v1::FIRST_COMMIT_TASK_STATE_COMPLETED&&validBornVault(v.workspace_id())&&
           v.plan_id().size()==32&&v.task_id()>0&&v.sequence()>0&&validBornOid(v.verified_commit_oid());
}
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
namespace {
using NavSelector=gitdock::v1::OwnedNavProgressQuery;
const auto NavGroup=QStringLiteral("ownedNavProgressV1/records");
NavSelector navCanonical(const NavSelector &q){NavSelector v;v.set_workspace_id(q.workspace_id());v.set_operation(q.operation());v.set_plan_id(q.plan_id());v.set_receipt_digest(q.receipt_digest());v.set_task_id(q.task_id());return v;}
bool navSelectorShape(const NavSelector &q){
    return validBornVault(q.workspace_id())&&(q.operation()==3||q.operation()==4)&&q.plan_id().size()==32&&q.receipt_digest().size()==32&&q.task_id()>=0&&q.SerializeAsString()==navCanonical(q).SerializeAsString();
}
bool navSame(const NavSelector &a,const NavSelector &b){
    return a.workspace_id()==b.workspace_id()&&a.operation()==b.operation()&&a.plan_id()==b.plan_id()&&a.receipt_digest()==b.receipt_digest()&&
        (!a.task_id()||!b.task_id()||a.task_id()==b.task_id());
}
QString navKey(const NavSelector &q){
    auto stable=navCanonical(q);stable.set_task_id(0);return QString::fromLatin1(QCryptographicHash::hash(QByteArray::fromStdString(stable.SerializeAsString()),QCryptographicHash::Sha256).toHex());
}
bool navState(int n){return n>=gitdock::v1::FIRST_COMMIT_TASK_STATE_QUEUED&&n<=gitdock::v1::FIRST_COMMIT_TASK_STATE_ABANDONED;}
bool navReadbackShape(const NavSelector &q,const gitdock::v1::OwnedNavStatus &v){
    using namespace gitdock::v1;
    return navSelectorShape(q)&&v.workspace_id()==q.workspace_id()&&v.operation()==q.operation()&&v.plan_id()==q.plan_id()&&v.task_id()>0&&
        (!q.task_id()||q.task_id()==v.task_id())&&v.sequence()>0&&navState(v.state())&&
        (v.state()==FIRST_COMMIT_TASK_STATE_COMPLETED?
         validBornOid(v.verified_target_oid())&&(v.operation()==3?!v.detached()&&v.verified_head_ref().rfind("refs/heads/",0)==0:v.detached()&&v.verified_head_ref().empty()):
         v.verified_target_oid().empty()&&v.verified_head_ref().empty()&&!v.detached());
}
}
QVector<TaskAudit::OwnedNavRecord> TaskAudit::ownedNavRecords()const{
    QVector<OwnedNavRecord> result=ownedNavCurrent_;QSettings s;s.beginGroup(NavGroup);
    const auto keys=s.childKeys();
    if(keys.size()>16)return result; // do not infer partial saved inventory
    for(const auto &key:keys){
        const auto m=s.value(key).toMap();OwnedNavRecord r;
        const auto raw=m.value("selector").toByteArray();
        if(raw.isEmpty()||raw.size()>256||!r.selector.ParseFromArray(raw.constData(),int(raw.size()))||
           !navSelectorShape(r.selector)||navKey(r.selector)!=key)continue;
        r.retain=true;r.sequence=m.value("sequence").toLongLong();r.recorded=m.value("recorded").toInt();r.observed=gitdock::v1::FIRST_COMMIT_TASK_STATE_UNKNOWN;
        r.phase=m.value("phase").toUInt();
        if(r.phase>3||(r.selector.task_id()?(r.sequence<=0||!navState(r.recorded)):(r.sequence||r.phase||r.recorded)))continue;
        if(std::none_of(result.begin(),result.end(),[&](const auto &v){return navKey(v.selector)==key;}))result.push_back(r);
    }
    return result;
}
bool TaskAudit::retainOwnedNav(const OwnedNavRecord &r){
    if(!navSelectorShape(r.selector)||r.phase>3||(r.selector.task_id()?(r.sequence<=0||!navState(r.recorded)):(r.sequence||r.phase||r.recorded)))return false;
    if(!r.retain)return true;
    QSettings s;s.beginGroup(NavGroup);const auto key=navKey(r.selector);
    if(!s.contains(key)&&s.childKeys().size()>=16)return false;
    QVariantMap m;m["selector"]=QByteArray::fromStdString(r.selector.SerializeAsString());m["sequence"]=r.sequence;m["recorded"]=r.recorded;m["phase"]=r.phase;
    s.setValue(key,m);s.endGroup();s.sync();return s.status()==QSettings::NoError;
}
TaskAudit::OwnedNavRecord *TaskAudit::findOwnedNav(const NavSelector &q){
    if(!navSelectorShape(q))return nullptr;
    for(auto &r:ownedNavCurrent_)if(navSame(r.selector,q))return &r;
    if(ownedNavCurrent_.size()>=64)return nullptr;
    for(const auto &r:ownedNavRecords())if(navSame(r.selector,q)){ownedNavCurrent_.push_back(r);return &ownedNavCurrent_.last();}
    return nullptr;
}
bool TaskAudit::ownedNavSubmitted(const NavSelector &q,bool retain){
    if(!navSelectorShape(q)||q.task_id()||findOwnedNav(q)||ownedNavCurrent_.size()>=64)return false;
    OwnedNavRecord r;r.selector=q;r.retain=retain;r.observed=gitdock::v1::FIRST_COMMIT_TASK_STATE_UNKNOWN;
    if(!retainOwnedNav(r))return false;ownedNavCurrent_.push_back(r);return true;
}
bool TaskAudit::ownedNavTerminal(const NavSelector &q,const gitdock::v1::OwnedNavStatus &v){
    auto *r=findOwnedNav(q);if(!r||!navReadbackShape(r->selector,v)||r->sequence>v.sequence()||
        (r->recorded&&r->sequence==v.sequence()&&r->recorded!=v.state()))return false;
    r->selector.set_task_id(v.task_id());r->sequence=v.sequence();r->recorded=v.state();r->observed=v.state();return retainOwnedNav(*r);
}
bool TaskAudit::ownedNavObserved(const NavSelector &q,const gitdock::v1::OwnedNavProgress &v){
    using namespace gitdock::v1;
    auto *r=findOwnedNav(q);
    if(!r||v.workspace_id()!=q.workspace_id()||v.operation()!=q.operation()||v.plan_id()!=q.plan_id()||v.receipt_digest()!=q.receipt_digest()||
       v.task_id()<=0||(r->selector.task_id()&&r->selector.task_id()!=v.task_id())||v.sequence()<=0||r->sequence>v.sequence()||
       !navState(v.recorded_state())||!navState(v.observed_state())||v.durable_phase()>3||v.native_currently_live()||v.execution_authorized()||
       (r->recorded&&r->sequence==v.sequence()&&r->recorded!=v.recorded_state()))return false;
    if(v.has_verified_readback()){
        if(v.active_observer()||v.durable_phase()!=3||v.recorded_state()!=FIRST_COMMIT_TASK_STATE_COMPLETED||
           v.observed_state()!=FIRST_COMMIT_TASK_STATE_COMPLETED||!navReadbackShape(r->selector,v.verified_readback())||
           v.verified_readback().task_id()!=v.task_id()||v.verified_readback().sequence()!=v.sequence()||v.verified_readback().state()!=FIRST_COMMIT_TASK_STATE_COMPLETED)return false;
    }else if(v.readback_fresh()||v.observed_state()==FIRST_COMMIT_TASK_STATE_COMPLETED||
        (v.active_observer()?(v.observed_state()!=v.recorded_state()||(v.recorded_state()!=FIRST_COMMIT_TASK_STATE_RUNNING&&v.recorded_state()!=FIRST_COMMIT_TASK_STATE_CANCEL_REQUESTED)||v.durable_phase()<1||v.durable_phase()>2):v.observed_state()!=FIRST_COMMIT_TASK_STATE_UNKNOWN))return false;
    r->selector.set_task_id(v.task_id());r->sequence=v.sequence();r->recorded=v.recorded_state();r->observed=v.observed_state();
    // Historical maximum remains known; a failed current observation is not a new execution.
    r->phase=std::max(r->phase,v.durable_phase());return retainOwnedNav(*r);
}
void TaskAudit::startSession(){endSession();}
void TaskAudit::endSession(){
    for(auto &r:ownedNavCurrent_)r.observed=gitdock::v1::FIRST_COMMIT_TASK_STATE_UNKNOWN;
    for(auto &r:current_)if(r.state==Submitted||r.state==CancelRequested){r.state=Unknown;r.finished=0;persist(r);}
    pending_.clear();ownedDiagnostics_.clear();fetchSelectionDigest_.clear();verifiedFetchObservations_.clear();authSelectionDigest_.clear();authObservations_.clear();sameTipQueryDigest_.clear();conflictQueryDigest_.clear();auditedUnbornPhase_.clear();repository_.clear();tree_.clear();treeId_.clear();openRequest_=0;openGeneration_=0;relatedOpen_=false;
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
        verifiedFetchObservations_.remove(old->id);authObservations_.remove(old->id);current_.erase(old);
    }
    if(!r.finished)pending_.insert(r.request,r.id);
    current_.push_back(r);persist(r);
}
void TaskAudit::submitted(const gitdock::v1::Request &q){
    if(q.has_audited_unborn_operation()){
        const auto &a=q.audited_unborn_operation();if(!a.explicitly_preserve_fixed_commit_msg())return;
        gitdock::v1::Request plain=q;const int phase=static_cast<int>(a.action_case());
        switch(phase){
        case 2:*plain.mutable_unborn_stage_preview()=a.stage_preview();break;
        case 3:*plain.mutable_unborn_unstage_preview()=a.unstage_preview();break;
        case 4:*plain.mutable_unborn_stage_review()=a.stage_review();break;
        case 5:*plain.mutable_unborn_unstage_review()=a.unstage_review();break;
        case 6:*plain.mutable_unborn_shared_rule_review()=a.shared_rule_review();break;
        case 7:*plain.mutable_unborn_stage_backup()=a.stage_backup();break;
        case 8:*plain.mutable_unborn_unstage_backup()=a.unstage_backup();break;
        case 9:*plain.mutable_unborn_stage_confirm()=a.stage_confirm();break;
        case 10:*plain.mutable_unborn_unstage_confirm()=a.unstage_confirm();break;
        case 11:*plain.mutable_unborn_stage_status()=a.stage_status();break;
        case 12:*plain.mutable_unborn_unstage_status()=a.unstage_status();break;
        case 13:*plain.mutable_ordinary_ignore_create_prepare()=a.ignore_prepare();break;
        case 14:*plain.mutable_ordinary_ignore_create_confirm()=a.ignore_confirm();break;
        default:return;
        }
        // Reuse the exact known original scope checks; retain only the phase
        // discriminator. A generic reply can never complete this request.
        submitted(plain);if(find(q.request_id()))auditedUnbornPhase_.insert(q.request_id(),phase);return;
    }
    using R=gitdock::v1::Request;
    if(q.action_case()==R::kOpen||q.action_case()==R::kInitExistingOpen){
        // Only the server's successful trusted Open supplies a repository
        // identity. Never persist an attempted path or scope failure.
        repository_.clear();tree_.clear();treeId_.clear();
        openRequest_=(q.has_open()?q.open().trusted():q.init_existing_open().trusted())?q.request_id():0;openGeneration_=q.generation();openStarted_=now();relatedOpen_=false;return;
    }
    if(q.action_case()==R::kCancel){
        if(auto *r=find(q.cancel().target_request_id())){r->state=CancelRequested;persist(*r);}
        return;
    }
    if(treeId_.empty()||!q.request_id()||!q.generation()||q.action_case()==R::ACTION_NOT_SET)return;
    // Explicit restore and selected raw-read actions carry the source tree
    // in their typed nested selector. Never recursively search an
    // arbitrary payload or infer scope from a response/destination path.
    if(q.action_case()==R::kDurableRestoreTarget){
        if(!q.durable_restore_target().has_backup()||q.durable_restore_target().backup().tree_id()!=treeId_)return;
    }else if(q.action_case()==R::kDurableBackupRestore){
        if(!q.durable_backup_restore().has_backup()||q.durable_backup_restore().backup().tree_id()!=treeId_)return;
    }else if(q.action_case()==R::kOrdinaryTwoLayer){
        if(!q.ordinary_two_layer().has_selection()||q.ordinary_two_layer().selection().tree_id()!=treeId_)return;
    }else if(q.action_case()==R::kOrdinaryFirstHookPlan){
        if(!q.ordinary_first_hook_plan().has_scope()||!q.ordinary_first_hook_plan().explicitly_run_audited_commit_msg()||q.ordinary_first_hook_plan().scope().tree_id()!=treeId_)return;
    }else if(q.action_case()==R::kOrdinaryFirstHookConfirm){
        if(!q.ordinary_first_hook_confirm().has_confirmation()||!q.ordinary_first_hook_confirm().explicitly_run_audited_commit_msg()||!q.ordinary_first_hook_confirm().confirmation().explicitly_confirmed()||q.ordinary_first_hook_confirm().confirmation().plan_id().size()!=32||q.ordinary_first_hook_confirm().confirmation().vault_id().empty()||q.ordinary_first_hook_confirm().confirmation().tree_id()!=treeId_)return;
    }else if(q.action_case()==R::kUnbornUnstagePreview){
        if(!q.unborn_unstage_preview().has_selection()||!q.unborn_unstage_preview().explicitly_read_staged_and_live()||q.unborn_unstage_preview().selection().tree_id()!=treeId_)return;
    }else if(q.action_case()==R::kUnbornUnstageReview){
        if(!q.unborn_unstage_review().has_selection()||!q.unborn_unstage_review().selection().has_selection()||q.unborn_unstage_review().selection().selection().tree_id()!=treeId_)return;
    }else if(q.action_case()==R::kUnbornStagePreview){
        if(!q.unborn_stage_preview().has_selection()||q.unborn_stage_preview().selection().tree_id()!=treeId_)return;
    }else if(q.action_case()==R::kUnbornStageReview){
        if(!q.unborn_stage_review().has_selection()||!q.unborn_stage_review().selection().has_selection()||q.unborn_stage_review().selection().selection().tree_id()!=treeId_)return;
    }else{
        const auto *f=field(q.action_case());if(!f||f->cpp_type()!=google::protobuf::FieldDescriptor::CPPTYPE_MESSAGE)return;
        const auto &action=q.GetReflection()->GetMessage(q,f);
        const auto *t=action.GetDescriptor()->FindFieldByName("tree_id");
        if(!t||t->cpp_type()!=google::protobuf::FieldDescriptor::CPPTYPE_STRING||
           action.GetReflection()->GetString(action,t)!=treeId_)return;
    }
    Record r;r.id=id();r.repository=repository_;r.tree=tree_;r.request=q.request_id();r.generation=q.generation();
    r.action=q.action_case();r.started=now();add(r);
    if(find(q.request_id())){
        switch(q.action_case()){
        case R::kCommitSshVerify:{const auto &v=q.commit_ssh_verify();const auto key=selectedSshKeyDigest(v.selected_public_key());
            if(v.explicitly_selected_public_key()&&validBornOid(v.oid())&&key)sameTipQueryDigest_.insert(q.request_id(),scope(v.tree_id()+v.oid()+*key));break;}
        case R::kPatchInput:{const auto &v=q.patch_input();if(v.mode()==gitdock::v1::PATCH_MAIL_PARSE){const auto raw=QCryptographicHash::hash(QByteArray::fromStdString(v.input()),QCryptographicHash::Sha256).toHex().toStdString();sameTipQueryDigest_.insert(q.request_id(),scope(v.tree_id()+raw));}break;}
        case R::kMaintenanceTask:sameTipQueryDigest_.insert(q.request_id(),scope(q.maintenance_task().SerializeAsString()));break;
        case R::kMaintenanceIntegrity:sameTipQueryDigest_.insert(q.request_id(),scope(q.maintenance_integrity().SerializeAsString()));break;
        case R::kMaintenancePack:{const auto &v=q.maintenance_pack();if(validBornOid(v.pack_id()))sameTipQueryDigest_.insert(q.request_id(),scope(v.tree_id()+v.pack_id()));break;}
        case R::kMaintenanceIndex:{const auto &v=q.maintenance_index();if(validBornOid(v.pack_id()))sameTipQueryDigest_.insert(q.request_id(),scope(v.tree_id()+v.pack_id()));break;}
        case R::kStoragePack:sameTipQueryDigest_.insert(q.request_id(),scope(q.storage_pack().SerializeAsString()));break;
        case R::kStorageCapability:sameTipQueryDigest_.insert(q.request_id(),scope(q.storage_capability().SerializeAsString()));break;
        case R::kStorageIndex:{const auto &v=q.storage_index();const auto hash=QCryptographicHash::hash(QByteArray::fromStdString(v.pack()),QCryptographicHash::Sha256).toHex().toStdString();sameTipQueryDigest_.insert(q.request_id(),scope(v.tree_id()+hash+std::to_string(v.pack().size())));break;}
        case R::kStoragePackPublish:{const auto &v=q.storage_pack_publish();if(v.explicitly_publish_local()&&v.export_plan_id().size()==32){
            const auto base=v.export_plan_id()+v.pack_id()+"gitdock-pack-"+v.file_id()+"-"+v.pack_id();
            if(v.publish_pack())sameTipQueryDigest_.insert(q.request_id(),scope(base+".pack"+v.expected_pack_sha256()+std::to_string(v.expected_pack_bytes())));
            if(v.publish_index())conflictQueryDigest_.insert(q.request_id(),scope(base+".idx"+v.expected_index_sha256()+std::to_string(v.expected_index_bytes())));
        }break;}
        case R::kStorageStreamPublish:{const auto &v=q.storage_stream_publish();if(v.explicitly_publish_local()&&v.export_plan_id().size()==32&&v.expected_sha256().size()==64&&v.expected_bytes()>0&&v.expected_bytes()<=384*1024)sameTipQueryDigest_.insert(q.request_id(),scope(v.export_plan_id()+v.expected_sha256()+std::to_string(v.expected_bytes())));break;}
        case R::kStorageStaticExport:{const auto &v=q.storage_static_export();if(v.explicitly_publish_local()&&v.export_plan_id().size()==32&&v.expected_zip_sha256().size()==64&&v.expected_zip_bytes()>0&&v.expected_zip_bytes()<=64*1024)sameTipQueryDigest_.insert(q.request_id(),scope(v.export_plan_id()+v.expected_zip_sha256()+std::to_string(v.expected_zip_bytes())));break;}
        case R::kSelectedAuthRun:{
            const auto &v=q.selected_auth_run();
            if(v.explicitly_confirm_local()&&v.receipt_id().size()==32&&!v.remote_name().empty()&&(v.direction()==gitdock::v1::SELECTED_AUTH_DIRECTION_FETCH||v.direction()==gitdock::v1::SELECTED_AUTH_DIRECTION_PUSH))
                authSelectionDigest_.insert(q.request_id(),scope(v.SerializeAsString()));
            break;}
        case R::kLiveFetchPreview:{
            auto v=q.live_fetch_preview();
            if(v.explicitly_consented()&&v.challenge().size()==32&&!v.workspace_id().empty()&&!v.remote_name().empty()&&validBornOid(v.reviewed_local_oid())&&validBornOid(v.reviewed_remote_oid())){
                v.clear_challenge();fetchSelectionDigest_.insert(q.request_id(),scope(v.SerializeAsString()));
            }break;}
        case R::kOrdinaryFirstHookConfirm:{const auto &v=q.ordinary_first_hook_confirm().confirmation();sameTipQueryDigest_.insert(q.request_id(),scope(v.plan_id()));conflictQueryDigest_.insert(q.request_id(),scope(v.vault_id()));break;}
        case R::kOrdinaryFirstHookRecover:if(!q.ordinary_first_hook_recover().vault_id().empty())sameTipQueryDigest_.insert(q.request_id(),scope(q.ordinary_first_hook_recover().vault_id()));break;
        case R::kSelectedPackUnpack:sameTipQueryDigest_.insert(q.request_id(),scope(q.selected_pack_unpack().SerializeAsString()));break;
        case R::kSelectedStreamTarget:sameTipQueryDigest_.insert(q.request_id(),scope(q.selected_stream_target().SerializeAsString()));break;
        case R::kMigrationTargetReview:sameTipQueryDigest_.insert(q.request_id(),scope(q.migration_target_review().SerializeAsString()));break;
        case R::kUnbornSharedRuleReview:sameTipQueryDigest_.insert(q.request_id(),scope(q.unborn_shared_rule_review().SerializeAsString()));break;
        case R::kRebaseStagedContinue:sameTipQueryDigest_.insert(q.request_id(),scope(q.rebase_staged_continue().SerializeAsString()));break;
        case R::kResetReadbackPrepare:sameTipQueryDigest_.insert(q.request_id(),scope(q.reset_readback_prepare().SerializeAsString()));break;
        case R::kResetReadback:sameTipQueryDigest_.insert(q.request_id(),scope(q.reset_readback().SerializeAsString()));break;
        case R::kRebaseAbortDraftBackup:sameTipQueryDigest_.insert(q.request_id(),scope(q.rebase_abort_draft_backup().SerializeAsString()));break;
        case R::kRebaseAbortCapture:sameTipQueryDigest_.insert(q.request_id(),scope(q.rebase_abort_capture().SerializeAsString()));break;
        case R::kRebaseAbortReview:sameTipQueryDigest_.insert(q.request_id(),scope(q.rebase_abort_review().SerializeAsString()));break;
        case R::kRebaseCompletionCapture:sameTipQueryDigest_.insert(q.request_id(),scope(q.rebase_completion_capture().SerializeAsString()));break;
        case R::kRebaseCompletionReview:sameTipQueryDigest_.insert(q.request_id(),scope(q.rebase_completion_review().SerializeAsString()));break;
        case R::kOrdinaryIgnoreCreatePrepare:sameTipQueryDigest_.insert(q.request_id(),scope(q.ordinary_ignore_create_prepare().SerializeAsString()));break;
        case R::kOrdinaryIgnoreCreateConfirm:sameTipQueryDigest_.insert(q.request_id(),scope(q.ordinary_ignore_create_confirm().SerializeAsString()));break;
        case R::kOrdinaryManualConflictReview:{auto redacted=q.ordinary_manual_conflict_review();redacted.set_draft_utf8_lf(QCryptographicHash::hash(QByteArray::fromStdString(redacted.draft_utf8_lf()),QCryptographicHash::Sha256).toStdString());conflictQueryDigest_.insert(q.request_id(),scope(redacted.SerializeAsString()));break;}
        case R::kOrdinaryManualConflictBackup:conflictQueryDigest_.insert(q.request_id(),scope(q.ordinary_manual_conflict_backup().plan_id()));break;
        case R::kOrdinaryManualConflictConfirm:conflictQueryDigest_.insert(q.request_id(),scope(q.ordinary_manual_conflict_confirm().plan_id()));break;
        case R::kOrdinaryManualConflictStatus:conflictQueryDigest_.insert(q.request_id(),scope(q.ordinary_manual_conflict_status().plan_id()));break;
        case R::kOrdinaryConflictIndexReview:conflictQueryDigest_.insert(q.request_id(),scope(q.ordinary_conflict_index_review().SerializeAsString()));break;
        case R::kOrdinaryConflictIndexBackup:conflictQueryDigest_.insert(q.request_id(),scope(q.ordinary_conflict_index_backup().plan_id()));break;
        case R::kOrdinaryConflictIndexConfirm:conflictQueryDigest_.insert(q.request_id(),scope(q.ordinary_conflict_index_confirm().plan_id()));break;
        case R::kOrdinaryConflictIndexStatus:conflictQueryDigest_.insert(q.request_id(),scope(q.ordinary_conflict_index_status().plan_id()));break;
        case R::kBinaryConflict:conflictQueryDigest_.insert(q.request_id(),scope(q.binary_conflict().SerializeAsString()));break;
        case R::kTextConflict:conflictQueryDigest_.insert(q.request_id(),scope(q.text_conflict().SerializeAsString()));break;
        case R::kOrdinarySameTipSwitchBackup:sameTipQueryDigest_.insert(q.request_id(),scope(q.ordinary_same_tip_switch_backup().SerializeAsString()));break;
        case R::kOrdinaryTagDetachPrepare:sameTipQueryDigest_.insert(q.request_id(),scope(q.ordinary_tag_detach_prepare().SerializeAsString()));break;
        case R::kOrdinaryTagDetachConfirm:sameTipQueryDigest_.insert(q.request_id(),scope(q.ordinary_tag_detach_confirm().SerializeAsString()));break;
        case R::kOrdinarySameTipSwitchPrepare:sameTipQueryDigest_.insert(q.request_id(),scope(q.ordinary_same_tip_switch_prepare().SerializeAsString()));break;
        case R::kOrdinarySameTipSwitchConfirm:sameTipQueryDigest_.insert(q.request_id(),scope(q.ordinary_same_tip_switch_confirm().SerializeAsString()));break;
        default:break;
        }
    }
    // Related opens are real requests from the current scope. Record that
    // old scope first; bind the new tree only to its matching successful
    // Repository response. No paths or lock details enter audit storage.
    if(q.action_case()==R::kWorktreeOpen&&q.worktree_open().trusted()){
        openRequest_=q.request_id();openGeneration_=q.generation();openStarted_=r.started;relatedOpen_=true;
    }
}
void TaskAudit::responded(const gitdock::v1::Response &wire){
    const auto phase=auditedUnbornPhase_.value(wire.request_id(),0);
    gitdock::v1::Response plain;const gitdock::v1::Response *view=&wire;
    if(phase&&find(wire.request_id())&&find(wire.request_id())->generation==wire.generation()&&!wire.has_cancel()){
        auditedUnbornPhase_.remove(wire.request_id());
        if(!wire.has_failure()){
            plain=wire;plain.clear_result();
            if(wire.has_audited_unborn_operation()){
                const auto &a=wire.audited_unborn_operation();
                if(a.presence_only_profile()&&static_cast<int>(a.result_case())==phase){
                    switch(phase){
                    case 2:*plain.mutable_unborn_stage_preview()=a.stage_preview();break;
                    case 3:*plain.mutable_unborn_unstage_preview()=a.unstage_preview();break;
                    case 4:*plain.mutable_unborn_stage_review()=a.stage_review();break;
                    case 5:*plain.mutable_unborn_unstage_review()=a.unstage_review();break;
                    case 6:*plain.mutable_unborn_shared_rule_review()=a.shared_rule_review();break;
                    case 7:*plain.mutable_unborn_stage_backup()=a.stage_backup();break;
                    case 8:*plain.mutable_unborn_unstage_backup()=a.unstage_backup();break;
                    case 9:*plain.mutable_unborn_stage_confirm()=a.stage_confirm();break;
                    case 10:*plain.mutable_unborn_unstage_confirm()=a.unstage_confirm();break;
                    case 11:*plain.mutable_unborn_stage_status()=a.stage_status();break;
                    case 12:*plain.mutable_unborn_unstage_status()=a.unstage_status();break;
                    case 13:*plain.mutable_ordinary_ignore_create_prepare()=a.ignore_prepare();break;
                    case 14:*plain.mutable_ordinary_ignore_create_confirm()=a.ignore_confirm();break;
                    default:break;
                    }
                }
            }
            view=&plain; // mismatch remains an Unknown typed outcome
        }
    }
    const auto &q=*view;
    if(q.request_id()==openRequest_&&q.generation()==openGeneration_&&q.request_id()){
        openRequest_=0;
        if(relatedOpen_){
            relatedOpen_=false;
            // Update the original tree's pending switch record, never a
            // current/new tree task; previous late responses may update
            // their own record only.
            if(auto *r=find(q.request_id());r&&r->generation==q.generation()){
                r->finished=now();
                if(q.has_failure()){const auto code=static_cast<int>(q.failure().code());r->error=code>=0&&code<=12?code:0;r->state=q.failure().code()==gitdock::v1::CANCELED?Canceled:Failed;}
                else r->state=q.has_repository()&&!q.repository().repo_id().empty()&&!q.repository().tree_id().empty()&&scope(q.repository().repo_id())==r->repository?Completed:Unknown;
                pending_.remove(q.request_id());persist(*r);
            }
            if(q.has_repository()&&!q.repository().repo_id().empty()&&!q.repository().tree_id().empty()&&scope(q.repository().repo_id())==repository_){
                treeId_=q.repository().tree_id();tree_=scope(treeId_);
            }
            return;
        }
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
    const auto authDigest=authSelectionDigest_.take(q.request_id());
    const auto fetchDigest=fetchSelectionDigest_.take(q.request_id());
    const auto sameTipDigest=sameTipQueryDigest_.take(q.request_id());
    const auto conflictDigest=conflictQueryDigest_.take(q.request_id());
    if(q.has_failure()){
        const auto code=static_cast<int>(q.failure().code());r->error=code>=0&&code<=12?code:0;
        r->state=q.failure().code()==gitdock::v1::CANCELED?Canceled:Failed;
    }else {
        // A delivered protobuf response is not necessarily a verified Git
        // outcome. Retain only a typed terminal state and the approved hashed
        // scope; never persist paths, challenges, payloads or native output.
        using R=gitdock::v1::Request;
        const auto sameTree=[&](const std::string &tree){return !tree.empty()&&scope(tree)==r->tree;};
        r->state=Unknown;
        switch(r->action){
        case R::kSelectedAuthRun:
            if(q.has_selected_auth_observation()&&!authDigest.isEmpty()){
                const auto &v=q.selected_auth_observation();gitdock::v1::SelectedAuthRun selected;
                selected.set_tree_id(v.tree_id());selected.set_remote_name(v.remote_name());selected.set_direction(v.direction());selected.set_receipt_id(v.receipt_id());selected.set_explicitly_confirm_local(true);
                if(sameTree(v.tree_id())&&scope(selected.SerializeAsString())==authDigest&&v.receipt_id().size()==32&&
                   validBornOid(v.local_head_oid())&&v.local_head_oid().find_first_not_of('0')!=std::string::npos&&
                   (v.direction()==gitdock::v1::SELECTED_AUTH_DIRECTION_FETCH||v.direction()==gitdock::v1::SELECTED_AUTH_DIRECTION_PUSH)&&
                   (v.direct_transport()=="http"||v.direct_transport()=="https")&&v.http_status()==401&&v.requests()==1&&v.exit_code()!=0&&
                   v.loopback_only()&&!v.credentials_sent()&&v.production_auth_unknown()&&v.source_identity_config_head_verified()&&
                   !v.automatic_retry()&&!v.remote_write_performed()&&v.receipt_consumed()){
                    r->state=Completed;authObservations_.insert(r->id,AuthObservation{int(v.direction()),v.exit_code(),v.http_status(),v.requests(),QString::fromStdString(v.direct_transport()),r->repository,r->tree,r->request,r->generation});
                }
            }break;
        case R::kLiveFetchPreview:
            if(q.has_live_fetch_observation()&&!fetchDigest.isEmpty()){
                const auto &v=q.live_fetch_observation();
                gitdock::v1::LiveFetchPreview selected;selected.set_tree_id(v.tree_id());selected.set_remote_name(v.remote_name());
                selected.set_workspace_id(v.workspace_id());selected.set_explicitly_consented(true);
                selected.set_reviewed_local_oid(v.local_oid());selected.set_reviewed_remote_oid(v.remote_oid());
                const auto len=v.object_format()=="sha1"?40u:v.object_format()=="sha256"?64u:0u;
                const auto oid=[&](const std::string &o){return o.size()==len&&validBornOid(o)&&o.find_first_not_of('0')!=std::string::npos;};
                if(sameTree(v.tree_id())&&scope(selected.SerializeAsString())==fetchDigest&&
                   oid(v.local_oid())&&oid(v.remote_oid())&&oid(v.local_tree_oid())&&oid(v.remote_tree_oid())&&
                   v.private_receiver_verified()&&v.source_config_unchanged()&&v.source_head_unchanged()&&!v.network_used()&&
                   v.pack_bytes()>0&&v.pack_bytes()<=4u*1024u*1024u&&
                   quint64(v.added())+v.modified()+v.unchanged()<=2000&&quint64(v.removed())+v.modified()+v.unchanged()<=2000&&
                   (v.local_tree_oid()!=v.remote_tree_oid()||(!v.added()&&!v.removed()&&!v.modified()))){
                    r->state=Completed;verifiedFetchObservations_.insert(r->id,FetchObservation{
                        v.pack_bytes(),v.added(),v.removed(),v.modified(),v.unchanged(),QString::fromStdString(v.object_format())});
                }
            }break;
        case R::kPatchInput:
            if(q.has_patch_input()){const auto &v=q.patch_input();using namespace gitdock::v1;
                if(v.mode()!=PATCH_MAIL_PARSE){r->state=v.mode()==PATCH_MAIL_IMPORT_CHECK&&v.status()=="paused_private_preview"?Failed:Completed;}
                else if(v.has_mail_parse()&&sameTree(v.tree_id())&&!sameTipDigest.isEmpty()&&sameTipDigest==scope(v.tree_id()+v.input_digest())&&digest(QString::fromStdString(v.input_digest()))&&v.mail_parse().native_exit_known()&&!v.applicable()){
                    const auto &m=v.mail_parse();
                    if(m.partial()&&v.status()=="parsed_partial"&&m.reason()!=MAIL_PARSE_REASON_UNSPECIFIED){r->state=Failed;r->error=int(m.native_exit_code()!=0?GIT_FAILED:INVALID_REQUEST);}
                    else if(!m.partial()&&v.status()=="parsed"&&m.native_exit_code()==0&&!m.native_warning_observed()&&m.reason()==MAIL_PARSE_REASON_UNSPECIFIED&&m.message_present()&&m.patch_present())r->state=Completed;
                }
            }break;
        case R::kStoragePack:
            if(q.has_storage_pack()){const auto &v=q.storage_pack();gitdock::v1::StoragePackQuery selected;selected.set_tree_id(v.tree_id());*selected.mutable_commit_oids()=v.commit_oids();
                bool exact=sameTree(v.tree_id())&&!sameTipDigest.isEmpty()&&sameTipDigest==scope(selected.SerializeAsString())&&v.source_snapshot_rechecked()&&v.commit_oids_size()>0&&v.commit_oids_size()<=16&&v.input_rows_size()==v.commit_oids_size();bool rejected=false;
                for(int i=0;exact&&i<v.input_rows_size();++i){const auto &row=v.input_rows(i);exact=validBornOid(row.oid())&&row.oid()==v.commit_oids(i)&&((row.state()==gitdock::v1::PACK_INPUT_COMMIT&&row.object_type()=="commit")||(row.state()==gitdock::v1::PACK_INPUT_MISSING&&row.object_type().empty())||(row.state()==gitdock::v1::PACK_INPUT_NOT_COMMIT&&(row.object_type()=="tree"||row.object_type()=="blob"||row.object_type()=="tag")));rejected|=row.state()!=gitdock::v1::PACK_INPUT_COMMIT;}
                if(exact&&rejected&&v.inputs_rejected()&&!v.packing_attempted()&&v.pack().empty()&&v.index().empty()&&v.pack_id().empty()&&v.pack_sha256().empty()&&v.index_sha256().empty()&&v.objects()==0&&v.export_plan_id().empty()){r->state=Failed;r->error=int(gitdock::v1::INVALID_REQUEST);}
                else if(exact&&!rejected&&!v.inputs_rejected()&&v.packing_attempted()&&validBornOid(v.pack_id())&&v.objects()>0&&v.pack().size()>0&&v.pack().size()<=384*1024&&v.index().size()>0&&v.index().size()<=192*1024&&QCryptographicHash::hash(QByteArray::fromStdString(v.pack()),QCryptographicHash::Sha256).toHex().toStdString()==v.pack_sha256()&&QCryptographicHash::hash(QByteArray::fromStdString(v.index()),QCryptographicHash::Sha256).toHex().toStdString()==v.index_sha256())r->state=Completed;
            }break;
        case R::kStorageIndex:
            if(q.has_storage_index()){const auto &v=q.storage_index();const bool bound=sameTree(v.tree_id())&&!sameTipDigest.isEmpty()&&sameTipDigest==scope(v.tree_id()+v.pack_sha256()+std::to_string(v.input_bytes()))&&digest(QString::fromStdString(v.pack_sha256()))&&v.input_bytes()<=384*1024&&v.source_context_rechecked();
                if(bound&&v.state()==gitdock::v1::INDEX_INPUT_VERIFIED&&v.checksum_checked()&&v.checksum_matches()&&v.native_strict_attempted()&&v.native_strict_verified()&&v.objects()>0&&v.objects()==v.declared_objects()&&validBornOid(v.pack_id())&&v.index().size()>0&&v.index().size()<=192*1024&&QCryptographicHash::hash(QByteArray::fromStdString(v.index()),QCryptographicHash::Sha256).toHex().toStdString()==v.index_sha256())r->state=Completed;
                else if(bound&&v.state()>=gitdock::v1::INDEX_INPUT_TRUNCATED&&v.state()<=gitdock::v1::INDEX_INPUT_NATIVE_STRICT_REJECTED&&!v.native_strict_verified()&&v.index().empty()&&v.index_sha256().empty()&&v.pack_id().empty()&&v.objects()==0&&v.export_plan_id().empty()){r->state=Failed;r->error=int(gitdock::v1::GIT_FAILED);}
            }break;
        case R::kStoragePackPublish:
            if(q.has_storage_pack_publish()){const auto &v=q.storage_pack_publish();const auto check=[&](const gitdock::v1::StoragePackMemberReceipt &m,const QString &expected,uint cap){return !expected.isEmpty()&&m.created()&&m.verified()&&digest(QString::fromStdString(m.sha256()))&&m.bytes()>0&&m.bytes()<=cap&&scope(v.export_plan_id()+v.pack_id()+m.file_name()+m.sha256()+std::to_string(m.bytes()))==expected;};
                if(sameTree(v.tree_id())&&v.export_plan_id().size()==32&&validBornOid(v.pack_id())&&v.complete()&&v.source_snapshot_rechecked()&&(!sameTipDigest.isEmpty()||!conflictDigest.isEmpty())&&(sameTipDigest.isEmpty()?!v.has_pack():v.has_pack()&&check(v.pack(),sameTipDigest,384u*1024u))&&(conflictDigest.isEmpty()?!v.has_index():v.has_index()&&check(v.index(),conflictDigest,192u*1024u)))r->state=Completed;
            }break;
        case R::kStorageStreamPublish:
            if(q.has_storage_stream_publish()){const auto &v=q.storage_stream_publish();if(sameTree(v.tree_id())&&v.export_plan_id().size()==32&&!sameTipDigest.isEmpty()&&sameTipDigest==scope(v.export_plan_id()+v.sha256()+std::to_string(v.bytes()))&&v.destination_created()&&v.published_verified()&&v.source_snapshot_rechecked()&&v.bytes()>0&&v.bytes()<=384*1024&&digest(QString::fromStdString(v.sha256())))r->state=Completed;}break;
        case R::kStorageStaticExport:
            if(q.has_storage_static_export()){
                const auto &v=q.storage_static_export();if(sameTree(v.tree_id())&&v.export_plan_id().size()==32&&!sameTipDigest.isEmpty()&&sameTipDigest==scope(v.export_plan_id()+v.zip_sha256()+std::to_string(v.zip_bytes()))&&v.destination_created()&&v.published_verified()&&v.source_snapshot_rechecked()&&v.zip_bytes()>0&&v.zip_bytes()<=64*1024&&digest(QString::fromStdString(v.zip_sha256())))r->state=Completed;
            }break;
        case R::kStorageStaticInfo:
            if(q.has_storage_static_info()){
                const auto &v=q.storage_static_info();
                if(sameTree(v.tree_id())&&v.verified()&&v.independent_ref_catalog_verified()&&v.source_snapshot_rechecked()&&v.peeled_refs()<=v.direct_refs()&&
                   digest(QString::fromStdString(v.info_refs_sha256()))&&digest(QString::fromStdString(v.info_packs_sha256())))r->state=Completed;
            }break;
        case R::kMaintenanceIntegrity:
            if(q.has_maintenance_integrity()&&!sameTipDigest.isEmpty()){
                using namespace gitdock::v1;const auto &v=q.maintenance_integrity();MaintenanceIntegrityQuery selected;
                selected.set_tree_id(v.tree_id());selected.set_reachability(v.reachability());selected.set_ignore_reflogs(v.ignore_reflogs());
                bool valid=sameTree(v.tree_id())&&scope(selected.SerializeAsString())==sameTipDigest&&v.root_count()<=4096&&v.rows_size()<=4000&&v.ByteSizeLong()<=2*1024*1024;
                QSet<QString> seen;size_t width=0;bool problem=false;
                for(const auto &row:v.rows()){
                    const int k=row.kind();const bool object=k==MAINTENANCE_INTEGRITY_KIND_DANGLING||k==MAINTENANCE_INTEGRITY_KIND_UNREACHABLE||k==MAINTENANCE_INTEGRITY_KIND_MISSING;
                    const bool typed=row.object_type()=="commit"||row.object_type()=="tree"||row.object_type()=="blob"||row.object_type()=="tag";
                    const bool oid=validBornOid(row.oid())&&row.oid().find_first_not_of('0')!=std::string::npos;
                    if(oid){if(width&&width!=row.oid().size())valid=false;width=row.oid().size();}
                    const auto key=QString::number(k)+"|"+QString::fromStdString(row.oid())+"|"+QString::fromStdString(row.object_type());
                    valid&=k>=MAINTENANCE_INTEGRITY_KIND_DANGLING&&k<=MAINTENANCE_INTEGRITY_KIND_OTHER&&!seen.contains(key)&&(object?(typed&&oid):(row.object_type().empty()&&(row.oid().empty()||oid)))&&
                        (v.reachability()||(k!=MAINTENANCE_INTEGRITY_KIND_DANGLING&&k!=MAINTENANCE_INTEGRITY_KIND_UNREACHABLE));
                    problem|=k>=MAINTENANCE_INTEGRITY_KIND_MISSING;seen.insert(key);
                }
                // Completed means a typed bounded query receipt, not health.
                if(valid&&!(v.complete()&&problem)&&!(!v.complete()&&v.rows_size()==0))r->state=Completed;
            }break;
        case R::kMaintenanceRepackPreview:
            if(q.has_maintenance_repack_preview()){
                using namespace gitdock::v1;const auto &v=q.maintenance_repack_preview();const auto state=v.verification_state();
                if(sameTree(v.tree_id())&&v.required_objects()>0&&v.required_objects()<=5000&&v.missing_required_objects()<=v.required_objects()){
                    if(state==MAINTENANCE_REPACK_VERIFIED&&v.verified()&&!v.missing_required_objects()&&v.packs_size()>0&&v.packs_size()<=8&&v.after_bytes()>0){
                        QSet<QString> ids;quint64 bytes=0;unsigned objects=0;bool exact=true;
                        for(const auto &p:v.packs()){const auto id=QString::fromStdString(p.pack_id());if(!validBornOid(p.pack_id())||p.pack_id().find_first_not_of('0')==std::string::npos||ids.contains(id)||!p.bytes()||p.bytes()>128u*1024u*1024u||!p.objects()||p.objects()>5000){exact=false;break;}ids.insert(id);bytes+=p.bytes();objects+=p.objects();}
                        if(exact&&bytes==v.after_bytes()&&bytes<=128u*1024u*1024u&&objects<=5000&&objects>=v.required_objects())r->state=Completed;
                    }else if(state>=MAINTENANCE_REPACK_PAIR_INCOMPLETE&&state<=MAINTENANCE_REPACK_REQUIRED_SET_CHANGED&&!v.verified()&&v.packs_size()==0&&!v.after_bytes()&&
                        ((state==MAINTENANCE_REPACK_REQUIRED_OBJECT_MISSING)==(v.missing_required_objects()>0))){r->state=Failed;r->error=int(gitdock::v1::GIT_FAILED);}
                }
            }break;
        case R::kMaintenancePack:
            if(q.has_maintenance_pack()){const auto &v=q.maintenance_pack();if(sameTree(v.tree_id())&&validBornOid(v.pack_id())&&!sameTipDigest.isEmpty()&&scope(v.tree_id()+v.pack_id())==sameTipDigest){
                if(v.state()==gitdock::v1::PACK_FILE_VERIFIED&&v.verified()&&v.pack_present()&&v.index_present()&&v.pack_checksum_checked()&&v.pack_checksum_matches()&&v.rows_size()>0&&v.declared_objects()==static_cast<unsigned>(v.rows_size()))r->state=Completed;
                else if(v.state()!=gitdock::v1::PACK_FILE_VERIFIED&&v.state()!=gitdock::v1::MAINTENANCE_PACK_FILE_STATE_UNSPECIFIED&&!v.verified()&&v.rows_size()==0){r->state=Failed;r->error=int(gitdock::v1::GIT_FAILED);}
            }}break;
        case R::kMaintenanceIndex:
            if(q.has_maintenance_index()){const auto &v=q.maintenance_index();if(sameTree(v.tree_id())&&validBornOid(v.pack_id())&&!sameTipDigest.isEmpty()&&scope(v.tree_id()+v.pack_id())==sameTipDigest){
                if(v.state()==gitdock::v1::PACK_INDEX_VERIFIED&&v.verified()&&v.index_present()&&v.pack_present()&&v.rows_size()>0&&(!v.v2_checksum_checked()||v.v2_checksum_matches()))r->state=Completed;
                else if(v.state()!=gitdock::v1::PACK_INDEX_VERIFIED&&v.state()!=gitdock::v1::MAINTENANCE_PACK_INDEX_STATE_UNSPECIFIED&&!v.verified()&&v.rows_size()==0){r->state=Failed;r->error=int(gitdock::v1::GIT_FAILED);}
            }}break;
        case R::kStorageCapability:
            if(q.has_storage_capability()){
                const auto &v=q.storage_capability();gitdock::v1::StorageCapabilityQuery selected;selected.set_tree_id(v.tree_id());selected.set_kind(v.kind());selected.set_listener_port(v.listener_port());
                static const std::array<const char*,8> commands{"fetch-pack","send-pack","upload-pack","receive-pack","upload-archive","daemon","http-backend","shell"};
                const int k=int(v.kind());const bool listener=k==6&&v.listener_port()>0&&v.listener_port()<=65535;
                const bool coherent=listener?(!v.ipv4_listening()||v.ipv4_observed())&&(!v.ipv6_listening()||v.ipv6_observed()):v.listener_port()==0&&!v.ipv4_observed()&&!v.ipv6_observed()&&!v.ipv4_listening()&&!v.ipv6_listening();
                if(k>=1&&k<=int(commands.size())&&coherent&&v.checked()&&!v.history_collected()&&!v.git_version().empty()&&v.command()==commands[k-1]&&sameTree(v.tree_id())&&!sameTipDigest.isEmpty()&&scope(selected.SerializeAsString())==sameTipDigest)r->state=Completed;
            }break;
        case R::kMaintenanceRedundant:
            // Only a capability discovery query. No historical analysis,
            // maintenance execution, deletion or remote operation occurred.
            if(q.has_maintenance_redundant()){const auto &v=q.maintenance_redundant();if(sameTree(v.tree_id())&&v.capability_checked()&&!v.history_collected()&&!v.git_version().empty())r->state=Completed;}break;
        case R::kMaintenanceTask:
            if(q.has_maintenance_task()){
                using namespace gitdock::v1;
                const auto &v=q.maintenance_task();MaintenanceTaskQuery selected;selected.set_tree_id(v.tree_id());selected.set_kind(v.kind());
                if(sameTree(v.tree_id())&&!sameTipDigest.isEmpty()&&scope(selected.SerializeAsString())==sameTipDigest&&!v.dependent_write_authorized()){
                    if(v.kind()==MAINTENANCE_TASK_KIND_GRAPH_SIMULATION){
                        if(v.busy()&&!v.captured()&&!v.task_completed()&&!v.readback_verified()){r->state=Failed;r->error=BUSY;}
                        else if(!v.busy()&&v.captured()&&v.task_completed()&&v.readback_verified())r->state=Completed;
                    }else if(v.kind()==MAINTENANCE_TASK_KIND_MIDX_VERIFY&&v.generated_layers()==0){
                        const bool attempted=!v.busy()&&v.captured()&&v.task_completed()&&v.native_verify_attempted()&&v.native_verify_exit_code_known()&&v.private_verifier_inputs_unchanged()&&v.source_unchanged();
                        if(v.busy()&&!v.captured()&&!v.task_completed()&&!v.readback_verified()&&!v.native_verify_attempted()&&!v.native_verify_exit_code_known()&&v.native_verify_exit_code()==0&&!v.private_verifier_inputs_unchanged()&&!v.source_unchanged()&&v.verification_state()==MAINTENANCE_VERIFIER_STATE_UNKNOWN){r->state=Failed;r->error=BUSY;}
                        else if(attempted&&v.native_verify_exit_code()==0&&v.readback_verified()&&v.verification_state()==MAINTENANCE_VERIFIER_STATE_PASSED)r->state=Completed;
                        else if(attempted&&v.native_verify_exit_code()!=0&&!v.readback_verified()&&v.verification_state()==MAINTENANCE_VERIFIER_STATE_NATIVE_REJECTED){r->state=Failed;r->error=GIT_FAILED;}
                    }
                }
            }break;
        case R::kMaintenanceGcPlan:
            if(q.has_maintenance_gc_plan()){
                const auto &v=q.maintenance_gc_plan();
                if(sameTree(v.tree_id())){
                    if(v.busy()&&!v.check_complete()&&!v.space_known()){r->state=Failed;r->error=gitdock::v1::BUSY;}
                    else if(!v.busy()&&v.check_complete()&&v.space_known()&&v.duplicates_known()&&v.integrity_complete())r->state=Completed;
                }
            }break;
        case R::kSelectedPackUnpack:
            if(q.has_selected_pack_unpack()){const auto &v=q.selected_pack_unpack();const auto &x=v.selection();if(v.has_selection()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&sameTipDigest==scope(x.SerializeAsString())&&x.explicitly_read_selected()&&!v.execution_allowed()&&v.selected_input_rechecked()&&v.target_snapshot_rechecked()&&digest(QString::fromStdString(v.input_sha256()))&&v.input_bytes()<=384*1024){
                using namespace gitdock::v1;
                if(v.state()==SELECTED_PACK_UNPACK_STATE_VERIFIED&&v.input_bytes()>=12+v.pack_id().size()/2&&v.trailer_start()==v.input_bytes()-v.pack_id().size()/2&&v.range_start()==0&&v.range_end_exclusive()==0&&v.checksum_checked()&&v.checksum_matches()&&v.native_strict_attempted()&&v.native_strict_verified()&&v.private_unpack_verified()&&validBornOid(v.pack_id())&&digest(QString::fromStdString(v.observation_id()))&&(x.expected_observation_id().empty()||x.expected_observation_id()==v.observation_id())&&v.declared_objects()>0&&v.declared_objects()<=5000&&quint64(v.existing_objects())+v.missing_objects()==v.declared_objects())r->state=Completed;
                else if(!v.private_unpack_verified()&&v.observation_id().empty()&&v.range_start()<=v.range_end_exclusive()&&v.range_end_exclusive()<=v.input_bytes()){
                    if(v.state()==SELECTED_PACK_UNPACK_STATE_TRUNCATED||v.state()==SELECTED_PACK_UNPACK_STATE_MAGIC_INVALID||v.state()==SELECTED_PACK_UNPACK_STATE_CHECKSUM_MISMATCH||v.state()==SELECTED_PACK_UNPACK_STATE_NATIVE_STRICT_REJECTED){r->state=Failed;r->error=int(GIT_FAILED);}
                    else if(v.state()==SELECTED_PACK_UNPACK_STATE_VERSION_UNSUPPORTED||v.state()==SELECTED_PACK_UNPACK_STATE_COUNT_UNSUPPORTED){r->state=Failed;r->error=int(UNSUPPORTED);}
                }
            }}break;
        case R::kSelectedStreamTarget:
            if(q.has_selected_stream_target()){const auto &v=q.selected_stream_target();const auto &x=v.selection();if(v.has_selection()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&sameTipDigest==scope(x.SerializeAsString())&&x.explicitly_read_selected()&&!v.execution_allowed()&&v.target_state()==gitdock::v1::MIGRATION_PATH_STATE_EMPTY&&v.independently_verified()&&v.selected_target_rechecked()&&digest(QString::fromStdString(v.observation_id()))&&digest(QString::fromStdString(v.stream_sha256()))&&v.stream_bytes()>0&&v.stream_bytes()<=384*1024&&v.commits()>0&&validBornOid(v.private_tip()))r->state=Completed;}break;
        case R::kMigrationTargetReview:
            if(q.has_migration_target_review()){
                const auto &v=q.migration_target_review();
                if(v.has_selection()&&sameTree(v.selection().tree_id())&&!sameTipDigest.isEmpty()&&sameTipDigest==scope(v.selection().SerializeAsString())&&
                    v.selection().explicitly_selected()&&digest(QString::fromStdString(v.observation_id()))&&
                    !v.execution_allowed()&&!v.remote_access_checked()&&!v.target_write_permission_verified())r->state=Completed;
            }break;
        case R::kResetReadbackPrepare:
            if(q.has_reset_readback_prepare()){
                const auto &v=q.reset_readback_prepare();
                if(v.has_selection()&&sameTree(v.selection().tree_id())&&!sameTipDigest.isEmpty()&&sameTipDigest==scope(v.selection().SerializeAsString())&&
                   v.selection().explicitly_observe()&&v.plan_id()==q.request_id()&&v.archive_independently_verified()&&v.source_before_verified()&&!v.app_source_reset_executed()&&
                   digest(QString::fromStdString(v.selection().manifest_digest()))&&digest(QString::fromStdString(v.selection().expected_lease())))r->state=Completed;
            }break;
        case R::kResetReadback:
            if(q.has_reset_readback()){
                const auto &v=q.reset_readback();
                if(v.has_query()&&sameTree(v.query().tree_id())&&!sameTipDigest.isEmpty()&&sameTipDigest==scope(v.query().SerializeAsString())&&
                   v.query().explicitly_observe()&&v.query().plan_id()&&v.status()=="observed_matching_transition"&&
                   v.archive_unchanged()&&v.ref_log_matched()&&v.index_matches()&&v.worktree_matches()&&!v.app_source_reset_executed()&&
                   validBornOid(v.head_before())&&validBornOid(v.actual_head())&&v.head_before().size()==v.actual_head().size()&&v.head_before()!=v.actual_head()&&
                   v.actual_head()==v.expected_head()&&digest(QString::fromStdString(v.manifest_digest()))&&v.paths_size()<=64&&
                   std::all_of(v.paths().begin(),v.paths().end(),[](const auto &p){return !p.path_key().empty()&&p.actual_index_oid()==p.expected_index_oid()&&p.actual_worktree_digest()==p.expected_worktree_digest();}))r->state=Completed;
            }break;
        case R::kDurableBackupExport:
            if(q.has_durable_backup_export()){
                const auto &v=q.durable_backup_export();
                if(v.has_query()&&sameTree(v.query().tree_id())&&v.status()=="published_verified"&&v.raw_index_verified()&&v.logical_restore_verified())r->state=Completed;
            }break;
        case R::kDurableBackupRestore:
            if(q.has_durable_backup_restore()){
                const auto &v=q.durable_backup_restore();
                if(v.has_query()&&v.query().has_backup()&&sameTree(v.query().backup().tree_id())&&v.raw_index_verified()&&v.logical_restore_verified())r->state=Completed;
            }break;
        case R::kDurableRestoreTarget:
            if(q.has_durable_restore_target()){
                const auto &v=q.durable_restore_target();
                if(v.has_query()&&v.query().has_backup()&&sameTree(v.query().backup().tree_id())){
                    if(!v.query().execute()&&v.status()=="ready"&&!v.destination_created()&&v.logical_verified()&&v.raw_index_verified())r->state=Completed;
                    else if(v.query().execute()&&v.status()=="published_verified"&&v.destination_created()&&v.destination_verified()&&v.logical_verified()&&v.raw_index_verified()&&v.archive_unchanged())r->state=Completed;
                }
            }break;
        case R::kOrdinaryUntrackBackup:
            if(q.has_ordinary_untrack_backup()){
                const auto &v=q.ordinary_untrack_backup();
                if(sameTree(v.tree_id())&&v.independently_verified()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)r->state=Completed;
            }break;
        case R::kOrdinaryUntrackConfirm:
        case R::kOrdinaryUntrackStatus:
            if((r->action==R::kOrdinaryUntrackConfirm&&q.has_ordinary_untrack_confirm())||
               (r->action==R::kOrdinaryUntrackStatus&&q.has_ordinary_untrack_status())){
                const auto &v=r->action==R::kOrdinaryUntrackConfirm?q.ordinary_untrack_confirm():q.ordinary_untrack_status();
                if(sameTree(v.tree_id())&&v.plan_id().size()==32){
                    if(v.phase()==gitdock::v1::ORDINARY_UNTRACK_PHASE_COMPLETED&&v.durable_backup_verified()&&v.readback_verified()&&v.working_file_retained()&&v.index_only())r->state=Completed;
                    else if(v.phase()==gitdock::v1::ORDINARY_UNTRACK_PHASE_REFUSED)r->state=Failed;
                }
            }break;
        case R::kLiveFetchPublishPrepare:
        case R::kLiveFetchPublishConfirm:
        case R::kLiveFetchPublishRecheck:
            if(q.has_live_fetch_publication()){
                const auto &v=q.live_fetch_publication();
                if(sameTree(v.tree_id())&&v.plan_id().size()==32&&!v.unknown()){
                    if(r->action==R::kLiveFetchPublishPrepare&&v.plan_ready()&&v.absence_backed_up()&&v.receipt_digest().size()==32)r->state=Completed;
                    else if(r->action!=R::kLiveFetchPublishPrepare&&v.completed()&&v.other_source_bytes_unchanged()&&v.receiver_unchanged()&&v.observed_tracking_oid()==v.candidate_oid()&&!v.candidate_oid().empty())r->state=Completed;
                }
            }break;
        case R::kControlledImportPrepare:
        case R::kControlledImportConfirm:
        case R::kControlledImportRecheck:
            if(q.has_controlled_import_publication()){
                const auto &v=q.controlled_import_publication();
                if(sameTree(v.tree_id())&&v.plan_id().size()==32&&v.exact_backup_and_material()&&!v.unknown()){
                    if(r->action==R::kControlledImportPrepare&&v.plan_ready()&&v.receipt_digest().size()==32)r->state=Completed;
                    else if(r->action!=R::kControlledImportPrepare&&v.completed()&&v.pack_present_verified()&&v.index_present_verified()&&v.source_object_closure_verified()&&v.source_config_head_verified()&&v.receiver_unchanged()&&v.observed_tracking_oid()==v.candidate_oid()&&!v.candidate_oid().empty())r->state=Completed;
                }
            }break;
        case R::kOrdinaryTrackingPrepare:
        case R::kOrdinaryTrackingConfirm:
        case R::kOrdinaryTrackingRecheck:
            if(q.has_ordinary_tracking_publication()){
                const auto &v=q.ordinary_tracking_publication();
                const bool backedUp=v.expected_old_oid().empty()?v.absence_backed_up():
                    (v.exact_old_ref_backed_up()&&v.fast_forward_verified()&&v.expected_old_oid().size()==v.candidate_oid().size());
                if(sameTree(v.tree_id())&&v.plan_id().size()==32&&!v.unknown()&&backedUp){
                    if(r->action==R::kOrdinaryTrackingPrepare&&v.plan_ready()&&v.receipt_digest().size()==32)r->state=Completed;
                    else if(r->action!=R::kOrdinaryTrackingPrepare&&v.completed()&&v.source_config_head_verified()&&v.receiver_unchanged()&&v.only_tracking_written_by_core()&&v.observed_tracking_oid()==v.candidate_oid()&&!v.candidate_oid().empty())r->state=Completed;
                }
            }break;
        case R::kUnbornUnstagePreview:
            if(q.has_unborn_unstage_preview()){
                const auto &v=q.unborn_unstage_preview();if(v.has_selection()&&sameTree(v.selection().tree_id())&&v.index_present()&&v.empty_base()&&v.raw_only()&&!v.execution_allowed()&&v.session_id()==q.request_id()&&v.total_rows()>1&&v.total_rows()==static_cast<unsigned>(v.lines_size()))r->state=Completed;
            }break;
        case R::kUnbornUnstageReview:
            if(q.has_unborn_unstage_review()){
                const auto &x=q.unborn_unstage_review();if(x.has_review()){const auto &v=x.review();if(v.has_selection()&&sameTree(v.selection().tree_id())&&x.index_present()&&x.empty_base()&&v.head_oid().empty()&&validBornOid(v.old_index_oid())&&v.old_index_oid()!=v.candidate_oid()&&v.plan_id().size()==32&&v.private_index_verified()&&v.raw_only()&&v.source_candidate_exists()!=v.new_blob_required()&&validBornOid(v.candidate_oid())&&v.selected_edits()>0&&x.result_lines()>0&&x.result_lines()==v.unselected_edits()&&x.result_lines()==static_cast<unsigned>(x.candidate_rows_size()))r->state=Completed;}
            }break;
        case R::kUnbornSharedRuleReview:
            if(q.has_unborn_shared_rule_review()){const auto &v=q.unborn_shared_rule_review();const auto &x=v.query();if(v.has_query()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&scope(x.SerializeAsString())==sameTipDigest&&x.explicitly_read_shared_rule()&&x.explicitly_review_new_blob()&&v.actual_rule_verified()&&v.private_match_verified()&&v.shared_file_not_ignored()&&!v.execution_allowed()&&v.exact_rule()=="/"+x.literal_path()+"\n"&&v.has_verified_selection()&&v.verified_selection().has_selection()&&v.verified_selection().selection().has_selection()&&v.verified_selection().selection().selection().path_key()==".gitignore"&&v.verified_selection().selection().selection().tree_id()==x.tree_id()&&v.verified_selection().selection().selection().staged_snapshot_id()==x.staged_snapshot_id()&&v.has_candidate()&&v.candidate().has_review()&&v.candidate().review().has_selection()&&v.candidate().review().selection().SerializeAsString()==v.verified_selection().selection().selection().SerializeAsString()&&v.candidate().review().plan_id().size()==32&&v.candidate().review().private_index_verified()&&v.candidate().review().selected_edits()==1&&v.candidate().review().unselected_edits()==0&&v.candidate().result_lines()==1&&validBornOid(v.candidate().review().candidate_oid()))r->state=Completed;}break;
        case R::kUnbornStagePreview:
            if(q.has_unborn_stage_preview()){
                const auto &v=q.unborn_stage_preview();if(v.has_selection()&&sameTree(v.selection().tree_id())&&v.empty_base()&&v.raw_only()&&!v.execution_allowed()&&v.session_id()==q.request_id()&&v.total_rows()>0&&v.total_rows()==static_cast<unsigned>(v.lines_size()))r->state=Completed;
            }break;
        case R::kUnbornStageReview:
            if(q.has_unborn_stage_review()){
                const auto &x=q.unborn_stage_review();if(x.has_review()){const auto &v=x.review();if(v.has_selection()&&sameTree(v.selection().tree_id())&&x.empty_base()&&v.head_oid().empty()&&v.old_index_oid().empty()&&v.plan_id().size()==32&&v.private_index_verified()&&v.raw_only()&&v.source_candidate_exists()!=v.new_blob_required()&&validBornOid(v.candidate_oid())&&x.result_lines()==v.selected_edits()&&x.result_lines()==static_cast<unsigned>(x.candidate_rows_size()))r->state=Completed;}
            }break;
        case R::kUnbornUnstageBackup:
        case R::kUnbornStageBackup:
        case R::kOrdinaryStagePublicationBackup:
            if((r->action==R::kUnbornUnstageBackup&&q.has_unborn_unstage_backup())||(r->action==R::kUnbornStageBackup&&q.has_unborn_stage_backup())||(r->action==R::kOrdinaryStagePublicationBackup&&q.has_ordinary_stage_publication_backup())){
                const auto &v=r->action==R::kUnbornUnstageBackup?q.unborn_unstage_backup():r->action==R::kUnbornStageBackup?q.unborn_stage_backup():q.ordinary_stage_publication_backup();
                if(sameTree(v.tree_id())&&v.independently_verified()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)r->state=Completed;
            }break;
        case R::kUnbornUnstageConfirm:
        case R::kUnbornUnstageStatus:
        case R::kUnbornStageConfirm:
        case R::kUnbornStageStatus:
        case R::kOrdinaryStagePublicationConfirm:
        case R::kOrdinaryStagePublicationStatus:
            if((r->action==R::kUnbornUnstageConfirm&&q.has_unborn_unstage_confirm())||(r->action==R::kUnbornUnstageStatus&&q.has_unborn_unstage_status())||(r->action==R::kUnbornStageConfirm&&q.has_unborn_stage_confirm())||(r->action==R::kUnbornStageStatus&&q.has_unborn_stage_status())||
               (r->action==R::kOrdinaryStagePublicationConfirm&&q.has_ordinary_stage_publication_confirm())||
               (r->action==R::kOrdinaryStagePublicationStatus&&q.has_ordinary_stage_publication_status())){
                const auto &v=r->action==R::kUnbornUnstageConfirm?q.unborn_unstage_confirm():r->action==R::kUnbornUnstageStatus?q.unborn_unstage_status():r->action==R::kUnbornStageConfirm?q.unborn_stage_confirm():r->action==R::kUnbornStageStatus?q.unborn_stage_status():r->action==R::kOrdinaryStagePublicationConfirm?q.ordinary_stage_publication_confirm():q.ordinary_stage_publication_status();
                if(sameTree(v.tree_id())&&v.plan_id().size()==32){
                    if(v.phase()==gitdock::v1::ORDINARY_STAGE_PUBLICATION_PHASE_COMPLETED&&v.durable_backup_verified()&&v.readback_verified()&&v.working_file_retained()&&
                        (v.index_only()?(!v.new_blob_may_exist()&&!v.new_blob_verified()):(v.new_blob_may_exist()&&v.new_blob_verified()))&&
                        (v.verified_candidate_oid().size()==40||v.verified_candidate_oid().size()==64)&&v.verified_candidate_oid().find_first_not_of("0123456789abcdef")==std::string::npos)r->state=Completed;
                    else if(v.phase()==gitdock::v1::ORDINARY_STAGE_PUBLICATION_PHASE_REFUSED&&!v.readback_verified()&&!v.new_blob_may_exist()&&!v.new_blob_verified())r->state=Failed;
                }
            }break;
        case R::kLinkedStagePreview:
            if(q.has_linked_stage_preview()){const auto &v=q.linked_stage_preview();if(sameTree(v.tree_id())&&v.raw_only()&&!v.execution_allowed()&&v.preview_id()>0&&v.total_rows()==static_cast<unsigned>(v.lines_size()))r->state=Completed;}break;
        case R::kLinkedStageGuard: // This endpoint's normal success is deliberately impossible.
            break;
        case R::kOrdinaryTwoLayer:
            if(q.has_ordinary_two_layer()){const auto &v=q.ordinary_two_layer();if(v.has_selection()&&sameTree(v.selection().tree_id())&&v.raw_only()&&v.plan_id()>0&&v.selection_epoch()>0&&v.has_head_to_index()&&v.has_index_to_worktree()&&validBornOid(v.head_oid())&&validBornOid(v.head_blob_oid())&&validBornOid(v.index_blob_oid())&&v.head_blob_oid().size()==v.head_oid().size()&&v.index_blob_oid().size()==v.head_oid().size()&&v.head_to_index().disposition()!=gitdock::v1::WORKTREE_UNSPECIFIED&&v.index_to_worktree().disposition()!=gitdock::v1::WORKTREE_UNSPECIFIED)r->state=Completed;}break;
        case R::kBinaryConflict:
            if(q.has_binary_conflict()){const auto &v=q.binary_conflict();
                if(v.has_query()&&sameTree(v.query().tree_id())&&!conflictDigest.isEmpty()&&scope(v.query().SerializeAsString())==conflictDigest&&privateConflictShape(v,false))r->state=Completed;
            }break;
        case R::kTextConflict:
            if(q.has_text_conflict()){const auto &v=q.text_conflict();const auto &p=v.proof();const auto &t=v.query();const auto choice=t.choice();
                const bool manual=choice==gitdock::v1::TEXT_CONFLICT_MANUAL;
                const bool observed=choice==gitdock::v1::TEXT_CONFLICT_OBSERVE;
                if(v.has_query()&&v.has_proof()&&sameTree(t.tree_id())&&!conflictDigest.isEmpty()&&scope(t.SerializeAsString())==conflictDigest&&
                    t.explicitly_read_selected()&&t.path_key()==p.query().path_key()&&t.tree_id()==p.query().tree_id()&&t.snapshot_id()==p.query().snapshot_id()&&
                    !v.execution_allowed()&&v.source_working_rechecked()&&v.binding().size()==32&&v.live_sha256().size()==32&&v.live_size()<=65536&&v.blocks_size()>0&&v.blocks_size()<=128&&
                    (v.live_mode()==0644||v.live_mode()==0755)&&textConflictShape(v)&&privateConflictShape(p,manual)&&
                    ((observed&&p.query().choice()==gitdock::v1::BINARY_CONFLICT_OBSERVE&&t.expected_binding().empty()&&t.draft().empty())||
                     (!observed&&t.expected_binding()==v.binding()&&p.candidate_mode()==(0100000u|v.live_mode())&&
                      ((manual&&v.manual_allowed()&&p.query().choice()==gitdock::v1::BINARY_CONFLICT_STAGE2&&QCryptographicHash::hash(QByteArray::fromStdString(t.draft()),QCryptographicHash::Sha256).toStdString()==p.candidate_sha256())||
                       (!manual&&t.draft().empty()&&((choice==gitdock::v1::TEXT_CONFLICT_STAGE2&&p.query().choice()==gitdock::v1::BINARY_CONFLICT_STAGE2)||(choice==gitdock::v1::TEXT_CONFLICT_STAGE3&&p.query().choice()==gitdock::v1::BINARY_CONFLICT_STAGE3)))))))r->state=Completed;
            }break;
        case R::kMaintenanceRegistration:
            if(q.has_maintenance_registration()){const auto &v=q.maintenance_registration();if(v.has_query()&&sameTree(v.query().tree_id())&&v.rechecked()&&!v.execution_allowed()&&!v.disposition().empty())r->state=Completed;}break;
        case R::kOrdinaryBatchStatus:
            if(q.has_ordinary_batch_status()){const auto &v=q.ordinary_batch_status();if(sameTree(v.tree_id())&&v.independently_rechecked()&&v.tracked_count()<=32&&v.modified_count()<=v.tracked_count()&&v.missing_count()<=v.tracked_count()-v.modified_count()&&v.untracked_count()<=128&&((v.object_format()=="sha1"&&v.head_oid().size()==40)||(v.object_format()=="sha256"&&v.head_oid().size()==64))&&v.head_oid().find_first_not_of("0123456789abcdef")==std::string::npos)r->state=Completed;}break;
        case R::kRebaseStagedContinue:
            if(q.has_rebase_staged_continue()){const auto &v=q.rebase_staged_continue();const auto &x=v.query();if(v.has_query()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&scope(x.SerializeAsString())==sameTipDigest&&x.explicitly_review_staged()&&x.expected_step()>0&&x.expected_step()<=x.expected_total()&&v.remaining_after_current()==x.expected_total()-x.expected_step()&&v.paths_size()>0&&v.paths_size()<=128&&v.complete_index_catalog()&&v.source_metadata_rechecked()&&v.source_worktree_not_read()&&!v.execution_allowed())r->state=Completed;}break;
        case R::kOrdinaryRebaseAction:
            if(q.has_ordinary_rebase_action()){const auto &v=q.ordinary_rebase_action();if(v.has_query()&&sameTree(v.query().tree_id())&&v.source_metadata_rechecked()&&v.source_worktree_not_read()&&!v.execution_allowed()&&v.snapshot().size()==64&&v.affected_paths_size()>0&&v.remaining_after_current()==0&&((v.query().expected_snapshot().empty()&&!v.private_completed())||(!v.query().expected_snapshot().empty()&&v.snapshot()==v.query().expected_snapshot()&&v.private_completed()&&validBornOid(v.private_head_oid())&&validBornOid(v.private_tree_oid()))))r->state=Completed;}break;
        case R::kFlow10StashPreview:
            if(q.has_flow10_stash_preview()){
                const auto &v=q.flow10_stash_preview();
                if(v.has_query()&&sameTree(v.query().tree_id())&&v.target_oid()==v.query().target_oid()&&
                    v.private_head_verified()&&v.private_stash_ref_absent()&&v.source_stash_retained()&&v.source_metadata_rechecked()&&v.source_worktree_not_read()&&
                    !v.merge_abort_applicable()&&!v.execution_allowed()&&((v.status()=="conflict_private"&&v.conflicts_size()>0)||(v.status()=="clean_private"&&v.conflicts_size()==0)))r->state=Completed;
            }break;
        case R::kFlow08Review:
            if(q.has_flow08_review()){
                const auto &v=q.flow08_review();unsigned uncovered=0;
                for(const auto &row:v.commits())if(!row.remote_tracking_contains()&&!row.tag_contains()&&!row.other_worktree_contains())++uncovered;
                if(v.has_query()&&sameTree(v.query().tree_id())&&v.complete()&&!v.write_allowed()&&v.current_head_oid()==v.query().expected_head_oid()&&
                    v.local_uncontained_count()==static_cast<unsigned>(v.commits_size())&&v.uncontained_observed_count()==uncovered)r->state=Completed;
            }break;
        case R::kRebaseAbortDraftBackup:
            if(q.has_rebase_abort_draft_backup()){const auto &v=q.rebase_abort_draft_backup();const auto &x=v.query();if(v.has_query()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&scope(x.SerializeAsString())==sameTipDigest&&x.explicitly_create_backup()&&x.receipt_id().size()==32&&x.challenge().size()==32&&v.independently_verified()&&!v.publication_uncertain()&&v.source_unchanged()&&!v.write_allowed()&&v.backup_digest().size()==32&&v.receipt_digest().size()==32&&v.tracked_paths()<=64&&v.selected_untracked_paths()==unsigned(x.selected_untracked_paths_size())&&!v.backup_relative_path().empty()&&!v.receipt_relative_path().empty())r->state=Completed;}break;
        case R::kRebaseAbortCapture:
            if(q.has_rebase_abort_capture()){const auto &v=q.rebase_abort_capture();const auto &x=v.query();if(v.has_query()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&scope(x.SerializeAsString())==sameTipDigest&&v.receipt_id().size()==32&&v.no_autostash_verified()&&v.original_tree_verified()&&v.raw_worktree_observed()&&!v.draft_backup_created()&&!v.write_allowed()&&validBornOid(v.original_oid())&&validBornOid(v.observed_detached_oid()))r->state=Completed;}break;
        case R::kRebaseAbortReview:
            if(q.has_rebase_abort_review()){const auto &v=q.rebase_abort_review();const auto &x=v.query();if(v.has_query()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&scope(x.SerializeAsString())==sameTipDigest&&x.receipt_id().size()==32&&v.status()=="aborted_observed"&&v.native_abort_verified()&&v.all_refs_unchanged()&&v.index_matches_original()&&v.tracked_worktree_matches_original()&&v.pre_untracked_retained()&&v.no_autostash_verified()&&(v.draft_backup_created()?v.draft_backup_digest().size()==32:v.draft_backup_digest().empty())&&!v.write_allowed()&&validBornOid(v.original_oid())&&v.observed_restored_oid()==v.original_oid())r->state=Completed;}break;
        case R::kRebaseCompletionCapture:
            if(q.has_rebase_completion_capture()){const auto &v=q.rebase_completion_capture();const auto &x=v.query();if(v.has_query()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&scope(x.SerializeAsString())==sameTipDigest&&v.receipt_id().size()==32&&v.active_merge_backend()&&v.private_graph_verified()&&!v.write_allowed()&&validBornOid(v.original_oid())&&validBornOid(v.onto_oid())&&validBornOid(v.old_base_oid())&&validBornOid(v.observed_detached_oid()))r->state=Completed;}break;
        case R::kRebaseCompletionReview:
            if(q.has_rebase_completion_review()){const auto &v=q.rebase_completion_review();const auto &x=v.query();if(v.has_query()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&scope(x.SerializeAsString())==sameTipDigest&&x.receipt_id().size()==32&&!v.write_allowed()&&v.status()=="completed_observed"&&v.terminal_verified()&&v.other_refs_unchanged()&&v.index_matches_new_tip()&&validBornOid(v.new_oid())&&v.new_oid()!=v.original_oid()&&(v.comparison_available()==v.has_comparison()))r->state=Completed;}break;
        case R::kOrdinaryIgnoreCreatePrepare:
            if(q.has_ordinary_ignore_create_prepare()){const auto &v=q.ordinary_ignore_create_prepare();const auto &x=v.query();if(v.has_query()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&scope(x.SerializeAsString())==sameTipDigest&&x.explicitly_approve_vault()&&x.missing_shared_only()&&v.plan_id().size()==32&&v.receipt_digest().size()==32&&v.challenge().size()==32&&v.backup_digest().size()==32&&v.exact_rule()=="/"+x.literal_path()+"\n"&&v.independent_absence_restore()&&v.private_match_verified()&&v.index_unchanged())r->state=Completed;}break;
        case R::kOrdinaryIgnoreCreateConfirm:
            if(q.has_ordinary_ignore_create_confirm()){const auto &v=q.ordinary_ignore_create_confirm();const auto &x=v.query();if(v.has_query()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&scope(x.SerializeAsString())==sameTipDigest&&x.explicitly_confirmed()&&x.missing_shared_only()&&v.status()=="completed"&&v.confirmed_created()&&v.only_shared_rule_added()&&v.real_match_verified()&&v.backup_retained()&&v.result_digest().size()==32)r->state=Completed;}break;
        case R::kOrdinarySameTipSwitchBackup:
            if(q.has_ordinary_same_tip_switch_backup()){
                const auto &v=q.ordinary_same_tip_switch_backup();const auto &x=v.query();
                if(v.has_query()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&scope(x.SerializeAsString())==sameTipDigest&&x.explicitly_selected()&&x.same_tip_only()&&validBornOid(x.target_oid())&&v.status()=="published_verified"&&v.independent_two_ref_restore()&&v.source_match_verified()&&v.archive_bytes()>0&&digest(QString::fromStdString(v.manifest_digest()))&&digest(QString::fromStdString(v.archive_sha256())))r->state=Completed;
            }break;
        case R::kOrdinaryTagDetachPrepare:
            if(q.has_ordinary_tag_detach_prepare()){const auto &v=q.ordinary_tag_detach_prepare();const auto &x=v.query();if(v.has_query()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&scope(x.SerializeAsString())==sameTipDigest&&x.explicit_backup_and_vault()&&x.explicitly_same_commit_detach()&&validBornOid(x.target_oid())&&v.plan_id().size()==32&&v.receipt_digest().size()==32&&v.challenge().size()==32&&v.tag_backup_digest().size()==32&&v.independent_main_tag_restore()&&v.source_match_verified()&&v.native_prepare_abort_verified())r->state=Completed;}break;
        case R::kOrdinaryTagDetachConfirm:
            if(q.has_ordinary_tag_detach_confirm()){const auto &v=q.ordinary_tag_detach_confirm();const auto &x=v.query();if(v.has_query()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&scope(x.SerializeAsString())==sameTipDigest&&x.explicitly_confirmed()&&x.explicitly_same_commit_detach()&&validBornOid(x.target_oid())&&x.tag_backup_digest().size()==32&&v.task_id()>0&&v.state()=="completed"&&v.outcome_recorded()&&v.confirmed_detached()&&v.main_tag_index_worktree_objects_unchanged()&&v.post_detach_independent_restore()&&v.verified_detached_oid()==x.target_oid())r->state=Completed;}break;
        case R::kOrdinarySameTipSwitchPrepare:
            if(q.has_ordinary_same_tip_switch_prepare()){
                const auto &v=q.ordinary_same_tip_switch_prepare();const auto &x=v.query();
                if(v.has_query()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&scope(x.SerializeAsString())==sameTipDigest&&x.explicit_backup_and_vault()&&x.same_tip_only()&&validBornOid(x.target_oid())&&v.independent_two_ref_restore()&&v.source_match_verified()&&v.same_tip_review()&&v.plan_id().size()==32&&v.receipt_digest().size()==32&&v.challenge().size()==32)r->state=Completed;
            }break;
        case R::kOrdinarySameTipSwitchConfirm:
            if(q.has_ordinary_same_tip_switch_confirm()){
                const auto &v=q.ordinary_same_tip_switch_confirm();const auto &x=v.query();
                if(v.has_query()&&sameTree(x.tree_id())&&!sameTipDigest.isEmpty()&&scope(x.SerializeAsString())==sameTipDigest&&x.explicitly_confirmed()&&x.same_tip_only()&&validBornOid(x.target_oid())&&!x.target_name().empty()&&v.task_id()>0&&v.state()=="completed"&&v.confirmed_switched()&&v.refs_index_worktree_objects_unchanged()&&v.post_switch_independent_restore()&&v.verified_oid()==x.target_oid()&&v.verified_head_ref()=="refs/heads/"+x.target_name())r->state=Completed;
            }break;
        case R::kOrdinaryDetachedBackup:
            if(q.has_ordinary_detached_backup()){const auto &v=q.ordinary_detached_backup();if(v.has_query()&&sameTree(v.query().tree_id())&&v.status()=="published_verified"&&v.independent_restore_verified()&&v.source_match_verified())r->state=Completed;}break;
        case R::kOrdinaryDetachedPrepare:
            if(q.has_ordinary_detached_prepare()){const auto &v=q.ordinary_detached_prepare();if(v.has_query()&&sameTree(v.query().tree_id())&&v.independent_restore_verified()&&v.source_match_verified()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)r->state=Completed;}break;
        case R::kOrdinaryDetachedConfirm:
            if(q.has_ordinary_detached_confirm()){const auto &v=q.ordinary_detached_confirm();if(v.has_query()&&sameTree(v.query().tree_id())&&v.state()=="completed"&&v.confirmed_attached()&&v.index_worktree_objects_unchanged()&&v.verified_oid()==v.query().detached_oid()&&v.verified_head_ref()=="refs/heads/"+v.query().new_name())r->state=Completed;}break;
        case R::kOrdinaryMoveReview:
            if(q.has_ordinary_move_review()){
                const auto &v=q.ordinary_move_review();if(v.has_query()&&sameTree(v.query().tree_id())&&v.plan_id().size()==32&&v.private_native_move_verified()&&v.source_live_equal()&&v.destination_empty_parent_verified()&&!v.execution_allowed())r->state=Completed;
            }break;
        case R::kOrdinaryMoveBackup:
            if(q.has_ordinary_move_backup()){
                const auto &v=q.ordinary_move_backup();if(sameTree(v.tree_id())&&v.plan_id().size()==32&&v.receipt_digest().size()==32&&v.backup_digest().size()==32&&v.independently_verified()&&!v.execution_allowed())r->state=Completed;
            }break;
        case R::kOrdinaryMoveRecheck:
            if(q.has_ordinary_move_recheck()){
                const auto &v=q.ordinary_move_recheck();if(sameTree(v.tree_id())&&v.plan_id().size()==32&&v.backup_verified()&&!v.execution_allowed())r->state=v.source_match()?Completed:Failed;
            }break;
        case R::kOrdinaryFileDeleteReview:
            if(q.has_ordinary_file_delete_review()){const auto &v=q.ordinary_file_delete_review();if(v.has_query()&&sameTree(v.query().tree_id())&&v.plan_id().size()==32&&v.index_live_equal()&&v.private_delete_verified()&&v.raw_index_unchanged()&&!v.execution_allowed())r->state=Completed;}break;
        case R::kOrdinaryFileDeleteBackup:
            if(q.has_ordinary_file_delete_backup()){const auto &v=q.ordinary_file_delete_backup();if(sameTree(v.tree_id())&&v.plan_id().size()==32&&v.receipt_digest().size()==32&&v.independently_verified()&&v.private_delete_verified())r->state=Completed;}break;
        case R::kOrdinaryFileDeleteRecheck:
            if(q.has_ordinary_file_delete_recheck()){const auto &v=q.ordinary_file_delete_recheck();if(sameTree(v.tree_id())&&v.plan_id().size()==32&&v.backup_verified()&&v.source_match()&&!v.execution_allowed())r->state=Completed;}break;
        case R::kOrdinaryFileDeleteCancel:
            if(q.has_ordinary_file_delete_cancel()){const auto &v=q.ordinary_file_delete_cancel();if(sameTree(v.tree_id())&&v.plan_id().size()==32&&v.backup_retained()&&!v.execution_allowed()&&!v.cancel_relative_path().empty())r->state=Completed;}break;
        case R::kOrdinaryDeleteBackup:
            if(q.has_ordinary_delete_backup()){
                const auto &v=q.ordinary_delete_backup();
                if(v.has_query()&&sameTree(v.query().tree_id())&&v.status()=="published_verified"&&v.independent_two_ref_restore()&&v.source_match_verified())r->state=Completed;
            }break;
        case R::kOrdinaryDeletePrepare:
            if(q.has_ordinary_delete_prepare()){
                const auto &v=q.ordinary_delete_prepare();
                if(v.has_query()&&sameTree(v.query().tree_id())&&v.independent_two_ref_restore()&&v.source_match_verified()&&v.same_tip_merged()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)r->state=Completed;
            }break;
        case R::kOrdinaryDeleteConfirm:
            if(q.has_ordinary_delete_confirm()){
                const auto &v=q.ordinary_delete_confirm();
                if(v.has_query()&&sameTree(v.query().tree_id())&&v.state()=="completed"&&v.confirmed_deleted()&&v.verified_old_absent()&&v.index_head_worktree_unchanged()&&v.verified_old_oid()==v.query().target_oid())r->state=Completed;
            }break;
        case R::kOrdinaryRenameBackup:
            if(q.has_ordinary_rename_backup()){
                const auto &v=q.ordinary_rename_backup();
                if(v.has_query()&&sameTree(v.query().tree_id())&&v.status()=="published_verified"&&v.independent_two_ref_restore()&&v.source_match_verified())r->state=Completed;
            }break;
        case R::kOrdinaryRenamePrepare:
            if(q.has_ordinary_rename_prepare()){
                const auto &v=q.ordinary_rename_prepare();
                if(v.has_query()&&sameTree(v.query().tree_id())&&v.independent_two_ref_restore()&&v.source_match_verified()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)r->state=Completed;
            }break;
        case R::kOrdinaryRenameConfirm:
            if(q.has_ordinary_rename_confirm()){
                const auto &v=q.ordinary_rename_confirm();
                if(v.has_query()&&sameTree(v.query().tree_id())&&v.query().explicitly_confirmed()&&!v.query().explicitly_declined()&&v.state()=="completed"&&v.confirmed_renamed()&&v.verified_old_absent()&&v.index_head_worktree_unchanged()&&v.verified_oid()==v.query().target_oid()&&!v.declined_before_execution()&&!v.retained_backup_verified()&&v.decline_receipt_digest().empty())r->state=Completed;
                else if(v.has_query()&&sameTree(v.query().tree_id())&&v.query().explicitly_declined()&&!v.query().explicitly_confirmed()&&v.state()=="declined"&&v.task_id()==0&&v.declined_before_execution()&&v.retained_backup_verified()&&v.decline_receipt_digest().size()==32&&!v.confirmed_renamed()&&!v.verified_old_absent()&&!v.index_head_worktree_unchanged()&&v.verified_new_ref().empty()&&v.verified_oid().empty())r->state=Canceled;
            }break;
        case R::kOrdinaryUnstageLinesBackup:
            if(q.has_ordinary_unstage_lines_backup()){
                const auto &v=q.ordinary_unstage_lines_backup();
                if(sameTree(v.tree_id())&&v.independently_verified()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)r->state=Completed;
            }break;
        case R::kOrdinaryUnstageLinesConfirm:
        case R::kOrdinaryUnstageLinesStatus:
            if((r->action==R::kOrdinaryUnstageLinesConfirm&&q.has_ordinary_unstage_lines_confirm())||
               (r->action==R::kOrdinaryUnstageLinesStatus&&q.has_ordinary_unstage_lines_status())){
                const auto &v=r->action==R::kOrdinaryUnstageLinesConfirm?q.ordinary_unstage_lines_confirm():q.ordinary_unstage_lines_status();
                if(sameTree(v.tree_id())&&v.plan_id().size()==32){
                    if(v.phase()==gitdock::v1::ORDINARY_UNSTAGE_PHASE_COMPLETED&&v.durable_backup_verified()&&v.readback_verified()&&v.working_file_retained()&&v.index_only()&&!v.verified_candidate_oid().empty())r->state=Completed;
                    else if(v.phase()==gitdock::v1::ORDINARY_UNSTAGE_PHASE_REFUSED)r->state=Failed;
                }
            }break;
        case R::kOrdinaryCleanBackup:
            if(q.has_ordinary_clean_backup()){
                const auto &v=q.ordinary_clean_backup();
                if(sameTree(v.tree_id())&&v.independently_verified()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)r->state=Completed;
            }break;
        case R::kOrdinaryCleanCancel:
            if(q.has_ordinary_clean_cancel()){
                const auto &v=q.ordinary_clean_cancel();
                if(sameTree(v.tree_id())&&v.backup_retained()&&!v.execution_allowed()&&!v.cancel_relative_path().empty())r->state=Canceled;
            }break;
        case R::kOrdinaryUnstageBackup:
            if(q.has_ordinary_unstage_backup()){
                const auto &v=q.ordinary_unstage_backup();
                if(sameTree(v.tree_id())&&v.independently_verified()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)r->state=Completed;
            }break;
        case R::kOrdinaryUnstageConfirm:
        case R::kOrdinaryUnstageStatus:
            if((r->action==R::kOrdinaryUnstageConfirm&&q.has_ordinary_unstage_confirm())||
               (r->action==R::kOrdinaryUnstageStatus&&q.has_ordinary_unstage_status())){
                const auto &v=r->action==R::kOrdinaryUnstageConfirm?q.ordinary_unstage_confirm():q.ordinary_unstage_status();
                if(sameTree(v.tree_id())&&v.plan_id().size()==32){
                    if(v.phase()==gitdock::v1::ORDINARY_UNSTAGE_PHASE_COMPLETED&&v.durable_backup_verified()&&v.readback_verified()&&v.working_file_retained()&&v.index_only()&&!v.verified_candidate_oid().empty())r->state=Completed;
                    else if(v.phase()==gitdock::v1::ORDINARY_UNSTAGE_PHASE_REFUSED)r->state=Failed;
                }
            }break;
        case R::kOrdinaryManualConflictReview:
            if(q.has_ordinary_manual_conflict_review()){
                const auto &v=q.ordinary_manual_conflict_review();gitdock::v1::OrdinaryManualConflictReviewQuery redacted;
                redacted.set_tree_id(v.tree_id());redacted.set_snapshot_id(v.snapshot_id());redacted.set_path_key(v.path_key());for(const auto &oid:v.expected_stage_oids())redacted.add_expected_stage_oids(oid);redacted.set_draft_utf8_lf(v.sha256());redacted.set_explicitly_read_selected(true);
                if(sameTree(v.tree_id())&&!conflictDigest.isEmpty()&&scope(redacted.SerializeAsString())==conflictDigest&&v.plan_id().size()==32&&v.live_exact()&&v.candidate_verified()&&v.new_blob_required()
                    &&v.sha256().size()==32&&v.expected_stage_oids_size()==3&&validBornOid(v.candidate_oid())&&v.conflicts_before()>0&&v.conflicts_after()==v.conflicts_before()-1)r->state=Completed;
            }break;
        case R::kOrdinaryManualConflictBackup:
            if(q.has_ordinary_manual_conflict_backup()){const auto &v=q.ordinary_manual_conflict_backup();if(sameTree(v.tree_id())&&!conflictDigest.isEmpty()&&scope(v.plan_id())==conflictDigest&&v.plan_id().size()==32&&v.receipt_digest().size()==32&&v.backup_digest().size()==32&&v.independently_verified())r->state=Completed;}break;
        case R::kOrdinaryManualConflictConfirm:
        case R::kOrdinaryManualConflictStatus:
            if((r->action==R::kOrdinaryManualConflictConfirm&&q.has_ordinary_manual_conflict_confirm())||(r->action==R::kOrdinaryManualConflictStatus&&q.has_ordinary_manual_conflict_status())){
                const auto &result=r->action==R::kOrdinaryManualConflictConfirm?q.ordinary_manual_conflict_confirm():q.ordinary_manual_conflict_status();
                if(result.has_index_status()){const auto &v=result.index_status();
                    if(sameTree(v.tree_id())&&!conflictDigest.isEmpty()&&scope(v.plan_id())==conflictDigest&&v.plan_id().size()==32&&!v.index_only()){
                        if(v.phase()==gitdock::v1::ORDINARY_CONFLICT_INDEX_COMPLETED&&v.durable_backup_verified()&&v.readback_verified()&&v.working_file_retained()&&result.new_blob_verified()&&result.new_blob_may_exist()&&validBornOid(v.verified_candidate_oid()))r->state=Completed;
                        else if(v.phase()==gitdock::v1::ORDINARY_CONFLICT_INDEX_REFUSED&&!result.new_blob_may_exist()&&!result.new_blob_verified()&&!v.readback_verified()&&!v.working_file_retained()&&v.verified_candidate_oid().empty())r->state=Failed;
                    }
                }
            }break;
        case R::kOrdinaryConflictIndexReview:
            if(q.has_ordinary_conflict_index_review()){const auto &v=q.ordinary_conflict_index_review();if(v.has_query()&&sameTree(v.query().tree_id())&&!conflictDigest.isEmpty()&&scope(v.query().SerializeAsString())==conflictDigest&&v.query().explicitly_read_selected()&&v.plan_id().size()==32&&v.live_exact()&&v.candidate_verified()&&v.sha256().size()==32&&v.conflicts_before()>0&&v.conflicts_after()==v.conflicts_before()-1)r->state=Completed;}break;
        case R::kOrdinaryConflictIndexBackup:
            if(q.has_ordinary_conflict_index_backup()){const auto &v=q.ordinary_conflict_index_backup();if(sameTree(v.tree_id())&&!conflictDigest.isEmpty()&&scope(v.plan_id())==conflictDigest&&v.plan_id().size()==32&&v.receipt_digest().size()==32&&v.backup_digest().size()==32&&v.independently_verified())r->state=Completed;}break;
        case R::kOrdinaryConflictIndexConfirm:
        case R::kOrdinaryConflictIndexStatus:
            if((r->action==R::kOrdinaryConflictIndexConfirm&&q.has_ordinary_conflict_index_confirm())||(r->action==R::kOrdinaryConflictIndexStatus&&q.has_ordinary_conflict_index_status())){
                const auto &v=r->action==R::kOrdinaryConflictIndexConfirm?q.ordinary_conflict_index_confirm():q.ordinary_conflict_index_status();
                if(sameTree(v.tree_id())&&!conflictDigest.isEmpty()&&scope(v.plan_id())==conflictDigest&&v.plan_id().size()==32&&v.index_only()){
                    if(v.phase()==gitdock::v1::ORDINARY_CONFLICT_INDEX_COMPLETED&&v.durable_backup_verified()&&v.readback_verified()&&v.working_file_retained()&&validBornOid(v.verified_candidate_oid()))r->state=Completed;
                    else if(v.phase()==gitdock::v1::ORDINARY_CONFLICT_INDEX_REFUSED&&!v.readback_verified()&&!v.working_file_retained()&&v.verified_candidate_oid().empty())r->state=Failed;
                }
            }break;
        case R::kOrdinaryRestoreBackup:
            if(q.has_ordinary_restore_backup()){
                const auto &v=q.ordinary_restore_backup();
                if(sameTree(v.tree_id())&&v.independently_verified()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)r->state=Completed;
            }break;
        case R::kOrdinaryRestoreConfirm:
        case R::kOrdinaryRestoreStatus:
            if((r->action==R::kOrdinaryRestoreConfirm&&q.has_ordinary_restore_confirm())||
               (r->action==R::kOrdinaryRestoreStatus&&q.has_ordinary_restore_status())){
                const auto &v=r->action==R::kOrdinaryRestoreConfirm?q.ordinary_restore_confirm():q.ordinary_restore_status();
                if(sameTree(v.tree_id())&&v.plan_id().size()==32){
                    if(v.phase()==gitdock::v1::ORDINARY_RESTORE_PHASE_COMPLETED&&v.durable_backup_verified()&&v.readback_verified()&&v.working_file_restored()&&v.index_unchanged())r->state=Completed;
                    else if(v.phase()==gitdock::v1::ORDINARY_RESTORE_PHASE_REFUSED&&!v.readback_verified()&&!v.working_file_restored()&&!v.index_unchanged())r->state=Failed;
                }
            }break;
        case R::kOrdinaryHistoricalBranchPrepare:
            if(q.has_ordinary_historical_branch_prepare()){
                const auto &v=q.ordinary_historical_branch_prepare();if(sameTree(v.tree_id())&&v.independently_restored()&&v.older_ancestor_verified()&&v.source_unchanged()&&v.plan_id().size()==32&&v.receipt_digest().size()==32&&v.head_reflog_sha256().size()==32&&validBornOid(v.target_oid()))r->state=Completed;
            }break;
        case R::kOrdinaryHistoricalBranchConfirm:
            if(q.has_ordinary_historical_branch_confirm()){
                const auto &v=q.ordinary_historical_branch_confirm();if(v.has_query()&&sameTree(v.query().tree_id())&&v.state()=="completed"&&v.index_head_worktree_reflogs_unchanged()&&v.independently_restored()&&v.verified_ref()=="refs/heads/"+v.query().name()&&v.verified_oid()==v.query().target_oid()&&v.task_id()>0)r->state=Completed;
            }break;
        case R::kOrdinaryAnnotatedTagPrepare:
            if(q.has_ordinary_annotated_tag_prepare()){
                const auto &v=q.ordinary_annotated_tag_prepare();if(sameTree(v.tree_id())&&v.independently_restored()&&v.source_unchanged()&&v.plan_id().size()==32&&v.receipt_digest().size()==32&&v.message_sha256().size()==32&&validBornOid(v.candidate_tag_oid())&&validBornOid(v.target_oid()))r->state=Completed;
            }break;
        case R::kOrdinaryAnnotatedTagConfirm:
            if(q.has_ordinary_annotated_tag_confirm()){
                const auto &v=q.ordinary_annotated_tag_confirm();if(v.has_query()&&sameTree(v.query().tree_id())&&v.state()=="completed"&&v.source_unchanged_except_tag_and_object()&&v.independently_readback_verified()&&v.verified_tag_oid()==v.query().candidate_tag_oid()&&v.verified_target_oid()==v.query().target_oid()&&v.task_id()>0)r->state=Completed;
            }break;
        case R::kOrdinaryNotePrepare:
            if(q.has_ordinary_note_prepare()){
                const auto &v=q.ordinary_note_prepare();if(sameTree(v.tree_id())&&v.independently_restored()&&v.source_unchanged()&&v.plan_id().size()==32&&v.receipt_digest().size()==32&&v.note_sha256().size()==32&&validBornOid(v.candidate_notes_oid())&&validBornOid(v.note_blob_oid()))r->state=Completed;
            }break;
        case R::kOrdinaryNoteConfirm:
            if(q.has_ordinary_note_confirm()){
                const auto &v=q.ordinary_note_confirm();if(v.has_query()&&sameTree(v.query().tree_id())&&v.state()=="completed"&&v.source_unchanged_except_notes_and_objects()&&v.independently_readback_verified()&&v.verified_notes_oid()==v.query().candidate_notes_oid()&&validBornOid(v.verified_blob_oid())&&v.task_id()>0)r->state=Completed;
            }break;
        case R::kOrdinaryBranchPrepare:
        case R::kOrdinaryLightweightTagPrepare:
            if((r->action==R::kOrdinaryBranchPrepare&&q.has_ordinary_branch_prepare())||(r->action==R::kOrdinaryLightweightTagPrepare&&q.has_ordinary_lightweight_tag_prepare())){
                const auto &v=r->action==R::kOrdinaryBranchPrepare?q.ordinary_branch_prepare():q.ordinary_lightweight_tag_prepare();
                if(v.has_query()&&sameTree(v.query().tree_id())&&v.independent_restore_verified()&&v.source_match_verified()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)r->state=Completed;
            }break;
        case R::kOrdinaryBranchConfirm:
        case R::kOrdinaryLightweightTagConfirm:
            if((r->action==R::kOrdinaryBranchConfirm&&q.has_ordinary_branch_confirm())||(r->action==R::kOrdinaryLightweightTagConfirm&&q.has_ordinary_lightweight_tag_confirm())){
                const auto &v=r->action==R::kOrdinaryBranchConfirm?q.ordinary_branch_confirm():q.ordinary_lightweight_tag_confirm();
                if(v.has_query()&&sameTree(v.query().tree_id())&&v.confirmed_created()&&v.state()=="completed"&&v.index_head_worktree_unchanged()&&v.verified_oid()==v.query().target_oid()&&v.verified_ref()==std::string(r->action==R::kOrdinaryLightweightTagConfirm?"refs/tags/":"refs/heads/")+v.query().name())r->state=Completed;
            }break;
        case R::kOrdinaryStashKeepPlan:
            if(q.has_ordinary_stash_keep_plan()){
                const auto &v=q.ordinary_stash_keep_plan();
                if(sameTree(v.tree_id())&&verifiedBornPlanShape(v,false,true))r->state=Completed;
            }break;
        case R::kOrdinaryStashKeepConfirm:
        case R::kOrdinaryStashKeepRecover:
            if((r->action==R::kOrdinaryStashKeepConfirm&&q.has_ordinary_stash_keep_confirm())||
               (r->action==R::kOrdinaryStashKeepRecover&&q.has_ordinary_stash_keep_recover())){
                const auto &v=r->action==R::kOrdinaryStashKeepConfirm?q.ordinary_stash_keep_confirm():q.ordinary_stash_keep_recover();
                if(verifiedBornStatus(v))r->state=Completed;
            }break;
        case R::kOrdinaryAmendPlan:
            if(q.has_ordinary_amend_plan()){
                const auto &v=q.ordinary_amend_plan();
                if(sameTree(v.tree_id())&&verifiedBornPlanShape(v,true))r->state=Completed;
            }break;
        case R::kOrdinaryAmendConfirm:
        case R::kOrdinaryAmendRecover:
            if((r->action==R::kOrdinaryAmendConfirm&&q.has_ordinary_amend_confirm())||
               (r->action==R::kOrdinaryAmendRecover&&q.has_ordinary_amend_recover())){
                const auto &v=r->action==R::kOrdinaryAmendConfirm?q.ordinary_amend_confirm():q.ordinary_amend_recover();
                // Exact scoped request/generation and typed status only. A
                // successful candidate proof never means the rewrite occurred.
                if(verifiedBornStatus(v))r->state=Completed;
            }break;
        case R::kOrdinaryBornFourPlan:
            if(q.has_ordinary_born_four_plan()&&sameTree(q.ordinary_born_four_plan().tree_id())&&verifiedBornPlanShape(q.ordinary_born_four_plan(),false,false,true))r->state=Completed;
            break;
        case R::kOrdinaryBornFourConfirm:
        case R::kOrdinaryBornFourRecover:
            if((r->action==R::kOrdinaryBornFourConfirm&&q.has_ordinary_born_four_confirm())||(r->action==R::kOrdinaryBornFourRecover&&q.has_ordinary_born_four_recover())){const auto &v=r->action==R::kOrdinaryBornFourConfirm?q.ordinary_born_four_confirm():q.ordinary_born_four_recover();if(verifiedBornStatus(v))r->state=Completed;}break;
        case R::kOrdinaryBornPlan:
            if(q.has_ordinary_born_plan()){
                const auto &v=q.ordinary_born_plan();
                if(sameTree(v.tree_id())&&verifiedBornPlanShape(v))r->state=Completed;
            }break;
        case R::kOrdinaryBornConfirm:
        case R::kOrdinaryBornRecover:
            if((r->action==R::kOrdinaryBornConfirm&&q.has_ordinary_born_confirm())||
               (r->action==R::kOrdinaryBornRecover&&q.has_ordinary_born_recover())){
                const auto &v=r->action==R::kOrdinaryBornConfirm?q.ordinary_born_confirm():q.ordinary_born_recover();
                // This status has no tree_id. Only the same submitted
                // request/generation in an approved tree reaches here; the
                // core verifies its physical receipt and source binding.
                if(verifiedBornStatus(v))r->state=Completed;
            }break;
        case R::kOrdinaryFirstPlan:
            if(q.has_ordinary_first_plan()){
                const auto &v=q.ordinary_first_plan();
                if(sameTree(v.tree_id())&&v.independently_restored()&&v.source_unchanged()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)r->state=Completed;
            }break;
        case R::kOrdinaryFirstHookPlan:
            if(q.has_ordinary_first_hook_plan()){
                const auto &h=q.ordinary_first_hook_plan();if(h.has_plan()&&h.exact_policy_verified()&&h.hook_run_pending()&&h.hook_digest().size()==32&&h.interpreter_digest().size()==32){const auto &v=h.plan();if(sameTree(v.tree_id())&&v.exact_fourth_verified()&&v.members_size()==3&&v.independently_restored()&&v.source_unchanged()&&v.publication_authorized()&&validBornOid(v.candidate_oid())&&v.plan_id().size()==32&&v.receipt_digest().size()==32)r->state=Completed;}
            }break;
        case R::kOrdinaryFirstHookConfirm:
            if(q.has_ordinary_first_hook_confirm()){
                const auto &h=q.ordinary_first_hook_confirm();if(sameTree(h.tree_id())&&h.plan_id().size()==32&&!sameTipDigest.isEmpty()&&sameTipDigest==scope(h.plan_id())&&h.hook_executed()&&!h.publication_unknown()){
                    if(h.hook_exit_code()==1&&h.source_unchanged()&&!h.publication_attempted()&&!h.has_result()&&h.safe_reason()=="summary-prefix-required")r->state=Failed;
                    else if(h.hook_exit_code()==0&&!h.source_unchanged()&&h.publication_attempted()&&h.safe_reason().empty()&&h.has_result()){const auto &v=h.result();if(!conflictDigest.isEmpty()&&conflictDigest==scope(v.workspace_id())&&v.plan_id()==h.plan_id()&&v.task_id()>0&&v.sequence()>0&&v.state()==gitdock::v1::FIRST_COMMIT_TASK_STATE_COMPLETED&&validBornOid(v.verified_commit_oid()))r->state=Completed;}
                }
            }break;
        case R::kOrdinaryFirstFourPlan:
            if(q.has_ordinary_first_four_plan()){
                const auto &v=q.ordinary_first_four_plan();if(sameTree(v.tree_id())&&v.explicit_multi_scope()&&v.exact_fourth_verified()&&v.members_size()==3&&!v.kept_path().empty()&&(v.kept_mode()==0600||v.kept_mode()==0644)&&v.kept_bytes()<=65536&&v.independently_restored()&&v.source_unchanged()&&v.publication_authorized()&&validBornOid(v.candidate_oid())&&validBornOid(v.tree_oid())&&v.plan_id().size()==32&&v.receipt_digest().size()==32&&v.raw_index_digest().size()==32)r->state=Completed;
            }break;
        case R::kOrdinaryFirstMultiPlan:
            if(q.has_ordinary_first_multi_plan()){
                const auto &v=q.ordinary_first_multi_plan();
                if(sameTree(v.tree_id())&&v.independently_restored()&&v.source_unchanged()&&v.plan_id().size()==32&&v.receipt_digest().size()==32)r->state=Completed;
            }break;
        case R::kOrdinaryFirstFourConfirm:
        case R::kOrdinaryFirstHookRecover:
        case R::kOrdinaryFirstFourRecover:
        case R::kOrdinaryFirstMultiConfirm:
        case R::kOrdinaryFirstMultiRecover:
            if((r->action==R::kOrdinaryFirstHookRecover&&q.has_ordinary_first_hook_recover())||(r->action==R::kOrdinaryFirstFourConfirm&&q.has_ordinary_first_four_confirm())||(r->action==R::kOrdinaryFirstFourRecover&&q.has_ordinary_first_four_recover())||(r->action==R::kOrdinaryFirstMultiConfirm&&q.has_ordinary_first_multi_confirm())||
               (r->action==R::kOrdinaryFirstMultiRecover&&q.has_ordinary_first_multi_recover())){
                const auto &v=r->action==R::kOrdinaryFirstHookRecover?q.ordinary_first_hook_recover():r->action==R::kOrdinaryFirstFourConfirm?q.ordinary_first_four_confirm():r->action==R::kOrdinaryFirstFourRecover?q.ordinary_first_four_recover():r->action==R::kOrdinaryFirstMultiConfirm?q.ordinary_first_multi_confirm():q.ordinary_first_multi_recover();
                if(r->action==R::kOrdinaryFirstHookRecover&&(sameTipDigest.isEmpty()||sameTipDigest!=scope(v.workspace_id())))break;
                if(v.state()==gitdock::v1::FIRST_COMMIT_TASK_STATE_COMPLETED&&v.plan_id().size()==32&&
                   (v.verified_commit_oid().size()==40||v.verified_commit_oid().size()==64))r->state=Completed;
            }break;
        case R::kOrdinaryFirstConfirm:
        case R::kOrdinaryFirstRecover:
            if((r->action==R::kOrdinaryFirstConfirm&&q.has_ordinary_first_confirm())||
               (r->action==R::kOrdinaryFirstRecover&&q.has_ordinary_first_recover())){
                const auto &v=r->action==R::kOrdinaryFirstConfirm?q.ordinary_first_confirm():q.ordinary_first_recover();
                // The returned status is matched to the scoped submitted
                // request and physical receipt by the ordinary-first core.
                if(v.state()==gitdock::v1::FIRST_COMMIT_TASK_STATE_COMPLETED&&v.plan_id().size()==32&&
                   (v.verified_commit_oid().size()==40||v.verified_commit_oid().size()==64))r->state=Completed;
            }break;
        case R::kAdvancedLog:
            if(q.has_advanced_log()){
                const auto &v=q.advanced_log();
                if(sameTree(v.tree_id())&&v.has_exit_code()){
                    if(v.exit_code()==0&&v.status()=="exited_ok")r->state=Completed;
                    else if(v.exit_code()!=0&&v.status()=="exited_nonzero")r->state=Failed;
                }
            }break;
        case R::kCommitSshVerify:
            if(q.has_commit_ssh_verification()){const auto &v=q.commit_ssh_verification();const auto &state=v.state();
                const bool embedded=!v.embedded_key_sha256().empty(),matched=embedded&&v.embedded_key_sha256()==v.selected_key_sha256();
                if(sameTree(v.tree_id())&&validBornOid(v.oid())&&v.object_hash_verified()&&!v.global_trust_established()&&digest(QString::fromStdString(v.selected_key_sha256()))&&
                   (!embedded||digest(QString::fromStdString(v.embedded_key_sha256())))&&!sameTipDigest.isEmpty()&&sameTipDigest==scope(v.tree_id()+v.oid()+v.selected_key_sha256())){
                    // Completed means the narrowly selected observation
                    // completed, never signer identity, trust or a write.
                    if((matched&&v.provider_attempted()&&v.verifier_completed()&&(state=="verified_selected_key"||state=="invalid_signature"))||
                       (!v.provider_attempted()&&!v.verifier_completed()&&((state=="selected_key_mismatch"&&embedded&&!matched)||
                        (!embedded&&(state=="unsigned"||state=="unsupported_signature"||state=="malformed_signature")))))r->state=Completed;
                }
            }break;
        default:r->state=q.result_case()==gitdock::v1::Response::RESULT_NOT_SET?Unknown:Completed;break;
        }
    }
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
    switch(n){case R::kOpen:return tr("打开可信仓库");case R::kInitExistingOpen:return tr("打开已观察的直接现有仓库");case R::kHistory:return tr("查询提交历史");case R::kDetail:return tr("查询提交详情");
        case R::kStaged:return tr("读取暂存区");case R::kCommitReview:return tr("提交复核（只读）");case R::kUnstageRecheck:return tr("索引重新检查");
        case R::kBackupInspect:return tr("本地备份内容核验");case R::kBackupRestorePrecheck:return tr("恢复目录预检查");
        case R::kOrdinaryTwoLayer:return tr("所选文件两层原始差异复核");
        case R::kMergeConflict:return tr("三方历史对象只读复核（非业务任务）");case R::kBinaryConflict:return tr("真实冲突整份版本私有复核");case R::kTextConflict:return tr("真实文本冲突私有复核");
        case R::kMaintenancePack:return tr("选定对象包联合只读校验");case R::kMaintenanceIndex:return tr("选定包索引只读校验");case R::kMaintenanceRedundant:return tr("旧组件能力探测（非业务任务）");case R::kMaintenanceTask:return tr("维护任务独立副本模拟");case R::kMaintenanceGcPlan:return tr("垃圾回收只读预检");
        case R::kMaintenanceIntegrity:return tr("仓库完整性限定范围只读校验");
        case R::kMaintenanceSpace:return tr("对象空间只读统计");case R::kMaintenanceExpiry:return tr("不可达对象候选预演");case R::kMaintenanceRepackPreview:return tr("独立副本重新打包模拟");
        case R::kMaintenanceDiagnosticArchive:return tr("统计诊断包内容准备（非文件输出）");case R::kMaintenanceIssueDraft:return tr("本地问题草稿内容准备（非文件输出）");
        case R::kMaintenanceRegistration:return tr("本仓库注册配置只读复核");case R::kOrdinaryBatchStatus:return tr("所选仓库原始状态独立核验");
        case R::kRebaseStagedContinue:return tr("继续前完整暂存路径只读核对");case R::kOrdinaryRebaseAction:return tr("实际变基现场私有继续 / 跳过复核");case R::kFlow10StashPreview:return tr("所选贮藏固定目标私有预演");case R::kFlow08Review:return tr("分离提交与分支占用复核");case R::kWorktreeOpen:return tr("打开关联工作树");case R::kLinkedStagePreview:return tr("关联工作树原始选行预览");case R::kLinkedStageGuard:return tr("关联工作树暂存请求（写入阻止核查）");case R::kEnrollmentPreflight:return tr("现有仓库登记预检");case R::kStageCandidate:return tr("选行暂存候选复核");case R::kWriteOccupancy:return tr("写入占用检查");
        case R::kAdvancedLog:return tr("高级只读日志查询");
        case R::kStorageCapability:return tr("传输组件只读诊断（非业务任务）");case R::kTransportSecurity:return tr("传输组件只读诊断（非业务任务）");case R::kSnapshotExport:return tr("本机私有版本候选（非远程归档）");case R::kStorageIndex:return tr("选定包私有索引校验");case R::kStoragePack:return tr("选定对象包私有生成及输入核对");case R::kStoragePackPublish:return tr("已核验对象包/索引本机输出");
        case R::kStorageStreamPublish:return tr("本机历史流输出及读回");
        case R::kSelectedPackUnpack:return tr("所选对象包严格解包预检");
        case R::kSelectedStreamTarget:return tr("所选历史流与实际空目标只读核验");
        case R::kComponentDiagnostic:return tr("内部组件只读诊断（非业务任务）");
        case R::kCommitSshVerify:return tr("所选公钥签名只读核验（非业务任务）");
        case R::kConnectionSecurity:return tr("连接安全只读观察（非业务任务）");
        case R::kMigrationTargetReview:return tr("所选迁移目录只读核验");
        case R::kMigrationTool:return tr("外部工具只读能力诊断（非业务任务）");case R::kMigrationWeb:return tr("本地网页回环端口瞬时预检（非业务任务）");
        case R::kResetReadbackPrepare:return tr("既有外部结果前态核验");case R::kResetReadback:return tr("既有外部结果只读复核");
        case R::kDurableBackupExport:return tr("持久备份发布");case R::kDurableRestoreTarget:return tr("新目录恢复核验");
        case R::kUnbornUnstagePreview:return tr("未出生索引逐行预览");case R::kUnbornUnstageReview:return tr("未出生取消暂存候选");case R::kUnbornUnstageBackup:return tr("未出生取消暂存持久备份");case R::kUnbornUnstageConfirm:return tr("未出生选行取消暂存确认");case R::kUnbornUnstageStatus:return tr("未出生选行取消暂存结果核验");
        case R::kUnbornStagePreview:return tr("未出生新文件逐行预览");case R::kUnbornStageReview:return tr("未出生精确选区候选");case R::kUnbornStageBackup:return tr("未出生选行持久备份");case R::kUnbornStageConfirm:return tr("未出生选行暂存确认");case R::kUnbornStageStatus:return tr("未出生选行暂存结果核验");
        case R::kUnbornSharedRuleReview:return tr("未出生共享规则整份候选");
        case R::kOrdinaryStagePublicationBackup:return tr("选行暂存持久备份");case R::kOrdinaryStagePublicationConfirm:return tr("选行暂存确认");case R::kOrdinaryStagePublicationStatus:return tr("选行暂存结果复核");
        case R::kRebaseAbortDraftBackup:return tr("实际变基草稿持久备份");case R::kRebaseAbortCapture:return tr("变基中止风险只读回执");case R::kRebaseAbortReview:return tr("外部变基中止终态只读核对");
        case R::kRebaseCompletionCapture:return tr("变基现场只读回执");case R::kRebaseCompletionReview:return tr("变基终态只读核对");
        case R::kOrdinaryIgnoreCreatePrepare:return tr("共享规则缺失备份与复核");case R::kOrdinaryIgnoreCreateConfirm:return tr("首次创建共享规则确认");
        case R::kOrdinaryTagDetachPrepare:return tr("轻量标签分离复核");case R::kOrdinaryTagDetachConfirm:return tr("轻量标签分离确认");
        case R::kOrdinarySameTipSwitchBackup:return tr("同尖端切换备份");case R::kOrdinarySameTipSwitchPrepare:return tr("同尖端切换复核");case R::kOrdinarySameTipSwitchConfirm:return tr("同尖端切换确认");
        case R::kOrdinaryDetachedBackup:return tr("分离提交保留备份");case R::kOrdinaryDetachedPrepare:return tr("分离提交保留复核");case R::kOrdinaryDetachedConfirm:return tr("创建并附接保留分支确认");
        case R::kOrdinaryMoveReview:return tr("所选私有移动预演");case R::kOrdinaryMoveBackup:return tr("私有移动独立备份");case R::kOrdinaryMoveRecheck:return tr("私有移动只读复核");
        case R::kOrdinaryFileDeleteReview:return tr("跟踪文件删除私有预演");case R::kOrdinaryFileDeleteBackup:return tr("删除预演备份");case R::kOrdinaryFileDeleteRecheck:return tr("删除预演只读复核");case R::kOrdinaryFileDeleteCancel:return tr("取消删除预演");
        case R::kOrdinaryDeleteBackup:return tr("本地分支删除备份");case R::kOrdinaryDeletePrepare:return tr("本地分支删除复核");case R::kOrdinaryDeleteConfirm:return tr("本地分支删除确认");
        case R::kOrdinaryCleanBackup:return tr("清理范围持久备份");case R::kOrdinaryCleanCancel:return tr("取消清理并保留备份");
        case R::kOrdinaryFirstHookPlan:return tr("固定审计 commit-msg 候选");case R::kOrdinaryFirstHookConfirm:return tr("固定审计 commit-msg 确认");case R::kOrdinaryFirstHookRecover:return tr("固定审计 commit-msg 结果复核");
        case R::kOrdinaryFirstFourPlan:return tr("严格四文件首次提交候选");case R::kOrdinaryFirstFourConfirm:return tr("严格四文件首次提交确认");case R::kOrdinaryFirstFourRecover:return tr("严格四文件首次提交核验");
        case R::kOrdinaryFirstMultiPlan:return tr("普通多文件首次提交候选");case R::kOrdinaryFirstMultiConfirm:return tr("普通多文件首次提交确认");case R::kOrdinaryFirstMultiRecover:return tr("普通多文件首次提交复核");
        case R::kOrdinaryRenameBackup:return tr("普通分支重命名备份");case R::kOrdinaryRenamePrepare:return tr("普通分支重命名复核");case R::kOrdinaryRenameConfirm:return tr("普通分支重命名确认");
        case R::kOrdinaryUnstageBackup:return tr("取消暂存持久备份");case R::kOrdinaryUnstageConfirm:return tr("取消暂存确认");case R::kOrdinaryUnstageStatus:return tr("取消暂存结果复核");
        case R::kOrdinaryManualConflictReview:return tr("实际手工稿候选复核");case R::kOrdinaryManualConflictBackup:return tr("实际手工稿独立备份");case R::kOrdinaryManualConflictConfirm:return tr("实际手工稿新对象及索引发布");case R::kOrdinaryManualConflictStatus:return tr("实际手工稿终态复核");
        case R::kOrdinaryConflictIndexReview:return tr("实际冲突索引候选复核");case R::kOrdinaryConflictIndexBackup:return tr("实际冲突索引持久备份");case R::kOrdinaryConflictIndexConfirm:return tr("实际冲突索引解决");case R::kOrdinaryConflictIndexStatus:return tr("冲突索引终态复核");
        case R::kOrdinaryRestoreBackup:return tr("恢复缺失文件持久备份");case R::kOrdinaryRestoreConfirm:return tr("恢复缺失文件确认");case R::kOrdinaryRestoreStatus:return tr("缺失文件恢复结果复核");
        case R::kOrdinaryBranchPrepare:return tr("普通分支创建复核");case R::kOrdinaryBranchConfirm:return tr("普通分支创建确认");
        case R::kOrdinaryHistoricalBranchPrepare:return tr("普通历史恢复分支复核");case R::kOrdinaryHistoricalBranchConfirm:return tr("普通历史恢复分支确认");
        case R::kOrdinaryAnnotatedTagPrepare:return tr("普通首次附注标签复核");case R::kOrdinaryAnnotatedTagConfirm:return tr("普通首次附注标签确认");
        case R::kOrdinaryNotePrepare:return tr("普通首次默认注释复核");case R::kOrdinaryNoteConfirm:return tr("普通首次默认注释确认");
        case R::kOrdinaryLightweightTagPrepare:return tr("普通轻量标签创建复核");case R::kOrdinaryLightweightTagConfirm:return tr("普通轻量标签创建确认");
        case R::kOrdinaryStashKeepPlan:return tr("首次贮藏候选");case R::kOrdinaryStashKeepConfirm:return tr("首次贮藏确认");case R::kOrdinaryStashKeepRecover:return tr("首次贮藏结果复核");
        case R::kOrdinaryAmendPlan:return tr("仅修订说明候选");case R::kOrdinaryAmendConfirm:return tr("仅修订说明确认");case R::kOrdinaryAmendRecover:return tr("仅修订说明结果复核");
        case R::kOrdinaryBornFourPlan:return tr("四文件首次提交后续候选");case R::kOrdinaryBornFourConfirm:return tr("四文件后续提交确认");case R::kOrdinaryBornFourRecover:return tr("四文件后续提交回执核验");
        case R::kOrdinaryBornPlan:return tr("普通后续提交候选");case R::kOrdinaryBornConfirm:return tr("普通后续提交确认");case R::kOrdinaryBornRecover:return tr("普通后续提交结果复核");
        case R::kOrdinaryFirstPlan:return tr("普通首次提交候选");case R::kOrdinaryFirstConfirm:return tr("普通首次提交确认");case R::kOrdinaryFirstRecover:return tr("普通首次提交结果复核");
        case R::kOrdinaryUntrackBackup:return tr("停止跟踪持久备份");case R::kOrdinaryUntrackConfirm:return tr("停止跟踪确认");case R::kOrdinaryUntrackStatus:return tr("停止跟踪结果复核");
        case R::kLiveFetchPreview:return tr("独立接收器抓取预核验");
        case R::kSelectedAuthRun:return tr("所选远端单次本机认证诊断");
        case R::kLiveFetchPublishPrepare:case R::kOrdinaryTrackingPrepare:return tr("跟踪引用备份复核");
        case R::kControlledImportPrepare:return tr("受控缺失对象导入备份");case R::kControlledImportConfirm:return tr("受控缺失对象导入确认");case R::kControlledImportRecheck:return tr("受控对象导入只读核验");
        case R::kLiveFetchPublishConfirm:case R::kOrdinaryTrackingConfirm:return tr("跟踪引用发布确认");
        case R::kLiveFetchPublishRecheck:case R::kOrdinaryTrackingRecheck:return tr("跟踪引用结果复核");
        default:return fixedAction(n);}
}
QString TaskAudit::stateName(int n){
    switch(n){case Submitted:return tr("已提交");case CancelRequested:return tr("已请求取消");case Completed:return tr("请求完成");case Failed:return tr("请求失败");
        case Canceled:return tr("查询已取消");case Unknown:return tr("结果未核实");default:return tr("未核实");}
}
QString TaskAudit::redacted(const Record &r){
    return tr("任务 %1\n仓库 %2 · 工作树 %3\n操作 %4\n状态 %5 · 错误码 %6\n耗时 %7\n本记录仅为核心查询元数据；未记录参数或输出，不证明写入或远程状态。")
        .arg(r.id,shortScope(r.repository),shortScope(r.tree),actionName(r.action),stateName(r.state),QString::number(r.error),elapsed(r));
}
namespace {
int exactSelectedRow(const QTableWidget *table){
    if(!table||!table->selectionModel())return -1;
    const auto selected=table->selectionModel()->selectedRows(0);
    return selected.size()==1&&selected.front().row()==table->currentRow()?selected.front().row():-1;
}
bool sameAuditTask(const TaskAudit::Record &a,const TaskAudit::Record &b){
    return !a.id.isEmpty()&&a.id==b.id&&a.repository==b.repository&&a.tree==b.tree&&a.request==b.request&&
        a.generation==b.generation&&a.action==b.action&&a.started==b.started;
}
}
QVector<TaskAudit::Record> TaskAudit::fetchTaskRecords() const{
    QVector<Record> result;
    for(const auto &r:records())if(!tree_.isEmpty()&&r.tree==tree_&&r.repository==repository_&&r.action==gitdock::v1::Request::kLiveFetchPreview)result.push_back(r);
    return result;
}
bool TaskAudit::fetchTaskDetails(const Record &selected,bool local,QString &detail,QStringList &facts) const{
    detail.clear();facts.clear();
    for(const auto &r:fetchTaskRecords())if(sameAuditTask(r,selected)){
        detail=redacted(r);
        const auto v=verifiedFetchObservations_.value(r.id);
        if(local&&r.state==Completed&&v.packBytes){
            facts={tr("独立接收器：已核验并释放"),tr("本地包：%1 字节").arg(v.packBytes),
                tr("对象格式：%1").arg(v.format),
                tr("固定提交树比较：新增 %1，删除 %2，修改 %3，未变 %4").arg(v.added).arg(v.removed).arg(v.modified).arg(v.unchanged),
                tr("源配置及 HEAD 核验不变；未联网；不代表源仓库已更新。")};
        }else if(local)facts={tr("本地详细接收观察未核实或已不在当前会话。")};
        facts<<tr("服务端统计：未提供；服务端进程及日志：不可观测。")<<tr("认证及协议负载未采集；远端完成状态未知。");
        return true;
    }
    return false;
}
void TaskAudit::showDialog(QWidget *parent,const std::function<void()> &recheck,const std::function<void(const QString &,const QString &)> &ownedRecheck,const Record *selectedTask,const std::function<bool()> &currentScope){
    const auto exact=selectedTask?std::optional<Record>(*selectedTask):std::nullopt;
    const auto exactCurrent=[&]{return !exact||(!tree_.isEmpty()&&exact->tree==tree_&&exact->repository==repository_&&(!currentScope||currentScope()));};
    QDialog dialog(parent);dialog.setWindowTitle(tr("任务与操作日志"));dialog.resize(960,600);
    auto *l=new QVBoxLayout(&dialog);auto *note=new QLabel(tr("真实核心请求记录。仅保留操作类型、范围标识、时间及已观察状态；不会记录路径、参数或 Git 输出。"),&dialog);
    note->setWordWrap(true);l->addWidget(note);
    if(exact){auto *bound=new QLabel(tr("仅查看关联的原任务与仓库范围；不会核验、重放或更改保存设置。"),&dialog);bound->setObjectName("taskAuditSelectedScope");bound->setWordWrap(true);l->addWidget(bound);}
    auto *filters=new QHBoxLayout;auto *scopeFilter=new QComboBox(&dialog);scopeFilter->setObjectName("taskAuditRepositoryFilter");auto *stateFilter=new QComboBox(&dialog);stateFilter->setObjectName("taskAuditStateFilter");
    scopeFilter->addItem(tr("所有已观察范围"),"");for(const auto &r:records())if(scopeFilter->findData(r.repository)<0)scopeFilter->addItem(shortScope(r.repository),r.repository);
    if(!repository_.isEmpty()&&scopeFilter->findData(repository_)>=0)scopeFilter->setCurrentIndex(scopeFilter->findData(repository_));
    if(exact){if(scopeFilter->findData(exact->repository)<0)scopeFilter->addItem(shortScope(exact->repository),exact->repository);scopeFilter->setCurrentIndex(scopeFilter->findData(exact->repository));scopeFilter->setEnabled(false);stateFilter->setEnabled(false);}
    stateFilter->addItem(tr("全部状态"),0);for(int s=Submitted;s<=Unknown;++s)stateFilter->addItem(stateName(s),s);
    filters->addWidget(scopeFilter);filters->addWidget(stateFilter);l->addLayout(filters);
    auto *table=new QTableWidget(0,5,&dialog);table->setObjectName("taskAuditTable");table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("仓库"),tr("操作"),tr("状态"),tr("开始时间"),tr("耗时")});
    table->horizontalHeader()->setStretchLastSection(true);l->addWidget(table,1);
    auto *detail=new QLabel(&dialog);detail->setObjectName("taskAuditDetail");detail->setTextFormat(Qt::PlainText);detail->setWordWrap(true);detail->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(detail);
    auto *actions=new QHBoxLayout;auto *copy=new QPushButton(tr("复制脱敏记录"),&dialog);copy->setObjectName("taskAuditCopy");auto *undo=new QPushButton(tr("撤销策略"),&dialog);
    auto *owned=new QPushButton(tr("应用自有转移记录"),&dialog);owned->setObjectName("ownedRemoteAuditEntry");
    auto *lock=new QPushButton(tr("检查当前工作树写入占用"),&dialog);auto *retention=new QPushButton(&dialog);auto *close=new QPushButton(tr("关闭"),&dialog);
    close->setObjectName("taskAuditClose");
    for(auto *b:{copy,undo,lock,owned,retention,close})actions->addWidget(b);l->addLayout(actions);
    auto *transferActions=new QHBoxLayout;auto *receiveDetail=new QPushButton(tr("所选抓取 · 本地接收记录"),&dialog);receiveDetail->setObjectName("taskAuditReceiveDetails");
    auto *serverDetail=new QPushButton(tr("所选抓取 · 服务端诊断"),&dialog);serverDetail->setObjectName("taskAuditServerDetails");
    transferActions->addWidget(receiveDetail);transferActions->addWidget(serverDetail);transferActions->addStretch();l->addLayout(transferActions);
    if(exact)for(auto *b:{undo,lock,owned,retention,receiveDetail,serverDetail}){b->setEnabled(false);b->hide();}
    QVector<Record> shown;
    auto selection=[&]()->const Record*{const int row=exactSelectedRow(table);return (!exact||exactCurrent())&&row>=0&&row<shown.size()&&table->item(row,0)&&table->item(row,0)->data(Qt::UserRole).toString()==shown[row].id?&shown[row]:nullptr;};
    auto eligibleTransfer=[&](const Record *r){return !exact&&r&&!tree_.isEmpty()&&r->tree==tree_&&r->repository==repository_&&r->action==gitdock::v1::Request::kLiveFetchPreview;};
    auto refreshDetail=[&]{auto r=selection();detail->setText(r?redacted(*r):tr("没有匹配的真实任务记录。"));copy->setEnabled(r);undo->setEnabled(!exact&&r);
        receiveDetail->setEnabled(eligibleTransfer(r));serverDetail->setEnabled(eligibleTransfer(r));
        lock->setEnabled(!exact&&!tree_.isEmpty()&&(!r||r->tree==tree_));
        retention->setText(retentionEnabled()?tr("停止保存并清除历史"):tr("启用本地脱敏保存"));
        if(storageError_)detail->setText(detail->text()+tr("\n本地保存失败；当前显示仅为已知记录。"));};
    auto refresh=[&]{const QString selected=selection()?selection()->id:QString{};shown.clear();
        for(const auto &r:records())if((!exact||(exactCurrent()&&sameAuditTask(r,*exact)))&&(scopeFilter->currentData().toString().isEmpty()||scopeFilter->currentData().toString()==r.repository)&&
            (!stateFilter->currentData().toInt()||stateFilter->currentData().toInt()==r.state))shown.push_back(r);
        table->blockSignals(true);table->setRowCount(static_cast<int>(shown.size()));int chosen=-1;
        for(int i=0;i<shown.size();++i){const auto &r=shown[i];if(r.id==selected)chosen=i;
            const QStringList cells={shortScope(r.repository),actionName(r.action),stateName(r.state),QDateTime::fromMSecsSinceEpoch(r.started).toString(Qt::ISODate),elapsed(r)};
            for(int j=0;j<cells.size();++j){auto *item=new QTableWidgetItem(cells[j]);if(j==0)item->setData(Qt::UserRole,r.id);table->setItem(i,j,item);}}
        if(chosen>=0)table->selectRow(chosen);else if(!shown.isEmpty())table->selectRow(0);else table->clearSelection();
        table->blockSignals(false);refreshDetail();};
    QObject::connect(scopeFilter,qOverload<int>(&QComboBox::currentIndexChanged),&dialog,[&](int){refresh();});
    QObject::connect(stateFilter,qOverload<int>(&QComboBox::currentIndexChanged),&dialog,[&](int){refresh();});
    QObject::connect(table,&QTableWidget::itemSelectionChanged,&dialog,refreshDetail);QObject::connect(table,&QTableWidget::currentCellChanged,&dialog,[&]{refreshDetail();});
    QObject::connect(copy,&QPushButton::clicked,&dialog,[&]{if(auto r=selection())QApplication::clipboard()->setText(redacted(*r));});
    QObject::connect(undo,&QPushButton::clicked,&dialog,[&]{if(exact||!selection())return;QMessageBox::information(&dialog,tr("撤销策略"),tr("这条脱敏记录不提供执行授权。只读查询无需撤销；若涉及持久备份或受限写入，请使用对应任务的独立核验与备份恢复入口。不会自动恢复或重放。"));});
    bool check=false;QObject::connect(lock,&QPushButton::clicked,&dialog,[&]{if(exact)return;auto r=selection();if(!tree_.isEmpty()&&(!r||r->tree==tree_)){check=true;dialog.accept();}});
    QObject::connect(retention,&QPushButton::clicked,&dialog,[&]{if(exact)return;const bool enabled=retentionEnabled();
        if(QMessageBox::question(&dialog,tr("本地日志保存"),enabled?tr("停止持久化并清除此前保存的脱敏历史？当前会话记录仍在内存中。"):
            tr("仅在此设备保存最多 256 条脱敏查询记录（包括当前会话）；不保存参数、路径、分支名称或输出。是否启用？"))==QMessageBox::Yes){setRetention(!enabled);refresh();}});
    QObject::connect(owned,&QPushButton::clicked,&dialog,[&]{if(!exact)showOwnedDialog(&dialog,ownedRecheck);});
    auto showSelectedTransfer=[&](int kind){const auto *r=selection();if(!eligibleTransfer(r))return;
        const Record bound=*r;showTransferDiagnostic(&dialog,kind,{}, {},[&]{
            const auto *current=selection();return current&&sameAuditTask(*current,bound)&&repository_==bound.repository&&tree_==bound.tree&&(!currentScope||currentScope());
        },bound.id);};
    QObject::connect(receiveDetail,&QPushButton::clicked,&dialog,[&]{showSelectedTransfer(1);});
    QObject::connect(serverDetail,&QPushButton::clicked,&dialog,[&]{showSelectedTransfer(3);});
    QObject::connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    QTimer timer;QObject::connect(&timer,&QTimer::timeout,&dialog,refresh);timer.start(500);refresh();dialog.exec();
    if(!exact&&check&&recheck)recheck();
}

namespace {
const auto OwnedGroup=QStringLiteral("ownedRemoteAuditV1");
bool workspaceId(const QString &s){
    return s.size()==16&&std::all_of(s.begin(),s.end(),[](QChar c){return (c>='0'&&c<='9')||(c>='a'&&c<='z')||(c>='A'&&c<='Z');});
}
bool oid(const QString &s){
    return (s.size()==40||s.size()==64)&&std::all_of(s.begin(),s.end(),[](QChar c){return (c>='0'&&c<='9')||(c>='a'&&c<='f');});
}
QString ownedKey(const TaskAudit::OwnedRemoteRecord &r){return r.workspace+"-"+r.plan;}
bool ownedValid(const TaskAudit::OwnedRemoteRecord &r){
    return workspaceId(r.workspace)&&digest(r.plan)&&oid(r.candidate)&&(r.observed.isEmpty()||(oid(r.observed)&&r.observed.size()==r.candidate.size()))&&
        r.started>0&&r.checked>=0&&r.task>=0&&r.sequence>=0&&((r.task==0)==(r.sequence==0))&&
        (!r.verified||(r.task>0&&r.sequence>0&&r.observed==r.candidate&&r.checked>0));
}
QVariantMap ownedEncode(const TaskAudit::OwnedRemoteRecord &r){
    return {{"workspace",r.workspace},{"plan",r.plan},{"candidate",r.candidate},{"observed",r.observed},
        {"task",r.task},{"sequence",r.sequence},{"started",r.started},{"checked",r.checked},{"verified",r.verified}};
}
std::optional<TaskAudit::OwnedRemoteRecord> ownedDecode(const QString &key,const QVariantMap &m){
    TaskAudit::OwnedRemoteRecord r;
    r.workspace=m.value("workspace").toString();r.plan=m.value("plan").toString();r.candidate=m.value("candidate").toString();r.observed=m.value("observed").toString();
    r.task=m.value("task").toLongLong();r.sequence=m.value("sequence").toLongLong();r.started=m.value("started").toLongLong();r.checked=m.value("checked").toLongLong();
    // Persisted display is only prior observation; no fresh claim is restored.
    r.verified=m.value("verified").toBool();
    if(!ownedValid(r)||ownedKey(r)!=key)return std::nullopt;
    return r;
}
}
bool TaskAudit::ownedRetentionEnabled()const{QSettings s;s.sync();return s.value(OwnedGroup+"/enabled",false).toBool();}
bool TaskAudit::setOwnedRetention(bool enabled){
    QSettings s;s.setValue(OwnedGroup+"/enabled",enabled);if(!enabled)s.remove(OwnedGroup+"/records");s.sync();
    if(s.status()!=QSettings::NoError)return false;
    if(enabled)for(const auto &row:ownedCurrent_)persistOwned(row);
    return !storageError_;
}
void TaskAudit::persistOwned(const OwnedRemoteRecord &r){
    if(!ownedValid(r)||!ownedRetentionEnabled())return;
    QSettings s;s.beginGroup(OwnedGroup+"/records");s.sync();
    auto value=r;if(auto previous=ownedDecode(ownedKey(r),s.value(ownedKey(r)).toMap())){
        if(previous->candidate!=r.candidate||(previous->task&&r.task&&previous->task!=r.task)||previous->sequence>r.sequence){s.endGroup();return;}
        if(previous->sequence==r.sequence&&previous->verified!=r.verified)value.verified=false;
    }
    s.setValue(ownedKey(value),ownedEncode(value));
    auto keys=s.childKeys();if(keys.size()>Limit){QVector<QPair<qint64,QString>> ages;
        for(const auto &key:keys)ages.push_back({s.value(key).toMap().value("started").toLongLong(),key});
        std::sort(ages.begin(),ages.end(),[](const auto &a,const auto &b){return a.first<b.first;});
        for(qsizetype i=0;i<ages.size()-Limit;++i)s.remove(ages[i].second);}
    s.endGroup();s.sync();storageError_=s.status()!=QSettings::NoError;
}
QVector<TaskAudit::OwnedRemoteRecord> TaskAudit::ownedRemoteRecords()const{
    QHash<QString,OwnedRemoteRecord> rows;
    if(ownedRetentionEnabled()){QSettings s;s.beginGroup(OwnedGroup+"/records");for(const auto &key:s.childKeys()){
        if(auto row=ownedDecode(key,s.value(key).toMap()))rows.insert(key,*row);
    }s.endGroup();}
    for(const auto &row:ownedCurrent_)if(ownedValid(row)){
        const auto key=ownedKey(row);auto prior=rows.find(key);
        if(prior==rows.end()){rows.insert(key,row);continue;}
        if(prior->candidate!=row.candidate||(prior->task&&row.task&&prior->task!=row.task)){
            prior->verified=false;continue;
        }
        if(prior->sequence>row.sequence)continue;
        if(prior->sequence<row.sequence){*prior=row;continue;}
        // A same-sequence discrepancy may not be converted into a pass by
        // a stale in-memory or persisted view.
        const bool agreed=prior->verified&&row.verified&&prior->observed==row.observed;
        if(row.checked>prior->checked)*prior=row;
        prior->verified=agreed;
    }
    QVector<OwnedRemoteRecord> result=rows.values();std::sort(result.begin(),result.end(),[](const auto &a,const auto &b){return a.started>b.started;});
    if(result.size()>Limit)result.resize(Limit);return result;
}
void TaskAudit::ownedRemoteSubmitted(const QString &workspace,const QString &plan,const QString &candidate){
    OwnedRemoteRecord r;r.workspace=workspace;r.plan=plan;r.candidate=candidate;r.started=now();
    if(!ownedValid(r))return;
    const auto rows=ownedRemoteRecords();if(std::any_of(rows.begin(),rows.end(),[&](const auto &v){return ownedKey(v)==ownedKey(r);}))return;
    if(ownedCurrent_.size()>=Limit)ownedCurrent_.removeFirst();
    ownedCurrent_.push_back(r);persistOwned(r);
}
void TaskAudit::ownedRemoteObserved(const gitdock::v1::OwnedRemoteStatus &v){
    OwnedRemoteRecord r;r.workspace=QString::fromStdString(v.workspace_id());r.plan=QString::fromLatin1(QByteArray(v.plan_id().data(),qsizetype(v.plan_id().size())).toHex());
    r.candidate=QString::fromStdString(v.candidate_oid());r.observed=QString::fromStdString(v.observed_remote_oid());r.task=v.task_id();r.sequence=v.sequence();r.started=now();r.checked=r.started;
    r.verified=v.completed()&&v.remote_read_verified()&&v.verified_source_unchanged()&&!v.unknown()&&!v.upstream_configured()&&r.observed==r.candidate;
    if(!ownedValid(r)||r.task<=0||r.sequence<=0||v.completed()==v.unknown()||v.upstream_configured()||(v.completed()&&!r.verified))return;
    auto rows=ownedRemoteRecords();for(const auto &prev:rows)if(ownedKey(prev)==ownedKey(r)){
        if(prev.candidate!=r.candidate||prev.sequence>r.sequence||(prev.task&&prev.task!=r.task))return;
        // Equal-sequence contradictory evidence cannot silently supersede a
        // previous observation. Retain unknown until a new readback.
        if(prev.sequence==r.sequence&&prev.verified!=r.verified){r.verified=false;}
        r.started=prev.started;break;
    }
    ownedDiagnostics_.remove(ownedKey(r));
    for(auto &row:ownedCurrent_)if(ownedKey(row)==ownedKey(r)){row=r;persistOwned(r);return;}
    if(ownedCurrent_.size()>=Limit)ownedCurrent_.removeFirst();ownedCurrent_.push_back(r);persistOwned(r);
}
void TaskAudit::ownedRemoteResultObserved(const gitdock::v1::OwnedRemoteResultObservation &v){
    using namespace gitdock::v1;const auto key=QString::fromStdString(v.workspace_id())+"-"+QString::fromLatin1(QByteArray::fromStdString(v.plan_id()).toHex());
    const auto expected=QString::fromStdString(v.expected_oid()),observed=QString::fromStdString(v.observed_oid());const auto width=v.object_format()=="sha256"?64:v.object_format()=="sha1"?40:0;
    if(width==0||expected.size()!=width||!oid(expected)||expected==QString(width,'0')||v.target_ref()!="refs/heads/main"||v.task_id()<=0||v.sequence()<=0||v.queried_unix_ms()<=0||v.network_used()||v.remote_write_performed()||v.replay_performed())return;
    const auto state=v.state();if(!(state==OWNED_REMOTE_RESULT_STATE_MATCH&&v.native_read_verified()&&observed==expected)&&
        !(state==OWNED_REMOTE_RESULT_STATE_CHANGED&&v.native_read_verified()&&observed.size()==width&&oid(observed)&&observed!=expected&&observed!=QString(width,'0'))&&
        !(state==OWNED_REMOTE_RESULT_STATE_ABSENT&&v.native_read_verified()&&observed.isEmpty())&&
        !(state==OWNED_REMOTE_RESULT_STATE_UNKNOWN&&!v.native_read_verified()&&observed.isEmpty()))return;
    // A read-only inspection cannot insert or manufacture a send task.
    const auto rows=ownedRemoteRecords();const auto task=std::find_if(rows.begin(),rows.end(),[&](const auto &r){return ownedKey(r)==key&&r.candidate==expected&&(!r.task||r.task==v.task_id())&&r.sequence<=v.sequence();});
    if(task==rows.end())return;
    if(const auto old=ownedDiagnostics_.constFind(key);old!=ownedDiagnostics_.cend()){
        if(old->candidate!=expected||old->task!=v.task_id()||old->sequence>v.sequence()||old->queried>v.queried_unix_ms())return;
        if(old->queried==v.queried_unix_ms()&&(old->sequence!=v.sequence()||old->state!=int(state)||old->observed!=observed)){
            auto conflict=*old;conflict.state=OWNED_REMOTE_RESULT_STATE_UNKNOWN;conflict.observed.clear();conflict.privateRejected=false;conflict.remoteOnly=0;conflict.candidateOnly=0;ownedDiagnostics_.insert(key,conflict);return;
        }
    }
    if(!ownedDiagnostics_.contains(key)&&ownedDiagnostics_.size()>=Limit){auto oldest=ownedDiagnostics_.begin();for(auto i=ownedDiagnostics_.begin();i!=ownedDiagnostics_.end();++i)if(i->queried<oldest->queried)oldest=i;ownedDiagnostics_.erase(oldest);}
    ownedDiagnostics_.insert(key,OwnedDiagnosticEvidence{v.task_id(),v.sequence(),v.queried_unix_ms(),int(state),expected,observed,false,0,0});
}
void TaskAudit::ownedRemotePolicyObserved(const gitdock::v1::OwnedProtectedReviewObservation &v){
    using namespace gitdock::v1;const auto key=QString::fromStdString(v.workspace_id())+"-"+QString::fromLatin1(QByteArray::fromStdString(v.plan_id()).toHex());
    auto evidence=ownedDiagnostics_.find(key);const auto expected=QString::fromStdString(v.expected_oid()),observed=QString::fromStdString(v.observed_remote_oid());const auto width=v.object_format()=="sha256"?64:v.object_format()=="sha1"?40:0;
    if(evidence==ownedDiagnostics_.end()||evidence->state!=OWNED_REMOTE_RESULT_STATE_CHANGED||evidence->task!=v.task_id()||evidence->sequence!=v.sequence()||evidence->candidate!=expected||evidence->observed!=observed||width==0||expected.size()!=width||observed.size()!=width||!oid(expected)||!oid(observed)||expected==observed||
        v.target_ref()!="refs/heads/main"||!v.actual_non_fast_forward_verified()||!v.generated_policy_rejected()||v.sanitized_rejection()!="non-fast-forward"||v.new_branch_preview()!="refs/heads/gitdock-review"||!v.new_branch_absent_verified()||!v.enrolled_source_unchanged()||!v.enrolled_receiver_unchanged()||!v.task_unchanged()||v.external_policy_verified()||v.remote_write_performed()||v.network_used()||v.remote_only_commits()==0||v.remote_only_commits()>100000||v.candidate_only_commits()>100000)return;
    const auto rows=ownedRemoteRecords();if(std::none_of(rows.begin(),rows.end(),[&](const auto &row){return ownedKey(row)==key&&row.candidate==expected&&(!row.task||row.task==v.task_id())&&row.sequence<=v.sequence();}))return;
    evidence->privateRejected=true;evidence->remoteOnly=v.remote_only_commits();evidence->candidateOnly=v.candidate_only_commits();
}
void TaskAudit::invalidateOwnedInspection(const QString &workspace,const QString &plan){
    if(workspaceId(workspace)&&digest(plan))ownedDiagnostics_.remove(workspace+"-"+plan);
}
bool TaskAudit::ownedDiagnosticDetails(const OwnedRemoteRecord &selected,QStringList &facts)const{
    facts.clear();
    const auto rows=ownedRemoteRecords();const auto current=std::find_if(rows.begin(),rows.end(),[&](const auto &r){
        return ownedKey(r)==ownedKey(selected)&&r.candidate==selected.candidate&&r.task==selected.task&&r.sequence==selected.sequence&&r.started==selected.started&&r.checked==selected.checked&&r.verified==selected.verified&&r.observed==selected.observed;});
    if(current==rows.end())return false;
    const auto &r=*current;
    using namespace gitdock::v1;
    const auto e=ownedDiagnostics_.value(ownedKey(r));
    const bool bound=e.candidate==r.candidate&&e.task>0&&(!r.task||r.task==e.task)&&e.sequence>=r.sequence&&e.queried>0;
    QString readback=tr("未采集或已失效；进入 GD-226 核验。");
    QString policy=tr("未证实；未知回执不能归类为权限拒绝。");
    QString when=tr("未核实");
    if(bound){
        if(e.state==OWNED_REMOTE_RESULT_STATE_MATCH)readback=tr("最近独立读回：目标匹配期望（仅该次观测）。");
        else if(e.state==OWNED_REMOTE_RESULT_STATE_CHANGED)readback=tr("最近独立读回：目标已变化 %1。").arg(e.observed);
        else if(e.state==OWNED_REMOTE_RESULT_STATE_ABSENT)readback=tr("最近独立读回：明确不存在目标引用。");
        else readback=tr("最近独立读回：未核实，结果未知。");
        when=tr("任务 %1，序号 %2，%3 UTC").arg(e.task).arg(e.sequence).arg(QDateTime::fromMSecsSinceEpoch(e.queried,Qt::UTC).toString("yyyy-MM-dd HH:mm:ss"));
        if(e.privateRejected)policy=tr("独立临时接收库明确拒绝：non-fast-forward（远端独有 %1，本地独有 %2）。仅隔离策略演练，不能认定目标服务器拒绝。").arg(e.remoteOnly).arg(e.candidateOnly);
    }
    facts={r.workspace,r.plan,r.candidate,tr("生成本地接收库 · refs/heads/main"),
           r.verified?tr("上次独立本地接收回执已确认（不是当前状态）。"):tr("确认结果未知；不能推定已发送或被拒绝。"),
           r.observed.isEmpty()?tr("未返回回执"):r.observed,readback,when,policy,tr("服务端统计、进程与敏感钩子输出：不可观测。")};
    return true;
}
void TaskAudit::showOwnedDialog(QWidget *parent,const std::function<void(const QString &,const QString &)> &recheck,int component,const std::function<bool()> &currentScope,const OwnedRemoteRecord *selectedRecord){
    const auto scoped=[&]{return !currentScope||currentScope();};
    QDialog d(parent);d.setWindowTitle(component==2?tr("GD-143 · 发送对象包（既有本地任务）"):component==4?tr("GD-145 · 推送接收端（既有本地任务）"):tr("应用自有本地远端任务记录"));d.resize(1040,540);auto *l=new QVBoxLayout(&d);
    auto *note=new QLabel(tr("真实确认与核验记录；只含显式生成工作区/计划标识、固定对象标识、已观察的回执和时间。没有网络传输、凭据或原始输出。上次记录不是当前远端证明。"),&d);note->setWordWrap(true);l->addWidget(note);
    if(component){auto *boundary=new QLabel(tr("服务端统计及进程：未采集，无法判断。原发送回执、独立只读结果、独立临时接收库策略拒绝是不同证据；未知不能归类为权限拒绝。不重复发送。可对选中原任务另行进入 GD-226 只读核验。"),&d);boundary->setWordWrap(true);l->addWidget(boundary);}
    auto *table=new QTableWidget(0,5,&d);table->setObjectName("ownedRemoteAuditTable");table->setHorizontalHeaderLabels({tr("生成工作区"),tr("任务"),tr("上次观察"),tr("序号"),tr("开始时间")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);l->addWidget(table);
    auto *detail=new QLabel(&d);detail->setObjectName("ownedRemoteAuditDetail");detail->setTextFormat(Qt::PlainText);detail->setWordWrap(true);detail->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(detail);
    auto *go=new QPushButton(component?tr("GD-226 · 只读核验选中任务"):tr("只读核验选中任务"),&d);go->setObjectName("ownedRemoteAuditRecheck");auto *retain=new QPushButton(&d);auto *close=new QPushButton(tr("关闭"),&d);
    auto *row=new QHBoxLayout;for(auto *b:{go,retain,close})row->addWidget(b);l->addLayout(row);
    QVector<OwnedRemoteRecord> shown;std::optional<OwnedRemoteRecord> requested;
    if(component){retain->hide();retain->setEnabled(false);}
    auto same=[](const OwnedRemoteRecord &a,const OwnedRemoteRecord &b){return ownedKey(a)==ownedKey(b)&&a.candidate==b.candidate&&a.task==b.task&&a.sequence==b.sequence&&a.checked==b.checked&&a.verified==b.verified&&a.observed==b.observed;};
    auto selected=[&]()->const OwnedRemoteRecord*{int i=exactSelectedRow(table);if(!scoped()||i<0||i>=shown.size()||!table->item(i,0)||table->item(i,0)->data(Qt::UserRole).toString()!=ownedKey(shown[i]))return nullptr;
        const auto current=ownedRemoteRecords();return std::any_of(current.begin(),current.end(),[&](const auto &r){return same(r,shown[i]);})?&shown[i]:nullptr;};
    auto detailUpdate=[&]{const auto *r=selected();table->setEnabled(scoped());if(!scoped()&&table->rowCount()){const QSignalBlocker block(table);table->setRowCount(0);}go->setEnabled(r&&bool(recheck));detail->setText(r?tr("计划 %1\n固定对象 %2\n上次实际观测 %3\n%4").arg(r->plan,r->candidate,r->observed.isEmpty()?tr("尚未确认"):r->observed,r->verified?tr("上次读回通过；再次核验才能确认当前结果。"):tr("确认结果未知；绝不自动重发。")):scoped()?tr("没有已选择的真实生成转移，或原记录已失效。"):tr("工作台范围已变化；旧选择失效。"));
        if(component&&r){
            using namespace gitdock::v1;const auto e=ownedDiagnostics_.value(ownedKey(*r));
            const auto send=r->verified?tr("原发送：上次独立本地接收回执已确认（不是当前状态）。"):tr("原发送：确认请求已有记录；确认结果未知，不能推定对象包已接收或被拒绝。");
            QString readback=tr("当前目标的独立只读观测：未采集或已失效；进入 GD-226 核验。");QString policy=tr("接收策略拒绝：未证实；不把链路错误或未返回回执归类为权限拒绝。");
            const bool bound=e.candidate==r->candidate&&e.task>0&&(!r->task||r->task==e.task)&&e.sequence>=r->sequence&&e.queried>0;
            if(bound){
                if(e.state==OWNED_REMOTE_RESULT_STATE_MATCH)readback=tr("最近独立读回：目标匹配期望（只证明该次目标观测；不重发）。");
                else if(e.state==OWNED_REMOTE_RESULT_STATE_CHANGED)readback=tr("最近独立读回：目标已变化 %1；原发送历史回执与当前目标分开。").arg(e.observed);
                else if(e.state==OWNED_REMOTE_RESULT_STATE_ABSENT)readback=tr("最近独立读回：明确不存在目标引用；不自动重发。");
                else readback=tr("最近独立读回：未核实，结果未知；不自动重发。");
                readback+=tr("（任务 %1，序号 %2，%3 UTC）").arg(e.task).arg(e.sequence).arg(QDateTime::fromMSecsSinceEpoch(e.queried,Qt::UTC).toString("yyyy-MM-dd HH:mm:ss"));
                if(e.privateRejected)policy=tr("独立临时接收库明确拒绝：non-fast-forward（远端独有 %1，本地独有 %2）。仅该次隔离策略演练；原发送未被重新执行，不能认定目标服务器拒绝。恢复：GD-226 只读核对后另行选择差异/保护规则复核。").arg(e.remoteOnly).arg(e.candidateOnly);
            }
            detail->setText(detail->text()+"\n"+send+"\n"+readback+"\n"+policy);
        }
        retain->setText(ownedRetentionEnabled()?tr("停止保存并清除核验标识"):tr("启用本地保存核验标识"));};
    auto refresh=[&]{shown=scoped()?ownedRemoteRecords():QVector<OwnedRemoteRecord>{};
        if(selectedRecord){for(int i=shown.size()-1;i>=0;--i)if(!same(shown[i],*selectedRecord))shown.removeAt(i);}
        table->blockSignals(true);table->setRowCount(shown.size());int i=0;for(const auto &r:shown){
        const QStringList cells{r.workspace,r.task?QString::number(r.task):tr("未返回回执"),r.verified?tr("上次读回通过"):tr("待只读核验"),r.sequence?QString::number(r.sequence):tr("未核实"),QDateTime::fromMSecsSinceEpoch(r.started).toString(Qt::ISODate)};
        for(int j=0;j<cells.size();++j){auto *item=new QTableWidgetItem(cells[j]);if(j==0)item->setData(Qt::UserRole,ownedKey(r));table->setItem(i,j,item);}++i;}if(!shown.isEmpty())table->selectRow(0);else table->clearSelection();table->blockSignals(false);detailUpdate();};
    QObject::connect(table,&QTableWidget::itemSelectionChanged,&d,detailUpdate);QObject::connect(table,&QTableWidget::currentCellChanged,&d,[&]{detailUpdate();});QObject::connect(go,&QPushButton::clicked,&d,[&]{if(auto r=selected()){requested=*r;d.accept();}});
    QObject::connect(retain,&QPushButton::clicked,&d,[&]{if(component||!scoped())return;const bool enabled=ownedRetentionEnabled();if(QMessageBox::question(&d,tr("核验标识本地保存"),enabled?tr("关闭保存并清除持久标识？本次会话仍可见。"):tr("是否仅在本机保存生成工作区和计划的只读核验标识及脱敏回执（最多256条）？不保存确认挑战或源文件。"))==QMessageBox::Yes){setOwnedRetention(!enabled);refresh();}});
    QObject::connect(close,&QPushButton::clicked,&d,&QDialog::reject);QTimer timer;QObject::connect(&timer,&QTimer::timeout,&d,detailUpdate);timer.start(500);refresh();const bool accepted=d.exec()==QDialog::Accepted;timer.stop();if(accepted&&scoped()&&requested&&recheck){for(const auto &r:ownedRemoteRecords())if(same(r,*requested)){recheck(r.workspace,r.plan);break;}}
}

void TaskAudit::showSelectedOwnedLog(QWidget *parent,const OwnedRemoteRecord &selected,const std::function<bool()> &currentScope){
    QStringList facts;if(!currentScope||!currentScope()||!ownedDiagnosticDetails(selected,facts))return;
    // Existing log view, restricted to the same original row. No retention
    // controls or recovery action inside this selected log.
    showOwnedDialog(parent,{},2,currentScope,&selected);
}
void TaskAudit::showTransferDiagnostic(QWidget *parent,int kind,const std::function<void(const QString &,const QString &)> &ownedRecheck,const std::function<void()> &authSettings,const std::function<bool()> &currentScope,const QString &selectedTaskId){
    if(kind==7||kind==8){showAuthTransferDiagnostic(parent,kind,authSettings,currentScope);return;}
    if(kind==2||kind==4){showOwnedDialog(parent,ownedRecheck,kind,currentScope);return;}
    if(kind!=1&&kind!=3)return;
    const auto boundRepository=repository_,boundTree=tree_;const auto scoped=[&]{return !boundTree.isEmpty()&&repository_==boundRepository&&tree_==boundTree&&(!currentScope||currentScope());};
    QDialog d(parent);d.setWindowTitle(kind==1?tr("GD-142 · 接收远程对象（既有任务）"):tr("GD-144 · 抓取服务端（既有任务）"));d.resize(920,540);
    auto *outer=new QVBoxLayout(&d);
    auto *boundary=new QLabel(tr("服务端统计：未提供。服务器进程、日志及远端完成状态：不可观测。仅展开当前工作树的既有独立接收器任务，不发起第二次抓取、不执行传输工具。"),&d);
    boundary->setObjectName("storageTransferBoundary");boundary->setTextFormat(Qt::PlainText);boundary->setWordWrap(true);outer->addWidget(boundary);
    QVector<Record> rows;for(const auto &r:records())if(scoped()&&r.tree==boundTree&&r.repository==boundRepository&&r.action==gitdock::v1::Request::kLiveFetchPreview&&
        (selectedTaskId.isEmpty()||r.id==selectedTaskId))rows.push_back(r);
    auto *table=new QTableWidget(rows.size(),3,&d);table->setObjectName("storageTransferTaskTable");
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->setHorizontalHeaderLabels({tr("任务标识"),tr("上次状态"),tr("时间")});table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);outer->addWidget(table,1);
    for(int i=0;i<rows.size();++i){const auto &r=rows[i];auto *idItem=new QTableWidgetItem(r.id);idItem->setData(Qt::UserRole,r.id);table->setItem(i,0,idItem);table->setItem(i,1,new QTableWidgetItem(stateName(r.state)));table->setItem(i,2,new QTableWidgetItem(QDateTime::fromMSecsSinceEpoch(r.started).toString(Qt::ISODate)));}
    auto *detail=new QLabel(&d);detail->setObjectName("storageTransferTaskDetail");detail->setTextFormat(Qt::PlainText);detail->setWordWrap(true);detail->setTextInteractionFlags(Qt::TextSelectableByMouse);outer->addWidget(detail);
    auto *actions=new QHBoxLayout;auto *receive=new QPushButton(tr("查看同一任务的本地接收记录"),&d);receive->setObjectName("storageTransferReceive");auto *copy=new QPushButton(tr("复制脱敏任务标识"),&d);copy->setObjectName("storageTransferCopy");
    auto *close=new QPushButton(tr("关闭"),&d);close->setObjectName("storageTransferClose");actions->addWidget(receive);actions->addWidget(copy);actions->addWidget(close);outer->addLayout(actions);
    QString expandedLocalTask;
    auto selected=[&]()->std::optional<Record>{int i=exactSelectedRow(table);if(!scoped()||i<0||i>=rows.size()||!table->item(i,0)||table->item(i,0)->data(Qt::UserRole).toString()!=rows[i].id)return std::nullopt;
        for(const auto &r:records())if(sameAuditTask(r,rows[i]))return r;return std::nullopt;};
    auto refresh=[&]{auto r=selected();
        // An explicit server->local handoff belongs to one selected task,
        // never the table as a whole. Switching rows retires that expansion.
        if(!r||(!expandedLocalTask.isEmpty()&&expandedLocalTask!=r->id))expandedLocalTask.clear();
        const bool local=kind==1||(r&&expandedLocalTask==r->id);
        table->setEnabled(scoped());if(!scoped()&&table->rowCount()){const QSignalBlocker block(table);table->setRowCount(0);}receive->setEnabled(r.has_value()&&!local);copy->setEnabled(r.has_value());if(!r){detail->setText(scoped()?tr("没有当前工作树的真实接收任务记录。"):tr("仓库或工作树范围已变化；旧选择失效。"));return;}
        if(table->item(table->currentRow(),1))table->item(table->currentRow(),1)->setText(stateName(r->state));
        QString evidence=tr("本地接收结果未核实或详细观察已不在当前会话；服务端统计未提供。");
        const auto observation=verifiedFetchObservations_.value(r->id);
        if(local&&r->state==Completed&&observation.packBytes)evidence=tr("上次实际独立接收器核验：%1 字节（仅本地包）；源配置及 HEAD 已核验不变，未联网。接收器已释放；不代表实际源仓库已更新，亦不证明现在的远端状态。\n对象格式：%2；固定提交树比较：新增 %3，删除 %4，修改 %5，未变 %6（仅本地观察，非服务端统计）。")
            .arg(observation.packBytes).arg(observation.format).arg(observation.added).arg(observation.removed).arg(observation.modified).arg(observation.unchanged);
        else if(!local)evidence=tr("服务端进程与日志不可观测；可展开同一任务的本地接收记录，不重新连接。");
        detail->setText(redacted(*r)+"\n"+evidence);
    };
    QObject::connect(table,&QTableWidget::itemSelectionChanged,&d,refresh);QObject::connect(table,&QTableWidget::currentCellChanged,&d,[&]{refresh();});
    QObject::connect(receive,&QPushButton::clicked,&d,[&]{if(const auto r=selected()){expandedLocalTask=r->id;refresh();}});
    QObject::connect(copy,&QPushButton::clicked,&d,[&]{if(const auto r=selected())QApplication::clipboard()->setText(r->id);});
    QObject::connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    QTimer timer;QObject::connect(&timer,&QTimer::timeout,&d,refresh);timer.start(500);if(!rows.isEmpty())table->selectRow(0);refresh();d.exec();timer.stop();
}

QVector<TaskAudit::Record> TaskAudit::authTaskRecords() const{
    QVector<Record> rows;for(const auto &r:records())if(!tree_.isEmpty()&&r.tree==tree_&&r.repository==repository_&&r.action==gitdock::v1::Request::kSelectedAuthRun)rows.push_back(r);
    return rows;
}
bool TaskAudit::authTaskDetails(const Record &selected,bool restricted,QString &detail,QVector<QStringList> &stages)const{
    detail.clear();stages.clear();const auto rows=authTaskRecords();const auto match=std::find_if(rows.begin(),rows.end(),[&](const auto &r){return sameAuditTask(r,selected);});
    if(match==rows.end())return false;
    const auto &r=*match;const auto v=authObservations_.value(r.id);
    const bool observed=r.state==Completed&&v.request==r.request&&v.generation==r.generation&&v.repository==r.repository&&v.tree==r.tree&&v.httpStatus==401&&v.requests==1&&v.exitCode!=0;
    auto stage=[&](const QString &name,const QString &value,const QString &source){stages.push_back(QStringList{name,value,source});};
    if(observed){
        const auto direction=v.direction==gitdock::v1::SELECTED_AUTH_DIRECTION_PUSH?tr("推送"):tr("抓取");
        detail=redacted(r)+"\n"+tr("客户端阶段：所选方向 %1 · 直接地址语法 %2；独立本机 HTTP %3 · %4 次请求 · 本机 Git 退出码 %5。未发送凭据；源身份/配置/HEAD 已复核；一次性收据已消费；未重试、未执行远程写入。服务端来源未采集。").arg(direction,v.transport).arg(v.httpStatus).arg(v.requests).arg(v.exitCode);
        stage(tr("所选直接配置"),tr("%1 · %2（语法，不是远端会话）").arg(direction,v.transport),tr("同一任务本机复核"));
        stage(tr("受控本机客户请求"),tr("HTTP %1 · %2 次请求").arg(v.httpStatus).arg(v.requests),tr("独立本机回环观察"));
        stage(tr("本机 Git 进程结果"),tr("退出码 %1").arg(v.exitCode),tr("原任务本机进程"));
        stage(tr("收据 / 副作用"),tr("一次性已消费；未发送凭据、未重试、未远端写入；源已复核"),tr("原任务类型化观察"));
    }else{
        detail=redacted(r)+"\n"+tr("客户端具体阶段/退出观察未知或已不在当前会话；不能推断远端权限。");
        stage(tr("本机客户阶段 / 退出"),tr("未知 / 未核验"),tr("没有该任务的当前会话观察"));
    }
    stage(restricted?tr("SSH / git-shell 服务 / 登录 / 退出 / 授权"):tr("真实 HTTP 服务端 / 授权"),tr("未知 / 未采集"),tr("没有服务端或登录会话记录"));
    return true;
}
void TaskAudit::showAuthTransferDiagnostic(QWidget *parent,int kind,const std::function<void()> &authSettings,const std::function<bool()> &currentScope){
    if(kind!=7&&kind!=8)return;
    const auto boundRepository=repository_,boundTree=tree_;
    const auto scoped=[&]{return !boundTree.isEmpty()&&repository_==boundRepository&&tree_==boundTree&&(!currentScope||currentScope());};
    QDialog d(parent);d.setWindowTitle(kind==7?tr("GD-149 · HTTP 服务适配（已有客户端观察）"):tr("GD-150 · 受限登录环境（会话未知）"));d.resize(1050,640);
    auto *outer=new QVBoxLayout(&d);
    auto *boundary=new QLabel(kind==7?tr("服务器日志及 HTTP 服务端不可观测。下面仅显示当前工作树已有的受控本机 HTTP 客户端诊断；实际外部服务器、阶段及认证均未知。不会重新连接。"):
        tr("没有受限登录 / SSH / git-shell 会话记录；无法判断服务、登录或退出状态。以下如有记录仅是相关的本机 HTTP 认证诊断，不是登录会话。不会重连或读取凭据。"),&d);
    boundary->setObjectName("storageAuthSourceBoundary");boundary->setTextFormat(Qt::PlainText);boundary->setWordWrap(true);outer->addWidget(boundary);
    QVector<Record> rows;for(const auto &r:records())if(scoped()&&r.tree==boundTree&&r.repository==boundRepository&&r.action==gitdock::v1::Request::kSelectedAuthRun)rows.push_back(r);
    auto *table=new QTableWidget(rows.size(),3,&d);table->setObjectName("storageAuthSessionTable");table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setHorizontalHeaderLabels({tr("任务标识"),tr("上次诊断状态"),tr("时间")});table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);outer->addWidget(table,1);
    for(int i=0;i<rows.size();++i){const auto &v=rows[i];auto *idItem=new QTableWidgetItem(v.id);idItem->setData(Qt::UserRole,v.id);table->setItem(i,0,idItem);table->setItem(i,1,new QTableWidgetItem(stateName(v.state)));table->setItem(i,2,new QTableWidgetItem(QDateTime::fromMSecsSinceEpoch(v.started).toString(Qt::ISODate)));}
    auto *detail=new QLabel(&d);detail->setObjectName("storageAuthSessionDetail");detail->setTextFormat(Qt::PlainText);detail->setWordWrap(true);detail->setTextInteractionFlags(Qt::TextSelectableByMouse);outer->addWidget(detail);
    auto *stages=new QTableWidget(0,3,&d);stages->setObjectName("storageAuthSessionStages");stages->setEditTriggers(QAbstractItemView::NoEditTriggers);stages->setHorizontalHeaderLabels({tr("阶段 / 检查项"),tr("已观察结果"),tr("来源")});stages->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);stages->setSelectionMode(QAbstractItemView::NoSelection);outer->addWidget(stages,1);
    auto *row=new QHBoxLayout;auto *copy=new QPushButton(tr("复制脱敏任务标识"),&d);copy->setObjectName("storageAuthTaskCopy");auto *settings=new QPushButton(tr("认证配置检查（另行选择）"),&d);settings->setObjectName("storageAuthSettings");
    auto *log=new QPushButton(tr("操作日志 · 所选原任务（只读）"),&d);log->setObjectName("storageAuthTaskLog");auto *close=new QPushButton(tr("关闭"),&d);close->setObjectName("storageAuthTaskClose");row->addWidget(copy);row->addWidget(log);row->addWidget(settings);row->addWidget(close);outer->addLayout(row);
    auto selected=[&]()->std::optional<Record>{const int i=exactSelectedRow(table);if(!scoped()||i<0||i>=rows.size()||!table->item(i,0)||table->item(i,0)->data(Qt::UserRole).toString()!=rows[i].id)return std::nullopt;
        for(const auto &r:records())if(sameAuditTask(r,rows[i]))return r;return std::nullopt;};
    auto update=[&]{
        const auto r=selected();copy->setEnabled(r.has_value());log->setEnabled(r.has_value());settings->setEnabled(scoped()&&bool(authSettings));table->setEnabled(scoped());if(!scoped()&&table->rowCount()){const QSignalBlocker block(table);table->setRowCount(0);}
        stages->setRowCount(0);auto stage=[&](const QString &name,const QString &value,const QString &source){const int i=stages->rowCount();stages->insertRow(i);for(int j=0;j<3;++j)stages->setItem(i,j,new QTableWidgetItem(QStringList{name,value,source}[j]));};
        if(!r){detail->setText(scoped()?tr("没有当前工作树所选的真实客户端诊断记录。"):tr("仓库或工作树范围已变化；旧选择失效。"));
            stage(kind==7?tr("HTTP 服务端 / 客户端"):tr("受限登录服务 / 退出"),tr("未知 / 未采集"),tr("没有所选记录"));return;}
        const auto v=authObservations_.value(r->id);
        const bool observed=r->state==Completed&&v.request==r->request&&v.generation==r->generation&&v.repository==r->repository&&v.tree==r->tree&&v.httpStatus==401&&v.requests==1&&v.exitCode!=0;
        if(table->currentRow()>=0&&table->item(table->currentRow(),1))table->item(table->currentRow(),1)->setText(stateName(r->state));
        if(observed){
            const auto direction=v.direction==gitdock::v1::SELECTED_AUTH_DIRECTION_PUSH?tr("推送"):tr("抓取");
            const auto evidence=tr("客户端阶段：所选方向 %1 · 直接地址语法 %2；独立本机 HTTP %3 · %4 次请求 · 本机 Git 退出码 %5。未发送凭据；源身份/配置/HEAD 已复核；一次性收据已消费；未重试、未执行远程写入。服务端来源未采集。")
                .arg(direction,v.transport).arg(v.httpStatus).arg(v.requests).arg(v.exitCode);
            detail->setText(redacted(*r)+"\n"+evidence);
            stage(tr("所选直接配置"),tr("%1 · %2（语法，不是远端会话）").arg(direction,v.transport),tr("同一任务本机复核"));
            stage(tr("受控本机客户请求"),tr("HTTP %1 · %2 次请求").arg(v.httpStatus).arg(v.requests),tr("独立本机回环观察"));
            stage(tr("本机 Git 进程结果"),tr("退出码 %1").arg(v.exitCode),tr("原任务本机进程"));
            stage(tr("收据 / 副作用"),tr("一次性已消费；未发送凭据、未重试、未远端写入；源已复核"),tr("原任务类型化观察"));
        }else{
            detail->setText(redacted(*r)+"\n"+tr("客户端具体阶段/退出观察未知或已不在当前会话；不能推断远端权限。"));
            stage(tr("本机客户阶段 / 退出"),tr("未知 / 未核验"),tr("没有该任务的当前会话观察"));
        }
        stage(kind==7?tr("真实 HTTP 服务端 / 授权"):tr("SSH / git-shell 服务 / 登录 / 退出 / 授权"),tr("未知 / 未采集"),tr("没有服务端或登录会话记录"));
    };
    std::optional<Record> logTask;bool inspect=false;
    QObject::connect(table,&QTableWidget::itemSelectionChanged,&d,update);QObject::connect(table,&QTableWidget::currentCellChanged,&d,[&]{update();});QObject::connect(copy,&QPushButton::clicked,&d,[&]{if(auto r=selected())QApplication::clipboard()->setText(r->id);});
    QObject::connect(log,&QPushButton::clicked,&d,[&]{if(auto r=selected()){logTask=*r;d.accept();}});
    QObject::connect(settings,&QPushButton::clicked,&d,[&]{if(scoped()&&authSettings){inspect=true;d.accept();}});QObject::connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    QTimer timer;QObject::connect(&timer,&QTimer::timeout,&d,update);timer.start(500);
    if(!rows.isEmpty())table->selectRow(0);update();const auto accepted=d.exec()==QDialog::Accepted;timer.stop();
    if(!accepted||!scoped())return;
    if(inspect&&authSettings)authSettings();
    else if(logTask){for(const auto &r:records())if(sameAuditTask(r,*logTask)){showDialog(parent,{}, {}, &r,currentScope);break;}}
}
