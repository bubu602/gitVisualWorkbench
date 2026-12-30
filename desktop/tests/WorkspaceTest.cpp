#include "WorkspaceInventory.h"
#include "WorktreePreviewPane.h"
#include "SourceCaptureGlyphs.h"

#include <QtTest/QtTest>
#include <QAccessible>
#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QInputMethodEvent>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QTableView>
#include <QTimer>
#include <QGlyphRun>
#include <QTextLayout>

using namespace gitdock::v1;
using Pane = WorktreePreviewPane;
using Group = TrackedFilesModel::Filter;
using Result = WorktreePreviewModel::Disposition;

class WorkspaceTest final : public QObject {
    Q_OBJECT
private slots:
    void initTestCase() {
        // The Windows source-capture runner provides independently checked
        // copies of its actual installed fonts. Use the same real shaping/
        // registration prerequisite as WorkspaceFlowTest; offscreen Qt
        // may otherwise retain its generic Sans Serif without Han fallback.
        // Outside this source-only fixture the ordinary platform fallback is
        // untouched, and the actual glyph assertion below remains mandatory.
        if (!qEnvironmentVariableIsEmpty("GITDOCK_COMMON_SOURCE_CAPTURE"))
            QVERIFY2(SourceCaptureGlyphs::configureWindowsOffscreenFixtureFonts(*qApp),
                     "actual Windows offscreen fixture font registration/coverage unavailable");
    }
    void chineseUiGlyphsRenderThroughActualSystemFallback() {
        // This checks rendered glyph runs, not a hard-coded family name.
        // A desktop candidate with tofu boxes is not valid visual evidence.
        QFont font=QApplication::font();font.setPointSize(11);
        const auto sample=QStringLiteral("仓库提交分支变基恢复取消确认差异索引");
        QTextLayout layout(sample,font);layout.beginLayout();
        auto line=layout.createLine();QVERIFY(line.isValid());line.setLineWidth(1600);layout.endLayout();
        const auto runs=layout.glyphRuns();QVERIFY2(!runs.isEmpty(),"no actual shaped font fallback");
        qsizetype count=0;
        for(const auto &run:runs){QVERIFY(run.rawFont().isValid());for(auto index:run.glyphIndexes()){
            QVERIFY2(index!=0,"Chinese UI rendered missing-glyph tofu; install a CJK-capable system font");++count;
        }}
        QCOMPARE(count,sample.size());
    }
    void keyboardTraversesVisibleControlsInBothDirections() {
        Pane pane;
        pane.resize(1080, 660);
        pane.show();
        pane.activateWindow();
        QVector<Pane::TrackedFile> rows{{"a", "src/main"}, {"b", "src/second"}, {"new", "notes"}};
        rows[0].stagedChange = true;
        rows[0].staged = QStringLiteral("修改");
        rows[2].untracked = true;
        int requests = 0;
        QVERIFY(pane.offerTrackedFiles("tree", QByteArray(64, 'a'), rows,
            [&](const Pane::Selection &, quint64, int) { ++requests; }, [](quint64) {}, 0, "a", true, 2,
            [&](const QVector<QByteArray> &, quint64) { ++requests; },
            [&](const QByteArray &) { ++requests; }));
        auto *filter = pane.findChild<QLineEdit *>("trackedFileFilter");
        auto *group = pane.findChild<QComboBox *>("worktreeStatusFilter");
        auto *only = pane.findChild<QCheckBox *>();
        auto *table = pane.findChild<QTableView *>("worktreeTrackedFiles");
        auto *count = pane.findChild<QLabel *>("trackedFileCount");
        const QVector<QWidget *> order{filter, group, only, table,
            pane.findChild<QPushButton *>("worktreeSelectAll"),
            pane.findChild<QPushButton *>("worktreeClearSelection"),
            pane.findChild<QPushButton *>("worktreeOpenStaged"),
            pane.findChild<QPushButton *>("worktreeCheckSelected"),
            pane.findChild<QPushButton *>("worktreeOpenTracked")};
        for (auto *widget : order) {
            QVERIFY(widget && widget->isVisible() && widget->isEnabled());
            QVERIFY(!widget->accessibleName().isEmpty());
        }
        QVERIFY(count && table->accessibleDescription().contains(count->text()));
        const auto cell = table->model()->index(0, 1);
        QCOMPARE(cell.data(Qt::AccessibleTextRole), cell.data(Qt::DisplayRole));
        QVERIFY(cell.data(Qt::AccessibleDescriptionRole).toString().contains(QStringLiteral("HEAD")));
        pane.setFocus();
        QTRY_VERIFY(filter->hasFocus());
        for (int i = 1; i < order.size(); ++i) {
            QTest::keyClick(order[i - 1], Qt::Key_Tab);
            QCOMPARE(QApplication::focusWidget(), order[i]);
        }
        for (int i = order.size() - 1; i > 0; --i) {
            QTest::keyClick(order[i], Qt::Key_Backtab, Qt::ShiftModifier);
            QCOMPARE(QApplication::focusWidget(), order[i - 1]);
        }
        QTest::keyClick(filter, Qt::Key_Tab);
        QTest::keyClick(group, Qt::Key_Down);
        QCOMPARE(group->currentData().toInt(), int(Group::Staged));
        QCOMPARE(table->model()->rowCount(), 1);
        QTest::keyClick(group, Qt::Key_Tab);
        QTest::keyClick(only, Qt::Key_Space);
        QCOMPARE(table->model()->rowCount(), 0);
        QTest::keyClick(only, Qt::Key_Space);
        QCOMPARE(table->model()->rowCount(), 1);
        QVERIFY(!table->selectionModel()->hasSelection());
        QVERIFY(table->accessibleDescription().contains(QStringLiteral("已选 0")));
        QTest::keyClick(only, Qt::Key_Tab);
        QTest::keyClick(table, Qt::Key_Tab);
        QCOMPARE(QApplication::focusWidget(), order[4]);
        QTest::keyClick(order[4], Qt::Key_Tab); // No selection: skip disabled actions.
        QVERIFY(filter->hasFocus());
        QCOMPARE(requests, 0);
    }

