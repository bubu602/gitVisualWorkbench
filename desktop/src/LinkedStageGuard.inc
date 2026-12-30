// FLOW-09 read-only linked scope, real stage-request blocker.
void MainWindow::requestLinkedStagePreview(){
    if(!hasRepo_||active_||repo_.bare()||repo_.git_dir()==repo_.common_dir())return;
    const auto tree=repo_.tree_id();QDialog d(this);d.setWindowTitle(tr("关联工作树 · 原始选行预览"));d.resize(780,340);auto *l=column(&d);
    auto *path=new QLineEdit;path->setObjectName("linkedStagePath");path->setPlaceholderText(tr("当前关联工作树中的精确跟踪文件相对路径"));l->addWidget(path);
    auto *consent=new QCheckBox(tr("明确允许读取此路径的有限原始索引与工作文件字节"));consent->setObjectName("linkedStageRawConsent");l->addWidget(consent);
    l->addWidget(label(tr("仅严格 Linux 关联工作树原始字节对照，不表示通用 Git 状态。关联工作树实际暂存写入尚不支持；请求只核查当前工作树占用并阻止执行，不删除锁、不重放。")));
    auto *run=button(tr("查看可选差异行"));run->setObjectName("linkedStagePreviewRun");run->setEnabled(false);l->addWidget(run);
    auto update=[&]{run->setEnabled(consent->isChecked()&&!path->text().isEmpty());};
    connect(path,&QLineEdit::textChanged,&d,[&](const QString &){update();});connect(consent,&QCheckBox::toggled,&d,[&](bool){update();});connect(run,&QPushButton::clicked,&d,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||!consent->isChecked())return;
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request req;auto *q=req.mutable_linked_stage_preview();q->set_tree_id(tree);
    const auto k=path->text().toUtf8();q->set_path_key(k.constData(),size_t(k.size()));q->set_explicitly_read_selected(true);queue({Kind::LinkedStagePreview,std::move(req)});
}
void MainWindow::showLinkedStagePreview(const gitdock::v1::LinkedStagePreview &p){
    using namespace gitdock::v1;
    QDialog d(this);d.setWindowTitle(tr("关联工作树 · 索引 → 工作文件（只读）"));d.resize(1000,610);auto *l=column(&d);
    l->addWidget(label(tr("原始索引对象：%1。仅当前工作树精确选区，实际暂存写入未开放。点击请求会检查此工作树索引锁，保持阻止，不创建写入计划。").arg(qs(p.index_oid()))));
    auto *table=new QTableWidget(p.lines_size(),4);table->setObjectName("linkedStageRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::ExtendedSelection);
    table->setHorizontalHeaderLabels({tr("块"),tr("侧"),tr("原行号"),tr("脱敏内容")});table->horizontalHeader()->setSectionResizeMode(3,QHeaderView::Stretch);l->addWidget(table,1);
    QSet<QString> seen;
    for(int i=0;i<p.lines_size();++i){const auto &r=p.lines(i);const auto id=QStringLiteral("%1/%2/%3").arg(r.hunk()).arg(r.added()).arg(r.ordinal());
        if(r.hunk()>=p.total_rows()||r.ordinal()>=p.total_rows()||seen.contains(id)||!r.source_line()||r.source_line()>100000||r.display_text().size()>1024||
            (r.kind()!=PREVIEW_TEXT&&r.kind()!=PREVIEW_MASKED&&r.kind()!=PREVIEW_NON_UTF8)||(r.kind()!=PREVIEW_TEXT&&!r.display_text().empty())){offline(tr("关联工作树选区响应无效"));return;}
        seen.insert(id);QString value=r.kind()==PREVIEW_TEXT?qs(r.display_text()):r.kind()==PREVIEW_MASKED?tr("[敏感内容已隐藏]"):tr("[非 UTF-8 内容未展示]");
        if(r.truncated())value+=tr("（截断）");if(r.escaped_controls())value+=tr("（控制字符转义）");
        const QStringList cells={QString::number(r.hunk()+1),r.added()?tr("+"):tr("−"),QString::number(r.source_line()),value};
        for(int j=0;j<4;++j){auto *item=new QTableWidgetItem(cells[j]);if(r.kind()==PREVIEW_NON_UTF8||r.truncated())item->setFlags(item->flags()&~Qt::ItemIsSelectable);table->setItem(i,j,item);}
    }
    auto *mask=new QCheckBox(tr("明确选择已遮盖的行（不显示其原始内容）"));mask->setObjectName("linkedStageMaskConsent");l->addWidget(mask);
    auto *run=button(tr("请求选行暂存（占用检查，阻止写入）"));run->setObjectName("linkedStageRequestRun");run->setEnabled(false);l->addWidget(run);
    auto update=[&]{auto rows=table->selectionModel()->selectedRows();bool valid=!rows.isEmpty();for(const auto &idx:rows)
        if(!(table->item(idx.row(),0)->flags()&Qt::ItemIsSelectable)||(p.lines(idx.row()).kind()==PREVIEW_MASKED&&!mask->isChecked()))valid=false;run->setEnabled(valid);};
    connect(table,&QTableWidget::itemSelectionChanged,&d,update);connect(mask,&QCheckBox::toggled,&d,[&](bool){update();});connect(run,&QPushButton::clicked,&d,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=p.tree_id()||!run->isEnabled())return;
    gitdock::v1::Request req;auto *q=req.mutable_linked_stage_guard();q->set_tree_id(p.tree_id());q->set_path_key(p.path_key());q->set_preview_id(p.preview_id());q->set_total_rows(p.total_rows());q->set_explicitly_request_stage(true);q->set_confirm_masked_rows(mask->isChecked());
    for(const auto &idx:table->selectionModel()->selectedRows()){const auto &r=p.lines(idx.row());auto *e=q->add_selected();e->set_hunk(r.hunk());e->set_added(r.added());e->set_ordinal(r.ordinal());}
    queue({Kind::LinkedStageGuard,std::move(req)});
}
