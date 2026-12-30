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
    void actualOutcomeMetadataDoesNotTurnTypedUnknownIntoSuccess(){
        QTemporaryDir temp;QVERIFY(temp.isValid());
        QSettings::setDefaultFormat(QSettings::IniFormat);QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        using namespace gitdock::v1;TaskAudit audit;
        const std::string tree="fixture/private/tree";
        Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);
        Response opened;opened.set_request_id(1);opened.set_generation(1);opened.mutable_repository()->set_repo_id("fixture/private");opened.mutable_repository()->set_tree_id(tree);audit.responded(opened);
        auto send=[&](Request req,Response reply,quint64 id){
            req.set_request_id(id);req.set_generation(id);reply.set_request_id(id);reply.set_generation(id);
            audit.submitted(req);audit.responded(reply);
            for(const auto &r:audit.records())if(r.request==id)return r.state;
            return int(-1);
        };
        Request restore;restore.mutable_durable_restore_target()->mutable_backup()->set_tree_id(tree);
        restore.mutable_durable_restore_target()->set_execute(true);
        Response partial;auto *rv=partial.mutable_durable_restore_target();*rv->mutable_query()=restore.durable_restore_target();
        rv->set_status("partial_staging_retained");rv->set_staging_path("fixture/private/SECRET_PATH");
        QCOMPARE(send(restore,partial,2),int(TaskAudit::Unknown));
        rv->set_status("published_verified");rv->set_destination_created(true);
        rv->set_raw_index_verified(true);rv->set_logical_verified(true);rv->set_archive_unchanged(true);
        QCOMPARE(send(restore,partial,3),int(TaskAudit::Unknown));
        rv->set_destination_verified(true);QCOMPARE(send(restore,partial,4),int(TaskAudit::Completed));
        Request untrack;untrack.mutable_ordinary_untrack_confirm()->set_tree_id(tree);
        Response ur;auto *uv=ur.mutable_ordinary_untrack_confirm();uv->set_tree_id(tree);uv->set_plan_id(std::string(32,'p'));
        uv->set_phase(ORDINARY_UNTRACK_PHASE_UNKNOWN);uv->set_message("SECRET receipt");
        QCOMPARE(send(untrack,ur,5),int(TaskAudit::Unknown));
        uv->set_phase(ORDINARY_UNTRACK_PHASE_COMPLETED);QCOMPARE(send(untrack,ur,6),int(TaskAudit::Unknown));
        uv->set_readback_verified(true);uv->set_durable_backup_verified(true);uv->set_index_only(true);uv->set_working_file_retained(true);
        QCOMPARE(send(untrack,ur,7),int(TaskAudit::Completed));
        Request tracking;tracking.mutable_ordinary_tracking_confirm()->set_tree_id(tree);
        Response tr;auto *tv=tr.mutable_ordinary_tracking_publication();tv->set_tree_id(tree);tv->set_plan_id(std::string(32,'p'));
        tv->set_completed(true);tv->set_candidate_oid(std::string(40,'a'));tv->set_observed_tracking_oid(std::string(40,'a'));
        tv->set_source_config_head_verified(true);tv->set_receiver_unchanged(true);tv->set_absence_backed_up(true);
        QCOMPARE(send(tracking,tr,8),int(TaskAudit::Unknown));
        tv->set_only_tracking_written_by_core(true);QCOMPARE(send(tracking,tr,9),int(TaskAudit::Completed));
        tv->set_tree_id("different-tree");QCOMPARE(send(tracking,tr,10),int(TaskAudit::Unknown));
        tv->set_tree_id(tree);tv->set_absence_backed_up(false);tv->set_expected_old_oid(std::string(40,'b'));
        tv->set_exact_old_ref_backed_up(true);
        QCOMPARE(send(tracking,tr,14),int(TaskAudit::Unknown));
        tv->set_fast_forward_verified(true);QCOMPARE(send(tracking,tr,15),int(TaskAudit::Completed));
        Request log;log.mutable_advanced_log()->set_tree_id(tree);
        Response lr;auto *lv=lr.mutable_advanced_log();lv->set_tree_id(tree);lv->set_stdout_display("token=SECRET");
        lv->set_status("terminated_without_code");QCOMPARE(send(log,lr,11),int(TaskAudit::Unknown));
        lv->set_has_exit_code(true);lv->set_exit_code(42);lv->set_status("exited_nonzero");QCOMPARE(send(log,lr,12),int(TaskAudit::Failed));
        lv->set_exit_code(0);lv->set_status("exited_ok");QCOMPARE(send(log,lr,13),int(TaskAudit::Completed));
        QVERIFY(audit.setRetention(true));
        for(const auto &r:audit.records())QVERIFY(!TaskAudit::redacted(r).contains("SECRET"));
        QSettings read;for(const auto &k:read.allKeys())for(const auto &v:read.value(k).toMap())
            QVERIFY(!v.toString().contains("SECRET")&&!v.toString().contains("fixture/private"));
    }
    void relatedWorktreeSwitchKeepsOldTaskAndBindsNewScope(){
        using namespace gitdock::v1;QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        TaskAudit audit;Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);
        Response first;first.set_request_id(1);first.set_generation(1);first.mutable_repository()->set_repo_id("shared");first.mutable_repository()->set_tree_id("A");audit.responded(first);
        const auto a=audit.currentTree();QVERIFY(!a.isEmpty());
        Request guard;guard.set_request_id(2);guard.set_generation(2);guard.mutable_linked_stage_guard()->set_tree_id("A");guard.mutable_linked_stage_guard()->set_path_key("PRIVATE_PATH");audit.submitted(guard);
        Request linked;linked.set_request_id(3);linked.set_generation(3);linked.mutable_worktree_open()->set_tree_id("A");linked.mutable_worktree_open()->set_path_key("PRIVATE_B");linked.mutable_worktree_open()->set_trusted(true);audit.submitted(linked);
        Response switched;switched.set_request_id(3);switched.set_generation(3);switched.mutable_repository()->set_repo_id("shared");switched.mutable_repository()->set_tree_id("B");audit.responded(switched);
        const auto b=audit.currentTree();QVERIFY(a!=b);
        Response late;late.set_request_id(2);late.set_generation(2);late.mutable_failure()->set_code(BUSY);late.mutable_failure()->set_message("PRIVATE_LOCK_TOKEN");audit.responded(late);
        QCOMPARE(audit.currentTree(),b);
        Request staged;staged.set_request_id(4);staged.set_generation(4);staged.mutable_staged()->set_tree_id("B");audit.submitted(staged);
        Response status;status.set_request_id(4);status.set_generation(4);status.mutable_staged()->set_tree_id("B");audit.responded(status);
        bool old=false,transition=false,newStatus=false;for(const auto &r:audit.records()){
            QVERIFY(!TaskAudit::redacted(r).contains("PRIVATE"));
            if(r.request==2){old=true;QCOMPARE(r.tree,a);QCOMPARE(r.error,int(BUSY));QCOMPARE(r.state,int(TaskAudit::Failed));}
            if(r.request==3){transition=true;QCOMPARE(r.tree,a);QCOMPARE(r.state,int(TaskAudit::Completed));}
            if(r.request==4){newStatus=true;QCOMPARE(r.tree,b);}
        }
        QVERIFY(old&&transition&&newStatus);
        // Failed related switch must preserve B; an unmatched delayed
        // response is unable to change current scope.
        linked.set_request_id(5);linked.set_generation(5);linked.mutable_worktree_open()->set_tree_id("B");audit.submitted(linked);
        Response failed;failed.set_request_id(5);failed.set_generation(5);failed.mutable_failure()->set_code(STALE_CONTEXT);audit.responded(failed);
        QCOMPARE(audit.currentTree(),b);audit.responded(switched);QCOMPARE(audit.currentTree(),b);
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
