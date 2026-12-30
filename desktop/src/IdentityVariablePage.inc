// GD118: existing direct local config, isolated fixed-role native git var.
// Never infer effective environment identity or retain raw native email.
namespace {
bool identityPageRoleValid(const QString &role){return role=="author"||role=="committer";}
bool identityPageReceiptValid(const gitdock::v1::IdentityVariableQuery &q,const gitdock::v1::IdentityVariableResult &v){
    const bool verified=v.status()=="local_pair_verified",invalid=v.status()=="local_pair_invalid",missing=v.status()=="missing",ambiguous=v.status()=="ambiguous";
    if(v.tree_id()!=q.tree_id()||v.role()!=q.role()||!identityPageRoleValid(qs(q.role()))||v.effective_available()||
       v.native_local_check()!=verified||(!verified&&!invalid&&!missing&&!ambiguous)||
       (v.name_count()!=1&&!v.display_name().empty())||(v.email_count()!=1&&v.email_configured()))return false;
    const bool repeated=v.name_count()>1||v.email_count()>1;
    if(ambiguous!=repeated)return false;
    const bool pair=v.name_count()==1&&v.email_count()==1&&v.email_configured()&&!v.display_name().empty();
    return (verified||invalid)==pair&&missing==(!pair&&!repeated);
}
QStringList identityPageValues(const gitdock::v1::IdentityVariableResult &v){
    return {v.name_count()>1?QObject::tr("重复，未披露单值"):v.display_name().empty()?QObject::tr("缺少"):qs(v.display_name()),
        v.email_count()>1?QObject::tr("重复，未披露单值"):v.email_configured()?QObject::tr("已配置（原值隐藏）"):QObject::tr("缺少"),
        QObject::tr("未知（未读取）")};
}
}
void MainWindow::buildIdentityVariablePage(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("Git 逻辑变量"),QStringLiteral("git var"));
    identityPage_=f.page;f.page->setObjectName("identityVariablePage");f.page->setAccessibleName(tr("Git 逻辑变量"));
    f.conditions->addWidget(label(tr("查询条件"),"section"));f.conditions->addWidget(label(tr("变量名称")));
    identityPageRole_=new QComboBox;identityPageRole_->setObjectName("identityPageRole");
    identityPageRole_->addItem(tr("作者 · GIT_AUTHOR_IDENT"),"author");identityPageRole_->addItem(tr("提交者 · GIT_COMMITTER_IDENT"),"committer");f.conditions->addWidget(identityPageRole_);
    f.conditions->addWidget(label(tr("查看范围")));
    auto *scope=new QLineEdit(tr("当前仓库 · 直接配置"));scope->setObjectName("identityPageScope");scope->setReadOnly(true);f.conditions->addWidget(scope);
    f.conditions->addWidget(label(tr("仅支持所选作者或提交者角色，使用隔离本机原生校验。全局、系统、包含配置和真实环境覆盖未读取。真实时区及实际生效身份未知。"),"info"));
    identityPageStatus_=label(tr("请选择角色并明确读取。"),"info");identityPageStatus_->setObjectName("identityPageStatus");f.conditions->addWidget(identityPageStatus_);f.conditions->addStretch();
    f.results->addWidget(label(tr("所选身份字段 · 脱敏观察"),"section"));
    identityPageViews_=new QStackedWidget;f.results->addWidget(identityPageViews_,1);
    identityPageRows_=new QTableWidget(0,3);identityPageRows_->setObjectName("identityPageRows");
    identityPageRows_->setHorizontalHeaderLabels({tr("字段"),tr("内容"),tr("来源")});identityPageRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);
    identityPageRows_->setSelectionBehavior(QAbstractItemView::SelectRows);identityPageRows_->setSelectionMode(QAbstractItemView::SingleSelection);
    reviewPathTable(identityPageRows_);identityPageRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);
    identityPageRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);identityPageRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Interactive);identityPageRows_->setColumnWidth(2,150);
    identityPageViews_->addWidget(identityPageRows_);
    identityPageMasked_=new QPlainTextEdit;identityPageMasked_->setObjectName("identityPageMasked");identityPageMasked_->setReadOnly(true);identityPageViews_->addWidget(identityPageMasked_);
    auto *actions=f.resultActions;identityPageCopy_=button(tr("复制所选脱敏值"));identityPageCopy_->setObjectName("identityPageCopy");actions->addWidget(identityPageCopy_);actions->addStretch();
    identityPageRaw_=button(tr("脱敏输出摘要"));identityPageRaw_->setObjectName("identityPageRaw");actions->addWidget(identityPageRaw_);
    identityPageSettings_=button(tr("查看仓库身份设置"));identityPageSettings_->setObjectName("identityPageSettings");actions->addWidget(identityPageSettings_);
    identityPageCommand_=commandPreviewLabel(QStringLiteral("git var GIT_AUTHOR_IDENT"),"identityPageCommand");identityPageCommand_->setMinimumHeight(44);
    f.actions->addWidget(commandPreviewPane(identityPageCommand_,"identityPageCommandScroll"),1);
    identityPageClose_=button(tr("返回历史"));identityPageClose_->setObjectName("identityPageClose");f.actions->addWidget(identityPageClose_);
    identityPageRun_=button(tr("读取所选身份"),true);identityPageRun_->setObjectName("identityPageRun");f.actions->addWidget(identityPageRun_);
    if(f.split)f.split->setSizes({320,520});pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,identityPageNav_,pages_,identityPage_);
    connect(identityPageRole_,qOverload<int>(&QComboBox::currentIndexChanged),this,[this]{
        if(pages_->currentWidget()!=identityPage_)return;
        if(identityPagePending_){identityPagePending_.reset();if(pending_&&pending_->kind==Kind::IdentityVariablePage)pending_.reset();
            ++generation_;if(active_&&active_->kind==Kind::IdentityVariablePage&&!pending_)cancelActive();}
        clearIdentityVariablePageReceipt();identityPageStatus_->setText(tr("身份角色已变化；旧结果失效，请重新读取。"));updateIdentityVariablePage();
    });
    connect(identityPageRun_,&QPushButton::clicked,this,[this]{
        updateIdentityVariablePage();if(!identityPageRun_->isEnabled())return;
        gitdock::v1::IdentityVariableQuery q;q.set_tree_id(identityPageTree_);q.set_role(utf8(identityPageRole_->currentData().toString()));
        clearIdentityVariablePageReceipt();identityPagePending_=q;identityPageGeneration_=generation_+1;identityPageStatus_->setText(tr("正在隔离核验所选角色；可更换角色。"));
        gitdock::v1::Request r;*r.mutable_identity_variable()=q;queue({Kind::IdentityVariablePage,std::move(r)});
    });
    connect(identityPageRows_,&QTableWidget::itemSelectionChanged,this,&MainWindow::updateIdentityVariablePage);
    connect(identityPageRows_,&QTableWidget::currentCellChanged,this,&MainWindow::updateIdentityVariablePage);
    connect(identityPageRaw_,&QPushButton::clicked,this,[this]{
        if(!identityVariablePageCurrent())return;identityPageViews_->setCurrentWidget(identityPageViews_->currentWidget()==identityPageRows_?static_cast<QWidget*>(identityPageMasked_):identityPageRows_);updateIdentityVariablePage();
    });
    connect(identityPageCopy_,&QPushButton::clicked,this,[this]{
        updateIdentityVariablePage();if(!identityPageCopy_->isEnabled())return;
        const int row=identityPageRows_->currentRow();const auto values=identityPageValues(*identityPageReceipt_);
        if(row>=0&&row<values.size()&&identityPageRows_->item(row,1)->text()==values[row])QApplication::clipboard()->setText(values[row]);
    });
    connect(identityPageSettings_,&QPushButton::clicked,this,[this]{
        if(identityVariablePageCurrent()&&localConfig_&&localConfig_->isEnabled())localConfig_->click(); // separate read-only form; no personal-field consent
    });
    connect(identityPageClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=identityPage_)retireIdentityVariablePage();updateIdentityVariablePage();});
    updateIdentityVariablePage();
}
void MainWindow::clearIdentityVariablePageReceipt(){
    if(!identityPage_)return;identityPageReceipt_.reset();const QSignalBlocker block(identityPageRows_);
    identityPageRows_->setRowCount(0);identityPageMasked_->clear();identityPageViews_->setCurrentWidget(identityPageRows_);
}
void MainWindow::retireIdentityVariablePage(){
    if(!identityPage_||identityPageTree_.empty())return;identityPageTree_.clear();identityPagePending_.reset();identityPageGeneration_=0;
    if(pending_&&pending_->kind==Kind::IdentityVariablePage){pending_.reset();++generation_;}
    if(active_&&active_->kind==Kind::IdentityVariablePage&&!pending_){++generation_;cancelActive();}
    clearIdentityVariablePageReceipt();const QSignalBlocker block(identityPageRole_);identityPageRole_->setCurrentIndex(0);
}
void MainWindow::openIdentityVariablePage(){
    if(!hasRepo_||active_||pending_||pages_->currentWidget()==identityPage_||identityVariableSink_)return;
    leavePreview();retireIdentityVariablePage();identityPageTree_=repo_.tree_id();identityPageStatus_->setText(tr("请选择角色并明确读取。"));pages_->setCurrentWidget(identityPage_);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(identityPageNav_,0,6);updateIdentityVariablePage();
}
bool MainWindow::identityVariablePageCurrent() const{
    return identityPageReceipt_&&hasRepo_&&core_.ready()&&!active_&&!pending_&&!identityPageTree_.empty()&&identityPageTree_==repo_.tree_id()&&
        pages_->currentWidget()==identityPage_&&identityPageGeneration_==generation_&&identityPageReceipt_->tree_id()==identityPageTree_&&
        qs(identityPageReceipt_->role())==identityPageRole_->currentData().toString();
}
void MainWindow::updateIdentityVariablePage(){
    if(!identityPage_)return;identityPageNav_->setEnabled(hasRepo_&&!active_&&!pending_&&!identityVariableSink_);
    if(pages_->currentWidget()!=identityPage_)return;
    const bool scope=hasRepo_&&core_.ready()&&!identityPageTree_.empty()&&repo_.tree_id()==identityPageTree_;
    if(!scope){retireIdentityVariablePage();identityPageStatus_->setText(tr("仓库范围已失效，请返回重新打开。"));}
    if(identityPagePending_&&identityPageGeneration_!=generation_){identityPagePending_.reset();identityPageStatus_->setText(tr("原查询已失效，请重新读取。"));}
    if(identityPageReceipt_&&!identityVariablePageCurrent()){clearIdentityVariablePageReceipt();identityPageStatus_->setText(tr("原身份观察已失效，请重新读取。"));}
    const bool editable=scope&&(!active_||active_->kind==Kind::IdentityVariablePage)&&(!pending_||pending_->kind==Kind::IdentityVariablePage);
    const auto role=identityPageRole_->currentData().toString();identityPageRole_->setEnabled(editable);identityPageRun_->setEnabled(editable&&!identityPagePending_&&identityPageRoleValid(role));
    identityPageCommand_->setText(role=="committer"?QStringLiteral("git var GIT_COMMITTER_IDENT"):QStringLiteral("git var GIT_AUTHOR_IDENT"));
    const bool ready=identityVariablePageCurrent();identityPageSettings_->setEnabled(ready);identityPageRaw_->setEnabled(ready);
    identityPageRaw_->setText(identityPageViews_->currentWidget()==identityPageMasked_?tr("返回字段列表"):tr("脱敏输出摘要"));
    const int row=identityPageRows_->currentRow();const auto selected=identityPageRows_->selectionModel()->selectedRows(0);
    identityPageCopy_->setEnabled(ready&&identityPageViews_->currentWidget()==identityPageRows_&&selected.size()==1&&selected.front().row()==row&&row>=0&&row<identityPageRows_->rowCount()&&identityPageRows_->item(row,1));
}
void MainWindow::showIdentityVariablePage(const gitdock::v1::IdentityVariableQuery &q,const gitdock::v1::IdentityVariableResult *v,const QString &error){
    if(!identityPagePending_||identityPageGeneration_!=generation_||q.SerializeAsString()!=identityPagePending_->SerializeAsString()||
       q.tree_id()!=identityPageTree_||q.tree_id()!=repo_.tree_id()||qs(q.role())!=identityPageRole_->currentData().toString())return;
    identityPagePending_.reset();clearIdentityVariablePageReceipt();
    if(!v||!identityPageReceiptValid(q,*v)){identityPageStatus_->setText(v?tr("实际身份响应不一致；未显示。"):tr("查询未完成：%1").arg(error));updateIdentityVariablePage();return;}
    identityPageReceipt_=*v;const auto role=q.role()=="author"?tr("作者"):tr("提交者");
    identityPageStatus_->setText(tr("%1 · %2；实际生效身份未知%3").arg(role,v->status()=="local_pair_verified"?tr("本地身份对通过隔离原生校验"):v->status()=="local_pair_invalid"?tr("本地身份对未通过隔离校验"):v->status()=="missing"?tr("本地身份缺少必要配置"):tr("本地身份配置重复"),v->include_present()?tr("（包含配置未展开）"):QString()));
    const QStringList fields{tr("姓名"),tr("邮箱"),tr("有效身份")},sources{tr("直接 user.name"),tr("直接 user.email"),tr("未读取环境和外部配置")};
    const auto values=identityPageValues(*v);QStringList masked{tr("本机隔离校验的脱敏字段摘要；不保留原始 Git 输出、真实时区或邮箱原值。"),identityPageStatus_->text()};
    {const QSignalBlocker block(identityPageRows_);identityPageRows_->setRowCount(3);for(int i=0;i<3;++i){
        masked<<fields[i]+QStringLiteral(" | ")+values[i]+QStringLiteral(" | ")+sources[i];const QStringList cells{fields[i],values[i],sources[i]};
        for(int j=0;j<3;++j){auto *item=new QTableWidgetItem(cells[j]);item->setToolTip(QStringLiteral("<qt>%1</qt>").arg(cells[j].toHtmlEscaped()));item->setData(Qt::AccessibleTextRole,cells[j]);identityPageRows_->setItem(i,j,item);}
    }}
    identityPageMasked_->setPlainText(masked.join("\n"));if(!active_&&!pending_)setStatus(identityPageStatus_->text());updateIdentityVariablePage();
}