    void composingFilteringAndMovingNeverOpenAnotherSelection() {
        Pane pane;
        pane.show();
        pane.activateWindow();
        QVector<Pane::TrackedFile> rows{{"one", "same"}, {QByteArray::fromHex("66ff"), "same"}, {"other", "other"}};
        rows[0].stagedChange = rows[1].stagedChange = true;
        QVector<QByteArray> opened;
        int reads = 0;
        QVERIFY(pane.offerTrackedFiles("tree", QByteArray(64, 'a'), rows,
            [&](const Pane::Selection &, quint64, int) { ++reads; }, [](quint64) {},
            0, "one", false, 0, {}, [&](const QByteArray &key) { opened.append(key); }));
        auto *filter = pane.findChild<QLineEdit *>("trackedFileFilter");
        auto *table = pane.findChild<QTableView *>("worktreeTrackedFiles");
        auto *status = pane.findChild<QLabel *>("worktreePreviewStatus");
        auto *inspect = pane.findChild<QPushButton *>("worktreeOpenStaged");
        QVERIFY(filter && table && status && inspect && inspect->isEnabled());
        filter->setFocus();
        QTRY_VERIFY(filter->hasFocus());
        QInputMethodEvent preedit(QStringLiteral("拼"), {});
        QApplication::sendEvent(filter, &preedit);
        QTest::keyClick(filter, Qt::Key_Return);
        QTest::keyClick(filter, Qt::Key_Down);
        QVERIFY(filter->hasFocus());
        inspect->click();
        QVERIFY(opened.isEmpty());
        QInputMethodEvent commit;
        commit.setCommitString("same");
        QApplication::sendEvent(filter, &commit);
        QCOMPARE(table->model()->rowCount(), 2);
        QTest::keyClick(filter, Qt::Key_Return);
        QVERIFY(table->hasFocus());
        QVERIFY(opened.isEmpty());
        QTest::keyClick(table, Qt::Key_Down);
        QCOMPARE(table->currentIndex().data(Qt::UserRole).toByteArray(), rows[1].pathKey);
        QTest::keySequence(table, QKeySequence(QKeySequence::SelectAll));
        QCOMPARE(table->selectionModel()->selectedRows().size(), 2);
        QTest::keyClick(table, Qt::Key_Return);
        QTest::keyClick(table, Qt::Key_Space); // Cursor on row 1, only row 0 selected.
        QCOMPARE(table->selectionModel()->selectedRows().size(), 1);
        QVERIFY(inspect->isEnabled());
        QTest::keyClick(table, Qt::Key_Return);
        QVERIFY(opened.isEmpty());
        QTest::keyClick(table, Qt::Key_Up);
        QTest::keyClick(table, Qt::Key_Down);
        QKeyEvent repeat(QEvent::KeyPress, Qt::Key_Return, Qt::NoModifier, {}, true);
        QApplication::sendEvent(table, &repeat);
        QVERIFY(opened.isEmpty());
        QTest::keyClick(table, Qt::Key_Enter, Qt::KeypadModifier);
        QCOMPARE(opened, QVector<QByteArray>{rows[1].pathKey});

        QTest::keySequence(table, QKeySequence(QKeySequence::Find));
        QVERIFY(filter->hasFocus() && filter->hasSelectedText());
        QTest::keyClicks(filter, "missing");
        QCOMPARE(table->model()->rowCount(), 0);
        QVERIFY(!table->selectionModel()->hasSelection() && !inspect->isEnabled());
        auto *accessible = QAccessible::queryAccessibleInterface(status);
        QVERIFY(accessible && accessible->text(QAccessible::Name).contains(QStringLiteral("没有符合条件")));
        QTest::keyClick(filter, Qt::Key_Return);
        QVERIFY(filter->hasFocus());
        QTest::keyClick(filter, Qt::Key_Escape);
        QCOMPARE(table->model()->rowCount(), 3);
        QVERIFY(!inspect->isEnabled());
        QTest::keyClicks(filter, "other");
        QTest::keyClick(filter, Qt::Key_Down);
        QCOMPARE(table->currentIndex().data(Qt::UserRole).toByteArray(), QByteArray("other"));
        QVERIFY(!inspect->isEnabled());
        QTest::keyClick(table, Qt::Key_Return);
        QCOMPARE(opened.size(), 1);
        QCOMPARE(reads, 0);
    }

