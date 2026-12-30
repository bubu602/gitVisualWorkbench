#include <QtTest/QtTest>
#include "HistoryModel.h"
#include "MainWindow.h"
#include "FilePreviewModel.h"
#include "WorktreePreviewPane.h"
#include <QCheckBox>
#include <QItemSelectionModel>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QTableView>
#include <QTableWidget>
#include <initializer_list>

Q_DECLARE_METATYPE(gitdock::v1::HistoryBatch)

namespace {
using Batch = gitdock::v1::HistoryBatch;

std::string objectId(int number, int width) {
    // Every ID deliberately shares its displayed eight-character prefix.
    return QByteArray::number(number, 16).rightJustified(width, '0').toStdString();
}

gitdock::v1::Revision *addCommit(Batch &batch, int width, int number,
                                std::initializer_list<int> parents = {}) {
    auto *commit = batch.add_revisions();
    commit->set_oid(objectId(number, width));
    for (int parent : parents) commit->add_parents(objectId(parent, width));
    return commit;
}

Batch mergeHistory(int width) {
    Batch batch;
    addCommit(batch, width, 1, {2, 3, 4}); // Three parents.
    addCommit(batch, width, 2, {5, 6});
    addCommit(batch, width, 3, {6, 5});    // Criss-cross merge bases.
    addCommit(batch, width, 4, {5, 8});    // One existing lane, one new.
    addCommit(batch, width, 5, {9});
    addCommit(batch, width, 6, {9});
    addCommit(batch, width, 7, {10});      // Disconnected tip while 9 and 8 are pending.
    for (int root : {8, 9, 10}) addCommit(batch, width, root);
    batch.set_next_offset(batch.revisions_size());
    return batch;
}

Batch page(const Batch &source, int first, int count) {
    Batch result;
    for (int i = first; i < first + count; ++i)
        *result.add_revisions() = source.revisions(i);
    result.set_next_offset(first + count);
    result.set_has_more(first + count < source.revisions_size());
    return result;
}

void compareGraph(const HistoryModel &actual, const HistoryModel &expected) {
    QCOMPARE(actual.rowCount(), expected.rowCount());
    QCOMPARE(actual.widestLane(), expected.widestLane());
    QCOMPARE(actual.degraded(), expected.degraded());
    for (int i = 0; i < actual.rowCount(); ++i) {
        QVERIFY(actual.graph(i) && expected.graph(i) && actual.revision(i) && expected.revision(i));
        QVERIFY(actual.revision(i)->SerializeAsString() == expected.revision(i)->SerializeAsString());
        QCOMPARE(actual.graph(i)->node, expected.graph(i)->node);
        QCOMPARE(actual.graph(i)->edges, expected.graph(i)->edges);
        QCOMPARE(actual.graph(i)->degraded, expected.graph(i)->degraded);
    }
}
}

