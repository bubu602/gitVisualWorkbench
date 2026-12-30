#include "CoreClient.h"
#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QtEndian>

CoreClient::CoreClient(QObject *parent) : QObject(parent) {
    connect(&process_, &QProcess::started, this, &CoreClient::online);
    connect(&process_, &QProcess::readyReadStandardOutput, this, &CoreClient::readOutput);
    // Never render or retain raw core stderr (may contain sensitive data).
    connect(&process_, &QProcess::readyReadStandardError, this, [this] { process_.readAllStandardError(); });
    connect(&process_, &QProcess::errorOccurred, this, [this](QProcess::ProcessError) {
        audit_.endSession();
        if (!stopping_ && !reported_) {
            reported_ = true;
            emit offline(tr("核心进程不可用，请检查安装后重启核心。"));
        }
    });
    connect(&process_, qOverload<int, QProcess::ExitStatus>(&QProcess::finished), this,
        [this](int, QProcess::ExitStatus) {
            input_.clear();
            audit_.endSession();
            if (!stopping_ && !reported_) {
                reported_ = true;
                emit offline(tr("核心已退出；当前查询结果失效，必须重新打开仓库。"));
            }
        });
}
CoreClient::~CoreClient() {
    stopping_ = true;
    audit_.endSession();
    process_.closeWriteChannel();
    // Allow EOF cancellation, child reaping and private cache cleanup.
    // No original repository writes exist in P0.
    if (process_.state() != QProcess::NotRunning && !process_.waitForFinished(1500)) {
        process_.kill();
        process_.waitForFinished(500);
    }
}
void CoreClient::start() {
    if (process_.state() != QProcess::NotRunning) return;
    input_.clear();
    reported_ = false;
    closing_ = false;
    ++session_;
    audit_.startSession();
    const auto exe = QDir(QCoreApplication::applicationDirPath()).filePath(
#ifdef Q_OS_WIN
        QStringLiteral("gitdock-core.exe")
#else
        QStringLiteral("gitdock-core")
#endif
    );
    if (!QFileInfo(exe).isFile()) {
        reported_ = true;
        emit offline(tr("未找到安装目录中的 gitdock-core。"));
        return;
    }
    process_.setProgram(exe);
    process_.setArguments({});
    process_.setWorkingDirectory(QCoreApplication::applicationDirPath());
    process_.setProcessChannelMode(QProcess::SeparateChannels);
    process_.start();
}
void CoreClient::closeSession() {
    reported_ = true;
    audit_.endSession();
    input_.clear();
    if (!closing_ && process_.state() != QProcess::NotRunning) {
        closing_ = true;
        process_.closeWriteChannel();
        // Let the core cancel and reap its read-only Git query on pipe EOF.
        const auto session = session_;
        QTimer::singleShot(1500, this, [this, session] {
            if (session == session_ && closing_ && process_.state() != QProcess::NotRunning) process_.kill();
        });
    }
}
bool CoreClient::ready() const { return process_.state() == QProcess::Running && !reported_; }
bool CoreClient::send(const gitdock::v1::Request &request) {
    if (!ready() || request.ByteSizeLong() == 0 || request.ByteSizeLong() > MaxFrame ||
        process_.bytesToWrite() > MaxFrame) return false;
    const auto payload = request.SerializeAsString();
    QByteArray frame(4, '\0');
    qToBigEndian<quint32>(static_cast<quint32>(payload.size()), frame.data());
    frame.append(payload.data(), static_cast<qsizetype>(payload.size()));
    if (process_.write(frame) != frame.size()) { protocolError(); return false; }
    audit_.submitted(request);
    return true;
}
void CoreClient::protocolError() {
    const auto notify = !reported_;
    // Invalidate the session immediately, but allow EOF-driven cleanup before
    // force-killing the core. No malformed response is delivered to the UI.
    closeSession();
    if (notify) emit offline(tr("核心协议错误；已关闭本次会话。"));
}
void CoreClient::readOutput() {
    const auto bytes = process_.readAllStandardOutput();
    // At most two outstanding responses (one control reply and one query result).
    if (reported_) return;
    if (input_.size() + bytes.size() > 2 * (MaxFrame + 4)) {
        protocolError(); return;
    }
    input_.append(bytes);
    while (input_.size() >= 4) {
        const auto size = qFromBigEndian<quint32>(input_.constData());
        if (size == 0 || size > MaxFrame) { protocolError(); return; }
        if (input_.size() < 4 + static_cast<qsizetype>(size)) return;
        gitdock::v1::Response response;
        if (!response.ParseFromArray(input_.constData() + 4, static_cast<int>(size))) {
            protocolError(); return;
        }
        input_.remove(0, 4 + size);
        audit_.responded(response);
        emit this->response(response);
        if (reported_) return;
    }
}
