#include "MainWindow.h"
#include <QMessageBox>
#include "WorkspaceInventory.h"

#include <QListWidget>
#include <QSignalBlocker>
#include <QLabel>
#include <QPushButton>
#include <QStackedWidget>
#include <QTableWidget>
#include <utility>

namespace {
using Pane = WorktreePreviewPane;
using Model = WorktreePreviewModel;

std::optional<Model::Disposition> disposition(int value) {
    using namespace gitdock::v1;
    switch (value) {
    case WORKTREE_TEXT: return Model::Disposition::Text;
    case WORKTREE_EQUAL_BYTES: return Model::Disposition::EqualBytes;
    case WORKTREE_MISSING_OR_UNRESOLVED: return Model::Disposition::Missing;
    case WORKTREE_MODE_UNVERIFIED: return Model::Disposition::Mode;
    case WORKTREE_BINARY: return Model::Disposition::Binary;
    case WORKTREE_LINE_LIMIT: return Model::Disposition::LineLimit;
    default: return std::nullopt;
    }
}
}

void MainWindow::openInventoryStaged(const QByteArray &key) {
    if (!hasRepo_ || repo_.bare() || active_ || pages_->currentWidget() != worktreePage_ ||
        stagedList_.tree_id() != repo_.tree_id() || stagedList_.head_oid() != repo_.head_oid() ||
        stagedList_.snapshot_id().size() != 64) return;
    for (const auto &file : stagedList_.files()) {
        if (file.path_key() != key.toStdString() || file.kind() == gitdock::v1::STAGED_UNMERGED) continue;
        clearPreview();
        workspaceView_ = worktreePane_->viewState();
        previewStaged_ = true;
        previewStagedSnapshot_ = stagedList_.snapshot_id();
        previewBack_->setText(tr("返回文件状态"));
        {
            const QSignalBlocker block(previewFiles_);
            auto *item = new QListWidgetItem(QString::fromStdString(file.display_path()));
            item->setData(Qt::UserRole, key);
            previewFiles_->addItem(item);
            previewFiles_->setCurrentRow(0);
        }
        pages_->setCurrentWidget(previewPage_);
        previewBack_->setFocus();
        selectPreviewFile();
        return;
    }
}

void MainWindow::backFromPreview() {
    const auto view = workspaceView_;
    const bool staged = previewStaged_ && pages_->currentWidget() == previewPage_;
    const bool valid = staged && previewStagedSnapshot_.size() == 64 &&
        previewStagedSnapshot_ == stagedList_.snapshot_id() && stagedList_.tree_id() == repo_.tree_id() &&
        stagedList_.head_oid() == repo_.head_oid();
    leavePreview();
    if (!staged || !hasRepo_) return;
    if (!valid) {
        // The old token can no longer drive an inventory request.
        stagedRefresh_->setFocus();
        return;
    }
    if (!view || view->treeId.toStdString() != repo_.tree_id()) {
        if (stagedPreviewOpen_->isEnabled()) stagedPreviewOpen_->setFocus();
        return;
    }
    // Preview navigation invalidates the old core inventory. Rebind it
    // without implicitly repeating any worktree read or name enumeration.
    workspaceView_ = view;
    pages_->setCurrentWidget(worktreePage_);
    worktreeBack_->setFocus();
    loadTrackedFiles(false);
}

void MainWindow::openTrackedFiles() {
    if (!hasRepo_ || repo_.bare() || active_ || pages_->currentWidget() != workspacePage_ ||
        stagedList_.tree_id() != repo_.tree_id() || stagedList_.head_oid() != repo_.head_oid() ||
        stagedList_.snapshot_id().size() != 64) return;
    workspaceView_.reset();
    pages_->setCurrentWidget(worktreePage_);
    // Keep an enabled way out during loading. Only redirect focus on
    // completion if the user hasn't already moved to another control.
    worktreeBack_->setFocus();
    loadTrackedFiles(false);
}

void MainWindow::refreshInventory() {
    if (!hasRepo_ || repo_.bare() || active_ || pages_->currentWidget() != worktreePage_) return;
    // Retrying a failed refresh must not replace the saved selection with
    // the empty loading state. Never reuse the old observations or snapshot.
    const auto view = workspaceView_ ? *workspaceView_ : worktreePane_->viewState();
    clearStaged();
    workspaceView_ = view;
    worktreeBack_->setFocus();
    untrackedOpen_->hide();
    worktreePane_->resetInventory(tr("正在重新读取 HEAD 和暂存摘要…"));
    gitdock::v1::Request request;
    request.mutable_staged()->set_tree_id(repo_.tree_id());
    queue({Kind::RefreshInventory, std::move(request)});
}

