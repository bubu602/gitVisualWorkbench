#include "WorktreePreviewPane.h"

#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QTimer>
#include <QHeaderView>
#include <QHideEvent>
#include <QHBoxLayout>
#include <QInputMethodEvent>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QSet>
#include <QShortcut>
#include <QSignalBlocker>
#include <QSplitter>
#include <QScrollArea>
#include <QTableView>
#include <QVBoxLayout>
#include <algorithm>
#include <limits>
#include <utility>

using Group = TrackedFilesModel::Filter;

WorktreePreviewPane::WorktreePreviewPane(QWidget *parent)
    : QWidget(parent), trackedModel_(new TrackedFilesModel(this)), trackedFiles_(new QTableView(this)),
      filter_(new QLineEdit(this)), untrackedOnly_(new QCheckBox(tr("只看未跟踪"), this)),
      group_(new QComboBox(this)), count_(new QLabel(this)), summary_(new QLabel(this)), details_(new QLabel(this)),
      selectAll_(new QPushButton(tr("全选当前列表"), this)), clear_(new QPushButton(tr("清空选择"), this)),
      check_(new QPushButton(tr("检查所选文件"), this)), openStaged_(new QPushButton(tr("查看已暂存差异"), this)),
      expiry_(new QTimer(this)), diff_(new QTableView(this)),
      openTracked_(new QPushButton(tr("预览所选文件"), this)), rawRead_(new QPushButton(tr("原始字节比较…"),this)), twoLayerRead_(new QPushButton(tr("核对两层差异…"),this)), file_(new QLabel(this)), status_(new QLabel(this)), next_(new QPushButton(tr("加载下一批"), this)),
      stageRows_(new QPushButton(tr("复核选中行（不暂存）"),this)),stageHunk_(new QPushButton(tr("复核当前块（不暂存）"),this)),cancel_(new QPushButton(tr("取消预览"), this)) {
    auto *layout = new QVBoxLayout(this);layout->setContentsMargins(0,0,0,0);
    auto *split=new QSplitter(Qt::Horizontal,this);split->setObjectName("worktreeVisualSplit");layout->addWidget(split,1);
    auto *leftPane=new QWidget;auto *left=new QVBoxLayout(leftPane);left->setContentsMargins(8,8,8,8);left->setSpacing(8);
    auto *rightPane=new QWidget;auto *right=new QVBoxLayout(rightPane);right->setContentsMargins(12,8,8,8);right->setSpacing(8);
    auto *tracked = new QHBoxLayout;
    trackedFiles_->setObjectName("worktreeTrackedFiles");
    trackedFiles_->setAccessibleName(tr("已跟踪文件"));
    trackedFiles_->setModel(trackedModel_);
    trackedFiles_->setSelectionMode(QAbstractItemView::ExtendedSelection);
    trackedFiles_->setSelectionBehavior(QAbstractItemView::SelectRows);
    trackedFiles_->setTabKeyNavigation(false);
    trackedFiles_->setEditTriggers(QAbstractItemView::NoEditTriggers);
    trackedFiles_->verticalHeader()->hide();
    trackedFiles_->setShowGrid(false);
    trackedFiles_->horizontalHeader()->setSectionResizeMode(0, QHeaderView::Stretch);
    trackedFiles_->setColumnWidth(1, 102);
    trackedFiles_->setColumnWidth(2, 118);
    trackedFiles_->setColumnWidth(3, 98);
    trackedFiles_->setColumnWidth(4, 160);
    trackedFiles_->verticalHeader()->setDefaultSectionSize(40);trackedFiles_->setMinimumHeight(132);
    trackedFiles_->setColumnHidden(3,true);trackedFiles_->setColumnHidden(4,true);
    filter_->setObjectName("trackedFileFilter");
    filter_->setAccessibleName(tr("按路径筛选文件"));
    filter_->setAccessibleDescription(tr("按向下键或回车进入筛选结果，按 Esc 清空路径筛选。"));
    filter_->setPlaceholderText(tr("按路径筛选文件（%1）").arg(
        QKeySequence(QKeySequence::Find).toString(QKeySequence::NativeText)));
    filter_->setClearButtonEnabled(true);
    filter_->setMaxLength(4096);
    count_->setObjectName("trackedFileCount");
    openTracked_->setObjectName("worktreeOpenTracked");
    group_->setObjectName("worktreeStatusFilter");
    group_->setAccessibleName(tr("按文件状态筛选"));
    for (const auto &[text, group] : std::initializer_list<std::pair<QString, Group>>{
        {tr("全部状态"), Group::All}, {tr("已暂存"), Group::Staged}, {tr("已暂存改名"), Group::Renames},
        {tr("冲突"), Group::Conflicts}, {tr("特殊索引项"), Group::Special},
        {tr("工作树未检查"), Group::Unchecked}})
        group_->addItem(text, int(group));
    auto *inventoryTitle=new QLabel(tr("文件状态（实际观察）"));inventoryTitle->setObjectName("section");left->addWidget(inventoryTitle);
    tracked->addWidget(filter_,1);tracked->addWidget(count_);left->addLayout(tracked);
    auto *filters=new QHBoxLayout;filters->addWidget(group_,1);filters->addWidget(untrackedOnly_);left->addLayout(filters);
    auto *columns=new QCheckBox(tr("显示索引模式 / 对象"));columns->setObjectName("worktreeIndexColumns");
    // Optional view setting must not interrupt the established inventory action tab cycle.
    columns->setFocusPolicy(Qt::NoFocus);columns->setAccessibleName(columns->text());
    auto *toggleColumns=new QShortcut(QKeySequence(Qt::CTRL|Qt::SHIFT|Qt::Key_I),this);
    toggleColumns->setContext(Qt::WidgetWithChildrenShortcut);
    columns->setToolTip(tr("切换索引模式 / 对象列（%1）").arg(toggleColumns->key().toString(QKeySequence::NativeText)));
    connect(toggleColumns,&QShortcut::activated,columns,&QCheckBox::toggle);left->addWidget(columns);
    connect(columns,&QCheckBox::toggled,this,[this](bool visible){trackedFiles_->setColumnHidden(3,!visible);trackedFiles_->setColumnHidden(4,!visible);});
    summary_->setObjectName("worktreeStateSummary");
    summary_->setWordWrap(true);summary_->setTextFormat(Qt::PlainText);left->addWidget(summary_);
    left->addWidget(trackedFiles_,1);
    auto *actions=new QHBoxLayout;
    selectAll_->setObjectName("worktreeSelectAll");clear_->setObjectName("worktreeClearSelection");
    check_->setObjectName("worktreeCheckSelected");openStaged_->setObjectName("worktreeOpenStaged");
    actions->addWidget(selectAll_);actions->addWidget(clear_);actions->addWidget(check_);left->addLayout(actions);
    auto *previewActions=new QHBoxLayout;previewActions->addWidget(openStaged_);previewActions->addWidget(openTracked_);left->addLayout(previewActions);
    rawRead_->setObjectName("worktreeRawOnly");rawRead_->setToolTip(tr("只允许明确授权的单个已跟踪文件；须满足本地 core.autocrlf=false、无转换等受限条件，不自动修改配置。仅比较字节，不是 Git 状态。"));left->addWidget(rawRead_);
    twoLayerRead_->setObjectName("worktreeTwoLayerRead");twoLayerRead_->setAccessibleName(twoLayerRead_->text());
    twoLayerRead_->setToolTip(tr("明确授权读取已提交、同路径同模式普通文件；分别核对 HEAD 到索引及索引到工作树的原始字节。非 Git 状态，无写入。"));
    left->addWidget(twoLayerRead_);
    auto *inventoryScroll=new QScrollArea;inventoryScroll->setObjectName("worktreeInventoryScroll");inventoryScroll->setFrameShape(QFrame::NoFrame);
    inventoryScroll->setWidget(leftPane);inventoryScroll->setWidgetResizable(true);inventoryScroll->setMinimumWidth(250);inventoryScroll->setMaximumWidth(560);
    inventoryScroll->setFocusPolicy(Qt::NoFocus);split->addWidget(inventoryScroll);
    auto *diffScroll=new QScrollArea;diffScroll->setObjectName("worktreeDiffScroll");diffScroll->setFrameShape(QFrame::NoFrame);
    diffScroll->setWidget(rightPane);diffScroll->setWidgetResizable(true);diffScroll->setMinimumWidth(220);diffScroll->setFocusPolicy(Qt::NoFocus);
    split->addWidget(diffScroll);split->setSizes({420,780});split->setStretchFactor(1,1);
    auto *previewTitle=new QLabel(tr("所选文件 · 实际未暂存差异"));previewTitle->setObjectName("section");right->addWidget(previewTitle);
    const auto filter = [this] {
        filterTrackedFiles(selectedKeys_, trackedFiles_->currentIndex().data(Qt::UserRole).toByteArray());
    };
    connect(filter_, &QLineEdit::textChanged, this, filter);
    connect(group_, &QComboBox::currentIndexChanged, this, filter);
    connect(untrackedOnly_, &QCheckBox::toggled, this, filter);
    connect(trackedFiles_->selectionModel(), &QItemSelectionModel::selectionChanged,
            this, &WorktreePreviewPane::chooseTrackedFile);
    connect(selectAll_, &QPushButton::clicked, trackedFiles_, &QTableView::selectAll);
    connect(clear_, &QPushButton::clicked, this, [this] {
        trackedFiles_->clearSelection();
        trackedFiles_->setCurrentIndex({});
    });
    connect(rawRead_,&QPushButton::clicked,this,[this]{
        if(composing_||!rawRead_->isEnabled()||!rawReadRequest_||!selection_||selectedKeys_.size()!=1)return;
        const auto request=rawReadRequest_;const auto selection=*selection_;request(selection);
    });
    connect(twoLayerRead_,&QPushButton::clicked,this,[this]{
        if(composing_||!twoLayerRead_->isEnabled()||!twoLayerReadRequest_||!selection_||selectedKeys_.size()!=1)return;
        const auto request=twoLayerReadRequest_;const auto selection=*selection_;request(selection);
    });
    connect(openTracked_, &QPushButton::clicked, this, [this] {
        if (!composing_ && openTracked_->isEnabled()) start(trackedRequest_, trackedCancel_);
    });
    connect(check_, &QPushButton::clicked, this, &WorktreePreviewPane::startBatch);
    connect(openStaged_, &QPushButton::clicked, this, [this] {
        if (composing_ || !openStaged_->isEnabled() || !stagedAction_ || !selectedStaged_ ||
            selectedKeys_.size() != 1 || waiting_ || !batchKeys_.isEmpty()) return;
        const auto action = stagedAction_;
        const auto key = selectedKeys_.first();
        action(key);
    });
    expiry_->setObjectName("worktreeObservationExpiry");
    expiry_->setTimerType(Qt::PreciseTimer);
    expiry_->setSingleShot(true);
    expiry_->setInterval(60000);
    connect(expiry_, &QTimer::timeout, this, [this] {
        forgetObservations();
        retire(tr("上次检查已过期，请重新检查所选文件。"));
    });
    file_->setTextFormat(Qt::PlainText);
    file_->setWordWrap(true);
    file_->hide();
    right->addWidget(file_);
    details_->setObjectName("worktreeFileDetails");
    details_->setTextFormat(Qt::PlainText);
    details_->setWordWrap(true);
    details_->setTextInteractionFlags(Qt::TextSelectableByMouse | Qt::TextSelectableByKeyboard);
    right->addWidget(details_);
    status_->setObjectName("worktreePreviewStatus");
    status_->setTextFormat(Qt::PlainText);
    status_->setWordWrap(true);
    status_->setText(tr("当前环境尚未启用未暂存预览。"));
    right->addWidget(status_);
    diff_->setObjectName("worktreeDiff");
    diff_->setAccessibleName(tr("未暂存差异"));
    diff_->setModel(&model_);
    diff_->setSelectionMode(QAbstractItemView::ExtendedSelection);diff_->setSelectionBehavior(QAbstractItemView::SelectRows);
    connect(diff_->selectionModel(),&QItemSelectionModel::selectionChanged,this,[this]{refreshControls();});
    connect(diff_->selectionModel(),&QItemSelectionModel::currentChanged,this,[this]{refreshControls();});
    diff_->setTabKeyNavigation(false);
    diff_->setEditTriggers(QAbstractItemView::NoEditTriggers);
    diff_->verticalHeader()->hide();
    diff_->setShowGrid(false);
    diff_->setColumnWidth(0, 45);
    diff_->setColumnWidth(1, 82);
    diff_->horizontalHeader()->setSectionResizeMode(2, QHeaderView::Stretch);
    diff_->verticalHeader()->setDefaultSectionSize(28);diff_->setMinimumHeight(120);right->addWidget(diff_,100);right->addStretch(1);
    clearTrackedFiles();
    diff_->hide();
    auto *paging = new QHBoxLayout;
    paging->addStretch();
    cancel_->setObjectName("worktreePreviewCancel");
    next_->setObjectName("worktreePreviewNext");
    stageRows_->setObjectName("stageCandidateRows");stageHunk_->setObjectName("stageCandidateHunk");
    auto *candidateActions=new QHBoxLayout;candidateActions->addWidget(stageRows_);candidateActions->addWidget(stageHunk_);right->addLayout(candidateActions);
    stageRows_->hide();stageHunk_->hide();
    connect(stageRows_,&QPushButton::clicked,this,[this]{requestStage(false);});
    connect(stageHunk_,&QPushButton::clicked,this,[this]{requestStage(true);});
    paging->addWidget(cancel_);
    paging->addWidget(next_);
    right->addLayout(paging);
    next_->setEnabled(false);
    cancel_->setEnabled(false);
    connect(next_, &QPushButton::clicked, this, [this] {
        if (!composing_) requestPage();
    });
    connect(cancel_, &QPushButton::clicked, this, &WorktreePreviewPane::cancelSelection);

    // Tab leaves a table instead of traversing every cell. Keep the order
    // independent of construction order, including optional live-read controls.
    setFocusProxy(filter_);
    QWidget *previous = filter_;
    for (auto *widget : std::initializer_list<QWidget *>{group_, untrackedOnly_, trackedFiles_,
             selectAll_, clear_, openStaged_, check_, openTracked_, details_, diff_, stageRows_,stageHunk_,cancel_, next_, twoLayerRead_}) {
        widget->setFocusPolicy(Qt::StrongFocus);
        setTabOrder(previous, widget);
        previous = widget;
    }
    for (auto *button : {selectAll_, clear_, openStaged_, check_, openTracked_, next_})
        button->setAccessibleName(button->text());
    untrackedOnly_->setAccessibleName(untrackedOnly_->text());
    filter_->installEventFilter(this);
    trackedFiles_->installEventFilter(this);
    auto *find = new QShortcut(QKeySequence::Find, this);
    find->setContext(Qt::WidgetWithChildrenShortcut);
    connect(find, &QShortcut::activated, this, [this] {
        if (composing_ || !filter_->isVisible()) return;
        filter_->setFocus(Qt::ShortcutFocusReason);
        filter_->selectAll();
    });
}

