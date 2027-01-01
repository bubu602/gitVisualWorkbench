// GD202–209. Real selected repository observations are read-only; all
// staged edits, continue/skip/abort and backups here are generated fixtures.
void MainWindow::queryRecoveryLive(){
    if(!hasRepo_||active_||repo_.bare())return;
    retireRecoveryConflictRead();recoveryAutoPending_=false;const bool fromRecovery=pages_->currentWidget()==recoveryPage_;leavePreview();
    // An automatic check started on the interrupted-operation landing page
    // must not silently navigate away from that explicit read-only context.
    if(!fromRecovery)pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request q;q.mutable_recovery_live()->set_tree_id(repo_.tree_id());Job job{Kind::RecoveryLive,std::move(q)};
    job.recoveryReadPresentation=RecoveryReadPresentation{pages_->currentWidget(),recoveryNavigation_,repo_.repo_id(),repo_.tree_id(),repo_.head_oid()};
    queue(std::move(job));
}
bool MainWindow::recoveryReadPresentationCurrent(const Job &owner,bool requireGeneration) const{
    const auto &scope=owner.recoveryReadPresentation;
    return owner.kind==Kind::RecoveryLive&&owner.request.has_recovery_live()&&scope&&scope->page&&hasRepo_&&!pending_&&
        scope->page==pages_->currentWidget()&&(scope->page==historyPage_||scope->page==recoveryPage_)&&
        scope->navigation==recoveryNavigation_&&scope->repository==repo_.repo_id()&&scope->tree==repo_.tree_id()&&
        scope->head==repo_.head_oid()&&owner.request.recovery_live().tree_id()==scope->tree&&
        (!requireGeneration||owner.request.generation()==generation_);
}
void MainWindow::showRecoveryLive(const gitdock::v1::RecoveryLive &live,const Job &owner){
    if(active_||!recoveryReadPresentationCurrent(owner)||live.tree_id()!=repo_.tree_id())return;
    QDialog dialog(this);dialog.resize(720,390);dialog.setWindowTitle(tr("重新打开仓库 · 变基现场核对"));auto *l=column(&dialog);
    QString progress=live.active()?(live.progress_known()?tr("第 %1 / %2 步").arg(live.step()).arg(live.total()):tr("进度未知")):tr("当前未检测到变基");
    auto *status=label(tr("%1；%2 个未合并路径。\n当前提交：%3").arg(progress).arg(live.conflicts_size()).arg(live.current_known()?qs(live.current_oid()):tr("未知/不适用")));
    status->setObjectName("recoveryLiveStatus");l->addWidget(status);
    l->addWidget(label(tr("只读检测当前实际序列及私有索引副本。没有自动继续、重启或修改真实仓库。")));
    auto *view=button(tr("查看冲突"));view->setObjectName("recoveryLiveView");view->setEnabled(live.active());l->addWidget(view);
    connect(view,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *later=button(tr("稍后处理"));later->setObjectName("recoveryLiveLater");l->addWidget(later);connect(later,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||active_||!recoveryReadPresentationCurrent(owner)||repo_.tree_id()!=live.tree_id())return;
    auto detailOwner=std::make_unique<QDialog>(this);auto *detail=detailOwner.get();detail->resize(900,500);detail->setWindowTitle(tr("未完成的变基 · 只读阶段"));auto *d=column(detail);
    d->addWidget(label(tr("原尖端：%1\n目标基底：%2\n当前进度：%3").arg(qs(live.original_oid()),qs(live.onto_oid()),progress)));
    auto *rows=new QTableWidget(live.conflicts_size(),4);rows->setObjectName("recoveryLiveRows");d->addWidget(rows);
    rows->setHorizontalHeaderLabels({tr("路径"),tr("Stage 1"),tr("Stage 2"),tr("Stage 3")});rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->horizontalHeader()->setStretchLastSection(true);
    const auto oidLength=repo_.object_format()=="sha256"?64u:40u;
    for(int i=0;i<live.conflicts_size();++i){
        const auto &f=live.conflicts(i);auto *path=new QTableWidgetItem(qs(f.display_path()));path->setToolTip(path->text());rows->setItem(i,0,path);
        for(int j=1;j<=3;++j)rows->setItem(i,j,new QTableWidgetItem(tr("缺失")));
        for(const auto &s:f.stages())if(s.stage()>=1&&s.stage()<=3){
            auto *cell=rows->item(i,s.stage());cell->setText(qs(s.oid()));
            // Only a well-formed actual stage OID is exposed through the
            // exact-value clipboard affordance. Never use a display path or
            // arbitrary payload as a copyable object identifier.
            if(s.oid().size()==oidLength&&s.oid().find_first_not_of("0123456789abcdef")==std::string::npos){cell->setToolTip(cell->text());cell->setData(Qt::UserRole,cell->text());}
        }
    }
    d->addWidget(label(tr("关闭编辑器不会改变未解决路径数。可复核所选真实冲突的整份版本，在独立私有索引预演；不暂存真实文件。")));
    int action=0;QByteArray path;
    auto *whole=button(tr("复核所选冲突整份版本"));whole->setObjectName("recoveryLiveWhole");whole->setEnabled(false);
    auto *rowActions=new QHBoxLayout;d->addLayout(rowActions);rowActions->addWidget(whole,1);
    auto *copy=button(tr("复制所选完整标识"));copy->setObjectName("recoveryLiveCopyOid");copy->setEnabled(false);copy->setToolTip(tr("选择实际阶段对象单元格，只复制完整对象标识。"));rowActions->addWidget(copy);
    auto refreshCopy=[&]{const auto *cell=rows->currentItem();copy->setEnabled(!active_&&recoveryReadPresentationCurrent(owner)&&cell&&!cell->data(Qt::UserRole).toString().isEmpty());};
    connect(rows,&QTableWidget::currentCellChanged,detail,[&](int,int,int,int){refreshCopy();});
    connect(copy,&QPushButton::clicked,detail,[&]{const auto *cell=rows->currentItem();if(copy->isEnabled()&&cell&&!active_&&recoveryReadPresentationCurrent(owner))QApplication::clipboard()->setText(cell->data(Qt::UserRole).toString());});
    auto *text=button(tr("复核实际文本冲突"));text->setObjectName("recoveryLiveText");text->setEnabled(false);d->addWidget(text);
    rows->setSelectionBehavior(QAbstractItemView::SelectRows);rows->setSelectionMode(QAbstractItemView::SingleSelection);
    connect(rows,&QTableWidget::currentCellChanged,detail,[&](int row,int,int,int){const bool selected=row>=0&&row<live.conflicts_size()&&live.index_snapshot_id().size()==64&&!live.conflicts(row).path_key().empty();whole->setEnabled(selected);text->setEnabled(selected);});
    connect(whole,&QPushButton::clicked,detail,[&]{const int i=rows->currentRow();if(!whole->isEnabled()||i<0||i>=live.conflicts_size())return;const auto &key=live.conflicts(i).path_key();path=QByteArray(key.data(),qsizetype(key.size()));action=2;detail->accept();});
    connect(text,&QPushButton::clicked,detail,[&]{const int i=rows->currentRow();if(!text->isEnabled()||i<0||i>=live.conflicts_size())return;const auto &key=live.conflicts(i).path_key();path=QByteArray(key.data(),qsizetype(key.size()));action=3;detail->accept();});
    auto *staged=button(tr("继续前核对全部暂存路径（只读）"));staged->setObjectName("ordinaryRebaseStagedContinue");d->addWidget(staged);
    staged->setEnabled(live.backend()=="merge"&&live.progress_known()&&live.current_known()&&live.conflicts_size()==0&&live.index_snapshot_id().size()==64);
    connect(staged,&QPushButton::clicked,detail,[&]{if(staged->isEnabled()){action=6;detail->accept();}});
    auto *cont=button(tr("复核私有继续（只用暂存结果）"));cont->setObjectName("ordinaryRebaseContinue");d->addWidget(cont);
    auto *skip=button(tr("复核私有跳过（源现场保留）"));skip->setObjectName("ordinaryRebaseSkip");d->addWidget(skip);
    const bool finalPick=live.backend()=="merge"&&live.progress_known()&&live.step()==1&&live.total()==1&&live.current_known();
    cont->setEnabled(finalPick&&live.conflicts_size()==0);skip->setEnabled(finalPick&&live.conflicts_size()>0);
    connect(cont,&QPushButton::clicked,detail,[&]{action=4;detail->accept();});connect(skip,&QPushButton::clicked,detail,[&]{action=5;detail->accept();});
    auto *refresh=button(tr("重新核对实际现场"));d->addWidget(refresh);connect(refresh,&QPushButton::clicked,detail,[&]{action=1;detail->accept();});
    auto *close=button(tr("返回仓库"));close->setObjectName("recoveryLiveClose");d->addWidget(close);connect(close,&QPushButton::clicked,detail,&QDialog::reject);
    if(detail->exec()==QDialog::Accepted&&!active_&&recoveryReadPresentationCurrent(owner)&&repo_.tree_id()==live.tree_id()){
        if(action==1)queryRecoveryLive();
        else if(action==6){gitdock::v1::Request req;auto *q=req.mutable_rebase_staged_continue();q->set_tree_id(live.tree_id());q->set_index_snapshot_id(live.index_snapshot_id());q->set_expected_head_oid(repo_.head_oid());q->set_expected_current_oid(live.current_oid());q->set_expected_original_oid(live.original_oid());q->set_expected_onto_oid(live.onto_oid());q->set_expected_step(live.step());q->set_expected_total(live.total());q->set_explicitly_review_staged(true);queue({Kind::RebaseStagedContinue,std::move(req)});}
        else if(action==4||action==5){gitdock::v1::Request req;auto *v=req.mutable_ordinary_rebase_action();v->set_tree_id(live.tree_id());v->set_expected_current_oid(live.current_oid());v->set_expected_original_oid(live.original_oid());v->set_expected_onto_oid(live.onto_oid());v->set_operation(action==4?"continue":"skip");v->set_confirm_private_review(true);queue({Kind::OrdinaryRebaseAction,std::move(req)});}
        else if((action==2||action==3)&&!path.isEmpty()){
            // Retain the exact actual table, not a rebuilt copy. All old modal
            // callbacks captured stack state; disconnect before modeless ownership.
            for(QObject *sender:{static_cast<QObject*>(rows),static_cast<QObject*>(copy),static_cast<QObject*>(whole),static_cast<QObject*>(text),static_cast<QObject*>(staged),static_cast<QObject*>(cont),static_cast<QObject*>(skip),static_cast<QObject*>(refresh),static_cast<QObject*>(close)})
                QObject::disconnect(sender,nullptr,detail,nullptr);
            copy->setEnabled(false);staged->setEnabled(false);cont->setEnabled(false);skip->setEnabled(false);refresh->setEnabled(false);
            retainRecoveryConflictRead(detailOwner.release(),live,owner,action==3);
        }
    }
}

// GD203-C: the conflict inventory is retained modeless only after an explicit
// selected-path read. Selection, request identity and native task audit are
// independent: retiring the presentation never rewrites the native audit.
bool MainWindow::recoveryConflictSelectionCurrent(const RecoveryConflictPresentation &s) const{
    if(!recoveryConflictSelection_||!s.dialog||!s.page||!hasRepo_)return false;
    const auto &now=*recoveryConflictSelection_;
    return now.dialog==s.dialog&&now.selection==s.selection&&now.path==s.path&&now.snapshot==s.snapshot&&
        now.repository==s.repository&&now.tree==s.tree&&now.head==s.head&&now.root==s.root&&now.navigation==s.navigation&&now.page==s.page&&
        s.navigation==recoveryNavigation_&&s.page==pages_->currentWidget()&&(s.page==historyPage_||s.page==recoveryPage_)&&
        s.repository==repo_.repo_id()&&s.tree==repo_.tree_id()&&s.head==repo_.head_oid()&&s.root==repo_.root()&&
        s.snapshot.size()==64&&!s.path.empty();
}
bool MainWindow::recoveryConflictViewOwns(const Job &job,bool requireGeneration) const{
    using namespace gitdock::v1;const auto &s=job.recoveryConflictPresentation;
    if(!s||!recoveryConflictSelectionCurrent(*s)||(requireGeneration&&job.request.generation()!=generation_))return false;
    if(job.kind==Kind::TextConflict&&job.request.has_text_conflict()){
        const auto &q=job.request.text_conflict();return q.tree_id()==s->tree&&q.snapshot_id()==s->snapshot&&q.path_key()==s->path&&
            q.choice()==TEXT_CONFLICT_OBSERVE&&q.explicitly_read_selected()&&q.expected_binding().empty()&&q.draft().empty();
    }
    if(job.kind==Kind::BinaryConflict&&job.request.has_binary_conflict()){
        const auto &q=job.request.binary_conflict();return q.tree_id()==s->tree&&q.snapshot_id()==s->snapshot&&q.path_key()==s->path&&
            q.choice()==BINARY_CONFLICT_OBSERVE&&q.explicit_review()&&q.expected_binding().empty();
    }
    return false;
}
void MainWindow::retireRecoveryConflictReadStatus(QDialog *dialog){
    if(!dialog)return;
    bool owned=false;
    if(pending_&&pending_->recoveryConflictPresentation&&pending_->recoveryConflictPresentation->dialog==dialog){
        owned=pending_->recoveryConflictPresentation->statusEpoch==recoveryConflictStatusEpoch_&&
            status_->text()==tr("新冲突路径已明确选择；等待原只读核验结束，不应用原结果。");
        pending_.reset();
    }
    if(!owned&&active_&&active_->recoveryConflictPresentation&&active_->recoveryConflictPresentation->dialog==dialog){
        owned=active_->recoveryConflictPresentation->statusEpoch==recoveryConflictStatusEpoch_&&
            (status_->text()==tr("正在只读核对所选冲突路径…")||status_->text()==tr("取消已请求，等待核心确认…")||
             status_->text()==tr("核心已受理取消；等待查询进程退出…"));
    }
    if(owned)setStatus(tr("当前冲突读取选择已退役；旧结果不会应用，请明确复核当前选择。"));
}
void MainWindow::retireRecoveryConflictRead(bool close){
    if(!recoveryConflictSelection_)return;
    auto dialog=recoveryConflictSelection_->dialog;
    retireRecoveryConflictReadStatus(dialog.data());
    recoveryConflictSelection_.reset();++recoveryConflictEpoch_;
    if(close&&dialog)dialog->reject();
}
void MainWindow::refreshRecoveryConflictReadControls(){
    if(!recoveryConflictSelection_||!recoveryConflictSelection_->dialog)return;
    const auto &s=*recoveryConflictSelection_;auto *dialog=s.dialog.data();
    const bool compatibleActive=!active_||(active_->recoveryConflictPresentation&&active_->recoveryConflictPresentation->dialog==s.dialog&&
        active_->recoveryConflictPresentation->selection!=s.selection);
    const bool enabled=recoveryConflictSelectionCurrent(s)&&compatibleActive&&!pending_;
    for(auto *b:{dialog->findChild<QPushButton*>("recoveryLiveWhole"),dialog->findChild<QPushButton*>("recoveryLiveText")})if(b)b->setEnabled(enabled);
}
void MainWindow::requestRecoveryConflictRead(bool text){
    if(!recoveryConflictSelection_||!recoveryConflictSelectionCurrent(*recoveryConflictSelection_)||pending_)return;
    const auto &s=*recoveryConflictSelection_;
    if(active_&&(!active_->recoveryConflictPresentation||active_->recoveryConflictPresentation->dialog!=s.dialog||
        active_->recoveryConflictPresentation->selection==s.selection))return;
    gitdock::v1::Request req;
    if(text){auto *q=req.mutable_text_conflict();q->set_tree_id(s.tree);q->set_snapshot_id(s.snapshot);q->set_path_key(s.path);q->set_explicitly_read_selected(true);}
    else{auto *q=req.mutable_binary_conflict();q->set_tree_id(s.tree);q->set_snapshot_id(s.snapshot);q->set_path_key(s.path);q->set_explicit_review(true);}
    Job job{text?Kind::TextConflict:Kind::BinaryConflict,std::move(req)};job.recoveryConflictPresentation=s;
    if(auto *label=s.dialog->findChild<QLabel*>("recoveryConflictReadStatus"))
        label->setText(active_?tr("已明确选择新路径；等待原读取退出，不应用原结果。"):tr("正在读取所选路径；真实索引和工作树不会被修改。"));
    queue(std::move(job));refreshRecoveryConflictReadControls();
}
void MainWindow::retainRecoveryConflictRead(QDialog *detail,const gitdock::v1::RecoveryLive &live,const Job &owner,bool text){
    using namespace gitdock::v1;
    auto *rows=detail->findChild<QTableWidget*>("recoveryLiveRows");auto *whole=detail->findChild<QPushButton*>("recoveryLiveWhole");
    auto *readText=detail->findChild<QPushButton*>("recoveryLiveText");auto *close=detail->findChild<QPushButton*>("recoveryLiveClose");
    if(!rows||!whole||!readText||!close||!recoveryReadPresentationCurrent(owner)||live.tree_id()!=repo_.tree_id()||live.index_snapshot_id().size()!=64){delete detail;return;}
    retireRecoveryConflictRead();const auto &parent=*owner.recoveryReadPresentation;
    auto selectedPath=[live](int row)->std::string{
        if(row<0||row>=live.conflicts_size())return {};const auto &path=live.conflicts(row).path_key();if(path.empty())return {};
        int count=0;for(const auto &entry:live.conflicts())if(entry.path_key()==path)++count;return count==1?path:std::string{};
    };
    const auto path=selectedPath(rows->currentRow());if(path.empty()){delete detail;return;}
    detail->setObjectName("recoveryConflictRetained");detail->setAttribute(Qt::WA_DeleteOnClose);detail->setWindowModality(Qt::NonModal);detail->setModal(false);
    recoveryConflictSelection_=RecoveryConflictPresentation{detail,parent.page,parent.navigation,++recoveryConflictEpoch_,0,0,0,parent.repository,parent.tree,parent.head,repo_.root(),live.index_snapshot_id(),path};
    auto *status=label(tr("选择路径后必须明确复核；原查询的任务记录保留。"));status->setObjectName("recoveryConflictReadStatus");status->setTextFormat(Qt::PlainText);detail->layout()->addWidget(status);
    connect(detail,&QDialog::finished,this,[this,detail](int){if(recoveryConflictSelection_&&recoveryConflictSelection_->dialog==detail)retireRecoveryConflictRead(false);});
    connect(rows,&QTableWidget::currentCellChanged,detail,[this,detail,selectedPath,status](int row,int,int,int){
        if(!recoveryConflictSelection_||recoveryConflictSelection_->dialog!=detail)return;
        auto &s=*recoveryConflictSelection_;const auto next=selectedPath(row);
        if(next!=s.path){retireRecoveryConflictReadStatus(detail);
            s.path=next;s.selection=++recoveryConflictEpoch_;
            status->setText(tr("已更换所选路径，原读取结果不会应用。请明确复核当前选择。"));}
        refreshRecoveryConflictReadControls();
    });
    connect(whole,&QPushButton::clicked,detail,[this,whole]{if(whole->isEnabled())requestRecoveryConflictRead(false);});
    connect(readText,&QPushButton::clicked,detail,[this,readText]{if(readText->isEnabled())requestRecoveryConflictRead(true);});
    connect(close,&QPushButton::clicked,detail,&QDialog::reject);
    detail->show();requestRecoveryConflictRead(text);
}
void MainWindow::completeRecoveryConflictRead(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!job.recoveryConflictPresentation)return;
    const bool selected=current&&recoveryConflictViewOwns(job)&&job.recoveryConflictPresentation->statusEpoch==recoveryConflictStatusEpoch_&&!pending_;
    if(!selected){
        // Only neutralize the still-owned old query status, never the new
        // local selection or an unrelated page's newer status.
        const auto &s=*job.recoveryConflictPresentation;
        if(!pending_&&recoveryConflictSelection_&&recoveryConflictSelection_->dialog==s.dialog&&
            s.statusEpoch==recoveryConflictStatusEpoch_&&r.generation()==job.request.generation()&&
            ((r.has_failure()&&r.failure().code()>=gitdock::v1::INVALID_REQUEST&&r.failure().code()<=gitdock::v1::UNSUPPORTED&&!r.failure().message().empty())||(job.kind==Kind::TextConflict&&r.has_text_conflict()&&r.text_conflict().has_query()&&r.text_conflict().query().SerializeAsString()==job.request.text_conflict().SerializeAsString())||
             (job.kind==Kind::BinaryConflict&&r.has_binary_conflict()&&r.binary_conflict().has_query()&&r.binary_conflict().query().SerializeAsString()==job.request.binary_conflict().SerializeAsString())))
            setStatus(tr("原冲突读取已退出，旧结果未应用；请明确复核当前选择。"));
        refreshRecoveryConflictReadControls();return;
    }
    auto dialog=job.recoveryConflictPresentation->dialog;
    if(r.has_failure()){
        if(r.failure().code()<gitdock::v1::INVALID_REQUEST||r.failure().code()>gitdock::v1::UNSUPPORTED||r.failure().message().empty()){offline(tr("所选冲突失败响应无效，请重新打开仓库。"));return;}
        if(dialog)if(auto *status=dialog->findChild<QLabel*>("recoveryConflictReadStatus"))status->setText(qs(r.failure().message()));
        setStatus(qs(r.failure().message()));refreshRecoveryConflictReadControls();return;
    }
    const bool text=job.kind==Kind::TextConflict&&r.has_text_conflict()&&r.text_conflict().has_query()&&
        r.text_conflict().query().SerializeAsString()==job.request.text_conflict().SerializeAsString();
    const bool binary=job.kind==Kind::BinaryConflict&&r.has_binary_conflict()&&r.binary_conflict().has_query()&&
        r.binary_conflict().query().SerializeAsString()==job.request.binary_conflict().SerializeAsString();
    if(!text&&!binary){offline(tr("所选冲突响应与当前请求不一致，请重新打开仓库。"));return;}
    retireRecoveryConflictRead();setStatus(tr("当前所选冲突已只读核对"));
    if(text)showTextConflictPreview(r.text_conflict());else showBinaryConflictPreview(r.binary_conflict());
}

