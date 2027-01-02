#pragma once
#include "gitdock.pb.h"
#include <QString>
#include <QStringList>
#include <QVector>
#include <QHash>
#include <functional>
class QWidget;

// Records only typed request/response metadata, never arguments, message
// payloads, Git output, credentials, paths or ref names. Durable retention is
// opt-in; ordinary sessions keep a bounded in-memory history.
class TaskAudit final {
public:
    enum State { Submitted=1, CancelRequested, Completed, Failed, Canceled, Unknown };
    struct Record {
        QString id,repository,tree;
        quint64 request=0,generation=0;
        int action=0,state=Submitted,error=0;
        qint64 started=0,finished=0;
    };
    struct OwnedRemoteRecord {
        QString workspace,plan,candidate,observed;
        qint64 task=0,sequence=0,started=0,checked=0;
        bool verified=false;
    };
    // Separate generated-owned navigation task scope. The read-only selector
    // is not a confirmation challenge and never creates a second audit task.
    struct OwnedNavRecord {
        gitdock::v1::OwnedNavProgressQuery selector;
        qint64 sequence=0;
        int recorded=0,observed=0;
        unsigned phase=0;
        bool retain=false;
    };
    TaskAudit();
    bool ownedNavSubmitted(const gitdock::v1::OwnedNavProgressQuery &,bool retain);
    bool ownedNavTerminal(const gitdock::v1::OwnedNavProgressQuery &,const gitdock::v1::OwnedNavStatus &);
    bool ownedNavObserved(const gitdock::v1::OwnedNavProgressQuery &,const gitdock::v1::OwnedNavProgress &);
    QVector<OwnedNavRecord> ownedNavRecords() const;
    // An explicitly confirmed generated-local transfer is unresolved until a
    // validated native status arrives; no raw outputs or replay credentials.
    void ownedRemoteSubmitted(const QString &workspace,const QString &plan,const QString &candidate);
    void ownedRemoteObserved(const gitdock::v1::OwnedRemoteStatus &);
    void ownedRemoteResultObserved(const gitdock::v1::OwnedRemoteResultObservation &);
    void ownedRemotePolicyObserved(const gitdock::v1::OwnedProtectedReviewObservation &);
    void invalidateOwnedInspection(const QString &workspace,const QString &plan);
    QVector<OwnedRemoteRecord> ownedRemoteRecords() const;
    // Exact existing generated task projection; never inserts an audit row or
    // performs a native request. The caller must separately guard page scope.
    bool ownedDiagnosticDetails(const OwnedRemoteRecord &,QStringList &facts) const;
    void showSelectedOwnedLog(QWidget *,const OwnedRemoteRecord &,const std::function<bool()> &currentScope);
    bool ownedRetentionEnabled() const;
    bool setOwnedRetention(bool);

    void startSession();
    void endSession();
    void submitted(const gitdock::v1::Request &);
    void responded(const gitdock::v1::Response &);
    QVector<Record> records() const;
    bool retentionEnabled() const;
    bool setRetention(bool);
    bool storageError() const {return storageError_;}
    QString currentRepository() const{return repository_;}
    QString currentTree() const{return tree_;}
    void showDialog(QWidget *parent,const std::function<void()> &recheck,
                    const std::function<void(const QString &,const QString &)> &ownedRecheck={},const Record *selectedTask=nullptr,const std::function<bool()> &currentScope={});
    // GD142–145: retained exact task records only. These views never submit IPC;
    // a separately chosen owned recovery route remains read-only.
    void showTransferDiagnostic(QWidget *parent,int kind,
                    const std::function<void(const QString &,const QString &)> &ownedRecheck={},
                    const std::function<void()> &authSettings={},const std::function<bool()> &currentScope={},const QString &selectedTaskId={});
    // Redacted read-only workbench projection; validates the original immutable
    // record against the current audit scope on each selected action.
    bool fetchScopeMatches(const std::string &treeId) const{return !treeId.empty()&&treeId==treeId_&&!tree_.isEmpty();}
    QVector<Record> fetchTaskRecords() const;
    bool authScopeMatches(const std::string &treeId)const{return fetchScopeMatches(treeId);}
    QVector<Record> authTaskRecords() const;
    bool authTaskDetails(const Record &,bool restricted,QString &detail,QVector<QStringList> &stages)const;
    bool fetchTaskDetails(const Record &,bool local,QString &detail,QStringList &facts) const;
    static QString actionName(int);
    static QString stateName(int);
    static QString redacted(const Record &);
private:
    QVector<Record> current_;
    QVector<OwnedRemoteRecord> ownedCurrent_;
    QVector<OwnedNavRecord> ownedNavCurrent_;
    bool retainOwnedNav(const OwnedNavRecord &);
    OwnedNavRecord *findOwnedNav(const gitdock::v1::OwnedNavProgressQuery &);
    // Session-only independently validated evidence for an existing task.
    // These are never stored in QSettings or treated as transport authority.
    struct OwnedDiagnosticEvidence {qint64 task=0,sequence=0,queried=0;int state=0;QString candidate,observed;bool privateRejected=false;quint32 remoteOnly=0,candidateOnly=0;};
    QHash<QString,OwnedDiagnosticEvidence> ownedDiagnostics_;
    void persistOwned(const OwnedRemoteRecord &);
    void showOwnedDialog(QWidget *,const std::function<void(const QString &,const QString &)> &,int component=0,const std::function<bool()> &currentScope={},const OwnedRemoteRecord *selectedRecord=nullptr);
    QHash<quint64,QString> pending_;
    // Fetch result bytes are bounded verified observation metadata, current
    // session only. Never retain the request, challenge, remote name or OIDs.
    struct FetchObservation { quint64 packBytes=0; quint32 added=0,removed=0,modified=0,unchanged=0; QString format; };
    QHash<QString,FetchObservation> verifiedFetchObservations_;
    QHash<quint64,QString> fetchSelectionDigest_;
    struct AuthObservation { int direction=0,exitCode=0; quint32 httpStatus=0,requests=0; QString transport,repository,tree; quint64 request=0,generation=0; };
    QHash<quint64,QString> authSelectionDigest_;
    QHash<QString,AuthObservation> authObservations_;
    void showAuthTransferDiagnostic(QWidget *,int,const std::function<void()> &,const std::function<bool()> &);
    // Exact echoed selection binding; memory only, never included in a Record.
    QHash<quint64,QString> sameTipQueryDigest_,conflictQueryDigest_;
    QHash<quint64,int> auditedUnbornPhase_; // exact phase only, never request contents
    quint64 openRequest_=0,openGeneration_=0;
    qint64 openStarted_=0;
    bool relatedOpen_=false;
    QString repository_,tree_;
    std::string treeId_;
    bool storageError_=false;
    void add(Record);
    void persist(const Record &);
    Record *find(quint64);
    static QString scope(const std::string &);
};
