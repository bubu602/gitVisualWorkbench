#include "MainWindow.h"
#include <QMessageBox>
#include "WorkspaceInventory.h"

#include <QListWidget>
#include <QDialog>
#include <QDialogButtonBox>
#include <QItemSelectionModel>
#include <QSet>
#include <QMessageBox>
#include <QVBoxLayout>
#include <QHeaderView>
#include <QSignalBlocker>
#include <QLabel>
#include <QPushButton>
#include <QStackedWidget>
#include <QTableWidget>
#include <QLineEdit>
#include <QCheckBox>
#include <QFileDialog>
#include <QTabWidget>
#include <limits>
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

void MainWindow::openTrackedFiles(bool monitorFallback) {
    if (!hasRepo_ || repo_.bare() || active_ || pages_->currentWidget() != workspacePage_ ||
        stagedList_.tree_id() != repo_.tree_id() || stagedList_.head_oid() != repo_.head_oid() ||
        stagedList_.snapshot_id().size() != 64) return;
    workspaceView_.reset();
    pages_->setCurrentWidget(worktreePage_);
    // Keep an enabled way out during loading. Only redirect focus on
    // completion if the user hasn't already moved to another control.
    worktreeBack_->setFocus();
    loadTrackedFiles(false,monitorFallback);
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

void MainWindow::loadTrackedFiles(bool includeUntracked,bool monitorFallback) {
    if (pages_->currentWidget() != worktreePage_ || (active_ && !cancelSent_) || !hasRepo_ ||
        (includeUntracked && !untrackedOpen_->isVisible()) ||
        (monitorFallback&&(active_||pending_||includeUntracked||!handshaken_||!core_.ready()||stagedList_.tree_id()!=repo_.tree_id()||
                          stagedList_.head_oid()!=repo_.head_oid()||stagedList_.snapshot_id().size()!=64))) return;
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
    Job job{Kind::Tracked,std::move(r)};if(monitorFallback)job.monitorFallbackScope=currentMonitorFallbackScope();queue(std::move(job));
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
    if(list.raw_selected_available()&&!list.preview_available()){
        worktreePane_->setRawReadRequest([this](const Pane::Selection &selection){
            if(active_||!hasRepo_||pages_->currentWidget()!=worktreePage_)return;
            ordinaryStageIntent_.reset();ordinaryStagePublicationReview_.reset();ordinaryStagePublicationConfirmed_=false;gitdock::v1::Request r;auto *q=r.mutable_raw_worktree_prepare();
            q->set_tree_id(selection.treeId.toStdString());q->set_staged_snapshot_id(selection.stagedSnapshotId.toStdString());q->set_path_key(selection.pathKey.toStdString());
            if(!rawSelectionMatches(*q)){setStatus(tr("所选索引路径已变化，未读取。"));return;}
            queue({Kind::RawWorktreePrepare,std::move(r)});
        });
        if(!repo_.head_oid().empty())worktreePane_->setTwoLayerReadRequest([this](const Pane::Selection &selection){
            if(active_||!hasRepo_||pages_->currentWidget()!=worktreePage_)return;
            ordinaryStageIntent_.reset();ordinaryTwoLayerIndexOid_.clear();
            gitdock::v1::Request r;auto *q=r.mutable_raw_worktree_prepare();
            q->set_tree_id(selection.treeId.toStdString());q->set_staged_snapshot_id(selection.stagedSnapshotId.toStdString());q->set_path_key(selection.pathKey.toStdString());
            const auto epoch=worktreePane_->selectionEpoch();
            if(!rawSelectionMatches(*q)||!epoch||epoch==std::numeric_limits<quint64>::max())return;
            ordinaryTwoLayerEpoch_=epoch;queue({Kind::OrdinaryTwoLayerPrepare,std::move(r)});
        });
    }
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
    observedCapabilities_=tr("标准工作树预览：%1；未跟踪清单：%2；批量状态上限：%3；独立原始字节比较入口：%4。")
        .arg(yesNo(list.preview_available()),yesNo(list.untracked_available())).arg(list.status_limit()).arg(yesNo(list.raw_selected_available()));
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

bool MainWindow::rawSelectionMatches(const gitdock::v1::RawWorktreePrepareQuery &q) const{
    if(!hasRepo_||pages_->currentWidget()!=worktreePage_||q.tree_id()!=repo_.tree_id()||
       q.staged_snapshot_id()!=stagedList_.snapshot_id()||!worktreePane_->hasInventory(QByteArray::fromStdString(q.tree_id()),QByteArray::fromStdString(q.staged_snapshot_id())))return false;
    const auto selected=worktreePane_->viewState().selected;
    const auto path=QByteArray::fromStdString(q.path_key());
    if(selected.size()!=1||selected.first()!=path||path.isEmpty())return false;
    // The user must be able to inspect the exact selected path before
    // consent. Never authorize a lossy display-path approximation.
    const QString shown=QString::fromUtf8(path);
    if(shown.toUtf8()!=path)return false;
    for(const auto ch:shown)if(ch.category()==QChar::Other_Control||ch.category()==QChar::Other_Format)return false;
    return true;
}
void MainWindow::showRawWorktreePlan(const gitdock::v1::RawWorktreePlan &plan,const gitdock::v1::RawWorktreePrepareQuery &q,quint64 id){
    if(!plan.has_selection()||plan.selection().SerializeAsString()!=q.SerializeAsString()||
       plan.plan_id()!=id||!plan.raw_only()||plan.max_rows()!=200||plan.index_oid().size()!=(repo_.object_format()=="sha256"?64u:40u)||plan.index_oid().find_first_not_of("0123456789abcdef")!=std::string::npos){offline(tr("原始字节比较预检响应与所选路径不一致。"));return;}
    const bool stage=ordinaryStageIntent_&&ordinaryStageIntent_->SerializeAsString()==q.SerializeAsString();
    ordinaryStageIntent_.reset();
    auto reply=[&](bool confirm){
        if(active_)return;
        gitdock::v1::Request request;
        if(stage){auto *preview=request.mutable_ordinary_stage_preview();*preview->mutable_selection()=q;preview->set_raw_plan_id(plan.plan_id());preview->set_confirm_private_preview(confirm);queue({Kind::OrdinaryStagePreview,std::move(request)});}
        else{auto *read=request.mutable_raw_worktree_read();*read->mutable_selection()=q;read->set_plan_id(plan.plan_id());read->set_confirm_raw_read(confirm);queue({Kind::RawWorktreeRead,std::move(request)});}
    };
    if(!rawSelectionMatches(q)){reply(false);return;}
    const auto path=QString::fromUtf8(QByteArray::fromStdString(q.path_key()));
    QMessageBox prompt(QMessageBox::Question,stage?tr("授权读取单个文件以预览私有分块候选"):tr("授权读取单个已跟踪文件"),
        tr("仓库：%1\n确切路径：%2\n索引对象：%3\n\n只读取此文件并与已核对的索引 blob 比较原始字节。未证明全局/系统转换规则等价，不代表 Git 工作树状态，也不提供暂存或写入权限。仅展示最多 200 个脱敏差异行。")
            .arg(QString::fromStdString(repo_.root()),path,QString::fromStdString(plan.index_oid()))+(stage?tr("\n仅生成独立候选选区；任何实际索引修改均禁止。"):QString()),
        QMessageBox::Yes|QMessageBox::Cancel,this);
    prompt.setObjectName("rawWorktreeConsent");prompt.setTextFormat(Qt::PlainText);prompt.setDefaultButton(QMessageBox::Cancel);
    auto *accept=prompt.button(QMessageBox::Yes);if(accept)accept->setText(stage?tr("授权此文件，仅预览私有分块"):tr("授权仅此文件的原始字节读取"));
    const auto decision=prompt.exec();reply(decision==QMessageBox::Yes&&rawSelectionMatches(q));
}
void MainWindow::showRawWorktreeRead(const gitdock::v1::RawWorktreeRead &result,const gitdock::v1::RawWorktreeReadQuery &q){
    using namespace gitdock::v1;
    if(!q.confirm_raw_read()||!q.has_selection()||!result.has_selection()||result.selection().SerializeAsString()!=q.selection().SerializeAsString()||
       result.plan_id()!=q.plan_id()||!result.raw_only()||result.lines_size()>200||result.total_rows()>20000||result.total_rows()<uint32_t(result.lines_size())||
       result.truncated()!=(result.total_rows()>uint32_t(result.lines_size()))||(result.disposition()==WORKTREE_TEXT)!=(result.total_rows()>0)){
        offline(tr("原始字节比较响应格式不一致。"));return;}
    if(!rawSelectionMatches(q.selection())){setStatus(tr("原始字节结果属于旧选择，未展示。"));return;}
    QString state;
    switch(result.disposition()){
    case WORKTREE_TEXT:state=tr("原始字节行差异：%1 行").arg(result.total_rows());break;
    case WORKTREE_EQUAL_BYTES:state=tr("两份原始字节一致；不代表 Git 干净。");break;
    case WORKTREE_MISSING_OR_UNRESOLVED:state=tr("文件缺失或无法解析；不代表 Git 删除。");break;
    case WORKTREE_MODE_UNVERIFIED:state=tr("文件模式未能核对；不显示内容。");break;
    case WORKTREE_BINARY:state=tr("二进制或非文本；不显示内容。");break;
    case WORKTREE_LINE_LIMIT:state=tr("行超过比较预算；不显示内容。");break;
    default:offline(tr("未知原始字节比较状态"));return;
    }
    QDialog d(this);d.setWindowTitle(tr("所选文件原始字节比较（非 Git 状态）"));d.resize(1000,620);auto *l=new QVBoxLayout(&d);
    auto *summary=new QLabel(tr("仓库：%1\n路径：%2\n%3%4\n未核对全局/系统转换；不代表 Git 状态，不形成写入选区。")
        .arg(QString::fromStdString(repo_.root()),QString::fromUtf8(QByteArray::fromStdString(q.selection().path_key())),state,result.truncated()?tr("（仅前 200 行；其余未展示）"):QString()));
    summary->setObjectName("rawWorktreeResult");summary->setWordWrap(true);summary->setTextFormat(Qt::PlainText);l->addWidget(summary);
    auto *table=new QTableWidget(result.lines_size(),4);table->setObjectName("rawWorktreeRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setHorizontalHeaderLabels({tr("侧"),tr("原行号"),tr("行尾"),tr("脱敏原始字节行")});table->horizontalHeader()->setSectionResizeMode(3,QHeaderView::Stretch);l->addWidget(table,1);
    for(int i=0;i<result.lines_size();i++){
        const auto &row=result.lines(i);
        if(!row.source_line()||row.source_line()>100000||row.display_text().size()>1024||
           (row.kind()!=PREVIEW_TEXT&&row.kind()!=PREVIEW_MASKED&&row.kind()!=PREVIEW_NON_UTF8)||
           (row.kind()!=PREVIEW_TEXT&&!row.display_text().empty())){offline(tr("原始字节行格式不一致。"));return;}
        table->setItem(i,0,new QTableWidgetItem(row.added()?"+":"−"));table->setItem(i,1,new QTableWidgetItem(QString::number(row.source_line())));
        QString value=row.kind()==PREVIEW_MASKED?tr("[敏感内容已隐藏]"):row.kind()==PREVIEW_NON_UTF8?tr("[非 UTF-8 内容未展示]"):QString::fromStdString(row.display_text());
        const auto ending=row.ending()==PREVIEW_LF?QStringLiteral("LF"):row.ending()==PREVIEW_CRLF?QStringLiteral("CRLF"):row.ending()==PREVIEW_NO_FINAL_NEWLINE?tr("无末尾换行"):QString();
        if(ending.isEmpty()){offline(tr("原始字节行尾格式不一致。"));return;}
        table->setItem(i,2,new QTableWidgetItem(ending));if(row.truncated())value+=tr("（截断）");if(row.escaped_controls())value+=tr("（控制字符已转义）");table->setItem(i,3,new QTableWidgetItem(value));
    }
    auto *stageButton=new QPushButton(tr("打开分块候选（仅私有）"));stageButton->setObjectName("ordinaryStageCandidateOpen");stageButton->setEnabled(result.disposition()==WORKTREE_TEXT&&!result.truncated());l->addWidget(stageButton);
    auto *close=new QPushButton(tr("关闭"));l->addWidget(close);bool stage=false;
    connect(stageButton,&QPushButton::clicked,&d,[&]{stage=true;d.accept();});connect(close,&QPushButton::clicked,&d,&QDialog::reject);close->setFocus();
    if(d.exec()==QDialog::Accepted&&stage&&!active_&&rawSelectionMatches(q.selection())){
        ordinaryStageIntent_=q.selection();gitdock::v1::Request request;*request.mutable_raw_worktree_prepare()=q.selection();queue({Kind::RawWorktreePrepare,std::move(request)});
    }
}

void MainWindow::showOrdinaryStagePreview(const gitdock::v1::OrdinaryStagePreview &p,const gitdock::v1::OrdinaryStagePreviewQuery &q,quint64 id){
    using namespace gitdock::v1;
    if(!q.confirm_private_preview()||!q.has_selection()||!p.has_selection()||p.selection().SerializeAsString()!=q.selection().SerializeAsString()||
       p.session_id()!=id||!p.raw_only()||p.execution_allowed()||!p.total_rows()||p.total_rows()>200||p.lines_size()!=int(p.total_rows())){
        offline(tr("分块私有预览响应与选区不一致"));return;
    }
    auto decline=[&]{
        if(active_)return;gitdock::v1::Request r;auto *build=r.mutable_ordinary_stage_build();*build->mutable_selection()=q.selection();
        build->set_session_id(id);build->set_total_rows(p.total_rows());build->set_confirm_private_candidate(false);queue({Kind::OrdinaryStageBuild,std::move(r)});
    };
    if(!rawSelectionMatches(q.selection())){decline();return;}
    QDialog d(this);d.setWindowTitle(tr("原始字节分块候选（非实际暂存）"));d.resize(1050,640);auto *l=new QVBoxLayout(&d);
    auto *info=new QLabel(tr("文件：%1\n索引对象：%2\n仅生成应用私有索引候选，实际索引、HEAD、工作树绝不写入。完整差异最多 200 行；遮盖行需额外私有确认；截断及非 UTF-8 行不允许选取。")
        .arg(QString::fromUtf8(QByteArray::fromStdString(q.selection().path_key())),QString::fromStdString(p.old_index_oid())));
    info->setWordWrap(true);info->setTextFormat(Qt::PlainText);l->addWidget(info);
    auto *table=new QTableWidget(p.lines_size(),4);table->setObjectName("ordinaryStageSelectionRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::ExtendedSelection);
    table->setHorizontalHeaderLabels({tr("块"),tr("侧"),tr("原行号"),tr("脱敏行")});table->horizontalHeader()->setSectionResizeMode(3,QHeaderView::Stretch);l->addWidget(table,1);
    QSet<QString> seen;
    for(int i=0;i<p.lines_size();++i){
        const auto &row=p.lines(i);const auto identifier=QStringLiteral("%1/%2/%3").arg(row.hunk()).arg(row.added()).arg(row.ordinal());
        if(row.hunk()>=p.total_rows()||row.ordinal()>=p.total_rows()||seen.contains(identifier)||!row.source_line()||row.source_line()>100000||row.display_text().size()>1024||
           (row.kind()!=PREVIEW_TEXT&&row.kind()!=PREVIEW_MASKED&&row.kind()!=PREVIEW_NON_UTF8)||(row.kind()!=PREVIEW_TEXT&&!row.display_text().empty())){offline(tr("分块预览行身份无效"));return;}
        seen.insert(identifier);QString value=row.kind()==PREVIEW_TEXT?QString::fromStdString(row.display_text()):row.kind()==PREVIEW_MASKED?tr("[敏感内容已隐藏]"):tr("[非 UTF-8 内容未展示]");
        if(row.truncated())value+=tr("（截断）");if(row.escaped_controls())value+=tr("（控制字符转义）");
        const QStringList cells={QString::number(row.hunk()+1),row.added()?"+":"−",QString::number(row.source_line()),value};
        for(int j=0;j<4;j++){auto *item=new QTableWidgetItem(cells[j]);if((row.kind()!=PREVIEW_TEXT&&row.kind()!=PREVIEW_MASKED)||row.truncated())item->setFlags(item->flags()&~Qt::ItemIsSelectable);table->setItem(i,j,item);}
    }
    auto *buttons=new QDialogButtonBox;l->addWidget(buttons);
    auto *block=buttons->addButton(tr("选择当前完整块"),QDialogButtonBox::ActionRole);block->setObjectName("ordinaryStageSelectBlock");
    connect(block,&QPushButton::clicked,&d,[&]{
        const int row=table->currentRow();if(row<0||row>=p.lines_size())return;const auto hunk=p.lines(row).hunk();
        for(int i=0;i<p.lines_size();++i)if(p.lines(i).hunk()==hunk&&!(table->item(i,0)->flags()&Qt::ItemIsSelectable)){info->setText(tr("当前块包含截断或非 UTF-8 行，不能选择完整块。"));return;}
        table->clearSelection();
        for(int i=0;i<p.lines_size();++i)if(p.lines(i).hunk()==hunk)table->selectionModel()->select(table->model()->index(i,0),QItemSelectionModel::Select|QItemSelectionModel::Rows);
    });
    auto *run=buttons->addButton(tr("创建所选行的私有候选"),QDialogButtonBox::AcceptRole);run->setObjectName("ordinaryStageBuild");run->setEnabled(false);
    auto *publish=buttons->addButton(tr("实际暂存预检（严格条件）"),QDialogButtonBox::ActionRole);publish->setObjectName("ordinaryStagePublicationReviewOpen");publish->setEnabled(false);
    bool realReview=false;
    auto *close=buttons->addButton(tr("取消"),QDialogButtonBox::RejectRole);close->setDefault(true);
    connect(table,&QTableWidget::itemSelectionChanged,&d,[&]{
        const bool selected=!table->selectionModel()->selectedRows().isEmpty();run->setEnabled(selected);
#if defined(Q_OS_LINUX)
        publish->setEnabled(selected&&!repo_.head_oid().empty());
#endif
    });
    connect(run,&QPushButton::clicked,&d,&QDialog::accept);connect(publish,&QPushButton::clicked,&d,[&]{realReview=true;d.accept();});connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||active_||!rawSelectionMatches(q.selection())){decline();return;}
    const auto rows=table->selectionModel()->selectedRows();
    if(rows.isEmpty()){decline();return;}
    QMessageBox consent(QMessageBox::Question,tr("确认创建私有分块候选"),tr("仅使用选定的 %1 行共 %2 行，在应用私有对象及索引副本中构建并回读。实际仓库绝不写入；不会自动替换整文件。")
       .arg(rows.size()).arg(p.total_rows()),QMessageBox::Yes|QMessageBox::Cancel,this);
    consent.setObjectName("ordinaryStageBuildConsent");consent.setTextFormat(Qt::PlainText);consent.setDefaultButton(QMessageBox::Cancel);
    if(consent.exec()!=QMessageBox::Yes||active_||!rawSelectionMatches(q.selection())){decline();return;}
    gitdock::v1::Request r;auto *build=r.mutable_ordinary_stage_build();*build->mutable_selection()=q.selection();build->set_session_id(id);build->set_total_rows(p.total_rows());build->set_confirm_private_candidate(true);
    int masked=0;
    for(const auto &index:rows){
        if(index.row()<0||index.row()>=p.lines_size()){decline();return;}
        const auto &row=p.lines(index.row());if((row.kind()!=PREVIEW_TEXT&&row.kind()!=PREVIEW_MASKED)||row.truncated()){decline();return;}
        if(row.kind()==PREVIEW_MASKED)++masked;
        auto *edit=build->add_selected();edit->set_hunk(row.hunk());edit->set_added(row.added());edit->set_ordinal(row.ordinal());
    }
    if(masked){
        QMessageBox extra(QMessageBox::Question,tr("确认遮盖行"),tr("所选行含 %1 条遮盖内容。仅在私有候选保留其原始字节，内容不会显示，不修改实际仓库。").arg(masked),QMessageBox::Yes|QMessageBox::Cancel,this);
        extra.setObjectName("ordinaryStageMaskedConsent");extra.setTextFormat(Qt::PlainText);extra.setDefaultButton(QMessageBox::Cancel);
        if(extra.exec()!=QMessageBox::Yes||active_||!rawSelectionMatches(q.selection())){decline();return;}
        build->set_confirm_masked_rows(true);
    }
    if(realReview){
        QMessageBox actual(QMessageBox::Question,tr("授权严格实际暂存预检"),tr("仅核对原始选区并独立构建原生候选；尚不写入真实索引或源对象。需要另外创建持久备份并最终确认。"),QMessageBox::Yes|QMessageBox::Cancel,this);
        actual.setObjectName("ordinaryStagePublicationReviewConsent");actual.setTextFormat(Qt::PlainText);actual.setDefaultButton(QMessageBox::Cancel);
        if(actual.exec()!=QMessageBox::Yes||active_||!rawSelectionMatches(q.selection())){decline();return;}
        QMessageBox newObject(QMessageBox::Question,tr("新候选对象预检"),tr("若候选 blob 尚未在源对象库存在，是否允许仅在私有仓库生成并核验其原生对象？这不会写入真实源。未授权则只接受源已存在的对象。"),QMessageBox::Yes|QMessageBox::No,this);
        newObject.setObjectName("ordinaryStagePublicationNewBlobReviewConsent");newObject.setTextFormat(Qt::PlainText);newObject.setDefaultButton(QMessageBox::No);
        const bool allowNew=newObject.exec()==QMessageBox::Yes;
        if(active_||!rawSelectionMatches(q.selection())){decline();return;}
        OrdinaryStageBuildQuery selected=*build;r.clear_action();auto *request=r.mutable_ordinary_stage_publication_review();*request->mutable_selection()=std::move(selected);request->set_explicitly_review_real_stage(true);request->set_explicitly_review_new_blob(allowNew);
        ordinaryStagePublicationReview_.reset();ordinaryStagePublicationConfirmed_=false;queue({Kind::OrdinaryStagePublicationReview,std::move(r)});
    }else queue({Kind::OrdinaryStageBuild,std::move(r)});
}
void MainWindow::showOrdinaryStageCandidate(const gitdock::v1::OrdinaryStageCandidate &v,const gitdock::v1::OrdinaryStageBuildQuery &q){
    using namespace gitdock::v1;
    if(!q.confirm_private_candidate()||!q.has_selection()||!v.has_selection()||v.selection().SerializeAsString()!=q.selection().SerializeAsString()||
       v.session_id()!=q.session_id()||!v.raw_only()||v.execution_allowed()||!v.private_index_verified()||!v.blob_readback_verified()||
       uint32_t(q.selected_size())>q.total_rows()||v.unselected_edits()!=q.total_rows()-uint32_t(q.selected_size())||v.preview_rows_size()>200||
       (v.preview_truncated()?uint32_t(v.preview_rows_size())>=v.result_lines():uint32_t(v.preview_rows_size())!=v.result_lines())){
        offline(tr("私有索引候选回读响应不一致"));return;
    }
    if(!rawSelectionMatches(q.selection())){setStatus(tr("候选属于旧选择，未展示。"));return;}
    QDialog d(this);d.setWindowTitle(tr("私有分块候选回读通过"));d.resize(900,620);auto *l=new QVBoxLayout(&d);
    auto *status=new QLabel(tr("实际私有 Git 对象：%1\n旧索引对象：%2\n候选大小：%3 字节 / %4 行\n未选差异行：%5；其他索引记录原样回读：%6\n真实索引与工作区未修改。候选不可执行、未形成发布权限。")
        .arg(QString::fromStdString(v.candidate_oid()),QString::fromStdString(v.old_index_oid())).arg(v.result_bytes()).arg(v.result_lines()).arg(v.unselected_edits()).arg(v.other_index_records_verified()));
    status->setObjectName("ordinaryStageCandidateResult");status->setWordWrap(true);status->setTextFormat(Qt::PlainText);l->addWidget(status);
    auto *heading=new QLabel(v.preview_truncated()?tr("实际私有索引回读（仅前 200 行）"):tr("实际私有索引回读"));l->addWidget(heading);
    auto *table=new QTableWidget(v.preview_rows_size(),3);table->setObjectName("ordinaryStageCandidateRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setHorizontalHeaderLabels({tr("候选行"),tr("行尾"),tr("脱敏回读")});table->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);l->addWidget(table,1);
    for(int i=0;i<v.preview_rows_size();++i){
        const auto &row=v.preview_rows(i);if(row.line_number()!=uint32_t(i+1)||row.display_text().size()>1024||(row.kind()!=PREVIEW_TEXT&&row.kind()!=PREVIEW_MASKED&&row.kind()!=PREVIEW_NON_UTF8)||(row.kind()!=PREVIEW_TEXT&&!row.display_text().empty())){offline(tr("候选回读行格式不一致"));return;}
        const auto ending=row.ending()==PREVIEW_LF?QStringLiteral("LF"):row.ending()==PREVIEW_CRLF?QStringLiteral("CRLF"):row.ending()==PREVIEW_NO_FINAL_NEWLINE?tr("无末尾换行"):QString();
        if(ending.isEmpty()){offline(tr("候选回读行尾格式不一致"));return;}
        auto value=row.kind()==PREVIEW_TEXT?QString::fromStdString(row.display_text()):row.kind()==PREVIEW_MASKED?tr("[敏感内容已隐藏]"):tr("[非 UTF-8 内容未展示]");
        if(row.truncated())value+=tr("（截断）");if(row.escaped_controls())value+=tr("（控制字符转义）");
        table->setItem(i,0,new QTableWidgetItem(QString::number(row.line_number())));table->setItem(i,1,new QTableWidgetItem(ending));table->setItem(i,2,new QTableWidgetItem(value));
    }
    auto *close=new QPushButton(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::accept);d.exec();
}

// Strict ordinary selected-line transaction. No implicit stage from private
// candidate; separate vault and final consent before native publication.
void MainWindow::showOrdinaryStagePublicationReview(const gitdock::v1::OrdinaryStagePublicationReview &v,const gitdock::v1::OrdinaryStagePublicationReviewQuery &q){
    using namespace gitdock::v1;
    if(!q.explicitly_review_real_stage()||!q.has_selection()||!q.selection().has_selection()||!v.has_selection()||
       v.selection().SerializeAsString()!=q.selection().selection().SerializeAsString()||v.session_id()!=q.selection().session_id()||
       v.plan_id().size()!=32||v.head_oid()!=repo_.head_oid()||v.source_candidate_exists()==v.new_blob_required()||(v.new_blob_required()&&!q.explicitly_review_new_blob())||!v.private_index_verified()||!v.raw_only()||
       v.selected_edits()!=uint32_t(q.selection().selected_size())||v.selected_edits()+v.unselected_edits()!=q.selection().total_rows()){
        offline(tr("实际暂存预检响应不一致"));return;
    }
    if(!rawSelectionMatches(v.selection())){setStatus(tr("实际暂存预检属于旧选择。"));return;}
    ordinaryStagePublicationReview_=v;ordinaryStagePublicationConfirmed_=false;
    QDialog d(this);d.setWindowTitle(tr("实际所选行暂存 · 严格预检"));d.resize(850,400);auto *l=new QVBoxLayout(&d);
    auto *summary=new QLabel(tr("路径：%1\nHEAD：%2\n原索引对象：%3\n候选对象：%4\n选中 %5 行；未选 %6 行。独立原生候选已验证，实际索引未写入。")
      .arg(QString::fromUtf8(QByteArray::fromStdString(v.selection().path_key())),QString::fromStdString(v.head_oid()),QString::fromStdString(v.old_index_oid()),QString::fromStdString(v.candidate_oid())).arg(v.selected_edits()).arg(v.unselected_edits()));
    summary->setObjectName("ordinaryStagePublicationReviewStatus");summary->setTextFormat(Qt::PlainText);summary->setWordWrap(true);l->addWidget(summary);
    auto *policy=new QLabel(tr("仅受支持 Linux、构建固定 Git、直接仓库、严格配置及无属性转换。真实操作使用所选原始字节，不运行环境转换，也不宣称环境 Git 状态等价。"));policy->setWordWrap(true);l->addWidget(policy);
    auto *objectState=new QLabel(v.new_blob_required()?tr("源候选对象尚不存在；已在私有仓库生成并核验。最终确认才会创建一个新 blob；失败可能保留未引用对象，不自动清理。"):tr("源候选对象已存在并核验，无需创建新对象。"));
    objectState->setObjectName("ordinaryStagePublicationObjectState");objectState->setWordWrap(true);objectState->setTextFormat(Qt::PlainText);l->addWidget(objectState);
    auto *vault=new QLineEdit;vault->setObjectName("ordinaryStagePublicationVault");vault->setPlaceholderText(tr("空的项目外私有 0700 持久备份目录"));l->addWidget(vault);
    auto *browse=new QPushButton(tr("选择备份目录…"));l->addWidget(browse);
    connect(browse,&QPushButton::clicked,&d,[&]{auto path=QFileDialog::getExistingDirectory(&d,tr("选择空的私有持久备份目录"));if(!path.isEmpty())vault->setText(path);});
    auto *consent=new QCheckBox(tr("授权再次读取所选文件，备份完整原索引、原索引 blob、候选原字节与含潜在敏感数据的工作文件"));consent->setObjectName("ordinaryStagePublicationBackupConsent");l->addWidget(consent);
    auto *backup=new QPushButton(tr("独立持久备份"));backup->setObjectName("ordinaryStagePublicationBackupRun");backup->setEnabled(false);l->addWidget(backup);
    auto enable=[&]{backup->setEnabled(consent->isChecked()&&!vault->text().isEmpty());};
    connect(vault,&QLineEdit::textChanged,&d,[&](const QString&){enable();});connect(consent,&QCheckBox::toggled,&d,[&](bool){enable();});
    connect(backup,&QPushButton::clicked,&d,&QDialog::accept);auto *close=new QPushButton(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);close->setFocus();
    if(d.exec()!=QDialog::Accepted||active_||!rawSelectionMatches(v.selection())||!consent->isChecked())return;
    Request r;auto *b=r.mutable_ordinary_stage_publication_backup();b->set_tree_id(v.selection().tree_id());b->set_plan_id(v.plan_id());
    b->set_vault_directory(vault->text().toUtf8().toStdString());b->set_explicitly_create_backup(true);b->set_explicitly_recheck_selected(true);
    queue({Kind::OrdinaryStagePublicationBackup,std::move(r)});
}
void MainWindow::showOrdinaryStagePublicationBackup(const gitdock::v1::OrdinaryStagePublicationBackup &v,const gitdock::v1::OrdinaryStagePublicationBackupQuery &q){
    using namespace gitdock::v1;
    if(!ordinaryStagePublicationReview_||!q.explicitly_create_backup()||!q.explicitly_recheck_selected()||!v.independently_verified()||
       v.tree_id()!=q.tree_id()||v.plan_id()!=q.plan_id()||v.plan_id()!=ordinaryStagePublicationReview_->plan_id()||v.vault_directory()!=q.vault_directory()||
       v.receipt_digest().size()!=32||v.backup_digest().size()!=32||v.challenge().size()!=32||v.backup_relative_path().empty()||v.receipt_relative_path().empty()){
        offline(tr("实际暂存备份响应不一致"));return;
    }
    const auto review=*ordinaryStagePublicationReview_;if(!rawSelectionMatches(review.selection())){setStatus(tr("备份属于旧选择，实际索引未写入。"));return;}
    QDialog d(this);d.setWindowTitle(tr("实际所选行暂存 · 持久备份及最终确认"));d.resize(850,420);auto *l=new QVBoxLayout(&d);
    auto *summary=new QLabel(tr("路径：%1\n候选：%2\n备份：%3/%4\n收据：%5\n原索引、原 blob 及工作文件已独立核对。最终确认前不会写入源。")
        .arg(QString::fromUtf8(QByteArray::fromStdString(review.selection().path_key())),QString::fromStdString(review.candidate_oid()),
             QString::fromStdString(v.vault_directory()),QString::fromStdString(v.backup_relative_path()),QString::fromStdString(v.receipt_relative_path())));
    summary->setObjectName("ordinaryStagePublicationBackupStatus");summary->setTextFormat(Qt::PlainText);summary->setWordWrap(true);l->addWidget(summary);
    auto *consent=new QCheckBox(tr("确认将仅选中的原始行（含已确认遮盖行的原字节）写入真实索引，工作文件与 HEAD 不变，并同意再次核对"));
    consent->setObjectName("ordinaryStagePublicationFinalConsent");l->addWidget(consent);
    auto *objectConsent=new QCheckBox(tr("明确同意创建该一个原生 blob；若后续索引发布失败，可能保留未引用对象，不清理、不重试"));
    objectConsent->setObjectName("ordinaryStagePublicationNewBlobFinalConsent");objectConsent->setVisible(review.new_blob_required());l->addWidget(objectConsent);
    auto *run=new QPushButton(tr("最终确认真实暂存"));run->setObjectName("ordinaryStagePublicationConfirmRun");run->setEnabled(false);l->addWidget(run);
    auto enable=[&]{run->setEnabled(consent->isChecked()&&(!review.new_blob_required()||objectConsent->isChecked()));};
    connect(consent,&QCheckBox::toggled,&d,[&](bool){enable();});connect(objectConsent,&QCheckBox::toggled,&d,[&](bool){enable();});connect(run,&QPushButton::clicked,&d,&QDialog::accept);
    auto *close=new QPushButton(tr("取消（保留备份）"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);close->setFocus();
    if(d.exec()!=QDialog::Accepted||active_||!rawSelectionMatches(review.selection())||!consent->isChecked()||(review.new_blob_required()&&!objectConsent->isChecked())||ordinaryStagePublicationConfirmed_)return;
    QMessageBox final(QMessageBox::Warning,tr("确认真实索引修改"),review.new_blob_required()?tr("先创建唯一已验证的新原生 blob，再写入所选行索引；失败可能保留未引用对象。不会覆盖、清理、重试，不写工作文件、不提交、不联网。"):tr("只写入已验证的所选行候选；不写工作文件、不提交、不联网。失败或未知不重试。"),QMessageBox::Yes|QMessageBox::Cancel,this);
    final.setObjectName("ordinaryStagePublicationFinalConfirm");final.setTextFormat(Qt::PlainText);final.setDefaultButton(QMessageBox::Cancel);
    if(final.exec()!=QMessageBox::Yes||active_||!rawSelectionMatches(review.selection()))return;
    ordinaryStagePublicationConfirmed_=true;Request r;auto *b=r.mutable_ordinary_stage_publication_confirm();b->set_tree_id(v.tree_id());b->set_plan_id(v.plan_id());
    b->set_receipt_digest(v.receipt_digest());b->set_challenge(v.challenge());b->set_explicitly_confirmed(true);b->set_explicitly_recheck_selected(true);b->set_explicitly_publish_new_blob(review.new_blob_required());
    queue({Kind::OrdinaryStagePublicationConfirm,std::move(r)});
}
void MainWindow::showOrdinaryStagePublicationStatus(const gitdock::v1::OrdinaryStagePublicationStatus &v,const std::string &tree,const std::string &plan){
    using namespace gitdock::v1;
    if(!ordinaryStagePublicationReview_||!ordinaryStagePublicationConfirmed_||v.tree_id()!=tree||v.plan_id()!=plan||
       v.plan_id()!=ordinaryStagePublicationReview_->plan_id()||v.index_only()==ordinaryStagePublicationReview_->new_blob_required()||
       (!ordinaryStagePublicationReview_->new_blob_required()&&(v.new_blob_may_exist()||v.new_blob_verified()))||
       (v.phase()==ORDINARY_STAGE_PUBLICATION_PHASE_COMPLETED&&(!v.readback_verified()||!v.durable_backup_verified()||!v.working_file_retained()||v.verified_candidate_oid()!=ordinaryStagePublicationReview_->candidate_oid()||
          (ordinaryStagePublicationReview_->new_blob_required()&&(!v.new_blob_may_exist()||!v.new_blob_verified()))))){
        offline(tr("实际暂存结果无法证实，需人工核对源索引及持久备份，禁止重试。"));return;
    }
    QDialog d(this);d.setWindowTitle(tr("实际所选行暂存 · 事务结果"));d.resize(820,320);auto *l=new QVBoxLayout(&d);
    auto *status=new QLabel(tr("%1\n持久备份：%2；源索引读回：%3；工作文件保留：%4\n已验证对象：%5")
        .arg(QString::fromStdString(v.message()),v.durable_backup_verified()?tr("已核验"):tr("未核验"),
            v.readback_verified()?tr("已核验"):tr("未证实"),v.working_file_retained()?tr("已核验"):tr("未证实"),
            QString::fromStdString(v.verified_candidate_oid())));
    status->setObjectName("ordinaryStagePublicationResult");status->setWordWrap(true);status->setTextFormat(Qt::PlainText);l->addWidget(status);
    if(ordinaryStagePublicationReview_->new_blob_required()){
        auto *objectStatus=new QLabel(v.new_blob_verified()?tr("新原生 blob 已在源对象库独立读回。"):v.new_blob_may_exist()?tr("新对象可能已创建，索引结果未证实。保留持久收据，不自动清理或重试。"):tr("未证实创建新源对象。"));
        objectStatus->setObjectName("ordinaryStagePublicationNewBlobResult");objectStatus->setWordWrap(true);l->addWidget(objectStatus);
    }
    auto *close=new QPushButton(tr("关闭并刷新工作区"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::accept);d.exec();
    if(hasRepo_&&!active_&&repo_.tree_id()==tree){ordinaryStagePublicationReview_.reset();leavePreview();pages_->setCurrentWidget(workspacePage_);loadStaged();}
}

// GD021: explicitly compare both layers from the same verified ordinary
// selected-file observation; no stage/edit IDs or ambient status claim.
void MainWindow::showOrdinaryTwoLayerPlan(const gitdock::v1::RawWorktreePlan &plan,const gitdock::v1::RawWorktreePrepareQuery &q,quint64 id){
    const auto epoch=ordinaryTwoLayerEpoch_;
    if(!plan.has_selection()||plan.selection().SerializeAsString()!=q.SerializeAsString()||plan.plan_id()!=id||!plan.raw_only()||plan.max_rows()!=200||
       plan.index_oid().size()!=(repo_.object_format()=="sha256"?64u:40u)||plan.index_oid().find_first_not_of("0123456789abcdef")!=std::string::npos){
        offline(tr("两层原始比较预检与选择不一致。"));return;
    }
    ordinaryTwoLayerIndexOid_=plan.index_oid();
    const auto current=[&]{return epoch&&epoch!=std::numeric_limits<quint64>::max()&&epoch==ordinaryTwoLayerEpoch_&&
        epoch==worktreePane_->selectionEpoch()&&rawSelectionMatches(q);};
    auto reply=[&](bool consent){
        if(active_)return;gitdock::v1::Request request;auto *read=request.mutable_ordinary_two_layer();
        *read->mutable_selection()=q;read->set_plan_id(plan.plan_id());read->set_selection_epoch(epoch);read->set_confirm_raw_read(consent);
        queue({Kind::OrdinaryTwoLayerRead,std::move(request)});
    };
    if(!current()){reply(false);return;}
    QMessageBox prompt(QMessageBox::Question,tr("授权核对所选文件的两层差异"),
        tr("仓库：%1\n精确路径：%2\n固定 HEAD：%3\n索引对象：%4\n\n只读取所选普通文件，分别比较 HEAD→索引和索引→工作树原始字节；每层最多展示 200 个脱敏差异行。不代表环境 Git 状态，不授权任何写入。")
            .arg(QString::fromStdString(repo_.root()),QString::fromUtf8(QByteArray::fromStdString(q.path_key())),QString::fromStdString(repo_.head_oid()),QString::fromStdString(plan.index_oid())),
        QMessageBox::Yes|QMessageBox::Cancel,this);
    prompt.setObjectName("ordinaryTwoLayerConsent");prompt.setTextFormat(Qt::PlainText);prompt.setDefaultButton(QMessageBox::Cancel);
    if(auto *yes=prompt.button(QMessageBox::Yes))yes->setText(tr("仅授权所选文件两层读取"));
    const auto decision=prompt.exec();reply(decision==QMessageBox::Yes&&current());
}
void MainWindow::showOrdinaryTwoLayerRead(const gitdock::v1::OrdinaryTwoLayerResult &r,const gitdock::v1::OrdinaryTwoLayerQuery &q){
    using namespace gitdock::v1;
    if(q.selection_epoch()!=ordinaryTwoLayerEpoch_||q.selection_epoch()!=worktreePane_->selectionEpoch()||!q.has_selection()||!rawSelectionMatches(q.selection())){
        setStatus(tr("两层比较结果属于旧选择，未应用。"));return;
    }
    const auto length=repo_.object_format()=="sha256"?64u:40u;
    const auto oid=[&](const std::string &v){return v.size()==length&&v.find_first_not_of("0123456789abcdef")==std::string::npos&&v.find_first_not_of('0')!=std::string::npos;};
    if(!q.confirm_raw_read()||!r.has_selection()||r.selection().SerializeAsString()!=q.selection().SerializeAsString()||r.plan_id()!=q.plan_id()||r.selection_epoch()!=q.selection_epoch()||!r.raw_only()||
        !r.has_head_to_index()||!r.has_index_to_worktree()||r.head_oid()!=repo_.head_oid()||!oid(r.head_oid())||!oid(r.head_blob_oid())||!oid(r.index_blob_oid())||
        r.index_blob_oid()!=ordinaryTwoLayerIndexOid_||(r.mode()!=0100644&&r.mode()!=0100755)){
        offline(tr("两层原始比较响应不一致。"));return;
    }
    const auto &left=r.head_to_index();const auto &right=r.index_to_worktree();
    const auto valid=[](const OrdinaryTwoLayerDiff &layer){
        if(!disposition(layer.disposition())||layer.lines_size()>200||layer.total_rows()>20000||layer.total_rows()<uint32_t(layer.lines_size())||
           layer.truncated()!=(layer.total_rows()>uint32_t(layer.lines_size()))||
           (layer.disposition()==WORKTREE_TEXT)!=(layer.total_rows()>0)||
           (layer.total_rows()>0&&layer.lines_size()==0))return false;
        for(const auto &row:layer.lines()){
            if(!row.source_line()||row.source_line()>100000||row.display_text().size()>1024||
               (row.kind()!=PREVIEW_TEXT&&row.kind()!=PREVIEW_MASKED&&row.kind()!=PREVIEW_NON_UTF8)||
               (row.kind()!=PREVIEW_TEXT&&(!row.display_text().empty()||row.truncated()||row.escaped_controls()))||
               (row.ending()!=PREVIEW_LF&&row.ending()!=PREVIEW_CRLF&&row.ending()!=PREVIEW_NO_FINAL_NEWLINE))return false;
        }return true;
    };
    if(!valid(left)||!valid(right)||(r.head_blob_oid()==r.index_blob_oid())!=(left.disposition()==WORKTREE_EQUAL_BYTES)){
        offline(tr("两层比较行或已暂存对象关系不一致。"));return;
    }
    // The current staged summary must agree with the same exact path
    // and both immutable IDs, not an old staged row or display name.
    bool found=false;
    for(const auto &row:stagedList_.files())if(row.path_key()==q.selection().path_key()){
        found=true;if(row.kind()!=STAGED_MODIFIED||row.old_oid()!=r.head_blob_oid()||row.new_oid()!=r.index_blob_oid()||
            row.old_mode()!=r.mode()||row.new_mode()!=r.mode()){offline(tr("两层比较与当前暂存摘要不一致。"));return;}
    }
    if(!found&&r.head_blob_oid()!=r.index_blob_oid()){offline(tr("两层比较缺少对应暂存记录。"));return;}
    auto label=[&](const OrdinaryTwoLayerDiff &layer){
        switch(layer.disposition()){
        case WORKTREE_TEXT:return tr("原始字节差异 %1 行").arg(layer.total_rows())+(layer.truncated()?tr("（仅前 200 行）"):QString());
        case WORKTREE_EQUAL_BYTES:return tr("原始字节一致（非 Git 干净状态）");
        case WORKTREE_MISSING_OR_UNRESOLVED:return tr("路径缺失或无法解析");
        case WORKTREE_MODE_UNVERIFIED:return tr("模式未能核对");
        case WORKTREE_BINARY:return tr("二进制差异 · 隐藏内容");
        case WORKTREE_LINE_LIMIT:return tr("差异超过行预算");
        default:return tr("未知");
        }
    };
    QDialog d(this);d.setWindowTitle(tr("所选文件两层原始差异（非 Git 状态）"));d.resize(1000,650);auto *layout=new QVBoxLayout(&d);
    auto *summary=new QLabel(tr("路径：%1\nHEAD 提交：%2\nHEAD blob：%3\n索引 blob：%4\n两层绑定同一索引快照，仅原始字节证据，未核对环境转换，不产生写入选区。")
        .arg(QString::fromUtf8(QByteArray::fromStdString(q.selection().path_key())),QString::fromStdString(r.head_oid()),QString::fromStdString(r.head_blob_oid()),QString::fromStdString(r.index_blob_oid())));
    summary->setObjectName("ordinaryTwoLayerSummary");summary->setWordWrap(true);summary->setTextFormat(Qt::PlainText);layout->addWidget(summary);
    auto *states=new QTableWidget(1,2);states->setObjectName("ordinaryTwoLayerStates");states->setEditTriggers(QAbstractItemView::NoEditTriggers);
    states->setHorizontalHeaderLabels({tr("索引 · HEAD→索引"),tr("工作区 · 索引→工作树")});states->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);
    states->setItem(0,0,new QTableWidgetItem(label(left)));states->setItem(0,1,new QTableWidgetItem(label(right)));
    states->verticalHeader()->hide();states->setMaximumHeight(70);layout->addWidget(states);
    auto *tabs=new QTabWidget;tabs->setObjectName("ordinaryTwoLayerTabs");layout->addWidget(tabs,1);
    auto table=[&](const OrdinaryTwoLayerDiff &layer,const char *name,const QString &title){
        auto *view=new QTableWidget(layer.lines_size(),4);view->setObjectName(name);view->setEditTriggers(QAbstractItemView::NoEditTriggers);
        view->setHorizontalHeaderLabels({tr("侧"),tr("原行号"),tr("行尾"),tr("脱敏原始字节行")});view->horizontalHeader()->setSectionResizeMode(3,QHeaderView::Stretch);
        for(int i=0;i<layer.lines_size();i++){
            const auto &row=layer.lines(i);
            QString text=row.kind()==PREVIEW_MASKED?tr("[敏感内容已隐藏]"):row.kind()==PREVIEW_NON_UTF8?tr("[非 UTF-8 内容未展示]"):QString::fromStdString(row.display_text());
            if(row.truncated())text+=tr("（截断）");if(row.escaped_controls())text+=tr("（控制字符已转义）");
            const auto ending=row.ending()==PREVIEW_LF?QStringLiteral("LF"):row.ending()==PREVIEW_CRLF?QStringLiteral("CRLF"):tr("无末尾换行");
            view->setItem(i,0,new QTableWidgetItem(row.added()?"+":"−"));view->setItem(i,1,new QTableWidgetItem(QString::number(row.source_line())));
            view->setItem(i,2,new QTableWidgetItem(ending));view->setItem(i,3,new QTableWidgetItem(text));
        }
        tabs->addTab(view,title);
    };
    table(left,"ordinaryTwoLayerHeadRows",tr("查看 HEAD→索引差异"));
    table(right,"ordinaryTwoLayerLiveRows",tr("查看 索引→工作树差异"));
    connect(states,&QTableWidget::cellDoubleClicked,&d,[&](int,int col){if(col==0||col==1)tabs->setCurrentIndex(col);});
    auto *close=new QPushButton(tr("关闭"));layout->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::accept);d.exec();
    if(q.selection_epoch()==ordinaryTwoLayerEpoch_&&rawSelectionMatches(q.selection())){
        if(auto mode=disposition(right.disposition()))worktreePane_->applyTwoLayerObservation(
            {QByteArray::fromStdString(q.selection().tree_id()),QByteArray::fromStdString(q.selection().staged_snapshot_id()),QByteArray::fromStdString(q.selection().path_key())},q.selection_epoch(),*mode);
    }
    ordinaryTwoLayerEpoch_=0;ordinaryTwoLayerIndexOid_.clear();
}
