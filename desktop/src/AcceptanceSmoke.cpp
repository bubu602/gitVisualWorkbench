#include "AcceptanceSmoke.h"
#include "CoreClient.h"
#include "MainWindow.h"
#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QLabel>
#include <QLineEdit>
#include <QElapsedTimer>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSaveFile>
#include <QStackedWidget>
#include <QTableView>
#include <QTableWidget>
#include <QPushButton>
#include <QTimer>
#include <algorithm>
#include <utility>

namespace {
std::string utf8(const QString &s) { const auto b=s.toUtf8(); return {b.constData(), static_cast<size_t>(b.size())}; }
}

int runAcceptanceSmoke(QApplication &app, MainWindow &window) {
    // Explicit test entrypoint: no open dialog bypass in normal builds, no Git writes.
    const auto args = app.arguments();
    if (args.size() != 5) return 2;
    const auto git = utf8(args.at(2)), fixture = utf8(args.at(3));
    const auto reportPath = args.at(4);
    // Use the window's own private core session, so the final steps can
    // exercise its real staged navigation and response handler. Prior
    // explicit requests have no MainWindow active_ job and are ignored by
    // its handler, then ownership of request IDs is handed over below.
    CoreClient &core=window.core_;
    QElapsedTimer elapsed; elapsed.start();
    QElapsedTimer requestTime; QElapsedTimer heartbeatTime; heartbeatTime.start();
    QTimer heartbeat; heartbeat.setInterval(20);
    qint64 maxGap = 0, maxModelAppend = 0;
    // A heartbeat interval can straddle several request phases. Do not
    // attribute that gap to whichever request happens to be active at timeout.
    QString heartbeatPhase=QStringLiteral("startup");
    QString lastHeartbeatPhase=heartbeatPhase;
    quint64 heartbeatPhaseEpoch=0,lastHeartbeatEpoch=0;
    QJsonObject heartbeatBuckets;
    auto setHeartbeatPhase=[&](const QString &group){
        if(group!=heartbeatPhase){heartbeatPhase=group;++heartbeatPhaseEpoch;}
    };
    unsigned expectedOffset = 200;
    auto *model=window.findChild<HistoryModel *>();
    QTableView *view=nullptr;
    for (auto *candidate : window.findChildren<QTableView *>()) {
        if (candidate->model()==model) { view=candidate; break; }
    }
    auto *previewModel=window.findChild<FilePreviewModel *>();QTableView *previewView=nullptr;
    for(auto *candidate:window.findChildren<QTableView *>())if(candidate->model()==previewModel){previewView=candidate;break;}
    if (!model || !view || !previewModel || !previewView) return 2;
    QObject::connect(&heartbeat, &QTimer::timeout, &app, [&] {
        const qint64 gap=heartbeatTime.restart();
        maxGap=std::max(maxGap,gap);
        const auto bucket=lastHeartbeatEpoch==heartbeatPhaseEpoch
            ? lastHeartbeatPhase : QStringLiteral("transition");
        auto record=heartbeatBuckets.value(bucket).toObject();
        record.insert("samples",record.value("samples").toInt()+1);
        record.insert("max_ms",std::max(record.value("max_ms").toDouble(),static_cast<double>(gap)));
        heartbeatBuckets.insert(bucket,record);
        lastHeartbeatPhase=heartbeatPhase;lastHeartbeatEpoch=heartbeatPhaseEpoch;
    });
    heartbeat.start();
    QJsonObject timing, historyPhases;
    std::string fixtureRoot;
    std::string tree, head, nextParent, detailBase, previewSnapshot, stagedSnapshot, stagedPreviewSnapshot;
    quint64 id = 0, indexId = 0, commitCount = 0, cacheBytes = 0;
    enum class Workspace { Inactive, Forward, Reverse, Partial, Full, Tracked, Inspect, Restored, Stale };
    int phase = 0;
    auto normalUiPhase=Workspace::Inactive;
    gitdock::v1::Repository opened;
    gitdock::v1::StagedList observedStaged;
    bool done = false;
    QString phaseName;
    auto finish = [&](bool ok, const QString &reason) {
        if (done) return;
        done = true;
        heartbeat.stop();
        QJsonObject report{{"display_backend",app.platformName()},{"passed",ok},{"reason",reason},{"phase",phaseName},{"elapsed_ms",static_cast<double>(elapsed.elapsed())},
                           {"event_loop_gap_max_ms",static_cast<double>(maxGap)},
                           {"event_loop_gap_by_phase",heartbeatBuckets},
                           // Final, incomplete interval is separate from sampled timer gaps.
                           {"event_loop_tail_ms",static_cast<double>(heartbeatTime.elapsed())},
                           {"model_append_scroll_max_ms",static_cast<double>(maxModelAppend)},
                           {"model_rows",model->rowCount()},{"request_ms",timing},{"history_phase_us",historyPhases},
                           {"index_id",static_cast<double>(indexId)},{"index_commit_count",static_cast<double>(commitCount)},
                           {"index_cache_bytes",static_cast<double>(cacheBytes)}};
        QSaveFile file(reportPath);
        const auto json = QJsonDocument(report).toJson();
        if (!file.open(QIODevice::WriteOnly) || file.write(json)!=json.size() || !file.commit()) ok=false;
        core.closeSession();
        app.exit(ok ? 0 : 1);
    };
    auto send = [&](gitdock::v1::Request r, const QString &name) {
        if (done) return;
        r.set_request_id(++id); r.set_generation(id);
        phaseName = name;
        setHeartbeatPhase(name==QStringLiteral("first_page")||name.startsWith(QStringLiteral("page_"))
            ? QStringLiteral("history_paging") : name);
        requestTime.restart();
        if (!core.send(r)) finish(false, "send failed: " + name);
    };
    auto open = [&](bool trusted, const QString &name) {
        gitdock::v1::Request r; auto *o=r.mutable_open(); o->set_directory(fixture); o->set_trusted(trusted);
        send(std::move(r),name);
    };
    auto history = [&](unsigned offset, unsigned limit, const QString &name) {
        gitdock::v1::Request r; auto *h=r.mutable_history(); h->set_tree_id(tree); h->set_offset(offset); h->set_limit(limit); h->set_index_id(indexId);
        send(std::move(r),name);
    };
    auto validPage = [&](const gitdock::v1::Response &r, unsigned offset) {
        if (!r.has_history()) return false;
        const auto &batch = r.history();
        if (batch.tree_id()!=tree || batch.index_id()!=indexId || batch.revisions_size()!=200 || batch.next_offset()!=offset+200 || !batch.has_more() || !batch.has_timing()) return false;
        const auto &t=batch.timing();
        auto us=[](quint64 v){return static_cast<double>(v);};
        historyPhases.insert(QString::number(offset),QJsonObject{{"context_before",us(t.context_before_us())},
            {"index_verify_before",us(t.index_verify_before_us())},{"lease_begin",us(t.lease_begin_us())},
            {"git_query",us(t.git_query_us())},{"index_verify_after",us(t.index_verify_after_us())},
            {"context_after",us(t.context_after_us())},{"lease_finish",us(t.lease_finish_us())},
            {"decode",us(t.decode_us())},{"total",us(t.total_us())}});
        for (int i=0; i<batch.revisions_size(); ++i) {
            const auto &rev=batch.revisions(i);
            if (rev.parents_size()!=1 || (rev.oid().size()!=40 && rev.oid().size()!=64)) return false;
            if (i>0 && batch.revisions(i-1).parents(0)!=rev.oid()) return false;
        }
        return true;
    };
    auto appendPage = [&](const gitdock::v1::HistoryBatch &batch) {
        QElapsedTimer timer; timer.start();
        if (!model->append(batch) || model->rowCount()!=static_cast<int>(batch.next_offset()) ||
            model->degraded() || model->widestLane()!=1) return false;
        view->scrollTo(model->index(model->rowCount()-1,1),QAbstractItemView::PositionAtBottom);
        maxModelAppend=std::max(maxModelAppend,timer.elapsed());
        return true;
    };
    auto rejected = [](const gitdock::v1::Response &r, gitdock::v1::ErrorCode code) {
        return r.has_failure() && r.failure().code()==code;
    };
    QObject::connect(&core,&CoreClient::offline,&app,[&](const QString &) {
        finish(false,"core offline during " + phaseName);
    });
    QObject::connect(&core,&CoreClient::online,&app,[&] {
        timing.insert("core_started_ms",static_cast<double>(elapsed.elapsed()));
        gitdock::v1::Request r; auto *h=r.mutable_hello(); h->set_major(1); h->set_git_executable(git);
        send(std::move(r),"hello");
    });
    QObject::connect(&core,&CoreClient::response,&app,[&](const gitdock::v1::Response &r) {
        if (done) return;
        if(normalUiPhase!=Workspace::Inactive) {
            // MainWindow::result runs first (its connection predates this
            // test). Validate actual controls and rendered model after it
            // processed this normal user-path request, not a fabricated page.
            timing.insert(phaseName,static_cast<double>(requestTime.elapsed()));
            if(r.request_id()!=window.id_||r.generation()!=window.generation_||
                window.active_.has_value()||!window.hasRepo_||
                window.pages_->currentWidget()!=((normalUiPhase==Workspace::Tracked || normalUiPhase==Workspace::Restored) ?
                    window.worktreePage_ : window.previewPage_)){
                finish(false,"workspace preview response did not reach normal UI");return;
            }
            if(normalUiPhase==Workspace::Forward){
                if(!r.has_staged_preview()||!window.previewStaged_||
                   window.previewStagedSnapshot_!=stagedSnapshot||window.previewSnapshot_!=stagedPreviewSnapshot||
                   window.previewOffset_!=2||window.previewTotal_!=2||previewModel->rowCount()!=1||
                   previewModel->data(previewModel->index(0,1),Qt::DisplayRole).toString()!=QStringLiteral("− two")||
                   previewModel->data(previewModel->index(0,3),Qt::DisplayRole).toString()!=QStringLiteral("+ staged layer")||
                   window.previewNext_->isEnabled()||!window.previewRetry_->isEnabled()){
                    finish(false,"normal workspace preview model/controls mismatch");return;
                }
                normalUiPhase=Workspace::Reverse;phaseName=QStringLiteral("unstage_preview");
                setHeartbeatPhase(phaseName);requestTime.restart();
                window.draftMode_->click();
                if(!window.active_ || previewModel->loaded()!=0 || window.draftVerify_->isEnabled()) {
                    finish(false,"reverse preview did not retire forward rows");return;
                }
                return;
            }
            if(normalUiPhase==Workspace::Reverse) {
                if(!r.has_unstage_preview() || window.previewSnapshot_==stagedPreviewSnapshot ||
                   previewModel->data(previewModel->index(0,1),Qt::DisplayRole).toString()!=QStringLiteral("− staged layer") ||
                   previewModel->data(previewModel->index(0,3),Qt::DisplayRole).toString()!=QStringLiteral("+ two") ||
                   !previewModel->setData(previewModel->index(0,1),Qt::Checked,Qt::CheckStateRole) ||
                   !window.draftVerify_->isEnabled()) {
                    finish(false,"index to HEAD anchors are not selectable");return;
                }
                normalUiPhase=Workspace::Partial;phaseName=QStringLiteral("unstage_partial");
                setHeartbeatPhase(phaseName);requestTime.restart();
                window.draftVerify_->click();
                if(!window.active_){finish(false,"partial draft not dispatched");return;}
                return;
            }
            if(normalUiPhase==Workspace::Partial) {
                const auto &d=r.unstage_draft();
                if(!r.has_unstage_draft() || d.selection().selected_size()!=1 ||
                   d.result_mode()!=0100644 || d.result_bytes()!=0 || d.result_lines()!=0 ||
                   d.result_oid().size()!=head.size() || !window.draftResult_->isVisible() ||
                   !window.draftResult_->text().contains(QString::fromStdString(d.result_oid()))) {
                    finish(false,"removing the index line must yield a present empty blob");return;
                }
                window.draftReview_->click();
                if(previewModel->rowCount()!=1 || previewModel->anchor(previewModel->index(0,3)) ||
                   !previewModel->anchor(previewModel->index(0,1)) || !window.draftResult_->isVisible()) {
                    finish(false,"review widened the checked side of a replacement");return;
                }
                window.draftReview_->click();
                previewView->setCurrentIndex(previewModel->index(0,1));
                window.draftHunk_->click();
                if(previewModel->selection().restored!=1 || !window.draftResult_->text().isEmpty()) {
                    finish(false,"changed selection retained a stale result");return;
                }
                normalUiPhase=Workspace::Full;phaseName=QStringLiteral("unstage_full");
                setHeartbeatPhase(phaseName);requestTime.restart();
                window.draftVerify_->click();
                if(!window.active_){finish(false,"full draft not dispatched");return;}
                return;
            }
            if(normalUiPhase==Workspace::Full) {
                const auto &d=r.unstage_draft();
                if(!r.has_unstage_draft() || d.selection().selected_size()!=2 ||
                   d.result_oid()!=observedStaged.files(0).old_oid() || d.result_bytes()!=4 ||
                   d.result_lines()!=1 || !window.draftResult_->text().contains(QString::fromStdString(d.result_oid()))) {
                    finish(false,"both edits must restore the HEAD blob");return;
                }
                window.previewBack_->click();
                if(window.pages_->currentWidget()!=window.workspacePage_||window.previewStaged_||
                   previewModel->rowCount()!=0||!window.stagedPreviewOpen_->isEnabled()||
                   window.draftMode_->isChecked()||!window.draftResult_->text().isEmpty()||window.draftVerify_->isEnabled()){
                    finish(false,"workspace preview back navigation failed");return;
                }
                normalUiPhase=Workspace::Tracked;phaseName=QStringLiteral("workspace_tracked");
                setHeartbeatPhase(phaseName);requestTime.restart();
                window.worktreeOpen_->click();
                if(!window.active_ || window.pages_->currentWidget()!=window.worktreePage_) {
                    finish(false,"tracked index browser not dispatched");return;
                }
                return;
            }
            if(normalUiPhase==Workspace::Tracked) {
                auto *files=window.worktreePage_->findChild<QTableView *>("worktreeTrackedFiles");
                auto *filter=window.worktreePage_->findChild<QLineEdit *>("trackedFileFilter");
                auto *open=window.worktreePage_->findChild<QPushButton *>("worktreeOpenTracked");
                auto *inspect=window.worktreePage_->findChild<QPushButton *>("worktreeOpenStaged");
                auto *check=window.worktreePage_->findChild<QPushButton *>("worktreeCheckSelected");
                auto *group=window.worktreePage_->findChild<QComboBox *>("worktreeStatusFilter");
                auto *details=window.worktreePage_->findChild<QLabel *>("worktreeFileDetails");
                if(!r.has_tracked() || r.tracked().staged_snapshot_id()!=stagedSnapshot ||
                   r.tracked().preview_available() || r.tracked().untracked_checked() ||
                   r.tracked().untracked_size() || window.untrackedOpen_->isVisible() ||
                   !inspect || !inspect->isEnabled() || !group || !details || !check || check->isEnabled() ||
                   !details->text().contains(QString::fromStdString(observedStaged.files(0).old_oid())) ||
                   !details->text().contains(QString::fromStdString(observedStaged.files(0).new_oid())) ||
                   !files || !filter || !open || open->isEnabled() || files->model()->rowCount()!=1 ||
                   files->currentIndex().data(Qt::UserRole).toByteArray()!="tracked.txt" ||
                   files->model()->index(0,2).data().toString()!=QStringLiteral("未检查") ||
                   files->model()->index(0,4).data().toString()!=QString::fromStdString(observedStaged.files(0).new_oid())) {
                    finish(false,"tracked picker must bind the index without enabling live reads");return;
                }
                filter->setText(QStringLiteral("untracked"));
                if(files->model()->rowCount() || files->currentIndex().isValid()) {
                    finish(false,"a filtered key stayed selected");return;
                }
                filter->setText(QStringLiteral("TRACKED."));
                group->setCurrentIndex(group->findData(int(TrackedFilesModel::Filter::Staged)));
                if(files->model()->rowCount()!=1 || inspect->isEnabled()) {
                    finish(false,"hidden selection was silently restored");return;
                }
                files->setCurrentIndex(files->model()->index(0,0));
                normalUiPhase=Workspace::Inspect;phaseName=QStringLiteral("workspace_inspect");
                setHeartbeatPhase(phaseName);requestTime.restart();
                inspect->click();
                if(!window.active_ || window.pages_->currentWidget()!=window.previewPage_ ||
                   files->model()->rowCount()!=0) {
                    finish(false,"staged preview from inventory not dispatched");return;
                }
                return;
            }
            if(normalUiPhase==Workspace::Inspect) {
                if(!r.has_staged_preview() || !window.workspaceView_ || !window.previewStaged_ ||
                   window.previewPath_!="tracked.txt" || window.previewStagedSnapshot_!=stagedSnapshot ||
                   previewModel->rowCount()!=1 || window.draftMode_->isChecked()) {
                    finish(false,"staged inspection lost path or snapshot");return;
                }
                normalUiPhase=Workspace::Restored;phaseName=QStringLiteral("workspace_restore");
                setHeartbeatPhase(phaseName);requestTime.restart();
                window.previewBack_->click();
                if(!window.active_ || window.pages_->currentWidget()!=window.worktreePage_) {
                    finish(false,"inventory recheck not dispatched");return;
                }
                return;
            }
            if(normalUiPhase==Workspace::Restored) {
                auto *files=window.worktreePage_->findChild<QTableView *>("worktreeTrackedFiles");
                auto *filter=window.worktreePage_->findChild<QLineEdit *>("trackedFileFilter");
                auto *group=window.worktreePage_->findChild<QComboBox *>("worktreeStatusFilter");
                if(!r.has_tracked() || r.tracked().untracked_checked() || r.tracked().repository_ignores_checked() ||
                   !files || !filter || !group || filter->text()!=QStringLiteral("TRACKED.") ||
                   group->currentData().toInt()!=int(TrackedFilesModel::Filter::Staged) ||
                   files->currentIndex().data(Qt::UserRole).toByteArray()!="tracked.txt" ||
                   files->selectionModel()->selectedRows().size()!=1 || window.workspaceView_ ||
                   previewModel->rowCount()!=0) {
                    finish(false,"inventory filter or raw selection lost on return");return;
                }
                window.worktreeBack_->click();
                if(window.pages_->currentWidget()!=window.workspacePage_ || files->model()->rowCount() ||
                   !window.stagedPreviewOpen_->isEnabled()) {
                    finish(false,"index inventory survived navigation");return;
                }
                // Inject an expired token into test state only. The source
                // fixture and Git index remain untouched; real core must
                // refuse it and actual UI must clear all staged preview state.
                window.stagedList_.set_snapshot_id(std::string(64,'0'));
                normalUiPhase=Workspace::Stale;phaseName=QStringLiteral("staged_workspace_stale");
                setHeartbeatPhase(phaseName);requestTime.restart();
                window.stagedPreviewOpen_->click();
                if(!window.active_){finish(false,"workspace stale query not dispatched");return;}
                return;
            }
            if(!r.has_failure()||r.failure().code()!=gitdock::v1::STALE_CONTEXT||
               !window.previewStaged_||!window.previewStagedSnapshot_.empty()||
               previewModel->rowCount()!=0||window.previewNext_->isEnabled()||window.previewRetry_->isEnabled()||
               !window.stagedList_.snapshot_id().empty()){
                finish(false,"workspace stale preview was not invalidated");return;
            }
            window.previewBack_->click();
            if(window.pages_->currentWidget()!=window.workspacePage_||window.stagedPreviewOpen_->isEnabled()||
                !window.stagedRefresh_->isEnabled()){
                finish(false,"workspace stale refresh controls invalid");return;
            }
            finish(true,"read-only IPC, history and staged previews, normal workspace navigation and stale controls passed");return;
        }
        if (r.request_id()!=id || r.generation()!=id) { finish(false,"response identity mismatch"); return; }
        timing.insert(phaseName,static_cast<double>(requestTime.elapsed()));
        switch(phase++) {
        case 0:
            if(!r.has_hello() || r.hello().major()!=1 || !r.hello().read_only()) { finish(false,"hello rejected"); return; }
            open(false,"untrusted_open"); break;
        case 1:
            if(!rejected(r,gitdock::v1::TRUST_REQUIRED)) { finish(false,"untrusted repository was not rejected"); return; }
            open(true,"trusted_open"); break;
        case 2:
            if(!r.has_repository() || r.repository().head_oid().empty()) { finish(false,"open failed"); return; }
            opened=r.repository();tree=opened.tree_id();head=opened.head_oid();
            // Display the real history table/delegate while the normal window's write controls remain disabled.
            for (QWidget *child=view; child && child->parentWidget(); child=child->parentWidget()) {
                if (auto *stack=qobject_cast<QStackedWidget *>(child->parentWidget())) {
                    stack->setCurrentWidget(child);
                    break;
                }
            }
            {gitdock::v1::Request q; q.mutable_prepare_history_index()->set_tree_id(tree);
             send(std::move(q),"prepare_history_index");}
            break;
        case 3:
            if (!r.has_history_index() || r.history_index().tree_id()!=tree ||
                r.history_index().index_id()!=id || !r.history_index().scope().empty() ||
                r.history_index().commit_count()<5000 || r.history_index().cache_bytes()==0 ||
                r.history_index().cache_bytes()>128ULL*1024*1024) {
                finish(false,r.has_failure() ? QString::fromStdString(r.failure().message()) : "invalid private index"); return;
            }
            indexId=r.history_index().index_id();commitCount=r.history_index().commit_count();
            cacheBytes=r.history_index().cache_bytes();
            history(0,200,"first_page"); break;
        case 4:
            if(!validPage(r,0) || r.history().revisions(0).oid()!=head || !appendPage(r.history())) {
                finish(false,"invalid first page/model"); return;
            }
            nextParent=r.history().revisions(199).parents(0);
            history(expectedOffset,200,"page_200"); break;
        case 5:
            if(!validPage(r,expectedOffset) || r.history().revisions(0).oid()!=nextParent || !appendPage(r.history())) {
                finish(false,"cross-page parent/model mismatch"); return;
            }
            nextParent=r.history().revisions(199).parents(0);
            expectedOffset+=200;
            if (expectedOffset<5000) {
                phase=5;
                history(expectedOffset,200,QStringLiteral("page_%1").arg(expectedOffset));
            } else {
                if(model->rowCount()!=HistoryModel::Limit || model->nextMatch(QString::fromStdString(head),-1)!=0) {
                    finish(false,"bounded model/search invalid"); return;
                }
                history(5000,1,"cap_rejection");
            }
            break;
        case 6:
            if(!rejected(r,gitdock::v1::INVALID_REQUEST)) { finish(false,"history cap not enforced"); return; }
            history(0,201,"oversize_page_rejection"); break;
        case 7: {
            if(!rejected(r,gitdock::v1::INVALID_REQUEST)) { finish(false,"page limit not enforced"); return; }
            gitdock::v1::Request detail; auto *d=detail.mutable_detail(); d->set_tree_id(tree); d->set_oid(head);
            send(std::move(detail),"detail"); break;
        }
        case 8:
            if(!r.has_detail() || r.detail().revision().oid()!=head || !r.detail().stats_available()) {
                finish(false,"detail failed"); return;
            }
            detailBase=r.detail().base_oid();
            {gitdock::v1::Request s;s.mutable_staged()->set_tree_id(tree);
             send(std::move(s),"staged_summary");}
            break;
        case 9:
            if(!r.has_staged() || r.staged().tree_id()!=tree || r.staged().head_oid()!=head ||
               r.staged().snapshot_id().size()!=64 || r.staged().files_size()!=1 ||
               r.staged().files(0).path_key()!="tracked.txt" ||
               r.staged().files(0).kind()!=gitdock::v1::STAGED_MODIFIED) {
                finish(false,"staged layer summary failed");return;
            }
            observedStaged=r.staged();stagedSnapshot=observedStaged.snapshot_id();
            {gitdock::v1::Request q;auto *p=q.mutable_file_preview();p->set_tree_id(tree);p->set_oid(head);
             p->set_base_oid(detailBase);p->set_path_key("tracked.txt");p->set_limit(1);
             send(std::move(q),"file_preview_first");}break;
        case 10:
            if(!r.has_file_preview()||r.file_preview().metadata_only()||r.file_preview().cached_page()||r.file_preview().tree_id()!=tree||
               r.file_preview().oid()!=head||r.file_preview().base_oid()!=detailBase||!r.file_preview().has_change()||
               r.file_preview().change().path_key()!="tracked.txt"||r.file_preview().lines_size()!=1||
               r.file_preview().lines(0).added()||r.file_preview().lines(0).display_text()!="one"||
               r.file_preview().total_edits()!=2||!previewModel->append(r.file_preview())) {
                finish(false,"file preview first page failed");return;
            }
            previewSnapshot=r.file_preview().snapshot_id();
            {gitdock::v1::Request q;auto *p=q.mutable_file_preview();p->set_tree_id(tree);p->set_oid(head);
             p->set_base_oid(detailBase);p->set_path_key("tracked.txt");p->set_limit(1);p->set_offset(1);
             p->set_snapshot_id(previewSnapshot);send(std::move(q),"file_preview_second");}break;
        case 11:
            if(!r.has_file_preview()||!r.file_preview().cached_page()||r.file_preview().snapshot_id()!=previewSnapshot||r.file_preview().lines_size()!=1||
               !r.file_preview().lines(0).added()||r.file_preview().lines(0).display_text()!="two"||
               !previewModel->append(r.file_preview())||previewModel->rowCount()!=1){
                finish(false,"file preview second page/model failed");return;
            }
            {auto anchor=previewModel->anchor(previewModel->index(0,3));previewModel->setLayout(false,false);
             if(!anchor||previewModel->locate(*anchor)!=previewModel->index(1,2)){
                finish(false,"file preview anchor lost");return;
             }
             previewModel->setLayout(true,false);
             for(QWidget *child=previewView;child&&child->parentWidget();child=child->parentWidget()) {
                 if(auto *stack=qobject_cast<QStackedWidget *>(child->parentWidget())){stack->setCurrentWidget(child);break;}
             }
             previewView->setCurrentIndex(previewModel->locate(*anchor));}
            // Direct one-line IPC paging before exercising the normal UI route.
            previewModel->clear();
            {gitdock::v1::Request q;auto *p=q.mutable_staged_preview();p->set_tree_id(tree);
             p->set_staged_snapshot_id(stagedSnapshot);p->set_path_key("tracked.txt");p->set_limit(1);
             send(std::move(q),"staged_preview_first");}break;
        case 12: {
            if(!r.has_staged_preview()||r.staged_preview().staged_snapshot_id()!=stagedSnapshot||
               !r.staged_preview().has_page()){finish(false,"missing or mismatched staged preview");return;}
            const auto &p=r.staged_preview().page();
            if(p.metadata_only()||p.cached_page()||p.tree_id()!=tree||!p.oid().empty()||
               p.base_oid()!=head||!p.has_change()||p.change().path_key()!="tracked.txt"||
               p.offset()!=0||p.next_offset()!=1||p.total_edits()!=2||p.lines_size()!=1||
               p.lines(0).added()||p.lines(0).display_text()!="two"||!previewModel->append(p)){
                finish(false,"staged preview first page failed");return;
            }
            stagedPreviewSnapshot=p.snapshot_id();
            gitdock::v1::Request q;auto *next=q.mutable_staged_preview();next->set_tree_id(tree);
            next->set_staged_snapshot_id(stagedSnapshot);next->set_path_key("tracked.txt");next->set_limit(1);
            next->set_offset(1);next->set_snapshot_id(stagedPreviewSnapshot);
            send(std::move(q),"staged_preview_second");break;
        }
        case 13: {
            if(!r.has_staged_preview()||r.staged_preview().staged_snapshot_id()!=stagedSnapshot||
               !r.staged_preview().has_page()){finish(false,"missing staged preview continuation");return;}
            const auto &p=r.staged_preview().page();
            if(p.metadata_only()||p.cached_page()||p.tree_id()!=tree||!p.oid().empty()||
               p.base_oid()!=head||!p.has_change()||p.change().path_key()!="tracked.txt"||
               p.snapshot_id()!=stagedPreviewSnapshot||p.offset()!=1||p.next_offset()!=2||p.total_edits()!=2||
               p.lines_size()!=1||!p.lines(0).added()||p.lines(0).display_text()!="staged layer"||
               !previewModel->append(p)||previewModel->rowCount()!=1){
                finish(false,"staged preview second page/model failed");return;
            }
            gitdock::v1::Request q; auto *t=q.mutable_commit_tree();
            t->set_tree_id(tree); t->set_oid(head);
            send(std::move(q),"commit_tree"); break;
        }
        case 14: {
            const auto &t=r.commit_tree();
            if(!r.has_commit_tree() || t.tree_id()!=tree || t.oid()!=head || !t.directory().empty() ||
               t.offset()!=0 || t.total()!=1 || t.entries_size()!=1 || t.entries(0).path_key()!="tracked.txt" ||
               t.entries(0).mode()!=0100644 || t.entries(0).oid()!=observedStaged.files(0).old_oid()) {
                finish(false,"commit tree did not bind the HEAD blob"); return;
            }
            gitdock::v1::Request q; auto *s=q.mutable_commit_content_search();
            s->set_tree_id(tree); s->set_oid(head); s->set_literal("two");
            send(std::move(q),"commit_search"); break;
        }
        case 15: {
            const auto &s=r.commit_content_search();
            if(!r.has_commit_content_search() || s.tree_id()!=tree || s.oid()!=head || s.truncated() ||
               s.hits_size()!=1 || s.hits(0).path_key()!="tracked.txt" || s.hits(0).line()!=1 ||
               s.hits(0).snippet()!="two") { finish(false,"committed search hit mismatch"); return; }
            gitdock::v1::Request q; auto *c=q.mutable_commit_file_context();
            c->set_tree_id(tree); c->set_oid(head); c->set_path_key(s.hits(0).path_key());
            c->set_center_line(s.hits(0).line()); c->set_radius(1);
            send(std::move(q),"commit_context"); break;
        }
        case 16: {
            const auto &c=r.commit_file_context();
            if(!r.has_commit_file_context() || c.tree_id()!=tree || c.oid()!=head || c.path_key()!="tracked.txt" ||
               c.center_line()!=1 || c.total_lines()!=1 || c.lines_size()!=1 || c.lines(0).line()!=1 ||
               c.lines(0).masked() || c.lines(0).text()!="two") {
                finish(false,"committed source context did not retain hit identity"); return;
            }
            gitdock::v1::Request q; auto *b=q.mutable_commit_blame();
            b->set_tree_id(tree); b->set_oid(head); b->set_path_key(c.path_key());
            b->set_start_line(1); b->set_end_line(1);
            send(std::move(q),"commit_blame"); break;
        }
        case 17: {
            const auto &b=r.commit_blame();
            if(!r.has_commit_blame() || b.tree_id()!=tree || b.oid()!=head || b.path_key()!="tracked.txt" ||
               b.start_line()!=1 || b.end_line()!=1 || b.blocks_size()!=1 || b.blocks(0).first_line()!=1 ||
               b.blocks(0).line_count()!=1 || b.blocks(0).origin_oid()!=head || b.blocks(0).original_line()!=1) {
                finish(false,"committed source attribution mismatch"); return;
            }
            gitdock::v1::Request q; auto *t=q.mutable_ref_list();
            t->set_tree_id(tree); t->set_kind(gitdock::v1::REF_LIST_TAGS);
            send(std::move(q),"fixture_tag"); break;
        }
        case 18: {
            const auto &t=r.ref_list();
            if(!r.has_ref_list() || t.tree_id()!=tree || t.kind()!=gitdock::v1::REF_LIST_TAGS || t.truncated() ||
               t.refs_size()!=1 || t.refs(0).display_name()!="fixture-root" || t.refs(0).object_type()!="commit" ||
               t.refs(0).oid()!=t.refs(0).commit_oid() || t.refs(0).oid().size()!=head.size() ||
               t.refs(0).oid()==head) { finish(false,"root tag target mismatch"); return; }
            fixtureRoot=t.refs(0).commit_oid();
            gitdock::v1::Request q; auto *h=q.mutable_file_history();
            h->set_tree_id(tree); h->set_oid(fixtureRoot); h->set_path_key("tracked.txt");
            send(std::move(q),"root_file_history"); break;
        }
        case 19: {
            const auto &h=r.file_history();
            if(!r.has_file_history() || h.tree_id()!=tree || h.oid()!=fixtureRoot || h.path_key()!="tracked.txt" ||
               h.truncated() || h.revisions_size()!=1 || h.revisions(0).oid()!=fixtureRoot ||
               h.revisions(0).parents_size()!=0 || h.revisions(0).subject()!="fixture 0") {
                finish(false,"file history ignored pinned root or raw path"); return;
            }
            gitdock::v1::Request q; auto *s=q.mutable_ref_list();
            s->set_tree_id(tree); s->set_kind(gitdock::v1::REF_LIST_STASH);
            send(std::move(q),"fixture_stash"); break;
        }
        case 20: {
            const auto &s=r.ref_list();
            if(!r.has_ref_list() || s.tree_id()!=tree || s.kind()!=gitdock::v1::REF_LIST_STASH || s.truncated() ||
               s.refs_size()!=1 || s.refs(0).stash_parents_size()!=2 || s.refs(0).stash_parents(0)!=head ||
               s.refs(0).stash_parents(1)==head || s.refs(0).oid()!=s.refs(0).commit_oid() ||
               s.refs(0).oid()==head) { finish(false,"stash base and index parents mismatch"); return; }
            gitdock::v1::Request q; q.mutable_worktree_list()->set_tree_id(tree);
            send(std::move(q),"worktree_list"); break;
        }
        case 21: {
            const auto &w=r.worktree_list();
            if(!r.has_worktree_list() || w.tree_id()!=tree || w.truncated() || w.total()!=1 || w.entries_size()!=1 ||
               w.entries(0).path_key().empty() || w.entries(0).bare() || w.entries(0).detached() ||
#ifndef Q_OS_WIN
               // On Windows the same fixture can have a distinct long/short/case spelling.
               !w.entries(0).current_path() ||
#endif
               w.entries(0).head_oid()!=head || w.entries(0).branch()!="refs/heads/main") {
                finish(false,"registered worktree identity mismatch"); return;
            }
            gitdock::v1::Request q; auto *m=q.mutable_merge_preview();
            m->set_tree_id(tree); m->set_left_oid(detailBase); m->set_right_oid(head);
            send(std::move(q),"merge_preview"); break;
        }
        case 22: {
            const auto &m=r.merge_preview();
            if(!r.has_merge_preview() || m.tree_id()!=tree || m.left_oid()!=detailBase || m.right_oid()!=head ||
               m.base_oid()!=detailBase || m.status()!=gitdock::v1::MERGE_PREVIEW_FAST_FORWARD ||
               m.result_tree_oid().size()!=head.size() || m.truncated() || m.total()!=1 || m.entries_size()!=1 ||
               m.entries(0).path_key()!="tracked.txt" || m.entries(0).kind()!=gitdock::v1::MERGE_CHANGE_MODIFIED) {
                finish(false,"simulated fast-forward did not isolate the known one-file change"); return;
            }
            gitdock::v1::Request q; auto *x=q.mutable_exact_refs(); x->set_tree_id(tree);
            x->add_inputs("refs/heads/fixture-parent"); x->add_inputs("refs/tags/fixture-root");
            send(std::move(q),"exact_refs"); break;
        }
        case 23: {
            const auto &x=r.exact_refs();
            auto matches=[](const auto &row,const std::string &name,const std::string &oid) {
                return row.input()==name && row.names_size()==1 && row.names(0)==name &&
                       row.oid()==oid && row.commit_oid()==oid && row.object_type()=="commit" &&
                       !row.ambiguous() && !row.truncated();
            };
            if(!r.has_exact_refs() || x.tree_id()!=tree || x.rows_size()!=2 ||
               !matches(x.rows(0),"refs/heads/fixture-parent",detailBase) ||
               !matches(x.rows(1),"refs/tags/fixture-root",fixtureRoot)) {
                finish(false,"exact ref target mismatch"); return;
            }
            gitdock::v1::Request q; auto *o=q.mutable_object_metadata(); o->set_tree_id(tree);
            o->set_oid(observedStaged.files(0).old_oid());
            send(std::move(q),"object_metadata"); break;
        }
        case 24: {
            const auto &o=r.object_metadata();
            if(!r.has_object_metadata() || o.tree_id()!=tree || o.oid()!=observedStaged.files(0).old_oid() ||
               o.object_type()!="blob" || o.size()!=4) { finish(false,"HEAD blob metadata mismatch"); return; }
            gitdock::v1::Request q; auto *l=q.mutable_large_files(); l->set_tree_id(tree); l->set_oid(head);
            send(std::move(q),"large_files"); break;
        }
        case 25: {
            const auto &l=r.large_files();
            if(!r.has_large_files() || l.tree_id()!=tree || l.oid()!=head || l.regular_count()!=1 ||
               l.other_count()!=0 || l.logical_bytes()!=4 || l.entries_size()!=1 ||
               l.entries(0).path_key()!="tracked.txt" || l.entries(0).mode()!=0100644 ||
               l.entries(0).oid()!=observedStaged.files(0).old_oid() || l.entries(0).size()!=4) {
                finish(false,"largest committed file mismatch"); return;
            }
            gitdock::v1::Request q; auto *p=q.mutable_patch_identity(); p->set_tree_id(tree); p->set_oid(head);
            send(std::move(q),"patch_identity"); break;
        }
        case 26: {
            const auto &p=r.patch_identity();
            // Independent Git patch-id --stable vector: tracked.txt changes from "one" to "two".
            if(!r.has_patch_identity() || p.tree_id()!=tree || p.oid()!=head || p.parent_oid()!=detailBase ||
               p.stable_id()!="4badf5cdba9624e2d3ed4408d7e073870f66a036") {
                finish(false,"stable patch identity mismatch"); return;
            }
            gitdock::v1::Request q; q.mutable_local_config()->set_tree_id(tree);
            send(std::move(q),"local_config"); break;
        }
        case 27: {
            const auto &c=r.local_config();
            if(!r.has_local_config() || c.tree_id()!=tree || c.name_count()!=1 || !c.name_nonempty() ||
               c.email_count()!=1 || !c.email_nonempty() || c.signing_count()!=1 ||
               r.SerializeAsString().find("gitdock-redaction-canary")!=std::string::npos) {
                finish(false,"local config evidence missing or unredacted"); return;
            }
            gitdock::v1::Request q; auto *t=q.mutable_tag_draft(); t->set_tree_id(tree);
            t->set_target_oid(head); t->set_name("fixture-root"); t->set_annotated(true);
            t->set_message("fixture draft only");
            send(std::move(q),"tag_draft"); break;
        }
        case 28: {
            const auto &t=r.tag_draft();
            if(!r.has_tag_draft() || t.tree_id()!=tree || t.target_oid()!=head || t.name()!="fixture-root" ||
               !t.annotated() || t.status()!=gitdock::v1::TAG_DRAFT_EXACT_EXISTS || t.existing_oid()!=fixtureRoot) {
                finish(false,"tag draft failed to identify the existing root tag"); return;
            }
            // Handoff the already opened, explicitly trusted disposable
            // fixture session to its MainWindow. This entrypoint is
            // compiled only for acceptance; production open authorization
            // is unchanged. The ordinary button, queue, protocol response,
            // actual model and back navigation are exercised below.
            window.repo_=opened;window.hasRepo_=true;window.handshaken_=true;
            window.id_=id;window.generation_=id;
            window.clearPreview();window.pages_->setCurrentWidget(window.workspacePage_);
            window.showStaged(observedStaged);window.stagedFiles_->setCurrentCell(0,0);
            window.updateControls();
            if(!window.stagedPreviewOpen_->isEnabled()){finish(false,"workspace preview button disabled");return;}
            normalUiPhase=Workspace::Forward;phaseName=QStringLiteral("staged_workspace_entry");
            setHeartbeatPhase(phaseName);requestTime.restart();
            window.stagedPreviewOpen_->click();
            if(!window.active_){finish(false,"workspace preview request not dispatched");return;}
            break;
        }
        default: finish(false,"unexpected response"); break;
        }
    });
    QTimer::singleShot(90'000,&app,[&] { finish(false,"acceptance watchdog expired: " + phaseName); });
    QElapsedTimer windowShow;windowShow.start();
    window.show();
    timing.insert("window_show_ms",static_cast<double>(windowShow.elapsed()));
    QTimer::singleShot(0,&app,[&] {
        timing.insert("window_event_loop_ms",static_cast<double>(elapsed.elapsed()));
        setHeartbeatPhase(QStringLiteral("core_start"));
        QElapsedTimer startCall;startCall.start();
        core.start();
        timing.insert("core_start_call_ms",static_cast<double>(startCall.elapsed()));
    });
    return app.exec();
}
