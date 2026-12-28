#include "WorkspaceInventory.h"
#include "WorktreePreviewPane.h"

#include <QtTest/QtTest>
#include <QComboBox>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QTableView>
#include <QTimer>

using namespace gitdock::v1;
using Pane = WorktreePreviewPane;
using Group = TrackedFilesModel::Filter;
using Result = WorktreePreviewModel::Disposition;

class WorkspaceTest final : public QObject {
    Q_OBJECT
private slots:
    void sameNameDeletionAndRenameStayBoundToRawPaths() {
        for (const int length : {40, 64}) {
            StagedList staged;
            TrackedList tracked;
            staged.set_tree_id("tree");
            tracked.set_tree_id("tree");
            staged.set_snapshot_id(std::string(64, 'a'));
            tracked.set_staged_snapshot_id(staged.snapshot_id());
            tracked.set_untracked_checked(true);
            tracked.set_untracked_available(true);
            const std::string blob(length, 'b'), zero(length, '0');
            for (bool from : {true, false}) {
                auto *row = staged.add_files();
                row->set_display_path("same");
                row->set_path_key(from ? "a" : "b");
                row->set_kind(from ? STAGED_DELETED : STAGED_ADDED);
                row->set_old_mode(from ? 0100644 : 0);
                row->set_new_mode(from ? 0 : 0100644);
                row->set_old_oid(from ? blob : zero);
                row->set_new_oid(from ? zero : blob);
            }
            auto *file = tracked.add_files();
            file->set_path_key("b");
            file->set_display_path("same");
            file->set_oid(blob);
            file->set_mode(0100644);
            auto *replacement = tracked.add_untracked();
            replacement->set_path_key("a");
            replacement->set_display_path("same");
            auto *rename = tracked.add_renames();
            rename->set_old_key("a");
            rename->set_new_key("b");
            auto merged = WorkspaceInventory::merge(staged, tracked, length);
            QVERIFY(merged);
            QCOMPARE(merged->files.size(), 2);
            const auto &old = merged->files[0];
            const auto &next = merged->files[1];
            QVERIFY(old.renamed && old.untracked && old.stagedChange && !old.ordinary());
            QVERIFY(next.renamed && next.ordinary() && next.stagedChange);
            QCOMPARE(old.headOid, QString::fromStdString(blob));
            QCOMPARE(next.oid, old.headOid);
            Pane pane;
            pane.show();
            QByteArray opened;
            QVERIFY(pane.offerTrackedFiles("tree", QByteArray(64, 'a'), merged->files, {}, {}, 0, "a", true,
                0, {}, [&](const QByteArray &key) { opened = key; }));
            auto *inspect = pane.findChild<QPushButton *>("worktreeOpenStaged");
            auto *files = pane.findChild<QTableView *>("worktreeTrackedFiles");
            QVERIFY(inspect && files);
            inspect->click();
            QCOMPARE(opened, QByteArray("a"));
            QCOMPARE(files->model()->index(0, 2).data().toString(), QStringLiteral("未跟踪"));
            files->setCurrentIndex(files->model()->index(1, 0));
            inspect->click();
            QCOMPARE(opened, QByteArray("b"));
            replacement->set_path_key("b");
            QVERIFY(!WorkspaceInventory::merge(staged, tracked, length));
            tracked.clear_untracked();
            tracked.set_untracked_available(false);
            tracked.set_untracked_checked(false);
            auto deleted = WorkspaceInventory::merge(staged, tracked, length);
            QVERIFY(deleted && !deleted->files[0].ordinary() && !deleted->files[0].untracked);
            rename->set_old_key("unknown");
            QVERIFY(!WorkspaceInventory::merge(staged, tracked, length));
            rename->set_old_key("a");
            file->set_oid(std::string(length, 'c'));
            QVERIFY(!WorkspaceInventory::merge(staged, tracked, length));
        }
    }