bool WorktreePreviewPane::eventFilter(QObject *object, QEvent *event) {
    if (object != filter_ && object != trackedFiles_) return QWidget::eventFilter(object, event);
    if (event->type() == QEvent::InputMethod) {
        composing_ = !static_cast<QInputMethodEvent *>(event)->preeditString().isEmpty();
    } else if (event->type() == QEvent::FocusOut) {
        composing_ = false;
    }
    if (event->type() != QEvent::KeyPress || trackedTreeId_.isEmpty())
        return QWidget::eventFilter(object, event);
    const auto *key = static_cast<QKeyEvent *>(event);
    if (key->modifiers() != Qt::NoModifier && key->modifiers() != Qt::KeypadModifier) return false;
    const bool enter = key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter;
    if (composing_) return enter || key->key() == Qt::Key_Down || key->key() == Qt::Key_Escape ||
                           (object == trackedFiles_ && key->key() == Qt::Key_Space);
    if (object == filter_) {
        if (key->key() == Qt::Key_Escape && !filter_->text().isEmpty()) {
            filter_->clear();
            return true;
        }
        if (!enter && key->key() != Qt::Key_Down) return false;
        if (key->isAutoRepeat() || !trackedModel_->rowCount()) return true;
        // Moving into results is never a request, even with one staged match.
        if (selectedKeys_.isEmpty())
            trackedFiles_->selectionModel()->setCurrentIndex(trackedModel_->index(0, 0),
                QItemSelectionModel::ClearAndSelect | QItemSelectionModel::Rows);
        trackedFiles_->setFocus(Qt::ShortcutFocusReason);
        return true;
    }
    const auto current = trackedFiles_->currentIndex();
    if (key->key() == Qt::Key_Space) {
        if (!key->isAutoRepeat() && current.isValid())
            trackedFiles_->selectionModel()->select(current, QItemSelectionModel::Toggle | QItemSelectionModel::Rows);
        return true;
    }
    if (enter) {
        // With extended selection the cursor can move independently of the
        // selected row. Never open a different path, or fall back to a live read.
        if (!key->isAutoRepeat() && openStaged_->isEnabled() && selectedKeys_.size() == 1 &&
            current.data(Qt::UserRole).toByteArray() == selectedKeys_.first())
            openStaged_->click();
        return true;
    }
    if (key->key() == Qt::Key_Escape && cancel_->isEnabled()) {
        if (!key->isAutoRepeat()) cancel_->click();
        return true;
    }
    return false;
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
    stageRequest_={};rawReadRequest_={};twoLayerReadRequest_={};selectedTwoLayerEligible_=false;
    if(selectionEpoch_!=std::numeric_limits<quint64>::max())++selectionEpoch_;
    stagePending_=false;stageConsumed_=false;
    const QSignalBlocker blocker(trackedFiles_->selectionModel());
    const QSignalBlocker filterBlock(filter_), toggle(untrackedOnly_), groups(group_);
    expiry_->stop();
    composing_ = false;
    trackedModel_->replace({});
    trackedFiles_->hide();
    filter_->clear();
    filter_->hide();
    group_->setCurrentIndex(0);
    while (group_->count() && group_->itemData(group_->count() - 1).toInt() > int(Group::Unchecked))
        group_->removeItem(group_->count() - 1);
    group_->hide();
    untrackedOnly_->setChecked(false);
    untrackedOnly_->hide();
    untrackedCount_ = -1;
    count_->hide();
    summary_->hide();
    details_->clear();
    details_->hide();
    next_->hide();
    cancel_->hide();
    for (auto *button : {selectAll_, clear_, check_, openStaged_, openTracked_,rawRead_,twoLayerRead_}) {
        button->setEnabled(false);
        button->hide();
    }
    selectedKeys_.clear();
    selectedStaged_ = false;
    restrictedCount_ = 0;
    excluded_ = 0;
    batchLimit_ = 0;
    stagedAction_ = {};
    batchRequest_ = {};
    trackedRequest_ = {};
    trackedCancel_ = {};
    trackedTreeId_.clear();
    trackedSnapshotId_.clear();
}

