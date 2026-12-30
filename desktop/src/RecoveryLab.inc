// GD202–209. Real selected repository observations are read-only; all
// staged edits, continue/skip/abort and backups here are generated fixtures.
void MainWindow::queryRecoveryLive(){
    if(!hasRepo_||active_||repo_.bare())return;
    recoveryAutoPending_=false;leavePreview();pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request q;q.mutable_recovery_live()->set_tree_id(repo_.tree_id());queue({Kind::RecoveryLive,std::move(q)});
}
void MainWindow::showRecoveryLive(const gitdock::v1::RecoveryLive &live){
    QDialog dialog(this);dialog.resize(720,390);dialog.setWindowTitle(tr("重新打开仓库 · 变基现场核对"));auto *l=column(&dialog);
    QString progress=live.active()?(live.progress_known()?tr("第 %1 / %2 步").arg(live.step()).arg(live.total()):tr("进度未知")):tr("当前未检测到变基");
    auto *status=label(tr("%1；%2 个未合并路径。\n当前提交：%3").arg(progress).arg(live.conflicts_size()).arg(live.current_known()?qs(live.current_oid()):tr("未知/不适用")));
    status->setObjectName("recoveryLiveStatus");l->addWidget(status);
    l->addWidget(label(tr("只读检测当前实际序列及私有索引副本。没有自动继续、重启或修改真实仓库。")));
    auto *view=button(tr("查看冲突"));view->setObjectName("recoveryLiveView");view->setEnabled(live.active());l->addWidget(view);
    connect(view,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *later=button(tr("稍后处理"));l->addWidget(later);connect(later,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=live.tree_id())return;
    QDialog detail(this);detail.resize(900,500);detail.setWindowTitle(tr("未完成的变基 · 只读阶段"));auto *d=column(&detail);
    d->addWidget(label(tr("原尖端：%1\n目标基底：%2\n当前进度：%3").arg(qs(live.original_oid()),qs(live.onto_oid()),progress)));
    auto *rows=new QTableWidget(live.conflicts_size(),4);rows->setObjectName("recoveryLiveRows");d->addWidget(rows);
    rows->setHorizontalHeaderLabels({tr("路径"),tr("基底 Stage 1"),tr("目标 Stage 2"),tr("重放 Stage 3")});rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->horizontalHeader()->setStretchLastSection(true);
    for(int i=0;i<live.conflicts_size();++i){
        const auto &f=live.conflicts(i);rows->setItem(i,0,new QTableWidgetItem(qs(f.display_path())));
        for(int j=1;j<=3;++j)rows->setItem(i,j,new QTableWidgetItem(tr("缺失")));
        for(const auto &s:f.stages())if(s.stage()>=1&&s.stage()<=3)rows->item(i,s.stage())->setText(qs(s.oid()));
    }
    d->addWidget(label(tr("关闭编辑器不会改变未解决路径数。真实现场仅支持重新核对，实际写入和文本/二进制识别未在此开放。")));
    auto *refresh=button(tr("重新核对实际现场"));d->addWidget(refresh);connect(refresh,&QPushButton::clicked,&detail,&QDialog::accept);
    auto *close=button(tr("返回仓库"));d->addWidget(close);connect(close,&QPushButton::clicked,&detail,&QDialog::reject);
    if(detail.exec()==QDialog::Accepted&&!active_&&hasRepo_&&repo_.tree_id()==live.tree_id())queryRecoveryLive();
}
void MainWindow::queryRecoveryLab(bool newLab){
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();
    bool start=newLab||recoveryLabSnapshot_.tree_id()!=tree||recoveryLabSnapshot_.session_id().empty();
    if(start){
        QMessageBox box(QMessageBox::Question,tr("创建私有变基恢复练习"),
            tr("仅在受保护临时目录创建固定合成仓库，真实 Git 产生文本与二进制冲突。不会复制、修改或推送当前仓库。新练习会丢弃上一轮临时练习及其备份；备份不跨核心会话保留。"),
            QMessageBox::Yes|QMessageBox::Cancel,this);box.setDefaultButton(QMessageBox::Cancel);
        if(box.exec()!=QMessageBox::Yes||!hasRepo_||active_||repo_.tree_id()!=tree)return;
    }
    leavePreview();pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request q;
    if(start){q.mutable_recovery_lab_start()->set_tree_id(tree);queue({Kind::RecoveryLabStart,std::move(q)});}
    else{auto *v=q.mutable_recovery_lab_query();v->set_tree_id(tree);v->set_session_id(recoveryLabSnapshot_.session_id());queue({Kind::RecoveryLabQuery,std::move(q)});}
}
void MainWindow::showRecoveryLab(const gitdock::v1::RecoveryLabState &state){
    using namespace gitdock::v1;
    QDialog dialog(this);dialog.setWindowTitle(tr("私有变基恢复 · 真实 Git 练习"));dialog.resize(930,570);auto *l=column(&dialog);
    auto *status=label(state.active()?tr("私有变基第 %1 / %2 步；%3 个未解决路径。").arg(state.step()).arg(state.total()).arg(state.conflicts_size()):
        state.aborted()?tr("私有变基已中止；原尖端读回。"):state.completed()?tr("私有变基已结束；新尖端读回。"):tr("终态未知；不可继续。"));
    status->setObjectName("recoveryLabStatus");l->addWidget(status);
    l->addWidget(label(tr("当前：%1\n原尖端：%2\n目标：%3\n当前重放：%4\n已验证临时备份记录：%5")
        .arg(qs(state.head()),qs(state.original()),qs(state.onto()),state.current_oid().empty()?tr("不适用"):qs(state.current_oid())).arg(state.backup_count())));
    auto *rows=new QTableWidget(state.conflicts_size(),3);rows->setObjectName("recoveryLabRows");l->addWidget(rows);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setSelectionBehavior(QAbstractItemView::SelectRows);rows->setSelectionMode(QAbstractItemView::SingleSelection);
    rows->setHorizontalHeaderLabels({tr("合成路径"),tr("类型"),tr("阶段")});rows->horizontalHeader()->setStretchLastSection(true);
    for(int i=0;i<state.conflicts_size();++i){
        const auto &f=state.conflicts(i);rows->setItem(i,0,new QTableWidgetItem(qs(f.display_path())));rows->setItem(i,1,new QTableWidgetItem(f.binary()?tr("二进制"):tr("文本")));
        rows->setItem(i,2,new QTableWidgetItem(QString::number(f.sides_size())));
    }
    if(rows->rowCount())rows->selectRow(0);
    QString action;int selected=-1;
    auto *resolve=button(tr("处理所选冲突"));resolve->setObjectName("recoveryLabResolve");resolve->setEnabled(state.active()&&rows->rowCount()>0);l->addWidget(resolve);
    connect(resolve,&QPushButton::clicked,&dialog,[&]{selected=rows->currentRow();if(selected>=0){action="resolve";dialog.accept();}});
    auto *cont=button(tr("继续私有变基"));cont->setObjectName("recoveryLabContinue");cont->setEnabled(state.active()&&state.conflicts_size()==0);l->addWidget(cont);
    connect(cont,&QPushButton::clicked,&dialog,[&]{action="continue";dialog.accept();});
    auto *risk=new QHBoxLayout;l->addLayout(risk);
    auto *skip=button(tr("先备份再跳过当前提交"));skip->setObjectName("recoveryLabSkip");skip->setEnabled(state.active());risk->addWidget(skip);
    connect(skip,&QPushButton::clicked,&dialog,[&]{action="skip";dialog.accept();});
    auto *abort=button(tr("先备份再中止私有变基"));abort->setObjectName("recoveryLabAbort");abort->setEnabled(state.active());risk->addWidget(abort);
    connect(abort,&QPushButton::clicked,&dialog,[&]{action="abort";dialog.accept();});
    auto *outcome=button(tr("核对私有终态与补丁差异"));outcome->setObjectName("recoveryLabOutcome");outcome->setEnabled(state.completed()||state.aborted());l->addWidget(outcome);
    connect(outcome,&QPushButton::clicked,&dialog,[&]{action="outcome";dialog.accept();});
    auto *bottom=new QHBoxLayout;l->addLayout(bottom);
    auto *refresh=button(tr("重新读取私有现场"));bottom->addWidget(refresh);connect(refresh,&QPushButton::clicked,&dialog,[&]{action="refresh";dialog.accept();});
    auto *again=button(tr("新建私有练习"));again->setObjectName("recoveryLabNew");again->setEnabled(!state.active());bottom->addWidget(again);connect(again,&QPushButton::clicked,&dialog,[&]{action="new";dialog.accept();});
    auto *close=button(tr("返回（保留私有现场）"));close->setObjectName("recoveryLabClose");bottom->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    l->addWidget(label(tr("本页只操作生成的合成仓库；关闭不等于中止。任何临时备份不属于真实项目且不跨核心进程保留。")));
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=state.tree_id()||recoveryLabSnapshot_.session_id()!=state.session_id())return;
    if(action=="resolve"&&selected>=0&&selected<state.conflicts_size()){resolveRecoveryLab(state,state.conflicts(selected));return;}
    if(action=="refresh"||action=="new"){queryRecoveryLab(action=="new");return;}
    Request q;
    if(action=="continue"){
        auto *v=q.mutable_recovery_lab_action();v->set_tree_id(state.tree_id());v->set_session_id(state.session_id());v->set_snapshot(state.snapshot());v->set_operation(RECOVERY_LAB_OPERATION_CONTINUE);
        queue({Kind::RecoveryLabAction,std::move(q)});
    }else if(action=="skip"||action=="abort"){
        QMessageBox first(QMessageBox::Question,tr("私有练习独立备份"),action=="skip"?tr("将备份当前合成文件与索引状态；跳过仅在备份读回后另行确认。"):
            tr("将备份当前合成文件与索引状态；中止仅在备份读回后另行确认。"),QMessageBox::Yes|QMessageBox::Cancel,this);first.setDefaultButton(QMessageBox::Cancel);
        if(first.exec()!=QMessageBox::Yes||!hasRepo_||active_||repo_.tree_id()!=state.tree_id())return;
        recoveryPendingOp_=action=="skip"?RECOVERY_LAB_OPERATION_SKIP:RECOVERY_LAB_OPERATION_ABORT;
        auto *v=q.mutable_recovery_lab_backup();v->set_tree_id(state.tree_id());v->set_session_id(state.session_id());v->set_snapshot(state.snapshot());queue({Kind::RecoveryLabBackup,std::move(q)});
    }else if(action=="outcome"){
        auto *v=q.mutable_recovery_lab_outcome();v->set_tree_id(state.tree_id());v->set_session_id(state.session_id());v->set_snapshot(state.snapshot());queue({Kind::RecoveryLabOutcome,std::move(q)});
    }
}
void MainWindow::resolveRecoveryLab(const gitdock::v1::RecoveryLabState &state,const gitdock::v1::RecoveryLabConflict &conflict){
    using namespace gitdock::v1;
    QDialog dialog(this);dialog.resize(1000,580);dialog.setWindowTitle(conflict.binary()?tr("私有二进制冲突 · 完整版本"):tr("私有三方文本冲突"));auto *l=column(&dialog);
    l->addWidget(label(qs(conflict.display_path()),"section"));auto *sideRow=new QHBoxLayout;l->addLayout(sideRow);
    QByteArray target,replay;bool targetPresent=false,replayPresent=false;
    for(const auto &side:conflict.sides()){
        auto *box=new QWidget;auto *col=column(box);sideRow->addWidget(box);
        col->addWidget(label(side.stage()==1?tr("Stage 1 原共同基底"):side.stage()==2?tr("Stage 2 目标"):tr("Stage 3 正在重放")));
        col->addWidget(label(tr("%1 字节 · %2").arg(side.size()).arg(qs(side.sha256()))));
        if(!conflict.binary()){
            auto *text=new QTextEdit;text->setReadOnly(true);text->setPlainText(qs(side.text()));col->addWidget(text);
            if(side.stage()==2)target=QByteArray(side.text().data(),qsizetype(side.text().size()));
            if(side.stage()==3)replay=QByteArray(side.text().data(),qsizetype(side.text().size()));
        }
        if(side.stage()==2)targetPresent=true;if(side.stage()==3)replayPresent=true;
    }
    auto *choice=new QComboBox;choice->setObjectName("recoveryLabChoice");l->addWidget(choice);
    if(targetPresent)choice->addItem(tr("采用目标完整版本"),int(RECOVERY_LAB_CHOICE_BASE));
    if(replayPresent)choice->addItem(tr("采用正在重放的完整版本"),int(RECOVERY_LAB_CHOICE_REPLAY));
    QTextEdit *manual=nullptr;
    if(!conflict.binary()){
        choice->addItem(tr("手工编辑合成文本"),int(RECOVERY_LAB_CHOICE_MANUAL_TEXT));
        manual=new QTextEdit;manual->setObjectName("recoveryLabManual");manual->setPlainText(QString::fromUtf8(replay));manual->setEnabled(false);l->addWidget(manual);
        connect(choice,&QComboBox::currentIndexChanged,&dialog,[&](int){manual->setEnabled(choice->currentData().toInt()==RECOVERY_LAB_CHOICE_MANUAL_TEXT);});
        l->addWidget(label(tr("只接受无冲突标记的有效 UTF-8；最多 4096 字节。")));
    }else l->addWidget(label(tr("仅比较整个合成文件的实际字节长度和摘要；不根据预览重建文件。")));
    auto *run=button(tr("仅暂存此合成路径"));run->setObjectName("recoveryLabStage");run->setEnabled(choice->count()>0);l->addWidget(run);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=state.tree_id())return;
    const auto selected=static_cast<RecoveryLabChoice>(choice->currentData().toInt());QByteArray bytes;
    if(selected==RECOVERY_LAB_CHOICE_MANUAL_TEXT&&manual)bytes=manual->toPlainText().toUtf8();
    Request q;auto *v=q.mutable_recovery_lab_resolve();v->set_tree_id(state.tree_id());v->set_session_id(state.session_id());v->set_snapshot(state.snapshot());v->set_file(conflict.file());v->set_choice(selected);v->set_manual_text(bytes.constData(),size_t(bytes.size()));
    queue({Kind::RecoveryLabResolve,std::move(q)});
}
void MainWindow::showRecoveryLabBackup(const gitdock::v1::RecoveryLabBackupResult &backup){
    using namespace gitdock::v1;
    const auto op=recoveryPendingOp_;recoveryPendingOp_=RECOVERY_LAB_OPERATION_UNSPECIFIED;
    if(!backup.verified()||backup.backup_id().size()!=64||backup.sha256().size()!=64||
        (op!=RECOVERY_LAB_OPERATION_SKIP&&op!=RECOVERY_LAB_OPERATION_ABORT)||backup.session_id()!=recoveryLabSnapshot_.session_id()||backup.snapshot()!=recoveryLabSnapshot_.snapshot())return;
    QMessageBox confirm(QMessageBox::Warning,tr("已验证临时备份 · 另行确认"),
        tr("备份文件数：%1\n校验摘要：%2\n%3\n取消保留当前实际现场和临时备份。")
          .arg(backup.files()).arg(qs(backup.sha256()),op==RECOVERY_LAB_OPERATION_SKIP?tr("仅跳过当前私有重放项；之后读取实际下一步。"):tr("仅中止生成的私有变基；之后核对原尖端。")),
        QMessageBox::Yes|QMessageBox::Cancel,this);
    confirm.setObjectName("recoveryLabBackupConfirm");confirm.setTextFormat(Qt::PlainText);confirm.setDefaultButton(QMessageBox::Cancel);
    if(confirm.exec()!=QMessageBox::Yes||!hasRepo_||active_||repo_.tree_id()!=backup.tree_id())return;
    Request q;auto *v=q.mutable_recovery_lab_action();v->set_tree_id(backup.tree_id());v->set_session_id(backup.session_id());v->set_snapshot(backup.snapshot());v->set_operation(op);v->set_backup_id(backup.backup_id());
    queue({Kind::RecoveryLabAction,std::move(q)});
}
void MainWindow::showRecoveryLabOutcome(const gitdock::v1::RecoveryLabOutcome &outcome){
    QDialog dialog(this);dialog.resize(920,500);dialog.setWindowTitle(tr("私有变基 · 终态核对"));auto *l=column(&dialog);
    auto *status=label(tr("旧尖端：%1\n实际尖端：%2\n%3；已验证临时备份记录：%4")
      .arg(qs(outcome.original()),qs(outcome.new_tip()),outcome.aborted()?tr("中止读回"):outcome.completed()?tr("完成读回"):tr("未知")).arg(outcome.backup_count()));
    status->setObjectName("recoveryLabOutcomeStatus");l->addWidget(status);
    auto *diff=new QTextEdit;diff->setObjectName("recoveryLabRangeDiff");diff->setReadOnly(true);diff->setPlainText(outcome.comparison_available()?qs(outcome.range_diff()):tr("本轮无法进行有效范围比较；只显示已确定尖端。"));l->addWidget(diff);
    l->addWidget(label(tr("真实项目和远程均未改变。以上是固定合成仓库的 Git 回读。")));
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
}
