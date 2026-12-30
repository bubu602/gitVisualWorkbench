// Generated-only file/stash operations and immutable committed-ignore rules.
void MainWindow::queryFileOperation(bool fresh){
    using namespace gitdock::v1;
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();
    if(!fresh&&fileOperationState_.tree_id()==tree&&!fileOperationState_.session_id().empty()){
        leavePreview();pages_->setCurrentWidget(historyPage_);Request q;auto *v=q.mutable_file_operation_read();v->set_tree_id(tree);v->set_session_id(fileOperationState_.session_id());queue({Kind::FileOperationRead,std::move(q)});return;
    }
    QDialog dialog(this);dialog.resize(740,440);dialog.setWindowTitle(tr("文件与贮藏 · 合成仓库预检"));auto *l=column(&dialog);
    auto *kind=new QComboBox;kind->setObjectName("fileOperationKind");kind->addItems({tr("GD026 恢复单文件"),tr("GD027 移动与重命名"),tr("GD028 移除跟踪"),tr("GD029 清理候选"),tr("GD031 新建贮藏"),tr("GD030 应用并保留贮藏")});l->addWidget(kind);
    auto *hazard=new QCheckBox;hazard->setObjectName("fileOperationHazard");l->addWidget(hazard);
    auto *keep=new QCheckBox(tr("保留暂存区"));keep->setObjectName("fileOperationKeep");keep->setChecked(true);l->addWidget(keep);
    auto *untracked=new QCheckBox(tr("包含未跟踪文件"));untracked->setObjectName("fileOperationUntracked");l->addWidget(untracked);
    auto *dirs=new QCheckBox(tr("包含未跟踪目录"));dirs->setObjectName("fileOperationDirs");dirs->setChecked(true);l->addWidget(dirs);
    auto *ignored=new QCheckBox(tr("包含被忽略的文件"));ignored->setObjectName("fileOperationIgnored");l->addWidget(ignored);
    auto update=[&]{const int k=kind->currentIndex();hazard->setChecked(false);
        hazard->setText(QStringList({tr("场景：来源提交缺失所选文件"),tr("场景：目标文件已存在"),tr("场景：索引和工作区独立修改"),
           tr("场景：预检后新增合成候选"),tr("场景：没有新修改（已有旧贮藏）"),tr("场景：应用发生真实文本冲突")}).value(k));
        keep->setEnabled(k==4);untracked->setEnabled(k==4);dirs->setEnabled(k==3);ignored->setEnabled(k==3);
    };connect(kind,&QComboBox::currentIndexChanged,&dialog,[&](int){update();});update();
    l->addWidget(label(tr("只创建新的固定合成工作树并运行真实 Git；不读取或改写当前项目文件。新练习替换以前临时练习及其备份，备份不跨核心会话保留。")));
    auto *run=button(tr("建立私有预检"));run->setObjectName("fileOperationPlanRun");l->addWidget(run);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree)return;
    const int k=kind->currentIndex();Request q;auto *v=q.mutable_file_operation_plan();v->set_tree_id(tree);v->set_kind(static_cast<FileOperationKind>(k+1));v->set_hazard_fixture(hazard->isChecked());
    v->set_keep_index(k==4&&keep->isChecked());v->set_include_untracked(k==4&&untracked->isChecked());v->set_include_dirs(k==3&&dirs->isChecked());v->set_include_ignored(k==3&&ignored->isChecked());
    leavePreview();pages_->setCurrentWidget(historyPage_);queue({Kind::FileOperationPlan,std::move(q)});
}
void MainWindow::showFileOperation(const gitdock::v1::FileOperationState &state){
    using namespace gitdock::v1;
    QDialog dialog(this);dialog.resize(1060,620);dialog.setWindowTitle(tr("私有文件操作 · 实际 Git 核对"));auto *l=column(&dialog);
    const QString phase=state.phase()==FILE_OPERATION_PHASE_VERIFIED?tr("实际执行结果已验证"):state.phase()==FILE_OPERATION_PHASE_PREPARED?tr("尚未执行"):tr("状态未知或已受理；不自动重试");
    auto *status=label(tr("%1；%2\n%3\n当前 HEAD：%4\n索引摘要：%5\n原贮藏：%6；当前贮藏：%7；已验证临时备份：%8")
      .arg(phase,state.blocked()?tr("已阻止"):tr("仅合成仓库"),qs(state.reason()),qs(state.head()),qs(state.index_digest()),qs(state.original_stash()),qs(state.stash_oid())).arg(state.backup_count()));
    status->setObjectName("fileOperationStatus");l->addWidget(status);
    if(state.phase()==FILE_OPERATION_PHASE_VERIFIED&&state.kind()==FILE_OPERATION_KIND_STASH_CREATE)
        l->addWidget(label(state.new_stash()?tr("实际读回新贮藏记录。"):tr("没有新修改；没有新增贮藏，旧记录保持。"),"fileOperationStashResult"));
    if(!state.conflicts().empty()){
        QStringList items;for(const auto &p:state.conflicts())items<<qs(p);
        l->addWidget(label(tr("实际冲突路径：%1。贮藏记录保留；不存在变基继续操作。").arg(items.join(", ")),"fileOperationConflicts"));
    }
    auto *rows=new QTableWidget(state.paths_size(),5);rows->setObjectName("fileOperationRows");l->addWidget(rows);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setHorizontalHeaderLabels({tr("合成路径"),tr("预检文件"),tr("当前文件"),tr("预检索引"),tr("当前索引")});rows->horizontalHeader()->setStretchLastSection(true);
    for(int i=0;i<state.paths_size();++i){
        const auto &p=state.paths(i);const auto *old=&p;
        for(const auto &v:fileOperationOriginal_.paths())if(v.path()==p.path()){old=&v;break;}
        const auto describe=[&](const FileOperationPath &v){return v.exists()?qs(v.sha256()).left(12):tr("不存在");};
        const auto index=[&](const FileOperationPath &v){return v.tracked()?(v.index_oid().empty()?tr("未合并"):qs(v.index_oid()).left(12)):tr("未跟踪");};
        const QStringList cells={qs(p.path()),describe(*old),describe(p),index(*old),index(p)};
        for(int j=0;j<cells.size();++j)rows->setItem(i,j,new QTableWidgetItem(cells[j]));
    }
    if(state.kind()==FILE_OPERATION_KIND_CLEAN){
        QStringList candidates;for(const auto &p:state.clean_candidates())candidates<<qs(p);
        l->addWidget(label(tr("实际 clean -n 候选（不会删除）：%1").arg(candidates.join(", ")),"fileOperationCandidates"));
    }
    QString action;
    auto *execute=button(tr("独立备份后复核执行"));execute->setObjectName("fileOperationExecute");execute->setEnabled(state.phase()==FILE_OPERATION_PHASE_PREPARED&&!state.blocked()&&state.kind()!=FILE_OPERATION_KIND_CLEAN);l->addWidget(execute);
    connect(execute,&QPushButton::clicked,&dialog,[&]{action="execute";dialog.accept();});
    auto *recheck=button(tr("重新核对清理候选（不删除）"));recheck->setObjectName("fileOperationCleanRecheck");recheck->setEnabled(state.kind()==FILE_OPERATION_KIND_CLEAN);l->addWidget(recheck);
    connect(recheck,&QPushButton::clicked,&dialog,[&]{action="clean";dialog.accept();});
    auto *bottom=new QHBoxLayout;l->addLayout(bottom);
    auto *refresh=button(tr("重新读取私有现场"));bottom->addWidget(refresh);connect(refresh,&QPushButton::clicked,&dialog,[&]{action="refresh";dialog.accept();});
    auto *fresh=button(tr("新建私有练习"));fresh->setObjectName("fileOperationNew");bottom->addWidget(fresh);connect(fresh,&QPushButton::clicked,&dialog,[&]{action="new";dialog.accept();});
    auto *close=button(tr("返回（保留临时现场）"));close->setObjectName("fileOperationClose");bottom->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=state.tree_id()||fileOperationState_.session_id()!=state.session_id())return;
    if(action=="refresh"||action=="new"){queryFileOperation(action=="new");return;}
    Request q;
    if(action=="execute"){
        QMessageBox box(QMessageBox::Question,tr("独立合成文件备份"),tr("先创建并核验当前私有文件及索引的独立备份；稍后另行确认真实 Git 执行。"),QMessageBox::Yes|QMessageBox::Cancel,this);
        box.setDefaultButton(QMessageBox::Cancel);if(box.exec()!=QMessageBox::Yes||!hasRepo_||active_||repo_.tree_id()!=state.tree_id())return;
        auto *v=q.mutable_file_operation_backup();v->set_tree_id(state.tree_id());v->set_session_id(state.session_id());v->set_snapshot(state.snapshot());queue({Kind::FileOperationBackup,std::move(q)});
    }else if(action=="clean"){
        auto *v=q.mutable_file_operation_clean_recheck();v->set_tree_id(state.tree_id());v->set_session_id(state.session_id());v->set_snapshot(fileOperationOriginal_.snapshot());queue({Kind::FileOperationCleanRecheck,std::move(q)});
    }
}
void MainWindow::showFileOperationBackup(const gitdock::v1::FileOperationBackup &backup){
    using namespace gitdock::v1;
    if(!backup.verified()||backup.backup_id().size()!=64||backup.sha256().size()!=64||
        backup.session_id()!=fileOperationState_.session_id()||backup.snapshot()!=fileOperationState_.snapshot())return;
    QMessageBox confirm(QMessageBox::Warning,tr("备份读回 · 独立确认"),
       tr("合成备份文件数：%1\n摘要：%2\n%3\n取消会保留临时备份和私有现场。").arg(backup.files()).arg(qs(backup.sha256()),
          fileOperationState_.missing_deletion()?tr("来源缺失：确认仅删除合成工作区的 new.txt，保留索引。"):tr("确认仅在生成的合成仓库执行预检操作。")),
       QMessageBox::Yes|QMessageBox::Cancel,this);confirm.setTextFormat(Qt::PlainText);confirm.setObjectName("fileOperationBackupConfirm");confirm.setDefaultButton(QMessageBox::Cancel);
    if(confirm.exec()!=QMessageBox::Yes||!hasRepo_||active_||repo_.tree_id()!=backup.tree_id())return;
    Request q;auto *v=q.mutable_file_operation_execute();v->set_tree_id(backup.tree_id());v->set_session_id(backup.session_id());v->set_snapshot(backup.snapshot());v->set_backup_id(backup.backup_id());v->set_confirm_missing_deletion(fileOperationState_.missing_deletion());
    queue({Kind::FileOperationExecute,std::move(q)});
}
void MainWindow::showFileOperationCleanRecheck(const gitdock::v1::FileOperationCleanRecheck &result){
    QDialog dialog(this);dialog.setWindowTitle(tr("清理候选重新核对（未删除）"));dialog.resize(720,400);auto *l=column(&dialog);
    auto *status=label(result.unchanged()?tr("当前合成清理候选未变化；本轮未删除。"):tr("候选或私有现场发生变化；旧确认已失效，没有删除。"));
    status->setObjectName("fileOperationCleanStatus");l->addWidget(status);
    QStringList items,added,removed;for(const auto &v:result.candidates())items<<qs(v);for(const auto &v:result.added())added<<qs(v);for(const auto &v:result.removed())removed<<qs(v);
    l->addWidget(label(tr("实际候选：%1\n新增：%2\n减少：%3").arg(items.join(", "),added.join(", "),removed.join(", ")),"fileOperationCleanChanges"));
    auto *close=button(tr("取消/关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
}
void MainWindow::queryCommitIgnore(){
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();QDialog dialog(this);dialog.setWindowTitle(tr("忽略规则检查"));auto *l=column(&dialog);
    auto *live=new QCheckBox(tr("当前实际工作树和索引（仅本仓库规则）"),&dialog);live->setObjectName("liveIgnoreScope");live->setChecked(repo_.head_oid().empty());l->addWidget(live);
    auto *oid=new QLineEdit(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_);oid->setObjectName("commitIgnoreOid");l->addWidget(label(tr("固定提交完整对象 ID")));l->addWidget(oid);
    auto *path=new QLineEdit;path->setObjectName("commitIgnorePath");path->setPlaceholderText("src/generated.tmp");l->addWidget(label(tr("安全相对路径")));l->addWidget(path);
    auto *scope=label(tr("实际 Git 评估该提交中的祖先 .gitignore；不含当前未提交规则、用户/全局或 info/exclude。已跟踪、忽略、否定匹配和无匹配独立显示。"));scope->setWordWrap(true);l->addWidget(scope);
    auto *ignoreIndex=new QCheckBox(tr("忽略索引状态（同时显示路径实际跟踪状态）"),&dialog);ignoreIndex->setObjectName("liveIgnoreIndex");l->addWidget(ignoreIndex);
    auto refresh=[&]{oid->setEnabled(!live->isChecked());ignoreIndex->setEnabled(live->isChecked());scope->setText(live->isChecked()?tr("读取实际当前祖先 .gitignore（含未暂存规则）和 .git/info/exclude，独立复制索引和规则。明确排除用户/系统和外部全局文件；不读取所选工作文件内容，不更改来源。"):tr("实际 Git 评估该提交中的祖先 .gitignore；不含当前未提交规则、用户/全局或 info/exclude。已跟踪、忽略、否定匹配和无匹配独立显示。"));};
    connect(live,&QCheckBox::toggled,&dialog,[&]{refresh();});refresh();
    auto *run=button(tr("检查规则"));run->setObjectName("commitIgnoreRun");l->addWidget(run);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree)return;
    if((!live->isChecked()&&!fullStorageOid(oid->text(),repo_.object_format()=="sha256"?64:40))||path->text().trimmed().isEmpty()){setStatus(tr("请选择完整提交和相对路径"));return;}
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;if(live->isChecked()){auto *v=q.mutable_live_ignore();v->set_tree_id(tree);v->set_path(utf8(path->text()));v->set_explicitly_local_rules_only(true);v->set_ignore_index(ignoreIndex->isChecked());queue({Kind::LiveIgnore,std::move(q)});return;}auto *v=q.mutable_commit_ignore();v->set_tree_id(tree);v->set_oid(utf8(oid->text()));v->set_path(utf8(path->text()));queue({Kind::CommitIgnore,std::move(q)});
}
void MainWindow::showCommitIgnore(const gitdock::v1::CommitIgnore &result){
    QDialog dialog(this);dialog.setWindowTitle(tr("提交忽略规则 · 实际匹配"));dialog.resize(740,360);auto *l=column(&dialog);
    const auto state=result.tracked()?tr("该提交已跟踪；忽略规则不改变跟踪状态"):result.ignored()?tr("被忽略"):result.matched_rule()?tr("规则匹配但路径未被忽略"):tr("没有匹配规则");
    auto *status=label(tr("%1\n%2\n提交：%3").arg(qs(result.path()),state,qs(result.oid())));status->setObjectName("commitIgnoreStatus");l->addWidget(status);
    if(result.matched_rule())l->addWidget(label(tr("固定提交规则：%1 第 %2 行\n模式：%3").arg(qs(result.rule_file())).arg(result.rule_line()).arg(qs(result.pattern())),"commitIgnoreRule"));
    l->addWidget(label(tr("仅固定提交内规则；没有读取实时工作区或本机额外忽略配置。")));
    auto *again=button(tr("重新选择"));l->addWidget(again);connect(again,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&repo_.tree_id()==result.tree_id())queryCommitIgnore();
}


void MainWindow::showLiveIgnore(const gitdock::v1::LiveIgnoreResult &result){
    QDialog dialog(this);dialog.setWindowTitle(tr("当前工作树 · 本地忽略规则"));dialog.resize(800,490);auto *l=column(&dialog);const auto &q=result.selection();
    const auto state=result.tracked()&&!q.ignore_index()?tr("已跟踪；忽略规则不改变跟踪状态"):result.ignored()?tr("被本地规则忽略"):result.matched_rule()?tr("规则有匹配但未被忽略"):tr("没有匹配的本地规则");
    auto *status=label(tr("%1\n%2\n%3\n实际跟踪：%4；不考虑索引的规则结果：%5").arg(qs(q.path()),state,result.unborn()?tr("未出生 HEAD"):qs(result.head_oid()),result.tracked()?tr("是"):tr("否"),result.ignored_by_rule()?tr("忽略"):tr("不忽略")),"title");
    status->setObjectName("liveIgnoreStatus");status->setTextFormat(Qt::PlainText);status->setWordWrap(true);l->addWidget(status);
    if(result.matched_rule()){
        auto *where=label(tr("生效规则：%1 · 第 %2 行").arg(qs(result.rule_file())).arg(result.rule_line()),"info");where->setTextFormat(Qt::PlainText);where->setObjectName("liveIgnoreRule");l->addWidget(where);
        auto *line=label(tr("实际命中行（脱敏）：%1").arg(qs(result.pattern())),"info");line->setTextFormat(Qt::PlainText);line->setWordWrap(true);line->setObjectName("liveIgnoreRuleLine");line->hide();l->addWidget(line);
        auto *locate=button(tr("定位到第 %1 行（本次查询命中）").arg(result.rule_line()));l->addWidget(locate);connect(locate,&QPushButton::clicked,&dialog,[line]{line->show();line->setFocus();});
        auto *raw=button(tr("展开原匹配字段（脱敏，不重新执行）"));l->addWidget(raw);auto *rawFields=label(tr("%1 : %2 : %3 : %4").arg(qs(result.rule_file())).arg(result.rule_line()).arg(qs(result.pattern()),qs(q.path())),"info");rawFields->setTextFormat(Qt::PlainText);rawFields->setWordWrap(true);rawFields->hide();l->addWidget(rawFields);connect(raw,&QPushButton::clicked,&dialog,[rawFields]{rawFields->setVisible(!rawFields->isVisible());});
    }
    l->addWidget(label(tr("实际工作树规则及 .git/info/exclude；用户、系统及外部全局规则明确排除。结果不是全局 Git 忽略配置结论。源索引/规则已复核，未修改来源。"),"info"));
    auto *again=button(tr("重新选择"));l->addWidget(again);connect(again,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&repo_.tree_id()==q.tree_id())queryCommitIgnore();
}
