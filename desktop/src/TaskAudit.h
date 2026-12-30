#pragma once
#include "gitdock.pb.h"
#include <QString>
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
    TaskAudit();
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
    void showDialog(QWidget *parent,const std::function<void()> &recheck);
    static QString actionName(int);
    static QString stateName(int);
    static QString redacted(const Record &);
private:
    QVector<Record> current_;
    QHash<quint64,QString> pending_;
    quint64 openRequest_=0,openGeneration_=0;
    qint64 openStarted_=0;
    QString repository_,tree_;
    std::string treeId_;
    bool storageError_=false;
    void add(Record);
    void persist(const Record &);
    Record *find(quint64);
    static QString scope(const std::string &);
};