void WorktreePreviewPane::resetInventory(const QString &message) {
    clearTrackedFiles();
    selection_.reset();
    file_->clear();
    file_->hide();
    retire(message);
}

Group WorktreePreviewPane::currentGroup() const {
    return Group(group_->currentData().toInt());
}

WorktreePreviewPane::ViewState WorktreePreviewPane::viewState() const {
    const auto top = trackedFiles_->indexAt(QPoint(1, 1)).data(Qt::UserRole).toByteArray();
    QVector<QByteArray> selected;
    for (const auto &index : trackedFiles_->selectionModel()->selectedRows()) {
        const auto *file = trackedModel_->file(index.row());
        if (file && (!file->untracked || file->stagedChange)) selected.append(file->pathKey);
    }
    auto focus = trackedFiles_->currentIndex().data(Qt::UserRole).toByteArray();
    if (!selected.contains(focus)) focus = selected.isEmpty() ? QByteArray{} : selected.first();
    using Target = ViewState::Target;
    auto target = Target::None;
    if (filter_->hasFocus()) target = Target::Filter;
    else if (group_->hasFocus()) target = Target::Group;
    else if (openStaged_->hasFocus()) target = Target::Staged;
    else if (isAncestorOf(QApplication::focusWidget())) target = Target::Files;
    return {filter_->text(), currentGroup(), focus, top, std::move(selected), trackedTreeId_, target};
}

