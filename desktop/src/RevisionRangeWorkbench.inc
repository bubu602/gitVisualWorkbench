// GD115: existing typed native revision traversal, no raw output or writer.
void MainWindow::buildRevisionRangeWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("提交遍历"),QStringLiteral("git rev-list · topo-order"));revisionRangeWorkbench_=f.page;f.page->setObjectName("revisionRangeWorkbench");
    f.conditions->addWidget(label(tr("修订范围 · 排除端 .. 包含端"),"section"));
    revisionRangeStart_=new QLineEdit("HEAD~1");revisionRangeStart_->setObjectName("revisionRangeWorkbenchStart");f.conditions->addWidget(revisionRangeStart_);
    revisionRangeEnd_=new QLineEdit("HEAD");revisionRangeEnd_->setObjectName("revisionRangeWorkbenchEnd");f.conditions->addWidget(revisionRangeEnd_);
    auto *order=new QComboBox;order->addItem(tr("拓扑顺序（本机支持）"));order->setObjectName("revisionRangeWorkbenchOrder");f.conditions->addWidget(order);
    auto *parents=new QCheckBox(tr("显示父提交"));parents->setChecked(true);parents->setEnabled(false);f.conditions->addWidget(parents);
    revisionRangeMerges_=new QCheckBox(tr("仅显示合并提交"));revisionRangeMerges_->setObjectName("revisionRangeWorkbenchMerges");f.conditions->addWidget(revisionRangeMerges_);
    f.conditions->addWidget(label(tr("固定两端，按拓扑顺序读取，每页最多20条。无效、空集合、无共同历史分别显示；不会改用全量历史。"),"info"));
    revisionRangeState_=label(tr("需要显式查询。"),"info");revisionRangeState_->setTextFormat(Qt::PlainText);revisionRangeState_->setObjectName("revisionRangeWorkbenchState");f.conditions->addWidget(revisionRangeState_);f.conditions->addStretch();
    f.results->addWidget(label(tr("提交关系 · 真实本机结果"),"section"));
    revisionRangeRows_=new QTableWidget(0,3);revisionRangeRows_->setObjectName("revisionRangeWorkbenchRows");revisionRangeRows_->setHorizontalHeaderLabels({tr("顺序"),tr("完整对象"),tr("完整父对象")});revisionRangeRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);revisionRangeRows_->setSelectionBehavior(QAbstractItemView::SelectRows);revisionRangeRows_->setSelectionMode(QAbstractItemView::SingleSelection);revisionRangeRows_->verticalHeader()->hide();revisionRangeRows_->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);revisionRangeRows_->setColumnWidth(0,65);revisionRangeRows_->setColumnWidth(1,400);revisionRangeRows_->setColumnWidth(2,400);f.results->addWidget(revisionRangeRows_,1);
    revisionRangeSelected_=new QPlainTextEdit;revisionRangeSelected_->setObjectName("revisionRangeWorkbenchSelected");revisionRangeSelected_->setReadOnly(true);revisionRangeSelected_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);revisionRangeSelected_->setFixedHeight(72);f.results->addWidget(revisionRangeSelected_);
    revisionRangeMore_=button(tr("下一页 / 追加"));revisionRangeMore_->setObjectName("revisionRangeWorkbenchMore");f.resultActions->addWidget(revisionRangeMore_);f.resultActions->addStretch();revisionRangeOpen_=button(tr("查看所选提交"),true);revisionRangeOpen_->setObjectName("revisionRangeWorkbenchOpen");f.resultActions->addWidget(revisionRangeOpen_);
    auto *preview=commandPreviewLabel(tr("git rev-list · 拓扑顺序 · 原始输出未采集"),"revisionRangeWorkbenchCommand");f.actions->addWidget(commandPreviewPane(preview,"revisionRangeWorkbenchCommandScroll"),1);revisionRangeClose_=button(tr("返回历史"));f.actions->addWidget(revisionRangeClose_);revisionRangeRun_=button(tr("读取所选范围"),true);revisionRangeRun_->setObjectName("revisionRangeWorkbenchRun");f.actions->addWidget(revisionRangeRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,revisionRangeWorkbenchNav_,pages_,f.page);
    auto changed=[this]{invalidateRevisionRangeWorkbench();updateRevisionRangeWorkbench();};connect(revisionRangeStart_,&QLineEdit::textChanged,this,changed);connect(revisionRangeEnd_,&QLineEdit::textChanged,this,changed);connect(revisionRangeMerges_,&QCheckBox::toggled,this,changed);
    connect(revisionRangeRows_,&QTableWidget::itemSelectionChanged,this,&MainWindow::updateRevisionRangeSelection);
    connect(revisionRangeRun_,&QPushButton::clicked,this,[this]{submitRevisionRangeWorkbench(false);});connect(revisionRangeMore_,&QPushButton::clicked,this,[this]{submitRevisionRangeWorkbench(true);});connect(revisionRangeClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(revisionRangeOpen_,&QPushButton::clicked,this,[this]{const int i=revisionRangeRows_->currentRow();if(!revisionRangeWorkbenchCurrent()||i<0||i>=revisionRangeRecords_.size()||revisionRangeRows_->selectedItems().isEmpty())return;const auto id=qs(revisionRangeRecords_[i].oid());setCommitFilesFocus(false);pages_->setCurrentWidget(historyPage_);openListedDetail(id);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==revisionRangeWorkbench_;if(revisionRangeVisible_&&!now)invalidateRevisionRangeWorkbench();revisionRangeVisible_=now;updateRevisionRangeWorkbench();});updateRevisionRangeWorkbench();
}
void MainWindow::openRevisionRangeWorkbench(){
    if(!hasRepo_||active_||pending_||!revisionRangeWorkbench_||pages_->currentWidget()==revisionRangeWorkbench_)return;
    leavePreview();invalidateRevisionRangeWorkbench();{QSignalBlocker a(revisionRangeStart_),b(revisionRangeEnd_),c(revisionRangeMerges_);revisionRangeStart_->setText("HEAD~1");revisionRangeEnd_->setText("HEAD");revisionRangeMerges_->setChecked(false);}pages_->setCurrentWidget(revisionRangeWorkbench_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(revisionRangeWorkbenchNav_,0,6);updateRevisionRangeWorkbench();
}
std::optional<gitdock::v1::RevisionRangeQuery> MainWindow::revisionRangeWorkbenchQuery()const{
    if(!hasRepo_||!revisionRangeWorkbench_)return std::nullopt;const auto a=utf8(revisionRangeStart_->text()),b=utf8(revisionRangeEnd_->text());if(a.empty()||b.empty()||a.size()>240||b.size()>240||a.find('\0')!=std::string::npos||b.find('\0')!=std::string::npos)return std::nullopt;
    gitdock::v1::RevisionRangeQuery q;q.set_tree_id(repo_.tree_id());q.set_start(a);q.set_end(b);q.set_merges_only(revisionRangeMerges_->isChecked());q.set_limit(20);return q;
}
bool MainWindow::revisionRangeWorkbenchCurrent()const{
    const auto current=revisionRangeWorkbenchQuery();if(!current||pages_->currentWidget()!=revisionRangeWorkbench_||active_||pending_||revisionRangePending_||!revisionRangeResult_||revisionRangeGeneration_!=generation_||!revisionRangeResult_->has_selection())return false;
    auto base=revisionRangeResult_->selection();base.set_offset(0);base.clear_pinned_start();base.clear_pinned_end();return current->SerializeAsString()==base.SerializeAsString();
}
void MainWindow::invalidateRevisionRangeWorkbench(){
    if(!revisionRangeWorkbench_)return;const bool own=revisionRangePending_&&active_&&!pending_&&active_->kind==Kind::RevisionRangeWorkbench&&active_->request.generation()==revisionRangeGeneration_&&generation_==revisionRangeGeneration_&&active_->request.revision_range().SerializeAsString()==revisionRangePending_->SerializeAsString();
    revisionRangePending_.reset();revisionRangeResult_.reset();revisionRangeRecords_.clear();revisionRangeGeneration_=0;if(own){++generation_;cancelActive();}
    {QSignalBlocker b(revisionRangeRows_);revisionRangeRows_->setRowCount(0);}revisionRangeSelected_->clear();revisionRangeState_->setText(tr("选择变化，需要显式重新读取。"));revisionRangeState_->setToolTip({});
}
void MainWindow::updateRevisionRangeWorkbench(){
    if(!revisionRangeWorkbench_)return;if((revisionRangePending_||revisionRangeResult_)&&revisionRangeGeneration_!=generation_)invalidateRevisionRangeWorkbench();
    const bool visible=pages_->currentWidget()==revisionRangeWorkbench_,enabled=visible&&hasRepo_;revisionRangeWorkbenchNav_->setEnabled(hasRepo_&&!active_);revisionRangeStart_->setEnabled(enabled);revisionRangeEnd_->setEnabled(enabled);revisionRangeMerges_->setEnabled(enabled);revisionRangeRun_->setEnabled(enabled&&!active_&&!pending_&&revisionRangeWorkbenchQuery().has_value());revisionRangeMore_->setEnabled(revisionRangeWorkbenchCurrent()&&revisionRangeResult_->more());updateRevisionRangeSelection();if(enabled&&!active_&&!pending_&&!revisionRangePending_)setStatus(revisionRangeState_->text());
}
void MainWindow::submitRevisionRangeWorkbench(bool next){
    auto q=revisionRangeWorkbenchQuery();if(!q||active_||pending_||pages_->currentWidget()!=revisionRangeWorkbench_)return;
    if(next){if(!revisionRangeWorkbenchCurrent()||!revisionRangeResult_->more()||revisionRangeResult_->next_offset()!=uint32_t(revisionRangeRecords_.size())||revisionRangeResult_->next_offset()>1000)return;q->set_offset(revisionRangeResult_->next_offset());q->set_pinned_start(revisionRangeResult_->start_oid());q->set_pinned_end(revisionRangeResult_->end_oid());}
    else invalidateRevisionRangeWorkbench();
    revisionRangePending_=*q;revisionRangeGeneration_=generation_+1;revisionRangeState_->setText(next?tr("正在追加固定范围；改变选择将取消旧结果。"):tr("正在读取；改变选择将取消旧结果。"));gitdock::v1::Request r;*r.mutable_revision_range()=*q;queue({Kind::RevisionRangeWorkbench,std::move(r)});
}
void MainWindow::failRevisionRangeWorkbench(const gitdock::v1::RevisionRangeQuery &q,const gitdock::v1::Failure &f){
    if(!revisionRangePending_||revisionRangeGeneration_!=generation_||q.SerializeAsString()!=revisionRangePending_->SerializeAsString())return;invalidateRevisionRangeWorkbench();revisionRangeState_->setText(tr("读取未完成；请重新查询。%1").arg(qs(f.message())));updateRevisionRangeWorkbench();
}
void MainWindow::showRevisionRangeWorkbench(const gitdock::v1::RevisionRangeQuery &q,const gitdock::v1::RevisionRangeResult &v,bool canceled){
    const auto current=revisionRangeWorkbenchQuery();auto base=q;base.set_offset(0);base.clear_pinned_start();base.clear_pinned_end();
    if(canceled||!current||!revisionRangePending_||revisionRangeGeneration_!=generation_||q.SerializeAsString()!=revisionRangePending_->SerializeAsString()||base.SerializeAsString()!=current->SerializeAsString()){invalidateRevisionRangeWorkbench();updateRevisionRangeWorkbench();return;}
    const auto &s=v.status();const bool invalid=s=="invalid_start"||s=="invalid_end",unrelated=s=="unrelated",empty=s=="empty",rows=s=="ok"||s=="bounded";const auto oid=[this](const std::string &id){return queryPageOid(id,repo_.object_format());};
    bool ok=v.has_selection()&&v.selection().SerializeAsString()==q.SerializeAsString()&&(invalid||unrelated||empty||rows)&&q.offset()==uint32_t(revisionRangeRecords_.size())&&v.rows_size()<=int(q.limit())&&
        (invalid?v.start_oid().empty()&&v.end_oid().empty():oid(v.start_oid())&&oid(v.end_oid()))&&
        (rows?v.rows_size()>0&&v.next_offset()==q.offset()+uint32_t(v.rows_size()):v.rows_size()==0&&!v.more()&&v.next_offset()==(empty?q.offset():0u))&&
        (!v.more()||(s=="ok"&&v.rows_size()==int(q.limit())&&v.next_offset()<=1000))&&(s!="bounded"||!v.more()&&v.next_offset()>1000)&&
        (!q.offset()||revisionRangeResult_&&q.pinned_start()==v.start_oid()&&q.pinned_end()==v.end_oid()&&revisionRangeResult_->start_oid()==v.start_oid()&&revisionRangeResult_->end_oid()==v.end_oid()&&(rows||empty));
    QSet<QString> seen;for(const auto &r:revisionRangeRecords_)seen.insert(qs(r.oid()));for(const auto &r:v.rows()){const auto id=qs(r.oid());ok &= oid(r.oid())&&!seen.contains(id)&&r.parents_size()<=32&&(!q.merges_only()||r.parents_size()>=2);seen.insert(id);for(const auto &p:r.parents())ok &= oid(p);}
    if(!ok){invalidateRevisionRangeWorkbench();revisionRangeState_->setText(tr("范围回应不一致，未显示。"));updateRevisionRangeWorkbench();return;}
    const int oldScroll=revisionRangeRows_->verticalScrollBar()->value(),oldRow=revisionRangeRows_->currentRow();const int offset=revisionRangeRecords_.size();
    revisionRangePending_.reset();revisionRangeResult_=v;for(const auto &r:v.rows())revisionRangeRecords_.append(r);
    {QSignalBlocker b(revisionRangeRows_);revisionRangeRows_->setRowCount(revisionRangeRecords_.size());for(int i=offset;i<revisionRangeRecords_.size();++i){const auto &r=revisionRangeRecords_[i];QStringList parents;for(const auto &p:r.parents())parents.append(qs(p));const QStringList values{QString::number(i+1),qs(r.oid()),parents.join(" ")};for(int j=0;j<3;++j){auto *item=new QTableWidgetItem(values[j]);item->setData(Qt::UserRole,values[j]);item->setToolTip(values[j]);revisionRangeRows_->setItem(i,j,item);}}if(oldRow>=0&&oldRow<offset){revisionRangeRows_->setCurrentCell(oldRow,0);revisionRangeRows_->selectRow(oldRow);}else revisionRangeRows_->clearSelection();revisionRangeRows_->verticalScrollBar()->setValue(oldScroll);}
    const auto state=s=="invalid_start"?tr("排除端无法解析"):s=="invalid_end"?tr("包含端无法解析"):s=="unrelated"?tr("两端无共同历史"):s=="empty"?tr("范围为空"):s=="bounded"?tr("达到范围预算"):tr("拓扑结果");
    revisionRangeState_->setText(tr("%1；已读取 %2 条；%3。未修改仓库。").arg(state).arg(revisionRangeRecords_.size()).arg(v.more()?tr("还有下一页"):tr("没有可追加页")));revisionRangeState_->setToolTip(tr("完整排除端：%1\n完整包含端：%2").arg(qs(v.start_oid()),qs(v.end_oid())));updateRevisionRangeWorkbench();
}
void MainWindow::updateRevisionRangeSelection(){
    if(!revisionRangeRows_)return;const int i=revisionRangeRows_->currentRow();const bool selected=revisionRangeWorkbenchCurrent()&&i>=0&&i<revisionRangeRecords_.size()&&!revisionRangeRows_->selectedItems().isEmpty();
    revisionRangeOpen_->setEnabled(selected);if(!revisionRangeWorkbenchCurrent()){revisionRangeSelected_->clear();return;}const auto &v=*revisionRangeResult_;QString text=tr("完整排除端：%1\n完整包含端：%2").arg(v.start_oid().empty()?tr("未解析"):qs(v.start_oid()),v.end_oid().empty()?tr("未解析"):qs(v.end_oid()));if(selected){const auto &r=revisionRangeRecords_[i];QStringList parents;for(const auto &p:r.parents())parents.append(qs(p));text+=tr("\n所选完整对象：%1\n父对象：%2").arg(qs(r.oid()),parents.join("\n"));}revisionRangeSelected_->setPlainText(text);
}
