// GD113: existing native direct-branch review only. No writer, backup or consent.
void MainWindow::buildRefUpdateWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("更新指定引用 · 只读复核"),QStringLiteral("git update-ref · review only"));refUpdateWorkbench_=f.page;f.page->setObjectName("refUpdateWorkbench");
    auto addInput=[&](const QString &title,const char *id,QLineEdit *&field){f.conditions->addWidget(label(title));field=new QLineEdit;field->setObjectName(id);field->setClearButtonEnabled(true);f.conditions->addWidget(field);};
    addInput(tr("完整本地分支引用"),"refUpdateWorkbenchName",refUpdateWorkbenchName_);addInput(tr("完整期望旧提交"),"refUpdateWorkbenchOld",refUpdateWorkbenchOld_);addInput(tr("完整目标提交"),"refUpdateWorkbenchTarget",refUpdateWorkbenchTarget_);
    auto *exact=new QCheckBox(tr("必须核对旧值"));exact->setChecked(true);exact->setEnabled(false);f.conditions->addWidget(exact);
    auto *symbol=new QCheckBox(tr("允许直接更新符号引用"));symbol->setChecked(false);symbol->setEnabled(false);f.conditions->addWidget(symbol);
    f.conditions->addWidget(label(tr("仅支持本地直接分支、完整非零对象标识。不会解引用，不会创建备份，不会修改引用或工作树。"),"info"));
    refUpdateWorkbenchStatus_=label(tr("需要显式查询。"),"info");refUpdateWorkbenchStatus_->setTextFormat(Qt::PlainText);refUpdateWorkbenchStatus_->setObjectName("refUpdateWorkbenchStatus");f.conditions->addWidget(refUpdateWorkbenchStatus_);f.conditions->addStretch();
    f.results->addWidget(label(tr("更新条件 · 实际本机复核"),"section"));refUpdateWorkbenchRows_=new QTableWidget(0,3);refUpdateWorkbenchRows_->setObjectName("refUpdateWorkbenchRows");refUpdateWorkbenchRows_->setHorizontalHeaderLabels({tr("条件"),tr("完整值"),tr("检查")});refUpdateWorkbenchRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);refUpdateWorkbenchRows_->setSelectionBehavior(QAbstractItemView::SelectRows);refUpdateWorkbenchRows_->setSelectionMode(QAbstractItemView::SingleSelection);refUpdateWorkbenchRows_->verticalHeader()->hide();refUpdateWorkbenchRows_->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);refUpdateWorkbenchRows_->setColumnWidth(0,140);refUpdateWorkbenchRows_->setColumnWidth(1,430);refUpdateWorkbenchRows_->setColumnWidth(2,150);f.results->addWidget(refUpdateWorkbenchRows_,1);
    refUpdateWorkbenchFull_=new QPlainTextEdit;refUpdateWorkbenchFull_->setObjectName("refUpdateWorkbenchFull");refUpdateWorkbenchFull_->setReadOnly(true);refUpdateWorkbenchFull_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);refUpdateWorkbenchFull_->setFixedHeight(76);f.results->addWidget(refUpdateWorkbenchFull_);
    f.resultActions->addStretch();auto *disabled=button(tr("更新引用（不可执行）"),true);disabled->setObjectName("refUpdateWorkbenchDisabled");disabled->setEnabled(false);f.resultActions->addWidget(disabled);
    auto *preview=commandPreviewLabel(tr("git update-ref · 只读条件核对，不执行"),"refUpdateWorkbenchCommand");f.actions->addWidget(commandPreviewPane(preview,"refUpdateWorkbenchCommandScroll"),1);
    refUpdateWorkbenchClose_=button(tr("取消 / 返回历史"));refUpdateWorkbenchClose_->setObjectName("refUpdateWorkbenchClose");f.actions->addWidget(refUpdateWorkbenchClose_);
    refUpdateWorkbenchRun_=button(tr("核对更新条件"),true);refUpdateWorkbenchRun_->setObjectName("refUpdateWorkbenchRun");f.actions->addWidget(refUpdateWorkbenchRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,refUpdateWorkbenchNav_,pages_,f.page);
    auto changed=[this]{invalidateRefUpdateWorkbench();updateRefUpdateWorkbench();};for(auto *e:{refUpdateWorkbenchName_,refUpdateWorkbenchOld_,refUpdateWorkbenchTarget_})connect(e,&QLineEdit::textChanged,this,changed);
    connect(refUpdateWorkbenchRows_,&QTableWidget::itemSelectionChanged,this,[this]{const int i=refUpdateWorkbenchRows_->currentRow();auto *item=refUpdateWorkbenchRows_->item(i,1);refUpdateWorkbenchFull_->setPlainText(refUpdateWorkbenchCurrent()&&item&&!refUpdateWorkbenchRows_->selectedItems().isEmpty()?item->data(Qt::UserRole).toString():QString{});});
    connect(refUpdateWorkbenchRun_,&QPushButton::clicked,this,&MainWindow::submitRefUpdateWorkbench);connect(refUpdateWorkbenchClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==refUpdateWorkbench_;if(refUpdateWorkbenchVisible_&&!now)invalidateRefUpdateWorkbench();refUpdateWorkbenchVisible_=now;updateRefUpdateWorkbench();});updateRefUpdateWorkbench();
}
void MainWindow::openRefUpdateWorkbench(){
    if(!hasRepo_||active_||pending_||!refUpdateWorkbench_||pages_->currentWidget()==refUpdateWorkbench_)return;
    leavePreview();invalidateRefUpdateWorkbench();{QSignalBlocker a(refUpdateWorkbenchName_),b(refUpdateWorkbenchOld_),c(refUpdateWorkbenchTarget_);refUpdateWorkbenchName_->setText("refs/heads/review");refUpdateWorkbenchOld_->clear();refUpdateWorkbenchTarget_->setText(qs(repo_.head_oid()));}pages_->setCurrentWidget(refUpdateWorkbench_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(refUpdateWorkbenchNav_,0,6);updateRefUpdateWorkbench();
}
std::optional<gitdock::v1::RefUpdateQuery> MainWindow::refUpdateWorkbenchQuery()const{
    if(!hasRepo_||!refUpdateWorkbench_)return std::nullopt;const auto name=refUpdateWorkbenchName_->text();const auto old=utf8(refUpdateWorkbenchOld_->text()),target=utf8(refUpdateWorkbenchTarget_->text());if(!name.startsWith("refs/heads/")||!validSymbolicWorkbenchRef(name)||!queryPageOid(old,repo_.object_format())||!queryPageOid(target,repo_.object_format()))return std::nullopt;
    gitdock::v1::RefUpdateQuery q;q.set_tree_id(repo_.tree_id());q.set_name(utf8(name));q.set_expected_old(old);q.set_target_oid(target);return q;
}
bool MainWindow::refUpdateWorkbenchCurrent()const{
    const auto q=refUpdateWorkbenchQuery();return q&&pages_->currentWidget()==refUpdateWorkbench_&&!active_&&!pending_&&!refUpdateWorkbenchPending_&&refUpdateWorkbenchResult_&&refUpdateWorkbenchGeneration_==generation_&&refUpdateWorkbenchResult_->has_selection()&&q->SerializeAsString()==refUpdateWorkbenchResult_->selection().SerializeAsString()&&!refUpdateWorkbenchResult_->write_enabled();
}
void MainWindow::invalidateRefUpdateWorkbench(){
    if(!refUpdateWorkbench_)return;const bool own=refUpdateWorkbenchPending_&&active_&&!pending_&&active_->kind==Kind::RefUpdateWorkbench&&active_->request.generation()==refUpdateWorkbenchGeneration_&&generation_==refUpdateWorkbenchGeneration_&&active_->request.ref_update_review().SerializeAsString()==refUpdateWorkbenchPending_->SerializeAsString();
    refUpdateWorkbenchPending_.reset();refUpdateWorkbenchResult_.reset();refUpdateWorkbenchGeneration_=0;if(own){++generation_;cancelActive();}
    {QSignalBlocker b(refUpdateWorkbenchRows_);refUpdateWorkbenchRows_->setRowCount(0);}refUpdateWorkbenchFull_->clear();refUpdateWorkbenchStatus_->setText(tr("选择变化，需要显式重新核对；不可执行。"));
}
void MainWindow::updateRefUpdateWorkbench(){
    if(!refUpdateWorkbench_)return;if((refUpdateWorkbenchPending_||refUpdateWorkbenchResult_)&&refUpdateWorkbenchGeneration_!=generation_)invalidateRefUpdateWorkbench();const bool visible=pages_->currentWidget()==refUpdateWorkbench_,enabled=visible&&hasRepo_;
    refUpdateWorkbenchNav_->setEnabled(hasRepo_&&!active_);for(auto *e:{refUpdateWorkbenchName_,refUpdateWorkbenchOld_,refUpdateWorkbenchTarget_})e->setEnabled(enabled);refUpdateWorkbenchRun_->setEnabled(enabled&&!active_&&!pending_&&refUpdateWorkbenchQuery().has_value());if(visible&&hasRepo_&&!active_&&!pending_&&!refUpdateWorkbenchPending_)setStatus(refUpdateWorkbenchStatus_->text());
}
void MainWindow::submitRefUpdateWorkbench(){
    const auto q=refUpdateWorkbenchQuery();if(!q||active_||pending_||pages_->currentWidget()!=refUpdateWorkbench_)return;invalidateRefUpdateWorkbench();refUpdateWorkbenchPending_=*q;refUpdateWorkbenchGeneration_=generation_+1;refUpdateWorkbenchStatus_->setText(tr("正在核对；改变范围将取消旧选择。"));gitdock::v1::Request r;*r.mutable_ref_update_review()=*q;queue({Kind::RefUpdateWorkbench,std::move(r)});
}
void MainWindow::failRefUpdateWorkbench(const gitdock::v1::RefUpdateQuery &q,const gitdock::v1::Failure &f){
    if(!refUpdateWorkbenchPending_||refUpdateWorkbenchGeneration_!=generation_||q.SerializeAsString()!=refUpdateWorkbenchPending_->SerializeAsString())return;invalidateRefUpdateWorkbench();refUpdateWorkbenchStatus_->setText(tr("核对未完成；不可执行。%1").arg(qs(f.message())));updateRefUpdateWorkbench();
}
void MainWindow::showRefUpdateWorkbench(const gitdock::v1::RefUpdateQuery &q,const gitdock::v1::RefUpdateReview &v,bool canceled){
    const auto current=refUpdateWorkbenchQuery();if(canceled||!current||!refUpdateWorkbenchPending_||generation_!=refUpdateWorkbenchGeneration_||q.SerializeAsString()!=refUpdateWorkbenchPending_->SerializeAsString()||q.SerializeAsString()!=current->SerializeAsString()){invalidateRefUpdateWorkbench();updateRefUpdateWorkbench();return;}
    const auto &s=v.status();const bool direct=s!="missing"&&s!="not_direct";const bool known=s=="review_ready"||s=="stale_old"||s=="checked_out"||s=="occupancy_unknown"||s=="invalid_target"||s=="invalid_current"||s=="missing"||s=="not_direct";
    const bool match=direct&&v.current_oid()==q.expected_old();bool ok=v.has_selection()&&v.selection().SerializeAsString()==q.SerializeAsString()&&!v.write_enabled()&&known&&(direct?queryPageOid(v.current_oid(),repo_.object_format()):v.current_oid().empty())&&v.old_matches()==match&&(!v.target_commit()||v.target_exists());
    if(direct)ok &= s=="stale_old"?!match:match&&(s=="invalid_target"?!v.target_commit():v.target_commit()&&(s=="checked_out"?v.checked_out():!v.checked_out()&&(s=="occupancy_unknown"?!v.occupancy_known():v.occupancy_known())));
    if(!ok){invalidateRefUpdateWorkbench();refUpdateWorkbenchStatus_->setText(tr("核对回应不一致；结果未知，不可执行。"));updateRefUpdateWorkbench();return;}
    refUpdateWorkbenchPending_.reset();refUpdateWorkbenchResult_=v;
    const QString state=s=="review_ready"?tr("旧值匹配，仅满足当前复核条件"):s=="stale_old"?tr("旧值不匹配，禁止无条件重试"):s=="checked_out"?tr("分支已检出"):s=="occupancy_unknown"?tr("工作树占用无法确认"):s=="invalid_target"?tr("目标不是可读取提交"):s=="invalid_current"?tr("当前对象不是可读取提交"):s=="not_direct"?tr("不是直接引用"):tr("引用不存在");
    const QString unknown=tr("未知 / 不适用");const QStringList names{tr("引用路径"),tr("期望旧值"),tr("当前旧值"),tr("目标提交"),tr("工作树占用"),tr("恢复 / 执行")};
    const QStringList values{qs(q.name()),qs(q.expected_old()),direct?qs(v.current_oid()):unknown,qs(q.target_oid()),v.checked_out()?tr("已检出"):v.occupancy_known()?tr("未检出"):unknown,tr("无备份；不可执行")};
    const QStringList checks{direct?tr("直接引用"):state,match?tr("匹配"):tr("未匹配"),match?tr("匹配"):tr("未匹配"),v.target_commit()?tr("提交存在"):tr("未确认提交"),v.checked_out()?tr("阻止"):v.occupancy_known()?tr("已观察"):tr("未确认"),tr("未授权")};
    {QSignalBlocker b(refUpdateWorkbenchRows_);refUpdateWorkbenchRows_->setRowCount(names.size());for(int i=0;i<names.size();++i){const QStringList row{names[i],values[i],checks[i]};for(int j=0;j<3;++j){auto *item=new QTableWidgetItem(row[j]);item->setData(Qt::UserRole,row[j]);item->setToolTip(row[j]);refUpdateWorkbenchRows_->setItem(i,j,item);}}refUpdateWorkbenchRows_->clearSelection();}
    refUpdateWorkbenchStatus_->setText(state+tr("；只读，未生成备份，未修改仓库。"));updateRefUpdateWorkbench();refUpdateWorkbenchRows_->setCurrentCell(2,1);refUpdateWorkbenchRows_->selectRow(2);
}
