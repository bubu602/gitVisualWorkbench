#pragma once
// GD223-B local-only one-shot handoff from an actual verified first commit.
// Repository IDs are paths, not physical authority. Bind both original
// directories and the exact loose main/HEAD bytes using the no-follow reader.
#include "CoreClient.h"
#include "PatchSelectedInput.h"
#include <QCryptographicHash>

namespace FirstCommitRemoteReview {
struct ConfigSeal {
    QByteArray identity,digest;
    quint64 rootDevice=0,rootInode=0,gitDevice=0,gitInode=0,configDevice=0,configInode=0;
    bool operator==(const ConfigSeal &other)const{return identity==other.identity&&digest==other.digest&&
        rootDevice==other.rootDevice&&rootInode==other.rootInode&&gitDevice==other.gitDevice&&gitInode==other.gitInode&&
        configDevice==other.configDevice&&configInode==other.configInode;}
};
struct Receipt {
    gitdock::v1::Repository source;
    QByteArray rootIdentity,gitIdentity;
    std::string verifiedCommit;
    static QString path(const std::string &value){return QString::fromUtf8(value.data(),qsizetype(value.size()));}
    bool physicalCurrent() const{
        const auto root=PatchSelectedInput::readDirectory(path(source.root()));
        const auto git=PatchSelectedInput::readDirectory(path(source.git_dir()));
        return root&&git&&root->canonical==path(source.root())&&git->canonical==path(source.git_dir())&&
            root->identity==rootIdentity&&git->identity==gitIdentity;
    }
    bool matchesUnborn(const gitdock::v1::Repository &repo) const{
        return repo.SerializeAsString()==source.SerializeAsString()&&physicalCurrent();
    }
    bool headCurrent(const std::string &oid) const{
        const auto width=source.object_format()=="sha256"?64u:40u;
        if(oid.size()!=width||oid.find_first_not_of("0123456789abcdef")!=std::string::npos||
           oid.find_first_not_of('0')==std::string::npos||!physicalCurrent())return false;
        const auto meta=path(source.git_dir()),headPath=QDir(meta).filePath("HEAD"),refPath=QDir(meta).filePath("refs/heads/main");
        const PatchSelectedInput::ReadPolicy policy{256,false,meta,gitIdentity};
        const auto head=PatchSelectedInput::read(headPath,headPath,policy),ref=PatchSelectedInput::read(refPath,refPath,policy);
        if(!head||!ref||head->bytes!="ref: refs/heads/main\n"||ref->bytes!=QByteArray::fromStdString(oid)+"\n"||!physicalCurrent())return false;
        const auto againHead=PatchSelectedInput::read(headPath,headPath,policy),againRef=PatchSelectedInput::read(refPath,refPath,policy);
        return againHead&&againRef&&againHead->identity==head->identity&&againRef->identity==ref->identity&&
            againHead->bytes==head->bytes&&againRef->bytes==ref->bytes&&physicalCurrent();
    }
    // Linux-only ordinary first commit. Convert the already held no-follow
    // native identity encoding, never a new untrusted stat/path.
    static bool numericIdentity(const QByteArray &bytes,bool directory,quint64 &dev,quint64 &ino){
#if defined(Q_OS_LINUX)
        const auto fields=bytes.split(':');if(fields.isEmpty()||!fields.last().isEmpty())return false;
        const auto count=fields.size()-1;if(directory?(count<3||count%3):(count!=8))return false;
        const auto start=directory?count-3:0;bool d=false,i=false;dev=fields[start].toULongLong(&d);ino=fields[start+1].toULongLong(&i);
        return d&&i&&ino&&QByteArray::number(dev)==fields[start]&&QByteArray::number(ino)==fields[start+1];
#else
        Q_UNUSED(bytes);Q_UNUSED(directory);Q_UNUSED(dev);Q_UNUSED(ino);return false;
#endif
    }
    std::optional<ConfigSeal> configSeal() const{
        if(verifiedCommit.empty()||!headCurrent(verifiedCommit))return {};
        const auto meta=path(source.git_dir()),configPath=QDir(meta).filePath("config");
        const auto config=PatchSelectedInput::read(configPath,configPath,{64*1024,false,meta,gitIdentity});
        if(!config||!headCurrent(verifiedCommit))return {};
        ConfigSeal result;result.identity=config->identity;result.digest=QCryptographicHash::hash(config->bytes,QCryptographicHash::Sha256);
        if(!numericIdentity(rootIdentity,true,result.rootDevice,result.rootInode)||!numericIdentity(gitIdentity,true,result.gitDevice,result.gitInode)||
           !numericIdentity(result.identity,false,result.configDevice,result.configInode))return {};
        return result;
    }
    void bind(gitdock::v1::RemoteConfigQuery &query,const ConfigSeal &seal)const{
        auto *scope=query.mutable_first_commit();scope->set_expected_head_oid(verifiedCommit);scope->set_expected_config_sha256(seal.digest.toStdString());
        scope->set_root_device(seal.rootDevice);scope->set_root_inode(seal.rootInode);scope->set_git_device(seal.gitDevice);scope->set_git_inode(seal.gitInode);
        scope->set_config_device(seal.configDevice);scope->set_config_inode(seal.configInode);
    }
    bool matchesBorn(const gitdock::v1::Repository &repo) const{
        return !verifiedCommit.empty()&&repo.repo_id()==source.repo_id()&&repo.tree_id()==source.tree_id()&&
            repo.root()==source.root()&&repo.git_dir()==source.git_dir()&&repo.common_dir()==source.common_dir()&&
            repo.object_format()==source.object_format()&&repo.head_ref()==source.head_ref()&&repo.head_oid()==verifiedCommit&&
            !repo.bare()&&!repo.shallow()&&repo.sequence().empty()&&headCurrent(verifiedCommit);
    }
};
struct BoundConfig {Receipt receipt;ConfigSeal config;};
inline std::optional<Receipt> capture(const gitdock::v1::Repository &repo){
#if !defined(Q_OS_LINUX)
    Q_UNUSED(repo);return {};
#else
    if(repo.bare()||repo.shallow()||!repo.sequence().empty()||!repo.head_oid().empty()||repo.head_ref()!="refs/heads/main"||
       repo.branches_size()!=0||repo.branches_truncated()||repo.root().empty()||repo.repo_id().empty()||repo.tree_id().empty()||
       repo.git_dir()!=repo.common_dir()||(repo.object_format()!="sha1"&&repo.object_format()!="sha256")||
       Receipt::path(repo.git_dir())!=QDir(Receipt::path(repo.root())).filePath(".git"))return {};
    const auto root=PatchSelectedInput::readDirectory(Receipt::path(repo.root())),git=PatchSelectedInput::readDirectory(Receipt::path(repo.git_dir()));
    if(!root||!git||root->canonical!=Receipt::path(repo.root())||git->canonical!=Receipt::path(repo.git_dir()))return {};
    Receipt result{repo,root->identity,git->identity,{}};
    if(!result.physicalCurrent())return {};
    return result;
#endif
}
}
