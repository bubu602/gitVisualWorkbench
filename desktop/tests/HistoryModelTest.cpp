#include <QtTest/QtTest>
#include "HistoryModel.h"
#include "MainWindow.h"
#include "FilePreviewModel.h"
#include "WorktreePreviewPane.h"
#include <QComboBox>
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
        auto *view = pane.findChild<QTableView *>();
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
        auto *files = pane.findChild<QComboBox *>("worktreeTrackedFiles");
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
        files->setCurrentIndex(0);
        open->click();
        files->setCurrentIndex(1);
        QCOMPARE(canceled.size(), 1);
        open->click();
        QCOMPARE(requested, (QVector<QByteArray>{first, "second.txt"}));
        files->setCurrentIndex(-1);
        QCOMPARE(canceled.size(), 2);
        QVERIFY(canceled[0] < canceled[1]);
        QVERIFY(!open->isEnabled());
        QVERIFY(!pane.offerTrackedFiles("/fixture/.git", QByteArray(64, 'a'),
            {{first, "one"}, {first, "two"}}, request, cancel));
        QCOMPARE(files->count(), 0);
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
    void topologyBudget() {
        HistoryModel m; gitdock::v1::HistoryBatch b;
        auto *r=b.add_revisions();r->set_oid("head");
        for(int i=0;i<33;++i) r->add_parents(std::to_string(i));
        QVERIFY(m.append(b));QVERIFY(m.degraded());QVERIFY(m.graph(0)->degraded);
    }
};
QTEST_MAIN(HistoryModelTest)
#include "HistoryModelTest.moc"
