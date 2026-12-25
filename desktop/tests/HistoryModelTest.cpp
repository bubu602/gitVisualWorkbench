#include <QtTest/QtTest>
#include "HistoryModel.h"

class HistoryModelTest : public QObject {
    Q_OBJECT
private slots:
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
    void topologyBudget() {
        HistoryModel m; gitdock::v1::HistoryBatch b;
        auto *r=b.add_revisions();r->set_oid("head");
        for(int i=0;i<33;++i) r->add_parents(std::to_string(i));
        QVERIFY(m.append(b));QVERIFY(m.degraded());QVERIFY(m.graph(0)->degraded);
    }
};
QTEST_MAIN(HistoryModelTest)
#include "HistoryModelTest.moc"
