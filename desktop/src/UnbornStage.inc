// Ordinary unborn new-file workflow. The UI never opens file contents;
// only the exact typed IPC preview exposes bounded sanitized rows.
bool MainWindow::unbornStageSelectionMatches(const gitdock::v1::RawWorktreePrepareQuery &q) const{
    return hasRepo_&&!repo_.bare()&&repo_.head_oid().empty()&&repo_.head_ref()=="refs/heads/main"&&pages_->currentWidget()==workspacePage_&&
        q.tree_id()==repo_.tree_id()&&q.staged_snapshot_id()==stagedList_.snapshot_id()&&stagedList_.tree_id()==repo_.tree_id()&&stagedList_.head_oid().empty();
}
void MainWindow::openUnbornStage(){
#if defined(Q_OS_LINUX)
    if(!unbornStageOpen_->isEnabled()||active_)return;
    const auto gen=generation_;
    const auto file=QFileDialog::getOpenFileName(this,tr("明确选择尚未暂存的新根目录文件"),qs(repo_.root()));
    if(file.isEmpty()||active_||gen!=generation_)return;
    const QFileInfo info(file);const auto root=QDir(qs(repo_.root())).absolutePath();
    if(info.absolutePath()!=root||info.isSymLink()||!info.isFile()){setStatus(tr("仅支持当前未出生仓库根目录中的安全新文件。"));return;}
    gitdock::v1::RawWorktreePrepareQuery selection;selection.set_tree_id(repo_.tree_id());selection.set_staged_snapshot_id(stagedList_.snapshot_id());selection.set_path_key(info.fileName().toUtf8().toStdString());
    if(!unbornStageSelectionMatches(selection))return;
    QMessageBox consent(QMessageBox::Question,tr("授权未出生新文件原始行读取"),tr("仓库：%1\n精确新文件：%2\n仅读取所选文件及适用的本地忽略规则，在固定 Git 的私有索引中核验真正空基底。不会读取其他工作文件，不写真实索引，不执行提交。").arg(visiblePath(root),info.fileName()),QMessageBox::Yes|QMessageBox::Cancel,this);
    consent.setObjectName("unbornStageReadConsent");consent.setTextFormat(Qt::PlainText);consent.setDefaultButton(QMessageBox::Cancel);
    if(consent.exec()!=QMessageBox::Yes||active_||gen!=generation_||!unbornStageSelectionMatches(selection))return;
    unbornStageReview_.reset();unbornStageConfirmed_=false;gitdock::v1::Request r;auto *q=r.mutable_unborn_stage_preview();*q->mutable_selection()=selection;q->set_explicitly_read_new_file(true);queue({Kind::UnbornStagePreview,std::move(r)});
#endif
}
void MainWindow::showUnbornStagePreview(const gitdock::v1::UnbornStagePreview &p,const gitdock::v1::UnbornStagePreviewQuery &q,quint64 id){
    using namespace gitdock::v1;
    if(!q.has_selection()||!q.explicitly_read_new_file()||!p.has_selection()||p.selection().SerializeAsString()!=q.selection().SerializeAsString()||
       p.session_id()!=id||!p.empty_base()||!p.raw_only()||p.execution_allowed()||p.total_rows()<1||p.total_rows()>200||p.lines_size()!=int(p.total_rows())){offline(tr("新文件原始预览响应不一致。"));return;}
    if(!unbornStageSelectionMatches(q.selection()))return;
    const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("未出生新文件 · 逐行暂存"));d.resize(1080,640);auto *l=column(&d);
    auto *summary=label(tr("文件：%1 · 空基底 · 工作文件 %2 行 · %3").arg(qs(q.selection().path_key())).arg(p.total_rows()).arg(p.index_present()?tr("已有其他索引记录"):tr("物理索引尚不存在")));
    summary->setObjectName("unbornStageSelectionSummary");l->addWidget(summary);
    auto *split=new QSplitter(Qt::Horizontal,&d);l->addWidget(split,1);
    auto *left=new QTableWidget(p.lines_size(),2);left->setObjectName("unbornStageRows");left->setEditTriggers(QAbstractItemView::NoEditTriggers);left->setSelectionBehavior(QAbstractItemView::SelectRows);left->setSelectionMode(QAbstractItemView::ExtendedSelection);left->setHorizontalHeaderLabels({tr("工作区行"),tr("原始脱敏内容")});left->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);split->addWidget(left);
    auto *right=new QTableWidget(0,2);right->setObjectName("unbornStageProjectedRows");right->setEditTriggers(QAbstractItemView::NoEditTriggers);right->setHorizontalHeaderLabels({tr("预计索引行"),tr("所选脱敏投影（未核验）")});right->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);split->addWidget(right);
    QSet<QString> seen;
    for(int i=0;i<p.lines_size();++i){const auto &v=p.lines(i);const auto tag=QString("%1/%2").arg(v.hunk()).arg(v.ordinal());
        if(!v.added()||v.hunk()>=p.total_rows()||v.ordinal()>=p.total_rows()||v.source_line()!=uint32_t(i+1)||seen.contains(tag)||v.display_text().size()>1024||
           (v.kind()!=PREVIEW_TEXT&&v.kind()!=PREVIEW_MASKED&&v.kind()!=PREVIEW_NON_UTF8)||(v.kind()!=PREVIEW_TEXT&&!v.display_text().empty())){offline(tr("新文件行身份不一致。"));return;}
        seen.insert(tag);const auto value=v.kind()==PREVIEW_TEXT?qs(v.display_text()):v.kind()==PREVIEW_MASKED?tr("[敏感内容已隐藏]"):tr("[非 UTF-8 内容未展示]");
        auto *a=new QTableWidgetItem(QString::number(i+1));auto *b=new QTableWidgetItem(value+(v.truncated()?tr("（截断）"):QString{}));
        if(v.truncated()||v.kind()==PREVIEW_NON_UTF8){a->setFlags(a->flags()&~Qt::ItemIsSelectable);b->setFlags(b->flags()&~Qt::ItemIsSelectable);}left->setItem(i,0,a);left->setItem(i,1,b);
    }
    auto *count=label(QString{});count->setObjectName("unbornStageSelectedCount");l->addWidget(count);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);l->addWidget(buttons);buttons->button(QDialogButtonBox::Cancel)->setDefault(true);
    auto *all=buttons->addButton(tr("全部选中可用行"),QDialogButtonBox::ActionRole);all->setObjectName("unbornStageSelectAll");
    auto *go=buttons->addButton(tr("仅预检所选行"),QDialogButtonBox::AcceptRole);go->setObjectName("unbornStageReviewRun");go->setEnabled(false);
    auto selectedRows=[&]{auto rows=left->selectionModel()->selectedRows();std::sort(rows.begin(),rows.end(),[](const auto&a,const auto&b){return a.row()<b.row();});return rows;};
    auto refresh=[&]{const auto rows=selectedRows();right->setRowCount(rows.size());for(qsizetype i=0;i<rows.size();++i){right->setItem(i,0,new QTableWidgetItem(QString::number(i+1)));right->setItem(i,1,new QTableWidgetItem(left->item(rows[i].row(),1)->text()));}
        count->setText(tr("选中 %1 / %2 行；未选 %3 行只保留在工作文件。").arg(rows.size()).arg(p.total_rows()).arg(p.total_rows()-rows.size()));go->setEnabled(!rows.isEmpty());};
    connect(left,&QTableWidget::itemSelectionChanged,&d,refresh);connect(all,&QPushButton::clicked,&d,[&]{left->clearSelection();for(int i=0;i<left->rowCount();++i)if(left->item(i,0)->flags()&Qt::ItemIsSelectable)left->selectionModel()->select(left->model()->index(i,0),QItemSelectionModel::Select|QItemSelectionModel::Rows);});
    connect(go,&QPushButton::clicked,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);refresh();
    if(d.exec()!=QDialog::Accepted||active_||gen!=generation_||!unbornStageSelectionMatches(q.selection()))return;
    const auto rows=selectedRows();if(rows.isEmpty())return;
    Request r;auto *request=r.mutable_unborn_stage_review();auto *build=request->mutable_selection();*build->mutable_selection()=q.selection();build->set_session_id(id);build->set_total_rows(p.total_rows());build->set_confirm_private_candidate(true);
    int masked=0;for(const auto &idx:rows){const auto &v=p.lines(idx.row());if(v.truncated()||v.kind()==PREVIEW_NON_UTF8)return;masked+=v.kind()==PREVIEW_MASKED;auto *edit=build->add_selected();edit->set_hunk(v.hunk());edit->set_added(true);edit->set_ordinal(v.ordinal());}
    if(masked){QMessageBox m(QMessageBox::Question,tr("授权遮盖行原始字节"),tr("%1 条遮盖行只在精确选区中保留其原字节，不显示敏感内容。").arg(masked),QMessageBox::Yes|QMessageBox::Cancel,this);m.setObjectName("unbornStageMaskedConsent");m.setDefaultButton(QMessageBox::Cancel);if(m.exec()!=QMessageBox::Yes)return;build->set_confirm_masked_rows(true);}
    QMessageBox object(QMessageBox::Question,tr("授权独立新对象候选预检"),tr("仅在私有原生仓库构建并验证所选行；若源对象尚不存在，允许私有生成一个候选 blob，尚不写入源。"),QMessageBox::Yes|QMessageBox::Cancel,this);object.setObjectName("unbornStageNewBlobReviewConsent");object.setDefaultButton(QMessageBox::Cancel);
    if(object.exec()!=QMessageBox::Yes||active_||gen!=generation_||!unbornStageSelectionMatches(q.selection()))return;request->set_explicitly_review_real_stage(true);request->set_explicitly_review_new_blob(true);queue({Kind::UnbornStageReview,std::move(r)});
}
void MainWindow::showUnbornStageReview(const gitdock::v1::UnbornStageReview &x,const gitdock::v1::OrdinaryStagePublicationReviewQuery &q){
    using namespace gitdock::v1;
    if(!x.has_review()||!q.has_selection()||!q.selection().has_selection()){offline(tr("未出生候选响应不一致。"));return;}
    const auto &v=x.review();const auto &build=q.selection();
    if(!v.has_selection()||v.selection().SerializeAsString()!=build.selection().SerializeAsString()||v.session_id()!=build.session_id()||v.plan_id().size()!=32||!v.head_oid().empty()||!v.old_index_oid().empty()||
       !x.empty_base()||!v.private_index_verified()||!v.raw_only()||v.source_candidate_exists()==v.new_blob_required()||v.selected_edits()!=uint32_t(build.selected_size())||
       v.selected_edits()+v.unselected_edits()!=build.total_rows()||v.candidate_oid().size()!=(repo_.object_format()=="sha256"?64u:40u)||v.candidate_oid().find_first_not_of("0123456789abcdef")!=std::string::npos||
       x.result_lines()!=v.selected_edits()||x.candidate_rows_size()!=int(x.result_lines())||x.result_bytes()==0){offline(tr("未出生原生候选响应不一致。"));return;}
    if(!unbornStageSelectionMatches(v.selection()))return;const auto gen=generation_;unbornStageReview_=v;unbornStageConfirmed_=false;
    QDialog d(this);d.setWindowTitle(tr("未出生实际暂存 · 独立候选"));d.resize(900,620);auto *l=column(&d);
    auto *summary=label(tr("原生候选：%1\n索引 %2 行 · 工作文件保留 %3 行 · 未选 %4 行\n其他原始索引条目 %5 · 实际源索引仍未写入。").arg(qs(v.candidate_oid())).arg(x.result_lines()).arg(build.total_rows()).arg(v.unselected_edits()).arg(x.other_index_records_verified()));summary->setObjectName("unbornStageCandidateSummary");l->addWidget(summary);
    auto *table=new QTableWidget(x.candidate_rows_size(),2);table->setObjectName("unbornStageCandidateRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("验证后索引行"),tr("脱敏候选")});table->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);l->addWidget(table,1);
    for(int i=0;i<x.candidate_rows_size();++i){const auto &row=x.candidate_rows(i);if(row.line_number()!=uint32_t(i+1)||row.display_text().size()>1024||(row.kind()!=PREVIEW_TEXT&&row.kind()!=PREVIEW_MASKED&&row.kind()!=PREVIEW_NON_UTF8)||(row.kind()!=PREVIEW_TEXT&&!row.display_text().empty())){offline(tr("候选显示行不一致。"));return;}
        table->setItem(i,0,new QTableWidgetItem(QString::number(i+1)));table->setItem(i,1,new QTableWidgetItem(row.kind()==PREVIEW_TEXT?qs(row.display_text()):tr("[敏感或不可显示内容已隐藏]")));}
    auto *vault=new QLineEdit;vault->setObjectName("unbornStageVault");vault->setPlaceholderText(tr("空的仓库外私有 0700 备份目录"));l->addWidget(vault);
    auto *browse=button(tr("选择私有备份目录"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&d,[&]{const auto path=QFileDialog::getExistingDirectory(&d,tr("选择空私有目录"));if(!path.isEmpty())vault->setText(path);});
    auto *consent=new QCheckBox(tr("授权独立持久备份：原索引或其缺失状态、所选原文件与候选原字节（可能包含敏感数据）"));consent->setObjectName("unbornStageBackupConsent");l->addWidget(consent);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *go=b->addButton(tr("独立持久备份"),QDialogButtonBox::AcceptRole);go->setObjectName("unbornStageBackupRun");b->button(QDialogButtonBox::Cancel)->setDefault(true);go->setEnabled(false);l->addWidget(b);
    auto enable=[&]{go->setEnabled(consent->isChecked()&&!vault->text().isEmpty());};connect(consent,&QCheckBox::toggled,&d,[&](bool){enable();});connect(vault,&QLineEdit::textChanged,&d,[&](const QString&){enable();});connect(go,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||active_||gen!=generation_||!unbornStageSelectionMatches(v.selection())||!consent->isChecked())return;
    Request req;auto *next=req.mutable_unborn_stage_backup();next->set_tree_id(v.selection().tree_id());next->set_plan_id(v.plan_id());next->set_vault_directory(utf8(vault->text()));next->set_explicitly_create_backup(true);next->set_explicitly_recheck_selected(true);queue({Kind::UnbornStageBackup,std::move(req)});
}
void MainWindow::showUnbornStageBackup(const gitdock::v1::OrdinaryStagePublicationBackup &v,const gitdock::v1::OrdinaryStagePublicationBackupQuery &q){
    using namespace gitdock::v1;
    if(!unbornStageReview_||!q.explicitly_create_backup()||!q.explicitly_recheck_selected()||!v.independently_verified()||v.tree_id()!=q.tree_id()||v.plan_id()!=q.plan_id()||v.plan_id()!=unbornStageReview_->plan_id()||v.vault_directory()!=q.vault_directory()||v.receipt_digest().size()!=32||v.backup_digest().size()!=32||v.challenge().size()!=32||v.backup_relative_path().empty()||v.receipt_relative_path().empty()){offline(tr("未出生持久备份响应不一致。"));return;}
    const auto review=*unbornStageReview_;if(!unbornStageSelectionMatches(review.selection()))return;const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("未出生实际暂存 · 最终确认"));d.resize(820,380);auto *l=column(&d);
    l->addWidget(label(tr("备份：%1/%2\n已验证候选：%3\n实际索引未写入，HEAD 仍未出生；不会创建提交。").arg(visiblePath(qs(v.vault_directory())),qs(v.backup_relative_path()),qs(review.candidate_oid()))));
    auto *consent=new QCheckBox(tr("只发布精确选中的行到真实索引，不改工作文件、不提交、不扩大选区"));consent->setObjectName("unbornStageFinalConsent");l->addWidget(consent);
    auto *blob=new QCheckBox(tr("授权唯一的新原生 blob；失败可能保留未引用对象，不清理、不重试"));blob->setObjectName("unbornStageNewBlobFinalConsent");blob->setVisible(review.new_blob_required());l->addWidget(blob);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *go=b->addButton(tr("最终确认实际选行暂存"),QDialogButtonBox::AcceptRole);go->setObjectName("unbornStageConfirmRun");go->setEnabled(false);b->button(QDialogButtonBox::Cancel)->setDefault(true);l->addWidget(b);
    auto enable=[&]{go->setEnabled(consent->isChecked()&&(!review.new_blob_required()||blob->isChecked()));};connect(consent,&QCheckBox::toggled,&d,[&](bool){enable();});connect(blob,&QCheckBox::toggled,&d,[&](bool){enable();});connect(go,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||active_||gen!=generation_||!unbornStageSelectionMatches(review.selection())||unbornStageConfirmed_||!consent->isChecked()||(review.new_blob_required()&&!blob->isChecked()))return;
    QMessageBox final(QMessageBox::Warning,tr("确认真实未出生索引修改"),tr("仅写所选原始行；如索引原来不存在，只允许原子新建，不覆盖其他结果。不创建提交、不修改工作文件、不联网。任何未知状态均保留回执，不重试。"),QMessageBox::Yes|QMessageBox::Cancel,this);final.setObjectName("unbornStageFinalConfirm");final.setDefaultButton(QMessageBox::Cancel);
    if(final.exec()!=QMessageBox::Yes||active_||gen!=generation_||!unbornStageSelectionMatches(review.selection()))return;
    unbornStageConfirmed_=true;Request req;auto *next=req.mutable_unborn_stage_confirm();next->set_tree_id(v.tree_id());next->set_plan_id(v.plan_id());next->set_receipt_digest(v.receipt_digest());next->set_challenge(v.challenge());next->set_explicitly_confirmed(true);next->set_explicitly_recheck_selected(true);next->set_explicitly_publish_new_blob(review.new_blob_required());queue({Kind::UnbornStageConfirm,std::move(req)});
}
void MainWindow::showUnbornStageStatus(const gitdock::v1::OrdinaryStagePublicationStatus &v,const std::string &tree,const std::string &plan){
    using namespace gitdock::v1;
    if(!unbornStageReview_||!unbornStageConfirmed_||v.tree_id()!=tree||v.plan_id()!=plan||plan!=unbornStageReview_->plan_id()||v.index_only()==unbornStageReview_->new_blob_required()||
       (!unbornStageReview_->new_blob_required()&&(v.new_blob_may_exist()||v.new_blob_verified()))){offline(tr("实际未出生暂存结果不一致，保留回执，不重试。"));return;}
    const bool done=v.phase()==ORDINARY_STAGE_PUBLICATION_PHASE_COMPLETED;
    if(done&&(!v.durable_backup_verified()||!v.readback_verified()||!v.working_file_retained()||v.verified_candidate_oid()!=unbornStageReview_->candidate_oid()||
        (unbornStageReview_->new_blob_required()&&(!v.new_blob_may_exist()||!v.new_blob_verified())))){offline(tr("实际未出生暂存结果未证实；不重试。"));return;}
    QDialog d(this);d.setWindowTitle(tr("未出生实际选行暂存结果"));d.resize(820,340);auto *l=column(&d);
    auto *state=label(done?tr("实际索引已独立读回，精确选区已暂存；原工作文件完整保留，HEAD 仍未出生。\n已验证对象：%1").arg(qs(v.verified_candidate_oid())):
        tr("结果未完成或未知：保留持久备份及回执，不自动重试。%1").arg(v.new_blob_may_exist()?tr("源对象可能已创建。"):QString{}));state->setObjectName("unbornStageResult");l->addWidget(state);
    auto *close=button(done?tr("关闭并检查暂存内容"):tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::accept);const auto gen=generation_;d.exec();
    unbornStageReview_.reset();unbornStageConfirmed_=false;
    if(done&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==tree&&repo_.head_oid().empty()){pages_->setCurrentWidget(workspacePage_);loadStaged();}
}
