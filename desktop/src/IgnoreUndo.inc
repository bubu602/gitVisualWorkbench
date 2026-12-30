// GD218: actual generated unborn rule editing, no ordinary repository writes.
void MainWindow::queryIgnoreEditor(){
    if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request q;q.mutable_ignore_editor_open()->set_tree_id(repo_.tree_id());queue({Kind::IgnoreEditorOpen,std::move(q)});
}
void MainWindow::showIgnoreEditor(const gitdock::v1::IgnoreEditorState &state){
    using namespace gitdock::v1;
    QDialog dialog(this);dialog.setWindowTitle(tr("忽略规则编辑器 · 生成的空仓库"));dialog.resize(920,580);auto *l=column(&dialog);
    QStringList tracked;for(const auto &p:state.tracked_paths())tracked<<qs(p);
    l->addWidget(label(tr("私有未出生仓库；实际索引摘要：%1\n已跟踪/暂存：%2").arg(qs(state.index_digest()),tracked.join(", ")),"ignoreEditorIndex"));
    auto *target=new QComboBox;target->setObjectName("ignoreEditorTarget");target->addItems({tr("共享 .gitignore"),tr("本机 .git/info/exclude")});l->addWidget(target);
    auto *edit=new QTextEdit;edit->setObjectName("ignoreEditorRules");edit->setAcceptRichText(false);l->addWidget(edit);
    auto *stage=new QCheckBox(tr("保存后明确暂存共享规则文件"));stage->setObjectName("ignoreEditorStage");l->addWidget(stage);
    auto *readme=new QCheckBox(tr("另外明确暂存合成 README.md"));readme->setObjectName("ignoreEditorReadme");readme->setEnabled(false);l->addWidget(readme);
    QString drafts[2]={qs(state.shared_rules()),qs(state.local_rules())};
    if(!state.shared_present())drafts[0]="/local.properties\n/target/\n";
    int current=0;
    if(ignoreEditorDraft_.session_id()==state.session_id()){
        current=ignoreEditorDraft_.target()==IGNORE_EDITOR_TARGET_LOCAL?1:0;drafts[current]=qs(ignoreEditorDraft_.rules());
        stage->setChecked(ignoreEditorDraft_.stage_shared());readme->setChecked(ignoreEditorDraft_.stage_readme());
    }
    target->setCurrentIndex(current);edit->setPlainText(drafts[current]);
    auto update=[&]{stage->setEnabled(current==0);if(current!=0)stage->setChecked(false);readme->setEnabled(current==0&&stage->isChecked());if(!readme->isEnabled())readme->setChecked(false);};
    connect(stage,&QCheckBox::toggled,&dialog,[&](bool){update();});update();
    connect(target,&QComboBox::currentIndexChanged,&dialog,[&](int next){drafts[current]=edit->toPlainText();current=next;edit->setPlainText(drafts[current]);update();});
    l->addWidget(label(tr("只写入生成的合成工作树。规则顺序、否定和有意义空格保留；本机规则不能暂存。先运行真实匹配预演，已跟踪文件不会自动移除。")));
    auto *run=button(tr("预演命中规则"));run->setObjectName("ignoreEditorPreview");l->addWidget(run);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("返回"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=state.tree_id())return;
    const auto data=edit->toPlainText().toUtf8();Request q;auto *v=q.mutable_ignore_editor_preview();v->set_tree_id(state.tree_id());v->set_session_id(state.session_id());v->set_snapshot(state.snapshot());
    v->set_target(current==0?IGNORE_EDITOR_TARGET_SHARED:IGNORE_EDITOR_TARGET_LOCAL);v->set_rules(data.constData(),size_t(data.size()));v->set_stage_shared(current==0&&stage->isChecked());v->set_stage_readme(current==0&&stage->isChecked()&&readme->isChecked());ignoreEditorDraft_=*v;
    queue({Kind::IgnoreEditorPreview,std::move(q)});
}
void MainWindow::showIgnoreEditorPreview(const gitdock::v1::IgnoreEditorPreview &preview){
    using namespace gitdock::v1;
    QDialog dialog(this);dialog.setWindowTitle(tr("忽略规则 · 实际 Git 预演"));dialog.resize(920,500);auto *l=column(&dialog);
    auto *status=label(tr("目标：%1；%2。命中规则不等于停止跟踪。\n预演标识：%3")
      .arg(preview.target()==IGNORE_EDITOR_TARGET_SHARED?tr("共享规则"):tr("本机规则"),preview.stage_shared()?tr("已选择暂存共享规则"):tr("只保存不暂存"),qs(preview.plan_digest())));
    status->setObjectName("ignoreEditorPreviewStatus");l->addWidget(status);
    auto *rows=new QTableWidget(preview.hits_size(),5);rows->setObjectName("ignoreEditorHits");l->addWidget(rows);
    rows->setHorizontalHeaderLabels({tr("生成路径"),tr("跟踪状态"),tr("规则结果"),tr("来源行"),tr("模式")});rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->horizontalHeader()->setStretchLastSection(true);
    bool collision=false;
    for(int i=0;i<preview.hits_size();++i){
        const auto &h=preview.hits(i);collision|=h.tracked()&&h.ignored_by_rule();
        const QStringList cells={qs(h.path()),h.tracked()?tr("仍受跟踪"):tr("未跟踪"),h.ignored_by_rule()?tr("规则命中"):h.matched_rule()?tr("否定/未忽略"):tr("无匹配"),
            h.matched_rule()?qs(h.source())+":"+QString::number(h.line()):tr("—"),qs(h.pattern())};
        for(int j=0;j<cells.size();++j)rows->setItem(i,j,new QTableWidgetItem(cells[j]));
    }
    if(collision)l->addWidget(label(tr("已跟踪文件仍在索引中；不自动移除。移除跟踪需要独立复核。"),"ignoreEditorTrackedWarning"));
    QString action;
    auto *save=button(tr("保存并按选择暂存"));save->setObjectName("ignoreEditorSave");l->addWidget(save);connect(save,&QPushButton::clicked,&dialog,[&]{action="save";dialog.accept();});
    auto *advance=button(tr("演示外部索引变化（仅合成）"));advance->setObjectName("ignoreEditorAdvance");l->addWidget(advance);connect(advance,&QPushButton::clicked,&dialog,[&]{action="advance";dialog.accept();});
    auto *untrack=button(tr("查看独立移除跟踪练习"));untrack->setEnabled(collision);l->addWidget(untrack);connect(untrack,&QPushButton::clicked,&dialog,[&]{action="untrack";dialog.accept();});
    auto *edit=button(tr("返回编辑"));l->addWidget(edit);connect(edit,&QPushButton::clicked,&dialog,[&]{action="edit";dialog.accept();});
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=preview.tree_id()||ignoreEditorDraft_.session_id()!=preview.session_id()||ignoreEditorDraft_.snapshot()!=preview.snapshot())return;
    if(action=="edit"){showIgnoreEditor(ignoreEditorState_);return;}
    if(action=="untrack"){queryFileOperation(true);return;}
    Request q;
    if(action=="advance"){
        auto *v=q.mutable_ignore_editor_advance();v->set_tree_id(preview.tree_id());v->set_session_id(preview.session_id());v->set_snapshot(preview.snapshot());queue({Kind::IgnoreEditorAdvance,std::move(q)});
    }else if(action=="save"){
        QMessageBox confirm(QMessageBox::Question,tr("确认私有规则保存"),tr("仅生成仓库：%1；%2；%3。已跟踪规则命中文件不会移除。")
            .arg(preview.target()==IGNORE_EDITOR_TARGET_SHARED?tr("共享 .gitignore"):tr("本机 info/exclude"),preview.stage_shared()?tr("暂存共享规则"):tr("不暂存"),preview.stage_readme()?tr("另外暂存 README"):tr("不暂存 README")),
            QMessageBox::Yes|QMessageBox::Cancel,this);confirm.setObjectName("ignoreEditorConfirm");confirm.setDefaultButton(QMessageBox::Cancel);
        if(confirm.exec()!=QMessageBox::Yes||!hasRepo_||active_||repo_.tree_id()!=preview.tree_id())return;
        auto *v=q.mutable_ignore_editor_save();*v->mutable_input()=ignoreEditorDraft_;v->set_plan_digest(preview.plan_digest());queue({Kind::IgnoreEditorSave,std::move(q)});
    }
}
void MainWindow::showIgnoreEditorSave(const gitdock::v1::IgnoreEditorSave &save){
    QDialog dialog(this);dialog.setWindowTitle(tr("私有忽略规则 · 保存与暂存回读"));dialog.resize(740,340);auto *l=column(&dialog);
    auto *status=label(tr("保存：%1；共享规则暂存：%2；README 暂存：%3\n%4")
      .arg(save.saved()?tr("成功"):tr("未证实"),save.rule_staged()?tr("成功"):tr("未暂存"),save.readme_staged()?tr("成功"):tr("未暂存"),qs(save.stage_status())));
    status->setObjectName("ignoreEditorSaveStatus");l->addWidget(status);
    QStringList tracked;for(const auto &p:save.state().tracked_paths())tracked<<qs(p);
    l->addWidget(label(tr("实际私有索引：%1").arg(tracked.join(", ")),"ignoreEditorSavedTracked"));
    auto *again=button(tr("继续编辑"));l->addWidget(again);connect(again,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()==QDialog::Accepted&&!active_&&hasRepo_&&repo_.tree_id()==save.tree_id())queryIgnoreEditor();
}

