#include "WorktreePreviewPane.h"

#include <QComboBox>
#include <QHeaderView>
#include <QHideEvent>
#include <QHBoxLayout>
#include <QLabel>
#include <QPushButton>
#include <QSet>
#include <QSignalBlocker>
#include <QTableView>
#include <QVBoxLayout>
#include <algorithm>
#include <limits>
#include <utility>

WorktreePreviewPane::WorktreePreviewPane(QWidget *parent)
    : QWidget(parent), trackedFiles_(new QComboBox(this)),
      openTracked_(new QPushButton(tr("预览所选文件"), this)), file_(new QLabel(this)), status_(new QLabel(this)), next_(new QPushButton(tr("加载下一批"), this)),
      cancel_(new QPushButton(tr("取消预览"), this)) {
    auto *layout = new QVBoxLayout(this);
    auto *tracked = new QHBoxLayout;
    trackedFiles_->setObjectName("worktreeTrackedFiles");
    trackedFiles_->setAccessibleName(tr("已跟踪文件"));
    trackedFiles_->setPlaceholderText(tr("选择已跟踪文件"));
    openTracked_->setObjectName("worktreeOpenTracked");
    tracked->addWidget(trackedFiles_, 1);
    tracked->addWidget(openTracked_);
    layout->addLayout(tracked);
    clearTrackedFiles();
    connect(trackedFiles_, &QComboBox::currentIndexChanged, this, [this](int index) {
        if (index < 0) {
            select({}, {});
            if (trackedRequest_ && trackedFiles_->currentIndex() < 0)
                status_->setText(tr("选择已跟踪文件以预览未暂存差异。"));
            return;
        }
        const bool selected = select(
            {trackedTreeId_, trackedSnapshotId_, trackedFiles_->itemData(index).toByteArray()},
            trackedFiles_->itemText(index));
        openTracked_->setEnabled(selected && trackedRequest_ && trackedFiles_->currentIndex() == index);
        if (openTracked_->isEnabled())
            status_->setText(tr("可预览所选文件。"));
    });
    connect(openTracked_, &QPushButton::clicked, this, [this] {
        if (!request_)
            start(trackedRequest_, trackedCancel_);
    });
    file_->setTextFormat(Qt::PlainText);
    file_->setWordWrap(true);
    file_->hide();
    layout->addWidget(file_);
    status_->setObjectName("worktreePreviewStatus");
    status_->setTextFormat(Qt::PlainText);
    status_->setWordWrap(true);
    status_->setText(tr("当前环境尚未启用未暂存预览。"));
    layout->addWidget(status_);
    auto *view = new QTableView(this);
    view->setAccessibleName(tr("未暂存差异"));
    view->setModel(&model_);
    view->setEditTriggers(QAbstractItemView::NoEditTriggers);
    view->horizontalHeader()->setSectionResizeMode(2, QHeaderView::Stretch);
    layout->addWidget(view, 1);
    auto *actions = new QHBoxLayout;
    actions->addStretch();
    cancel_->setObjectName("worktreePreviewCancel");
    next_->setObjectName("worktreePreviewNext");
    actions->addWidget(cancel_);
    actions->addWidget(next_);
    layout->addLayout(actions);
    next_->setEnabled(false);
    cancel_->setEnabled(false);
    connect(next_, &QPushButton::clicked, this, &WorktreePreviewPane::requestPage);
    connect(cancel_, &QPushButton::clicked, this, &WorktreePreviewPane::cancelSelection);
}

