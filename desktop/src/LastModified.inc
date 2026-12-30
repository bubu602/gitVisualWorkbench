void MainWindow::queryLastModified(){
    if(!hasRepo_||active_||repo_.head_oid().empty())return;
    if(pages_->currentWidget()!=historyPage_){leavePreview();pages_->setCurrentWidget(historyPage_);}
    auto tree=repo_.tree_id();auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("最近修改时间"));auto *l=column(&d);
    auto *oid=new QLineEdit(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_,&d);
    auto *dir=new QLineEdit(&d);dir->setPlaceholderText(tr("根目录留空，例如 src"));
    auto *rec=new QCheckBox(tr("递归目录"),&d);rec->setChecked(true);auto *dirs=new QCheckBox(tr("显示目录对象"),&d);
    l->addWidget(label(tr("固定修订起点（完整提交 ID）")));l->addWidget(oid);l->addWidget(label(tr("目录")));l->addWidget(dir);l->addWidget(rec);l->addWidget(dirs);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel,&d);l->addWidget(b);
    connect(b,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||tree!=repo_.tree_id()||gen!=generation_||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_last_modified();q->set_tree_id(tree);q->set_oid(utf8(oid->text()));auto path=dir->text();if(path.endsWith('/'))path.chop(1);q->set_directory(utf8(path));q->set_recursive(rec->isChecked());q->set_directories(dirs->isChecked());queue({Kind::LastModified,std::move(r)});
}
void MainWindow::showLastModified(const gitdock::v1::LastModifiedQuery &q,const gitdock::v1::LastModifiedResult &r){
    auto validOid=[this](const std::string&s){return s.size()==(repo_.object_format()=="sha256"?64u:40u)&&s.find_first_not_of("0123456789abcdef")==std::string::npos;};
    if(!r.has_query()||r.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||r.rows_size()>100||(r.path_missing()&&r.rows_size())){offline(tr("最近修改响应不一致"));return;}
    QSet<QString> seen;for(const auto &row:r.rows()){
        auto path=qs(row.path_key());
        if(path.isEmpty()||seen.contains(path)||!row.has_revision()||!validOid(row.revision().oid())||(!q.directory().empty()&&row.path_key().compare(0,q.directory().size()+1,q.directory()+"/")!=0)){offline(tr("最近修改条目不一致"));return;}seen.insert(path);
    }
    if(pages_->currentWidget()!=historyPage_)return;
    auto gen=generation_;QDialog d(this);d.resize(1100,620);d.setWindowTitle(tr("最近修改时间"));auto *l=column(&d);
    l->addWidget(label(tr("固定版本：%1\n目录：%2\n通过固定提交的历史查询得到，不使用磁盘修改时间。").arg(qs(q.oid()),qs(q.directory()))));
    if(r.path_missing())l->addWidget(label(tr("当前固定版本没有此目录，请改选历史版本。")));
    auto *t=new QTableWidget(r.rows_size(),4,&d);t->setHorizontalHeaderLabels({tr("文件"),tr("最后提交"),tr("作者"),tr("提交时间")});t->setEditTriggers(QAbstractItemView::NoEditTriggers);t->setSelectionBehavior(QAbstractItemView::SelectRows);
    t->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);for(int i=0;i<r.rows_size();++i){const auto &v=r.rows(i);t->setItem(i,0,new QTableWidgetItem(qs(v.display_path())));t->setItem(i,1,new QTableWidgetItem(qs(v.revision().oid())));t->setItem(i,2,new QTableWidgetItem(qs(v.revision().author())));t->setItem(i,3,new QTableWidgetItem(qs(v.revision().committed_at())));}l->addWidget(t);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *open=b->addButton(tr("查看提交"),QDialogButtonBox::ActionRole);auto *retry=b->addButton(tr("改选版本或目录"),QDialogButtonBox::ActionRole);int action=0;
    connect(open,&QPushButton::clicked,&d,[&]{if(t->currentRow()>=0){action=1;d.accept();}});connect(retry,&QPushButton::clicked,&d,[&]{action=2;d.accept();});connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(b);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||repo_.tree_id()!=q.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(action==1&&t->currentRow()<r.rows_size())openListedDetail(qs(r.rows(t->currentRow()).revision().oid()));else if(action==2)queryLastModified();
}
void MainWindow::queryHistoricalChanges(){
    if(!hasRepo_||active_||repo_.head_oid().empty())return;
    if(pages_->currentWidget()!=historyPage_){leavePreview();pages_->setCurrentWidget(historyPage_);}
    const auto tree=repo_.tree_id();const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("历史文件变更"));auto *l=column(&d);auto *id=new QLineEdit(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_,&d);
    auto *path=new QLineEdit(&d);path->setObjectName("historicalChangesPath");path->setPlaceholderText(tr("路径；留空为全部"));auto *count=new QComboBox(&d);count->setObjectName("historicalChangesLimit");for(int n:{3,5,10,30})count->addItem(QString::number(n),n);
    auto *del=new QCheckBox(tr("仅查看删除"),&d);del->setObjectName("historicalChangesDeletions");l->addWidget(label(tr("固定提交 ID")));l->addWidget(id);l->addWidget(path);l->addWidget(label(tr("最近非合并提交数")));l->addWidget(count);l->addWidget(del);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel,&d);l->addWidget(b);connect(b,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_historical_changes();q->set_tree_id(tree);q->set_oid(utf8(id->text()));auto p=path->text();if(p.endsWith('/'))p.chop(1);q->set_path(utf8(p));q->set_limit(count->currentData().toUInt());q->set_deletions_only(del->isChecked());queue({Kind::HistoricalChanges,std::move(r)});
}
void MainWindow::showHistoricalChanges(const gitdock::v1::HistoricalChangesQuery &q,const gitdock::v1::HistoricalChanges &r){
    auto valid=[this](const std::string&s){return s.size()==(repo_.object_format()=="sha256"?64u:40u)&&s.find_first_not_of("0123456789abcdef")==std::string::npos;};
    if(!r.has_query()||r.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||!valid(q.oid())||q.limit()==0||q.limit()>30||r.rows_size()>200){offline(tr("历史变更响应不一致"));return;}
    QSet<QPair<QByteArray,QByteArray>> seen;QSet<QByteArray> commits;
    for(const auto &v:r.rows()){
        const auto key=qMakePair(QByteArray::fromStdString(v.commit_oid()),QByteArray::fromStdString(v.path_key()));
        if(!valid(v.commit_oid())||(!v.parent_oid().empty()&&(!valid(v.parent_oid())||v.parent_oid()==v.commit_oid()))||
            v.path_key().empty()||v.path_key().size()>4096||v.path_key().find('\0')!=std::string::npos||
            (!q.path().empty()&&v.path_key()!=q.path()&&v.path_key().compare(0,q.path().size()+1,q.path()+"/")!=0)||
            (v.status()!="A"&&v.status()!="M"&&v.status()!="D"&&v.status()!="T")||(q.deletions_only()&&v.status()!="D")||seen.contains(key)){
            offline(tr("历史变更条目不一致"));return;}
        seen.insert(key);commits.insert(key.first);
    }
    if(commits.size()>q.limit()){offline(tr("历史变更提交数量与固定范围不一致"));return;}
    if(pages_->currentWidget()!=historyPage_)return;
    const auto gen=generation_;QDialog d(this);d.setWindowTitle(tr("历史文件变更（日志兼容视图）"));d.resize(1100,650);auto *l=column(&d);
    auto *compat=label(tr("日志兼容查询（不调用旧 whatchanged，也不需要它存在）。实际以固定提交范围内的 git log --no-merges 和逐提交 diff-tree 查询。"));compat->setObjectName("historicalChangesCompatibility");l->addWidget(compat);
    auto *scope=label(tr("固定提交：%1\n最近非合并提交上限：%2 · 路径：%3 · 状态：%4")
        .arg(qs(q.oid())).arg(q.limit()).arg(q.path().empty()?tr("全部"):visiblePath(qs(q.path())),q.deletions_only()?tr("仅删除"):tr("全部变更")));
    scope->setObjectName("historicalChangesScope");l->addWidget(scope);
    auto *commands=label(tr("实际固定选项：git --literal-pathspecs log -z --no-merges --max-count=%1 --no-show-signature --no-notes --no-decorate（固定提交格式）\n逐提交：git --literal-pathspecs diff-tree --root --no-commit-id -r --name-status -z --no-renames --no-textconv --no-ext-diff；均使用上方选择范围和字面路径。").arg(q.limit()));
    commands->setObjectName("historicalChangesQueryOptions");l->addWidget(commands);
    auto *t=new QTableWidget(r.rows_size(),3,&d);t->setObjectName("historicalChangesRows");t->setHorizontalHeaderLabels({tr("提交"),tr("文件"),tr("状态")});t->setEditTriggers(QAbstractItemView::NoEditTriggers);t->setSelectionBehavior(QAbstractItemView::SelectRows);t->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);
    QStringList observed;
    for(int i=0;i<r.rows_size();++i){const auto &v=r.rows(i);t->setItem(i,0,new QTableWidgetItem(qs(v.commit_oid())));t->setItem(i,1,new QTableWidgetItem(qs(v.display_path())));t->setItem(i,2,new QTableWidgetItem(qs(v.status())));
        observed<<tr("%1 · 父版本 %2 · %3 · %4").arg(qs(v.commit_oid()),v.parent_oid().empty()?tr("无"):qs(v.parent_oid()),qs(v.status()),qs(v.display_path()));}l->addWidget(t,1);
    // Retained typed rows, not a fresh Git invocation or unfiltered stdout.
    auto *raw=new QTextEdit(&d);raw->setObjectName("historicalChangesObservedRows");raw->setReadOnly(true);raw->setPlainText(observed.join('\n'));raw->hide();l->addWidget(raw,1);
    auto *view=button(tr("查看已核对记录（不重跑）"));view->setObjectName("historicalChangesObservedToggle");l->addWidget(view);
    connect(view,&QPushButton::clicked,&d,[raw]{raw->setVisible(!raw->isVisible());});
    auto *b=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *parent=b->addButton(tr("查看父版本"),QDialogButtonBox::ActionRole);parent->setEnabled(false);connect(t,&QTableWidget::itemSelectionChanged,&d,[&]{parent->setEnabled(t->currentRow()>=0&&!r.rows(t->currentRow()).parent_oid().empty());});connect(parent,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(b);
    if(d.exec()==QDialog::Accepted&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==q.tree_id()&&pages_->currentWidget()==historyPage_&&t->currentRow()>=0&&!r.rows(t->currentRow()).parent_oid().empty())openListedDetail(qs(r.rows(t->currentRow()).parent_oid()));
}
