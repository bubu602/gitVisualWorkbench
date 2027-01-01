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
#  include <dirent.h>
#  include <sys/stat.h>
#  include <unistd.h>
#endif

namespace PatchSelectedInput {
inline constexpr qsizetype limit=384*1024;
// The ordinary patch readers keep their nonempty 384 KiB default. Quilt
// explicitly selects a smaller bound and may observe a truly empty patch.
struct ReadPolicy {qsizetype maxBytes=limit;bool allowEmpty=false;QString rootPath;QByteArray rootIdentity;};
struct Snapshot {QString canonical;QByteArray identity;QByteArray bytes;};
struct DirectorySnapshot {QString canonical;QByteArray identity;};
struct DirectoryContents {DirectorySnapshot directory;bool empty=false;};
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
inline bool directoryRoute(const QString &path){
    // A fixed drive's root is a valid directory route; ordinary file reads
    // still require a leaf and keep their original localDrive guard.
    return path.size()==3&&path.endsWith('/')?localDrive(path+QStringLiteral("gitdock")):localDrive(path);
}
inline bool appendDirectoryIdentity(HANDLE h,QByteArray &chain){
    BY_HANDLE_FILE_INFORMATION info{};struct FileId{ULONGLONG volume;unsigned char id[16];}id{};
    if(GetFileType(h)!=FILE_TYPE_DISK||!GetFileInformationByHandle(h,&info)||!(info.dwFileAttributes&FILE_ATTRIBUTE_DIRECTORY)||
        (info.dwFileAttributes&FILE_ATTRIBUTE_REPARSE_POINT)||!GetFileInformationByHandleEx(h,static_cast<FILE_INFO_BY_HANDLE_CLASS>(18),&id,sizeof(id))||!id.volume)return false;
    const QByteArray raw(reinterpret_cast<const char*>(id.id),16);if(raw==QByteArray(16,'\0'))return false;
    chain+=raw.toHex()+':';number(chain,id.volume);number(chain,info.dwFileAttributes);return true;
}
inline QByteArray nativeDirectoryIdentity(const QString &canonical,bool *empty=nullptr,const QByteArray &expected={}){
    if(!directoryRoute(canonical))return {};Handles handles;QByteArray chain;
    const auto parts=canonical.mid(3).split('/',Qt::SkipEmptyParts);QString path=canonical.left(3);
    for(int i=0;i<=parts.size();++i){
        const auto h=openHandle(path,FILE_READ_ATTRIBUTES,FILE_SHARE_READ|FILE_SHARE_WRITE,FILE_FLAG_BACKUP_SEMANTICS|FILE_FLAG_OPEN_REPARSE_POINT);
        if(h==INVALID_HANDLE_VALUE)return {};handles.retain(h);
        if(!appendDirectoryIdentity(h,chain))return {};
        if(i==parts.size()){
            if(!expected.isEmpty()&&chain!=expected)return {};
            if(empty){
                // All physical ancestor handles remain held without delete
                // sharing. Observe only whether an entry exists, never open it.
                const auto wildcard=QDir::toNativeSeparators(QDir(path).filePath("*"));WIN32_FIND_DATAW entry{};
                const auto search=FindFirstFileW(reinterpret_cast<LPCWSTR>(wildcard.utf16()),&entry);
                if(search==INVALID_HANDLE_VALUE){if(GetLastError()!=ERROR_FILE_NOT_FOUND)return {};*empty=true;}
                else {
                    bool found=false,ok=true;
                    for(;;){const auto name=QString::fromWCharArray(entry.cFileName);if(name!="."&&name!=".."){found=true;break;}
                        if(!FindNextFileW(search,&entry)){ok=GetLastError()==ERROR_NO_MORE_FILES;break;}}
                    FindClose(search);if(!ok)return {};*empty=!found;
                }
            }
            break;
        }
        if(parts[i].isEmpty()||parts[i]=="."||parts[i]=="..")return {};
        path=QDir(path).filePath(parts[i]);
    }
    return chain;
}
inline QByteArray identity(HANDLE h,const ReadPolicy &policy){
    BY_HANDLE_FILE_INFORMATION i{};struct FileId{ULONGLONG volume;unsigned char id[16];}id{};
    if(GetFileType(h)!=FILE_TYPE_DISK||!GetFileInformationByHandle(h,&i)||
       !GetFileInformationByHandleEx(h,static_cast<FILE_INFO_BY_HANDLE_CLASS>(18),&id,sizeof(id))||
       (i.dwFileAttributes&(FILE_ATTRIBUTE_DIRECTORY|FILE_ATTRIBUTE_REPARSE_POINT))||i.nNumberOfLinks!=1||!id.volume)return {};
    const QByteArray raw(reinterpret_cast<const char*>(id.id),16);if(raw==QByteArray(16,'\0'))return {};
    const quint64 size=(quint64(i.nFileSizeHigh)<<32)|i.nFileSizeLow;if((!size&&!policy.allowEmpty)||size>quint64(policy.maxBytes))return {};
    QByteArray result=raw.toHex()+':';number(result,id.volume);number(result,size);number(result,i.dwFileAttributes);
    number(result,(quint64(i.ftCreationTime.dwHighDateTime)<<32)|i.ftCreationTime.dwLowDateTime);
    number(result,(quint64(i.ftLastWriteTime.dwHighDateTime)<<32)|i.ftLastWriteTime.dwLowDateTime);
    number(result,i.dwVolumeSerialNumber);number(result,(quint64(i.nFileIndexHigh)<<32)|i.nFileIndexLow);return result;
}
inline std::optional<Snapshot> native(const QString &canonical,const ReadPolicy &policy){
    if(!localDrive(canonical))return std::nullopt;Handles handles;
    const auto parts=canonical.mid(3).split('/');if(parts.isEmpty())return std::nullopt;
    QString parent=canonical.left(3);QByteArray rootChain;bool rootMatched=policy.rootPath.isEmpty();
    // Retain every no-reparse directory handle without delete sharing while
    // opening/reading/reopening its leaf. Reject device/namespace aliases.
    for(int n=0;n<parts.size();++n){
        const auto h=openHandle(parent,FILE_READ_ATTRIBUTES,FILE_SHARE_READ|FILE_SHARE_WRITE,FILE_FLAG_BACKUP_SEMANTICS|FILE_FLAG_OPEN_REPARSE_POINT);
        if(h==INVALID_HANDLE_VALUE)return std::nullopt;handles.retain(h);BY_HANDLE_FILE_INFORMATION i{};
        if(!GetFileInformationByHandle(h,&i)||!(i.dwFileAttributes&FILE_ATTRIBUTE_DIRECTORY)||(i.dwFileAttributes&FILE_ATTRIBUTE_REPARSE_POINT))return std::nullopt;
        // Verify the exact selected physical ancestor while its no-reparse
        // handle is held, before opening any selected file content.
        if(!rootMatched){if(!appendDirectoryIdentity(h,rootChain))return {};
            if(parent==policy.rootPath){if(rootChain!=policy.rootIdentity)return {};rootMatched=true;}}
        if(parts[n].isEmpty()||parts[n]=="."||parts[n]=="..")return std::nullopt;
        if(n+1<parts.size())parent=QDir(parent).filePath(parts[n]);
    }
    if(!rootMatched)return {};
    const auto flags=FILE_FLAG_OPEN_REPARSE_POINT|FILE_FLAG_SEQUENTIAL_SCAN;
    const auto h=openHandle(canonical,GENERIC_READ,FILE_SHARE_READ,flags);if(h==INVALID_HANDLE_VALUE)return std::nullopt;handles.retain(h);
    const auto before=identity(h,policy);if(before.isEmpty())return std::nullopt;QByteArray bytes;char buffer[32768];
    for(;;){DWORD got=0;if(!ReadFile(h,buffer,sizeof(buffer),&got,nullptr))return std::nullopt;if(!got)break;
        if(bytes.size()+qsizetype(got)>policy.maxBytes)return std::nullopt;bytes.append(buffer,qsizetype(got));}
    if((bytes.isEmpty()&&!policy.allowEmpty)||identity(h,policy)!=before)return std::nullopt;
    const auto again=openHandle(canonical,GENERIC_READ,FILE_SHARE_READ,flags);if(again==INVALID_HANDLE_VALUE)return std::nullopt;handles.retain(again);
    if(identity(again,policy)!=before)return std::nullopt;
    return Snapshot{canonical,before,std::move(bytes)};
}
#elif defined(Q_OS_UNIX)
struct Handles {std::vector<int> values;~Handles(){for(auto fd:values)::close(fd);}void retain(int fd){values.push_back(fd);}};
inline bool localDrive(const QString &path){return path.startsWith('/')&&!path.startsWith("//");}
inline bool directoryRoute(const QString &path){return localDrive(path);}
inline bool appendDirectoryIdentity(int fd,QByteArray &chain){
    struct stat info{};if(::fstat(fd,&info)!=0||!S_ISDIR(info.st_mode)||!info.st_ino)return false;
    number(chain,quint64(info.st_dev));number(chain,quint64(info.st_ino));number(chain,quint64(info.st_mode));return true;
}
inline QByteArray nativeDirectoryIdentity(const QString &canonical,bool *empty=nullptr,const QByteArray &expected={}){
    if(!directoryRoute(canonical))return {};Handles handles;QByteArray chain;
    const int flags=O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC;
    int fd=::open("/",flags);if(fd<0)return {};handles.retain(fd);
    const auto parts=canonical.mid(1).split('/',Qt::SkipEmptyParts);
    for(int i=0;i<=parts.size();++i){
        if(!appendDirectoryIdentity(fd,chain))return {};
        if(i==parts.size()){
            if(!expected.isEmpty()&&chain!=expected)return {};
            if(empty){
                // Enumerate the same held physical directory, not a re-opened
                // pathname. Stop at the first entry; no names escape the UI.
                const int duplicate=::fcntl(fd,F_DUPFD_CLOEXEC,0);if(duplicate<0)return {};
                DIR *entries=::fdopendir(duplicate);if(!entries){::close(duplicate);return {};}
                bool found=false,ok=true;
                for(;;){errno=0;const auto *entry=::readdir(entries);if(!entry){ok=errno==0;break;}
                    const QByteArray name(entry->d_name);if(name!="."&&name!=".."){found=true;break;}}
                if(::closedir(entries)!=0||!ok)return {};*empty=!found;
            }
            break;
        }
        if(parts[i].isEmpty()||parts[i]=="."||parts[i]=="..")return {};
        const auto part=QFile::encodeName(parts[i]);if(part.contains('\0')||part.contains('/'))return {};
        fd=::openat(fd,part.constData(),flags);if(fd<0)return {};handles.retain(fd);
    }
    return chain;
}
inline QByteArray identity(int fd,const ReadPolicy &policy){
    struct stat i{};if(::fstat(fd,&i)!=0||!S_ISREG(i.st_mode)||i.st_nlink!=1||i.st_size<0||(!i.st_size&&!policy.allowEmpty)||i.st_size>policy.maxBytes||!i.st_ino)return {};
    QByteArray value;number(value,quint64(i.st_dev));number(value,quint64(i.st_ino));number(value,quint64(i.st_size));number(value,quint64(i.st_mode));
#if defined(Q_OS_MACOS)
    number(value,quint64(i.st_mtimespec.tv_sec));number(value,quint64(i.st_mtimespec.tv_nsec));number(value,quint64(i.st_ctimespec.tv_sec));number(value,quint64(i.st_ctimespec.tv_nsec));
#else
    number(value,quint64(i.st_mtim.tv_sec));number(value,quint64(i.st_mtim.tv_nsec));number(value,quint64(i.st_ctim.tv_sec));number(value,quint64(i.st_ctim.tv_nsec));
#endif
    return value;
}
inline std::optional<Snapshot> native(const QString &canonical,const ReadPolicy &policy){
    if(!localDrive(canonical))return std::nullopt;Handles handles;const auto parts=canonical.mid(1).split('/');if(parts.isEmpty())return std::nullopt;
    const int directoryFlags=O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC;
    int parent=::open("/",directoryFlags);if(parent<0)return std::nullopt;handles.retain(parent);
    QString parentPath=QStringLiteral("/");QByteArray rootChain;bool rootMatched=policy.rootPath.isEmpty();
    // Open the canonical absolute path component-by-component without
    // following symlinks, and retain the exact parent for the independent
    // leaf reopen. The path is compared again after the read.
    for(int n=0;n<parts.size();++n){
        if(!rootMatched){if(!appendDirectoryIdentity(parent,rootChain))return {};
            if(parentPath==policy.rootPath){if(rootChain!=policy.rootIdentity)return {};rootMatched=true;}}
        if(parts[n].isEmpty()||parts[n]=="."||parts[n]=="..")return std::nullopt;
        if(n+1==parts.size())break;const auto part=QFile::encodeName(parts[n]);
        if(part.contains('\0')||part.contains('/'))return std::nullopt;
        parent=::openat(parent,part.constData(),directoryFlags);if(parent<0)return std::nullopt;handles.retain(parent);
        if(!rootMatched)parentPath=QDir(parentPath).filePath(parts[n]);
    }
    if(!rootMatched)return {};
    const auto leaf=QFile::encodeName(parts.last());if(leaf.contains('\0')||leaf.contains('/'))return std::nullopt;
    const int flags=O_RDONLY|O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC;
    const int fd=::openat(parent,leaf.constData(),flags);if(fd<0)return std::nullopt;handles.retain(fd);
    const auto before=identity(fd,policy);if(before.isEmpty())return std::nullopt;QByteArray bytes;char buffer[32768];
    for(;;){const auto got=::read(fd,buffer,sizeof(buffer));if(got<0){if(errno==EINTR)continue;return std::nullopt;}if(!got)break;
        if(bytes.size()+qsizetype(got)>policy.maxBytes)return std::nullopt;bytes.append(buffer,qsizetype(got));}
    if((bytes.isEmpty()&&!policy.allowEmpty)||identity(fd,policy)!=before)return std::nullopt;
    const int again=::openat(parent,leaf.constData(),flags);if(again<0)return std::nullopt;handles.retain(again);
    if(identity(again,policy)!=before)return std::nullopt;
    return Snapshot{canonical,before,std::move(bytes)};
}
#else
inline bool localDrive(const QString &){return false;}
inline bool directoryRoute(const QString &){return false;}
inline QByteArray nativeDirectoryIdentity(const QString &,bool * =nullptr,const QByteArray & ={}){return {};}
inline std::optional<Snapshot> native(const QString &,const ReadPolicy &){return std::nullopt;}
#endif

inline std::optional<DirectorySnapshot> readDirectory(const QString &selected){
    const auto nativePath=QDir::fromNativeSeparators(selected);
    if(!directoryRoute(nativePath)||nativePath.contains(QChar(u'\0')))return {};
    // Reject dot components before lexical normalization: link/.. is not
    // interchangeable with the originally selected physical directory.
    for(const auto &part:nativePath.split('/'))if(part=="."||part=="..")return {};
    const auto path=QDir::cleanPath(nativePath);if(!directoryRoute(path))return {};
    const QFileInfo before(path);if(!before.isDir()||before.isSymLink()||before.canonicalFilePath()!=path)return {};
    const auto identity=nativeDirectoryIdentity(path);if(identity.isEmpty())return {};
    const QFileInfo after(path);if(!after.isDir()||after.isSymLink()||after.canonicalFilePath()!=path||nativeDirectoryIdentity(path)!=identity)return {};
    return DirectorySnapshot{path,identity};
}
inline std::optional<DirectoryContents> readDirectoryContents(const QString &selected,const QByteArray &expected={}){
    const auto directory=readDirectory(selected);if(!directory||(!expected.isEmpty()&&directory->identity!=expected))return {};
    bool first=false,second=false;
    if(nativeDirectoryIdentity(directory->canonical,&first,directory->identity)!=directory->identity||
       nativeDirectoryIdentity(directory->canonical,&second,directory->identity)!=directory->identity||first!=second)return {};
    const auto final=readDirectory(directory->canonical);if(!final||final->identity!=directory->identity)return {};
    return DirectoryContents{*directory,first};
}
inline std::optional<Snapshot> read(const QString &selected,const QString &expectedCanonical={},const ReadPolicy &policy={}){
    if(policy.maxBytes<=0||policy.maxBytes>limit||!localDrive(selected)||selected.contains(QChar(u'\0')))return std::nullopt;
    if(policy.rootPath.isEmpty()!=policy.rootIdentity.isEmpty())return {};
    if(!policy.rootPath.isEmpty()){
        const auto prefix=policy.rootPath.endsWith('/')?policy.rootPath:policy.rootPath+'/';
        if(!directoryRoute(policy.rootPath)||expectedCanonical.isEmpty()||selected!=expectedCanonical||!selected.startsWith(prefix))return {};
    }
    const QFileInfo before(selected);if(!before.isFile()||before.isSymLink())return std::nullopt;
    const auto canonical=before.canonicalFilePath();if(canonical.isEmpty()||(!expectedCanonical.isEmpty()&&canonical!=expectedCanonical))return std::nullopt;
    auto observed=native(canonical,policy);if(!observed)return std::nullopt;
    const QFileInfo after(selected);if(!after.isFile()||after.isSymLink()||after.canonicalFilePath()!=canonical||after.size()!=observed->bytes.size())return std::nullopt;
    // Independent canonical reopen also verifies that the held Unix parent
    // was not swapped out of the visible path after our first read.
    auto final=native(canonical,policy);if(!final||final->identity!=observed->identity||final->bytes!=observed->bytes)return std::nullopt;
    return observed;
}
}
