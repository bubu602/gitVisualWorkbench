#pragma once
// GD058 selected directory entry observation only. Never opens file data,
// never creates or removes an entry, and never grants publication authority.
#include "PatchSelectedInput.h"
#include <QRegularExpression>

namespace BundleDestinationObservation {
enum class State { Invalid, Unknown, Present, NotObserved };
inline bool safeName(const QString &name){
    return QRegularExpression(QStringLiteral("^[A-Za-z0-9_-][A-Za-z0-9_.-]{0,99}$")).match(name).hasMatch()&&
        !name.contains(QStringLiteral(".."))&&name.endsWith(QStringLiteral(".bundle"),Qt::CaseInsensitive)&&
        !QRegularExpression(QStringLiteral("^(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:[.]|$)"),QRegularExpression::CaseInsensitiveOption).match(name).hasMatch();
}
#if defined(Q_OS_WIN)
inline State native(const PatchSelectedInput::DirectorySnapshot &root,const QString &name){
    using namespace PatchSelectedInput;
    if(!safeName(name))return State::Invalid;
    if(!directoryRoute(root.canonical)||root.identity.isEmpty())return State::Unknown;
    Handles handles;QByteArray chain;const auto parts=root.canonical.mid(3).split('/',Qt::SkipEmptyParts);QString path=root.canonical.left(3);
    for(int i=0;i<=parts.size();++i){
        const auto h=openHandle(path,FILE_READ_ATTRIBUTES,FILE_SHARE_READ|FILE_SHARE_WRITE,FILE_FLAG_BACKUP_SEMANTICS|FILE_FLAG_OPEN_REPARSE_POINT);
        if(h==INVALID_HANDLE_VALUE)return State::Unknown;handles.retain(h);
        if(!appendDirectoryIdentity(h,chain))return State::Unknown;
        if(i==parts.size())break;
        if(parts[i].isEmpty()||parts[i]=="."||parts[i]=="..")return State::Unknown;
        path=QDir(path).filePath(parts[i]);
    }
    if(path!=root.canonical||chain!=root.identity)return State::Unknown;
    // Only metadata access on a no-reparse leaf. Ancestors are held with
    // no delete sharing; a reparse leaf counts as a collision too.
    const auto leafPath=QDir::toNativeSeparators(QDir(path).filePath(name));
    const auto leaf=CreateFileW(reinterpret_cast<LPCWSTR>(leafPath.utf16()),FILE_READ_ATTRIBUTES,FILE_SHARE_READ|FILE_SHARE_WRITE|FILE_SHARE_DELETE,
        nullptr,OPEN_EXISTING,FILE_FLAG_BACKUP_SEMANTICS|FILE_FLAG_OPEN_REPARSE_POINT,nullptr);
    if(leaf==INVALID_HANDLE_VALUE){const auto error=GetLastError();return error==ERROR_FILE_NOT_FOUND?State::NotObserved:State::Unknown;}
    handles.retain(leaf);BY_HANDLE_FILE_INFORMATION info{};
    return GetFileType(leaf)==FILE_TYPE_DISK&&GetFileInformationByHandle(leaf,&info)?State::Present:State::Unknown;
}
#elif defined(Q_OS_UNIX)
inline State native(const PatchSelectedInput::DirectorySnapshot &root,const QString &name){
    using namespace PatchSelectedInput;
    if(!safeName(name))return State::Invalid;
    if(!directoryRoute(root.canonical)||root.identity.isEmpty())return State::Unknown;
    Handles handles;QByteArray chain;const int flags=O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC;
    int fd=::open("/",flags);if(fd<0)return State::Unknown;handles.retain(fd);
    const auto parts=root.canonical.mid(1).split('/',Qt::SkipEmptyParts);
    for(int i=0;i<=parts.size();++i){
        if(!appendDirectoryIdentity(fd,chain))return State::Unknown;
        if(i==parts.size())break;
        if(parts[i].isEmpty()||parts[i]=="."||parts[i]=="..")return State::Unknown;
        const auto part=QFile::encodeName(parts[i]);if(part.contains('\0')||part.contains('/'))return State::Unknown;
        fd=::openat(fd,part.constData(),flags);if(fd<0)return State::Unknown;handles.retain(fd);
    }
    if(chain!=root.identity)return State::Unknown;
    const auto leaf=QFile::encodeName(name);if(leaf.contains('\0')||leaf.contains('/'))return State::Unknown;
    // fstatat on the exact held parent never follows leaf links and never
    // opens file data. An occupied link, directory, FIFO, etc. is a collision.
    struct stat info{};
    if(::fstatat(fd,leaf.constData(),&info,AT_SYMLINK_NOFOLLOW)==0)return State::Present;
    return errno==ENOENT?State::NotObserved:State::Unknown;
}
#else
inline State native(const PatchSelectedInput::DirectorySnapshot &,const QString &){return State::Unknown;}
#endif
inline State observe(const QString &selected,const QString &name){
    if(!safeName(name))return State::Invalid;
    const auto root=PatchSelectedInput::readDirectory(selected);if(!root)return State::Unknown;
    const auto first=native(*root,name);if(first==State::Unknown)return first;
    const auto after=PatchSelectedInput::readDirectory(selected);
    if(!after||after->canonical!=root->canonical||after->identity!=root->identity)return State::Unknown;
    // Changed occupancy or inaccessible path yields Unknown; no leaf identity/content continuity is asserted.
    if(native(*root,name)!=first)return State::Unknown;
    const auto finalRoot=PatchSelectedInput::readDirectory(selected);
    return finalRoot&&finalRoot->canonical==root->canonical&&finalRoot->identity==root->identity?first:State::Unknown;
}
}
