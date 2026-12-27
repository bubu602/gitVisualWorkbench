#pragma once

#include "WorktreePreviewModel.h"

#include <QByteArray>
#include <QWidget>
#include <functional>

class QHideEvent;
class QLabel;
class QPushButton;

class WorktreePreviewPane final : public QWidget {
public:
    enum class Error { Unavailable, Stale, Failed };
    struct Selection {
        QByteArray treeId;
        QByteArray stagedSnapshotId;
        QByteArray pathKey;
    };
    using Request = std::function<void(const Selection &, quint64, int)>;
    using Cancel = std::function<void(quint64)>;

    explicit WorktreePreviewPane(QWidget *parent = nullptr);
    // The caller binds both callbacks to an approved selection before starting.
    // The pane accepts display pages only and has no repository or IPC access.
    bool select(Selection selection, const QString &displayPath);
    bool start(Request request, Cancel cancel);
    void receive(WorktreePreviewModel::Page page);
    void fail(quint64 generation, int offset, Error error);
    void cancelSelection();

protected:
    void hideEvent(QHideEvent *event) override;

private:
    void requestPage();
    void retire(const QString &message);

    WorktreePreviewModel model_;
    QLabel *file_;
    QLabel *status_;
    QPushButton *next_;
    QPushButton *cancel_;
    std::optional<Selection> selection_;
    Request request_;
    Cancel cancelRequest_;
    quint64 generation_ = 0;
    int nextOffset_ = 0;
    bool waiting_ = false;
};