void WorktreePreviewPane::restoreView(const ViewState &state) {
    // A new inventory never inherits live observations or selected names
    // from a previous untracked scan. Only restore index-backed filters.
    if (trackedTreeId_.isEmpty() || trackedTreeId_ != state.treeId) return;
    {
        const QSignalBlocker text(filter_), group(group_), untracked(untrackedOnly_);
        filter_->setText(state.filter);
        const int index = state.group < Group::Unchecked ? group_->findData(int(state.group)) : 0;
        group_->setCurrentIndex(qMax(index, 0));
        untrackedOnly_->setChecked(false);
    }
    filterTrackedFiles(state.selected, state.focus, true);
    if (trackedTreeId_ != state.treeId) return;
    for (int i = 0; i < trackedModel_->rowCount(); ++i) {
        if (trackedModel_->file(i)->pathKey == state.top) {
            trackedFiles_->scrollTo(trackedModel_->index(i, 0), QAbstractItemView::PositionAtTop);
            break;
        }
    }
    using Target = ViewState::Target;
    if (state.target == Target::None || !filter_->isVisible()) return;
    if (state.target == Target::Group) group_->setFocus();
    else if (state.target == Target::Filter || state.focus.isEmpty() ||
             !selectedKeys_.contains(state.focus)) filter_->setFocus();
    else if (state.target == Target::Staged && openStaged_->isEnabled()) openStaged_->setFocus();
    else trackedFiles_->setFocus();
}

