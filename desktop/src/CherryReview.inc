void MainWindow::queryCherryReview(){
    if(!hasRepo_||active_||repo_.head_oid().empty())return;
    if(pages_->currentWidget()!=historyPage_){leavePreview();pages_->setCurrentWidget(historyPage_);}
    const auto tree=repo_.tree_id();const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("补丁等价检查"));auto *l=column(&d);auto *up=new QComboBox(&d);auto *target=new QComboBox(&d);
    for(auto *combo:{up,target}){combo->setEditable(true);for(const auto &b:repo_.branches())combo->addItem(qs(b.name())+"  "+qs(b.oid()),qs(b.oid()));combo->addItem(qs(repo_.head_oid()),qs(repo_.head_oid()));}
    target->setCurrentIndex(target->count()-1);
    l->addWidget(label(tr("上游（选择固定本地分支或输入完整提交 ID）")));l->addWidget(up);l->addWidget(label(tr("待检查分支")));l->addWidget(target);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel,&d);l->addWidget(b);connect(b,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    auto oid=[](QComboBox *c){return c->currentIndex()>=0&&c->currentText()==c->itemText(c->currentIndex())?c->currentData().toString():c->currentText();};
    gitdock::v1::Request r;auto *q=r.mutable_cherry_review();q->set_tree_id(tree);q->set_upstream_oid(utf8(oid(up)));q->set_target_oid(utf8(oid(target)));queue({Kind::CherryReview,std::move(r)});
}
void MainWindow::showCherryReview(const gitdock::v1::CherryReviewQuery &q,const gitdock::v1::CherryReview &r){
    auto valid=[this](const std::string&s){return s.size()==(repo_.object_format()=="sha256"?64u:40u)&&s.find_first_not_of("0123456789abcdef")==std::string::npos;};
    if(!r.has_query()||r.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||r.rows_size()>100){offline(tr("补丁等价响应不一致"));return;}
    QSet<QString> seen;for(const auto &v:r.rows()){if(!valid(v.oid())||seen.contains(qs(v.oid()))){offline(tr("补丁等价条目不一致"));return;}seen.insert(qs(v.oid()));}
    if(pages_->currentWidget()!=historyPage_)return;
    const auto gen=generation_;QDialog d(this);d.setWindowTitle(tr("补丁匹配"));d.resize(1000,600);auto *l=column(&d);
    l->addWidget(label(tr("上游：%1\n待检查：%2\n- 找到等价补丁；+ 未找到。等价补丁不代表提交 ID 相同；不会自动拣选。").arg(qs(q.upstream_oid()),qs(q.target_oid()))));
    auto *filter=new QCheckBox(tr("仅看未应用项"),&d);auto *subject=new QCheckBox(tr("显示提交说明"),&d);subject->setChecked(true);l->addWidget(filter);l->addWidget(subject);
    auto *t=new QTableWidget(r.rows_size(),3,&d);t->setHorizontalHeaderLabels({tr("提交"),tr("标记"),tr("提交说明")});t->setEditTriggers(QAbstractItemView::NoEditTriggers);t->setSelectionBehavior(QAbstractItemView::SelectRows);t->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);
    for(int i=0;i<r.rows_size();++i){const auto &v=r.rows(i);t->setItem(i,0,new QTableWidgetItem(qs(v.oid())));t->setItem(i,1,new QTableWidgetItem(v.equivalent()?tr("- 已找到等价补丁"):tr("+ 未找到等价补丁")));t->setItem(i,2,new QTableWidgetItem(qs(v.subject())));}l->addWidget(t);
    connect(filter,&QCheckBox::toggled,&d,[&](bool v){t->clearSelection();for(int i=0;i<r.rows_size();++i)t->setRowHidden(i,v&&r.rows(i).equivalent());});connect(subject,&QCheckBox::toggled,&d,[&](bool v){t->setColumnHidden(2,!v);});
    auto *b=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *open=b->addButton(tr("查看待应用提交"),QDialogButtonBox::ActionRole);connect(open,&QPushButton::clicked,&d,[&]{if(t->currentRow()>=0&&!t->isRowHidden(t->currentRow())&&!t->selectedItems().isEmpty())d.accept();});connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(b);
    if(d.exec()==QDialog::Accepted&&hasRepo_&&!active_&&gen==generation_&&q.tree_id()==repo_.tree_id()&&pages_->currentWidget()==historyPage_&&t->currentRow()>=0)openListedDetail(qs(r.rows(t->currentRow()).oid()));
}
