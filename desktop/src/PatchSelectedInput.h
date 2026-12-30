#pragma once
// GD085 selected patch input is a local, read-only UI observation.  No path
// leaves the UI or grants an application/checkout capability.
#include <QByteArray>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QString>
#include <QStringList>
#include <optional>
#include <vector>
#include <utility>
#if defined(Q_OS_WIN)
#  ifndef NOMINMAX
#    define NOMINMAX
#  endif
#  include <windows.h>
#elif defined(Q_OS_UNIX)
#  include <cerrno>
#  include <fcntl.h>
#  include <sys/stat.h>
#  include <unistd.h>
#endif

namespace PatchSelectedInput {
inline constexpr qsizetype limit=384*1024;
struct Snapshot {QString canonical;QByteArray identity;QByteArray bytes;};
inline void number(QByteArray &value,quint64 n){value+=QByteArray::number(n);value+=':';}

#if defined(Q_OS_WIN)
struct Handles {std::vector<HANDLE> values;~Handles(){for(auto h:values)CloseHandle(h);}void retain(HANDLE h){values.push_back(h);}};
inline HANDLE openHandle(const QString &path,DWORD access,DWORD sharing,DWORD flags){
    return CreateFileW(reinterpret_cast<LPCWSTR>(QDir::toNativeSeparators(path).utf16()),access,sharing,nullptr,OPEN_EXISTING,flags,nullptr);
}
inline bool localDrive(const QString &path){
    // Refuse UNC, alternate namespace and mapped/remote drives before stat.
    const auto p=QDir::fromNativeSeparators(path);
    return p.size()>3&&((p.at(0).unicode()>='A'&&p.at(0).unicode()<='Z')||(p.at(0).unicode()>='a'&&p.at(0).unicode()<='z'))&&p.mid(1,2)==":/"&&
        !p.mid(2).contains(':')&&GetDriveTypeW(reinterpret_cast<LPCWSTR>(QDir::toNativeSeparators(p.left(3)).utf16()))==DRIVE_FIXED;
}
inline QByteArray identity(HANDLE h){
    BY_HANDLE_FILE_INFORMATION i{};struct FileId{ULONGLONG volume;unsigned char id[16];}id{};
    if(GetFileType(h)!=FILE_TYPE_DISK||!GetFileInformationByHandle(h,&i)||
       !GetFileInformationByHandleEx(h,static_cast<FILE_INFO_BY_HANDLE_CLASS>(18),&id,sizeof(id))||
       (i.dwFileAttributes&(FILE_ATTRIBUTE_DIRECTORY|FILE_ATTRIBUTE_REPARSE_POINT))||i.nNumberOfLinks!=1||!id.volume)return {};
    const QByteArray raw(reinterpret_cast<const char*>(id.id),16);if(raw==QByteArray(16,'\0'))return {};
    const quint64 size=(quint64(i.nFileSizeHigh)<<32)|i.nFileSizeLow;if(!size||size>quint64(limit))return {};
    QByteArray result=raw.toHex()+':';number(result,id.volume);number(result,size);number(result,i.dwFileAttributes);
    number(result,(quint64(i.ftCreationTime.dwHighDateTime)<<32)|i.ftCreationTime.dwLowDateTime);
    number(result,(quint64(i.ftLastWriteTime.dwHighDateTime)<<32)|i.ftLastWriteTime.dwLowDateTime);
    number(result,i.dwVolumeSerialNumber);number(result,(quint64(i.nFileIndexHigh)<<32)|i.nFileIndexLow);return result;
}
inline std::optional<Snapshot> native(const QString &canonical){
    if(!localDrive(canonical))return std::nullopt;Handles handles;
    const auto parts=canonical.mid(3).split('/');if(parts.isEmpty())return std::nullopt;
    QString parent=canonical.left(3);
    // Retain every no-reparse directory handle without delete sharing while
    // opening/reading/reopening its leaf. Reject device/namespace aliases.
    for(int n=0;n<parts.size();++n){
        const auto h=openHandle(parent,FILE_READ_ATTRIBUTES,FILE_SHARE_READ|FILE_SHARE_WRITE,FILE_FLAG_BACKUP_SEMANTICS|FILE_FLAG_OPEN_REPARSE_POINT);
        if(h==INVALID_HANDLE_VALUE)return std::nullopt;handles.retain(h);BY_HANDLE_FILE_INFORMATION i{};
        if(!GetFileInformationByHandle(h,&i)||!(i.dwFileAttributes&FILE_ATTRIBUTE_DIRECTORY)||(i.dwFileAttributes&FILE_ATTRIBUTE_REPARSE_POINT))return std::nullopt;
        if(parts[n].isEmpty()||parts[n]=="."||parts[n]=="..")return std::nullopt;
        if(n+1<parts.size())parent=QDir(parent).filePath(parts[n]);
    }
    const auto flags=FILE_FLAG_OPEN_REPARSE_POINT|FILE_FLAG_SEQUENTIAL_SCAN;
    const auto h=openHandle(canonical,GENERIC_READ,FILE_SHARE_READ,flags);if(h==INVALID_HANDLE_VALUE)return std::nullopt;handles.retain(h);
    const auto before=identity(h);if(before.isEmpty())return std::nullopt;QByteArray bytes;char buffer[32768];
    for(;;){DWORD got=0;if(!ReadFile(h,buffer,sizeof(buffer),&got,nullptr))return std::nullopt;if(!got)break;
        if(bytes.size()+qsizetype(got)>limit)return std::nullopt;bytes.append(buffer,qsizetype(got));}
    if(bytes.isEmpty()||identity(h)!=before)return std::nullopt;
    const auto again=openHandle(canonical,GENERIC_READ,FILE_SHARE_READ,flags);if(again==INVALID_HANDLE_VALUE)return std::nullopt;handles.retain(again);
    if(identity(again)!=before)return std::nullopt;
    return Snapshot{canonical,before,std::move(bytes)};
}
#elif defined(Q_OS_UNIX)
struct Handles {std::vector<int> values;~Handles(){for(auto fd:values)::close(fd);}void retain(int fd){values.push_back(fd);}};
inline bool localDrive(const QString &path){return path.startsWith('/')&&!path.startsWith("//");}
inline QByteArray identity(int fd){
    struct stat i{};if(::fstat(fd,&i)!=0||!S_ISREG(i.st_mode)||i.st_nlink!=1||i.st_size<=0||i.st_size>limit||!i.st_ino)return {};
    QByteArray value;number(value,quint64(i.st_dev));number(value,quint64(i.st_ino));number(value,quint64(i.st_size));number(value,quint64(i.st_mode));
#if defined(Q_OS_MACOS)
    number(value,quint64(i.st_mtimespec.tv_sec));number(value,quint64(i.st_mtimespec.tv_nsec));number(value,quint64(i.st_ctimespec.tv_sec));number(value,quint64(i.st_ctimespec.tv_nsec));
#else
    number(value,quint64(i.st_mtim.tv_sec));number(value,quint64(i.st_mtim.tv_nsec));number(value,quint64(i.st_ctim.tv_sec));number(value,quint64(i.st_ctim.tv_nsec));
#endif
    return value;
}
inline std::optional<Snapshot> native(const QString &canonical){
    if(!localDrive(canonical))return std::nullopt;Handles handles;const auto parts=canonical.mid(1).split('/');if(parts.isEmpty())return std::nullopt;
    const int directoryFlags=O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC;
    int parent=::open("/",directoryFlags);if(parent<0)return std::nullopt;handles.retain(parent);
    // Open the canonical absolute path component-by-component without
    // following symlinks, and retain the exact parent for the independent
    // leaf reopen. The path is compared again after the read.
    for(int n=0;n<parts.size();++n){
        if(parts[n].isEmpty()||parts[n]=="."||parts[n]=="..")return std::nullopt;
        if(n+1==parts.size())break;const auto part=QFile::encodeName(parts[n]);
        if(part.contains('\0')||part.contains('/'))return std::nullopt;
        parent=::openat(parent,part.constData(),directoryFlags);if(parent<0)return std::nullopt;handles.retain(parent);
    }
    const auto leaf=QFile::encodeName(parts.last());if(leaf.contains('\0')||leaf.contains('/'))return std::nullopt;
    const int flags=O_RDONLY|O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC;
    const int fd=::openat(parent,leaf.constData(),flags);if(fd<0)return std::nullopt;handles.retain(fd);
    const auto before=identity(fd);if(before.isEmpty())return std::nullopt;QByteArray bytes;char buffer[32768];
    for(;;){const auto got=::read(fd,buffer,sizeof(buffer));if(got<0){if(errno==EINTR)continue;return std::nullopt;}if(!got)break;
        if(bytes.size()+qsizetype(got)>limit)return std::nullopt;bytes.append(buffer,qsizetype(got));}
    if(bytes.isEmpty()||identity(fd)!=before)return std::nullopt;
    const int again=::openat(parent,leaf.constData(),flags);if(again<0)return std::nullopt;handles.retain(again);
    if(identity(again)!=before)return std::nullopt;
    return Snapshot{canonical,before,std::move(bytes)};
}
#else
inline bool localDrive(const QString &){return false;}
inline std::optional<Snapshot> native(const QString &){return std::nullopt;}
#endif

inline std::optional<Snapshot> read(const QString &selected,const QString &expectedCanonical={}){
    if(!localDrive(selected)||selected.contains(QChar(u'\0')))return std::nullopt;
    const QFileInfo before(selected);if(!before.isFile()||before.isSymLink())return std::nullopt;
    const auto canonical=before.canonicalFilePath();if(canonical.isEmpty()||(!expectedCanonical.isEmpty()&&canonical!=expectedCanonical))return std::nullopt;
    auto observed=native(canonical);if(!observed)return std::nullopt;
    const QFileInfo after(selected);if(!after.isFile()||after.isSymLink()||after.canonicalFilePath()!=canonical||after.size()!=observed->bytes.size())return std::nullopt;
    // Independent canonical reopen also verifies that the held Unix parent
    // was not swapped out of the visible path after our first read.
    auto final=native(canonical);if(!final||final->identity!=observed->identity||final->bytes!=observed->bytes)return std::nullopt;
    return observed;
}
}