void WorktreePreviewPane::filterTrackedFiles(const QVector<QByteArray> &keys, const QByteArray &focus,
                                             bool restoring) {
    const QSet<QByteArray> keep(keys.begin(), keys.end());
    auto *selection = trackedFiles_->selectionModel();
    {
        const QSignalBlocker blocker(selection);
        trackedModel_->filter(filter_->text(), currentGroup(), untrackedOnly_->isChecked());
        QItemSelection shown;
        QModelIndex current;
        int first = -1;
        const int lastColumn = trackedModel_->columnCount() - 1;
        for (int i = 0; i < trackedModel_->rowCount(); ++i) {
            const auto *file = trackedModel_->file(i);
            const auto &key = file->pathKey;
            if (keep.contains(key) && (!restoring || !file->untracked || file->stagedChange)) {
                if (first < 0) first = i;
                if (key == focus || !current.isValid()) current = trackedModel_->index(i, 0);
            } else if (first >= 0) {
                shown.select(trackedModel_->index(first, 0), trackedModel_->index(i - 1, lastColumn));
                first = -1;
            }
        }
        if (first >= 0)
            shown.select(trackedModel_->index(first, 0), trackedModel_->index(trackedModel_->rowCount() - 1, lastColumn));
        selection->select(shown, QItemSelectionModel::ClearAndSelect);
        selection->setCurrentIndex(current, QItemSelectionModel::NoUpdate);
        if (current.isValid()) trackedFiles_->scrollTo(current);
    }
    chooseTrackedFile();
    refreshControls();
}

void WorktreePreviewPane::refreshCounts() {
    QString count = tr("%1 / %2 条路径 · 已选 %3").arg(trackedModel_->rowCount())
        .arg(trackedModel_->total()).arg(selectedKeys_.size());
    if (excluded_) count += tr(" · 跳过 %1 条路径").arg(excluded_);
    count_->setText(count);
    trackedFiles_->setAccessibleDescription(count + tr("。方向键移动，空格切换选择，回车查看当前单个文件的已暂存差异。"));
    const auto totals = trackedModel_->totals();
    QString summary = tr("已暂存 %1 · 冲突 %2 · 特殊索引项 %3").arg(totals.staged).arg(totals.conflicts).arg(totals.special);
    if (untrackedCount_ >= 0) summary += tr(" · 未跟踪 %1").arg(totals.untracked);
    else summary += tr(" · 未跟踪路径未检查");
    summary += tr(" · 普通文件未检查 %1").arg(totals.unchecked);
    if (trackedModel_->hasResults())
        summary += (trackedModel_->rawObservations()?tr("\n最近一次原始字节核对（非 Git 状态） · 内容差异 %1（两层都有 %2） · 字节一致 %3 · 需复核 %4"):
            tr("\n最近一次检查 · 内容修改 %1（两层都有 %2） · 字节一致 %3 · 需复核 %4"))
            .arg(totals.changed).arg(totals.both).arg(totals.equal).arg(totals.review);
    summary_->setText(summary);
}

