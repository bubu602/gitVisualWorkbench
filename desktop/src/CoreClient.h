#pragma once
#include <QObject>
#include <QProcess>
#include <QByteArray>
#include <QTimer>
#include "gitdock.pb.h"
#include "TaskAudit.h"


// Core is an application sibling, communicating only over inherited pipes.
// No local network listener, no Git child is started by the desktop.
class CoreClient final : public QObject {
    Q_OBJECT
public:
    explicit CoreClient(QObject *parent = nullptr);
    ~CoreClient() override;
    void start();
    void closeSession();
    bool send(const gitdock::v1::Request &request);
    bool ready() const;
    TaskAudit &taskAudit(){return audit_;}
signals:
    void online();
    void offline(const QString &reason);
    void response(const gitdock::v1::Response &response);
private:
    // Test harness may sever only its disposable actual core pipe to
    // reproduce an unreceived result; no runtime fault or production API.
    friend class WorkspaceFlowTest;
    void readOutput();
    void protocolError();
    QProcess process_;
    TaskAudit audit_;
    QByteArray input_;
    bool stopping_ = false;
    bool reported_ = false;
    bool closing_ = false;
    quint64 session_ = 0;
    static constexpr quint32 MaxFrame = 1024 * 1024;
};
