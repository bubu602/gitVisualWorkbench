// GD209: actual read-only rebase completion proof, separate from the fixture.
void MainWindow::queryRebaseCompletion(){
    if(!hasRepo_||active_||repo_.bare())return;
    const auto gen=generation_;const auto tree=repo_.tree_id();
    const bool retained=rebaseCompletionReceipt_.has_query()&&rebaseCompletionReceipt_.query().tree_id()==tree&&rebaseCompletionReceipt_.receipt_id().size()==32;
    bool capture=!retained;
    if(retained){
        QMessageBox choose(QMessageBox::Question,tr("变基终态 · 同一实际回执"),tr("原分支：%1\n原尖端：%2\n目标基底：%3\n本应用不会执行继续、跳过、中止或推送。").arg(qs(rebaseCompletionReceipt_.branch()),qs(rebaseCompletionReceipt_.original_oid()),qs(rebaseCompletionReceipt_.onto_oid())),QMessageBox::Cancel,this);
        auto *review=choose.addButton(tr("核对实际终态"),QMessageBox::ActionRole);review->setObjectName("rebaseCompletionReviewChoice");choose.setObjectName("rebaseCompletionChoiceDialog");auto *reset=choose.addButton(tr("重新记录当前变基"),QMessageBox::ActionRole);choose.setDefaultButton(QMessageBox::Cancel);choose.setTextFormat(Qt::PlainText);choose.exec();
        if(choose.clickedButton()!=review&&choose.clickedButton()!=reset)return;capture=choose.clickedButton()==reset;
    }
    if(!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id())return;
    if(capture){
        if(repo_.sequence()!="rebase"||!repo_.head_ref().empty()){QMessageBox::information(this,tr("没有活动变基回执"),tr("先在真实变基中断时记录回执。此前未记录的已结束操作，无法凭当前尖端判定完成或猜测旧提交。"));return;}
        rebaseCompletionReceipt_.Clear();rebaseAbortReceipt_.Clear();gitdock::v1::Request r;r.mutable_rebase_completion_capture()->set_tree_id(tree);queue({Kind::RebaseCompletionCapture,std::move(r)});
    }else{gitdock::v1::Request r;auto *q=r.mutable_rebase_completion_review();q->set_tree_id(tree);q->set_receipt_id(rebaseCompletionReceipt_.receipt_id());queue({Kind::RebaseCompletionReview,std::move(r)});}
}
void MainWindow::showRebaseCompletionReceipt(const gitdock::v1::RebaseCompletionCaptureQuery &q,const gitdock::v1::RebaseCompletionReceipt &v){
    const auto oid=[](const std::string &s){return (s.size()==40||s.size()==64)&&s.find_first_not_of("0123456789abcdef")==std::string::npos;};
    if(!v.has_query()||v.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||v.receipt_id().size()!=32||!v.active_merge_backend()||!v.private_graph_verified()||v.write_allowed()||!oid(v.original_oid())||!oid(v.onto_oid())||!oid(v.old_base_oid())||v.observed_detached_oid()!=repo_.head_oid()||v.branch().rfind("refs/heads/",0)!=0){offline(tr("实际回执核验失败，不会执行变基"));return;}
    rebaseCompletionReceipt_=v;
    QMessageBox info(QMessageBox::Information,tr("已记录实际变基现场"),tr("原分支：%1\n原尖端：%2\n旧基底：%3\n目标基底：%4\n此回执只用于当前核心会话中的实际终态复核。可在外部处理已授权的变基，再回到同一工作树核对。未进行任何写入。").arg(qs(v.branch()),qs(v.original_oid()),qs(v.old_base_oid()),qs(v.onto_oid())),QMessageBox::Close,this);
    info.setObjectName("rebaseCompletionCaptured");info.setTextFormat(Qt::PlainText);info.exec();
}
void MainWindow::showRebaseCompletionReview(const gitdock::v1::RebaseCompletionReviewQuery &q,const gitdock::v1::RebaseCompletionReview &v){
    const auto &p=rebaseCompletionReceipt_;
    const bool done=v.status()=="completed_observed";
    if(!v.has_query()||v.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||p.receipt_id()!=q.receipt_id()||v.branch()!=p.branch()||v.original_oid()!=p.original_oid()||v.onto_oid()!=p.onto_oid()||v.old_base_oid()!=p.old_base_oid()||v.write_allowed()||(!done&&v.status()!="not_completed")||v.terminal_verified()!=done||v.other_refs_unchanged()!=done||v.index_matches_new_tip()!=done||v.comparison_available()!=v.has_comparison()||(done?(v.new_oid().size()!=p.original_oid().size()||v.new_oid()==v.original_oid()||v.new_oid().find_first_not_of("0123456789abcdef")!=std::string::npos):(!v.new_oid().empty()||v.comparison_available()))){offline(tr("终态回读不一致；未判定完成"));return;}
    if(!done){QMessageBox::information(this,tr("尚未证实完成"),tr("变基仍在进行，或旧尖端未变化。没有完成结论。无任何写入。"));return;}
    const auto gen=generation_;QDialog d(this);d.resize(1120,690);d.setWindowTitle(tr("实际变基完成核对 · 提交对照"));auto *l=column(&d,14);
    l->addWidget(label(tr("原分支：%1\n旧尖端：%2\n新尖端：%3\n目标基底：%4\n实际完成日志、原生祖先关系与新尖端索引核对通过；其他本地引用（含远程跟踪引用）未变化。未连接远程。").arg(qs(v.branch()),qs(v.original_oid()),qs(v.new_oid()),qs(v.onto_oid())),"info"));
    if(v.retained_stopped_oid_marker())l->addWidget(label(tr("原停止提交的 REBASE_HEAD 指针仍由 Git 保留；活动序列已结束，未删除该指针。"),"info"));
    auto *rows=new QTableWidget(v.comparison_available()?v.comparison().pairs_size():0,3,&d);rows->setObjectName("rebaseCompletionPairs");rows->setHorizontalHeaderLabels({tr("旧提交"),tr("新提交"),tr("补丁关系")});rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setSelectionBehavior(QAbstractItemView::SelectRows);rows->setSelectionMode(QAbstractItemView::SingleSelection);rows->horizontalHeader()->setStretchLastSection(true);l->addWidget(rows);
    auto *diff=new QTextEdit(&d);diff->setObjectName("rebaseCompletionDiff");diff->setReadOnly(true);l->addWidget(diff);
    if(v.comparison_available()){
        const auto &cmp=v.comparison();
        if(!cmp.has_query()||cmp.query().tree_id()!=q.tree_id()||cmp.query().left_base()!=p.old_base_oid()||cmp.query().left_tip()!=p.original_oid()||cmp.query().right_base()!=p.onto_oid()||cmp.query().right_tip()!=v.new_oid()){offline(tr("补丁范围不一致；未展示"));return;}
        for(int i=0;i<cmp.pairs_size();++i){const auto &pair=cmp.pairs(i);rows->setItem(i,0,new QTableWidgetItem(qs(pair.left_oid())));rows->setItem(i,1,new QTableWidgetItem(qs(pair.right_oid())));rows->setItem(i,2,new QTableWidgetItem(pair.relation()=="="?tr("补丁等价"):pair.relation()=="!"?tr("补丁内容调整"):pair.relation()=="<"?tr("旧侧未匹配"):tr("新侧未匹配")));}
        connect(rows,&QTableWidget::currentCellChanged,&d,[&](int row,int,int,int){if(row<0||row>=cmp.pairs_size())return;const auto &pair=cmp.pairs(row);QStringList lines;for(const auto &f:v.files())if(f.old_oid()==pair.left_oid()&&f.new_oid()==pair.right_oid()){lines<<tr("旧提交受影响文件：");for(const auto &path:f.old_paths())lines<<qs(path);lines<<tr("新提交受影响文件：");for(const auto &path:f.new_paths())lines<<qs(path);}lines<<tr("实际补丁差异：");for(const auto &line:pair.difference())lines<<qs(line);if(pair.truncated())lines<<tr("差异超过显示预算，已截断");diff->setPlainText(lines.join("\n"));});
        if(rows->rowCount())rows->selectRow(0);
    }else{diff->setPlainText(tr("旧范围或对照证明不可用；仍显示已核验的新尖端。不猜测旧新映射。"));}
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *refresh=buttons->addButton(tr("刷新实际日志"),QDialogButtonBox::ActionRole);connect(refresh,&QPushButton::clicked,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(buttons);
    if(d.exec()==QDialog::Accepted&&hasRepo_&&!active_&&gen==generation_&&q.tree_id()==repo_.tree_id())openTrusted(authorizedPath_);
}