namespace {
// GD182-B: display only the native, same-path stage mapping. The stage
// choices and all existing candidate/write guards remain unchanged.
bool rebaseDirectionKnown(const gitdock::v1::BinaryConflictPreview &v,size_t len){
    const auto valid=[len](const std::string &oid){return oid.size()==len&&oid.find_first_not_of("0123456789abcdef")==std::string::npos&&oid.find_first_not_of('0')!=std::string::npos;};
    if(v.sequence()!="rebase"||!v.has_rebase_direction())return false;
    if(v.sides_size()!=3)return false;
    for(int i=0;i<3;++i){const auto &side=v.sides(i);if(side.stage()!=uint(i+1)||(side.mode()!=0100644&&side.mode()!=0100755)||!valid(side.oid()))return false;}
    const auto &d=v.rebase_direction();
    return d.base_head_oid()==v.head_oid()&&d.base_head_oid()!=d.replay_oid()&&valid(d.base_head_oid())&&valid(d.replay_oid())&&valid(d.onto_oid())&&valid(d.replay_parent_oid());
}
QString rebaseDirectionText(const gitdock::v1::BinaryConflictPreview &v,size_t len,bool full=false){
    if(v.sequence().find("rebase")==std::string::npos)return {};
    if(!rebaseDirectionKnown(v,len))return QObject::tr("变基两侧提交身份未知；保留原始 Stage 2 / 3，不猜测方向。");
    const auto &d=v.rebase_direction();
    const auto show=[full](const std::string &oid){return full?qs(oid):qs(oid).left(12);};
    return QObject::tr("基底 Stage 2（本步 HEAD）%1；重放 Stage 3（原提交）%2；变基起点 onto %3")
        .arg(show(d.base_head_oid()),show(d.replay_oid()),show(d.onto_oid()));
}
}
void MainWindow::showBinaryConflictPreview(const gitdock::v1::BinaryConflictPreview &v){
    using namespace gitdock::v1;const auto &q=v.query();const auto choice=q.choice();const size_t len=repo_.object_format()=="sha256"?64:40;
    const auto validOid=[len](const std::string &oid){return oid.size()==len&&oid.find_first_not_of("0123456789abcdef")==std::string::npos;};
    const auto bad=[&]{offline(tr("整份冲突复核响应不一致"));};
    if(!v.has_query()||q.tree_id()!=repo_.tree_id()||q.path_key().empty()||q.snapshot_id().size()!=64||!q.explicit_review()||
        v.head_oid()!=repo_.head_oid()||v.binding().size()!=32||v.sides_size()!=3||!v.source_index_head_rechecked()||v.execution_allowed()||
        v.before_conflicts()==0||v.before_conflicts()>512||v.after_conflicts()>v.before_conflicts()||
        (choice!=BINARY_CONFLICT_OBSERVE&&choice!=BINARY_CONFLICT_STAGE2&&choice!=BINARY_CONFLICT_STAGE3&&choice!=BINARY_CONFLICT_DELETE)){bad();return;}
    QDialog dlg(this);dlg.resize(1030,560);dlg.setWindowTitle(tr("整份二进制 / 冲突版本 · 私有复核"));
    auto *l=column(&dlg);auto *title=label(tr("文件：%1\n检测现场：%2；固定 HEAD：%3\n阶段 2 / 3 为原始 Git 来源；合并中我方 / 对方，变基中目标 / 重放。").arg(qs(v.display_path()),v.sequence().empty()?tr("未检测到序列"):qs(v.sequence()),qs(v.head_oid())));title->setTextFormat(Qt::PlainText);l->addWidget(title);
    const auto direction=rebaseDirectionText(v,len);
    if(!direction.isEmpty()){
        title->setObjectName("binaryConflictRebaseDirection");
        title->setText(tr("文件：%1\n检测现场：%2；固定 HEAD：%3\n%4").arg(qs(v.display_path()),qs(v.sequence()),qs(v.head_oid()),direction));
        title->setToolTip(rebaseDirectionText(v,len,true));title->setAccessibleName(title->toolTip());
    }
    auto *table=new QTableWidget(3,6);table->setObjectName("binaryConflictStages");table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setHorizontalHeaderLabels({tr("阶段"),tr("模式"),tr("对象"),tr("字节"),tr("原始摘要 SHA-256"),tr("状态")});table->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);table->horizontalHeader()->setSectionResizeMode(4,QHeaderView::Stretch);l->addWidget(table);
    auto verified=[](const BinaryConflictSide &s){return s.status()=="verified_binary"||s.status()=="verified_whole";};
    auto *pick=new QComboBox;pick->setObjectName("binaryConflictChoice");pick->addItem(tr("请选择整份版本"),0);
    auto *selectionRow=new QHBoxLayout;l->addLayout(selectionRow);selectionRow->addWidget(pick,1);
    auto *copy=button(tr("复制所选完整标识 / 摘要"));copy->setObjectName("binaryConflictCopyValue");copy->setEnabled(false);copy->setToolTip(tr("选择对象标识或已核验摘要单元格，不复制文件内容。"));selectionRow->addWidget(copy);
    table->setSelectionMode(QAbstractItemView::SingleSelection);
    auto refreshCopy=[&]{const auto *cell=table->currentItem();copy->setEnabled(cell&&!cell->data(Qt::UserRole).toString().isEmpty());};
    connect(table,&QTableWidget::currentCellChanged,&dlg,[&](int,int,int,int){refreshCopy();});
    connect(copy,&QPushButton::clicked,&dlg,[&]{const auto *cell=table->currentItem();if(copy->isEnabled()&&cell)QApplication::clipboard()->setText(cell->data(Qt::UserRole).toString());});
    for(int i=0;i<3;++i){const auto &s=v.sides(i);const bool missing=s.status()=="missing",good=verified(s);
        if(s.stage()!=uint(i+1)||(missing&&(!s.oid().empty()||s.mode()!=0||s.byte_length()!=0))||(!missing&&!validOid(s.oid()))||
            (good&&(s.sha256().size()!=32||s.byte_length()>4u*1024u*1024u||(s.mode()!=0100644&&s.mode()!=0100755)))||(!good&&!s.sha256().empty())||(!missing&&!good&&s.status()!="unsupported_type"&&s.status()!="over_limit")){bad();return;}
        const auto digest=QByteArray(s.sha256().data(),qsizetype(s.sha256().size())).toHex();
        const QString state=missing?tr("缺失（不是空文件）"):s.status()=="verified_binary"?tr("整份二进制已核验"):s.status()=="verified_whole"?tr("整份对象已核验"):s.status()=="over_limit"?tr("超限，不读取内容"):tr("类型不支持");
        const QStringList cols{QString::number(s.stage()),QString::number(s.mode(),8),qs(s.oid()),QString::number(qulonglong(s.byte_length())),QString::fromLatin1(digest),state};
        for(int j=0;j<cols.size();++j){auto *cell=new QTableWidgetItem(cols[j]);cell->setToolTip(cell->text());
            if((j==2&&!missing&&validOid(s.oid()))||(j==4&&good&&digest.size()==64))cell->setData(Qt::UserRole,cell->text());
            table->setItem(i,j,cell);
        }
        if(good&&i==1)pick->addItem(v.sides(2).status()=="missing"?tr("保留存在的整份 Stage 2"):v.sequence()=="merge"?tr("整份 Stage 2（我方）"):rebaseDirectionKnown(v,len)?tr("整份 Stage 2（基底）"):tr("整份 Stage 2（原始阶段）"),BINARY_CONFLICT_STAGE2);
        if(good&&i==2)pick->addItem(v.sides(1).status()=="missing"?tr("保留存在的整份 Stage 3"):v.sequence()=="merge"?tr("整份 Stage 3（对方）"):rebaseDirectionKnown(v,len)?tr("整份 Stage 3（重放）"):tr("整份 Stage 3（原始阶段）"),BINARY_CONFLICT_STAGE3);
    }
    pick->addItem(tr("移除该路径（仅私有候选）"),BINARY_CONFLICT_DELETE);
    const bool proof=choice!=BINARY_CONFLICT_OBSERVE;
    if(proof){
        if(!v.candidate_verified()||!v.other_paths_unchanged()||v.before_conflicts()!=v.after_conflicts()+1||
            q.expected_binding()!=v.binding()||v.deletion()!=(choice==BINARY_CONFLICT_DELETE)){bad();return;}
        if(v.deletion()){
            if(!v.candidate_oid().empty()||!v.candidate_sha256().empty()||v.candidate_mode()!=0){bad();return;}
        }else{
            const auto &s=v.sides(choice==BINARY_CONFLICT_STAGE2?1:2);
            if(!verified(s)||v.candidate_oid()!=s.oid()||v.candidate_mode()!=s.mode()||v.candidate_sha256()!=s.sha256()){bad();return;}
        }
    }else if(v.candidate_verified()||v.other_paths_unchanged()||v.before_conflicts()!=v.after_conflicts()||!q.expected_binding().empty()||
        v.deletion()||!v.candidate_oid().empty()||!v.candidate_sha256().empty()||v.candidate_mode()!=0){bad();return;}
    auto *status=label(proof?tr("私有原样候选已核验：未合并路径 %1 → %2；其他索引项保持一致。实际仓库仍未解决。").arg(v.before_conflicts()).arg(v.after_conflicts()):
        tr("实际索引含 %1 个未合并路径。仅从固定对象读取大小、摘要、来源；不解析工作簿或显示未经验证的内容。").arg(v.before_conflicts()));
    status->setObjectName("binaryConflictStatus");l->addWidget(status);
    if(proof){
        auto *selected=label(v.deletion()?tr("已验证：仅私有候选删除路径"):tr("已验证：整份 Stage %1；对象 %2").arg(int(choice)).arg(qs(v.candidate_oid())));
        selected->setObjectName("binaryConflictSelected");l->addWidget(selected);
    }
    l->addWidget(label(tr("不从预览重建二进制，不调用外部转换或合并工具。当前私有复核不授予实际写入、任意目录导出或外部文件导入权限。")));
    unsigned exportStage=0;QCheckBox *exportConsent=nullptr;
    if(!proof){
        exportConsent=new QCheckBox(tr("明确同意创建所选原始阶段的应用私有临时副本（另行核验冲突，不复制预览内容）"));exportConsent->setObjectName("binaryStageExportConsent");l->addWidget(exportConsent);
        auto *exports=new QHBoxLayout;l->addLayout(exports);
        for(unsigned stage:{2u,3u}){const auto &side=v.sides(int(stage)-1);const bool eligible=verified(side)&&validOid(side.oid())&&side.oid().find_first_not_of('0')!=std::string::npos;
            auto *exportSide=button(tr("原样导出 Stage %1（仅私有）").arg(stage));exportSide->setObjectName(QStringLiteral("binaryStageExport%1").arg(stage));exportSide->setEnabled(false);exports->addWidget(exportSide);
            connect(exportConsent,&QCheckBox::toggled,&dlg,[exportSide,eligible](bool yes){exportSide->setEnabled(yes&&eligible);});
            connect(exportSide,&QPushButton::clicked,&dlg,[&,exportSide,stage]{if(exportSide->isEnabled()&&exportConsent->isChecked()){exportStage=stage;dlg.accept();}});
        }
        l->addWidget(label(tr("仅可取回已核验的完整阶段字节；缺失、类型不支持或超限不生成副本。不会自动打开。外部文件需走现有独立整份版本复核，不提供任意导入。")));
    }
    auto *selectionDetail=label(tr("请选择保留整份版本或明确移除；缺失阶段不可作为空文件选择。"));selectionDetail->setObjectName("binaryConflictChoiceDetail");selectionDetail->setTextFormat(Qt::PlainText);l->addWidget(selectionDetail);
    if(proof)selectionDetail->setText(tr("当前为独立私有索引回执；工作文件和源索引均未写入。"));
    auto *run=button(tr("验证所选整份版本（仅私有）"),true);run->setObjectName("binaryConflictRun");run->setEnabled(false);pick->setEnabled(!proof);l->addWidget(run);bool requested=false;
    connect(pick,qOverload<int>(&QComboBox::currentIndexChanged),&dlg,[&]{
        const auto selected=pick->currentData().toInt();run->setEnabled(!proof&&selected!=0);if(proof)return;
        if(selected==BINARY_CONFLICT_DELETE)selectionDetail->setText(tr("移除：私有索引中不保留该路径的任何阶段；不删除实际工作文件。"));
        else if(selected==BINARY_CONFLICT_STAGE2||selected==BINARY_CONFLICT_STAGE3){const auto &side=v.sides(selected-1);selectionDetail->setText(tr("保留 Stage %1 原样：%2 字节；对象 %3。不改写文本、不生成冲突标记。").arg(selected).arg(qulonglong(side.byte_length())).arg(qs(side.oid())));}
        else selectionDetail->setText(tr("请选择保留整份版本或明确移除；缺失阶段不可作为空文件选择。"));
    });
    connect(run,&QPushButton::clicked,&dlg,[&]{if(run->isEnabled()){requested=true;dlg.accept();}});
    bool returnProgress=false,reviewActual=false,reviewManual=false;
    if(proof&&!v.deletion()&&v.sequence()=="rebase"){
        auto *actual=button(tr("若外部已完成整份文件：复核实际索引解决"));actual->setObjectName("binaryConflictActualIndex");l->addWidget(actual);
        connect(actual,&QPushButton::clicked,&dlg,[&]{reviewActual=true;dlg.accept();});
    }
    if(!proof&&v.sequence()=="rebase"&&v.sides_size()==3&&std::all_of(v.sides().begin(),v.sides().end(),[&](const auto &side){return side.status()=="verified_whole"&&side.mode()==v.sides(0).mode();})){
        auto *manual=button(tr("复核外部已完成的手工文本"));manual->setObjectName("binaryConflictManualText");l->addWidget(manual);
        connect(manual,&QPushButton::clicked,&dlg,[&]{reviewManual=true;dlg.accept();});
    }
    auto *back=button(tr("返回变基进度"));back->setObjectName("binaryConflictBack");back->setEnabled(v.sequence().find("rebase")!=std::string::npos);l->addWidget(back);
    connect(back,&QPushButton::clicked,&dlg,[&]{if(back->isEnabled()){returnProgress=true;dlg.accept();}});
    auto *close=button(tr("关闭（不保存）"));close->setObjectName("binaryConflictClose");l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
    const auto generation=generation_,navigation=binaryStageExportNavigation_;auto *origin=pages_->currentWidget();
    if(dlg.exec()==QDialog::Accepted&&!active_&&hasRepo_&&generation_==generation&&repo_.tree_id()==q.tree_id()&&(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)){
        if(exportStage&&exportConsent&&exportConsent->isChecked()&&!proof){if(navigation!=binaryStageExportNavigation_||pages_->currentWidget()!=origin){binaryStageExportUnavailable();return;}BinaryStageExportScope scope;scope.observation=v;scope.stage=exportStage;scope.navigation=navigation;scope.page=origin;queueBinaryStageExportObservation(scope,false);}
        else if(returnProgress)queryRecoveryLive();
        else if(reviewActual&&proof)queryOrdinaryConflictIndex(v);
        else if(reviewManual&&!proof){
            QDialog form(this);form.setWindowTitle(tr("实际手工稿 · 仅复核已外部保存文件"));form.resize(850,590);auto *layout=column(&form);
            layout->addWidget(label(tr("完整 UTF-8 LF 手工稿必须事先通过外部编辑器保存到当前选定工作文件。本操作不会修改工作文件，也不会继续变基。")));
            auto *draft=new QTextEdit;draft->setObjectName("ordinaryManualConflictDraft");draft->setPlaceholderText(tr("粘贴与已外部保存文件完全相同的完整手工稿"));layout->addWidget(draft,1);
            auto *consent=new QCheckBox(tr("明确授权核对当前所选工作文件及冲突索引；不授权写入"));layout->addWidget(consent);
            auto *run=button(tr("复核手工稿"));run->setObjectName("ordinaryManualConflictReviewRun");run->setEnabled(false);layout->addWidget(run);connect(consent,&QCheckBox::toggled,run,&QPushButton::setEnabled);connect(run,&QPushButton::clicked,&form,&QDialog::accept);
            auto *close=button(tr("取消"));close->setDefault(true);layout->addWidget(close);connect(close,&QPushButton::clicked,&form,&QDialog::reject);
            if(form.exec()==QDialog::Accepted&&consent->isChecked()&&!active_&&hasRepo_&&generation_==generation&&repo_.tree_id()==q.tree_id()){
                Request req;auto *next=req.mutable_ordinary_manual_conflict_review();next->set_tree_id(q.tree_id());next->set_snapshot_id(q.snapshot_id());next->set_path_key(q.path_key());
                for(const auto &side:v.sides())next->add_expected_stage_oids(side.oid());next->set_draft_utf8_lf(utf8(draft->toPlainText()));next->set_explicitly_read_selected(true);
                queue({Kind::OrdinaryManualConflictReview,std::move(req)});
            }
        }
        else if(requested&&!proof){gitdock::v1::Request req;auto *next=req.mutable_binary_conflict();*next=q;next->set_choice(static_cast<BinaryConflictChoice>(pick->currentData().toInt()));next->set_expected_binding(v.binding());queue({Kind::BinaryConflict,std::move(req)});}
    }
}


