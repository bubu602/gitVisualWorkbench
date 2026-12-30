// GD111/GD112: actual typed reference result and retained query scope.
// This is the existing dialog route, not a new shell or additional native
// permission. Returned names retain core redaction; never reconstruct them.
void MainWindow::showReferenceLookupResult(const gitdock::v1::RefLookupResult &v){
    const auto &q=v.selection();const auto gen=generation_;const size_t width=repo_.object_format()=="sha256"?64u:40u;
    const auto validOid=[width](const std::string &x){return x.size()==width&&x.find_first_not_of("0123456789abcdef")==std::string::npos&&x.find_first_not_of('0')!=std::string::npos;};
    if(!v.has_selection()||q.tree_id()!=repo_.tree_id()||v.rows_size()>256||(q.merged_only()?!validOid(v.merged_target())||v.merged_target()!=repo_.head_oid():!v.merged_target().empty())){offline(tr("引用查询响应范围不一致"));return;}
    for(const auto &row:v.rows()){
        const auto &state=row.state();const bool direct=state=="direct",missing=state=="missing_object",broken=state=="broken",symbolic=state=="symbolic";
        bool dateOk=false;if(!row.date().empty())qs(row.date()).toLongLong(&dateOk);
        if(row.name().empty()||!(direct||missing||broken||symbolic)||(q.enumerate()&&!direct)||((direct||missing)&&!validOid(row.oid()))||(!row.oid().empty()&&!validOid(row.oid()))||(!row.peeled_oid().empty()&&(!q.include_peeled()||!direct||!validOid(row.peeled_oid())))||(!row.date().empty()&&(!q.enumerate()||!dateOk))){offline(tr("引用条目响应不一致"));return;}
    }
    QDialog dlg(this);dlg.setWindowTitle(q.enumerate()?tr("遍历引用结果"):tr("查找本地引用结果"));dlg.resize(1240,640);auto *l=column(&dlg,18);
    auto *heading=new QHBoxLayout;heading->addWidget(label(q.enumerate()?tr("遍历引用"):tr("查找本地引用"),"title"));heading->addWidget(label(q.enumerate()?QStringLiteral("git for-each-ref"):QStringLiteral("git show-ref"),"info"));heading->addStretch();heading->addWidget(label(tr("只读")));
    l->addLayout(heading);l->addWidget(line());
    auto *split=new QSplitter(Qt::Horizontal,&dlg);split->setObjectName("refLookupReviewSplit");split->setChildrenCollapsible(false);l->addWidget(split,1);
    auto *left=new QWidget;auto *conditions=column(left,12);conditions->addWidget(label(tr("查询条件"),"section"));
    conditions->addWidget(label(q.enumerate()?tr("引用前缀"):tr("名称或完整路径")));
    auto *name=new QLineEdit(qs(q.name()));name->setObjectName("refLookupResultScope");conditions->addWidget(name);
    auto *exact=new QCheckBox(tr("精确核对完整分支或标签路径"));exact->setChecked(q.exact());exact->setObjectName("refLookupResultExact");exact->setVisible(!q.enumerate());conditions->addWidget(exact);
    auto *peeled=new QCheckBox(tr("包含已解析标签"));peeled->setChecked(q.include_peeled());peeled->setObjectName("refLookupResultPeeled");peeled->setVisible(!q.enumerate());conditions->addWidget(peeled);
    auto *newest=new QCheckBox(tr("按提交时间倒序（否则按名称）"));newest->setObjectName("refLookupResultNewest");newest->setChecked(q.newest_first());newest->setVisible(q.enumerate());conditions->addWidget(newest);
    auto *merged=new QCheckBox(tr("仅显示已合并到打开时 HEAD 的引用"));merged->setObjectName("refLookupResultMerged");merged->setChecked(q.merged_only());merged->setVisible(q.enumerate());conditions->addWidget(merged);
    conditions->addWidget(label(q.enumerate()?tr("只显示实际前缀匹配项，未返回的引用不作判断。"):tr("只显示实际本地分支与标签匹配项；未返回的引用不作判断。"),"info"));
    conditions->addStretch();auto *scopeState=label(tr("当前结果与所选条件一致。"),"info");scopeState->setObjectName("refLookupResultScopeState");conditions->addWidget(scopeState);
    auto *leftScroll=new QScrollArea;leftScroll->setWidgetResizable(true);leftScroll->setFrameShape(QFrame::NoFrame);leftScroll->setWidget(left);leftScroll->setMinimumWidth(200);split->addWidget(leftScroll);
    auto *right=new QWidget;auto *results=column(right,12);auto *state=label(v.rows_size()==0?(q.enumerate()?tr("无匹配前缀，请修改范围"):tr("不存在匹配引用")):tr("共 %1 项本地观察").arg(v.rows_size()));state->setObjectName("refLookupStatus");results->addWidget(state);
    QLineEdit *mergedTarget=nullptr;if(!v.merged_target().empty()){mergedTarget=new QLineEdit(qs(v.merged_target()));mergedTarget->setObjectName("refLookupMergedTarget");mergedTarget->setReadOnly(true);mergedTarget->setAccessibleName(tr("已合并判断的固定目标"));results->addWidget(label(tr("已合并判断目标（完整标识）")));results->addWidget(mergedTarget);}
    auto *table=new QTableWidget(v.rows_size(),5);table->setObjectName("refLookupRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->setHorizontalHeaderLabels({tr("安全显示引用"),tr("完整对象"),tr("匹配状态"),tr("解引用对象"),tr("提交时间（UTC）")});table->verticalHeader()->hide();table->verticalHeader()->setDefaultSectionSize(42);table->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);
    const auto refWidth=std::max(235,table->fontMetrics().horizontalAdvance(QStringLiteral("refs/heads/feature/example"))+32);
    const auto oidWidth=table->fontMetrics().horizontalAdvance(QString(int(width),QChar('0')))+36;
    table->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);table->setColumnWidth(0,refWidth);table->setColumnWidth(1,oidWidth);table->setColumnWidth(2,115);table->setColumnWidth(3,oidWidth);table->setColumnWidth(4,190);
    table->setColumnHidden(3,!q.include_peeled());table->setColumnHidden(4,!q.enumerate());
    QStringList output;
    for(int i=0;i<v.rows_size();++i){const auto &row=v.rows(i);
        const auto status=row.state()=="direct"?tr("命中"):row.state()=="broken"?tr("引用损坏"):row.state()=="symbolic"?tr("符号引用未解析"):tr("对象缺失");
        const auto rawUnix=qs(row.date());bool ok=false;const auto seconds=rawUnix.toLongLong(&ok);const auto time=ok?QDateTime::fromSecsSinceEpoch(seconds,QTimeZone::utc()):QDateTime{};
        const auto showTime=rawUnix.isEmpty()?tr("—"):time.isValid()?time.toString(Qt::ISODate):rawUnix;
        const QStringList rawCols={qs(row.name()),qs(row.oid()),status,qs(row.peeled_oid()),rawUnix};
        const QStringList shownCols={rawCols[0],rawCols[1],status,rawCols[3],showTime};output.append(rawCols.join(QStringLiteral(" | ")));
        for(int j=0;j<5;++j){auto *item=new QTableWidgetItem(shownCols[j]);item->setToolTip(j==4&&!rawUnix.isEmpty()?tr("%1\nUnix 秒：%2").arg(showTime,rawUnix):shownCols[j]);if(j==2)item->setForeground(row.state()=="direct"?QColor("#087850"):QColor("#BD3443"));table->setItem(i,j,item);}
    }
    results->addWidget(table,1);
    auto *details=new QFormLayout;
    auto *selectedName=new QLineEdit;selectedName->setObjectName("refLookupSelectedName");selectedName->setReadOnly(true);selectedName->setAccessibleName(tr("所选安全显示引用名称"));
    auto *selectedOid=new QLineEdit;selectedOid->setObjectName("refLookupSelectedOid");selectedOid->setReadOnly(true);selectedOid->setAccessibleName(tr("所选完整对象标识"));
    auto *selectedPeeled=new QLineEdit(right);selectedPeeled->setObjectName("refLookupSelectedPeeled");selectedPeeled->setReadOnly(true);selectedPeeled->setAccessibleName(tr("所选完整解引用对象"));
    details->addRow(tr("所选名称"),selectedName);details->addRow(tr("完整对象"),selectedOid);if(q.include_peeled())details->addRow(tr("完整解引用对象"),selectedPeeled);else selectedPeeled->setVisible(false);
    results->addLayout(details);
    auto *copies=new QHBoxLayout;auto *copyName=button(tr("复制所选名称"));copyName->setObjectName("refLookupCopyName");copies->addWidget(copyName);
    auto *copyOid=button(tr("复制完整标识"),true);copyOid->setObjectName("refLookupCopyOid");copies->addWidget(copyOid);
    auto *copyPeeled=button(tr("复制解引用标识"));copyPeeled->setVisible(q.include_peeled());copyPeeled->setObjectName("refLookupCopyPeeled");copies->addWidget(copyPeeled);
    auto *copyAll=button(tr("复制安全结果"));copyAll->setObjectName("refLookupCopyAll");copies->addWidget(copyAll);results->addLayout(copies);
    auto *rightScroll=new QScrollArea;rightScroll->setWidgetResizable(true);rightScroll->setFrameShape(QFrame::NoFrame);rightScroll->setWidget(right);rightScroll->setMinimumWidth(220);split->addWidget(rightScroll);split->setSizes({350,850});split->setStretchFactor(1,1);
    auto *footer=new QHBoxLayout;auto *scope=commandPreviewLabel(q.enumerate()?QStringLiteral("git for-each-ref"):QStringLiteral("git show-ref"),"refLookupCommandScope");scope->setMinimumHeight(42);footer->addWidget(commandPreviewPane(scope,"refLookupCommandScroll"),1);
    auto *close=button(tr("关闭"));footer->addWidget(close);connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
    auto *refresh=button(q.enumerate()?tr("刷新列表"):tr("验证引用"),true);refresh->setObjectName("refLookupResultRefresh");footer->addWidget(refresh);l->addLayout(footer);
    auto selectedQuery=[&]{auto next=q;next.set_name(utf8(name->text()));next.set_exact(!q.enumerate()&&exact->isChecked());next.set_include_peeled(!q.enumerate()&&peeled->isChecked());next.set_newest_first(q.enumerate()&&newest->isChecked());next.set_merged_only(q.enumerate()&&merged->isChecked());return next;};
    bool scopeEdited=false;
    auto stillCurrent=[&]{return !scopeEdited&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==q.tree_id()&&pages_->currentWidget()==historyPage_&&selectedQuery().SerializeAsString()==q.SerializeAsString();};
    auto currentRow=[&]{const int row=table->currentRow();return row>=0&&row<v.rows_size()&&!table->selectedItems().isEmpty()?row:-1;};
    auto update=[&]{
        const bool current=stillCurrent();const int row=current?currentRow():-1;const auto *selected=row>=0?&v.rows(row):nullptr;
        selectedName->setText(selected?qs(selected->name()):QString());selectedOid->setText(selected?qs(selected->oid()):QString());selectedPeeled->setText(selected?qs(selected->peeled_oid()):QString());if(mergedTarget)mergedTarget->setText(current?qs(v.merged_target()):QString());
        copyName->setEnabled(selected&&!selected->name().empty());copyOid->setEnabled(selected&&validOid(selected->oid()));copyPeeled->setEnabled(selected&&validOid(selected->peeled_oid()));copyAll->setEnabled(current&&!output.isEmpty());
        table->setEnabled(current);scopeState->setText(current?tr("当前结果与所选条件一致。安全显示名称可能已隐藏敏感内容。"):tr("条件已变化；旧结果不再可复制。请重新查询。"));refresh->setEnabled(!name->text().trimmed().isEmpty());
    };
    auto edited=[&]{scopeEdited=true;update();};connect(name,&QLineEdit::textChanged,&dlg,edited);for(auto *box:{exact,peeled,newest,merged})connect(box,&QCheckBox::toggled,&dlg,edited);connect(table,&QTableWidget::itemSelectionChanged,&dlg,update);
    connect(copyName,&QPushButton::clicked,&dlg,[&]{const auto row=currentRow();if(stillCurrent()&&row>=0)QApplication::clipboard()->setText(qs(v.rows(row).name()));});
    connect(copyOid,&QPushButton::clicked,&dlg,[&]{const auto row=currentRow();if(stillCurrent()&&row>=0&&validOid(v.rows(row).oid()))QApplication::clipboard()->setText(qs(v.rows(row).oid()));});
    connect(copyPeeled,&QPushButton::clicked,&dlg,[&]{const auto row=currentRow();if(stillCurrent()&&row>=0&&validOid(v.rows(row).peeled_oid()))QApplication::clipboard()->setText(qs(v.rows(row).peeled_oid()));});
    connect(copyAll,&QPushButton::clicked,&dlg,[&]{if(stillCurrent())QApplication::clipboard()->setText(output.join(QStringLiteral("\n")));});
    bool rerun=false;connect(refresh,&QPushButton::clicked,&dlg,[&]{rerun=true;dlg.accept();});if(v.rows_size()>0){table->setCurrentCell(0,0);table->selectRow(0);}update();
    if(dlg.exec()==QDialog::Accepted&&rerun&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==q.tree_id()&&pages_->currentWidget()==historyPage_){gitdock::v1::Request req;*req.mutable_ref_lookup()=selectedQuery();queue({Kind::RefLookup,std::move(req)});}
}
