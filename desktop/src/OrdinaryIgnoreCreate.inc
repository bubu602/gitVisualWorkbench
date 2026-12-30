// GD218 actual unborn missing-only shared ignore rule. Existing editor remains
// explicitly a separate generated exercise; no automatic staging.
void MainWindow::openOrdinaryIgnoreCreate(){
    if(!hasRepo_||active_||!repo_.head_oid().empty()||repo_.head_ref()!="refs/heads/main")return;
    const auto gen=generation_;const auto tree=repo_.tree_id();auto root=qs(repo_.root());
#ifdef Q_OS_WIN
    // Rust's canonicalize returns an extended-length Windows path. Qt's
    // chooser reports ordinary Qt paths. Convert only the trusted core root,
    // not arbitrary device/UNC/alias input; retain exact direct identity.
    root=QDir::fromNativeSeparators(root);
    if(root.startsWith("//?/"))root=root.mid(4);
    if(!QRegularExpression("^[A-Za-z]:/").match(root).hasMatch()||
        QDir::cleanPath(root)!=root||QFileInfo(root).isSymLink()||
        !QFileInfo(root).isDir()||QFileInfo(root).canonicalFilePath()!=root){
        setStatus(tr("当前仓库根路径无法核对；未创建规则。"));return;
    }
#endif
    QDialog d(this);d.setObjectName("ordinaryIgnoreCreateDialog");d.setWindowTitle(tr("创建共享 .gitignore · 真实未出生仓库"));d.resize(760,470);auto *l=column(&d,16);
    l->addWidget(label(tr("仅首次创建共享规则；选中真实根文件生成一条字面路径规则。已跟踪文件仍受跟踪，不自动暂存任何文件或删除跟踪。"),"info"));
    auto *path=new QLineEdit;path->setObjectName("ordinaryIgnoreLiteralPath");path->setReadOnly(true);l->addWidget(path);
    auto *pick=button(tr("选择实际根文件"));pick->setObjectName("ordinaryIgnorePickFile");l->addWidget(pick);auto *rule=new QPlainTextEdit;rule->setObjectName("ordinaryIgnoreExactRule");rule->setReadOnly(true);rule->setMaximumHeight(75);l->addWidget(rule);
    auto *local=new QCheckBox(tr("本机排除规则（当前不支持）"));local->setEnabled(false);l->addWidget(local);
    auto *stage=new QCheckBox(tr("保存后暂存（须另行复核；此操作不暂存）"));stage->setObjectName("ordinaryIgnoreStageBlocked");stage->setEnabled(false);l->addWidget(stage);
    auto *retainHook=new QCheckBox(tr("仅保留精确已审计 commit-msg 钩子（不执行；拒绝任意其他钩子）"));retainHook->setObjectName("ordinaryIgnoreAuditedHookConsent");l->addWidget(retainHook);
    auto *vault=new QLineEdit;vault->setObjectName("ordinaryIgnoreVault");vault->setReadOnly(true);l->addWidget(vault);
    auto *choose=button(tr("选择仓库外现有空 0700 私有备份目录"));choose->setObjectName("ordinaryIgnorePickVault");l->addWidget(choose);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *review=buttons->addButton(tr("备份并独立预演"),QDialogButtonBox::ActionRole);review->setObjectName("ordinaryIgnorePrepare");review->setEnabled(false);buttons->button(QDialogButtonBox::Cancel)->setDefault(true);l->addWidget(buttons);
    const auto valid=[&]{const auto name=path->text();return !name.isEmpty()&&!vault->text().isEmpty();};
    connect(pick,&QPushButton::clicked,&d,[&]{QFileDialog chooser(&d,tr("选择仓库根目录内真实文件"),root);chooser.setObjectName("ordinaryIgnoreFilePicker");chooser.setFileMode(QFileDialog::ExistingFile);chooser.setAcceptMode(QFileDialog::AcceptOpen);const auto selected=chooser.exec()==QDialog::Accepted&&chooser.selectedFiles().size()==1?chooser.selectedFiles().first():QString{};if(selected.isEmpty())return;const QFileInfo f(selected);const auto name=f.fileName();if(f.absolutePath()!=root||name.size()>80||name.startsWith('.')||name.startsWith('-')||!QRegularExpression("^[A-Za-z0-9._-]+$").match(name).hasMatch()||name.endsWith(".lock",Qt::CaseInsensitive))return;
#ifdef Q_OS_WIN
        // Do not accept a same-named foreign or reparse/alias target. The
        // chooser can only draft a literal direct existing regular leaf;
        // native writer authorization and all subsequent rechecks remain.
        if(f.isSymLink()||!f.isFile()||QFileInfo(root).isSymLink()||
            QFileInfo(root).canonicalFilePath()!=root||
            QFileInfo(f.absolutePath()).canonicalFilePath()!=root||
            f.canonicalFilePath()!=QDir(root).filePath(name))return;
#endif
        path->setText(name);rule->setPlainText("/"+name+"\n");review->setEnabled(valid());});
    connect(choose,&QPushButton::clicked,&d,[&]{QFileDialog chooser(&d,tr("选择仓库外现有空 0700 私有目录"));chooser.setObjectName("ordinaryIgnoreVaultPicker");chooser.setFileMode(QFileDialog::Directory);chooser.setOption(QFileDialog::ShowDirsOnly,true);chooser.setAcceptMode(QFileDialog::AcceptOpen);const auto selected=chooser.exec()==QDialog::Accepted&&chooser.selectedFiles().size()==1?chooser.selectedFiles().first():QString{};if(!selected.isEmpty()){vault->setText(selected);review->setEnabled(valid());}});
    connect(review,&QPushButton::clicked,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!valid()||!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id())return;
    ordinaryIgnoreAuditedHook_=retainHook->isChecked();gitdock::v1::Request r;auto *q=r.mutable_ordinary_ignore_create_prepare();q->set_tree_id(tree);q->set_literal_path(utf8(path->text()));q->set_vault_path(utf8(vault->text()));q->set_explicitly_approve_vault(true);q->set_missing_shared_only(true);queue({Kind::OrdinaryIgnoreCreatePrepare,std::move(r)});
}
void MainWindow::showOrdinaryIgnoreCreatePlan(const gitdock::v1::OrdinaryIgnoreCreatePrepare &q,const gitdock::v1::OrdinaryIgnoreCreatePlan &v){
    if(!v.has_query()||v.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||!repo_.head_oid().empty()||v.plan_id().size()!=32||v.receipt_digest().size()!=32||v.challenge().size()!=32||v.backup_digest().size()!=32||!v.independent_absence_restore()||!v.private_match_verified()||!v.index_unchanged()||v.exact_rule()!="/"+q.literal_path()+"\n"){offline(tr("共享规则预演不一致，不要重试"));return;}
    const auto gen=generation_;QMessageBox confirm(QMessageBox::Question,tr("确认首次创建共享规则"),tr("实际规则：%1\n%2\n缺失状态与原始索引已经独立恢复核验。只创建缺失的 .gitignore；现有文件不会覆盖。不会自动暂存、移除跟踪或写入 Git 元数据。取消保留备份。").arg(qs(v.exact_rule()),v.selected_tracked()?tr("当前文件已在索引中；规则命中但仍受跟踪。"):tr("当前文件未被跟踪；规则命中。")),QMessageBox::Yes|QMessageBox::No,this);
    confirm.setObjectName("ordinaryIgnoreFinalConfirm");confirm.setDefaultButton(QMessageBox::No);confirm.setTextFormat(Qt::PlainText);
    if(confirm.exec()!=QMessageBox::Yes||!hasRepo_||active_||gen!=generation_||q.tree_id()!=repo_.tree_id())return;
    gitdock::v1::Request r;auto *x=r.mutable_ordinary_ignore_create_confirm();x->set_tree_id(q.tree_id());x->set_plan_id(v.plan_id());x->set_receipt_digest(v.receipt_digest());x->set_challenge(v.challenge());x->set_explicitly_confirmed(true);x->set_missing_shared_only(true);queue({Kind::OrdinaryIgnoreCreateConfirm,std::move(r)});
}
void MainWindow::showOrdinaryIgnoreCreateResult(const gitdock::v1::OrdinaryIgnoreCreateConfirm &q,const gitdock::v1::OrdinaryIgnoreCreateResult &v){
    const bool done=v.status()=="completed";if(!v.has_query()||v.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||(!done&&v.status()!="unknown")||v.confirmed_created()!=done||v.only_shared_rule_added()!=done||v.real_match_verified()!=done||(done&&!v.backup_retained())||(done?v.result_digest().size()!=32:!v.result_digest().empty())){offline(tr("规则创建结果不明；检查实际文件和备份，不要重复执行"));return;}
    QMessageBox b(done?QMessageBox::Information:QMessageBox::Warning,tr("共享规则实际回读"),done?tr("已首次创建 .gitignore，实际 Git 命中核验通过。%1\n索引未变化，备份保留。").arg(v.selected_tracked()?tr("选中文件仍受跟踪。"):tr("选中文件已被规则忽略。")):tr("写入结果未知。检查实际文件及备份，不要自动重试。"),QMessageBox::Close,this);b.setObjectName("ordinaryIgnoreActualResult");b.setTextFormat(Qt::PlainText);b.exec();if(done&&hasRepo_&&!active_&&q.tree_id()==repo_.tree_id())openTrusted(authorizedPath_);
}
