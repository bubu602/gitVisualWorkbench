// GD002 true strict ordinary selected-line unstage, independent route.
void MainWindow::queryOrdinaryUnstageLines(bool fresh){
    if(!hasRepo_||active_||repo_.bare())return;
    if(!fresh&&ordinaryUnstageLinesReview_.tree_id()==repo_.tree_id()&&!ordinaryUnstageLinesReview_.plan_id().empty()){
        if(ordinaryUnstageLinesConfirmed_){queryOrdinaryUnstageLinesStatus();return;}
        if(ordinaryUnstageLinesBackup_.independently_verified()){showOrdinaryUnstageLinesBackup(ordinaryUnstageLinesBackup_);return;}
        showOrdinaryUnstageLinesReview(ordinaryUnstageLinesReview_);return;
    }
    const auto tree=repo_.tree_id();QDialog d(this);d.setWindowTitle(tr("选行取消暂存 · 精确文件"));d.resize(780,350);auto *l=column(&d);
    auto *path=new QLineEdit;path->setObjectName("ordinaryUnstageLinesPath");path->setPlaceholderText(tr("已有暂存差异的精确普通文件路径"));l->addWidget(path);
    auto *consent=new QCheckBox(tr("明确允许读取此精确路径的有限原始 HEAD、索引与工作文件字节"));consent->setObjectName("ordinaryUnstageLinesRawConsent");l->addWidget(consent);
    l->addWidget(label(tr("仅严格 Linux 固定 Git，原始索引 → HEAD 方向，完整有限文本差异 2–200 行。实际源仓库尚不写入；只可生成已存在对象的私有候选，不会回退整文件。")));
    auto *run=button(tr("读取可选差异行"));run->setObjectName("ordinaryUnstageLinesPreviewRun");run->setEnabled(false);l->addWidget(run);
    auto update=[&]{run->setEnabled(consent->isChecked()&&!path->text().isEmpty());};
    connect(consent,&QCheckBox::toggled,&d,[&](bool){update();});connect(path,&QLineEdit::textChanged,&d,[&](const QString &){update();});connect(run,&QPushButton::clicked,&d,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||!consent->isChecked())return;
    ordinaryUnstageLinesReview_.Clear();ordinaryUnstageLinesBackup_.Clear();ordinaryUnstageLinesConfirmed_=false;
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request req;auto *q=req.mutable_ordinary_unstage_lines_preview();q->set_tree_id(tree);
    const auto b=path->text().toUtf8();q->set_path_key(b.constData(),size_t(b.size()));q->set_explicitly_read_selected(true);queue({Kind::OrdinaryUnstageLinesPreview,std::move(req)});
}
void MainWindow::showOrdinaryUnstageLinesPreview(const gitdock::v1::OrdinaryUnstageLinesPreview &p){
    using namespace gitdock::v1;
    QDialog d(this);d.setWindowTitle(tr("索引 → HEAD · 选择取消暂存行"));d.resize(1020,650);auto *l=column(&d);
    auto *info=label(tr("文件：%1\n索引：%2\nHEAD blob：%3\n选择要从索引移除的旧暂存行，或从 HEAD 恢复的行；未选保留。不可全选，不会转为整个文件操作。").arg(qs(p.display_path()),qs(p.old_index_oid()),qs(p.head_blob_oid())));l->addWidget(info);
    auto *table=new QTableWidget(p.lines_size(),4);table->setObjectName("ordinaryUnstageLinesRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::ExtendedSelection);
    table->setHorizontalHeaderLabels({tr("块"),tr("取消暂存方向"),tr("原行号"),tr("脱敏内容")});table->horizontalHeader()->setSectionResizeMode(3,QHeaderView::Stretch);l->addWidget(table,1);
    QSet<QString> seen;
    for(int i=0;i<p.lines_size();++i){const auto &r=p.lines(i);const auto id=QStringLiteral("%1/%2/%3").arg(r.hunk()).arg(r.added()).arg(r.ordinal());
        if(r.hunk()>=p.total_rows()||r.ordinal()>=p.total_rows()||seen.contains(id)||!r.source_line()||r.source_line()>100000||r.display_text().size()>1024||
            (r.kind()!=PREVIEW_TEXT&&r.kind()!=PREVIEW_MASKED&&r.kind()!=PREVIEW_NON_UTF8)||(r.kind()!=PREVIEW_TEXT&&!r.display_text().empty())){offline(tr("取消暂存选行身份无效"));return;}
        seen.insert(id);QString value=r.kind()==PREVIEW_TEXT?qs(r.display_text()):r.kind()==PREVIEW_MASKED?tr("[敏感内容已隐藏]"):tr("[非 UTF-8 内容未展示]");
        if(r.truncated())value+=tr("（截断）");if(r.escaped_controls())value+=tr("（控制字符转义）");
        const QStringList cells={QString::number(r.hunk()+1),r.added()?tr("+ 恢复 HEAD"):tr("− 移除索引"),QString::number(r.source_line()),value};
        for(int j=0;j<4;++j){auto *item=new QTableWidgetItem(cells[j]);if(r.kind()==PREVIEW_NON_UTF8||r.truncated())item->setFlags(item->flags()&~Qt::ItemIsSelectable);table->setItem(i,j,item);}
    }
    auto *block=button(tr("选择当前完整块"));block->setObjectName("ordinaryUnstageLinesBlock");l->addWidget(block);
    connect(block,&QPushButton::clicked,&d,[&]{int row=table->currentRow();if(row<0||row>=p.lines_size())return;auto h=p.lines(row).hunk();
        for(int i=0;i<p.lines_size();++i)if(p.lines(i).hunk()==h&&!(table->item(i,0)->flags()&Qt::ItemIsSelectable))return;
        table->clearSelection();for(int i=0;i<p.lines_size();++i)if(p.lines(i).hunk()==h)table->selectionModel()->select(table->model()->index(i,0),QItemSelectionModel::Select|QItemSelectionModel::Rows);});
    auto *mask=new QCheckBox(tr("如选中遮盖行，明确授权保留其真实字节（不显示隐藏内容）"));mask->setObjectName("ordinaryUnstageLinesMaskedConsent");l->addWidget(mask);
    auto *run=button(tr("构建精确选行私有候选"));run->setObjectName("ordinaryUnstageLinesBuildRun");run->setEnabled(false);l->addWidget(run);
    auto update=[&]{auto rows=table->selectionModel()->selectedRows();bool valid=!rows.isEmpty()&&rows.size()<p.lines_size();
        for(const auto &idx:rows)if(!(table->item(idx.row(),0)->flags()&Qt::ItemIsSelectable)||(p.lines(idx.row()).kind()==PREVIEW_MASKED&&!mask->isChecked()))valid=false;run->setEnabled(valid);};
    connect(table,&QTableWidget::itemSelectionChanged,&d,update);connect(mask,&QCheckBox::toggled,&d,[&](bool){update();});connect(run,&QPushButton::clicked,&d,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=p.tree_id()||!run->isEnabled())return;
    gitdock::v1::Request req;auto *q=req.mutable_ordinary_unstage_lines_build();q->set_tree_id(p.tree_id());q->set_preview_id(p.preview_id());q->set_total_rows(p.total_rows());q->set_confirm_private_candidate(true);q->set_confirm_masked_rows(mask->isChecked());
    for(const auto &idx:table->selectionModel()->selectedRows()){const auto &r=p.lines(idx.row());auto *e=q->add_selected();e->set_hunk(r.hunk());e->set_ordinal(r.ordinal());e->set_side(r.added()?UnstageEdit::RESTORE_HEAD:UnstageEdit::REMOVE_INDEX);}
    queue({Kind::OrdinaryUnstageLinesBuild,std::move(req)});
}
void MainWindow::showOrdinaryUnstageLinesReview(const gitdock::v1::OrdinaryUnstageLinesBuild &review){
    QDialog dialog(this);dialog.setWindowTitle(tr("选行取消暂存 · 实际私有索引候选"));dialog.resize(860,430);auto *l=column(&dialog);
    auto *status=label(tr("路径：%1\n固定 HEAD：%2\n当前暂存 blob：%3\n候选 blob：%4\n已选取消暂存 %5 行，保留 %6 个未选暂存差异行。\n候选已存在且核对；尚未执行。")
      .arg(qs(review.display_path()),qs(review.head_oid()),qs(review.old_index_oid()),qs(review.candidate_oid())).arg(review.selected_rows()).arg(review.unselected_rows()));
    status->setObjectName("ordinaryUnstageLinesReviewStatus");l->addWidget(status);
    l->addWidget(label(tr("实际 Git update-index 仅在私有索引运行；仅将所选行按固定 HEAD 反向应用，候选 blob 必须已存在，未选暂存差异保留。普通仓库尚未写入。")));
    auto *vault=new QLineEdit;vault->setObjectName("ordinaryUnstageLinesVault");vault->setPlaceholderText(tr("另选空的 0700 私有备份目录（持久存储，项目外部）"));l->addWidget(vault);
    auto *browse=button(tr("选择备份目录…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{auto p=QFileDialog::getExistingDirectory(&dialog,tr("选择空的私有持久备份目录"));if(!p.isEmpty())vault->setText(p);});
    auto *consent=new QCheckBox(tr("授权再次只读核对所选文件并持久备份原索引、HEAD/暂存/工作/候选字节及选行标识"));consent->setObjectName("ordinaryUnstageLinesBackupConsent");l->addWidget(consent);
    QString action;
    auto *backup=button(tr("创建并独立核验备份"));backup->setObjectName("ordinaryUnstageLinesBackupRun");backup->setEnabled(false);l->addWidget(backup);
    auto update=[&]{backup->setEnabled(consent->isChecked()&&!vault->text().isEmpty());};
    connect(vault,&QLineEdit::textChanged,&dialog,[&](const QString &){update();});connect(consent,&QCheckBox::toggled,&dialog,[&](bool){update();});connect(backup,&QPushButton::clicked,&dialog,[&]{action="backup";dialog.accept();});
    auto *newReview=button(tr("更换所选路径"));l->addWidget(newReview);connect(newReview,&QPushButton::clicked,&dialog,[&]{action="new";dialog.accept();});
    auto *close=button(tr("取消/返回"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=review.tree_id())return;
    if(action=="new"){queryOrdinaryUnstageLines(true);return;}
    if(action=="backup"&&consent->isChecked()){
        gitdock::v1::Request q;auto *v=q.mutable_ordinary_unstage_lines_backup();v->set_tree_id(review.tree_id());v->set_plan_id(review.plan_id());v->set_vault_directory(utf8(vault->text()));v->set_explicitly_create_backup(true);v->set_explicitly_recheck_selected(true);queue({Kind::OrdinaryUnstageLinesBackup,std::move(q)});
    }
}
void MainWindow::showOrdinaryUnstageLinesBackup(const gitdock::v1::OrdinaryUnstageBackup &backup){
    QDialog dialog(this);dialog.setWindowTitle(tr("选行取消暂存 · 持久备份核验与最终确认"));dialog.resize(890,470);auto *l=column(&dialog);
    auto *status=label(tr("目标：%1\n备份目录：%2\n完整原始索引、HEAD/旧暂存/工作/候选字节及选行标识备份：%3\n事务收据：%4\n独立原始索引解析与文件读回：已验证")
      .arg(qs(ordinaryUnstageLinesReview_.display_path()),visiblePath(qs(backup.vault_directory())),qs(backup.backup_relative_path()),qs(backup.receipt_relative_path())));
    status->setObjectName("ordinaryUnstageLinesBackupStatus");l->addWidget(status);
    l->addWidget(label(tr("最终确认才会在持有索引锁和原生 HEAD/分支验证锁时，以完整已验证候选替换索引。所选工作文件保持；无强制、无提交、无网络、无其他路径变化。若证据变化或结果未知，不重试。")));
    auto *consent=new QCheckBox(tr("确认只取消暂存该文件的已选行，并再次授权原始字节/索引核对"));consent->setObjectName("ordinaryUnstageLinesFinalConsent");l->addWidget(consent);
    auto *run=button(tr("最终确认选行取消暂存"));run->setObjectName("ordinaryUnstageLinesConfirmRun");run->setEnabled(false);l->addWidget(run);
    connect(consent,&QCheckBox::toggled,run,&QPushButton::setEnabled);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("取消（保留已创建备份）"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=backup.tree_id()||!consent->isChecked()||ordinaryUnstageLinesConfirmed_)return;
    QMessageBox final(QMessageBox::Warning,tr("确认实际索引修改"),tr("仅将精确已选行从当前暂存恢复到固定 HEAD 的对应原始字节；保留该文件未选暂存内容、工作文件和其他索引项。取消不写入。"),QMessageBox::Yes|QMessageBox::Cancel,this);
    final.setObjectName("ordinaryUnstageLinesFinalConfirm");final.setDefaultButton(QMessageBox::Cancel);
    if(final.exec()!=QMessageBox::Yes||!hasRepo_||active_||repo_.tree_id()!=backup.tree_id())return;
    ordinaryUnstageLinesConfirmed_=true;gitdock::v1::Request q;auto *v=q.mutable_ordinary_unstage_lines_confirm();v->set_tree_id(backup.tree_id());v->set_plan_id(backup.plan_id());
    v->set_receipt_digest(backup.receipt_digest());v->set_challenge(backup.challenge());v->set_explicitly_confirmed(true);v->set_explicitly_recheck_selected(true);queue({Kind::OrdinaryUnstageLinesConfirm,std::move(q)});
}
void MainWindow::queryOrdinaryUnstageLinesStatus(){
    if(!hasRepo_||active_||ordinaryUnstageLinesReview_.tree_id()!=repo_.tree_id()||ordinaryUnstageLinesReview_.plan_id().empty())return;
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;auto *v=q.mutable_ordinary_unstage_lines_status();v->set_tree_id(repo_.tree_id());v->set_plan_id(ordinaryUnstageLinesReview_.plan_id());queue({Kind::OrdinaryUnstageLinesStatus,std::move(q)});
}
void MainWindow::showOrdinaryUnstageLinesStatus(const gitdock::v1::OrdinaryUnstageStatus &status){
    using namespace gitdock::v1;
    QDialog dialog(this);dialog.setWindowTitle(tr("选行取消暂存 · 事务结果"));dialog.resize(760,350);auto *l=column(&dialog);
    auto *result=label(tr("%1\n持久备份：%2；发布读回：%3；工作文件保留：%4")
        .arg(qs(status.message()),status.durable_backup_verified()?tr("已核验"):tr("未核验"),status.readback_verified()?tr("已核验"):tr("未证实"),
             status.working_file_retained()?tr("已核验"):tr("未证实")));
    result->setObjectName("ordinaryUnstageLinesResult");l->addWidget(result);
    if(status.phase()==ORDINARY_UNSTAGE_PHASE_COMPLETED&&status.readback_verified())l->addWidget(label(tr("实际所选行已取消暂存；未选暂存行和工作文件保持，未自动提交。")));
    else l->addWidget(label(tr("如果结果未证实，须人工核对当前仓库和持久备份；没有重放入口。")));
    QString action;
    auto *refresh=button(tr("核对已记录结果"));l->addWidget(refresh);connect(refresh,&QPushButton::clicked,&dialog,[&]{action="status";dialog.accept();});
    auto *newReview=button(tr("新的独立只读复核"));l->addWidget(newReview);connect(newReview,&QPushButton::clicked,&dialog,[&]{action="new";dialog.accept();});
    auto *close=button(tr("关闭"));close->setObjectName("ordinaryUnstageLinesClose");l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=status.tree_id())return;
    if(action=="status")queryOrdinaryUnstageLinesStatus();else if(action=="new")queryOrdinaryUnstageLines(true);
}