void MainWindow::showTextConflictFailure(const gitdock::v1::TextConflictQuery &q,const QString &message){
    QDialog dlg(this);dlg.setWindowTitle(tr("文本草稿未应用"));dlg.resize(720,480);auto *l=column(&dlg);
    l->addWidget(label(message+tr("\n原草稿保留在此，仅复制；不得自动重试或覆盖真实文件。")));
    auto *edit=new QTextEdit;edit->setObjectName("textConflictRetainedDraft");edit->setReadOnly(true);edit->setPlainText(qs(q.draft()));l->addWidget(edit,1);
    auto *copy=button(tr("复制原草稿"));l->addWidget(copy);connect(copy,&QPushButton::clicked,&dlg,[q]{QApplication::clipboard()->setText(qs(q.draft()));});
    auto *close=button(tr("关闭，不保存"));l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);dlg.exec();
}

void MainWindow::showTextConflictPreview(const gitdock::v1::TextConflictPreview &v){
    using namespace gitdock::v1;const auto &q=v.query();const auto &p=v.proof();const auto choice=q.choice();const bool built=choice!=TEXT_CONFLICT_OBSERVE;
    auto bad=[&]{offline(tr("真实文本冲突复核响应不一致"));};const auto len=repo_.object_format()=="sha256"?64u:40u;
    if(!v.has_query()||!v.has_proof()||!p.has_query()||q.tree_id()!=repo_.tree_id()||!q.explicitly_read_selected()||q.snapshot_id().size()!=64||q.path_key().empty()||
        p.query().tree_id()!=q.tree_id()||p.query().snapshot_id()!=q.snapshot_id()||p.query().path_key()!=q.path_key()||!p.query().explicit_review()||
        p.head_oid()!=repo_.head_oid()||p.binding().size()!=32||p.sides_size()!=3||v.text_sides_size()!=3||v.binding().size()!=32||!p.source_index_head_rechecked()||
        !v.source_working_rechecked()||v.execution_allowed()||p.execution_allowed()||v.live_size()>65536||v.live_sha256().size()!=32||v.blocks_size()<1||v.blocks_size()>128||
        v.live_lines_size()!=int(std::min(200u,v.live_total_lines()))||v.live_mode()!=0644&&v.live_mode()!=0755){bad();return;}
    if(choice!=TEXT_CONFLICT_OBSERVE&&choice!=TEXT_CONFLICT_STAGE2&&choice!=TEXT_CONFLICT_STAGE3&&choice!=TEXT_CONFLICT_MANUAL){bad();return;}
    if(built){const auto stage=choice==TEXT_CONFLICT_STAGE3?BINARY_CONFLICT_STAGE3:BINARY_CONFLICT_STAGE2;
        if(q.expected_binding()!=v.binding()||p.query().choice()!=stage||p.query().expected_binding()!=p.binding()||
            !p.candidate_verified()||!p.other_paths_unchanged()||p.deletion()||p.before_conflicts()==0||p.after_conflicts()!=p.before_conflicts()-1||p.candidate_oid().size()!=len||
            p.candidate_oid().find_first_not_of("0123456789abcdef")!=std::string::npos||p.candidate_sha256().size()!=32||p.candidate_mode()!=(0100000u|v.live_mode())){bad();return;}
        if(choice==TEXT_CONFLICT_MANUAL){
            if(!v.manual_allowed()||QCryptographicHash::hash(QByteArray::fromStdString(q.draft()),QCryptographicHash::Sha256).toStdString()!=p.candidate_sha256()){bad();return;}
        }else{const auto &s=p.sides(choice==TEXT_CONFLICT_STAGE2?1:2);if(!q.draft().empty()||p.candidate_oid()!=s.oid()||p.candidate_sha256()!=s.sha256()||p.candidate_mode()!=s.mode()){bad();return;}}
    }else if(!q.expected_binding().empty()||!q.draft().empty()||p.query().choice()!=BINARY_CONFLICT_OBSERVE||p.candidate_verified()||p.other_paths_unchanged()||
        p.before_conflicts()==0||p.before_conflicts()!=p.after_conflicts()||!p.candidate_oid().empty()){bad();return;}
    QDialog dlg(this);dlg.setWindowTitle(tr("真实文本冲突 · 私有候选复核"));dlg.resize(1120,700);auto *l=column(&dlg);
    auto *title=label(tr("文件：%1；固定 HEAD：%2；原始 UTF-8 LF 文本 %3 字节，%4 个完整冲突块。").arg(qs(p.display_path()),qs(p.head_oid())).arg(v.live_size()).arg(v.blocks_size()));
    title->setTextFormat(Qt::PlainText);l->addWidget(title);
    const auto direction=rebaseDirectionText(p,len);
    if(!direction.isEmpty()){
        title->setObjectName("textConflictRebaseDirection");title->setText(title->text()+"\n"+direction);
        title->setToolTip(rebaseDirectionText(p,len,true));title->setAccessibleName(title->toolTip());
    }
    auto *markerRows=new QTableWidget(v.blocks_size(),4);markerRows->setObjectName("textConflictBlocks");markerRows->setEditTriggers(QAbstractItemView::NoEditTriggers);
    markerRows->setHorizontalHeaderLabels({tr("开始行"),tr("共同祖先行"),tr("分隔行"),tr("结束行")});markerRows->horizontalHeader()->setStretchLastSection(true);markerRows->setMaximumHeight(125);l->addWidget(markerRows);
    quint32 previous=0;for(int i=0;i<v.blocks_size();++i){const auto &b=v.blocks(i);
        if(b.start_line()<=previous||b.separator_line()<=b.start_line()||b.end_line()<=b.separator_line()||b.end_line()>v.live_total_lines()||(b.base_line()&&(b.base_line()<=b.start_line()||b.base_line()>=b.separator_line()))){bad();return;}
        previous=b.end_line();const QList<quint32> fields{b.start_line(),b.base_line(),b.separator_line(),b.end_line()};for(int j=0;j<4;++j)markerRows->setItem(i,j,new QTableWidgetItem(fields[j]?QString::number(fields[j]):tr("无")));
    }
    int shown=v.live_lines_size();for(int i=0;i<3;++i){const auto &s=v.text_sides(i);
        if(s.stage()!=uint(i+1)||s.lines_size()!=int(std::min(200u,s.total_lines()))||(!s.text_available()&&(s.lines_size()||s.total_lines()))){bad();return;}
        shown=std::max(shown,s.lines_size());
    }
    auto *lines=new QTableWidget(shown,5);lines->setObjectName("textConflictSources");lines->setEditTriggers(QAbstractItemView::NoEditTriggers);
    lines->setHorizontalHeaderLabels({tr("原始行"),tr("共同祖先"),tr("目标 Stage2"),tr("重放 Stage3"),tr("实际工作文件（只读脱敏）")});
    if(!direction.isEmpty()){
        // Labels refer to the same immutable receipt, never current branch
        // display text. Unknown stays explicitly numbered instead.
        const bool known=rebaseDirectionKnown(p,len);
        lines->horizontalHeaderItem(2)->setText(known?tr("基底 Stage 2"):tr("Stage 2（身份未知）"));
        lines->horizontalHeaderItem(3)->setText(known?tr("重放 Stage 3"):tr("Stage 3（身份未知）"));
        if(known){lines->horizontalHeaderItem(2)->setToolTip(qs(p.rebase_direction().base_head_oid()));lines->horizontalHeaderItem(3)->setToolTip(qs(p.rebase_direction().replay_oid()));}
    }for(int j=1;j<5;++j)lines->horizontalHeader()->setSectionResizeMode(j,QHeaderView::Stretch);l->addWidget(lines,1);
    for(int i=0;i<shown;++i){
        lines->setItem(i,0,new QTableWidgetItem(QString::number(i+1)));
        for(int j=0;j<3;++j)if(i<v.text_sides(j).lines_size()){const auto &s=v.text_sides(j).lines(i);if(s.line()!=uint(i+1)){bad();return;}lines->setItem(i,j+1,new QTableWidgetItem(qs(s.text())));}
        if(i<v.live_lines_size()){const auto &s=v.live_lines(i);if(s.line()!=uint(i+1)){bad();return;}lines->setItem(i,4,new QTableWidgetItem(qs(s.text())));}
    }
    auto *choiceBox=new QComboBox;choiceBox->setObjectName("textConflictChoice");choiceBox->addItem(tr("请选择候选方式"),0);
    if(v.text_sides(1).text_available()&&p.sides(1).mode()==(0100000u|v.live_mode()))choiceBox->addItem(tr("采用 Stage 2 整份"),TEXT_CONFLICT_STAGE2);
    if(v.text_sides(2).text_available()&&p.sides(2).mode()==(0100000u|v.live_mode()))choiceBox->addItem(tr("采用 Stage 3 整份"),TEXT_CONFLICT_STAGE3);
    if(v.manual_allowed())choiceBox->addItem(tr("手工编辑完整结果"),TEXT_CONFLICT_MANUAL);l->addWidget(choiceBox);
    auto *edit=new QTextEdit;edit->setObjectName("textConflictDraft");edit->setPlaceholderText(tr("输入完整候选文本，不从脱敏行重建；必须无冲突标记并保持 LF / 末尾换行。"));edit->setEnabled(false);if(built&&choice==TEXT_CONFLICT_MANUAL){edit->setPlainText(qs(q.draft()));edit->setReadOnly(true);edit->setEnabled(true);}l->addWidget(edit,1);
    auto *status=label(built?tr("私有候选已核验：未解决路径 %1 → %2；实际仓库仍未解决。").arg(p.before_conflicts()).arg(p.after_conflicts()):tr("只读实际标记块；选定候选只在独立私有索引验证，不暂存真实文件。"));
    status->setObjectName("textConflictStatus");l->addWidget(status);
    auto *run=button(tr("验证候选（仅私有）"),true);run->setObjectName("textConflictRun");run->setEnabled(false);choiceBox->setEnabled(!built);l->addWidget(run);
    connect(choiceBox,qOverload<int>(&QComboBox::currentIndexChanged),&dlg,[&]{edit->setEnabled(!built&&choiceBox->currentData().toInt()==TEXT_CONFLICT_MANUAL);run->setEnabled(!built&&choiceBox->currentData().toInt()!=0);});
    bool requested=false,backToProgress=false,actualManual=false;connect(run,&QPushButton::clicked,&dlg,[&]{if(run->isEnabled()){requested=true;dlg.accept();}});
    if(built&&choice==TEXT_CONFLICT_MANUAL&&p.sequence()=="rebase"){
        auto *actual=button(tr("若外部已保存完全相同手工稿：复核实际暂存"));actual->setObjectName("textConflictActualManual");l->addWidget(actual);
        connect(actual,&QPushButton::clicked,&dlg,[&]{actualManual=true;dlg.accept();});
    }
    auto *back=button(tr("返回变基进度"));back->setEnabled(p.sequence().find("rebase")!=std::string::npos);l->addWidget(back);connect(back,&QPushButton::clicked,&dlg,[&]{backToProgress=true;dlg.accept();});
    auto *close=button(tr("关闭（不保存）"));close->setObjectName("textConflictClose");l->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
    const auto generation=generation_;if(dlg.exec()==QDialog::Accepted&&!active_&&hasRepo_&&generation_==generation&&repo_.tree_id()==q.tree_id()&&(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)){
        if(backToProgress)queryRecoveryLive();else if(actualManual&&built&&choice==TEXT_CONFLICT_MANUAL){
            Request req;auto *next=req.mutable_ordinary_manual_conflict_review();next->set_tree_id(q.tree_id());next->set_snapshot_id(q.snapshot_id());next->set_path_key(q.path_key());
            for(const auto &side:p.sides())next->add_expected_stage_oids(side.oid());next->set_draft_utf8_lf(q.draft());next->set_explicitly_read_selected(true);
            queue({Kind::OrdinaryManualConflictReview,std::move(req)});
        }else if(requested&&!built){
            Request req;auto *next=req.mutable_text_conflict();*next=q;next->set_choice(static_cast<TextConflictChoice>(choiceBox->currentData().toInt()));next->set_expected_binding(v.binding());
            if(next->choice()==TEXT_CONFLICT_MANUAL)next->set_draft(utf8(edit->toPlainText()));queue({Kind::TextConflict,std::move(req)});
        }
    }
}
void MainWindow::showOrdinaryRebaseAction(const gitdock::v1::OrdinaryRebaseActionReview &review){
    if(!review.has_query()||!hasRepo_||repo_.tree_id()!=review.query().tree_id()||!review.source_metadata_rechecked()||review.execution_allowed())return;
    const auto &q=review.query();QDialog dialog(this);dialog.resize(850,530);dialog.setWindowTitle(q.operation()=="skip"?tr("跳过当前提交 · 私有复核"):tr("继续变基 · 私有复核"));auto *l=column(&dialog);
    auto *summary=label(tr("当前提交：%1\n目标基底：%2\n已暂存改变路径：%3；待处理未合并路径：%4；剩余提交：%5").arg(qs(q.expected_current_oid()),qs(q.expected_onto_oid())).arg(review.source_staged_paths()).arg(review.source_unmerged()).arg(review.remaining_after_current()));summary->setObjectName("ordinaryRebaseActionStatus");l->addWidget(summary);
    auto *list=new QTableWidget(review.affected_paths_size(),1);list->setObjectName("ordinaryRebaseActionPaths");list->setHorizontalHeaderLabels({tr("当前完整补丁的影响路径")});list->setEditTriggers(QAbstractItemView::NoEditTriggers);list->horizontalHeader()->setStretchLastSection(true);l->addWidget(list);for(int i=0;i<review.affected_paths_size();++i)list->setItem(i,0,new QTableWidgetItem(qs(review.affected_paths(i))));
    l->addWidget(label(tr("只在重新生成的独立私有库执行最后一个普通 pick。不复制源序列脚本，不读取源工作文件，不改源索引、引用、文件或实际变基。仅核对暂存结果，不是完整工作区核对；无持久备份、无实际继续/跳过入口。")));
    if(review.private_completed()){auto *result=label(tr("私有序列结束；读回尖端 %1\n读回索引/提交树 %2").arg(qs(review.private_head_oid()),qs(review.private_tree_oid())));result->setObjectName("ordinaryRebaseActionResult");l->addWidget(result);if(review.private_rebase_head_residue())l->addWidget(label(tr("原生 Git 保留旧 REBASE_HEAD 指针；仅接受当前原提交的相同 OID，私有活动序列目录已不存在。")));}
    auto *confirm=button(tr("仅运行私有预演"));confirm->setObjectName("ordinaryRebaseActionConfirm");confirm->setEnabled(!review.private_completed()&&q.expected_snapshot().empty());l->addWidget(confirm);connect(confirm,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("取消 / 返回"));close->setObjectName("ordinaryRebaseActionClose");close->setDefault(true);l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||review.private_completed()||!hasRepo_||active_||repo_.tree_id()!=q.tree_id())return;
    gitdock::v1::Request next;*next.mutable_ordinary_rebase_action()=q;next.mutable_ordinary_rebase_action()->set_expected_snapshot(review.snapshot());queue({Kind::OrdinaryRebaseAction,std::move(next)});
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