void MainWindow::loadTrackedFiles(bool includeUntracked) {
    if (pages_->currentWidget() != worktreePage_ || (active_ && !cancelSent_) || !hasRepo_ ||
        (includeUntracked && !untrackedOpen_->isVisible())) return;
    if (includeUntracked) {
        workspaceView_ = worktreePane_->viewState();
        worktreeBack_->setFocus();
    }
    untrackedOpen_->hide();
    worktreePane_->resetInventory(includeUntracked ? tr("正在核对忽略规则并检查未跟踪路径…") :
        tr("正在核对索引并读取已跟踪文件清单…"));
    gitdock::v1::Request r;
    auto *q = r.mutable_tracked();
    q->set_tree_id(repo_.tree_id());
    q->set_staged_snapshot_id(stagedList_.snapshot_id());
    q->set_include_untracked(includeUntracked);
    q->set_use_repository_ignores(includeUntracked);
    queue({Kind::Tracked, std::move(r)});
}

void MainWindow::cancelWorktreeRead(quint64 selectionId) {
    const auto matches = [selectionId](const Job &job) {
        if (job.kind == Kind::Tracked || job.kind == Kind::RefreshInventory) return selectionId == 0;
        if (job.kind == Kind::WorktreeStatus)
            return !selectionId || job.request.worktree_status().selection_id() == selectionId;
        return job.kind == Kind::WorktreePreview &&
            (!selectionId || job.request.worktree_preview().selection_id() == selectionId);
    };
    if (pending_ && matches(*pending_)) {
        pending_.reset();
        ++generation_;
    }
    if (active_ && matches(*active_) && !cancelSent_) {
        if (!pending_) ++generation_;
        cancelActive();
    }
    updateControls();
}

