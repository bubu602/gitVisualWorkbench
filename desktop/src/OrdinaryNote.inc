// Explicit first default note: no existing ref overwrite or generic notes command.
void MainWindow::prepareOrdinaryNote(const gitdock::v1::CommitNote &n){
    if(!hasRepo_||active_||!n.notes_tip().empty()||!n.blob_oid().empty()||n.tree_id()!=repo_.tree_id()||n.oid()!=repo_.head_oid())return;
    const auto gen=generation_;QDialog d(this);d.resize(860,620);d.setWindowTitle(tr("首次默认提交注释 · 独立备份"));
    auto *l=column(&d,16);l->addWidget(label(tr("目标：%1\n仅创建 refs/notes/commits；原提交、HEAD、索引、工作区不变；不推送，不覆盖已有注释。").arg(qs(n.oid())),"info"));
    auto *note=new QTextEdit(&d);note->setObjectName("ordinaryNoteDraft");note->setAcceptRichText(false);note->setPlaceholderText(tr("注释原文，保留换行与空格，最多 4096 UTF-8 字节"));l->addWidget(note,1);
    auto *form=new QFormLayout;auto *name=new QLineEdit;name->setObjectName("ordinaryNoteAuthorName");form->addRow(tr("明确注释作者"),name);
    auto *email=new QLineEdit;email->setObjectName("ordinaryNoteAuthorEmail");form->addRow(tr("明确注释邮箱"),email);
    auto *backup=new QLineEdit;backup->setReadOnly(true);auto *pick=new QPushButton(tr("选择 GDA"));auto *br=new QWidget;auto *bl=new QHBoxLayout(br);bl->setContentsMargins(0,0,0,0);bl->addWidget(backup,1);bl->addWidget(pick);form->addRow(tr("已核验备份"),br);
    auto *manifest=new QLineEdit;form->addRow(tr("备份清单 SHA-256"),manifest);auto *sha=new QLineEdit;form->addRow(tr("归档 SHA-256"),sha);
    auto *vault=new QLineEdit;vault->setReadOnly(true);auto *choose=new QPushButton(tr("选择空私有目录"));auto *vr=new QWidget;auto *vl=new QHBoxLayout(vr);vl->setContentsMargins(0,0,0,0);vl->addWidget(vault,1);vl->addWidget(choose);form->addRow(tr("仓库外空 0700 保管目录"),vr);l->addLayout(form);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *plan=buttons->addButton(tr("独立恢复与注释复核"),QDialogButtonBox::AcceptRole);plan->setObjectName("ordinaryNotePrepare");buttons->button(QDialogButtonBox::Cancel)->setDefault(true);l->addWidget(buttons);
    auto digest=[](const QString &s){auto v=utf8(s);return v.size()==64&&v.find_first_not_of("0123456789abcdef")==std::string::npos;};
    auto valid=[&]{plan->setEnabled(!note->toPlainText().trimmed().isEmpty()&&utf8(note->toPlainText()).size()<=4096&&!name->text().isEmpty()&&!email->text().isEmpty()&&!backup->text().isEmpty()&&!vault->text().isEmpty()&&digest(manifest->text())&&digest(sha->text()));};
    connect(note,&QTextEdit::textChanged,&d,valid);for(auto *e:{name,email,manifest,sha})connect(e,&QLineEdit::textChanged,&d,valid);
    connect(pick,&QPushButton::clicked,&d,[&]{const auto p=QFileDialog::getOpenFileName(&d,tr("选择已有持久备份"),{},tr("GitDock 备份 (*.gda)"));if(!p.isEmpty())backup->setText(p);valid();});
    connect(choose,&QPushButton::clicked,&d,[&]{const auto p=QFileDialog::getExistingDirectory(&d,tr("选择仓库外的现有空 0700 私有目录"));if(!p.isEmpty())vault->setText(p);valid();});
    connect(plan,&QPushButton::clicked,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);valid();
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=n.tree_id()||repo_.head_oid()!=n.oid()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_ordinary_note_prepare();q->set_tree_id(n.tree_id());q->set_target_oid(n.oid());q->set_note(utf8(note->toPlainText()));q->set_author_name(utf8(name->text()));q->set_author_email(utf8(email->text()));q->set_backup_path(utf8(backup->text()));q->set_manifest_digest(utf8(manifest->text()));q->set_archive_sha256(utf8(sha->text()));q->set_vault_path(utf8(vault->text()));q->set_explicitly_first_default_note(true);q->set_explicit_backup_and_vault(true);queue({Kind::OrdinaryNotePrepare,std::move(r)});
}
void MainWindow::showOrdinaryNotePlan(const gitdock::v1::OrdinaryNotePrepare &q,const gitdock::v1::OrdinaryNotePlan &p){
    auto oid=[&](const std::string &s){return s.size()==q.target_oid().size()&&s.find_first_not_of("0123456789abcdef")==std::string::npos;};
    if(p.tree_id()!=q.tree_id()||p.tree_id()!=repo_.tree_id()||p.target_oid()!=q.target_oid()||p.target_oid()!=repo_.head_oid()||!p.independently_restored()||!p.source_unchanged()||!oid(p.candidate_notes_oid())||!oid(p.candidate_tree_oid())||!oid(p.note_blob_oid())||p.plan_id().size()!=32||p.receipt_digest().size()!=32||p.challenge().size()!=32||p.note_sha256()!=QCryptographicHash::hash(QByteArray::fromStdString(q.note()),QCryptographicHash::Sha256).toStdString()){
        offline(tr("注释计划绑定或原文摘要不一致；不要重试。"));return;}
    const auto gen=generation_;QMessageBox dialog(QMessageBox::Question,tr("确认首次默认注释"),tr("独立恢复已核验。只允许新增三个已验证对象及 refs/notes/commits。\n目标 %1\n候选注释提交 %2\n注释对象 %3\n不会覆盖、推送或修改原提交。状态未知不自动重试。").arg(qs(p.target_oid()),qs(p.candidate_notes_oid()),qs(p.note_blob_oid())),QMessageBox::Yes|QMessageBox::No,this);dialog.setTextFormat(Qt::PlainText);dialog.setDefaultButton(QMessageBox::No);
    if(dialog.exec()!=QMessageBox::Yes||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=q.tree_id()||repo_.head_oid()!=q.target_oid()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *a=r.mutable_ordinary_note_confirm();a->set_tree_id(p.tree_id());a->set_target_oid(p.target_oid());a->set_candidate_notes_oid(p.candidate_notes_oid());a->set_plan_id(p.plan_id());a->set_receipt_digest(p.receipt_digest());a->set_challenge(p.challenge());a->set_explicitly_confirmed(true);queue({Kind::OrdinaryNoteConfirm,std::move(r)});
}
void MainWindow::showOrdinaryNoteResult(const gitdock::v1::OrdinaryNoteConfirm &q,const gitdock::v1::OrdinaryNoteResult &p){
    const bool done=p.state()=="completed";if(!p.has_query()||p.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||p.task_id()<=0||(!done&&p.state()!="unknown")||p.source_unchanged_except_notes_and_objects()!=done||p.independently_readback_verified()!=done||
        (done?(p.verified_notes_oid()!=q.candidate_notes_oid()||p.verified_blob_oid().size()!=q.target_oid().size()||p.verified_blob_oid().find_first_not_of("0123456789abcdef")!=std::string::npos):(!p.verified_notes_oid().empty()||!p.verified_blob_oid().empty()))){offline(tr("默认注释结果不明；检查实际引用，不要重复执行。"));return;}
    QMessageBox dialog(done?QMessageBox::Information:QMessageBox::Warning,tr("默认注释 · 实际回读"),done?tr("注释引用已创建并独立回读。原提交不变。\n%1\n任务 %2").arg(qs(p.verified_notes_oid())).arg(p.task_id()):tr("任务 %1 状态未知。保留备份与新对象，检查实际引用，不要自动重试。").arg(p.task_id()),QMessageBox::Close,this);dialog.setTextFormat(Qt::PlainText);dialog.exec();
    if(done&&hasRepo_&&!active_&&repo_.tree_id()==q.tree_id()){gitdock::v1::Request r;auto *n=r.mutable_commit_note();n->set_tree_id(q.tree_id());n->set_oid(q.target_oid());queue({Kind::CommitNote,std::move(r)});}
}


// Existing default note conflict. This draft stays only in this MainWindow
// instance and never becomes a source-write plan or a persistent audit field.
void MainWindow::reviewExistingNote(const gitdock::v1::CommitNote &n,bool verified,bool identical){
    if(!hasRepo_||active_||n.tree_id()!=repo_.tree_id()||qs(n.oid())!=detailOid_||n.notes_tip().empty()||n.blob_oid().empty()||pages_->currentWidget()!=historyPage_)return;
    const auto gen=generation_;QDialog d(this);d.resize(920,560);d.setWindowTitle(tr("已有默认注释 · 原文与草稿对照"));
    auto *l=column(&d,16);auto *status=label(verified?(n.masked()?tr("原注释已独立核验；敏感内容隐藏，不能比较相同性。"):identical?tr("原文与草稿字节相同；不会覆盖。"):tr("原文与草稿不同；已核验原注释，不会覆盖。")):tr("已有注释；需要独立复核原引用和注释对象。默认禁止覆盖。"),"title");
    status->setObjectName("existingNoteCompareStatus");status->setTextFormat(Qt::PlainText);status->setWordWrap(true);l->addWidget(status);
    auto *ids=label(tr("目标提交：%1\n默认注释引用：%2\n原注释对象：%3").arg(qs(n.oid()),qs(n.notes_tip()),qs(n.blob_oid())),"info");ids->setTextFormat(Qt::PlainText);ids->setWordWrap(true);l->addWidget(ids);
    auto *split=new QSplitter(Qt::Horizontal,&d);auto *left=new QWidget(split);auto *ll=column(left);ll->addWidget(label(tr("原注释（只读）"),"section"));
    auto *original=new QTextEdit(left);original->setObjectName("existingNoteOriginal");original->setReadOnly(true);original->setPlainText(n.masked()?tr("敏感注释已隐藏。"):qs(n.text()));ll->addWidget(original,1);
    auto *right=new QWidget(split);auto *rl=column(right);rl->addWidget(label(tr("你的草稿（仅本次会话）"),"section"));
    auto *draft=new QTextEdit(right);draft->setObjectName("existingNoteDraft");draft->setAcceptRichText(false);draft->setPlaceholderText(tr("保留空格与换行，最多 4096 UTF-8 字节"));
    if(existingNoteDraftTree_==n.tree_id()&&existingNoteDraftOid_==n.oid())draft->setPlainText(existingNoteDraft_);rl->addWidget(draft,1);
    split->addWidget(left);split->addWidget(right);split->setSizes({430,430});l->addWidget(split,1);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *compare=buttons->addButton(tr("独立复核原文与草稿（只读）"),QDialogButtonBox::AcceptRole);compare->setObjectName("existingNoteCompareRun");
    auto *discard=buttons->addButton(tr("丢弃本次草稿"),QDialogButtonBox::DestructiveRole);discard->setObjectName("existingNoteDiscardDraft");
    auto *blockedWrite=buttons->addButton(tr("覆盖原注释（未授权）"),QDialogButtonBox::ActionRole);blockedWrite->setObjectName("existingNoteOverwriteBlocked");blockedWrite->setEnabled(false);
    buttons->button(QDialogButtonBox::Close)->setDefault(true);l->addWidget(buttons);
    auto valid=[&]{const auto s=utf8(draft->toPlainText());compare->setEnabled(!draft->toPlainText().trimmed().isEmpty()&&s.size()<=4096);};
    connect(draft,&QTextEdit::textChanged,&d,[&]{valid();if(verified)status->setText(tr("草稿已修改，旧比较结果失效；请重新复核。"));});valid();
    connect(compare,&QPushButton::clicked,&d,&QDialog::accept);connect(discard,&QPushButton::clicked,&d,[&]{d.done(43);});connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    const auto choice=d.exec();
    if(!hasRepo_||generation_!=gen||n.tree_id()!=repo_.tree_id()||qs(n.oid())!=detailOid_||pages_->currentWidget()!=historyPage_)return;
    if(choice==43){if(existingNoteDraftTree_==n.tree_id()&&existingNoteDraftOid_==n.oid()){existingNoteDraftTree_.clear();existingNoteDraftOid_.clear();existingNoteDraft_.clear();}return;}
    existingNoteDraftTree_=n.tree_id();existingNoteDraftOid_=n.oid();existingNoteDraft_=draft->toPlainText();
    if(choice!=QDialog::Accepted||active_||!compare->isEnabled())return;
    gitdock::v1::Request r;auto *q=r.mutable_existing_note_compare();q->set_tree_id(n.tree_id());q->set_target_oid(n.oid());q->set_expected_notes_tip(n.notes_tip());q->set_expected_blob_oid(n.blob_oid());q->set_draft(utf8(existingNoteDraft_));q->set_explicitly_compare_only(true);queue({Kind::ExistingNoteCompare,std::move(r)});
}
void MainWindow::showExistingNoteCompare(const gitdock::v1::ExistingNoteCompareQuery &q,const gitdock::v1::ExistingNoteCompareResult &v){
    if(q.tree_id()!=repo_.tree_id()||qs(q.target_oid())!=detailOid_||q.tree_id()!=existingNoteDraftTree_||q.target_oid()!=existingNoteDraftOid_||q.draft()!=utf8(existingNoteDraft_)||
       v.tree_id()!=q.tree_id()||v.target_oid()!=q.target_oid()||v.notes_tip()!=q.expected_notes_tip()||v.blob_oid()!=q.expected_blob_oid()||v.draft_sha256()!=QCryptographicHash::hash(QByteArray::fromStdString(q.draft()),QCryptographicHash::Sha256).toStdString()||
       !v.native_original_verified()||!v.source_unchanged()||v.overwrite_allowed()||v.comparison_available()==v.original_masked()||
       (v.original_masked()?(!v.original_text().empty()||v.identical()):(v.identical()!=(v.original_text()==q.draft())))){
        setStatus(tr("已有注释复核结果不匹配；草稿保留，未覆盖。"));return;
    }
    gitdock::v1::CommitNote n;n.set_tree_id(v.tree_id());n.set_oid(v.target_oid());n.set_notes_tip(v.notes_tip());n.set_blob_oid(v.blob_oid());n.set_masked(v.original_masked());n.set_text(v.original_text());
    reviewExistingNote(n,true,v.identical());
}
