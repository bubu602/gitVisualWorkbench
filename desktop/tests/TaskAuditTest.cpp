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
    void fetchResultRequiresExactSelectedTaskAndPrivateReadback(){
        QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        using namespace gitdock::v1;TaskAudit audit;
        Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);
        Response opened;opened.set_request_id(1);opened.set_generation(1);opened.mutable_repository()->set_repo_id("repo");opened.mutable_repository()->set_tree_id("tree");audit.responded(opened);
        Request request;auto *v=request.mutable_live_fetch_preview();v->set_tree_id("tree");v->set_remote_name("fixture-private-remote");v->set_workspace_id("fixture-private-workspace");v->set_challenge(std::string(32,'s'));v->set_explicitly_consented(true);v->set_reviewed_local_oid(std::string(40,'a'));v->set_reviewed_remote_oid(std::string(40,'b'));
        Response response;auto *r=response.mutable_live_fetch_observation();r->set_tree_id("tree");r->set_remote_name(v->remote_name());r->set_workspace_id(v->workspace_id());r->set_local_oid(v->reviewed_local_oid());r->set_remote_oid(v->reviewed_remote_oid());r->set_local_tree_oid(std::string(40,'c'));r->set_remote_tree_oid(std::string(40,'d'));r->set_object_format("sha1");r->set_pack_bytes(123);r->set_private_receiver_verified(true);r->set_source_config_unchanged(true);r->set_source_head_unchanged(true);
        auto send=[&](quint64 id){request.set_request_id(id);request.set_generation(id);response.set_request_id(id);response.set_generation(id);audit.submitted(request);audit.responded(response);for(const auto &row:audit.records())if(row.request==id)return row.state;return int(-1);};
        QCOMPARE(send(2),int(TaskAudit::Completed));r->set_workspace_id("wrong-workspace");QCOMPARE(send(3),int(TaskAudit::Unknown));r->set_workspace_id(v->workspace_id());
        r->set_network_used(true);QCOMPARE(send(4),int(TaskAudit::Unknown));r->set_network_used(false);r->set_private_receiver_verified(false);QCOMPARE(send(5),int(TaskAudit::Unknown));r->set_private_receiver_verified(true);
        QVERIFY(audit.setRetention(true));QSettings settings;for(const auto &key:settings.allKeys())for(const auto &field:settings.value(key).toMap()){
            QVERIFY(!field.toString().contains("fixture-private")&&!field.toString().contains(QString(32,'s'))&&!field.toString().contains(QString(40,'a')));
        }
        QVERIFY(audit.setRetention(false));
    }
    void integrityReportAuditRequiresExactScopeAndTypedBoundedRows(){
        // Synthetic malformed wire shapes exercise the audit gate only;
        // WorkspaceFlowTest separately observes actual native reports.
        QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        using namespace gitdock::v1;TaskAudit audit;
        const std::string tree="fixture/private-integrity/tree",repo="fixture/private-integrity";
        Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);
        Response opened;opened.set_request_id(1);opened.set_generation(1);opened.mutable_repository()->set_repo_id(repo);opened.mutable_repository()->set_tree_id(tree);audit.responded(opened);
        Request request;auto *q=request.mutable_maintenance_integrity();q->set_tree_id(tree);q->set_reachability(true);q->set_ignore_reflogs(true);
        quint64 id=1;auto send=[&](const MaintenanceIntegrity &v){
            request.set_request_id(++id);request.set_generation(id);audit.submitted(request);Response r;r.set_request_id(id);r.set_generation(id);*r.mutable_maintenance_integrity()=v;audit.responded(r);
            for(const auto &row:audit.records())if(row.request==id)return row.state;return int(-1);
        };
        for(size_t width:{40u,64u}){
            MaintenanceIntegrity good;good.set_tree_id(tree);good.set_reachability(true);good.set_ignore_reflogs(true);good.set_root_count(1);good.set_complete(true);
            auto *row=good.add_rows();row->set_kind(MAINTENANCE_INTEGRITY_KIND_DANGLING);row->set_oid(std::string(width,'a'));row->set_object_type("commit");
            QCOMPARE(send(good),int(TaskAudit::Completed));
            auto bad=good;bad.set_ignore_reflogs(false);QCOMPARE(send(bad),int(TaskAudit::Unknown));bad=good;bad.set_tree_id("other");QCOMPARE(send(bad),int(TaskAudit::Unknown));
            bad=good;*bad.add_rows()=good.rows(0);QCOMPARE(send(bad),int(TaskAudit::Unknown));bad=good;bad.mutable_rows(0)->set_oid(std::string(width,'0'));QCOMPARE(send(bad),int(TaskAudit::Unknown));
            bad=good;bad.mutable_rows(0)->set_object_type("private-marker");QCOMPARE(send(bad),int(TaskAudit::Unknown));
            bad=good;bad.mutable_rows(0)->set_kind(MAINTENANCE_INTEGRITY_KIND_MISSING);QCOMPARE(send(bad),int(TaskAudit::Unknown));bad.set_complete(false);QCOMPARE(send(bad),int(TaskAudit::Completed));
            bad=good;bad.clear_rows();bad.set_complete(false);QCOMPARE(send(bad),int(TaskAudit::Unknown));
        }
        QVERIFY(audit.setRetention(true));QSettings settings;for(const auto &key:settings.allKeys())for(const auto &field:settings.value(key).toMap())QVERIFY(!field.toString().contains("private-integrity")&&!field.toString().contains("private-marker")&&!field.toString().contains(QString(40,'a')));
        QVERIFY(audit.setRetention(false));
    }
    void selectedAuthObservationRequiresExactReceiptAndNoReplay(){
        QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        using namespace gitdock::v1;TaskAudit audit;Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);
        Response opened;opened.set_request_id(1);opened.set_generation(1);opened.mutable_repository()->set_repo_id("repo");opened.mutable_repository()->set_tree_id("tree");audit.responded(opened);
        Request req;auto *q=req.mutable_selected_auth_run();q->set_tree_id("tree");q->set_remote_name("private-remote");q->set_direction(SELECTED_AUTH_DIRECTION_PUSH);q->set_receipt_id(std::string(32,'s'));q->set_explicitly_confirm_local(true);
        Response reply;auto *r=reply.mutable_selected_auth_observation();r->set_tree_id("tree");r->set_remote_name(q->remote_name());r->set_direction(q->direction());r->set_receipt_id(q->receipt_id());r->set_local_head_oid(std::string(40,'a'));r->set_direct_transport("http");r->set_http_status(401);r->set_requests(1);r->set_exit_code(128);r->set_loopback_only(true);r->set_production_auth_unknown(true);r->set_source_identity_config_head_verified(true);r->set_receipt_consumed(true);
        auto send=[&](quint64 id){req.set_request_id(id);req.set_generation(id);reply.set_request_id(id);reply.set_generation(id);audit.submitted(req);audit.responded(reply);for(const auto &v:audit.records())if(v.request==id)return v.state;return -1;};
        QCOMPARE(send(2),int(TaskAudit::Completed));r->set_receipt_id(std::string(32,'x'));QCOMPARE(send(3),int(TaskAudit::Unknown));r->set_receipt_id(q->receipt_id());
        r->set_automatic_retry(true);QCOMPARE(send(4),int(TaskAudit::Unknown));r->set_automatic_retry(false);r->set_credentials_sent(true);QCOMPARE(send(5),int(TaskAudit::Unknown));
        QVERIFY(audit.setRetention(true));QSettings settings;for(const auto &key:settings.allKeys())for(const auto &value:settings.value(key).toMap())QVERIFY(!value.toString().contains("private-remote")&&!value.toString().contains(QString(32,'s'))&&!value.toString().contains(QString(40,'a')));
        QVERIFY(audit.setRetention(false));
    }
    void auditedHookResponseMustMatchSubmittedPlanAndVault(){
        QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        using namespace gitdock::v1;TaskAudit audit;const std::string tree="fixture/hook/tree",plan(32,'p'),vault="known-vault";
        Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);Response opened;opened.set_request_id(1);opened.set_generation(1);opened.mutable_repository()->set_repo_id("fixture/hook");opened.mutable_repository()->set_tree_id(tree);audit.responded(opened);
        Request req;auto *q=req.mutable_ordinary_first_hook_confirm();q->set_explicitly_run_audited_commit_msg(true);auto *c=q->mutable_confirmation();c->set_tree_id(tree);c->set_plan_id(plan);c->set_vault_id(vault);c->set_explicitly_confirmed(true);
        auto send=[&](Request r,Response v,quint64 id){r.set_request_id(id);r.set_generation(id);v.set_request_id(id);v.set_generation(id);audit.submitted(r);audit.responded(v);for(const auto &row:audit.records())if(row.request==id)return row.state;return int(-1);};
        Response result;auto *h=result.mutable_ordinary_first_hook_confirm();h->set_tree_id(tree);h->set_hook_executed(true);h->set_hook_exit_code(1);h->set_source_unchanged(true);h->set_safe_reason("summary-prefix-required");h->set_plan_id(std::string(32,'x'));
        QCOMPARE(send(req,result,2),int(TaskAudit::Unknown));h->set_plan_id(plan);QCOMPARE(send(req,result,3),int(TaskAudit::Failed));
        h->set_hook_exit_code(0);h->clear_safe_reason();h->set_source_unchanged(false);h->set_publication_attempted(true);auto *v=h->mutable_result();v->set_workspace_id("other-vault");v->set_plan_id(plan);v->set_task_id(1);v->set_sequence(1);v->set_state(FIRST_COMMIT_TASK_STATE_COMPLETED);v->set_verified_commit_oid(std::string(40,'a'));
        QCOMPARE(send(req,result,4),int(TaskAudit::Unknown));v->set_workspace_id(vault);QCOMPARE(send(req,result,5),int(TaskAudit::Completed));h->set_publication_unknown(true);QCOMPARE(send(req,result,6),int(TaskAudit::Unknown));
        Request recover;recover.mutable_ordinary_first_hook_recover()->set_tree_id(tree);recover.mutable_ordinary_first_hook_recover()->set_vault_id(vault);Response read;*read.mutable_ordinary_first_hook_recover()=*v;read.mutable_ordinary_first_hook_recover()->set_workspace_id("other-vault");QCOMPARE(send(recover,read,7),int(TaskAudit::Unknown));read.mutable_ordinary_first_hook_recover()->set_workspace_id(vault);QCOMPARE(send(recover,read,8),int(TaskAudit::Completed));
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
        Request stage;stage.mutable_ordinary_stage_publication_confirm()->set_tree_id(tree);
        Response sr;auto *sv=sr.mutable_ordinary_stage_publication_confirm();sv->set_tree_id(tree);sv->set_plan_id(std::string(32,'s'));
        sv->set_phase(ORDINARY_STAGE_PUBLICATION_PHASE_UNKNOWN);sv->set_new_blob_may_exist(true);
        QCOMPARE(send(stage,sr,16),int(TaskAudit::Unknown));
        sv->set_phase(ORDINARY_STAGE_PUBLICATION_PHASE_COMPLETED);sv->set_durable_backup_verified(true);sv->set_readback_verified(true);sv->set_working_file_retained(true);sv->set_verified_candidate_oid(std::string(40,'a'));
        QCOMPARE(send(stage,sr,17),int(TaskAudit::Unknown));
        sv->set_new_blob_verified(true);QCOMPARE(send(stage,sr,18),int(TaskAudit::Completed));
        sv->set_index_only(true);QCOMPARE(send(stage,sr,19),int(TaskAudit::Unknown));
        sv->set_new_blob_may_exist(false);sv->set_new_blob_verified(false);QCOMPARE(send(stage,sr,20),int(TaskAudit::Completed));
        sv->set_phase(ORDINARY_STAGE_PUBLICATION_PHASE_UNKNOWN);QCOMPARE(send(stage,sr,21),int(TaskAudit::Unknown));
        sv->set_phase(ORDINARY_STAGE_PUBLICATION_PHASE_COMPLETED);sv->set_verified_candidate_oid("bad");QCOMPARE(send(stage,sr,22),int(TaskAudit::Unknown));
        sv->set_phase(ORDINARY_STAGE_PUBLICATION_PHASE_REFUSED);sv->set_new_blob_may_exist(true);QCOMPARE(send(stage,sr,23),int(TaskAudit::Unknown));
        QVERIFY(audit.setRetention(true));
        for(const auto &r:audit.records())QVERIFY(!TaskAudit::redacted(r).contains("SECRET"));
        QSettings read;for(const auto &k:read.allKeys())for(const auto &v:read.value(k).toMap())
            QVERIFY(!v.toString().contains("SECRET")&&!v.toString().contains("fixture/private"));
    }
    void externalResetReadbackRequiresExactEchoAndVerifiedEvidence(){
        using namespace gitdock::v1;
        QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        TaskAudit audit;Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);
        Response opened;opened.set_request_id(1);opened.set_generation(1);opened.mutable_repository()->set_repo_id("repository");opened.mutable_repository()->set_tree_id("tree");audit.responded(opened);
        quint64 id=2;
        const auto send=[&](Request req,Response reply){const auto n=id++;req.set_request_id(n);req.set_generation(n);reply.set_request_id(n);reply.set_generation(n);audit.submitted(req);audit.responded(reply);for(const auto &r:audit.records())if(r.request==n)return r.state;return -1;};
        Request prep;auto *p=prep.mutable_reset_readback_prepare();p->set_tree_id("tree");p->set_archive_path("SECRET_ARCHIVE");p->set_explicitly_observe(true);p->set_manifest_digest(std::string(64,'a'));p->set_expected_lease(std::string(64,'b'));
        Response pr;auto *v=pr.mutable_reset_readback_prepare();*v->mutable_selection()=*p;v->set_plan_id(id);v->set_archive_independently_verified(true);
        QCOMPARE(send(prep,pr),int(TaskAudit::Unknown));v->set_plan_id(id);v->set_source_before_verified(true);QCOMPARE(send(prep,pr),int(TaskAudit::Completed));
        Request read;auto *q=read.mutable_reset_readback();q->set_tree_id("tree");q->set_plan_id(3);q->set_explicitly_observe(true);
        Response rr;auto *r=rr.mutable_reset_readback();*r->mutable_query()=*q;r->set_status("unknown");r->set_head_before(std::string(40,'a'));r->set_actual_head(std::string(40,'b'));r->set_expected_head(r->actual_head());r->set_manifest_digest(std::string(64,'a'));
        r->set_archive_unchanged(true);r->set_ref_log_matched(true);r->set_index_matches(true);r->set_worktree_matches(true);
        QCOMPARE(send(read,rr),int(TaskAudit::Unknown));r->set_status("observed_matching_transition");QCOMPARE(send(read,rr),int(TaskAudit::Completed));
        r->mutable_query()->set_plan_id(4);QCOMPARE(send(read,rr),int(TaskAudit::Unknown));*r->mutable_query()=*q;r->set_app_source_reset_executed(true);QCOMPARE(send(read,rr),int(TaskAudit::Unknown));
        QVERIFY(audit.setRetention(true));for(const auto &record:audit.records())QVERIFY(!TaskAudit::redacted(record).contains("SECRET_ARCHIVE"));
        QSettings settings;for(const auto &key:settings.allKeys())for(const auto &value:settings.value(key).toMap())QVERIFY(!value.toString().contains("SECRET_ARCHIVE"));
    }
    void unbornActualStageAuditNeverConvertsUnknownToCompleted(){
        using namespace gitdock::v1;
        QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        TaskAudit audit;Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);
        Response opened;opened.set_request_id(1);opened.set_generation(1);opened.mutable_repository()->set_repo_id("repo");opened.mutable_repository()->set_tree_id("tree");audit.responded(opened);
        quint64 id=2;auto send=[&](Request req,Response reply){const auto n=id++;req.set_request_id(n);req.set_generation(n);reply.set_request_id(n);reply.set_generation(n);audit.submitted(req);audit.responded(reply);for(const auto &r:audit.records())if(r.request==n)return r.state;return -1;};
        Request req;auto *q=req.mutable_unborn_stage_confirm();q->set_tree_id("tree");q->set_plan_id(std::string(32,'p'));q->set_explicitly_confirmed(true);q->set_explicitly_recheck_selected(true);q->set_explicitly_publish_new_blob(true);
        Response response;auto *v=response.mutable_unborn_stage_confirm();v->set_tree_id(q->tree_id());v->set_plan_id(q->plan_id());v->set_phase(ORDINARY_STAGE_PUBLICATION_PHASE_UNKNOWN);v->set_new_blob_may_exist(true);
        QCOMPARE(send(req,response),int(TaskAudit::Unknown));
        v->set_phase(ORDINARY_STAGE_PUBLICATION_PHASE_COMPLETED);v->set_durable_backup_verified(true);v->set_readback_verified(true);v->set_working_file_retained(true);v->set_verified_candidate_oid(std::string(40,'a'));QCOMPARE(send(req,response),int(TaskAudit::Unknown));
        v->set_new_blob_verified(true);QCOMPARE(send(req,response),int(TaskAudit::Completed));
        v->set_phase(ORDINARY_STAGE_PUBLICATION_PHASE_UNKNOWN);QCOMPARE(send(req,response),int(TaskAudit::Unknown));
    }
    void sameTipSwitchAuditRequiresExactEchoAndIndependentProof(){
        using namespace gitdock::v1;
        QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);
        QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());TaskAudit audit;
        Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);
        Response opened;opened.set_request_id(1);opened.set_generation(1);opened.mutable_repository()->set_repo_id("fixture");opened.mutable_repository()->set_tree_id("tree");audit.responded(opened);
        quint64 id=2;
        auto send=[&](Request req,Response reply){const auto n=id++;req.set_request_id(n);req.set_generation(n);reply.set_request_id(n);reply.set_generation(n);audit.submitted(req);audit.responded(reply);for(const auto &r:audit.records())if(r.request==n)return r.state;return -1;};
        Request backup;auto *b=backup.mutable_ordinary_same_tip_switch_backup();b->set_tree_id("tree");b->set_target_name("SECRET");b->set_target_oid(std::string(40,'a'));b->set_explicitly_selected(true);b->set_same_tip_only(true);
        Response br;auto *bv=br.mutable_ordinary_same_tip_switch_backup();*bv->mutable_query()=*b;bv->set_status("published_verified");bv->set_source_match_verified(true);bv->set_archive_bytes(42);bv->set_manifest_digest(std::string(64,'a'));bv->set_archive_sha256(std::string(64,'b'));
        QCOMPARE(send(backup,br),int(TaskAudit::Unknown));bv->set_independent_two_ref_restore(true);QCOMPARE(send(backup,br),int(TaskAudit::Completed));
        bv->mutable_query()->set_target_name("wrong-branch");QCOMPARE(send(backup,br),int(TaskAudit::Unknown));
        Request prepare;auto *p=prepare.mutable_ordinary_same_tip_switch_prepare();p->set_tree_id("tree");p->set_target_name("SECRET");p->set_target_oid(std::string(40,'a'));p->set_explicit_backup_and_vault(true);p->set_same_tip_only(true);
        Response pr;auto *pv=pr.mutable_ordinary_same_tip_switch_prepare();*pv->mutable_query()=*p;pv->set_plan_id(std::string(32,'p'));pv->set_receipt_digest(std::string(32,'r'));pv->set_challenge(std::string(32,'c'));pv->set_independent_two_ref_restore(true);pv->set_source_match_verified(true);
        QCOMPARE(send(prepare,pr),int(TaskAudit::Unknown));pv->set_same_tip_review(true);QCOMPARE(send(prepare,pr),int(TaskAudit::Completed));
        Request confirm;auto *c=confirm.mutable_ordinary_same_tip_switch_confirm();c->set_tree_id("tree");c->set_target_name("SECRET");c->set_target_oid(std::string(40,'a'));c->set_explicitly_confirmed(true);c->set_same_tip_only(true);c->set_challenge(std::string(32,'c'));
        Response cr;auto *cv=cr.mutable_ordinary_same_tip_switch_confirm();*cv->mutable_query()=*c;cv->set_state("unknown");cv->set_task_id(1);
        QCOMPARE(send(confirm,cr),int(TaskAudit::Unknown));cv->set_state("completed");cv->set_confirmed_switched(true);cv->set_refs_index_worktree_objects_unchanged(true);cv->set_verified_head_ref("refs/heads/SECRET");cv->set_verified_oid(std::string(40,'a'));
        QCOMPARE(send(confirm,cr),int(TaskAudit::Unknown));cv->set_post_switch_independent_restore(true);QCOMPARE(send(confirm,cr),int(TaskAudit::Completed));
        cv->mutable_query()->set_challenge(std::string(32,'x'));QCOMPARE(send(confirm,cr),int(TaskAudit::Unknown));
        *cv->mutable_query()=*c;cv->set_verified_head_ref("refs/heads/wrong");QCOMPARE(send(confirm,cr),int(TaskAudit::Unknown));
        QVERIFY(audit.setRetention(true));for(const auto &record:audit.records())QVERIFY(!TaskAudit::redacted(record).contains("SECRET"));
        QSettings read;for(const auto &key:read.allKeys())for(const auto &v:read.value(key).toMap())QVERIFY(!v.toString().contains("SECRET"));
    }
    void nestedRestoreScopeRequiresExactSubmittedBackupSelector(){
        using namespace gitdock::v1;
        QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);
        QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        TaskAudit audit;const std::string tree="SECRET_SOURCE/tree";
        Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);
        Response opened;opened.set_request_id(1);opened.set_generation(1);opened.mutable_repository()->set_repo_id("SECRET_SOURCE");opened.mutable_repository()->set_tree_id(tree);audit.responded(opened);
        const auto scope=audit.currentTree();QVERIFY(!scope.isEmpty());QVERIFY(audit.setRetention(true));
        auto send=[&](Request req,Response reply,quint64 id){
            req.set_request_id(id);req.set_generation(id);reply.set_request_id(id);reply.set_generation(id);
            audit.submitted(req);audit.responded(reply);
            for(const auto &r:audit.records())if(r.request==id)return r.state;
            return int(-1);
        };
        Request restore;restore.mutable_durable_restore_target()->set_execute(true);
        Response result;auto *v=result.mutable_durable_restore_target();
        v->mutable_query()->mutable_backup()->set_tree_id(tree);v->set_status("published_verified");
        v->set_destination_created(true);v->set_destination_verified(true);v->set_raw_index_verified(true);v->set_logical_verified(true);v->set_archive_unchanged(true);
        // Even a seemingly valid response cannot invent a scope that was
        // not explicitly present in the submitted typed selector.
        QCOMPARE(send(restore,result,2),-1);
        restore.mutable_durable_restore_target()->mutable_backup()->set_archive_path("SECRET_ARCHIVE");
        QCOMPARE(send(restore,result,3),-1);
        restore.mutable_durable_restore_target()->mutable_backup()->set_tree_id("SECRET_FOREIGN_TREE");
        QCOMPARE(send(restore,result,4),-1);
        restore.mutable_durable_restore_target()->mutable_backup()->set_tree_id(tree);
        v->mutable_query()->mutable_backup()->set_tree_id("SECRET_FOREIGN_TREE");
        QCOMPARE(send(restore,result,5),int(TaskAudit::Unknown));
        v->mutable_query()->mutable_backup()->set_tree_id(tree);
        // A published result whose echoed request omits execute=true is
        // contradictory, and therefore remains Unknown. Production always
        // echoes the full submitted DurableRestoreTargetQuery.
        QCOMPARE(send(restore,result,12),int(TaskAudit::Unknown));
        *v->mutable_query()=restore.durable_restore_target();
        QCOMPARE(send(restore,result,6),int(TaskAudit::Completed));
        Request backup;backup.mutable_durable_backup_restore();
        Response checked;auto *b=checked.mutable_durable_backup_restore();b->mutable_query()->mutable_backup()->set_tree_id(tree);
        QCOMPARE(send(backup,checked,7),-1);
        backup.mutable_durable_backup_restore()->mutable_backup()->set_tree_id("SECRET_FOREIGN_TREE");
        QCOMPARE(send(backup,checked,8),-1);
        backup.mutable_durable_backup_restore()->mutable_backup()->set_tree_id(tree);
        backup.mutable_durable_backup_restore()->mutable_backup()->set_archive_path("SECRET_ARCHIVE");
        QCOMPARE(send(backup,checked,9),int(TaskAudit::Unknown));
        b->set_raw_index_verified(true);b->set_logical_restore_verified(true);
        QCOMPARE(send(backup,checked,10),int(TaskAudit::Completed));
        b->mutable_query()->mutable_backup()->set_tree_id("SECRET_FOREIGN_TREE");
        QCOMPARE(send(backup,checked,11),int(TaskAudit::Unknown));
        QCOMPARE(audit.currentTree(),scope);
        for(const auto &r:audit.records()){QCOMPARE(r.tree,scope);QVERIFY(!TaskAudit::redacted(r).contains("SECRET"));}
        QSettings persisted;for(const auto &key:persisted.allKeys())for(const auto &value:persisted.value(key).toMap())QVERIFY(!value.toString().contains("SECRET"));
    }
    void bornTypedUnknownAndContradictoryRestoreNeverReportSuccess(){
        using namespace gitdock::v1;
        QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);
        QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        TaskAudit audit;const std::string tree="SECRET_BORN_TREE",vault="A0123456789BCDEF";
        Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);
        Response opened;opened.set_request_id(1);opened.set_generation(1);opened.mutable_repository()->set_repo_id("SECRET_BORN_REPO");opened.mutable_repository()->set_tree_id(tree);audit.responded(opened);
        auto send=[&](Request req,Response reply,quint64 id){
            req.set_request_id(id);req.set_generation(id);reply.set_request_id(id);reply.set_generation(id);
            audit.submitted(req);audit.responded(reply);
            for(const auto &r:audit.records())if(r.request==id)return r.state;
            return int(-1);
        };
        Request plan;plan.mutable_ordinary_born_plan()->set_tree_id(tree);
        Response pr;auto *p=pr.mutable_ordinary_born_plan();p->set_tree_id(tree);p->set_vault_id(vault);
        p->set_plan_id(std::string(32,'p'));p->set_receipt_digest(std::string(32,'r'));p->set_challenge(std::string(32,'c'));p->set_raw_index_digest(std::string(32,'i'));
        p->set_candidate_oid(std::string(40,'a'));p->set_expected_old_oid(std::string(40,'b'));p->set_tree_oid(std::string(40,'c'));
        p->set_independently_restored(true);p->set_source_unchanged(true);
        QCOMPARE(send(plan,pr,2),int(TaskAudit::Unknown)); // no exact member/changed-path shape
        auto *m=p->add_members();m->set_path_key("SECRET_MEMBER");m->set_staged_oid(std::string(40,'d'));m->set_staged_bytes(17);m->set_live_bytes(19);
        p->add_changed_path_keys("SECRET_MEMBER");QCOMPARE(send(plan,pr,3),int(TaskAudit::Completed)); // candidate proof, not publication
        p->set_source_unchanged(false);QCOMPARE(send(plan,pr,4),int(TaskAudit::Unknown));p->set_source_unchanged(true);
        p->set_expected_old_oid(std::string(40,'Z'));QCOMPARE(send(plan,pr,5),int(TaskAudit::Unknown));p->set_expected_old_oid(std::string(40,'b'));
        p->set_tree_id("FOREIGN_TREE");QCOMPARE(send(plan,pr,6),int(TaskAudit::Unknown));p->set_tree_id(tree);
        Request confirm;confirm.mutable_ordinary_born_confirm()->set_tree_id(tree);
        Response cr;auto *c=cr.mutable_ordinary_born_confirm();c->set_workspace_id(vault);c->set_plan_id(std::string(32,'p'));
        c->set_task_id(7);c->set_sequence(3);c->set_verified_commit_oid(std::string(40,'a'));
        c->set_state(FIRST_COMMIT_TASK_STATE_UNKNOWN);QCOMPARE(send(confirm,cr,7),int(TaskAudit::Unknown));
        c->set_state(FIRST_COMMIT_TASK_STATE_PARTIAL);QCOMPARE(send(confirm,cr,8),int(TaskAudit::Unknown));
        c->set_state(FIRST_COMMIT_TASK_STATE_COMPLETED);c->set_task_id(0);QCOMPARE(send(confirm,cr,9),int(TaskAudit::Unknown));c->set_task_id(7);
        c->set_verified_commit_oid(std::string(40,'Z'));QCOMPARE(send(confirm,cr,10),int(TaskAudit::Unknown));
        c->set_verified_commit_oid(std::string(40,'a'));QCOMPARE(send(confirm,cr,11),int(TaskAudit::Completed));
        Request recover;recover.mutable_ordinary_born_recover()->set_tree_id(tree);
        QCOMPARE(send(recover,cr,12),int(TaskAudit::Unknown)); // mismatched typed result
        Response rr;*rr.mutable_ordinary_born_recover()=*c;
        rr.mutable_ordinary_born_recover()->set_state(FIRST_COMMIT_TASK_STATE_UNKNOWN);QCOMPARE(send(recover,rr,13),int(TaskAudit::Unknown));
        rr.mutable_ordinary_born_recover()->set_state(FIRST_COMMIT_TASK_STATE_COMPLETED);QCOMPARE(send(recover,rr,14),int(TaskAudit::Completed));
        Request restore;restore.mutable_ordinary_restore_confirm()->set_tree_id(tree);
        Response sr;auto *v=sr.mutable_ordinary_restore_confirm();v->set_tree_id(tree);v->set_plan_id(std::string(32,'s'));v->set_durable_backup_verified(true);
        v->set_phase(ORDINARY_RESTORE_PHASE_REFUSED);QCOMPARE(send(restore,sr,15),int(TaskAudit::Failed));
        v->set_readback_verified(true);QCOMPARE(send(restore,sr,16),int(TaskAudit::Unknown));v->set_readback_verified(false);
        v->set_working_file_restored(true);QCOMPARE(send(restore,sr,17),int(TaskAudit::Unknown));v->set_working_file_restored(false);
        v->set_index_unchanged(true);QCOMPARE(send(restore,sr,18),int(TaskAudit::Unknown));
        v->set_readback_verified(true);v->set_working_file_restored(true);v->set_phase(ORDINARY_RESTORE_PHASE_COMPLETED);
        QCOMPARE(send(restore,sr,19),int(TaskAudit::Completed));
        v->set_phase(ORDINARY_RESTORE_PHASE_UNKNOWN);QCOMPARE(send(restore,sr,20),int(TaskAudit::Unknown));
        QVERIFY(audit.setRetention(true));
        for(const auto &r:audit.records())QVERIFY(!TaskAudit::redacted(r).contains("SECRET"));
        QSettings persisted;for(const auto &key:persisted.allKeys())for(const auto &value:persisted.value(key).toMap()){
            QVERIFY(!value.toString().contains("SECRET"));QVERIFY(!value.toString().contains(QString::fromStdString(vault)));
        }
    }
    void amendTypedProfileNeverReportsUnknownOrContradictoryEvidenceAsCompleted(){
        using namespace gitdock::v1;
        QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        TaskAudit audit;const std::string tree="SECRET_AMEND_TREE",vault="A0123456789BCDEF";
        Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);
        Response opened;opened.set_request_id(1);opened.set_generation(1);opened.mutable_repository()->set_repo_id("SECRET_AMEND_REPO");opened.mutable_repository()->set_tree_id(tree);audit.responded(opened);
        auto send=[&](Request req,Response reply,quint64 id){
            req.set_request_id(id);req.set_generation(id);reply.set_request_id(id);reply.set_generation(id);audit.submitted(req);audit.responded(reply);
            for(const auto &r:audit.records())if(r.request==id)return r.state;return int(-1);
        };
        Request plan;plan.mutable_ordinary_amend_plan()->set_tree_id(tree);
        Response reply;auto *p=reply.mutable_ordinary_amend_plan();p->set_tree_id(tree);p->set_vault_id(vault);
        p->set_plan_id(std::string(32,'p'));p->set_receipt_digest(std::string(32,'r'));p->set_challenge(std::string(32,'c'));p->set_raw_index_digest(std::string(32,'i'));
        p->set_candidate_oid(std::string(64,'a'));p->set_expected_old_oid(std::string(64,'b'));p->set_tree_oid(std::string(64,'c'));
        p->set_independently_restored(true);p->set_source_unchanged(true);p->set_amend_preserves_index(true);p->set_amend_original_tree_oid(p->tree_oid());p->set_amend_preserved_author_header("author Original <original@example.invalid> 1700000000 +0530");
        auto *m=p->add_members();m->set_path_key("SECRET_MEMBER");m->set_staged_oid(std::string(64,'d'));m->set_staged_bytes(17);m->set_live_bytes(19);
        QCOMPARE(send(plan,reply,2),int(TaskAudit::Completed)); // root; no changed keys is the correct amend profile
        p->add_amend_preserved_parent_oids(std::string(64,'e'));QCOMPARE(send(plan,reply,3),int(TaskAudit::Completed));
        p->add_amend_preserved_parent_oids(std::string(64,'f'));QCOMPARE(send(plan,reply,4),int(TaskAudit::Unknown));p->mutable_amend_preserved_parent_oids()->RemoveLast();
        p->set_amend_preserved_parent_oids(0,std::string(40,'e'));QCOMPARE(send(plan,reply,5),int(TaskAudit::Unknown));p->set_amend_preserved_parent_oids(0,std::string(64,'e'));
        p->set_amend_original_tree_oid(std::string(64,'f'));QCOMPARE(send(plan,reply,6),int(TaskAudit::Unknown));p->set_amend_original_tree_oid(p->tree_oid());
        p->set_amend_preserves_index(false);QCOMPARE(send(plan,reply,7),int(TaskAudit::Unknown));p->set_amend_preserves_index(true);
        p->add_changed_path_keys("SECRET_MEMBER");QCOMPARE(send(plan,reply,8),int(TaskAudit::Unknown));p->clear_changed_path_keys();
        Request born;born.mutable_ordinary_born_plan()->set_tree_id(tree);Response br;*br.mutable_ordinary_born_plan()=*p;
        QCOMPARE(send(plan,br,9),int(TaskAudit::Unknown));QCOMPARE(send(born,br,10),int(TaskAudit::Unknown)); // wrong action/profile
        Request confirm;confirm.mutable_ordinary_amend_confirm()->set_tree_id(tree);
        Response cr;auto *c=cr.mutable_ordinary_amend_confirm();c->set_workspace_id(vault);c->set_plan_id(std::string(32,'p'));c->set_task_id(7);c->set_sequence(3);c->set_verified_commit_oid(std::string(64,'a'));
        c->set_state(FIRST_COMMIT_TASK_STATE_UNKNOWN);QCOMPARE(send(confirm,cr,11),int(TaskAudit::Unknown));
        c->set_state(FIRST_COMMIT_TASK_STATE_PARTIAL);QCOMPARE(send(confirm,cr,12),int(TaskAudit::Unknown));
        c->set_state(FIRST_COMMIT_TASK_STATE_COMPLETED);c->set_task_id(0);QCOMPARE(send(confirm,cr,13),int(TaskAudit::Unknown));c->set_task_id(7);
        QCOMPARE(send(confirm,cr,14),int(TaskAudit::Completed));
        Request recover;recover.mutable_ordinary_amend_recover()->set_tree_id(tree);QCOMPARE(send(recover,cr,15),int(TaskAudit::Unknown));
        Response rr;*rr.mutable_ordinary_amend_recover()=*c;QCOMPARE(send(recover,rr,16),int(TaskAudit::Completed));
        rr.mutable_ordinary_amend_recover()->set_state(FIRST_COMMIT_TASK_STATE_CANCEL_REQUESTED);QCOMPARE(send(recover,rr,17),int(TaskAudit::Unknown));
        QVERIFY(audit.setRetention(true));for(const auto &r:audit.records())QVERIFY(!TaskAudit::redacted(r).contains("SECRET"));
        QSettings persisted;for(const auto &key:persisted.allKeys())for(const auto &value:persisted.value(key).toMap()){
            QVERIFY(!value.toString().contains("SECRET"));QVERIFY(!value.toString().contains(QString::fromStdString(vault)));
        }
    }
    void flow08CoveredRowsStillCompleteOnlyWhenExactCountsAgree(){
        using namespace gitdock::v1;QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        TaskAudit audit;Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);
        Response first;first.set_request_id(1);first.set_generation(1);first.mutable_repository()->set_repo_id("repo");first.mutable_repository()->set_tree_id("tree");audit.responded(first);
        Request q;q.set_request_id(2);q.set_generation(2);q.mutable_flow08_review()->set_tree_id("tree");q.mutable_flow08_review()->set_expected_head_oid(std::string(40,'a'));audit.submitted(q);
        Response result;result.set_request_id(2);result.set_generation(2);auto *v=result.mutable_flow08_review();*v->mutable_query()=q.flow08_review();v->set_complete(true);v->set_current_head_oid(q.flow08_review().expected_head_oid());
        v->set_local_uncontained_count(2);v->set_uncontained_observed_count(1);v->add_commits()->set_tag_contains(true);v->add_commits();audit.responded(result);
        q.set_request_id(3);q.set_generation(3);audit.submitted(q);result.set_request_id(3);result.set_generation(3);v->set_uncontained_observed_count(2);audit.responded(result);
        bool valid=false,invalid=false;for(const auto &r:audit.records()){if(r.request==2){valid=true;QCOMPARE(r.state,int(TaskAudit::Completed));}if(r.request==3){invalid=true;QCOMPARE(r.state,int(TaskAudit::Unknown));}}
        QVERIFY(valid&&invalid);
    }
    void firstStashTypedPlanAndStatusRequirePreservedIndexAndMatchingAction(){
        using namespace gitdock::v1;
        QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        TaskAudit audit;const std::string tree="SECRET_STASH_TREE",vault="A0123456789BCDEF";
        Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);
        Response opened;opened.set_request_id(1);opened.set_generation(1);opened.mutable_repository()->set_repo_id("SECRET_STASH_REPO");opened.mutable_repository()->set_tree_id(tree);audit.responded(opened);
        auto send=[&](Request req,Response reply,quint64 id){
            req.set_request_id(id);req.set_generation(id);reply.set_request_id(id);reply.set_generation(id);audit.submitted(req);audit.responded(reply);
            for(const auto &r:audit.records())if(r.request==id)return r.state;return int(-1);
        };
        Request plan;plan.mutable_ordinary_stash_keep_plan()->set_tree_id(tree);
        Response reply;auto *p=reply.mutable_ordinary_stash_keep_plan();p->set_tree_id(tree);p->set_vault_id(vault);
        p->set_plan_id(std::string(32,'p'));p->set_receipt_digest(std::string(32,'r'));p->set_challenge(std::string(32,'c'));p->set_raw_index_digest(std::string(32,'i'));
        p->set_candidate_oid(std::string(40,'a'));p->set_expected_old_oid(std::string(40,'b'));p->set_tree_oid(std::string(40,'c'));p->set_stash_index_oid(std::string(40,'d'));p->set_stash_keeps_index(true);
        p->set_independently_restored(true);p->set_source_unchanged(true);
        auto *m=p->add_members();m->set_path_key("SECRET_MEMBER");m->set_staged_oid(std::string(40,'e'));m->set_staged_bytes(17);m->set_live_bytes(17);p->add_changed_path_keys("SECRET_MEMBER");
        QCOMPARE(send(plan,reply,2),int(TaskAudit::Completed));
        m->set_live_differs(true);QCOMPARE(send(plan,reply,3),int(TaskAudit::Unknown));m->set_live_differs(false);
        p->clear_changed_path_keys();QCOMPARE(send(plan,reply,4),int(TaskAudit::Unknown));p->add_changed_path_keys("SECRET_MEMBER");
        p->set_stash_keeps_index(false);QCOMPARE(send(plan,reply,5),int(TaskAudit::Unknown));p->set_stash_keeps_index(true);
        Request born;born.mutable_ordinary_born_plan()->set_tree_id(tree);Response br;*br.mutable_ordinary_born_plan()=*p;
        QCOMPARE(send(plan,br,6),int(TaskAudit::Unknown));QCOMPARE(send(born,br,7),int(TaskAudit::Unknown));
        Request confirm;confirm.mutable_ordinary_stash_keep_confirm()->set_tree_id(tree);Response cr;auto *c=cr.mutable_ordinary_stash_keep_confirm();
        c->set_workspace_id(vault);c->set_plan_id(std::string(32,'p'));c->set_task_id(7);c->set_sequence(3);c->set_verified_commit_oid(std::string(40,'a'));
        c->set_state(FIRST_COMMIT_TASK_STATE_PARTIAL);QCOMPARE(send(confirm,cr,8),int(TaskAudit::Unknown));
        c->set_state(FIRST_COMMIT_TASK_STATE_COMPLETED);QCOMPARE(send(confirm,cr,9),int(TaskAudit::Completed));
        Request recover;recover.mutable_ordinary_stash_keep_recover()->set_tree_id(tree);QCOMPARE(send(recover,cr,10),int(TaskAudit::Unknown));
        Response rr;*rr.mutable_ordinary_stash_keep_recover()=*c;QCOMPARE(send(recover,rr,11),int(TaskAudit::Completed));
        QVERIFY(audit.setRetention(true));for(const auto &r:audit.records())QVERIFY(!TaskAudit::redacted(r).contains("SECRET"));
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
    void conflictPreviewAuditRequiresExactBoundTypedReceipt(){
        QTemporaryDir temp;QVERIFY(temp.isValid());QSettings::setDefaultFormat(QSettings::IniFormat);QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,temp.path());
        using namespace gitdock::v1;TaskAudit audit;
        Request open;open.set_request_id(1);open.set_generation(1);open.mutable_open()->set_trusted(true);audit.submitted(open);
        Response opened;opened.set_request_id(1);opened.set_generation(1);opened.mutable_repository()->set_repo_id("fixture");opened.mutable_repository()->set_tree_id("tree");audit.responded(opened);
        auto send=[&](Request req,Response reply,quint64 i){req.set_request_id(i);req.set_generation(i);reply.set_request_id(i);reply.set_generation(i);audit.submitted(req);audit.responded(reply);for(const auto &r:audit.records())if(r.request==i)return r.state;return -1;};
        Request req;auto *b=req.mutable_binary_conflict();b->set_tree_id("tree");b->set_snapshot_id(std::string(64,'a'));b->set_path_key("PRIVATE_PATH");b->set_explicit_review(true);b->set_choice(BINARY_CONFLICT_STAGE3);b->set_expected_binding(std::string(32,'b'));
        Response response;auto *v=response.mutable_binary_conflict();*v->mutable_query()=*b;v->set_binding(b->expected_binding());v->set_head_oid(std::string(40,'c'));v->set_source_index_head_rechecked(true);v->set_before_conflicts(2);v->set_after_conflicts(1);v->set_candidate_verified(true);v->set_other_paths_unchanged(true);
        for(int i=1;i<=3;++i){auto *s=v->add_sides();s->set_stage(i);s->set_mode(0100644);s->set_oid(std::string(40,char('c'+i)));s->set_sha256(std::string(32,char('d'+i)));s->set_status("verified_whole");}
        v->set_candidate_oid(v->sides(2).oid());v->set_candidate_mode(v->sides(2).mode());v->set_candidate_sha256(v->sides(2).sha256());
        QCOMPARE(send(req,response,2),int(TaskAudit::Completed));
        v->mutable_query()->set_path_key("OTHER_PATH");QCOMPARE(send(req,response,3),int(TaskAudit::Unknown));*v->mutable_query()=*b;
        v->set_after_conflicts(2);QCOMPARE(send(req,response,4),int(TaskAudit::Unknown));v->set_after_conflicts(1);
        v->set_execution_allowed(true);QCOMPARE(send(req,response,5),int(TaskAudit::Unknown));v->set_execution_allowed(false);
        Request text;auto *t=text.mutable_text_conflict();t->set_tree_id("tree");t->set_snapshot_id(b->snapshot_id());t->set_path_key(b->path_key());t->set_explicitly_read_selected(true);t->set_choice(TEXT_CONFLICT_STAGE3);t->set_expected_binding(std::string(32,'z'));
        Response tr;auto *tv=tr.mutable_text_conflict();*tv->mutable_query()=*t;*tv->mutable_proof()=*v;tv->set_binding(t->expected_binding());tv->set_live_sha256(std::string(32,'x'));tv->set_live_mode(0644);tv->set_source_working_rechecked(true);tv->set_live_total_lines(3);for(int i=1;i<=3;++i)tv->add_live_lines()->set_line(i);auto *block=tv->add_blocks();block->set_start_line(1);block->set_separator_line(2);block->set_end_line(3);for(int i=1;i<=3;++i){auto *s=tv->add_text_sides();s->set_stage(i);s->set_text_available(true);}
        QCOMPARE(send(text,tr,6),int(TaskAudit::Completed));tv->set_source_working_rechecked(false);QCOMPARE(send(text,tr,7),int(TaskAudit::Unknown));
        Request writer;auto *w=writer.mutable_ordinary_conflict_index_confirm();w->set_tree_id("tree");w->set_plan_id(std::string(32,'w'));w->set_explicitly_confirmed(true);w->set_explicitly_recheck_selected(true);
        Response published;auto *receipt=published.mutable_ordinary_conflict_index_confirm();receipt->set_tree_id("tree");receipt->set_plan_id(w->plan_id());receipt->set_phase(ORDINARY_CONFLICT_INDEX_COMPLETED);receipt->set_durable_backup_verified(true);receipt->set_readback_verified(true);receipt->set_working_file_retained(true);receipt->set_index_only(true);receipt->set_verified_candidate_oid(std::string(40,'a'));
        QCOMPARE(send(writer,published,8),int(TaskAudit::Completed));receipt->set_plan_id(std::string(32,'x'));QCOMPARE(send(writer,published,9),int(TaskAudit::Unknown));
        receipt->set_plan_id(w->plan_id());receipt->set_phase(ORDINARY_CONFLICT_INDEX_UNKNOWN);QCOMPARE(send(writer,published,10),int(TaskAudit::Unknown));
        for(const auto &r:audit.records())QVERIFY(!TaskAudit::redacted(r).contains("PRIVATE_PATH"));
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