void MainWindow::showTrackedFiles(const gitdock::v1::TrackedList &list, quint64 inventoryId, bool includeUntracked) {
    const auto invalid = [this] { offline(tr("已跟踪文件清单与当前索引不一致，请重新打开仓库。")); };
    if (pages_->currentWidget() != worktreePage_ || !inventoryId || !hasRepo_ ||
        list.tree_id() != repo_.tree_id() || list.untracked_checked() != includeUntracked ||
        list.repository_ignores_checked() != includeUntracked) return invalid();
    auto inventory = WorkspaceInventory::merge(stagedList_, list, repo_.object_format() == "sha256" ? 64 : 40);
    if (!inventory) return invalid();
    const int row = stagedFiles_->currentRow();
    const auto *focus = row >= 0 && !stagedFiles_->isRowHidden(row) ? stagedFiles_->item(row, 0) : nullptr;
    Pane::Request request;
    Pane::Cancel cancel;
    Pane::BatchRequest batch;
    if (list.preview_available()) {
        request = [this, inventoryId](const Pane::Selection &selection, quint64 generation, int offset) {
            if (pages_->currentWidget() != worktreePage_ || !hasRepo_ ||
                selection.treeId.toStdString() != repo_.tree_id() ||
                selection.stagedSnapshotId.toStdString() != stagedList_.snapshot_id()) {
                worktreePane_->fail(generation, offset, Pane::Error::Stale);
                return;
            }
            gitdock::v1::Request r;
            auto *q = r.mutable_worktree_preview();
            q->set_tree_id(selection.treeId.toStdString());
            q->set_staged_snapshot_id(selection.stagedSnapshotId.toStdString());
            q->set_path_key(selection.pathKey.toStdString());
            q->set_inventory_request_id(inventoryId);
            q->set_selection_id(generation);
            q->set_offset(offset);
            q->set_limit(200);
            queue({Kind::WorktreePreview, std::move(r)});
        };
        if (list.status_limit()) {
            batch = [this, inventoryId, tree = list.tree_id(), snapshot = list.staged_snapshot_id()]
                    (const QVector<QByteArray> &keys, quint64 generation) {
                if (pages_->currentWidget() != worktreePage_ || !hasRepo_ || tree != repo_.tree_id() ||
                    snapshot != stagedList_.snapshot_id()) {
                    worktreePane_->failStatus(generation, Pane::Error::Stale);
                    return;
                }
                gitdock::v1::Request r;
                auto *q = r.mutable_worktree_status();
                q->set_tree_id(tree);
                q->set_staged_snapshot_id(snapshot);
                q->set_inventory_request_id(inventoryId);
                q->set_selection_id(generation);
                for (const auto &key : keys) q->add_path_keys(key.toStdString());
                queue({Kind::WorktreeStatus, std::move(r)});
            };
        }
        cancel = [this](quint64 generation) { cancelWorktreeRead(generation); };
    }
    const auto count = inventory->files.size();
    // When returning, resolve keys only after reapplying the saved filters.
    // Never select a row, even transiently, just because it has the old index.
    const auto focusKey = !workspaceView_ && focus ? focus->data(Qt::UserRole).toByteArray() : QByteArray{};
    const bool focusInventory = worktreeBack_->hasFocus();
    if (!worktreePane_->offerTrackedFiles(QByteArray::fromStdString(list.tree_id()),
        QByteArray::fromStdString(list.staged_snapshot_id()), std::move(inventory->files),
        std::move(request), std::move(cancel), inventory->omitted, focusKey, includeUntracked,
        int(list.status_limit()), std::move(batch),
        [this](const QByteArray &key) { openInventoryStaged(key); })) return invalid();
    if(list.preview_available()){
        worktreePane_->setStageRequest([this,inventoryId](const Pane::Selection &selection,quint64 generation,int total,const QVector<Model::Edit>&edits){
            if(active_||pages_->currentWidget()!=worktreePage_||!hasRepo_||
               selection.treeId.toStdString()!=repo_.tree_id()||selection.stagedSnapshotId.toStdString()!=stagedList_.snapshot_id()){
                worktreePane_->finishStageReview(tr("选区已变化，请重新预览。"));return;
            }
            gitdock::v1::Request r;auto *q=r.mutable_stage_candidate();q->set_tree_id(selection.treeId.toStdString());
            auto *s=q->mutable_selection();s->set_tree_id(q->tree_id());s->set_staged_snapshot_id(selection.stagedSnapshotId.toStdString());
            s->set_path_key(selection.pathKey.toStdString());s->set_selection_id(generation);s->set_inventory_request_id(inventoryId);s->set_limit(200);
            q->set_total_rows(total);for(const auto &id:edits){auto *e=q->add_selected();e->set_hunk(id.hunk);e->set_added(id.added);e->set_ordinal(id.ordinal);}
            queue({Kind::StageCandidate,std::move(r)});
        });
    }
    const auto yesNo=[this](bool value){return value?tr("可用"):tr("不可用");};
    observedCapabilities_=tr("工作树预览：%1；未跟踪清单：%2；批量状态上限：%3。")
        .arg(yesNo(list.preview_available()),yesNo(list.untracked_available())).arg(list.status_limit());
    auto view = std::exchange(workspaceView_, std::nullopt);
    if (view && view->treeId.toStdString() == list.tree_id()) {
        using Target = Pane::ViewState::Target;
        if (!focusInventory) view->target = Target::None;
        else if (view->target == Target::None) view->target = Target::Files;
        worktreePane_->restoreView(*view);
    } else if (focusInventory && count) {
        worktreePane_->setFocus();
    }
    untrackedOpen_->setText(includeUntracked ? tr("重新检查未跟踪路径") : tr("按忽略规则检查未跟踪路径"));
    untrackedOpen_->setVisible(list.untracked_available());
    setStatus(includeUntracked ? tr("已核对忽略规则。共 %1 条路径，包含 %2 条未跟踪路径，未读取未跟踪文件内容。")
        .arg(count).arg(list.untracked_size()) :
        tr("已核对 %1 条路径的索引状态，尚未读取工作树文件内容。").arg(count));
}

