#include "WorktreePreviewPane.h"

#include <QHeaderView>
#include <QHideEvent>
#include <QHBoxLayout>
#include <QLabel>
#include <QPushButton>
#include <QTableView>
#include <QVBoxLayout>
#include <algorithm>
#include <limits>
#include <utility>

WorktreePreviewPane::WorktreePreviewPane(QWidget *parent)
    : QWidget(parent), file_(new QLabel(this)), status_(new QLabel(this)), next_(new QPushButton(tr("加载下一批"), this)),
      cancel_(new QPushButton(tr("取消预览"), this)) {
    auto *layout = new QVBoxLayout(this);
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

bool WorktreePreviewPane::select(Selection selection, const QString &displayPath) {
    selection_.reset();
    file_->clear();
    file_->hide();
    retire(tr("当前环境尚未启用未暂存预览。"));
    const auto &snapshot = selection.stagedSnapshotId;
    if (selection.treeId.isEmpty() || selection.treeId.contains('\0') ||
        selection.pathKey.isEmpty() || selection.pathKey.size() > 4096 ||
        selection.pathKey.contains('\0') || snapshot.size() != 64 ||
        !std::all_of(snapshot.begin(), snapshot.end(), [](char ch) {
            return (ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f');
        }))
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
    case Error::Stale: retire(tr("工作区已变化或预览已过期。请重新打开预览。")); break;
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
    status_->setText(message);
    if (cancel)
        cancel(generation_);
}

void WorktreePreviewPane::cancelSelection() {
    retire(tr("已取消预览。"));
}

void WorktreePreviewPane::hideEvent(QHideEvent *event) {
    selection_.reset();
    file_->clear();
    file_->hide();
    retire(tr("当前环境尚未启用未暂存预览。"));
    QWidget::hideEvent(event);
}