    void restoreFollowsTheIndexKeyAndTreeInsteadOfTheRow() {
        Pane pane;
        pane.show();
        pane.activateWindow();
        Pane::TrackedFile first{"a", "same"}, second{"b", "same"}, replacement{"c", "same"};
        first.stagedChange = second.stagedChange = replacement.stagedChange = true;
        QVector<QByteArray> opened;
        const auto offer = [&](const QByteArray &tree, QVector<Pane::TrackedFile> files, char snapshot) {
            return pane.offerTrackedFiles(tree, QByteArray(64, snapshot), std::move(files), {}, {},
                0, {}, true, 0, {}, [&](const QByteArray &key) { opened.append(key); });
        };
        QVERIFY(offer("tree", {first, second}, 'a'));
        auto *filter = pane.findChild<QLineEdit *>("trackedFileFilter");
        auto *table = pane.findChild<QTableView *>("worktreeTrackedFiles");
        auto *inspect = pane.findChild<QPushButton *>("worktreeOpenStaged");
        QVERIFY(filter && table && inspect);
        filter->setFocus();
        QTRY_VERIFY(filter->hasFocus());
        QTest::keyClicks(filter, "sam");
        QTest::keyClick(filter, Qt::Key_Down);
        QTest::keyClick(table, Qt::Key_Down);
        const auto state = pane.viewState();
        QCOMPARE(state.focus, second.pathKey);
        QCOMPARE(state.selected, QVector<QByteArray>{second.pathKey});
        pane.resetInventory("loading");
        QVERIFY(offer("tree", {second, replacement}, 'b'));
        pane.restoreView(state);
        QVERIFY(table->hasFocus());
        QCOMPARE(table->currentIndex().row(), 0);
        QCOMPARE(filter->text(), QStringLiteral("sam"));
        QTest::keyClick(table, Qt::Key_Return);
        QCOMPARE(opened, QVector<QByteArray>{second.pathKey});
        inspect->setFocus();
        const auto button = pane.viewState();
        QVERIFY(offer("tree", {first, second}, 'c'));
        pane.restoreView(button);
        QVERIFY(inspect->hasFocus());
        QTest::keyClick(inspect, Qt::Key_Space);
        QCOMPARE(opened.last(), second.pathKey);
        QCOMPARE(opened.size(), 2);
        QVERIFY(offer("tree", {first, replacement}, 'd'));
        pane.restoreView(state);
        QVERIFY(filter->hasFocus());
        QVERIFY(!table->selectionModel()->hasSelection() && !inspect->isEnabled());
        QVERIFY(offer("other", {first, second}, 'e'));
        pane.restoreView(state);
        QVERIFY(filter->text().isEmpty() && !table->selectionModel()->hasSelection());
        second.stagedChange = false;
        second.untracked = true;
        QVERIFY(offer("tree", {first, second}, 'f'));
        pane.restoreView(state);
        QVERIFY(filter->hasFocus() && !table->selectionModel()->hasSelection());
        QCOMPARE(opened.size(), 2);
    }