void WorktreePreviewPane::refreshControls() {
    const bool idle = !waiting_ && batchKeys_.isEmpty();
    clear_->setEnabled(!selectedKeys_.isEmpty());
    selectAll_->setEnabled(trackedModel_->rowCount() > selectedKeys_.size());
    openStaged_->setEnabled(stagedAction_ && selectedStaged_ && idle);
    openTracked_->setEnabled(trackedRequest_ && selection_ && selectedKeys_.size() == 1 && idle && !request_);
    check_->setEnabled(batchRequest_ && idle && !selectedKeys_.isEmpty() &&
        selectedKeys_.size() <= batchLimit_ && !restrictedCount_);
    rawRead_->setVisible(bool(rawReadRequest_));rawRead_->setEnabled(rawReadRequest_&&selection_&&selectedKeys_.size()==1&&idle&&!request_&&!stagePending_);
    twoLayerRead_->setVisible(bool(twoLayerReadRequest_));twoLayerRead_->setEnabled(twoLayerReadRequest_&&selection_&&selectedTwoLayerEligible_&&selectedKeys_.size()==1&&idle&&!request_&&!stagePending_&&selectionEpoch_!=std::numeric_limits<quint64>::max());
    stageRows_->setVisible(bool(stageRequest_));stageHunk_->setVisible(bool(stageRequest_));
    const bool stage=stageRequest_&&idle&&selection_&&model_.complete()&&!stagePending_&&!stageConsumed_;
    stageRows_->setEnabled(stage&&!stageEdits().isEmpty());
    stageHunk_->setEnabled(stage&&model_.edit(diff_->currentIndex()).has_value());
    refreshCounts();
}
void WorktreePreviewPane::setRawReadRequest(RawReadRequest r){
    rawReadRequest_=std::move(r);if(rawReadRequest_&&!trackedRequest_&&selection_)
        status_->setText(tr("标准 Git 预览仍未通过安装检查；仅可单独授权所选普通文件的原始字节比较。"));
    refreshControls();
}
void WorktreePreviewPane::setTwoLayerReadRequest(RawReadRequest r){twoLayerReadRequest_=std::move(r);refreshControls();}
bool WorktreePreviewPane::applyTwoLayerObservation(const Selection &selection,quint64 epoch,WorktreePreviewModel::Disposition value){
    if(!twoLayerReadRequest_||!selection_||!selectedTwoLayerEligible_||epoch!=selectionEpoch_||!epoch||
       selectionEpoch_==std::numeric_limits<quint64>::max()||selectedKeys_.size()!=1||
       selection_->treeId!=selection.treeId||selection_->stagedSnapshotId!=selection.stagedSnapshotId||selection_->pathKey!=selection.pathKey)return false;
    expiry_->stop();trackedModel_->observeRaw({{selection.pathKey,value}});expiry_->start();
    refreshObservedRows();
    if(selectionEpoch_==epoch&&selection_&&selection_->pathKey==selection.pathKey)
        status_->setText(tr("仅核对所选文件两层原始字节；工作区列不是 Git 状态，其他文件未检查。"));
    return true;
}
void WorktreePreviewPane::setStageRequest(StageRequest r){stageRequest_=std::move(r);refreshControls();}
QVector<WorktreePreviewModel::Edit> WorktreePreviewPane::stageEdits() const{
    QVector<WorktreePreviewModel::Edit> result;
    if(!model_.complete()||!diff_->selectionModel())return result;
    auto rows=diff_->selectionModel()->selectedRows();
    std::sort(rows.begin(),rows.end(),[](const auto&a,const auto&b){return a.row()<b.row();});
    for(const auto &row:rows){auto edit=model_.edit(row);if(!edit||result.contains(*edit))return {};result.append(*edit);}
    return result;
}
void WorktreePreviewPane::requestStage(bool hunk){
    if(!stageRequest_||!selection_||waiting_||stagePending_||stageConsumed_||!model_.complete())return;
    if(hunk){
        const auto anchor=model_.edit(diff_->currentIndex());if(!anchor)return;
        QItemSelection selection;
        for(int row=0;row<model_.rowCount();++row){const auto e=model_.edit(model_.index(row,0));if(e&&e->hunk==anchor->hunk)selection.select(model_.index(row,0),model_.index(row,2));}
        diff_->selectionModel()->select(selection,QItemSelectionModel::ClearAndSelect|QItemSelectionModel::Rows);
    }
    const auto edits=stageEdits();if(edits.isEmpty())return;
    stagePending_=true;refreshControls();status_->setText(tr("正在重新核对原始字节和选区，未执行暂存。"));
    const auto action=stageRequest_;action(*selection_,generation_,model_.rowCount(),edits);
}
bool WorktreePreviewPane::stageGenerationMatches(const Selection &s,quint64 g) const{
    return stagePending_&&generation_==g&&selection_&&selection_->treeId==s.treeId&&selection_->stagedSnapshotId==s.stagedSnapshotId&&selection_->pathKey==s.pathKey;
}
bool WorktreePreviewPane::stageMatches(const Selection &s,quint64 g,const QVector<WorktreePreviewModel::Edit>&edits) const{
    return stageGenerationMatches(s,g)&&stageEdits()==edits;
}
void WorktreePreviewPane::finishStageReview(const QString &message){
    stagePending_=false;stageConsumed_=true;status_->setText(message);refreshControls();
}
void WorktreePreviewPane::chooseTrackedFile() {
    auto indices = trackedFiles_->selectionModel()->selectedRows();
    std::sort(indices.begin(), indices.end(), [](const QModelIndex &a, const QModelIndex &b) {
        return a.row() < b.row();
    });
    QVector<QByteArray> keys;
    int restricted = 0;
    for (const auto &index : indices) {
        const auto *row = trackedModel_->file(index.row());
        if (!row) return;
        keys.append(row->pathKey);
        restricted += !row->ordinary();
    }
    // Retain an in-flight request only when all of its keys stay selected.
    if (keys == selectedKeys_ && (!keys.isEmpty() || request_ || !batchKeys_.isEmpty())) return;
    selectedKeys_ = keys;
    restrictedCount_ = restricted;
    // select() may cancel an active request and synchronously replace the inventory.
    std::optional<TrackedFile> row;
    if (indices.size() == 1) row = *trackedModel_->file(indices.first().row());
    selectedStaged_ = row && row->stagedChange && !row->conflict;
    selectedTwoLayerEligible_=row&&row->ordinary()&&!row->renamed&&!row->conflict&&row->headMode==row->mode&&
        (row->headOid.size()==40||row->headOid.size()==64);
    const auto key = row ? row->pathKey : QByteArray{};
    const auto name = row ? row->displayPath : QString{};
    const bool ordinary = row && row->ordinary();
    const auto generation = generation_;
    select(ordinary ? Selection{trackedTreeId_, trackedSnapshotId_, key} : Selection{}, name);
    if (trackedTreeId_.isEmpty() || selectedKeys_ != keys || generation != generation_) return;
    details_->clear();
    if (row) {
        file_->setText(name);
        file_->show();
        QStringList lines;
        if (!row->headOid.isEmpty())
            lines << tr("HEAD    %1    %2").arg(row->headMode, row->headOid);
        if (!row->conflict && !row->oid.isEmpty())
            lines << tr("索引       %1    %2").arg(row->mode, row->oid);
        if (!row->note.isEmpty()) lines << row->note;
        details_->setText(lines.join(u'\n'));
    }
    details_->setVisible(!details_->text().isEmpty());
    if (!trackedModel_->rowCount() && trackedModel_->total()) {
        status_->setText(tr("没有符合条件的文件。请更改路径或状态筛选。"));
    } else if (row && row->untracked) {
        status_->setText(tr("未跟踪文件仅列出路径，未读取内容。"));
    } else if (row && !ordinary) {
        status_->setText(tr("此路径仅显示索引信息，不能发起工作树文件读取。"));
    } else if (selectedStaged_ && stagedAction_ && !trackedRequest_) {
        status_->setText(tr("在文件表按回车可查看已暂存差异。未检查工作树内容。"));
    } else if (!trackedRequest_) {
        status_->setText(rawReadRequest_?tr("标准 Git 预览仍不可用，可明确授权单文件原始字节比较。"):tr("当前 Git 安装尚未通过工作树读取检查，未检查未暂存内容。"));
    } else if (restricted) {
        status_->setText(tr("所选路径中有 %1 项不能读取。请仅选择普通索引文件。").arg(restricted));
    } else if (batchLimit_ && keys.size() > batchLimit_) {
        status_->setText(tr("一次最多检查 %1 个文件。请缩小选区。").arg(batchLimit_));
    } else if (batchRequest_) {
        status_->setText(tr("可选择最多 %1 个普通文件检查内容，或预览单个文件。结果保留至下一次检查或到期。").arg(batchLimit_));
    } else {
        status_->setText(tr("选择一个普通文件以预览未暂存差异。"));
    }
    refreshControls();
}

