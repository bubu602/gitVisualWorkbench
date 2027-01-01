#pragma once
// GD214-C archive selection authority. Metadata only before consent; a
// bounded canonical manifest digest after consent, never expose content.
#include "PatchSelectedInput.h"
#include <QCryptographicHash>
#include <QByteArrayView>
#include <algorithm>

namespace BackupSelectedInput {
inline constexpr qsizetype archiveLimit=300*1024*1024;
inline constexpr quint32 manifestLimit=4*1024*1024;
struct Selection {
    QString canonical;QByteArray parentIdentity,fileIdentity,manifestDigest;
    bool samePhysical(const Selection &o)const{return canonical==o.canonical&&parentIdentity==o.parentIdentity&&fileIdentity==o.fileIdentity;}
    bool operator==(const Selection &o)const{return samePhysical(o)&&manifestDigest==o.manifestDigest;}
};
template<typename ReadExact> std::optional<QByteArray> digestManifest(ReadExact read){
    QByteArray header(9,'\0');
    if(!read(header.data(),header.size())||header.left(5)!=QByteArray("GDBA\x01",5))return {};
    quint32 length=0;for(int i=5;i<9;++i)length=(length<<8)|static_cast<unsigned char>(header.at(i));
    if(!length||length>manifestLimit)return {};
    QCryptographicHash hash(QCryptographicHash::Sha256);char buffer[32768];
    while(length){const auto chunk=std::min<quint32>(length,sizeof(buffer));if(!read(buffer,chunk))return {};
        hash.addData(QByteArrayView(buffer,chunk));length-=chunk;}
    return hash.result();
}
#if defined(Q_OS_WIN)
inline std::optional<Selection> native(const QString &canonical,bool manifest,const Selection *expected){
    using namespace PatchSelectedInput;
    if(!localDrive(canonical))return {};
    Handles handles;const auto parts=canonical.mid(3).split('/');if(parts.isEmpty())return {};
    QString path=canonical.left(3);QByteArray parentIdentity;
    for(int i=0;i<parts.size();++i){
        if(parts[i].isEmpty()||parts[i]=="."||parts[i]=="..")return {};
        const auto h=openHandle(path,FILE_READ_ATTRIBUTES,FILE_SHARE_READ|FILE_SHARE_WRITE,FILE_FLAG_BACKUP_SEMANTICS|FILE_FLAG_OPEN_REPARSE_POINT);
        if(h==INVALID_HANDLE_VALUE)return {};handles.retain(h);if(!appendDirectoryIdentity(h,parentIdentity))return {};
        if(i+1<parts.size())path=QDir(path).filePath(parts[i]);
    }
    const ReadPolicy policy{archiveLimit,false};const auto flags=FILE_FLAG_OPEN_REPARSE_POINT|FILE_FLAG_SEQUENTIAL_SCAN;
    const auto access=manifest?GENERIC_READ:FILE_READ_ATTRIBUTES;
    const auto h=openHandle(canonical,access,FILE_SHARE_READ,flags);if(h==INVALID_HANDLE_VALUE)return {};handles.retain(h);
    const auto before=identity(h,policy);if(before.isEmpty()||(expected&&(expected->canonical!=canonical||expected->parentIdentity!=parentIdentity||expected->fileIdentity!=before)))return {};QByteArray digest;
    if(manifest){auto result=digestManifest([&](char *buffer,qsizetype size){
        while(size){DWORD got=0;if(!ReadFile(h,buffer,DWORD(size),&got,nullptr)||!got||got>DWORD(size))return false;buffer+=got;size-=got;}return true;});
        if(!result)return {};digest=*result;}
    if(identity(h,policy)!=before)return {};
    const auto again=openHandle(canonical,FILE_READ_ATTRIBUTES,FILE_SHARE_READ,flags);if(again==INVALID_HANDLE_VALUE)return {};handles.retain(again);
    if(identity(again,policy)!=before)return {};
    return Selection{canonical,parentIdentity,before,digest};
}
#elif defined(Q_OS_UNIX)
inline std::optional<Selection> native(const QString &canonical,bool manifest,const Selection *expected){
    using namespace PatchSelectedInput;
    if(!localDrive(canonical))return {};
    Handles handles;const auto parts=canonical.mid(1).split('/');if(parts.isEmpty())return {};
    const int dirFlags=O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC;
    int parent=::open("/",dirFlags);if(parent<0)return {};handles.retain(parent);QByteArray parentIdentity;
    for(int i=0;i<parts.size();++i){
        if(parts[i].isEmpty()||parts[i]=="."||parts[i]==".."||!appendDirectoryIdentity(parent,parentIdentity))return {};
        if(i+1==parts.size())break;const auto component=QFile::encodeName(parts[i]);if(component.contains('\0')||component.contains('/'))return {};
        parent=::openat(parent,component.constData(),dirFlags);if(parent<0)return {};handles.retain(parent);
    }
    const auto leaf=QFile::encodeName(parts.last());if(leaf.contains('\0')||leaf.contains('/'))return {};
    const int flags=O_RDONLY|O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC;
    const int fd=::openat(parent,leaf.constData(),flags);if(fd<0)return {};handles.retain(fd);
    const ReadPolicy policy{archiveLimit,false};const auto before=identity(fd,policy);if(before.isEmpty()||(expected&&(expected->canonical!=canonical||expected->parentIdentity!=parentIdentity||expected->fileIdentity!=before)))return {};QByteArray digest;
    if(manifest){auto result=digestManifest([&](char *buffer,qsizetype size){
        while(size){const auto got=::read(fd,buffer,size_t(size));if(got<0&&errno==EINTR)continue;if(got<=0||got>size)return false;buffer+=got;size-=got;}return true;});
        if(!result)return {};digest=*result;}
    if(identity(fd,policy)!=before)return {};
    const int again=::openat(parent,leaf.constData(),flags);if(again<0)return {};handles.retain(again);
    if(identity(again,policy)!=before)return {};
    return Selection{canonical,parentIdentity,before,digest};
}
#else
inline std::optional<Selection> native(const QString &,bool,const Selection *){return {};}
#endif
// A candidate is the canonical absolute path shown in the specific consent.
// Reject raw dot components, aliases/reparse leaves, non-files and nonlocal
// routes. Independently re-open the complete physical path, not just leaf.
inline std::optional<Selection> observe(const QString &canonical,bool manifest,const Selection *expected=nullptr){
    if(!PatchSelectedInput::localDrive(canonical)||canonical.contains(QChar(u'\0'))||canonical.size()>8192||QDir::cleanPath(canonical)!=canonical)return {};
    for(const auto &part:canonical.split('/'))if(part=="."||part=="..")return {};
    const QFileInfo first(canonical);
    if(!first.isFile()||first.isSymLink()||first.suffix()!="gda"||first.canonicalFilePath()!=canonical)return {};
    const auto a=native(canonical,manifest,expected);if(!a)return {};
    const auto b=native(canonical,manifest,&*a);if(!b||!(*a==*b))return {};
    const QFileInfo after(canonical);if(!after.isFile()||after.isSymLink()||after.canonicalFilePath()!=canonical)return {};
    return a;
}
}
