// GD111/112 actual local RefLookup, separate from existing quick dialogs.
namespace {
QString refWorkbenchState(const std::string &x){return x=="direct"?QObject::tr("命中"):x=="missing_object"?QObject::tr("对象缺失"):x=="broken"?QObject::tr("引用损坏"):QObject::tr("符号引用未解析");}
QString refWorkbenchTime(const std::string &date){if(date.empty())return QStringLiteral("—");bool ok=false;const auto raw=qs(date);const auto seconds=raw.toLongLong(&ok);const auto t=ok?QDateTime::fromSecsSinceEpoch(seconds,QTimeZone::utc()):QDateTime{};return t.isValid()?t.toString(Qt::ISODate):raw;}
}
void MainWindow::buildReferenceWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("本地引用查询"),QStringLiteral("git · for-each-ref / show-ref"));referenceWorkbench_=f.page;f.page->setObjectName("referenceWorkbench");
    f.conditions->addWidget(label(tr("查询条件 · 固定仓库"),"section"));
    referenceWorkbenchMode_=new QComboBox;referenceWorkbenchMode_->setObjectName("referenceWorkbenchMode");referenceWorkbenchMode_->addItems({tr("GD-111 遍历引用"),tr("GD-112 查找本地引用")});f.conditions->addWidget(referenceWorkbenchMode_);
    referenceWorkbenchScopeLabel_=label(tr("完整引用前缀"));f.conditions->addWidget(referenceWorkbenchScopeLabel_);
    referenceWorkbenchName_=new QLineEdit;referenceWorkbenchName_->setObjectName("referenceWorkbenchName");referenceWorkbenchName_->setClearButtonEnabled(true);f.conditions->addWidget(referenceWorkbenchName_);
    auto check=[&](const QString &text,const char *name){auto *b=new QCheckBox(text);b->setObjectName(name);f.conditions->addWidget(b);return b;};
    referenceWorkbenchExact_=check(tr("精确核对完整分支或标签路径"),"referenceWorkbenchExact");referenceWorkbenchPeeled_=check(tr("包含已解析标签"),"referenceWorkbenchPeeled");referenceWorkbenchNewest_=check(tr("按提交时间倒序（否则按名称）"),"referenceWorkbenchNewest");referenceWorkbenchMerged_=check(tr("仅显示已合并到打开时 HEAD 的引用"),"referenceWorkbenchMerged");referenceWorkbenchShort_=check(tr("表格缩写标识（所选完整值仍可复制）"),"referenceWorkbenchShort");
    f.conditions->addWidget(label(tr("仅读取本机引用；跟踪引用不是当前服务器状态。精确查询仅本地分支和标签；没有空范围回退。"),"info"));
    referenceWorkbenchStatus_=label({},"info");referenceWorkbenchStatus_->setObjectName("referenceWorkbenchStatus");referenceWorkbenchStatus_->setTextFormat(Qt::PlainText);f.conditions->addWidget(referenceWorkbenchStatus_);f.conditions->addStretch();
    referenceWorkbenchTitle_=label({},"section");f.results->addWidget(referenceWorkbenchTitle_);
    referenceWorkbenchCount_=label(tr("尚未查询"));referenceWorkbenchCount_->setObjectName("referenceWorkbenchCount");referenceWorkbenchCount_->setTextFormat(Qt::PlainText);f.results->addWidget(referenceWorkbenchCount_);
    referenceWorkbenchMergedTarget_=new QLineEdit;referenceWorkbenchMergedTarget_->setObjectName("referenceWorkbenchMergedTarget");referenceWorkbenchMergedTarget_->setReadOnly(true);referenceWorkbenchMergedTarget_->setAccessibleName(tr("已合并判断完整目标"));referenceWorkbenchMergedTarget_->setPlaceholderText(tr("已合并判断目标（完整标识）"));f.results->addWidget(referenceWorkbenchMergedTarget_);
    referenceWorkbenchRows_=new QTableWidget(0,5);referenceWorkbenchRows_->setObjectName("referenceWorkbenchRows");referenceWorkbenchRows_->setHorizontalHeaderLabels({tr("安全显示引用"),tr("对象标识"),tr("状态"),tr("解引用对象"),tr("提交时间 UTC")});referenceWorkbenchRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);referenceWorkbenchRows_->setSelectionBehavior(QAbstractItemView::SelectRows);referenceWorkbenchRows_->setSelectionMode(QAbstractItemView::SingleSelection);referenceWorkbenchRows_->verticalHeader()->hide();referenceWorkbenchRows_->verticalHeader()->setDefaultSectionSize(38);referenceWorkbenchRows_->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);referenceWorkbenchRows_->setMinimumHeight(130);f.results->addWidget(referenceWorkbenchRows_,1);
    referenceWorkbenchSelected_=new QPlainTextEdit;referenceWorkbenchSelected_->setObjectName("referenceWorkbenchSelected");referenceWorkbenchSelected_->setReadOnly(true);referenceWorkbenchSelected_->setLineWrapMode(QPlainTextEdit::WidgetWidth);referenceWorkbenchSelected_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);referenceWorkbenchSelected_->setFixedHeight(92);referenceWorkbenchSelected_->setPlaceholderText(tr("所选完整名称、标识与时间"));f.results->addWidget(referenceWorkbenchSelected_);
    auto action=[&](const QString &text,const char *name){auto *b=button(text);b->setObjectName(name);f.resultActions->addWidget(b);return b;};
    referenceWorkbenchCopyName_=action(tr("复制名称"),"referenceWorkbenchCopyName");referenceWorkbenchCopyOid_=action(tr("复制完整标识"),"referenceWorkbenchCopyOid");referenceWorkbenchCopyPeeled_=action(tr("复制解引用"),"referenceWorkbenchCopyPeeled");f.resultActions->addStretch();referenceWorkbenchCopyAll_=action(tr("复制安全结果"),"referenceWorkbenchCopyAll");
    referenceWorkbenchCommand_=commandPreviewLabel(QStringLiteral("git · local refs"),"referenceWorkbenchCommand");referenceWorkbenchCommand_->setMinimumHeight(42);f.actions->addWidget(commandPreviewPane(referenceWorkbenchCommand_,"referenceWorkbenchCommandScroll"),1);
    referenceWorkbenchClose_=button(tr("返回历史"));referenceWorkbenchClose_->setObjectName("referenceWorkbenchClose");f.actions->addWidget(referenceWorkbenchClose_);referenceWorkbenchRun_=button(tr("刷新列表"),true);referenceWorkbenchRun_->setObjectName("referenceWorkbenchRun");f.actions->addWidget(referenceWorkbenchRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,referenceWorkbenchNav_,pages_,f.page);
    connect(referenceWorkbenchMode_,qOverload<int>(&QComboBox::currentIndexChanged),this,[this]{configureReferenceWorkbench();});
    auto changed=[this]{invalidateReferenceWorkbench();updateReferenceWorkbench();};connect(referenceWorkbenchName_,&QLineEdit::textChanged,this,changed);for(auto *b:{referenceWorkbenchExact_,referenceWorkbenchPeeled_,referenceWorkbenchNewest_,referenceWorkbenchMerged_})connect(b,&QCheckBox::toggled,this,changed);
    connect(referenceWorkbenchShort_,&QCheckBox::toggled,this,[this]{renderReferenceWorkbenchIds();updateReferenceWorkbenchSelection();});connect(referenceWorkbenchRows_,&QTableWidget::itemSelectionChanged,this,&MainWindow::updateReferenceWorkbenchSelection);
    connect(referenceWorkbenchRun_,&QPushButton::clicked,this,&MainWindow::submitReferenceWorkbench);connect(referenceWorkbenchClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    auto selected=[this]{const int row=referenceWorkbenchRows_->currentRow();return referenceWorkbenchCurrent()&&row>=0&&row<referenceWorkbenchResult_->rows_size()&&!referenceWorkbenchRows_->selectedItems().isEmpty()?row:-1;};
    connect(referenceWorkbenchCopyName_,&QPushButton::clicked,this,[this,selected]{const int i=selected();if(i>=0)QApplication::clipboard()->setText(qs(referenceWorkbenchResult_->rows(i).name()));});
    connect(referenceWorkbenchCopyOid_,&QPushButton::clicked,this,[this,selected]{const int i=selected();if(i>=0&&queryPageOid(referenceWorkbenchResult_->rows(i).oid(),repo_.object_format()))QApplication::clipboard()->setText(qs(referenceWorkbenchResult_->rows(i).oid()));});
    connect(referenceWorkbenchCopyPeeled_,&QPushButton::clicked,this,[this,selected]{const int i=selected();if(i>=0&&queryPageOid(referenceWorkbenchResult_->rows(i).peeled_oid(),repo_.object_format()))QApplication::clipboard()->setText(qs(referenceWorkbenchResult_->rows(i).peeled_oid()));});
    connect(referenceWorkbenchCopyAll_,&QPushButton::clicked,this,[this]{if(!referenceWorkbenchCurrent())return;QStringList lines;for(const auto &r:referenceWorkbenchResult_->rows())lines<<QStringList{qs(r.name()),qs(r.oid()),refWorkbenchState(r.state()),qs(r.peeled_oid()),qs(r.date())}.join(" | ");if(!lines.isEmpty())QApplication::clipboard()->setText(lines.join('\n'));});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==referenceWorkbench_;const bool leaving=referenceWorkbenchVisible_&&!now;referenceWorkbenchVisible_=now;if(leaving)invalidateReferenceWorkbench();updateReferenceWorkbench();});configureReferenceWorkbench();
}
void MainWindow::openReferenceWorkbench(){
    if(!hasRepo_||active_||!referenceWorkbench_||pages_->currentWidget()==referenceWorkbench_)return;
    leavePreview();{QSignalBlocker b(referenceWorkbenchMode_);referenceWorkbenchMode_->setCurrentIndex(0);}configureReferenceWorkbench();pages_->setCurrentWidget(referenceWorkbench_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(referenceWorkbenchNav_,0,6);updateReferenceWorkbench();
}
void MainWindow::configureReferenceWorkbench(){
    if(!referenceWorkbench_)return;invalidateReferenceWorkbench();const bool en=referenceWorkbenchMode_->currentIndex()==0;
    {QSignalBlocker a(referenceWorkbenchName_),b(referenceWorkbenchExact_),c(referenceWorkbenchPeeled_),d(referenceWorkbenchNewest_),e(referenceWorkbenchMerged_),f(referenceWorkbenchShort_);referenceWorkbenchName_->setText(en?"refs/heads/":"refs/heads/main");referenceWorkbenchExact_->setChecked(!en);referenceWorkbenchPeeled_->setChecked(false);referenceWorkbenchNewest_->setChecked(en);referenceWorkbenchMerged_->setChecked(false);referenceWorkbenchShort_->setChecked(false);}
    const auto title=en?tr("遍历引用"):tr("查找本地引用");referenceWorkbench_->setAccessibleName(title);referenceWorkbenchTitle_->setText(title+tr(" · 本机结果"));referenceWorkbenchScopeLabel_->setText(en?tr("完整引用前缀"):tr("完整路径或名称后缀"));referenceWorkbenchRun_->setText(en?tr("刷新列表"):tr("验证引用"));
    referenceWorkbenchExact_->setVisible(!en);referenceWorkbenchPeeled_->setVisible(!en);referenceWorkbenchNewest_->setVisible(en);referenceWorkbenchMerged_->setVisible(en);if(pages_->currentWidget()==referenceWorkbench_)if(auto *c=findChild<QLabel*>("shellPageContext"))c->setText(title);updateReferenceWorkbench();
}
std::optional<gitdock::v1::RefLookupQuery> MainWindow::referenceWorkbenchQuery()const{
    if(!hasRepo_||!referenceWorkbench_||referenceWorkbenchMode_->currentIndex()<0||referenceWorkbenchMode_->currentIndex()>1)return std::nullopt;
    const bool en=referenceWorkbenchMode_->currentIndex()==0;const auto text=referenceWorkbenchName_->text();const auto key=utf8(text);
    if(key.empty()||key.size()>240||key.front()=='-'||key.find("..")!=std::string::npos||key.find_first_of("*?[\\~^:")!=std::string::npos)return std::nullopt;for(QChar c:text)if(c.category()==QChar::Other_Control)return std::nullopt;
    if(en&&key.rfind("refs/",0)!=0)return std::nullopt;
    if(!en&&referenceWorkbenchExact_->isChecked()&&!(key.rfind("refs/heads/",0)==0&&key.size()>11||key.rfind("refs/tags/",0)==0&&key.size()>10))return std::nullopt;
    if(en&&referenceWorkbenchMerged_->isChecked()&&!queryPageOid(repo_.head_oid(),repo_.object_format()))return std::nullopt;
    gitdock::v1::RefLookupQuery q;q.set_tree_id(repo_.tree_id());q.set_name(key);q.set_enumerate(en);q.set_exact(!en&&referenceWorkbenchExact_->isChecked());q.set_include_peeled(!en&&referenceWorkbenchPeeled_->isChecked());q.set_newest_first(en&&referenceWorkbenchNewest_->isChecked());q.set_merged_only(en&&referenceWorkbenchMerged_->isChecked());return q;
}
bool MainWindow::referenceWorkbenchCurrent()const{
    const auto q=referenceWorkbenchQuery();return q&&pages_->currentWidget()==referenceWorkbench_&&!active_&&!pending_&&!referenceWorkbenchPending_&&referenceWorkbenchResult_&&referenceWorkbenchGeneration_==generation_&&referenceWorkbenchResult_->has_selection()&&q->SerializeAsString()==referenceWorkbenchResult_->selection().SerializeAsString();
}
void MainWindow::invalidateReferenceWorkbench(){
    if(!referenceWorkbench_)return;
    const bool own=referenceWorkbenchPending_&&active_&&!pending_&&active_->kind==Kind::RefLookupPage&&active_->request.generation()==referenceWorkbenchGeneration_&&generation_==referenceWorkbenchGeneration_&&active_->request.ref_lookup().SerializeAsString()==referenceWorkbenchPending_->SerializeAsString();
    referenceWorkbenchPending_.reset();referenceWorkbenchResult_.reset();referenceWorkbenchGeneration_=0;if(own){++generation_;cancelActive();}
    {QSignalBlocker b(referenceWorkbenchRows_);referenceWorkbenchRows_->setRowCount(0);}referenceWorkbenchMergedTarget_->clear();referenceWorkbenchSelected_->clear();referenceWorkbenchCount_->setText(tr("尚未查询"));referenceWorkbenchStatus_->setText(tr("选择变化，需要显式重新查询。"));updateReferenceWorkbenchSelection();
}
void MainWindow::updateReferenceWorkbench(){
    if(!referenceWorkbench_)return;if((referenceWorkbenchPending_||referenceWorkbenchResult_)&&referenceWorkbenchGeneration_!=generation_)invalidateReferenceWorkbench();
    const bool visible=pages_->currentWidget()==referenceWorkbench_,enabled=visible&&hasRepo_;referenceWorkbenchNav_->setEnabled(hasRepo_&&!active_);referenceWorkbenchMode_->setEnabled(enabled);referenceWorkbenchName_->setEnabled(enabled);for(auto *b:{referenceWorkbenchExact_,referenceWorkbenchPeeled_,referenceWorkbenchNewest_,referenceWorkbenchMerged_,referenceWorkbenchShort_})b->setEnabled(enabled);
    referenceWorkbenchRun_->setEnabled(enabled&&!active_&&!pending_&&referenceWorkbenchQuery().has_value());const bool en=referenceWorkbenchMode_->currentIndex()==0;referenceWorkbenchCopyPeeled_->setVisible(!en&&referenceWorkbenchPeeled_->isChecked());referenceWorkbenchRows_->setColumnHidden(3,en||!referenceWorkbenchPeeled_->isChecked());referenceWorkbenchRows_->setColumnHidden(4,!en);referenceWorkbenchMergedTarget_->setVisible(en&&referenceWorkbenchMerged_->isChecked());
    referenceWorkbenchCommand_->setText((en?QStringLiteral("git for-each-ref"):QStringLiteral("git show-ref"))+tr(" · 固定本机范围 · 原始命令输出未采集"));
    updateReferenceWorkbenchSelection();if(visible&&hasRepo_&&!active_&&!pending_&&!referenceWorkbenchPending_)setStatus(referenceWorkbenchStatus_->text());
}
void MainWindow::submitReferenceWorkbench(){
    const auto q=referenceWorkbenchQuery();if(!q||active_||pending_||pages_->currentWidget()!=referenceWorkbench_)return;invalidateReferenceWorkbench();referenceWorkbenchPending_=*q;referenceWorkbenchGeneration_=generation_+1;referenceWorkbenchStatus_->setText(tr("正在查询；改变范围将取消旧选择。"));gitdock::v1::Request r;*r.mutable_ref_lookup()=*q;queue({Kind::RefLookupPage,std::move(r)});
}
void MainWindow::failReferenceWorkbench(const gitdock::v1::RefLookupQuery &q,const gitdock::v1::Failure &f){
    if(!referenceWorkbenchPending_||referenceWorkbenchGeneration_!=generation_||q.SerializeAsString()!=referenceWorkbenchPending_->SerializeAsString())return;invalidateReferenceWorkbench();referenceWorkbenchCount_->setText(tr("查询未完成；结果未知"));referenceWorkbenchStatus_->setText(qs(f.message()));updateReferenceWorkbench();
}
void MainWindow::showReferenceWorkbench(const gitdock::v1::RefLookupQuery &q,const gitdock::v1::RefLookupResult &v,bool canceled){
    const auto current=referenceWorkbenchQuery();if(canceled||!current||!referenceWorkbenchPending_||generation_!=referenceWorkbenchGeneration_||q.SerializeAsString()!=referenceWorkbenchPending_->SerializeAsString()||q.SerializeAsString()!=current->SerializeAsString()){invalidateReferenceWorkbench();updateReferenceWorkbench();return;}
    auto oid=[this](const std::string &id){return queryPageOid(id,repo_.object_format());};
    bool ok=v.has_selection()&&v.selection().SerializeAsString()==q.SerializeAsString()&&v.rows_size()<=256&&(!q.exact()||v.rows_size()<=1)&&(q.merged_only()?oid(v.merged_target())&&v.merged_target()==repo_.head_oid():v.merged_target().empty());
    for(const auto &r:v.rows()){
        const auto &state=r.state();const bool direct=state=="direct",missing=state=="missing_object";bool dateOk=false;if(!r.date().empty())qs(r.date()).toLongLong(&dateOk);
        ok &= !r.name().empty()&&r.name().size()<=4096&&(direct||missing||state=="broken"||state=="symbolic")&&(!q.enumerate()||direct)&&(!(direct||missing)||oid(r.oid()))&&(r.oid().empty()||oid(r.oid()))&&(r.peeled_oid().empty()||(q.include_peeled()&&direct&&oid(r.peeled_oid())))&&(r.date().empty()||(q.enumerate()&&dateOk));
    }
    if(!ok){invalidateReferenceWorkbench();referenceWorkbenchCount_->setText(tr("响应未通过核对；结果未知"));referenceWorkbenchStatus_->setText(tr("引用查询范围或条目不一致，未显示。"));updateReferenceWorkbench();return;}
    referenceWorkbenchPending_.reset();referenceWorkbenchResult_=v;
    {QSignalBlocker b(referenceWorkbenchRows_);referenceWorkbenchRows_->setRowCount(v.rows_size());for(int i=0;i<v.rows_size();++i){const auto &r=v.rows(i);const QStringList cols{qs(r.name()),qs(r.oid()),refWorkbenchState(r.state()),qs(r.peeled_oid()),refWorkbenchTime(r.date())};for(int j=0;j<cols.size();++j){auto *item=new QTableWidgetItem(cols[j]);item->setData(Qt::UserRole,cols[j]);item->setToolTip(j==4&&!r.date().empty()?cols[j]+tr("\nUnix 秒：%1").arg(qs(r.date())):cols[j]);if(j==2)item->setForeground(QColor(r.state()=="direct"?"#087850":"#BD3443"));referenceWorkbenchRows_->setItem(i,j,item);}}referenceWorkbenchRows_->clearSelection();}
    referenceWorkbenchMergedTarget_->setText(qs(v.merged_target()));referenceWorkbenchCount_->setText(v.rows_size()?tr("共 %1 项本机观察").arg(v.rows_size()):q.enumerate()?tr("没有匹配前缀；请修改范围，不扩大查询。"):tr("不存在匹配引用（读取成功）"));referenceWorkbenchStatus_->setText(tr("当前结果与查询一致。安全显示名称可能已隐藏敏感内容；不代表远端状态。"));renderReferenceWorkbenchIds();updateReferenceWorkbench();
}
void MainWindow::renderReferenceWorkbenchIds(){
    if(!referenceWorkbenchCurrent())return;const auto &v=*referenceWorkbenchResult_;const bool shortId=referenceWorkbenchShort_->isChecked();const int width=repo_.object_format()=="sha256"?64:40;auto *table=referenceWorkbenchRows_;
    QSignalBlocker b(table);for(int i=0;i<v.rows_size();++i)for(int j:{1,3})if(auto *item=table->item(i,j)){const auto id=qs(j==1?v.rows(i).oid():v.rows(i).peeled_oid());item->setText(shortId?id.left(12):id);item->setToolTip(id);item->setData(Qt::UserRole,id);}
    table->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);table->setColumnWidth(0,260);table->setColumnWidth(1,table->fontMetrics().horizontalAdvance(QString(shortId?12:width,QChar('0')))+28);table->setColumnWidth(2,110);table->setColumnWidth(3,table->columnWidth(1));table->setColumnWidth(4,190);
}
void MainWindow::updateReferenceWorkbenchSelection(){
    if(!referenceWorkbenchRows_)return;const int row=referenceWorkbenchRows_->currentRow();const bool current=referenceWorkbenchCurrent();const auto *r=current&&row>=0&&row<referenceWorkbenchResult_->rows_size()&&!referenceWorkbenchRows_->selectedItems().isEmpty()?&referenceWorkbenchResult_->rows(row):nullptr;
    referenceWorkbenchSelected_->setPlainText(r?tr("安全显示名称：%1\n完整标识：%2\n状态：%3\n完整解引用：%4\n提交时间：%5").arg(qs(r->name()),qs(r->oid()),refWorkbenchState(r->state()),qs(r->peeled_oid()),refWorkbenchTime(r->date())):QString{});
    referenceWorkbenchCopyName_->setEnabled(r&&!r->name().empty());referenceWorkbenchCopyOid_->setEnabled(r&&queryPageOid(r->oid(),repo_.object_format()));referenceWorkbenchCopyPeeled_->setEnabled(r&&queryPageOid(r->peeled_oid(),repo_.object_format()));referenceWorkbenchCopyAll_->setEnabled(current&&referenceWorkbenchResult_->rows_size()>0);
}