void MainWindow::queryUndoPreflight(){
    using namespace gitdock::v1;
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();
    QDialog dialog(this);dialog.setWindowTitle(tr("撤销操作 · 证据预检"));dialog.resize(740,350);auto *l=column(&dialog);
    auto *kind=new QComboBox;kind->setObjectName("undoSourceKind");kind->addItems({tr("固定提交（实际反向模拟）"),tr("无版本/未提供备份的未跟踪清理")});l->addWidget(kind);
    auto *oid=new QLineEdit(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_);oid->setObjectName("undoCommitOid");l->addWidget(label(tr("当前选择的完整提交")));l->addWidget(oid);
    connect(kind,&QComboBox::currentIndexChanged,&dialog,[&](int k){oid->setEnabled(k==0);});
    l->addWidget(label(tr("不从日志无条件逆向执行。实际远程跟踪引用仅是本地证据，不证明已发布。未提供可核验版本或备份时不重构文件。")));
    QString action;
    auto *run=button(tr("核对恢复方案"));run->setObjectName("undoPlanRun");l->addWidget(run);connect(run,&QPushButton::clicked,&dialog,[&]{action="plan";dialog.accept();});
    auto *backup=button(tr("本地备份证据"));backup->setObjectName("undoBackupEntry");l->addWidget(backup);connect(backup,&QPushButton::clicked,&dialog,[&]{action="backup";dialog.accept();});
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree)return;
    if(action=="backup"){queryUndoBackup();return;}
    Request q;auto *v=q.mutable_undo_preflight();v->set_tree_id(tree);v->set_kind(kind->currentIndex()==0?UNDO_SOURCE_KIND_COMMIT:UNDO_SOURCE_KIND_NO_VERSION);
    if(kind->currentIndex()==0){
        if(repo_.head_oid().empty()||!fullStorageOid(oid->text(),repo_.object_format()=="sha256"?64:40)){setStatus(tr("需要当前 HEAD 和完整提交"));return;}
        v->set_head_oid(repo_.head_oid());v->set_commit_oid(utf8(oid->text()));
    }
    leavePreview();pages_->setCurrentWidget(historyPage_);queue({Kind::UndoPreflight,std::move(q)});
}
void MainWindow::showUndoPreflight(const gitdock::v1::UndoPreflight &plan){
    using namespace gitdock::v1;
    QDialog dialog(this);dialog.setWindowTitle(tr("撤销策略 · 证据与影响"));dialog.resize(820,440);auto *l=column(&dialog);
    auto *status=label(tr("来源提交：%1\n当前 HEAD：%2\n包含提交的本地远程跟踪引用数：%3；真实发布状态未知。\n%4\n预检标识：%5")
        .arg(qs(plan.commit_oid()),qs(plan.head_oid())).arg(plan.local_remote_containing_count()).arg(qs(plan.reason()),qs(plan.digest())));
    status->setObjectName("undoPlanStatus");l->addWidget(status);
    if(plan.preview_available()&&plan.has_preview())l->addWidget(label(tr("实际反向模拟影响路径：%1；仅预览。").arg(plan.preview().total())));
    else l->addWidget(label(tr("无可核验还原内容，不提供一键恢复。")));
    l->addWidget(label(tr("当前生成练习中已独立验证的临时备份：%1；不是普通仓库恢复证明。").arg(plan.verified_generated_backups())));
    QString action;
    auto *preview=button(tr("重新核对并预览还原内容"));preview->setObjectName("undoPlanPreview");preview->setEnabled(plan.preview_available()&&plan.has_preview());l->addWidget(preview);connect(preview,&QPushButton::clicked,&dialog,[&]{action="preview";dialog.accept();});
    auto *backup=button(tr("本地备份证据"));backup->setObjectName("undoPlanBackup");l->addWidget(backup);connect(backup,&QPushButton::clicked,&dialog,[&]{action="backup";dialog.accept();});
    auto *reflog=button(tr("查看 HEAD 引用日志"));l->addWidget(reflog);connect(reflog,&QPushButton::clicked,&dialog,[&]{action="reflog";dialog.accept();});
    auto *close=button(tr("返回"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=plan.tree_id())return;
    if(action=="backup"){queryUndoBackup();return;}if(action=="reflog"){reflog_->click();return;}
    if(action=="preview"){
        Request q;auto *v=q.mutable_undo_preflight();v->set_tree_id(plan.tree_id());v->set_kind(plan.kind());v->set_head_oid(plan.head_oid());v->set_commit_oid(plan.commit_oid());v->set_expected_digest(plan.digest());queue({Kind::UndoPreflight,std::move(q)});
    }
}
void MainWindow::queryUndoBackup(){
    if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request q;q.mutable_undo_backup()->set_tree_id(repo_.tree_id());queue({Kind::UndoBackup,std::move(q)});
}
void MainWindow::showUndoBackup(const gitdock::v1::UndoBackupInventory &backup){
    QDialog dialog(this);dialog.setWindowTitle(tr("本地备份 · 实际生成练习证据"));dialog.resize(900,460);auto *l=column(&dialog);
    l->addWidget(label(tr("这里只核对当前生成练习的实际备份可读性和摘要。普通项目备份尚未核验；不提供自动恢复。"),"undoBackupStatus"));
    auto *rows=new QTableWidget(backup.rows_size(),5);rows->setObjectName("undoBackupRows");l->addWidget(rows);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setHorizontalHeaderLabels({tr("范围"),tr("标识"),tr("读回摘要"),tr("字节"),tr("证据")});rows->horizontalHeader()->setStretchLastSection(true);
    bool files=false,rebase=false;
    for(int i=0;i<backup.rows_size();++i){const auto &r=backup.rows(i);files|=r.scope()=="generated-file-lab";rebase|=r.scope()=="generated-rebase-lab-readable";
        const QStringList cells={qs(r.scope()),qs(r.id()),qs(r.sha256()),QString::number(r.bytes()),r.verified()?tr("标识重新验证"):tr("仅可读/摘要观察")};
        for(int j=0;j<cells.size();++j)rows->setItem(i,j,new QTableWidgetItem(cells[j]));
    }
    QString action;
    auto *file=button(tr("返回生成文件练习"));file->setEnabled(files);l->addWidget(file);connect(file,&QPushButton::clicked,&dialog,[&]{action="files";dialog.accept();});
    auto *replay=button(tr("返回生成变基练习"));replay->setEnabled(rebase);l->addWidget(replay);connect(replay,&QPushButton::clicked,&dialog,[&]{action="rebase";dialog.accept();});
    // The integrated application may have the separate actual archive verifier.
    // Navigate only to an existing enabled user-facing entry, never invent one.
    auto *archive=findChild<QPushButton*>("backupInspectButton");auto *inspect=button(tr("另选普通项目备份核验"));inspect->setEnabled(archive&&archive->isEnabled());l->addWidget(inspect);
    connect(inspect,&QPushButton::clicked,&dialog,[&]{action="archive";dialog.accept();});
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=backup.tree_id())return;
    if(action=="files")queryFileOperation();else if(action=="rebase")queryRecoveryLab();else if(action=="archive"&&archive&&archive->isEnabled())archive->click();
}