bool WorktreePreviewPane::offerTrackedFiles(QByteArray treeId, QByteArray snapshotId,
                                            QVector<TrackedFile> files, Request request, Cancel cancel,
                                            int excluded, const QByteArray &focus, bool untrackedChecked,
                                            int batchLimit, BatchRequest batch, OpenStaged openStaged) {
    clearTrackedFiles();
    const bool visible = isVisible();
    const auto generation = generation_;
    select({}, {});
    if ((visible && !isVisible()) || generation_ != generation || selection_)
        return false;
    if (bool(request) != bool(cancel) || !validBinding(treeId, snapshotId) ||
        excluded < 0 || excluded > 4096 || files.size() > 6096 || (untrackedChecked && excluded) ||
        batchLimit < 0 || batchLimit > 16 || bool(batch) != (batchLimit > 0) || (batch && !request))
        return false;
    QSet<QByteArray> keys;
    qsizetype bytes = 0;
    int untracked = 0, deleted = 0;
    bool staged = false;
    for (const auto &file : files) {
        if (file.untracked && (!untrackedChecked || ++untracked > 1000)) return false;
        if (!file.untracked && file.entry == TrackedFilesModel::Entry::Deleted && ++deleted > 1000)
            return false;
        if (!validPathKey(file.pathKey) || file.displayPath.isEmpty() ||
            file.displayPath.size() > 8192 || keys.contains(file.pathKey))
            return false;
        bytes += file.pathKey.size() + (file.displayPath.size() + file.oid.size() +
                 file.mode.size() + file.staged.size() + file.category.size() + file.headOid.size() +
                 file.headMode.size() + file.note.size()) * sizeof(QChar);
        if (bytes > 6 * 1024 * 1024)
            return false;
        keys.insert(file.pathKey);
        staged |= file.stagedChange;
    }
    if (files.size() - untracked - deleted > 4096 - excluded) return false;
    untrackedCount_ = untrackedChecked ? untracked : -1;
    untrackedOnly_->setVisible(untracked > 0);
    trackedFiles_->setAccessibleName(untrackedChecked ? tr("索引文件与未跟踪路径") : tr("工作区文件状态"));
    excluded_ = excluded;
    trackedTreeId_ = std::move(treeId);
    trackedSnapshotId_ = std::move(snapshotId);
    trackedRequest_ = std::move(request);
    trackedCancel_ = std::move(cancel);
    batchRequest_ = std::move(batch);
    batchLimit_ = batchLimit;
    stagedAction_ = std::move(openStaged);
    trackedModel_->replace(std::move(files));
    const bool available = trackedModel_->total() > 0;
    if (trackedRequest_) {
        group_->addItem(tr("有内容修改"), int(Group::Changed));
        group_->addItem(tr("两层都有修改"), int(Group::Both));
        group_->addItem(tr("需复核"), int(Group::Review));
        group_->addItem(tr("字节一致"), int(Group::Equal));
    }
    filter_->setVisible(available);
    group_->setVisible(available);
    count_->show();
    summary_->setVisible(available);
    trackedFiles_->setVisible(available);
    selectAll_->setVisible(available);
    clear_->setVisible(available);
    openTracked_->setVisible(bool(trackedRequest_) && available);
    next_->setVisible(bool(trackedRequest_) && available);
    cancel_->setVisible(bool(trackedRequest_) && available);
    check_->setVisible(bool(batchRequest_) && available);
    openStaged_->setVisible(staged && bool(stagedAction_));
    filterTrackedFiles({focus}, focus);
    if (!available)
        status_->setText(untrackedChecked ? tr("当前索引没有普通文件，本次未发现未跟踪路径。") :
            tr("当前没有可列出的索引路径。未检查未暂存和未跟踪状态。"));
    return true;
}

void WorktreePreviewPane::forgetObservations() {
    expiry_->stop();
    trackedModel_->observe({});
    if (currentGroup() > Group::Special) {
        // Live-only filters would hide the selection once results expire.
        group_->setCurrentIndex(0);
    }
    refreshControls();
}

void WorktreePreviewPane::beginObservation() {
    forgetObservations();
    expiry_->start();
}

void WorktreePreviewPane::refreshObservedRows() {
    // The user can switch to "unchecked" while a read is pending. Reapply
    // the live filter so hidden rows cannot remain actionable afterwards.
    if (currentGroup() >= Group::Unchecked)
        filterTrackedFiles(selectedKeys_, trackedFiles_->currentIndex().data(Qt::UserRole).toByteArray());
    else
        refreshControls();
}

void WorktreePreviewPane::startBatch() {
    if (composing_ || !check_->isEnabled() || !batchRequest_ || !trackedCancel_ || waiting_ ||
        selectedKeys_.isEmpty() || restrictedCount_ || selectedKeys_.size() > batchLimit_ ||
        generation_ == std::numeric_limits<quint64>::max()) return;
    const auto keys = selectedKeys_;
    const auto generation = generation_;
    retire(tr("正在准备检查…"));
    if (!batchRequest_ || keys != selectedKeys_ || generation != generation_) return;
    beginObservation();
    ++generation_;
    batchKeys_ = keys;
    cancelRequest_ = trackedCancel_;
    cancel_->setEnabled(true);
    cancel_->setText(tr("取消检查"));
    trackedModel_->pending(keys);
    refreshControls();
    status_->setText(tr("正在核对 %1 个文件，将在整批完成后显示结果…").arg(keys.size()));
    const auto request = batchRequest_;
    request(keys, generation_);
}