    void conflictStagesAreReadOnlyEvenWithARegisteredReader() {
        StagedList staged;
        TrackedList tracked;
        staged.set_tree_id("tree");
        tracked.set_tree_id("tree");
        staged.set_snapshot_id(std::string(64, 'a'));
        tracked.set_staged_snapshot_id(staged.snapshot_id());
        tracked.set_excluded_paths(1);
        auto *entry = tracked.add_exceptions();
        entry->set_path_key("conflict");
        entry->set_display_path("<conflict>");
        entry->set_kind(INDEX_CONFLICT);
        for (const int stage : {1, 3}) {
            auto *part = entry->add_stages();
            part->set_stage(stage);
            part->set_mode(0100644);
            part->set_oid(std::string(40, '0' + stage));
        }
        auto inventory = WorkspaceInventory::merge(staged, tracked, 40);
        QVERIFY(inventory);
        QCOMPARE(inventory->omitted, 0);
        QCOMPARE(inventory->files.size(), 1);
        const auto &file = inventory->files.first();
        QVERIFY(file.conflict && !file.ordinary() && !file.stagedChange);
        QVERIFY(file.note.contains(QStringLiteral("阶段 1")) && file.note.contains(QStringLiteral("阶段 3")));
        QVERIFY(!file.note.contains(QStringLiteral("阶段 2")));
        Pane pane;
        pane.show();
        inventory->files.append(Pane::TrackedFile{"ok", "ordinary"});
        int reads = 0;
        QVERIFY(pane.offerTrackedFiles("tree", QByteArray(64, 'a'), inventory->files,
            [&](const Pane::Selection &, quint64, int) { ++reads; }, [](quint64) {}, 0, "conflict",
            false, 16, [&](const QVector<QByteArray> &, quint64) { ++reads; }));
        auto *check = pane.findChild<QPushButton *>("worktreeCheckSelected");
        auto *open = pane.findChild<QPushButton *>("worktreeOpenTracked");
        auto *group = pane.findChild<QComboBox *>("worktreeStatusFilter");
        auto *table = pane.findChild<QTableView *>("worktreeTrackedFiles");
        QVERIFY(open && check && group && table);
        QVERIFY(!open->isEnabled() && !check->isEnabled());
        table->selectAll();
        QVERIFY(!open->isEnabled() && !check->isEnabled());
        group->setCurrentIndex(group->findData(int(Group::Conflicts)));
        QCOMPARE(table->model()->rowCount(), 1);
        check->click();
        open->click();
        QCOMPARE(reads, 0);
        entry->mutable_stages(1)->set_stage(1);
        QVERIFY(!WorkspaceInventory::merge(staged, tracked, 40));
        entry->mutable_stages(1)->set_stage(4);
        QVERIFY(!WorkspaceInventory::merge(staged, tracked, 40));
        entry->set_kind(INDEX_SUBMODULE);
        QVERIFY(!WorkspaceInventory::merge(staged, tracked, 40));
    }

    void busyKeepsTheSelectionWithoutAnAutomaticRead() {
        Pane pane;
        pane.show();
        auto *next = pane.findChild<QPushButton *>("worktreePreviewNext");
        auto *cancel = pane.findChild<QPushButton *>("worktreePreviewCancel");
        auto *table = pane.findChild<QTableView *>("worktreeTrackedFiles");
        auto *open = pane.findChild<QPushButton *>("worktreeOpenTracked");
        auto *check = pane.findChild<QPushButton *>("worktreeCheckSelected");
        QVERIFY(next && cancel && table && open && check);
        QVector<Pane::TrackedFile> rows{{"a", "a"}, {"b", "b"}};
        QVERIFY(pane.offerTrackedFiles("tree", QByteArray(64, 'a'), rows, {}, {}));
        QVERIFY(!next->isVisible() && !cancel->isVisible() && !check->isVisible());
        QVector<quint64> reads;
        QVERIFY(pane.offerTrackedFiles("tree", QByteArray(64, 'a'), rows,
            [&](const Pane::Selection &s, quint64 g, int offset) {
                QCOMPARE(s.pathKey, QByteArray("a")); QCOMPARE(offset, 0); reads.append(g);
            }, [](quint64) {}, 0, "a", false, 16,
            [&](const QVector<QByteArray> &keys, quint64 g) {
                QCOMPARE(keys, (QVector<QByteArray>{"a", "b"})); reads.append(g);
            }));
        open->click();
        QCOMPARE(reads.size(), 1);
        pane.fail(reads[0], 0, Pane::Error::Busy);
        QVERIFY(open->isEnabled() && !cancel->isEnabled());
        QCOMPARE(table->selectionModel()->selectedRows().size(), 1);
        QCOMPARE(reads.size(), 1);
        table->selectAll();
        check->click();
        QCOMPARE(reads.size(), 2);
        pane.failStatus(reads[1], Pane::Error::Busy);
        QCOMPARE(table->selectionModel()->selectedRows().size(), 2);
        QVERIFY(check->isEnabled());
        QCOMPARE(reads.size(), 2);
        check->click();
        QCOMPARE(reads.size(), 3);
        QVERIFY(reads[2] > reads[1] && reads[1] > reads[0]);
        pane.receiveStatus(reads[1], {"a", "b"}, {Result::Text, Result::Binary});
        QVERIFY(!check->isEnabled());
        auto *group = pane.findChild<QComboBox *>("worktreeStatusFilter");
        QVERIFY(group);
        group->setCurrentIndex(group->findData(int(Group::Unchecked)));
        QCOMPARE(table->model()->rowCount(), 2);
        pane.receiveStatus(reads[2], {"a", "b"}, {Result::EqualBytes, Result::Text});
        QCOMPARE(table->model()->rowCount(), 0);
        QVERIFY(!check->isEnabled() && !open->isEnabled());
        group->setCurrentIndex(group->findData(int(Group::All)));
        QCOMPARE(table->selectionModel()->selectedRows().size(), 0);
        QCOMPARE(table->model()->index(0, 2).data().toString(), QStringLiteral("字节一致"));
    }