    void keyboardCancelAndBusyNeverReplayOrApplyLateResults() {
        Pane pane;
        pane.show();
        pane.activateWindow();
        Pane::TrackedFile file{"raw", "path"};
        file.stagedChange = true;
        QVector<quint64> requests, canceled;
        int opened = 0;
        QVERIFY(pane.offerTrackedFiles("tree", QByteArray(64, '1'), {file},
            [&](const Pane::Selection &s, quint64 generation, int offset) {
                QCOMPARE(s.pathKey, file.pathKey);
                QCOMPARE(offset, 0);
                requests.append(generation);
            }, [&](quint64 generation) { canceled.append(generation); }, 0, file.pathKey,
            false, 0, {}, [&](const QByteArray &) { ++opened; }));
        auto *table = pane.findChild<QTableView *>("worktreeTrackedFiles");
        auto *open = pane.findChild<QPushButton *>("worktreeOpenTracked");
        auto *inspect = pane.findChild<QPushButton *>("worktreeOpenStaged");
        auto *status = pane.findChild<QLabel *>("worktreePreviewStatus");
        auto *timer = pane.findChild<QTimer *>("worktreeObservationExpiry");
        QVERIFY(table && open && inspect && status && timer);
        open->setFocus();
        QTRY_VERIFY(open->hasFocus());
        QTest::keyClick(open, Qt::Key_Space);
        QCOMPARE(requests.size(), 1);
        QVERIFY(!open->isEnabled() && !inspect->isEnabled());
        table->setFocus();
        QTest::keyClick(table, Qt::Key_Return);
        QCOMPARE(opened, 0);
        QTest::keyClick(table, Qt::Key_Escape);
        QCOMPARE(canceled, requests);
        QVERIFY(open->isEnabled() && inspect->isEnabled());
        QTest::keyClick(open, Qt::Key_Space);
        QCOMPARE(requests.size(), 2);
        pane.receive({requests[0], 0, 0, 0, {}, Result::EqualBytes});
        QVERIFY(!open->isEnabled());
        pane.fail(requests[1], 0, Pane::Error::Busy);
        QVERIFY(status->text().contains(QStringLiteral("占用")));
        QCOMPARE(table->currentIndex().data(Qt::UserRole).toByteArray(), file.pathKey);
        QCOMPARE(requests.size(), 2);
        QTest::keyClick(open, Qt::Key_Space);
        QCOMPARE(requests.size(), 3);
        pane.receive({requests[2], 0, 0, 0, {}, Result::EqualBytes});
        QCOMPARE(table->model()->index(0, 2).data().toString(), QStringLiteral("字节一致"));
        QVERIFY(QMetaObject::invokeMethod(timer, "timeout", Qt::DirectConnection));
        pane.receive({requests[2], 0, 0, 0, {}, Result::EqualBytes});
        QCOMPARE(table->model()->index(0, 2).data().toString(), QStringLiteral("未检查"));
        QCOMPARE(requests.size(), 3);
        QTest::keyClick(open, Qt::Key_Space);
        QCOMPARE(requests.size(), 4);
        pane.fail(requests[3], 0, Pane::Error::Stale);
        QVERIFY(!inspect->isEnabled() && !open->isEnabled());
        QTest::keyClick(table, Qt::Key_Return);
        QCOMPARE(opened, 0);
        QCOMPARE(requests.size(), 4);
    }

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