class HistoryModelTest : public QObject {
    Q_OBJECT
private slots:
    void observedBranchBadgesPreserveExactSubjectAndTimestamp(){
        HistoryModel model;Batch batch;
        auto *revision=addCommit(batch,40,1);revision->set_subject("real subject");revision->set_authored_at("2026-01-01T12:00:00+00:00");
        const auto oid=QString::fromStdString(revision->oid());model.setBranchLabels({{oid,QStringList{"main","feature/export"}}});
        QVERIFY(model.append(batch));
        QCOMPARE(model.index(0,1).data().toString(),QStringLiteral("real subject"));
        QCOMPARE(model.index(0,1).data(HistoryModel::BranchLabelsRole).toStringList(),QStringList({"main","feature/export"}));
        QVERIFY(model.index(0,1).data(Qt::ToolTipRole).toString().contains("feature/export"));
        QVERIFY(model.index(0,4).data(Qt::ToolTipRole).toString().contains("2026-01-01T12:00:00+00:00"));
        model.setBranchLabels({});QVERIFY(model.index(0,1).data(HistoryModel::BranchLabelsRole).toStringList().isEmpty());
    }
    void inventoryMetadataColumnsRemainAvailable(){
        WorktreePreviewPane pane;pane.show();pane.activateWindow();
        QVERIFY(pane.offerTrackedFiles("tree",QByteArray(64,'a'),{{"src/a","src/a"}}, {}, {}));
        pane.setFocus();
        auto *table=pane.findChild<QTableView*>("worktreeTrackedFiles");auto *toggle=pane.findChild<QCheckBox*>("worktreeIndexColumns");
        QVERIFY(table&&toggle);QCOMPARE(table->model()->columnCount(),5);
        QVERIFY(table->isColumnHidden(3)&&table->isColumnHidden(4));
        toggle->setChecked(true);QVERIFY(!table->isColumnHidden(3)&&!table->isColumnHidden(4));
        toggle->setChecked(false);QVERIFY(table->isColumnHidden(3)&&table->isColumnHidden(4));
        auto *filter=pane.findChild<QLineEdit*>("trackedFileFilter");QVERIFY(filter);
        QTRY_VERIFY(filter->hasFocus());QTest::keyClick(filter,Qt::Key_I,Qt::ControlModifier|Qt::ShiftModifier);
        QTRY_VERIFY(!table->isColumnHidden(3)&&!table->isColumnHidden(4));QVERIFY(filter->hasFocus());
    }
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
        // Pin the actual paths too: comparing two executions alone would miss
        // an identical but invented edge in both. -1 is the current node.
        const QVector<GraphRow> expected{
            {0, {{-1,0}, {-1,1}, {-1,2}}},
            {0, {{0,-1}, {1,2}, {2,3}, {-1,0}, {-1,1}}},
            {2, {{0,0}, {1,1}, {2,-1}, {3,2}, {-1,1}, {-1,0}}},
            {2, {{0,0}, {1,1}, {2,-1}, {-1,0}, {-1,2}}},
            {0, {{0,-1}, {1,1}, {2,2}, {-1,0}}},
            {1, {{0,0}, {1,-1}, {2,1}, {-1,0}}},
            {2, {{0,0}, {1,1}, {-1,2}}},
            {1, {{0,0}, {1,-1}, {2,1}}},
            {0, {{0,-1}, {1,0}}},
            {0, {{0,-1}}}
        };
        for (int width : {40, 64}) {
            const auto history = mergeHistory(width);
            const int count = history.revisions_size();
            HistoryModel single;
            QVERIFY(single.append(history));
            QCOMPARE(single.rowCount(), expected.size());
            QCOMPARE(single.widestLane(), 4);
            QVERIFY(!single.degraded());
            for (int i = 0; i < count; ++i) {
                const auto *row = single.graph(i);
                QVERIFY(row && !row->degraded);
                QCOMPARE(row->node, expected[i].node);
                QCOMPARE(row->edges, expected[i].edges);
                QVERIFY(single.revision(i)->oid() == objectId(i + 1, width));
            }
            // Each bit marks a page break in one of the nine gaps.
            for (int cuts = 0; cuts < (1 << (count - 1)); ++cuts) {
                HistoryModel paged;
                int first = 0;
                for (int end = 1; end <= count; ++end) {
                    if (end < count && !(cuts & (1 << (end - 1)))) continue;
                    QVERIFY(paged.append(page(history, first, end - first)));
                    QCOMPARE(paged.rowCount(), end);
                    first = end;
                }
                compareGraph(paged, single);
                if (QTest::currentTestFailed()) return;
            }
        }
    }
    void topologyFirstPageSetsFormatOnlyOnSuccess() {
        HistoryModel model;
        QSignalSpy inserting(&model, &QAbstractItemModel::rowsAboutToBeInserted);
        QVERIFY(model.append(Batch{}));
        QVERIFY(!model.append(mergeHistory(8)));
        auto mixed = mergeHistory(40);
        mixed.mutable_revisions(9)->set_oid(objectId(10, 64));
        QVERIFY(!model.append(mixed));
        QVERIFY(inserting.isEmpty());
        QCOMPARE(model.rowCount(), 0);
        QCOMPARE(model.widestLane(), 1);
        QVERIFY(!model.degraded());
        QVERIFY(model.append(mergeHistory(64)));
        QVERIFY(model.append(Batch{}));
        QCOMPARE(inserting.size(), 1);
        QCOMPARE(model.rowCount(), 10);
        QCOMPARE(model.widestLane(), 4);
    }

    void topologyRejectsInvalidPage_data() {
        QTest::addColumn<int>("width");
        QTest::addColumn<Batch>("badPage");
        for (int width : {40, 64}) {
            const int other = width == 40 ? 64 : 40;
            const auto history = mergeHistory(width);
            const auto badLast = [&](const char *name, auto change) {
                auto batch = page(history, 2, 2);
                change(*batch.mutable_revisions(1));
                QTest::addRow("%d-%s", width, name) << width << batch;
            };
            badLast("duplicate-loaded", [&](auto &r) { r.set_oid(objectId(1, width)); });
            badLast("duplicate-in-page", [&](auto &r) { r.set_oid(objectId(3, width)); });
            badLast("missing-id", [](auto &r) { r.clear_oid(); });
            badLast("non-hex-id", [&](auto &r) { r.set_oid(std::string(width, 'x')); });
            badLast("abbreviated-id", [](auto &r) { r.set_oid("12345678"); });
            badLast("empty-parent", [](auto &r) { r.set_parents(0, ""); });
            badLast("non-hex-parent", [&](auto &r) { r.set_parents(0, std::string(width, 'g')); });
            badLast("mixed-parent-width", [&](auto &r) { r.set_parents(0, objectId(5, other)); });
            badLast("self-parent", [](auto &r) { r.set_parents(0, r.oid()); });
            badLast("parent-already-loaded", [&](auto &r) { r.set_parents(0, objectId(1, width)); });
            badLast("parent-earlier-in-page", [&](auto &r) { r.set_parents(0, objectId(3, width)); });
            QTest::addRow("%d-other-format", width) << width << page(mergeHistory(other), 2, 2);
        }
    }

    void topologyRejectsInvalidPage() {
        QFETCH(int, width);
        QFETCH(Batch, badPage);
        const auto history = mergeHistory(width);
        HistoryModel model, reference;
        QVERIFY(model.append(page(history, 0, 2)));
        QVERIFY(reference.append(page(history, 0, 2)));
        QItemSelectionModel selection(&model);
        const QPersistentModelIndex selected(model.index(1, 3));
        selection.setCurrentIndex(selected, QItemSelectionModel::ClearAndSelect | QItemSelectionModel::Rows);
        QSignalSpy inserting(&model, &QAbstractItemModel::rowsAboutToBeInserted);
        QSignalSpy resetting(&model, &QAbstractItemModel::modelAboutToBeReset);
        QVERIFY(!model.append(badPage));
        QVERIFY(inserting.isEmpty() && resetting.isEmpty());
        QVERIFY(selected.isValid() && selection.currentIndex() == selected && selection.isSelected(selected));
        compareGraph(model, reference);
        // Append the valid remainder to expose any partially recorded IDs or
        // changes to the four pending lanes of the rejected page.
        const auto rest = page(history, 2, history.revisions_size() - 2);
        QVERIFY(model.append(rest));
        QVERIFY(reference.append(rest));
        compareGraph(model, reference);
        QCOMPARE(inserting.size(), 1);
        QVERIFY(selection.isSelected(selected));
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
    void topologyPageAndRowLimits() {
        QCOMPARE(HistoryModel::Limit, 5000);
        for (int width : {40, 64}) {
            Batch history;
            for (int i = 1; i <= 199; ++i)
                addCommit(history, width, 1000 + i, {i == 199 ? 1 : 1001 + i});
            const auto merges = mergeHistory(width);
            for (const auto &commit : merges.revisions()) *history.add_revisions() = commit;
            for (int i = history.revisions_size(); i <= HistoryModel::Limit; ++i)
                addCommit(history, width, 10000 + i, {10001 + i});

            HistoryModel model, reference;
            QVERIFY(!model.append(page(history, 0, 201)));
            QCOMPARE(model.rowCount(), 0);
            QVERIFY(model.append(page(history, 0, 200))); // Break just after the three-parent merge.
            QItemSelectionModel selection(&model);
            const QPersistentModelIndex selected(model.index(199, 3));
            selection.setCurrentIndex(selected, QItemSelectionModel::ClearAndSelect);
            QVERIFY(model.append(page(history, 200, merges.revisions_size() - 1)));
            QVERIFY(reference.append(page(history, 0, 199)));
            QVERIFY(reference.append(page(history, 199, merges.revisions_size())));
            compareGraph(model, reference);

            while (model.rowCount() < HistoryModel::Limit - 1) {
                const int count = qMin(200, HistoryModel::Limit - 1 - model.rowCount());
                QVERIFY(model.append(page(history, model.rowCount(), count)));
            }
            QSignalSpy inserted(&model, &QAbstractItemModel::rowsInserted);
            QVERIFY(!model.append(page(history, HistoryModel::Limit - 1, 2)));
            QVERIFY(inserted.isEmpty());
            QCOMPARE(model.rowCount(), HistoryModel::Limit - 1);
            QVERIFY(model.append(page(history, HistoryModel::Limit - 1, 1)));
            QVERIFY(!model.append(page(history, HistoryModel::Limit, 1)));
            QCOMPARE(inserted.size(), 1);
            QCOMPARE(model.rowCount(), HistoryModel::Limit);
            QCOMPARE(model.widestLane(), 4);
            QVERIFY(!model.degraded() && !model.graph(HistoryModel::Limit));
            QVERIFY(model.revision(HistoryModel::Limit - 1)->oid() == history.revisions(HistoryModel::Limit - 1).oid());
            QVERIFY(selected.isValid() && selection.currentIndex() == selected && selection.isSelected(selected));
            QCOMPARE(model.nextMatch(QString::fromStdString(objectId(1, width)), -1), 199);
        }
    }

    void topologyBudget() {
        QCOMPARE(HistoryModel::LaneLimit, 32);
        for (int width : {40, 64}) {
            Batch head, roots;
            auto *merge = addCommit(head, width, 1);
            for (int i = 2; i <= HistoryModel::LaneLimit + 1; ++i) {
                merge->add_parents(objectId(i, width));
                addCommit(roots, width, i);
            }
            HistoryModel exact;
            QVERIFY(exact.append(head));
            QVERIFY(exact.append(roots));
            QVERIFY(!exact.degraded());
            QCOMPARE(exact.widestLane(), 32);
            QCOMPARE(exact.graph(0)->edges.size(), 32);
            for (int i = 1; i <= 32; ++i) {
                QCOMPARE(exact.graph(i)->node, 0);
                QCOMPARE(exact.graph(i)->edges.size(), 33 - i);
                QCOMPARE(exact.graph(i)->edges.first(), qMakePair(0, -1));
            }

            for (bool newTip : {false, true}) {
                HistoryModel model;
                QVERIFY(model.append(head));
                QItemSelectionModel selection(&model);
                const QPersistentModelIndex selected(model.index(0, 1));
                selection.setCurrentIndex(selected, QItemSelectionModel::ClearAndSelect);
                Batch overflow;
                if (newTip) addCommit(overflow, width, 34);
                else addCommit(overflow, width, 2, {34, 35});
                QVERIFY(model.append(overflow));
                QVERIFY(model.degraded() && model.graph(1)->degraded);
                QVERIFY(!model.graph(0)->degraded);
                QCOMPARE(model.graph(0)->edges, exact.graph(0)->edges);
                QCOMPARE(model.widestLane(), 32);
                QVERIFY(model.graph(1)->edges.isEmpty());
                QVERIFY(!model.append(overflow));
                QVERIFY(model.append(page(roots, 1, 1)));
                QVERIFY(model.graph(2)->degraded && model.graph(2)->edges.isEmpty());
                QVERIFY(model.revision(2)->oid() == objectId(3, width));
                QVERIFY(selection.isSelected(selected));

                model.clear();
                QCOMPARE(model.rowCount(), 0);
                QCOMPARE(model.widestLane(), 1);
                QVERIFY(!model.degraded() && !model.graph(0) && !model.revision(0));
                QVERIFY(!selected.isValid() && !selection.currentIndex().isValid() && !selection.hasSelection());
                QVERIFY(model.append(mergeHistory(width))); // Old IDs and lanes must be reusable.
                HistoryModel fresh;
                QVERIFY(fresh.append(mergeHistory(width)));
                compareGraph(model, fresh);
                model.clear();
                QVERIFY(model.append(mergeHistory(width == 40 ? 64 : 40)));
                QVERIFY(!model.degraded());
                QCOMPARE(model.graph(0)->edges.size(), 3);
            }
            // Keep the original single-row overflow case as well.
            merge->add_parents(objectId(34, width));
            HistoryModel wide;
            QVERIFY(wide.append(head));
            QVERIFY(wide.degraded() && wide.graph(0)->degraded && wide.graph(0)->edges.isEmpty());
        }
    }
};
QTEST_MAIN(HistoryModelTest)
#include "HistoryModelTest.moc"