void MainWindow::showWorktreePreview(const gitdock::v1::WorktreePreview &page,
                                     const gitdock::v1::WorktreePreviewQuery &q) {
    using namespace gitdock::v1;
    const auto invalid = [this] { offline(tr("未暂存差异与当前文件或分页不符，请重新打开仓库。")); };
    if (pages_->currentWidget() != worktreePage_ || !page.has_selection() ||
        page.selection().SerializeAsString() != q.SerializeAsString() ||
        q.tree_id() != repo_.tree_id() || q.staged_snapshot_id() != stagedList_.snapshot_id() ||
        page.total_rows() > 20000 || page.next_offset() > page.total_rows() ||
        page.lines_size() > int(q.limit()) || page.next_offset() != q.offset() + page.lines_size() ||
        (page.lines_size() == 0 && page.total_rows() != 0)) return invalid();
    Model::Page rows{q.selection_id(), int(q.offset()), int(page.next_offset()), int(page.total_rows()), {}};
    const auto result = disposition(page.disposition());
    if (!result) return invalid();
    rows.disposition = *result;
    if ((page.disposition() == WORKTREE_TEXT) != (page.total_rows() != 0)) return invalid();
    for (const auto &line : page.lines()) {
        if (!line.source_line() || line.source_line() > 100000 || line.display_text().size() > 1024 ||
            (line.kind() != PREVIEW_TEXT && (!line.display_text().empty() ||
                line.truncated() || line.escaped_controls()))) return invalid();
        Model::Line row;
        row.anchor = {line.source_line(), line.added()};
        row.edit=Model::Edit{line.hunk(),line.added(),line.ordinal()};
        switch (line.kind()) {
        case PREVIEW_TEXT: row.kind = Model::Kind::Text; break;
        case PREVIEW_MASKED: row.kind = Model::Kind::Masked; break;
        case PREVIEW_NON_UTF8: row.kind = Model::Kind::NonUtf8; break;
        default: return invalid();
        }
        switch (line.ending()) {
        case PREVIEW_LF: row.ending = Model::Ending::Lf; break;
        case PREVIEW_CRLF: row.ending = Model::Ending::CrLf; break;
        case PREVIEW_NO_FINAL_NEWLINE: row.ending = Model::Ending::NoFinalNewline; break;
        default: return invalid();
        }
        row.text = QString::fromStdString(line.display_text());
        row.truncated = line.truncated();
        row.escapedControls = line.escaped_controls();
        rows.lines.append(std::move(row));
    }
    worktreePane_->receive(std::move(rows));
    setStatus(tr("已检查所选文件的索引与工作树状态。"));
}