    void batchSelectionAndResultsFollowOnlyVisibleKeys() {
        Pane pane;
        pane.show();
        QVector<Pane::TrackedFile> rows{{"a", "one/file"}, {"b", "two/file"}, {"c", "two/equal"},
                                       {"d", "two/missing"}, {"e", "binary"}};
        rows[0].stagedChange = true;
        rows[0].staged = QStringLiteral("修改");
        quint64 request = 0;
        QVector<quint64> canceled;
        QVector<QByteArray> keys;
        QVERIFY(pane.offerTrackedFiles("tree", QByteArray(64, 'a'), rows,
            [](const Pane::Selection &, quint64, int) { QFAIL("unexpected page"); },
            [&](quint64 g) { canceled.append(g); }, 0, {}, false, 4,
            [&](const QVector<QByteArray> &selected, quint64 g) { keys = selected; request = g; }));
        auto *table = pane.findChild<QTableView *>("worktreeTrackedFiles");
        auto *group = pane.findChild<QComboBox *>("worktreeStatusFilter");
        auto *filter = pane.findChild<QLineEdit *>("trackedFileFilter");
        auto *summary = pane.findChild<QLabel *>("worktreeStateSummary");
        auto *count = pane.findChild<QLabel *>("trackedFileCount");
        auto *all = pane.findChild<QPushButton *>("worktreeSelectAll");
        auto *clear = pane.findChild<QPushButton *>("worktreeClearSelection");
        auto *check = pane.findChild<QPushButton *>("worktreeCheckSelected");
        auto *timer = pane.findChild<QTimer *>("worktreeObservationExpiry");
        QVERIFY(table && group && filter && summary && count && all && clear && check && timer);
        all->click();
        QCOMPARE(table->selectionModel()->selectedRows().size(), 5);
        QVERIFY(!check->isEnabled() && !request);
        filter->setText("file");
        QVERIFY(count->text().contains(QStringLiteral("已选 2")));
        check->click();
        const auto first = request;
        const auto firstKeys = keys;
        QCOMPARE(keys, (QVector<QByteArray>{"a", "b"}));
        QVERIFY(first && !check->isEnabled());
        filter->setText("one/");
        QCOMPARE(canceled, QVector<quint64>{first});
        pane.receiveStatus(first, firstKeys, {Result::Text, Result::Binary});
        QCOMPARE(table->model()->index(0,2).data().toString(), QStringLiteral("未检查"));
        filter->clear();
        QCOMPARE(table->selectionModel()->selectedRows().size(), 1);
        table->selectionModel()->select(QItemSelection(table->model()->index(0, 0), table->model()->index(3, 4)),
                                        QItemSelectionModel::ClearAndSelect);
        check->click();
        QVERIFY(request > first);
        QCOMPARE(keys, (QVector<QByteArray>{"a", "b", "c", "d"}));
        pane.failStatus(first, Pane::Error::Stale);
        pane.receiveStatus(request, keys, {Result::Text, Result::Binary, Result::EqualBytes, Result::Missing});
        QVERIFY(summary->text().contains(QStringLiteral("内容修改 2")));
        QVERIFY(summary->text().contains(QStringLiteral("两层都有 1")));
        QVERIFY(summary->text().contains(QStringLiteral("字节一致 1")));
        QVERIFY(summary->text().contains(QStringLiteral("需复核 1")));
        QVERIFY(summary->text().contains(QStringLiteral("未检查 1")));
        for (const auto &[state, expected] : std::initializer_list<std::pair<Group, int>>{
                {Group::Changed, 2}, {Group::Both, 1}, {Group::Equal, 1},
                {Group::Review, 1}, {Group::Unchecked, 1}, {Group::All, 5}}) {
            group->setCurrentIndex(group->findData(int(state)));
            QCOMPARE(table->model()->rowCount(), expected);
        }
        QVERIFY(timer->isActive());
        QVERIFY(QMetaObject::invokeMethod(timer, "timeout", Qt::DirectConnection));
        QVERIFY(!summary->text().contains(QStringLiteral("内容修改")));
        QCOMPARE(table->model()->index(0,2).data().toString(), QStringLiteral("未检查"));
        clear->click();
        table->setCurrentIndex(table->model()->index(0, 0));
        check->click();
        pane.receiveStatus(request, {"other"}, {Result::Text});
        QVERIFY(check->isEnabled());
        QCOMPARE(table->model()->index(0,2).data().toString(), QStringLiteral("未检查"));
        check->click();
        pane.failStatus(request, Pane::Error::Stale);
        QCOMPARE(table->model()->rowCount(), 0);
        QVERIFY(!check->isEnabled() && !timer->isActive());
    }
};

QTEST_MAIN(WorkspaceTest)
#include "WorkspaceTest.moc"
