#include "TaskAudit.h"
#include <QSettings>
#include <QTemporaryDir>
#include <QtTest>
class TaskAuditTest : public QObject {
    Q_OBJECT
private slots:
    void typedRecordsStayScopedAndOptIn(){
        QTemporaryDir temp;QVERIFY(temp.isValid());
        QCoreApplication::setOrganizationName("GitDock-Test");QCoreApplication::setApplicationName("TaskAudit");
        QSettings::setDefaultFormat(QSettings::IniFormat);
        QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        using namespace gitdock::v1;
        TaskAudit audit;QVERIFY(!audit.retentionEnabled());
        auto trusted=[&](quint64 id,const std::string &root,const std::string &tree){
            Request q;q.set_request_id(id);q.set_generation(id);q.mutable_open()->set_directory(root);q.mutable_open()->set_trusted(true);audit.submitted(q);
            Response r;r.set_request_id(id);r.set_generation(id);r.mutable_repository()->set_repo_id(root);r.mutable_repository()->set_tree_id(tree);audit.responded(r);
        };
        const std::string hidden="secret/repo/private";const std::string ta=hidden+"/tree-a",tb=hidden+"/tree-b";
        trusted(1,hidden,ta);const auto oldScope=audit.currentTree();
        Request q;q.set_request_id(2);q.set_generation(2);q.mutable_history_search()->set_tree_id(ta);q.mutable_history_search()->set_literal("PRIVATE TOKEN VALUE");audit.submitted(q);
        trusted(3,hidden,tb);QVERIFY(audit.currentTree()!=oldScope);
        Response wrong;wrong.set_request_id(2);wrong.set_generation(999);wrong.mutable_failure()->set_message("injected secret");audit.responded(wrong);
        Response late;late.set_request_id(2);late.set_generation(2);late.mutable_failure()->set_code(TIMEOUT);late.mutable_failure()->set_message("raw secret xyz");audit.responded(late);
        auto records=audit.records();QCOMPARE(records.size(),3);
        bool old=false;for(const auto &r:records)if(r.request==2){old=true;QCOMPARE(r.tree,oldScope);QCOMPARE(r.state,int(TaskAudit::Failed));QCOMPARE(r.error,int(TIMEOUT));QVERIFY(!TaskAudit::redacted(r).contains("secret"));}
        QVERIFY(old);
        QSettings settings;QVERIFY(settings.allKeys().isEmpty());
        // A foreign-tree request is not recorded in this approved scope.
        q.set_request_id(4);q.set_generation(4);audit.submitted(q);QCOMPARE(audit.records().size(),3);
        QVERIFY(audit.setRetention(true));QVERIFY(audit.retentionEnabled());
        q.set_request_id(5);q.set_generation(5);q.mutable_history_search()->set_tree_id(tb);audit.submitted(q);
        {
            TaskAudit restarted;auto rows=restarted.records();QCOMPARE(rows.size(),4);
            bool found=false;for(const auto &r:rows)if(r.request==5){found=true;QCOMPARE(r.state,int(TaskAudit::Unknown));}
            QVERIFY(found);
            QSettings read;for(const auto &key:read.allKeys()){
                const auto row=read.value(key).toMap();for(const auto &value:row)
                    QVERIFY(!value.toString().contains("secret",Qt::CaseInsensitive)&&!value.toString().contains("PRIVATE TOKEN"));
            }
        }
        audit.endSession();QVERIFY(audit.currentTree().isEmpty());
        QVERIFY(audit.setRetention(false));TaskAudit cleared;QVERIFY(cleared.records().isEmpty());
        // Clearing persisted history doesn't erase currently visible session rows.
        QCOMPARE(audit.records().size(),4);
    }
    void ownedRemoteStatusUnknownUntilReadbackAndOptInSeparate(){
        QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        using namespace gitdock::v1;
        TaskAudit audit;QVERIFY(!audit.ownedRetentionEnabled());const QString w="A0123456789BCDEF",plan=QString(64,'a'),oid=QString(40,'b');
        audit.ownedRemoteSubmitted("../bad",plan,oid);QVERIFY(audit.ownedRemoteRecords().isEmpty());
        audit.ownedRemoteSubmitted(w,plan,oid);audit.ownedRemoteSubmitted(w,plan,oid);
        QCOMPARE(audit.ownedRemoteRecords().size(),1);QVERIFY(!audit.ownedRemoteRecords()[0].verified);QCOMPARE(audit.ownedRemoteRecords()[0].sequence,0);
        QVERIFY(audit.setRetention(true));TaskAudit noOwned;QVERIFY(noOwned.ownedRemoteRecords().isEmpty());
        QVERIFY(audit.setOwnedRetention(true));
        {TaskAudit restarted;QCOMPARE(restarted.ownedRemoteRecords().size(),1);QVERIFY(!restarted.ownedRemoteRecords()[0].verified);}
        OwnedRemoteStatus v;v.set_workspace_id(w.toStdString());v.set_plan_id(QByteArray::fromHex(plan.toLatin1()).toStdString());v.set_candidate_oid(oid.toStdString());v.set_observed_remote_oid(oid.toStdString());v.set_task_id(7);v.set_sequence(3);v.set_completed(true);
        audit.ownedRemoteObserved(v);QVERIFY(!audit.ownedRemoteRecords()[0].verified);
        v.set_remote_read_verified(true);v.set_verified_source_unchanged(true);audit.ownedRemoteObserved(v);QVERIFY(audit.ownedRemoteRecords()[0].verified);
        // Late older readback and unrelated generation cannot overwrite selected task.
        v.set_sequence(2);v.set_completed(false);v.set_unknown(true);audit.ownedRemoteObserved(v);QVERIFY(audit.ownedRemoteRecords()[0].verified);
        v.set_sequence(4);v.set_observed_remote_oid(std::string(40,'c'));audit.ownedRemoteObserved(v);QVERIFY(!audit.ownedRemoteRecords()[0].verified);
        QCOMPARE(audit.ownedRemoteRecords()[0].sequence,4);QCOMPARE(audit.ownedRemoteRecords()[0].observed,QString(40,'c'));
        {TaskAudit restarted;QCOMPARE(restarted.ownedRemoteRecords().size(),1);QCOMPARE(restarted.ownedRemoteRecords()[0].sequence,4);QVERIFY(!restarted.ownedRemoteRecords()[0].verified);}
        {TaskAudit other;v.set_sequence(5);other.ownedRemoteObserved(v);}
        QCOMPARE(audit.ownedRemoteRecords()[0].sequence,5);
        v.set_sequence(4);audit.ownedRemoteObserved(v);QCOMPARE(audit.ownedRemoteRecords()[0].sequence,5);
        QVERIFY(audit.setOwnedRetention(false));TaskAudit cleared;QVERIFY(cleared.ownedRemoteRecords().isEmpty());QCOMPARE(audit.ownedRemoteRecords().size(),1);
    }

};
QTEST_GUILESS_MAIN(TaskAuditTest)
#include "TaskAuditTest.moc"