namespace {
bool validBinding(const QByteArray &tree, const QByteArray &snapshot) {
    return !tree.isEmpty() && !tree.contains('\0') && snapshot.size() == 64 &&
        std::all_of(snapshot.begin(), snapshot.end(), [](char ch) {
            return (ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f');
        });
}

bool validPathKey(const QByteArray &key) {
    return !key.isEmpty() && key.size() <= 4096 && !key.contains('\0');
}
}

void WorktreePreviewPane::clearTrackedFiles() {
    const QSignalBlocker blocker(trackedFiles_);
    trackedFiles_->clear();
    trackedFiles_->hide();
    openTracked_->setEnabled(false);
    openTracked_->hide();
    trackedRequest_ = {};
    trackedCancel_ = {};
    trackedTreeId_.clear();
    trackedSnapshotId_.clear();
}

bool WorktreePreviewPane::offerTrackedFiles(QByteArray treeId, QByteArray snapshotId,
                                            QVector<TrackedFile> files, Request request, Cancel cancel) {
    clearTrackedFiles();
    const bool visible = isVisible();
    const auto generation = generation_;
    select({}, {});
    if ((visible && !isVisible()) || generation_ != generation || selection_)
        return false;
    if (!request || !cancel || !validBinding(treeId, snapshotId) || files.size() > 4096)
        return false;
    QSet<QByteArray> keys;
    qsizetype bytes = 0;
    for (const auto &file : files) {
        if (!validPathKey(file.pathKey) || file.displayPath.isEmpty() ||
            file.displayPath.size() > 8192 || keys.contains(file.pathKey))
            return false;
        bytes += file.pathKey.size() + file.displayPath.size() * sizeof(QChar);
        if (bytes > 2 * 1024 * 1024)
            return false;
        keys.insert(file.pathKey);
    }
    if (files.isEmpty()) {
        status_->setText(tr("没有可预览的已跟踪文件。"));
        return true;
    }

    trackedTreeId_ = std::move(treeId);
    trackedSnapshotId_ = std::move(snapshotId);
    trackedRequest_ = std::move(request);
    trackedCancel_ = std::move(cancel);
    const QSignalBlocker blocker(trackedFiles_);
    for (const auto &file : files)
        trackedFiles_->addItem(file.displayPath, file.pathKey);
    trackedFiles_->setCurrentIndex(-1);
    trackedFiles_->show();
    openTracked_->show();
    status_->setText(tr("选择已跟踪文件以预览未暂存差异。"));
    return true;
}

bool WorktreePreviewPane::select(Selection selection, const QString &displayPath) {
    const bool visible = isVisible();
    const auto generation = generation_;
    selection_.reset();
    file_->clear();
    file_->hide();
    retire(tr("当前环境尚未启用未暂存预览。"));
    if ((visible && !isVisible()) || generation_ != generation || selection_)
        return false;
    if (!validBinding(selection.treeId, selection.stagedSnapshotId) || !validPathKey(selection.pathKey))
        return false;

    selection_ = std::move(selection);
    file_->setText(displayPath);
    file_->setVisible(!displayPath.isEmpty());
    return true;
}

bool WorktreePreviewPane::start(Request request, Cancel cancel) {
    if (!selection_ || !request || !cancel || generation_ == std::numeric_limits<quint64>::max())
        return false;
    const auto selection = *selection_;
    const auto generation = generation_;
    retire(tr("正在切换预览…"));
    // The cancellation callback can navigate away or start another selection.
    if (!selection_ || generation_ != generation ||
        selection_->treeId != selection.treeId ||
        selection_->stagedSnapshotId != selection.stagedSnapshotId ||
        selection_->pathKey != selection.pathKey)
        return false;

    model_.select(++generation_);
    nextOffset_ = 0;
    request_ = std::move(request);
    cancelRequest_ = std::move(cancel);
    cancel_->setEnabled(true);
    requestPage();
    return true;
}

void WorktreePreviewPane::requestPage() {
    if (!request_ || waiting_)
        return;
    waiting_ = true;
    openTracked_->setEnabled(false);
    next_->setEnabled(false);
    status_->setText(tr("正在读取未暂存差异…"));
    const auto request = request_;
    const auto selection = *selection_;
    request(selection, generation_, nextOffset_);
}

void WorktreePreviewPane::receive(WorktreePreviewModel::Page page) {
    if (!waiting_ || page.generation != generation_ || page.offset != nextOffset_)
        return;
    const int next = page.nextOffset;
    const int total = page.total;
    waiting_ = false;
    if (!model_.append(std::move(page))) {
        retire(tr("无法显示这一页。请重新打开预览。"));
        return;
    }
    nextOffset_ = next;
    if (next == total) {
        request_ = {};
        cancelRequest_ = {};
        openTracked_->setEnabled(trackedRequest_ && trackedFiles_->currentIndex() >= 0);
    }
    next_->setEnabled(next < total);
    cancel_->setEnabled(next < total);
    status_->setText(total == 0 ? tr("当前预览没有可显示的差异。")
                               : tr("已显示 %1 / %2 行").arg(next).arg(total));
}

void WorktreePreviewPane::fail(quint64 generation, int offset, Error error) {
    if (!waiting_ || generation != generation_ || offset != nextOffset_)
        return;
    switch (error) {
    case Error::Unavailable: retire(tr("此仓库或 Git 安装无法安全预览未暂存差异。")); break;
    case Error::Stale:
        clearTrackedFiles();
        selection_.reset();
        file_->clear();
        file_->hide();
        retire(tr("工作区已变化或预览已过期。请重新打开预览。"));
        break;
    case Error::Failed: retire(tr("未能读取未暂存差异。请重新打开预览。")); break;
    }
}

void WorktreePreviewPane::retire(const QString &message) {
    auto cancel = std::exchange(cancelRequest_, {});
    request_ = {};
    waiting_ = false;
    model_.retire(generation_);
    next_->setEnabled(false);
    cancel_->setEnabled(false);
    openTracked_->setEnabled(selection_ && trackedRequest_ && trackedFiles_->currentIndex() >= 0);
    status_->setText(message);
    if (cancel)
        cancel(generation_);
}

void WorktreePreviewPane::cancelSelection() {
    retire(tr("已取消预览。"));
}

void WorktreePreviewPane::hideEvent(QHideEvent *event) {
    clearTrackedFiles();
    selection_.reset();
    file_->clear();
    file_->hide();
    retire(tr("当前环境尚未启用未暂存预览。"));
    QWidget::hideEvent(event);
}
