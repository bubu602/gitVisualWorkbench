// GD092 presentation only. Actual new-only writes are exclusively the
// explicit core route using the shared protected Destination capability.
namespace {
using SplitFiles=google::protobuf::RepeatedPtrField<gitdock::v1::PatchMailFile>;
bool exactSplitFiles(const SplitFiles &files){
    if(files.empty()||!validPatchFiles(files))return false;
    for(int i=0;i<files.size();++i){
        const auto &f=files.Get(i);const auto expected=QString("%1.eml").arg(i+1,4,10,QChar('0'));
        if(qs(f.name())!=expected||f.data().empty()||f.cover()||!f.status().empty())return false;
    }
    return true;
}
bool exactSplitPublication(const gitdock::v1::PatchInputResult &r,const gitdock::v1::PatchInputQuery &q){
    using namespace gitdock::v1;
    if(!q.explicitly_publish_split()||q.mode()!=PATCH_MAIL_SPLIT||!r.has_split_publication()||r.status()!="split_publication"||
        r.tree_id()!=q.tree_id()||r.mode()!=q.mode()||r.oid()!=q.oid()||QByteArray::fromStdString(r.input_digest())!=QCryptographicHash::hash(QByteArray::fromStdString(q.input()),QCryptographicHash::Sha256).toHex()||
        !r.files().empty()||!r.rows().empty()||r.applicable()||!r.preview_text().empty()||!r.ephemeral_tree_oid().empty()||r.has_mail_parse()||r.has_apply_check())return false;
    const auto &p=r.split_publication();if(p.destination_directory()!=q.destination_directory()||p.members_size()!=q.expected_split_sha256_size()||p.members_size()<1||p.members_size()>9)return false;
    quint64 total=0;for(int i=0;i<p.members_size();++i){
        const auto &m=p.members(i);const auto name=QString("%1.eml").arg(i+1,4,10,QChar('0'));
        if(qs(m.file_name())!=name||m.sha256()!=q.expected_split_sha256(i)||!QRegularExpression("^[0-9a-f]{64}$").match(qs(m.sha256())).hasMatch()||m.bytes()==0||m.bytes()>384*1024||
            (m.state()!=PATCH_SPLIT_NOT_WRITTEN&&m.state()!=PATCH_SPLIT_BLOCKED&&m.state()!=PATCH_SPLIT_PUBLISHED_VERIFIED&&m.state()!=PATCH_SPLIT_PUBLISHED_UNVERIFIED))return false;
        total+=m.bytes();if(total>384*1024)return false;
    }
    return true;
}
QString splitPublicationSummary(const gitdock::v1::PatchSplitPublication &p){
    using namespace gitdock::v1;QStringList verified,unknown;
    for(const auto &m:p.members()){if(m.state()==PATCH_SPLIT_PUBLISHED_VERIFIED)verified<<qs(m.file_name());else if(m.state()==PATCH_SPLIT_PUBLISHED_UNVERIFIED)unknown<<qs(m.file_name());}
    auto text=QObject::tr("已核验完成 %1 项：%2。").arg(verified.size()).arg(verified.isEmpty()?QObject::tr("无"):verified.join(", "));
    if(!unknown.isEmpty())text+=QObject::tr("\n已公布但未核验：%1；勿重试覆盖。").arg(unknown.join(", "));
    if(!p.source_rechecked())text+=QObject::tr("\n源上下文未完成最终复核；仅报告实际文件回执。");
    return text;
}
}
