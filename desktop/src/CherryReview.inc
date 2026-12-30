void MainWindow::queryCherryReview(){
    if(!hasRepo_||active_||repo_.head_oid().empty())return;
    if(pages_->currentWidget()!=historyPage_){leavePreview();pages_->setCurrentWidget(historyPage_);}
    const auto tree=repo_.tree_id();const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("补丁等价检查"));auto *l=column(&d);auto *up=new QComboBox(&d);auto *target=new QComboBox(&d);up->setObjectName("cherryUpstreamChoice");target->setObjectName("cherryTargetChoice");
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
    const auto gen=generation_;QDialog d(this);d.setWindowTitle(tr("补丁匹配"));d.resize(1260,690);auto *l=column(&d,16);
    l->addWidget(label(tr("补丁等价检查 · 固定提交"),"title"));auto *scope=label(tr("上游：%1\n待检查：%2\n- 找到等价补丁；+ 未找到。等价补丁不代表提交 ID 相同；不会自动拣选。").arg(qs(q.upstream_oid()),qs(q.target_oid())),"cherryFixedScope");scope->setTextFormat(Qt::PlainText);l->addWidget(scope);
    auto *split=new QSplitter(Qt::Horizontal,&d);split->setChildrenCollapsible(false);l->addWidget(split,1);auto *rows=new QWidget(split);auto *rl=column(rows,8);int equivalent=0;for(const auto &v:r.rows())equivalent+=v.equivalent();rl->addWidget(label(tr("补丁匹配 · %1 条 · 等价 %2 / 未匹配 %3").arg(r.rows_size()).arg(equivalent).arg(r.rows_size()-equivalent),"cherryMatchCounts"));
    auto *t=new QTableWidget(r.rows_size(),3,rows);t->setObjectName("cherryMatchRows");t->setHorizontalHeaderLabels({tr("完整提交 ID"),tr("标记"),tr("提交说明")});t->setEditTriggers(QAbstractItemView::NoEditTriggers);t->setSelectionBehavior(QAbstractItemView::SelectRows);t->setSelectionMode(QAbstractItemView::SingleSelection);reviewPathTable(t);t->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);t->setColumnWidth(0,360);t->setColumnWidth(1,180);
    for(int i=0;i<r.rows_size();++i){const auto &v=r.rows(i);auto *id=new QTableWidgetItem(qs(v.oid()));id->setToolTip(qs(v.oid()));t->setItem(i,0,id);auto *mark=new QTableWidgetItem(v.equivalent()?tr("- 已找到等价补丁"):tr("+ 未找到等价补丁"));mark->setBackground(QColor(v.equivalent()?"#e5f5e9":"#edf3ff"));t->setItem(i,1,mark);t->setItem(i,2,new QTableWidgetItem(qs(v.subject())));}rl->addWidget(t,1);split->addWidget(rows);
    auto *options=new QWidget(split);auto *ol=column(options,8);ol->addWidget(label(tr("比较选项"),"title"));auto *filter=new QCheckBox(tr("仅看未应用项"),options);filter->setObjectName("cherryOnlyUnmatched");auto *subject=new QCheckBox(tr("显示提交说明"),options);subject->setChecked(true);ol->addWidget(filter);ol->addWidget(subject);
    auto *selected=label(tr("尚未选择提交"),"cherrySelectedMatch");selected->setTextFormat(Qt::PlainText);ol->addWidget(selected);ol->addWidget(label(r.rows_size()?tr("根据补丁内容判定，不推断提交 ID 相同、远端实时状态或已自动拣选。未匹配仅表示本次范围内未找到。" ):tr("本次固定范围无可显示的非合并候选提交。"),"info"));ol->addStretch(1);split->addWidget(options);split->setSizes({850,350});
    auto *b=new QDialogButtonBox(QDialogButtonBox::Close,&d);b->button(QDialogButtonBox::Close)->setText(tr("关闭"));auto *open=b->addButton(tr("查看待应用提交"),QDialogButtonBox::ActionRole);open->setObjectName("cherryOpenSelectedMatch");open->setProperty("primary",true);open->setEnabled(false);
    auto selectedRow=[&]{int i=t->currentRow();return i>=0&&i<r.rows_size()&&!t->isRowHidden(i)&&!t->selectedItems().isEmpty()?i:-1;};
    auto refresh=[&]{const int i=selectedRow();open->setEnabled(i>=0);open->setText(i>=0&&r.rows(i).equivalent()?tr("查看等价提交"):tr("查看待应用提交"));selected->setText(i<0?tr("尚未选择提交"):tr("所选完整提交：%1\n%2%3").arg(qs(r.rows(i).oid()),r.rows(i).equivalent()?tr("找到等价补丁"):tr("未找到等价补丁"),subject->isChecked()?QStringLiteral("\n")+qs(r.rows(i).subject()):QString()));};
    connect(filter,&QCheckBox::toggled,&d,[&](bool v){t->clearSelection();for(int i=0;i<r.rows_size();++i)t->setRowHidden(i,v&&r.rows(i).equivalent());refresh();});connect(subject,&QCheckBox::toggled,&d,[&](bool v){t->setColumnHidden(2,!v);refresh();});connect(t,&QTableWidget::itemSelectionChanged,&d,refresh);
    QString chosen;auto choose=[&]{const int i=selectedRow();if(i>=0){chosen=qs(r.rows(i).oid());d.accept();}};connect(open,&QPushButton::clicked,&d,choose);connect(t,&QTableWidget::cellDoubleClicked,&d,[&](int,int){choose();});connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(b);
    if(d.exec()==QDialog::Accepted&&hasRepo_&&!active_&&gen==generation_&&q.tree_id()==repo_.tree_id()&&pages_->currentWidget()==historyPage_&&!chosen.isEmpty())openListedDetail(chosen);
}