void WorktreePreviewPane::receiveStatus(quint64 generation, const QVector<QByteArray> &keys,
                                       const QVector<WorktreePreviewModel::Disposition> &results) {
    if (batchKeys_.isEmpty() || generation != generation_) return;
    if (keys != batchKeys_ || keys != selectedKeys_ || keys.size() != results.size()) {
        failStatus(generation, Error::Failed);
        return;
    }
    QHash<QByteArray, WorktreePreviewModel::Disposition> statuses;
    for (int i = 0; i < keys.size(); ++i) statuses.insert(keys[i], results[i]);
    batchKeys_.clear();
    cancelRequest_ = {};
    cancel_->setEnabled(false);
    trackedModel_->observe(std::move(statuses));
    refreshObservedRows();
    status_->setText(tr("已核对 %1 个文件。其他路径未检查，字节一致不代表工作树干净。").arg(keys.size()));
}

void WorktreePreviewPane::failStatus(quint64 generation, Error error) {
    if (batchKeys_.isEmpty() || generation != generation_) return;
    if (error == Error::Stale) {
        resetInventory(tr("检查期间工作区已变化或快照已过期。请点击「刷新文件状态」。"));
        return;
    }
    cancelRequest_ = {};
    retire(error == Error::Busy ? tr("索引被占用，已保留选择。本次没有应用结果，请稍后重新检查所选文件。") :
        error == Error::Unavailable ? tr("所选文件中有无法安全检查的路径，整批未应用。") :
        tr("未能完成本次检查，整批未应用。请缩小选区或重试。"));
}

bool WorktreePreviewPane::select(Selection selection, const QString &displayPath) {
    if(selectionEpoch_!=std::numeric_limits<quint64>::max())++selectionEpoch_;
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
    stagePending_=false;stageConsumed_=false;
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

    beginObservation();
    model_.select(++generation_);
    nextOffset_ = 0;
    request_ = std::move(request);
    cancelRequest_ = std::move(cancel);
    next_->show();
    cancel_->show();
    cancel_->setText(tr("取消预览"));
    cancel_->setEnabled(true);
    requestPage();
    return true;
}

void WorktreePreviewPane::requestPage() {
    if (!request_ || waiting_)
        return;
    waiting_ = true;
    refreshControls();
    next_->setEnabled(false);
    status_->setText(tr("正在读取未暂存差异…"));
    trackedModel_->pending({selection_->pathKey});
    const auto request = request_;
    const auto selection = *selection_;
    request(selection, generation_, nextOffset_);
}

void WorktreePreviewPane::receive(WorktreePreviewModel::Page page) {
    if (!waiting_ || page.generation != generation_ || page.offset != nextOffset_)
        return;
    const auto generation = page.generation;
    const int next = page.nextOffset;
    const int total = page.total;
    const auto disposition = page.disposition;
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
    diff_->setVisible(total > 0);
    using Result = WorktreePreviewModel::Disposition;
    QString description;
    switch (disposition) {
    case Result::Text:
        description = tr("已显示 %1 / %2 条未暂存变更行").arg(next).arg(total);
        break;
    case Result::EqualBytes:
        description = tr("此文件与索引的内容字节一致。此结果只适用于当前文件。");
        break;
    case Result::Missing:
        description = tr("文件或上级目录缺失，无法确认是否已删除。");
        break;
    case Result::Mode:
        description = tr("无法确认文件模式与索引一致，仅显示索引信息。");
        break;
    case Result::Binary:
        description = tr("二进制内容与索引不同，已隐藏原始字节。");
        break;
    case Result::LineLimit:
        description = tr("内容不同，行数或单行长度超出预览上限。");
        break;
    }
    if (disposition == Result::Text && !total) trackedModel_->observe({});
    else trackedModel_->observe({{selection_->pathKey, disposition}});
    refreshObservedRows();
    if (!selection_ || generation != generation_) return;
    status_->setText(description);refreshControls();
}

void WorktreePreviewPane::fail(quint64 generation, int offset, Error error) {
    if (!waiting_ || generation != generation_ || offset != nextOffset_)
        return;
    forgetObservations();
    switch (error) {
    case Error::Busy: retire(tr("索引被占用，已保留选择。请稍后重新预览所选文件。")); break;
    case Error::Unavailable: retire(tr("此仓库或 Git 安装无法安全预览未暂存差异。")); break;
    case Error::Stale: resetInventory(tr("工作区已变化或预览已过期。请点击「刷新文件状态」。")); break;
    case Error::Failed: retire(tr("未能读取未暂存差异。请重新打开预览。")); break;
    }
}

void WorktreePreviewPane::retire(const QString &message) {
    auto cancel = std::exchange(cancelRequest_, {});
    request_ = {};
    waiting_ = false;stagePending_=false;stageConsumed_=false;
    batchKeys_.clear();
    model_.retire(generation_);
    trackedModel_->pending({});
    if (!trackedModel_->hasResults()) expiry_->stop();
    diff_->hide();
    next_->setEnabled(false);
    cancel_->setEnabled(false);
    refreshControls();
    status_->setText(message);
    if (cancel)
        cancel(generation_);
}

void WorktreePreviewPane::cancelSelection() {
    const bool batch = !batchKeys_.isEmpty();
    forgetObservations();
    retire(batch ? tr("已取消检查，未应用部分结果。") : tr("已取消预览。"));
}

void WorktreePreviewPane::hideEvent(QHideEvent *event) {
    resetInventory(tr("当前环境尚未启用未暂存预览。"));
    QWidget::hideEvent(event);
}