void MainWindow::queryOrdinaryConflictIndex(const gitdock::v1::BinaryConflictPreview &p){
    if(!hasRepo_||active_||(pages_->currentWidget()!=historyPage_&&pages_->currentWidget()!=recoveryPage_)||p.query().tree_id()!=repo_.tree_id()||!p.candidate_verified()||p.deletion()||p.sequence()!="rebase"||
       (p.query().choice()!=gitdock::v1::BINARY_CONFLICT_STAGE2&&p.query().choice()!=gitdock::v1::BINARY_CONFLICT_STAGE3))return;
    const auto gen=generation_;const auto tree=repo_.tree_id();
    QMessageBox box(QMessageBox::Warning,tr("核对已在外部完成的冲突文件"),
        tr("仅此路径：%1。实际工作文件必须已在外部处理并与所选原阶段字节和模式完全一致。先只读核对；还需持久备份及最终独立确认，才仅更新实际索引。不会写工作文件、创建对象、继续变基或提交。").arg(qs(p.display_path())),
        QMessageBox::Yes|QMessageBox::Cancel,this);box.setTextFormat(Qt::PlainText);box.setDefaultButton(QMessageBox::Cancel);
    if(box.exec()!=QMessageBox::Yes||active_||!hasRepo_||generation_!=gen||repo_.tree_id()!=tree||(pages_->currentWidget()!=historyPage_&&pages_->currentWidget()!=recoveryPage_))return;
    ordinaryConflictIndexReview_.Clear();ordinaryConflictIndexBackup_.Clear();
    gitdock::v1::Request req;auto *q=req.mutable_ordinary_conflict_index_review();q->set_tree_id(tree);q->set_snapshot_id(p.query().snapshot_id());q->set_path_key(p.query().path_key());
    q->set_selected_stage(int(p.query().choice()));q->set_expected_oid(p.candidate_oid());q->set_explicitly_read_selected(true);queue({Kind::OrdinaryConflictIndexReview,std::move(req)});
}
void MainWindow::showOrdinaryConflictIndexReview(const gitdock::v1::OrdinaryConflictIndexReview &v){
    QDialog d(this);d.setWindowTitle(tr("实际冲突索引 · 已核验私有候选"));d.resize(820,420);auto *l=column(&d);
    auto *selected=label(tr("路径：%1\n阶段 %2；固定 HEAD %3\n对象 %4；模式 %5；%6 字节\n原始摘要 %7\n工作文件与原对象精确一致。私有候选冲突 %8 → %9；真实索引尚未改变。")
        .arg(qs(v.display_path())).arg(v.query().selected_stage()).arg(qs(v.head_oid())).arg(qs(v.query().expected_oid())).arg(QString::number(v.mode(),8)).arg(qulonglong(v.bytes()))
        .arg(QString::fromLatin1(QByteArray::fromStdString(v.sha256()).toHex())).arg(v.conflicts_before()).arg(v.conflicts_after()));selected->setTextFormat(Qt::PlainText);l->addWidget(selected);
    auto *vault=new QLineEdit;vault->setObjectName("ordinaryConflictIndexVault");vault->setPlaceholderText(tr("另选项目外空的私有 0700 持久备份目录"));l->addWidget(vault);
    auto *browse=button(tr("选择备份目录"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&d,[&]{const auto p=QFileDialog::getExistingDirectory(&d,tr("选择空的私有持久备份目录"));if(!p.isEmpty())vault->setText(p);});
    auto *consent=new QCheckBox(tr("授权创建并独立核验原始冲突索引、阶段对象和实际文件备份"));consent->setObjectName("ordinaryConflictIndexBackupConsent");l->addWidget(consent);
    auto *run=button(tr("创建持久备份"));run->setObjectName("ordinaryConflictIndexBackupRun");run->setEnabled(false);l->addWidget(run);
    auto update=[&]{run->setEnabled(consent->isChecked()&&!vault->text().isEmpty());};connect(consent,&QCheckBox::toggled,&d,[&]{update();});connect(vault,&QLineEdit::textChanged,&d,[&]{update();});
    bool clicked=false;connect(run,&QPushButton::clicked,&d,[&]{if(run->isEnabled()){clicked=true;d.accept();}});auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()!=QDialog::Accepted||!clicked||active_||!hasRepo_||generation_!=gen||repo_.tree_id()!=v.query().tree_id()||(pages_->currentWidget()!=historyPage_&&pages_->currentWidget()!=recoveryPage_))return;
    gitdock::v1::Request req;auto *q=req.mutable_ordinary_conflict_index_backup();q->set_tree_id(v.query().tree_id());q->set_plan_id(v.plan_id());q->set_vault_directory(utf8(vault->text()));q->set_explicitly_create_backup(true);queue({Kind::OrdinaryConflictIndexBackup,std::move(req)});
}
void MainWindow::showOrdinaryConflictIndexBackup(const gitdock::v1::OrdinaryConflictIndexBackup &v){
    QDialog d(this);d.setWindowTitle(tr("实际冲突索引 · 独立备份已核验"));d.resize(850,410);auto *l=column(&d);
    if(ordinaryConflictIndexReview_.plan_id()!=v.plan_id())return;
    const auto &review=ordinaryConflictIndexReview_;
    auto *status=label(tr("仅修改路径：%1；阶段 %2\n固定对象：%3\n备份：%4\n记录：%5\n已独立重建原始冲突索引与所选阶段、实际文件。")
        .arg(qs(review.display_path())).arg(review.query().selected_stage()).arg(qs(review.query().expected_oid())).arg(qs(v.vault_directory()),qs(v.backup_relative_path())));status->setTextFormat(Qt::PlainText);l->addWidget(status);
    auto *consent=new QCheckBox(tr("最终授权：仅将所选原阶段写入实际索引；外部已完成的文件不改，其他冲突、HEAD、变基现场不改，不继续变基"));
    consent->setObjectName("ordinaryConflictIndexConfirmConsent");l->addWidget(consent);auto *run=button(tr("确认一次实际索引解决"),true);run->setObjectName("ordinaryConflictIndexConfirmRun");run->setEnabled(false);l->addWidget(run);
    connect(consent,&QCheckBox::toggled,run,&QPushButton::setEnabled);bool clicked=false;connect(run,&QPushButton::clicked,&d,[&]{if(run->isEnabled()){clicked=true;d.accept();}});
    auto *close=button(tr("取消并保留备份"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()!=QDialog::Accepted||!clicked||active_||!hasRepo_||generation_!=gen||repo_.tree_id()!=v.tree_id()||(pages_->currentWidget()!=historyPage_&&pages_->currentWidget()!=recoveryPage_))return;
    gitdock::v1::Request req;auto *q=req.mutable_ordinary_conflict_index_confirm();q->set_tree_id(v.tree_id());q->set_plan_id(v.plan_id());q->set_receipt_digest(v.receipt_digest());q->set_challenge(v.challenge());q->set_explicitly_confirmed(true);q->set_explicitly_recheck_selected(true);queue({Kind::OrdinaryConflictIndexConfirm,std::move(req)});
}
void MainWindow::showOrdinaryConflictIndexStatus(const gitdock::v1::OrdinaryConflictIndexStatus &v){
    QDialog d(this);d.setWindowTitle(tr("实际冲突索引 · 终态复核"));d.resize(750,350);auto *l=column(&d);
    const bool complete=v.phase()==gitdock::v1::ORDINARY_CONFLICT_INDEX_COMPLETED&&v.durable_backup_verified()&&v.readback_verified()&&v.working_file_retained()&&v.index_only();
    auto *status=label(complete?tr("实际索引已解决并读回：尚余 %1 个未合并路径。工作文件保持，未继续变基。").arg(v.conflicts_after()):tr("尚无已核实成功的终态；不得重放。%1").arg(qs(v.message())));status->setObjectName("ordinaryConflictIndexStatus");l->addWidget(status);
    auto *recheck=button(tr("仅重新核对结果"));l->addWidget(recheck);bool refresh=false;connect(recheck,&QPushButton::clicked,&d,[&]{refresh=true;d.accept();});auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()==QDialog::Accepted&&refresh&&!active_&&hasRepo_&&generation_==gen&&repo_.tree_id()==v.tree_id()&&(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)){
        gitdock::v1::Request req;auto *q=req.mutable_ordinary_conflict_index_status();q->set_tree_id(v.tree_id());q->set_plan_id(v.plan_id());queue({Kind::OrdinaryConflictIndexStatus,std::move(req)});
    }
}

