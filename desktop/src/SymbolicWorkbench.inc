// GD114 read-only native chain observation; quick query and GD215 remain separate.
namespace {
bool validSymbolicWorkbenchRef(const QString &name){
    if(name=="HEAD")return true;const auto raw=utf8(name);
    if(!name.startsWith("refs/")||raw.size()>240||name.contains("..")||raw.find_first_of(" \\~^:?*[@")!=std::string::npos)return false;
    for(QChar c:name){auto u=c.unicode();if(c.category()==QChar::Other_Control||(u>=0x202a&&u<=0x202e)||(u>=0x2066&&u<=0x2069))return false;}
    for(const auto &part:name.split('/'))if(part.isEmpty()||part.startsWith('.')||part.endsWith('.')||part.endsWith(".lock"))return false;return true;
}
QString symbolicWorkbenchState(const std::string &state){
    if(state=="resolved")return QObject::tr("已解析");if(state=="detached")return QObject::tr("分离 HEAD（不是损坏）");
    if(state=="symbolic")return QObject::tr("仅直接目标，未递归解析");if(state=="dangling")return QObject::tr("目标不存在或悬空");
    if(state=="missing")return QObject::tr("所选引用不存在");if(state=="missing_object")return QObject::tr("引用记录对象不可读取");
    if(state=="cycle")return QObject::tr("引用循环");if(state=="depth_limit")return QObject::tr("达到符号链深度上限");return QObject::tr("引用无法解析");
}
QString symbolicWorkbenchDisplay(QString text,bool shortened){if(shortened&&text.startsWith("refs/heads/"))return text.mid(11);if(shortened&&text.startsWith("refs/tags/"))return text.mid(10);return text;}
}
void MainWindow::buildSymbolicWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("符号引用"),QStringLiteral("git symbolic-ref · local observation"));symbolicWorkbench_=f.page;f.page->setObjectName("symbolicWorkbench");
    f.conditions->addWidget(label(tr("查询条件 · 固定仓库"),"section"));f.conditions->addWidget(label(tr("符号名称或完整引用")));
    symbolicWorkbenchName_=new QLineEdit("HEAD");symbolicWorkbenchName_->setObjectName("symbolicWorkbenchName");symbolicWorkbenchName_->setClearButtonEnabled(true);f.conditions->addWidget(symbolicWorkbenchName_);
    symbolicWorkbenchRecursive_=new QCheckBox(tr("递归解析"));symbolicWorkbenchRecursive_->setObjectName("symbolicWorkbenchRecursive");symbolicWorkbenchRecursive_->setChecked(true);f.conditions->addWidget(symbolicWorkbenchRecursive_);
    symbolicWorkbenchShort_=new QCheckBox(tr("缩短表格分支/标签名称"));symbolicWorkbenchShort_->setObjectName("symbolicWorkbenchShort");f.conditions->addWidget(symbolicWorkbenchShort_);
    f.conditions->addWidget(label(tr("只读取本机符号链，最多 16 步。名称保留原义；短名称仅显示，不作为新查询输入。没有联网或修改引用。"),"info"));
    symbolicWorkbenchStatus_=label(tr("请选择固定查询范围。"),"info");symbolicWorkbenchStatus_->setObjectName("symbolicWorkbenchStatus");symbolicWorkbenchStatus_->setTextFormat(Qt::PlainText);f.conditions->addWidget(symbolicWorkbenchStatus_);f.conditions->addStretch();
    f.results->addWidget(label(tr("指向关系 · 本机实际观察"),"section"));symbolicWorkbenchState_=label(tr("尚未查询"));symbolicWorkbenchState_->setObjectName("symbolicWorkbenchState");symbolicWorkbenchState_->setTextFormat(Qt::PlainText);f.results->addWidget(symbolicWorkbenchState_);
    symbolicWorkbenchSteps_=new QTableWidget(0,3);symbolicWorkbenchSteps_->setObjectName("symbolicWorkbenchSteps");symbolicWorkbenchSteps_->setHorizontalHeaderLabels({tr("节点"),tr("完整目标或记录对象"),tr("类型")});symbolicWorkbenchSteps_->setEditTriggers(QAbstractItemView::NoEditTriggers);symbolicWorkbenchSteps_->setSelectionBehavior(QAbstractItemView::SelectRows);symbolicWorkbenchSteps_->setSelectionMode(QAbstractItemView::SingleSelection);symbolicWorkbenchSteps_->verticalHeader()->hide();symbolicWorkbenchSteps_->verticalHeader()->setDefaultSectionSize(38);symbolicWorkbenchSteps_->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);symbolicWorkbenchSteps_->setMinimumHeight(130);f.results->addWidget(symbolicWorkbenchSteps_,1);
    symbolicWorkbenchSummary_=new QPlainTextEdit;symbolicWorkbenchSummary_->setObjectName("symbolicWorkbenchSummary");symbolicWorkbenchSummary_->setReadOnly(true);symbolicWorkbenchSummary_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);symbolicWorkbenchSummary_->setFixedHeight(92);symbolicWorkbenchSummary_->setPlaceholderText(tr("原始目标、短名称及完整最终对象"));f.results->addWidget(symbolicWorkbenchSummary_);
    symbolicWorkbenchSelected_=new QPlainTextEdit;symbolicWorkbenchSelected_->setObjectName("symbolicWorkbenchSelected");symbolicWorkbenchSelected_->setReadOnly(true);symbolicWorkbenchSelected_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);symbolicWorkbenchSelected_->setFixedHeight(68);symbolicWorkbenchSelected_->setPlaceholderText(tr("所选节点完整安全显示值"));f.results->addWidget(symbolicWorkbenchSelected_);
    symbolicWorkbenchCopy_=button(tr("复制所选目标"));symbolicWorkbenchCopy_->setObjectName("symbolicWorkbenchCopy");f.resultActions->addWidget(symbolicWorkbenchCopy_);
    symbolicWorkbenchPreserve_=button(tr("查看 GD-215 保留入口"));symbolicWorkbenchPreserve_->setObjectName("symbolicWorkbenchPreserve");f.resultActions->addWidget(symbolicWorkbenchPreserve_);f.resultActions->addStretch();
    symbolicWorkbenchOpen_=button(tr("查看目标提交"),true);symbolicWorkbenchOpen_->setObjectName("symbolicWorkbenchOpen");f.resultActions->addWidget(symbolicWorkbenchOpen_);
    symbolicWorkbenchCommand_=commandPreviewLabel(QStringLiteral("git symbolic-ref"),"symbolicWorkbenchCommand");symbolicWorkbenchCommand_->setMinimumHeight(42);f.actions->addWidget(commandPreviewPane(symbolicWorkbenchCommand_,"symbolicWorkbenchCommandScroll"),1);
    symbolicWorkbenchClose_=button(tr("返回历史"));symbolicWorkbenchClose_->setObjectName("symbolicWorkbenchClose");f.actions->addWidget(symbolicWorkbenchClose_);symbolicWorkbenchRun_=button(tr("读取符号引用"),true);symbolicWorkbenchRun_->setObjectName("symbolicWorkbenchRun");f.actions->addWidget(symbolicWorkbenchRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,symbolicWorkbenchNav_,pages_,f.page);
    auto changed=[this]{invalidateSymbolicWorkbench();updateSymbolicWorkbench();};connect(symbolicWorkbenchName_,&QLineEdit::textChanged,this,changed);connect(symbolicWorkbenchRecursive_,&QCheckBox::toggled,this,changed);
    connect(symbolicWorkbenchShort_,&QCheckBox::toggled,this,[this]{renderSymbolicSteps();updateSymbolicSelection();});
    connect(symbolicWorkbenchSteps_,&QTableWidget::itemSelectionChanged,this,&MainWindow::updateSymbolicSelection);
    connect(symbolicWorkbenchRun_,&QPushButton::clicked,this,&MainWindow::submitSymbolicWorkbench);connect(symbolicWorkbenchClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    auto selected=[this]{const int row=symbolicWorkbenchSteps_->currentRow();return symbolicWorkbenchCurrent()&&row>=0&&row<symbolicWorkbenchResult_->steps_size()&&!symbolicWorkbenchSteps_->selectedItems().isEmpty()?row:-1;};
    connect(symbolicWorkbenchCopy_,&QPushButton::clicked,this,[this,selected]{const int row=selected();if(row>=0)QApplication::clipboard()->setText(qs(symbolicWorkbenchResult_->steps(row).target()));});
    connect(symbolicWorkbenchOpen_,&QPushButton::clicked,this,[this,selected]{const int row=selected();if(row<0)return;const auto &v=*symbolicWorkbenchResult_;if((v.status()=="resolved"||v.status()=="detached")&&v.object_type()=="commit"&&queryPageOid(v.oid(),repo_.object_format())&&v.steps(row).kind()=="direct"&&v.steps(row).target()==v.oid()){const auto oid=qs(v.oid());setCommitFilesFocus(false);pages_->setCurrentWidget(historyPage_);openListedDetail(oid);}});
    connect(symbolicWorkbenchPreserve_,&QPushButton::clicked,this,[this]{if(!symbolicWorkbenchPreserveCurrent())return;auto *existing=findChild<QPushButton*>("ordinaryDetachedPreserve");if(!existing)return;setCommitFilesFocus(false);pages_->setCurrentWidget(historyPage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(existing,0,6);existing->setFocus();setStatus(tr("已定位既有 GD-215 入口；没有执行备份、创建引用或附接。"));});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==symbolicWorkbench_;const bool leaving=symbolicWorkbenchVisible_&&!now;symbolicWorkbenchVisible_=now;if(leaving)invalidateSymbolicWorkbench();updateSymbolicWorkbench();});updateSymbolicWorkbench();
}
void MainWindow::openSymbolicWorkbench(){
    if(!hasRepo_||active_||!symbolicWorkbench_||pages_->currentWidget()==symbolicWorkbench_)return;
    leavePreview();invalidateSymbolicWorkbench();{QSignalBlocker a(symbolicWorkbenchName_),b(symbolicWorkbenchRecursive_),c(symbolicWorkbenchShort_);symbolicWorkbenchName_->setText("HEAD");symbolicWorkbenchRecursive_->setChecked(true);symbolicWorkbenchShort_->setChecked(false);}pages_->setCurrentWidget(symbolicWorkbench_);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(symbolicWorkbenchNav_,0,6);updateSymbolicWorkbench();
}
std::optional<gitdock::v1::SymbolicQuery> MainWindow::symbolicWorkbenchQuery()const{
    if(!hasRepo_||!symbolicWorkbench_||!validSymbolicWorkbenchRef(symbolicWorkbenchName_->text()))return std::nullopt;gitdock::v1::SymbolicQuery q;q.set_tree_id(repo_.tree_id());q.set_name(utf8(symbolicWorkbenchName_->text()));q.set_recursive(symbolicWorkbenchRecursive_->isChecked());return q;
}
bool MainWindow::symbolicWorkbenchCurrent()const{
    const auto q=symbolicWorkbenchQuery();return q&&pages_->currentWidget()==symbolicWorkbench_&&!active_&&!pending_&&!symbolicWorkbenchPending_&&symbolicWorkbenchResult_&&symbolicWorkbenchGeneration_==generation_&&symbolicWorkbenchResult_->has_selection()&&q->SerializeAsString()==symbolicWorkbenchResult_->selection().SerializeAsString();
}
bool MainWindow::symbolicWorkbenchPreserveCurrent()const{
    if(!symbolicWorkbenchCurrent()||symbolicWorkbenchResult_->status()!="detached"||symbolicWorkbenchResult_->selection().name()!="HEAD"||symbolicWorkbenchResult_->object_type()!="commit"||!queryPageOid(symbolicWorkbenchResult_->oid(),repo_.object_format())||symbolicWorkbenchResult_->oid()!=repo_.head_oid()||!repo_.head_ref().empty())return false;
    auto *existing=findChild<QPushButton*>("ordinaryDetachedPreserve");return existing&&existing->isEnabled()&&existing->isVisible();
}
void MainWindow::invalidateSymbolicWorkbench(){
    if(!symbolicWorkbench_)return;const bool own=symbolicWorkbenchPending_&&active_&&!pending_&&active_->kind==Kind::SymbolicQueryPage&&active_->request.generation()==symbolicWorkbenchGeneration_&&generation_==symbolicWorkbenchGeneration_&&active_->request.symbolic_query().SerializeAsString()==symbolicWorkbenchPending_->SerializeAsString();
    symbolicWorkbenchPending_.reset();symbolicWorkbenchResult_.reset();symbolicWorkbenchGeneration_=0;if(own){++generation_;cancelActive();}
    {QSignalBlocker b(symbolicWorkbenchSteps_);symbolicWorkbenchSteps_->setRowCount(0);}symbolicWorkbenchSummary_->clear();symbolicWorkbenchSelected_->clear();symbolicWorkbenchState_->setText(tr("尚未查询"));symbolicWorkbenchStatus_->setText(tr("选择变化，需要显式重新查询。"));updateSymbolicSelection();
}
void MainWindow::updateSymbolicWorkbench(){
    if(!symbolicWorkbench_)return;if((symbolicWorkbenchPending_||symbolicWorkbenchResult_)&&symbolicWorkbenchGeneration_!=generation_)invalidateSymbolicWorkbench();const bool visible=pages_->currentWidget()==symbolicWorkbench_,enabled=visible&&hasRepo_;
    symbolicWorkbenchNav_->setEnabled(hasRepo_&&!active_);symbolicWorkbenchName_->setEnabled(enabled);symbolicWorkbenchRecursive_->setEnabled(enabled);symbolicWorkbenchShort_->setEnabled(enabled);symbolicWorkbenchRun_->setEnabled(enabled&&!active_&&!pending_&&symbolicWorkbenchQuery().has_value());symbolicWorkbenchCommand_->setText(tr("git symbolic-ref · 固定本机范围 · 原始命令输出未采集"));updateSymbolicSelection();if(visible&&hasRepo_&&!active_&&!pending_&&!symbolicWorkbenchPending_)setStatus(symbolicWorkbenchStatus_->text());
}
void MainWindow::submitSymbolicWorkbench(){
    const auto q=symbolicWorkbenchQuery();if(!q||active_||pending_||pages_->currentWidget()!=symbolicWorkbench_)return;invalidateSymbolicWorkbench();symbolicWorkbenchPending_=*q;symbolicWorkbenchGeneration_=generation_+1;symbolicWorkbenchStatus_->setText(tr("正在查询；改变范围将取消旧选择。"));gitdock::v1::Request r;*r.mutable_symbolic_query()=*q;queue({Kind::SymbolicQueryPage,std::move(r)});
}
void MainWindow::failSymbolicWorkbench(const gitdock::v1::SymbolicQuery &q,const gitdock::v1::Failure &f){
    if(!symbolicWorkbenchPending_||symbolicWorkbenchGeneration_!=generation_||q.SerializeAsString()!=symbolicWorkbenchPending_->SerializeAsString())return;invalidateSymbolicWorkbench();symbolicWorkbenchState_->setText(tr("查询未完成；结果未知"));symbolicWorkbenchStatus_->setText(qs(f.message()));updateSymbolicWorkbench();
}
void MainWindow::showSymbolicWorkbench(const gitdock::v1::SymbolicQuery &q,const gitdock::v1::SymbolicResult &v,bool canceled){
    const auto current=symbolicWorkbenchQuery();if(canceled||!current||!symbolicWorkbenchPending_||generation_!=symbolicWorkbenchGeneration_||q.SerializeAsString()!=symbolicWorkbenchPending_->SerializeAsString()||q.SerializeAsString()!=current->SerializeAsString()){invalidateSymbolicWorkbench();updateSymbolicWorkbench();return;}
    const auto &state=v.status();const bool resolved=state=="resolved"||state=="detached",missingObject=state=="missing_object",directEnd=resolved||missingObject;
    const auto &kind=v.object_type();const int n=v.steps_size();auto oid=[this](const std::string &id){return queryPageOid(id,repo_.object_format());};
    bool ok=v.has_selection()&&v.selection().SerializeAsString()==q.SerializeAsString()&&n<=16&&v.short_name().size()<=4096&&
        (resolved||missingObject||state=="symbolic"||state=="dangling"||state=="missing"||state=="cycle"||state=="depth_limit"||state=="broken")&&
        (resolved?oid(v.oid())&&(kind=="commit"||kind=="tag"||kind=="tree"||kind=="blob"):v.oid().empty()&&kind.empty())&&
        (state!="detached"||(q.name()=="HEAD"&&n==1&&kind=="commit"))&&(state!="missing"||n==0)&&(state!="symbolic"||(!q.recursive()&&n==1))&&(state!="depth_limit"||n==16)&&
        (!directEnd||n>0)&&((state!="dangling"&&state!="cycle")||n>0)&&(q.recursive()||n<=1);
    for(int i=0;i<n;++i){const auto &s=v.steps(i);const bool direct=s.kind()=="direct";ok &= !s.name().empty()&&!s.target().empty()&&s.name().size()<=4096&&s.target().size()<=4096&&
        (direct?(i==n-1&&directEnd&&oid(s.target())&&(!resolved||s.target()==v.oid())):s.kind()=="symbolic")&&(i==0||v.steps(i-1).kind()=="symbolic"&&v.steps(i-1).target()==s.name());}
    if(directEnd&&n)ok &= v.steps(n-1).kind()=="direct";if(state=="symbolic"&&n)ok &= v.steps(0).kind()=="symbolic";
    if(n&&v.steps(0).kind()=="direct")ok &= v.short_name().empty();if(!n)ok &= v.short_name().empty();
    if(!ok){invalidateSymbolicWorkbench();symbolicWorkbenchState_->setText(tr("回应未通过核对；结果未知"));symbolicWorkbenchStatus_->setText(tr("选定符号链不一致，未显示。"));updateSymbolicWorkbench();return;}
    symbolicWorkbenchPending_.reset();symbolicWorkbenchResult_=v;symbolicWorkbenchState_->setText(symbolicWorkbenchState(state));
    symbolicWorkbenchSummary_->setPlainText(tr("符号：%1 · %2\n原始目标：%3\n短名称：%4\n完整最终对象：%5\n类型：%6").arg(n?qs(v.steps(0).name()):visiblePath(qs(q.name())),q.recursive()?tr("递归解析"):tr("仅直接目标"),n?qs(v.steps(0).target()):tr("未知"),v.short_name().empty()?tr("无"):qs(v.short_name()),v.oid().empty()?tr("未知 / 未解析"):qs(v.oid()),kind.empty()?tr("未知"):qs(kind)));
    {QSignalBlocker b(symbolicWorkbenchSteps_);symbolicWorkbenchSteps_->setRowCount(n);for(int i=0;i<n;++i){const auto &s=v.steps(i);const QStringList cols{qs(s.name()),qs(s.target()),qs(s.kind())};for(int j=0;j<3;++j){auto *item=new QTableWidgetItem(cols[j]);item->setData(Qt::UserRole,cols[j]);item->setToolTip(cols[j]);symbolicWorkbenchSteps_->setItem(i,j,item);}}symbolicWorkbenchSteps_->clearSelection();}
    symbolicWorkbenchStatus_->setText(tr("当前固定范围读取完成：%1。未修改仓库。").arg(symbolicWorkbenchState(state)));renderSymbolicSteps();if(n){symbolicWorkbenchSteps_->setCurrentCell(n-1,0);symbolicWorkbenchSteps_->selectRow(n-1);}updateSymbolicWorkbench();
}
void MainWindow::renderSymbolicSteps(){
    if(!symbolicWorkbenchCurrent())return;const auto &v=*symbolicWorkbenchResult_;auto *t=symbolicWorkbenchSteps_;const bool shorten=symbolicWorkbenchShort_->isChecked();QSignalBlocker b(t);
    for(int i=0;i<v.steps_size();++i)for(int j=0;j<2;++j){const auto full=qs(j==0?v.steps(i).name():v.steps(i).target());auto *item=t->item(i,j);item->setText(symbolicWorkbenchDisplay(full,shorten));item->setData(Qt::UserRole,full);item->setToolTip(full);}
    t->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);t->setColumnWidth(0,220);const int width=repo_.object_format()=="sha256"?64:40;t->setColumnWidth(1,std::max(270,t->fontMetrics().horizontalAdvance(QString(width,QChar('0')))+28));t->setColumnWidth(2,100);
}
void MainWindow::updateSymbolicSelection(){
    if(!symbolicWorkbenchSteps_)return;const int row=symbolicWorkbenchSteps_->currentRow();const bool current=symbolicWorkbenchCurrent();const auto *s=current&&row>=0&&row<symbolicWorkbenchResult_->steps_size()&&!symbolicWorkbenchSteps_->selectedItems().isEmpty()?&symbolicWorkbenchResult_->steps(row):nullptr;
    symbolicWorkbenchSelected_->setPlainText(s?tr("完整节点：%1\n完整目标：%2\n类型：%3").arg(qs(s->name()),qs(s->target()),qs(s->kind())):QString{});
    symbolicWorkbenchCopy_->setEnabled(s&&!s->target().empty());symbolicWorkbenchOpen_->setEnabled(s&&(symbolicWorkbenchResult_->status()=="resolved"||symbolicWorkbenchResult_->status()=="detached")&&symbolicWorkbenchResult_->object_type()=="commit"&&s->kind()=="direct"&&s->target()==symbolicWorkbenchResult_->oid()&&queryPageOid(s->target(),repo_.object_format()));
    const bool detached=current&&symbolicWorkbenchResult_->status()=="detached";symbolicWorkbenchPreserve_->setVisible(detached);symbolicWorkbenchPreserve_->setEnabled(symbolicWorkbenchPreserveCurrent());symbolicWorkbenchPreserve_->setToolTip(tr("仅定位既有受限保留入口；若当前平台或仓库不支持，则不可用。此页不执行备份、创建或附接。"));
}
