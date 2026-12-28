#include <QtTest/QtTest>
#include "HistoryModel.h"
#include "MainWindow.h"
#include "FilePreviewModel.h"
#include "WorktreePreviewPane.h"
#include <QCheckBox>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QTableView>
#include <QTableWidget>

class HistoryModelTest : public QObject {
    Q_OBJECT
private slots:
    void worktreePaneRetiresLateResponses() {
        WorktreePreviewPane pane;
        pane.show();
        auto *status = pane.findChild<QLabel *>("worktreePreviewStatus");
        auto *next = pane.findChild<QPushButton *>("worktreePreviewNext");
        auto *cancel = pane.findChild<QPushButton *>("worktreePreviewCancel");
        auto *view = pane.findChild<QTableView *>("worktreeDiff");
        QVERIFY(status && next && cancel && view);
        QVERIFY(!next->isEnabled());
        QVERIFY(!cancel->isEnabled());
        QVERIFY(!pane.start({}, {}));

        QVector<QPair<quint64,int>> requests;
        QVector<quint64> canceled;
        QVector<QByteArray> requestedKeys;
        const auto request = [&](const WorktreePreviewPane::Selection &selection, quint64 generation, int offset) {
            QCOMPARE(selection.treeId, QByteArray("/fixture/.git"));
            QCOMPARE(selection.stagedSnapshotId, QByteArray(64, 'a'));
            requestedKeys.append(selection.pathKey);
            requests.append({generation, offset});
        };
        const auto stop = [&](quint64 generation) { canceled.append(generation); };
        const WorktreePreviewModel::Line row{{1, true}, WorktreePreviewModel::Kind::Text,
            WorktreePreviewModel::Ending::Lf, QStringLiteral("fixture")};
        QVERIFY(!pane.start(request, stop));
        QVERIFY(!pane.select({"/fixture/.git", QByteArray(64, 'a'), QByteArray("x\0y", 3)}, "same label"));
        QVERIFY(!pane.start(request, stop));
        const QByteArray firstKey("file-\xff", 6);
        QVERIFY(pane.select({"/fixture/.git", QByteArray(64, 'a'), firstKey}, "same label"));
        QVERIFY(pane.start(request, stop));
        QCOMPARE(requests.size(), 1);
        QCOMPARE(requestedKeys.last(), firstKey);
        const auto first = requests[0].first;
        pane.receive({first, 0, 1, 2, {row}});
        QCOMPARE(view->model()->rowCount(), 1);
        QVERIFY(next->isEnabled());
        next->click();
        QCOMPARE(requests.last().second, 1);
        QCOMPARE(requestedKeys.last(), firstKey);
        QVERIFY(!next->isEnabled());
        pane.fail(first, 0, WorktreePreviewPane::Error::Failed);
        QCOMPARE(view->model()->rowCount(), 1);
        cancel->click();
        QCOMPARE(canceled, QVector<quint64>{first});
        pane.receive({first, 1, 2, 2, {row}});
        QCOMPARE(view->model()->rowCount(), 0);

        QVERIFY(pane.select({"/fixture/.git", QByteArray(64, 'a'), "other.txt"}, "same label"));
        QVERIFY(pane.start(request, stop));
        QCOMPARE(requestedKeys.last(), QByteArray("other.txt"));
        const auto second = requests.last().first;
        pane.fail(first, 0, WorktreePreviewPane::Error::Stale);
        pane.receive({second, 0, 1, 2, {row}});
        QCOMPARE(view->model()->rowCount(), 1);
        next->click();
        pane.fail(second, 1, WorktreePreviewPane::Error::Stale);
        QCOMPARE(view->model()->rowCount(), 0);
        QVERIFY(status->text().contains(QStringLiteral("过期")));
        QVERIFY(!pane.start(request, stop));

        QVERIFY(pane.select({"/fixture/.git", QByteArray(64, 'a'), "other.txt"}, "same label"));
        QVERIFY(pane.start(request, stop));
        const auto third = requests.last().first;
        pane.hide();
        QVERIFY(!pane.start(request, stop));
        QCOMPARE(canceled.last(), third);
        pane.receive({third, 0, 1, 1, {row}});
        QCOMPARE(view->model()->rowCount(), 0);
    }
    void cancelCallbackCanClosePreviewDuringRestart() {
        WorktreePreviewPane pane;
        pane.show();
        int requests = 0;
        int cancellations = 0;
        const auto request = [&](const WorktreePreviewPane::Selection &, quint64, int) { ++requests; };
        const auto stop = [&](quint64) {
            ++cancellations;
            pane.hide();
        };
        QVERIFY(pane.select({"/fixture/.git", QByteArray(64, 'a'), "tracked.txt"}, "tracked.txt"));
        QVERIFY(pane.start(request, stop));
        QVERIFY(!pane.start(request, stop));
        QCOMPARE(requests, 1);
        QCOMPARE(cancellations, 1);
        QVERIFY(!pane.isVisible());
    }
    void trackedPickerRetiresSelectionOnChange() {
        WorktreePreviewPane pane;
        pane.show();
        auto *files = pane.findChild<QTableView *>("worktreeTrackedFiles");
        auto *open = pane.findChild<QPushButton *>("worktreeOpenTracked");
        QVERIFY(files && open);
        QVector<QByteArray> requested;
        QVector<quint64> canceled;
        const auto request = [&](const WorktreePreviewPane::Selection &selection, quint64, int) {
            requested.append(selection.pathKey);
        };
        const auto cancel = [&](quint64 generation) { canceled.append(generation); };
        const QByteArray first("file-\xff", 6);
        QVERIFY(pane.offerTrackedFiles("/fixture/.git", QByteArray(64, 'a'),
            {{first, "same label"}, {"second.txt", "same label"}}, request, cancel));
        files->setCurrentIndex(files->model()->index(0, 0));
        open->click();
        files->setCurrentIndex(files->model()->index(1, 0));
        QCOMPARE(canceled.size(), 1);
        open->click();
        QCOMPARE(requested, (QVector<QByteArray>{first, "second.txt"}));
        files->setCurrentIndex({});
        QCOMPARE(canceled.size(), 2);
        QVERIFY(canceled[0] < canceled[1]);
        QVERIFY(!open->isEnabled());
        QVERIFY(!pane.offerTrackedFiles("/fixture/.git", QByteArray(64, 'a'),
            {{first, "one"}, {first, "two"}}, request, cancel));
        QCOMPARE(files->model()->rowCount(), 0);
    }
    void trackedInventoryCanBrowseWithoutWorktreeApproval() {
        WorktreePreviewPane pane;
        pane.show();
        auto *files = pane.findChild<QTableView *>("worktreeTrackedFiles");
        auto *filter = pane.findChild<QLineEdit *>("trackedFileFilter");
        auto *open = pane.findChild<QPushButton *>("worktreeOpenTracked");
        auto *count = pane.findChild<QLabel *>("trackedFileCount");
        auto *status = pane.findChild<QLabel *>("worktreePreviewStatus");
        QVERIFY(files && filter && open && count && status);
        QVERIFY(pane.offerTrackedFiles("tree", QByteArray(64,'a'),
            {{"src/a", "src/Alpha", "修改", "100644", "oid"}, {"docs/b", "docs/Other"}},
            {}, {}, 2, "src/a"));
        QCOMPARE(files->currentIndex().data(Qt::UserRole).toByteArray(), QByteArray("src/a"));
        QCOMPARE(files->model()->index(0, 1).data().toString(), QStringLiteral("修改"));
        QCOMPARE(files->model()->index(0, 2).data().toString(), QStringLiteral("未检查"));
        QCOMPARE(files->model()->index(0, 3).data().toString(), QStringLiteral("100644"));
        QVERIFY(count->text().contains(QStringLiteral("跳过 2")));
        QVERIFY(status->text().contains(QStringLiteral("未检查")));
        QVERIFY(!open->isVisible() && !open->isEnabled());
        filter->setText("ALPHA");
        QCOMPARE(files->model()->rowCount(), 1);
        QVERIFY(files->currentIndex().isValid());
        filter->setText("other");
        QVERIFY(!files->currentIndex().isValid());
        filter->clear();
        QCOMPARE(files->model()->rowCount(), 2);
        QVERIFY(!files->currentIndex().isValid());
        pane.hide();
        QCOMPARE(files->model()->rowCount(), 0);
    }
    void trackedFilterAndMetadataNeverAuthorizeUntrackedReads() {
        using Pane = WorktreePreviewPane;
        using Model = WorktreePreviewModel;
        Pane pane;
        pane.show();
        auto *files = pane.findChild<QTableView *>("worktreeTrackedFiles");
        auto *filter = pane.findChild<QLineEdit *>("trackedFileFilter");
        auto *open = pane.findChild<QPushButton *>("worktreeOpenTracked");
        auto *next = pane.findChild<QPushButton *>("worktreePreviewNext");
        auto *untracked = pane.findChild<QCheckBox *>();
        QVERIFY(files && filter && open && next && untracked);
        quint64 requested = 0, canceled = 0;
        auto request = [&](const Pane::Selection &s, quint64 id, int offset) {
            QCOMPARE(s.pathKey, QByteArray("tracked"));
            QCOMPARE(offset, 0);
            requested = id;
        };
        auto cancel = [&](quint64 id) { canceled = id; };
        QVector<Pane::TrackedFile> rows{{"tracked", "file.txt", "修改", "100644", "oid"},
                                        {"unknown", "new.txt", "删除", "—", "—", true}};
        QVERIFY(!pane.offerTrackedFiles("tree", QByteArray(64,'a'), rows, request, cancel));
        QVERIFY(pane.offerTrackedFiles("tree", QByteArray(64,'a'), rows, request, cancel, 0, "tracked", true));
        QVERIFY(open->isEnabled());
        open->click();
        QVERIFY(requested != 0);
        filter->setText("fil");
        QCOMPARE(canceled, 0u);
        pane.receive({requested, 0, 0, 0, {}, Model::Disposition::Binary});
        QCOMPARE(files->model()->index(0,2).data().toString(), QStringLiteral("二进制修改"));
        QVERIFY(!next->isEnabled());
        open->click();
        const auto pending = requested;
        filter->clear();
        untracked->click();
        QCOMPARE(canceled, pending);
        QCOMPARE(files->model()->rowCount(), 1);
        files->setCurrentIndex(files->model()->index(0, 0));
        QCOMPARE(files->model()->index(0,2).data().toString(), QStringLiteral("未跟踪"));
        QVERIFY(!open->isEnabled());
        open->click();
        pane.receive({pending, 0, 0, 0, {}, Model::Disposition::EqualBytes});
        QCOMPARE(requested, pending);
        QCOMPARE(files->model()->index(0,2).data().toString(), QStringLiteral("未跟踪"));
    }
    void stagedPathFilterClearsHiddenSelection() {
        MainWindow window;
        auto *filter = window.findChild<QLineEdit *>("stagedFileFilter");
        auto *files = window.findChild<QTableWidget *>("stagedFiles");
        QVERIFY(filter && files);
        files->setRowCount(3);
        files->setItem(0, 0, new QTableWidgetItem(QStringLiteral("src/Alpha.cpp")));
        files->setItem(1, 0, new QTableWidgetItem(QStringLiteral("docs/alpha.md")));
        files->setItem(2, 0, new QTableWidgetItem(QStringLiteral("README.md")));
        files->item(0, 0)->setData(Qt::UserRole, QByteArray("src/Alpha.cpp"));
        files->setCurrentCell(2, 0);
        filter->setText(QStringLiteral("ALPHA"));
        QVERIFY(!files->isRowHidden(0) && !files->isRowHidden(1) && files->isRowHidden(2));
        QCOMPARE(files->currentRow(), -1);
        QVERIFY(files->selectedItems().isEmpty());
        files->setCurrentCell(0, 0);
        filter->setText(QStringLiteral("src/"));
        QCOMPARE(files->currentRow(), 0);
        QCOMPARE(files->item(0, 0)->data(Qt::UserRole).toByteArray(), QByteArray("src/Alpha.cpp"));
        QVERIFY(files->isRowHidden(1) && files->isRowHidden(2));
        filter->clear();
        QVERIFY(!files->isRowHidden(0) && !files->isRowHidden(1) && !files->isRowHidden(2));
    }
    void topologyAcrossBatches() {
        HistoryModel m;
        gitdock::v1::HistoryBatch batch;
        auto *r=batch.add_revisions();r->set_oid("a");r->add_parents("b");r->add_parents("c");
        auto *b=batch.add_revisions();b->set_oid("b");b->add_parents("d");
        QVERIFY(m.append(batch));QCOMPARE(m.rowCount(),2);
        QCOMPARE(m.graph(0)->node,0);QCOMPARE(m.graph(1)->node,0);
        gitdock::v1::HistoryBatch next;
        auto *c=next.add_revisions();c->set_oid("c");c->add_parents("d");
        next.add_revisions()->set_oid("d");
        QVERIFY(m.append(next));QCOMPARE(m.rowCount(),4);
        QCOMPARE(m.graph(2)->node,1);QCOMPARE(m.graph(3)->node,0);
        QVERIFY(!m.append(next));QCOMPARE(m.rowCount(),4);
        m.clear();QCOMPARE(m.rowCount(),0);
    }
    void previewAnchorsAcrossPagesLayoutsAndFilter() {
        FilePreviewModel model;
        gitdock::v1::FilePreview first;first.set_snapshot_id(std::string(64,'a'));first.set_total_edits(3);
        first.set_next_offset(1);auto *old=first.add_lines();old->set_source_line(1);old->set_kind(gitdock::v1::PREVIEW_TEXT);
        old->set_ending(gitdock::v1::PREVIEW_LF);old->set_display_text("old ");old->set_whitespace_only_hunk(true);
        QVERIFY(model.append(first));QCOMPARE(model.rowCount(),1);
        auto anchor=model.anchor(model.index(0,1));QVERIFY(anchor.has_value());QVERIFY(!anchor->added);
        auto second=first;second.clear_lines();second.set_offset(1);second.set_next_offset(3);
        auto *replacement=second.add_lines();replacement->CopyFrom(*old);replacement->set_added(true);replacement->set_display_text("old");
        auto *extra=second.add_lines();extra->set_hunk(1);extra->set_added(true);extra->set_source_line(4);
        extra->set_kind(gitdock::v1::PREVIEW_MASKED);extra->set_ending(gitdock::v1::PREVIEW_NO_FINAL_NEWLINE);
        auto wrong=second;wrong.set_snapshot_id(std::string(64,'b'));QVERIFY(!model.append(wrong));
        QVERIFY(model.append(second));QCOMPARE(model.rowCount(),2);QCOMPARE(model.loaded(),3);
        QCOMPARE(model.locate(*anchor),model.index(0,1));
        const auto added=model.anchor(model.index(0,3));QVERIFY(added.has_value());QVERIFY(added->added);
        model.setLayout(false,false);QCOMPARE(model.rowCount(),3);QCOMPARE(model.locate(*added),model.index(1,2));
        model.setLayout(false,true);QCOMPARE(model.rowCount(),1);QVERIFY(!model.locate(*anchor).isValid());
        QVERIFY(model.data(model.index(0,2),Qt::DisplayRole).toString().contains(QStringLiteral("敏感内容已隐藏")));
        model.setLayout(true,false);QCOMPARE(model.locate(*added),model.index(0,3));
        QVERIFY(!model.append(second));model.clear();QCOMPARE(model.loaded(),0);
    }
    void unstageChecksUseRawAnchorsAcrossLayoutsAndPages() {
        using namespace gitdock::v1;
        FilePreviewModel model;
        QAbstractItemModelTester tester(&model,QAbstractItemModelTester::FailureReportingMode::QtTest);
        FilePreview first;
        first.set_tree_id("tree");first.set_oid(std::string(40,'c'));
        const std::string key("file-\xff",6);
        first.mutable_change()->set_path_key(key);
        first.set_snapshot_id(std::string(64,'a'));first.set_total_edits(3);
        first.set_next_offset(1);
        auto *row=first.add_lines();
        row->set_source_line(1);row->set_kind(PREVIEW_TEXT);row->set_ending(PREVIEW_CRLF);
        row->set_display_text("one ");row->set_whitespace_only_hunk(true);
        QVERIFY(model.append(first));
        QVERIFY(!(model.flags(model.index(0,1)) & Qt::ItemIsUserCheckable));
        QVERIFY(!model.setData(model.index(0,1),Qt::Checked,Qt::CheckStateRole));
        model.clear(true);
        QVERIFY(model.append(first));
        QSignalSpy changes(&model,&FilePreviewModel::checksChanged);
        QVERIFY(!model.hunkSelection(model.index(0,1))->complete);
        QVERIFY(!model.toggleHunk(model.index(0,1)));
        QVERIFY(!model.setData(model.index(0,0),Qt::Checked,Qt::CheckStateRole));
        QVERIFY(!model.setData(model.index(0,3),Qt::Checked,Qt::CheckStateRole));
        QVERIFY(!model.setData(model.index(0,1),Qt::PartiallyChecked,Qt::CheckStateRole));
        QTableView view;
        view.setEditTriggers(QAbstractItemView::NoEditTriggers);
        view.setSelectionBehavior(QAbstractItemView::SelectItems);
        view.setModel(&model);
        view.show();
        view.setCurrentIndex(model.index(0,1));
        QTest::keyClick(&view,Qt::Key_Space);
        QCOMPARE(changes.count(),1);
        QCOMPARE(model.selection().removed,1);

        auto second=first;
        second.clear_lines();second.set_offset(1);second.set_next_offset(3);
        auto *replacement=second.add_lines();replacement->CopyFrom(*row);
        replacement->set_added(true);replacement->set_display_text("one");
        auto *masked=second.add_lines();masked->set_hunk(1);masked->set_source_line(3);
        masked->set_kind(PREVIEW_MASKED);masked->set_ending(PREVIEW_NO_FINAL_NEWLINE);
        auto wrong=second;wrong.mutable_change()->set_path_key("file-other");
        QVERIFY(!model.append(wrong));
        wrong=second;wrong.set_cached_page(true);QVERIFY(!model.append(wrong));
        QVERIFY(model.append(second));
        QCOMPARE(model.data(model.index(0,1),Qt::CheckStateRole).toInt(),int(Qt::Checked));
        QCOMPARE(model.data(model.index(0,3),Qt::CheckStateRole).toInt(),int(Qt::Unchecked));
        QVERIFY(model.setData(model.index(0,3),Qt::Checked,Qt::CheckStateRole));
        model.setLayout(false,true);
        QCOMPARE(model.selection().hidden,2);
        QCOMPARE(model.rowCount(),1);
        model.setLayout(true,true,true);
        QCOMPARE(model.rowCount(),1);
        QCOMPARE(model.selection().hidden,0);
        QVERIFY(!model.setData(model.index(0,1),Qt::Unchecked,Qt::CheckStateRole));
        QVERIFY(!model.toggleHunk(model.index(0,1)));
        model.setLayout(false,true);
        QVERIFY(model.setData(model.index(0,2),Qt::Checked,Qt::CheckStateRole));
        QCOMPARE(model.selection().limited,1);
        QCOMPARE(model.selection().restored,1);
        QCOMPARE(model.selection().removed,2);
        UnstageDraftQuery q;
        q.set_tree_id("tree");q.set_snapshot_id(first.snapshot_id());
        q.set_staged_snapshot_id(std::string(64,'e'));q.set_path_key("file-other");
        QVERIFY(!model.fillDraft(q));
        q.set_path_key(key);
        QVERIFY(model.fillDraft(q));
        QCOMPARE(q.selected_size(),3);
        QCOMPARE(q.selected(0).side(),UnstageEdit::REMOVE_INDEX);
        QCOMPARE(q.selected(1).side(),UnstageEdit::RESTORE_HEAD);
        QCOMPARE(q.selected(2).hunk(),1u);
        QCOMPARE(q.selected(2).ordinal(),0u);
        model.setLayout(true,false);
        QCOMPARE(model.selection().hidden,0);
        QCOMPARE(model.data(model.index(1,1),Qt::CheckStateRole).toInt(),int(Qt::Checked));
        model.clearChecks();
        QCOMPARE(changes.count(),4);
        q.clear_selected();QVERIFY(!model.fillDraft(q));
        QVERIFY(model.toggleHunk(model.index(0,3)));
        QCOMPARE(model.selection().removed,1);
        QCOMPARE(model.selection().restored,1);
        QCOMPARE(model.hunkSelection(model.index(0,1))->checked,2);
        QVERIFY(model.toggleHunk(model.index(0,1)));
        QCOMPARE(model.selection().removed,0);
        QCOMPARE(model.selection().restored,0);
        QVERIFY(model.setData(model.index(0,1),Qt::Checked,Qt::CheckStateRole));
        model.clear();
        QVERIFY(!model.fillDraft(q));
        QCOMPARE(model.selection().removed,0);
    }
    void busyIndexFreezesSelectionUntilExactRecheck() {
        using namespace gitdock::v1;
        FilePreviewModel model;
        QAbstractItemModelTester tester(&model,QAbstractItemModelTester::FailureReportingMode::QtTest);
        QVERIFY(!model.suspendDraft());
        model.clear(true);
        FilePreview page;
        const std::string key("a-\xff",3);
        page.set_tree_id("tree");page.mutable_change()->set_path_key(key);
        page.set_snapshot_id(std::string(64,'a'));page.set_total_edits(2);page.set_next_offset(1);
        auto *line=page.add_lines();
        line->set_source_line(1);line->set_kind(PREVIEW_TEXT);line->set_ending(PREVIEW_LF);
        line->set_display_text("index");
        QVERIFY(model.append(page));
        QVERIFY(model.setData(model.index(0,1),Qt::Checked,Qt::CheckStateRole));
        auto tail=page;
        tail.set_offset(1);tail.set_next_offset(2);
        tail.mutable_lines(0)->set_added(true);tail.mutable_lines(0)->set_display_text("head");
        UnstageDraftQuery draft;
        draft.set_tree_id("tree");draft.set_path_key(key);draft.set_snapshot_id(page.snapshot_id());
        draft.set_staged_snapshot_id(std::string(64,'e'));
        UnstageRechecked response;
        auto *q=response.mutable_previous();
        q->set_tree_id("tree");q->set_path_key(key);q->set_previous_snapshot_id(page.snapshot_id());
        q->set_staged_snapshot_id(draft.staged_snapshot_id());q->set_shown(1);q->set_total(2);
        response.set_snapshot_id(std::string(64,'b'));
        QVERIFY(!model.resumeDraft(response));
        QVERIFY(model.suspendDraft());QVERIFY(model.suspendDraft());
        QVERIFY(model.draftSuspended());
        QVERIFY(!model.append(tail));QVERIFY(!model.fillDraft(draft));
        QVERIFY(!(model.flags(model.index(0,1)) & Qt::ItemIsUserCheckable));
        QVERIFY(!model.setData(model.index(0,1),Qt::Unchecked,Qt::CheckStateRole));
        QVERIFY(!model.toggleHunk(model.index(0,1)));
        model.clearChecks();
        QCOMPARE(model.selection().removed,1);
        model.setLayout(false,true,true);
        QCOMPARE(model.rowCount(),1);
        for(const auto &token:{page.snapshot_id(),std::string(64,'0'),std::string(64,'z'),std::string(63,'1')}) {
            auto bad=response;bad.set_snapshot_id(token);QVERIFY(!model.resumeDraft(bad));
        }
        auto bad=response;bad.mutable_previous()->set_shown(2);QVERIFY(!model.resumeDraft(bad));
        bad=response;bad.mutable_previous()->set_total(3);QVERIFY(!model.resumeDraft(bad));
        bad=response;bad.mutable_previous()->set_path_key("other");QVERIFY(!model.resumeDraft(bad));
        bad=response;bad.mutable_previous()->set_tree_id("other");QVERIFY(!model.resumeDraft(bad));
        bad=response;bad.mutable_previous()->set_previous_snapshot_id(std::string(64,'c'));
        QVERIFY(!model.resumeDraft(bad));
        QVERIFY(model.resumeDraft(response));QVERIFY(!model.resumeDraft(response));
        QVERIFY(!model.draftSuspended());QVERIFY(!model.fillDraft(draft));
        QVERIFY(!model.append(tail));
        tail.set_snapshot_id(response.snapshot_id());
        QVERIFY(model.append(tail));
        model.setLayout(true,false);
        QCOMPARE(model.data(model.index(0,1),Qt::CheckStateRole).toInt(),int(Qt::Checked));
        QCOMPARE(model.data(model.index(0,3),Qt::CheckStateRole).toInt(),int(Qt::Unchecked));
        draft.set_snapshot_id(response.snapshot_id());
        QVERIFY(model.fillDraft(draft));
        QCOMPARE(draft.selected_size(),1);
        QCOMPARE(draft.selected(0).side(),UnstageEdit::REMOVE_INDEX);
        QVERIFY(model.suspendDraft());model.clear(true);
        QVERIFY(!model.draftSuspended());QVERIFY(!model.resumeDraft(response));
        QCOMPARE(model.selection().removed,0);
    }
    void topologyBudget() {
        HistoryModel m; gitdock::v1::HistoryBatch b;
        auto *r=b.add_revisions();r->set_oid("head");
        for(int i=0;i<33;++i) r->add_parents(std::to_string(i));
        QVERIFY(m.append(b));QVERIFY(m.degraded());QVERIFY(m.graph(0)->degraded);
    }
};
QTEST_MAIN(HistoryModelTest)
#include "HistoryModelTest.moc"