namespace {
QVector<WorktreePreviewModel::Edit> stageEdits(const gitdock::v1::StageCandidateQuery &q){
    QVector<WorktreePreviewModel::Edit> edits;for(const auto &e:q.selected())edits.append({e.hunk(),e.added(),e.ordinal()});return edits;
}
WorktreePreviewPane::Selection stageSelection(const gitdock::v1::StageCandidateQuery &q){
    const auto &s=q.selection();return {QByteArray::fromStdString(s.tree_id()),QByteArray::fromStdString(s.staged_snapshot_id()),QByteArray::fromStdString(s.path_key())};
}
}
void MainWindow::stageCandidateFailure(const gitdock::v1::StageCandidateQuery &q,const gitdock::v1::Failure &f){
    if(q.has_selection()&&worktreePane_->stageGenerationMatches(stageSelection(q),q.selection().selection_id()))
        worktreePane_->finishStageReview(QString::fromStdString(f.message())+tr("。未暂存任何行；重新预览后再复核。"));
}
void MainWindow::showStageCandidate(const gitdock::v1::StageCandidate &draft,const gitdock::v1::StageCandidateQuery &q){
    if(!q.has_selection()||!worktreePane_->stageGenerationMatches(stageSelection(q),q.selection().selection_id()))return;
    if(!worktreePane_->stageMatches(stageSelection(q),q.selection().selection_id(),stageEdits(q))){
        worktreePane_->finishStageReview(tr("复核期间选区已改变。旧结果未显示；请重新预览和选择。"));return;
    }
    if(!draft.has_selection()||draft.selection().SerializeAsString()!=q.SerializeAsString()||draft.execution_allowed()||
        draft.candidate_oid().size()!=(repo_.object_format()=="sha256"?64u:40u)||draft.candidate_oid().find_first_not_of("0123456789abcdef")!=std::string::npos||
        (draft.result_mode()!=0100644&&draft.result_mode()!=0100755)||draft.result_bytes()>4*1024*1024||draft.result_lines()>100000||
        q.total_rows()<static_cast<uint32_t>(q.selected_size())||draft.unselected_edits()!=q.total_rows()-q.selected_size()||draft.sensitive_line_hints_size()>64){
        offline(tr("选行候选响应无效，请重新打开仓库。"));return;
    }
    QStringList sensitive;uint32_t prev=0;
    for(auto n:draft.sensitive_line_hints()){if(n<=prev||n>draft.result_lines()){offline(tr("候选敏感行标识无效。"));return;}prev=n;sensitive.append(QString::number(n));}
    worktreePane_->finishStageReview(tr("候选核对完成，未写入索引。重新预览可再次选行。"));
    QString text=tr("已选 %1 条变更；其余 %2 条保留在工作树。\n预计索引：%3 行，%4 字节。\n候选对象：%5")
        .arg(q.selected_size()).arg(draft.unselected_edits()).arg(draft.result_lines()).arg(draft.result_bytes()).arg(QString::fromStdString(draft.candidate_oid()));
    if(!sensitive.isEmpty())text+=tr("\n疑似敏感行：%1%2（原值未返回）").arg(sensitive.join(", "),draft.more_line_hints()?tr(" 等"):QString{});
    text+=tr("\n这是只读候选，未形成备份/执行授权。暂存写门禁未开放，未修改索引或工作文件。");
    QMessageBox::information(this,tr("逐行暂存候选复核（未执行）"),text);
}
void MainWindow::showWorktreeStatus(const gitdock::v1::WorktreeStatus &status,
                                    const gitdock::v1::WorktreeStatusQuery &q) {
    const auto invalid = [this] { offline(tr("工作树检查结果与所选文件不一致，请重新打开仓库。")); };
    if (pages_->currentWidget() != worktreePage_ || !status.has_selection() ||
        status.selection().SerializeAsString() != q.SerializeAsString() ||
        q.tree_id() != repo_.tree_id() || q.staged_snapshot_id() != stagedList_.snapshot_id() ||
        q.path_keys_size() == 0 || q.path_keys_size() > 16 || status.results_size() != q.path_keys_size())
        return invalid();
    QVector<QByteArray> keys;
    QVector<Model::Disposition> results;
    for (int i = 0; i < q.path_keys_size(); ++i) {
        const auto result = disposition(status.results(i));
        if (!result) return invalid();
        keys.append(QByteArray::fromStdString(q.path_keys(i)));
        results.append(*result);
    }
    worktreePane_->receiveStatus(q.selection_id(), keys, results);
    setStatus(tr("已核对所选的 %1 个普通文件。").arg(keys.size()));
}

void MainWindow::worktreeFailure(const Job &job, const gitdock::v1::Failure &failure) {
    const bool busy = failure.code() == gitdock::v1::BUSY;
    const bool loading = job.kind == Kind::Tracked || job.kind == Kind::RefreshInventory;
    const bool stale = failure.code() == gitdock::v1::STALE_CONTEXT || (busy && loading);
    const auto error = stale ? Pane::Error::Stale : busy ? Pane::Error::Busy :
        failure.code() == gitdock::v1::UNSUPPORTED ? Pane::Error::Unavailable : Pane::Error::Failed;
    if (stale) {
        const auto view = workspaceView_ ? *workspaceView_ : worktreePane_->viewState();
        clearStaged();
        workspaceView_ = view;
        stagedBanner_->setText(tr("索引或工作区可能已经变化，请重新刷新暂存区。"));
    }
    if (loading) {
        const QString hint = busy ? tr(" 请等待其他操作完成，再点击「刷新文件状态」。") :
            job.kind == Kind::RefreshInventory && stale ? tr(" 请从顶部工具栏刷新仓库。") :
            tr(" 可点击「刷新文件状态」重新读取索引。");
        worktreePane_->resetInventory(QString::fromStdString(failure.message()) + hint);
        if (worktreeBack_->hasFocus()) {
            updateControls();
            if (job.kind == Kind::RefreshInventory && stale && !busy) refresh_->setFocus();
            else inventoryRefresh_->setFocus();
        }
    } else if (job.kind == Kind::WorktreeStatus) {
        worktreePane_->failStatus(job.request.worktree_status().selection_id(), error);
    } else {
        const auto &q = job.request.worktree_preview();
        worktreePane_->fail(q.selection_id(), int(q.offset()), error);
    }
}
