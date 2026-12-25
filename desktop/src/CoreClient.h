#pragma once
#include <QObject>
#include <QProcess>
#include <QByteArray>
#include <QTimer>
#include "gitdock.pb.h"

namespace pb = gitdock::v1;

// Core is an application sibling, communicating only over inherited pipes.
// No local network listener, no Git child is started by the desktop.
class CoreClient final : public QObject {
    Q_OBJECT
public:
    explicit CoreClient(QObject *parent = nullptr);
    ~CoreClient() override;
    void start();
    void closeSession();
    bool send(const pb::Request &request);
    bool ready() const;
signals:
    void online();
    void offline(const QString &reason);
    void response(const pb::Response &response);
private:
    void readOutput();
    void protocolError();
    QProcess process_;
    QByteArray input_;
    bool stopping_ = false;
    bool reported_ = false;
    static constexpr quint32 MaxFrame = 1024 * 1024;
};