void MainWindow::showOrdinaryManualConflictReview(const gitdock::v1::OrdinaryManualConflictReview &v){
    QDialog d(this);d.setWindowTitle(tr("实际手工冲突 · 新对象及私有索引候选"));d.resize(850,480);auto *l=column(&d);
    auto *summary=label(tr("路径：%1；固定 HEAD：%2\n新候选对象：%3；%4 字节\n稿件摘要：%5\n实际工作文件与明确提交的手工稿完全一致；其他索引记录保持；冲突 %6 → %7（私有）。尚未写入源对象或索引。")
        .arg(qs(v.display_path()),qs(v.head_oid()),qs(v.candidate_oid())).arg(qulonglong(v.bytes())).arg(QString::fromLatin1(QByteArray::fromStdString(v.sha256()).toHex())).arg(v.conflicts_before()).arg(v.conflicts_after()));
    summary->setTextFormat(Qt::PlainText);l->addWidget(summary);
    auto *vault=new QLineEdit;vault->setObjectName("ordinaryManualConflictVault");vault->setPlaceholderText(tr("项目外空的私有 0700 持久备份目录"));l->addWidget(vault);
    auto *browse=button(tr("选择备份目录"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&d,[&]{const auto p=QFileDialog::getExistingDirectory(&d,tr("选择空的私有持久备份目录"));if(!p.isEmpty())vault->setText(p);});
    auto *consent=new QCheckBox(tr("授权独立持久备份原始冲突索引、全部三个原阶段及明确核对的实际手工文本"));consent->setObjectName("ordinaryManualConflictBackupConsent");l->addWidget(consent);
    auto *run=button(tr("创建独立备份"));run->setObjectName("ordinaryManualConflictBackupRun");run->setEnabled(false);l->addWidget(run);
    auto update=[&]{run->setEnabled(consent->isChecked()&&!vault->text().isEmpty());};connect(consent,&QCheckBox::toggled,&d,[&]{update();});connect(vault,&QLineEdit::textChanged,&d,[&]{update();});connect(run,&QPushButton::clicked,&d,&QDialog::accept);
    auto *close=button(tr("取消"));close->setDefault(true);l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()!=QDialog::Accepted||!run->isEnabled()||active_||!hasRepo_||generation_!=gen||repo_.tree_id()!=v.tree_id()||(pages_->currentWidget()!=historyPage_&&pages_->currentWidget()!=recoveryPage_))return;
    gitdock::v1::Request req;auto *q=req.mutable_ordinary_manual_conflict_backup();q->set_tree_id(v.tree_id());q->set_plan_id(v.plan_id());q->set_vault_directory(utf8(vault->text()));q->set_explicitly_create_backup(true);queue({Kind::OrdinaryManualConflictBackup,std::move(req)});
}
void MainWindow::showOrdinaryManualConflictBackup(const gitdock::v1::OrdinaryConflictIndexBackup &v){
    if(ordinaryManualConflictReview_.plan_id()!=v.plan_id())return;
    QDialog d(this);d.setWindowTitle(tr("实际手工冲突 · 独立备份与最终授权"));d.resize(850,420);auto *l=column(&d);
    auto *summary=label(tr("路径：%1；候选新对象：%2\n原始索引、原阶段与实际手工文件已独立核验。\n备份：%3\n记录：%4。")
        .arg(qs(ordinaryManualConflictReview_.display_path()),qs(ordinaryManualConflictReview_.candidate_oid()),qs(v.vault_directory()),qs(v.backup_relative_path())));
    summary->setTextFormat(Qt::PlainText);l->addWidget(summary);
    auto *object=new QCheckBox(tr("独立明确授权：只发布已核验、尚不存在的精确新对象；中断后不自动清理"));object->setObjectName("ordinaryManualConflictNewBlobConsent");l->addWidget(object);
    auto *index=new QCheckBox(tr("最终授权：复核并仅解决此路径的实际冲突索引；不覆盖工作文件、不改 HEAD、不继续变基"));index->setObjectName("ordinaryManualConflictIndexConsent");l->addWidget(index);
    auto *run=button(tr("确认一次新对象及索引发布"),true);run->setObjectName("ordinaryManualConflictConfirmRun");run->setEnabled(false);l->addWidget(run);
    auto update=[&]{run->setEnabled(object->isChecked()&&index->isChecked());};connect(object,&QCheckBox::toggled,&d,[&]{update();});connect(index,&QCheckBox::toggled,&d,[&]{update();});connect(run,&QPushButton::clicked,&d,&QDialog::accept);
    auto *close=button(tr("取消并保留备份"));close->setDefault(true);l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()!=QDialog::Accepted||!run->isEnabled()||active_||!hasRepo_||generation_!=gen||repo_.tree_id()!=v.tree_id()||(pages_->currentWidget()!=historyPage_&&pages_->currentWidget()!=recoveryPage_))return;
    gitdock::v1::Request req;auto *q=req.mutable_ordinary_manual_conflict_confirm();q->set_tree_id(v.tree_id());q->set_plan_id(v.plan_id());q->set_receipt_digest(v.receipt_digest());q->set_challenge(v.challenge());q->set_explicitly_confirmed(true);q->set_explicitly_recheck_selected(true);q->set_explicitly_publish_new_blob(true);queue({Kind::OrdinaryManualConflictConfirm,std::move(req)});
}
void MainWindow::showOrdinaryManualConflictStatus(const gitdock::v1::OrdinaryManualConflictStatus &result){
    if(!result.has_index_status())return;const auto &v=result.index_status();
    QDialog d(this);d.setWindowTitle(tr("实际手工冲突 · 终态复核"));auto *l=column(&d);
    const bool complete=v.phase()==gitdock::v1::ORDINARY_CONFLICT_INDEX_COMPLETED&&v.durable_backup_verified()&&v.readback_verified()&&v.working_file_retained()&&!v.index_only()&&result.new_blob_verified()&&result.new_blob_may_exist();
    auto *status=label(complete?tr("精确新对象和选中冲突索引已实际发布并读回；剩余 %1 个冲突。实际工作文件不变，未继续变基。").arg(v.conflicts_after()):tr("未确认完整成功；禁止重放或清理。新对象可能存在：%1。%2").arg(result.new_blob_may_exist()?tr("是"):tr("未观察到"),qs(v.message())));status->setObjectName("ordinaryManualConflictStatus");l->addWidget(status);
    auto *recheck=button(tr("仅重新核对结果"));l->addWidget(recheck);connect(recheck,&QPushButton::clicked,&d,&QDialog::accept);auto *close=button(tr("关闭"));close->setDefault(true);l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()==QDialog::Accepted&&!active_&&hasRepo_&&generation_==gen&&repo_.tree_id()==v.tree_id()&&(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_)){
        gitdock::v1::Request req;auto *q=req.mutable_ordinary_manual_conflict_status();q->set_tree_id(v.tree_id());q->set_plan_id(v.plan_id());queue({Kind::OrdinaryManualConflictStatus,std::move(req)});
    }
}

void MainWindow::showRebaseStagedContinue(const gitdock::v1::RebaseStagedContinueReview &v,const gitdock::v1::RebaseStagedContinueQuery &q){
    const auto width=repo_.object_format()=="sha256"?64u:40u;
    auto oid=[width](const std::string &s){return s.size()==width&&s.find_first_not_of("0123456789abcdef")==std::string::npos;};
    auto mode=[](uint32_t m){return m==0100644||m==0100755;};
    if(!hasRepo_||!v.has_query()||v.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||q.expected_head_oid()!=repo_.head_oid()||!q.explicitly_review_staged()||q.expected_step()==0||q.expected_step()>q.expected_total()||!v.complete_index_catalog()||!v.source_metadata_rechecked()||!v.source_worktree_not_read()||v.execution_allowed()||v.remaining_after_current()!=q.expected_total()-q.expected_step()||v.paths_size()<1||v.paths_size()>128){offline(tr("继续前完整暂存路径复核不一致；不执行变基"));return;}
    std::string prior;
    for(const auto &p:v.paths()){
        const bool old=oid(p.old_oid())&&mode(p.old_mode()),next=oid(p.new_oid())&&mode(p.new_mode());
        const bool valid=p.status()=="A"?(!old&&p.old_oid().empty()&&p.old_mode()==0&&next):p.status()=="D"?(old&&!next&&p.new_oid().empty()&&p.new_mode()==0):p.status()=="M"&&old&&next&&(p.old_oid()!=p.new_oid()||p.old_mode()!=p.new_mode());
        if(!valid||p.path_key().empty()||p.path_key()<=prior||p.display_path().empty()){offline(tr("继续前暂存记录不一致；不执行变基"));return;}prior=p.path_key();
    }
    QDialog d(this);d.setWindowTitle(tr("继续前 · 全部已暂存路径（独立只读核对）"));d.resize(1000,570);auto *l=column(&d);
    auto *status=label(tr("第 %1 / %2 步，全部 %3 个实际暂存差异路径，剩余 %4 个重放提交。未读工作文件；已核验当前索引无冲突。").arg(q.expected_step()).arg(q.expected_total()).arg(v.paths_size()).arg(v.remaining_after_current()));status->setObjectName("rebaseStagedContinueStatus");status->setTextFormat(Qt::PlainText);l->addWidget(status);
    auto *table=new QTableWidget(v.paths_size(),4);table->setObjectName("rebaseStagedContinueRows");table->setHorizontalHeaderLabels({tr("实际暂存路径"),tr("状态"),tr("当前 HEAD 对象"),tr("索引对象")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);l->addWidget(table);
    for(int i=0;i<v.paths_size();++i){const auto &p=v.paths(i);const QStringList cells={qs(p.display_path()),qs(p.status()),qs(p.old_oid()),qs(p.new_oid())};for(int j=0;j<cells.size();++j){auto *item=new QTableWidgetItem(cells[j]);item->setToolTip(cells[j]);table->setItem(i,j,item);}}
    l->addWidget(label(tr("这只是固定索引的完整只读核对，不代表工作区已保存，也不授予继续、跳过或中止权限。真实继续尚未开放；任何外部修改后必须重新核对。")));
    auto *back=button(tr("返回实际进度"));l->addWidget(back);connect(back,&QPushButton::clicked,&d,&QDialog::accept);auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()==QDialog::Accepted&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==q.tree_id()&&(pages_->currentWidget()==historyPage_||pages_->currentWidget()==recoveryPage_))queryRecoveryLive();
}
