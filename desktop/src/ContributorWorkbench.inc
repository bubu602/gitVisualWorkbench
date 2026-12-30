// GD065: live fixed-range statistics. Reuse the typed read-only native
// query and independent expansion; the existing quick modal is unchanged.
namespace {
bool sameContributorRange(gitdock::v1::ContributorQuery a,gitdock::v1::ContributorQuery b){
    a.clear_expansion();b.clear_expansion();return a.SerializeAsString()==b.SerializeAsString();
}
}
void MainWindow::buildContributorWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("贡献者统计"),QStringLiteral("git · fixed contributor sample"));contributorWorkbench_=f.page;f.page->setObjectName("contributorWorkbench");f.page->setAccessibleName(tr("贡献者统计"));
    // This actual narrow document contains full fixed IDs on both sides,
    // plus the ranked overview. Keep both panes proportionate and compact
    // instead of letting one be squeezed to the shared default minimum.
    // The genuine expanded group must remain visible together with the
    // ranked rows at both workbench sizes. Reserve vertical space in this
    // page only; keep each table's own scrollbars for larger real samples.
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);
    for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,6,6,6);pane->setSpacing(4);}
    f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.page->setStyleSheet(QStringLiteral(
        "QWidget#contributorWorkbench QLabel#section {font-size:15px;}"
        "QWidget#contributorWorkbench QLabel#info, QWidget#contributorWorkbench QLabel#contributorWorkbenchSummary {padding:3px 4px;}"
        "QWidget#contributorWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;}"
        "QWidget#contributorWorkbench QPushButton {padding:4px 8px;}"
        "QWidget#contributorWorkbench QHeaderView::section {padding:3px 4px;}"
        "QWidget#contributorWorkbench QTableView::item {padding:2px;}"));
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({440,460});
    auto oidFont=QFontDatabase::systemFont(QFontDatabase::FixedFont);oidFont.setPixelSize(13);
    f.conditions->addWidget(label(tr("查询条件 · 固定修订区间"),"section"));
    f.conditions->addWidget(label(tr("起点（排除该提交及其祖先）")));contributorWorkbenchBase_=new QLineEdit;contributorWorkbenchBase_->setObjectName("contributorWorkbenchBase");contributorWorkbenchBase_->setPlaceholderText(tr("完整提交 ID"));f.conditions->addWidget(contributorWorkbenchBase_);
    f.conditions->addWidget(label(tr("终点（完整提交 ID）")));contributorWorkbenchTip_=new QLineEdit;contributorWorkbenchTip_->setObjectName("contributorWorkbenchTip");contributorWorkbenchTip_->setPlaceholderText(tr("完整提交 ID"));f.conditions->addWidget(contributorWorkbenchTip_);
    for(auto *field:{contributorWorkbenchBase_,contributorWorkbenchTip_}){
        field->setFont(oidFont);field->setMinimumWidth(0);field->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);
        // Longer exact IDs remain horizontally navigable and selectable,
        // rather than being replaced by an abbreviation or hidden value.
        connect(field,&QLineEdit::textChanged,this,[this,field](const QString &value){
            const bool exact=hasRepo_&&queryPageOid(utf8(value),repo_.object_format());
            field->setAccessibleDescription(exact?value:QString{});
            field->setToolTip(exact?QStringLiteral("<qt>")+value.toHtmlEscaped()+QStringLiteral("</qt>"):QString{});
        });
    }
    f.conditions->addWidget(label(tr("分组依据")));contributorWorkbenchBasis_=new QComboBox;contributorWorkbenchBasis_->setObjectName("contributorWorkbenchBasis");contributorWorkbenchBasis_->addItems({tr("原始作者名"),tr("原始提交者名")});f.conditions->addWidget(contributorWorkbenchBasis_);
    f.conditions->addWidget(label(tr("最多统计 100 次提交。原始姓名分组，不使用邮箱或身份映射；同名显示不代表同一分组。浅克隆或无效区间不自动回退。"),"info"));
    contributorWorkbenchStatus_=label(tr("请选择完整固定范围。"),"info");contributorWorkbenchStatus_->setObjectName("contributorWorkbenchStatus");contributorWorkbenchStatus_->setTextFormat(Qt::PlainText);f.conditions->addWidget(contributorWorkbenchStatus_);f.conditions->addStretch();
    auto *rankHeading=new QHBoxLayout;rankHeading->setSpacing(4);
    rankHeading->addWidget(label(tr("贡献者排名与样本计数"),"section"));
    contributorWorkbenchSummary_=label(tr("尚未统计"),"info");contributorWorkbenchSummary_->setObjectName("contributorWorkbenchSummary");contributorWorkbenchSummary_->setTextFormat(Qt::PlainText);contributorWorkbenchSummary_->setWordWrap(true);rankHeading->addWidget(contributorWorkbenchSummary_,1);f.results->addLayout(rankHeading);
    auto makeTable=[&](const QString &name,const QStringList &headers){
        auto *table=new QTableWidget(0,headers.size(),f.results->parentWidget());table->setObjectName(name);table->setHorizontalHeaderLabels(headers);table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);table->verticalHeader()->hide();table->horizontalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);table->setTextElideMode(Qt::ElideNone);table->setWordWrap(false);table->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);
        table->ensurePolished();table->horizontalHeader()->ensurePolished();const int rowHeight=std::max(27,table->fontMetrics().height()+8);
        table->verticalHeader()->setDefaultSectionSize(rowHeight);table->verticalHeader()->setMinimumSectionSize(rowHeight);
        table->setMinimumHeight(table->horizontalHeader()->sizeHint().height()+2*rowHeight+2*table->frameWidth()+table->horizontalScrollBar()->sizeHint().height()+2);return table;
    };
    contributorWorkbenchGroups_=makeTable("contributorWorkbenchGroups",{tr("排名"),tr("贡献者"),tr("提交数"),tr("占样本")});f.results->addWidget(contributorWorkbenchGroups_,1);
    f.results->addWidget(label(tr("所选贡献者 · 同一样本内的独立复核提交"),"section"));
    contributorWorkbenchCommits_=makeTable("contributorWorkbenchCommits",{tr("完整提交 ID")});contributorWorkbenchCommits_->setFont(oidFont);contributorWorkbenchCommits_->horizontalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);f.results->addWidget(contributorWorkbenchCommits_,1);
    contributorWorkbenchExpand_=button(tr("核对并展开"));contributorWorkbenchExpand_->setObjectName("contributorWorkbenchExpand");f.resultActions->addWidget(contributorWorkbenchExpand_);
    f.resultActions->addStretch();contributorWorkbenchOpen_=button(tr("查看所选提交"));contributorWorkbenchOpen_->setObjectName("contributorWorkbenchOpen");f.resultActions->addWidget(contributorWorkbenchOpen_);
    auto *command=commandPreviewLabel(tr("固定提交区间 · 只读样本 · 不采集原始输出"),"contributorWorkbenchCommand");command->setWordWrap(false);command->ensurePolished();
    auto *commandScroll=commandPreviewPane(command,"contributorWorkbenchCommandScroll");f.actions->addWidget(commandScroll,1);commandScroll->ensurePolished();command->ensurePolished();commandScroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);
    commandScroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+commandScroll->horizontalScrollBar()->sizeHint().height()+2);
    contributorWorkbenchClose_=button(tr("返回历史"));contributorWorkbenchClose_->setObjectName("contributorWorkbenchClose");f.actions->addWidget(contributorWorkbenchClose_);
    contributorWorkbenchRun_=button(tr("运行统计"),true);contributorWorkbenchRun_->setObjectName("contributorWorkbenchRun");f.actions->addWidget(contributorWorkbenchRun_);
    pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,contributorWorkbenchNav_,pages_,f.page);
    auto edited=[this]{invalidateContributorWorkbench();updateContributorWorkbench();};
    connect(contributorWorkbenchBase_,&QLineEdit::textChanged,this,edited);connect(contributorWorkbenchTip_,&QLineEdit::textChanged,this,edited);connect(contributorWorkbenchBasis_,qOverload<int>(&QComboBox::currentIndexChanged),this,edited);
    connect(contributorWorkbenchGroups_,&QTableWidget::itemSelectionChanged,this,[this]{
        if(contributorWorkbenchPainting_)return;
        if(contributorWorkbenchPending_){invalidateContributorWorkbench();updateContributorWorkbench();return;}
        contributorWorkbenchExpanded_=-1;contributorWorkbenchCommits_->setRowCount(0);
        if(contributorWorkbenchCurrent()){contributorWorkbenchStatus_->setText(tr("选择变化；独立核对新分组后才显示提交。"));setStatus(contributorWorkbenchStatus_->text());}
        updateContributorWorkbench();
    });
    connect(contributorWorkbenchCommits_,&QTableWidget::itemSelectionChanged,this,[this]{if(!contributorWorkbenchPainting_)updateContributorWorkbench();});
    connect(contributorWorkbenchRun_,&QPushButton::clicked,this,[this]{submitContributorWorkbench(false);});
    connect(contributorWorkbenchExpand_,&QPushButton::clicked,this,[this]{submitContributorWorkbench(true);});
    connect(contributorWorkbenchOpen_,&QPushButton::clicked,this,[this]{const auto oid=contributorWorkbenchCommit();if(!oid.isEmpty()){pages_->setCurrentWidget(historyPage_);openListedDetail(oid);}});
    connect(contributorWorkbenchClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==contributorWorkbench_;if(contributorWorkbenchVisible_&&!now)invalidateContributorWorkbench();contributorWorkbenchVisible_=now;updateContributorWorkbench();});
    updateContributorWorkbench();
}
void MainWindow::openContributorWorkbench(){
    if(!hasRepo_||active_||pending_||!contributorWorkbench_||pages_->currentWidget()==contributorWorkbench_)return;
    leavePreview();invalidateContributorWorkbench();{
        QSignalBlocker a(contributorWorkbenchBase_),b(contributorWorkbenchTip_),c(contributorWorkbenchBasis_);
        contributorWorkbenchBase_->clear();contributorWorkbenchTip_->setText(qs(repo_.head_oid()));contributorWorkbenchBasis_->setCurrentIndex(0);
        contributorWorkbenchBase_->setAccessibleDescription(QString{});contributorWorkbenchBase_->setToolTip(QString{});
        const auto tip=contributorWorkbenchTip_->text();const bool exact=queryPageOid(utf8(tip),repo_.object_format());
        contributorWorkbenchTip_->setAccessibleDescription(exact?tip:QString{});contributorWorkbenchTip_->setToolTip(exact?QStringLiteral("<qt>")+tip.toHtmlEscaped()+QStringLiteral("</qt>"):QString{});
    }
    pages_->setCurrentWidget(contributorWorkbench_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(contributorWorkbenchNav_,0,6);
    updateContributorWorkbench();setStatus(tr("请选择完整固定范围，未运行统计。"));
}
std::optional<gitdock::v1::ContributorQuery> MainWindow::contributorWorkbenchQuery()const{
    if(!hasRepo_||repo_.shallow()||!contributorWorkbench_)return std::nullopt;
    const auto base=utf8(contributorWorkbenchBase_->text()),tip=utf8(contributorWorkbenchTip_->text());
    if(!queryPageOid(base,repo_.object_format())||!queryPageOid(tip,repo_.object_format())||contributorWorkbenchBasis_->currentIndex()<0||contributorWorkbenchBasis_->currentIndex()>1)return std::nullopt;
    gitdock::v1::ContributorQuery q;q.set_tree_id(repo_.tree_id());q.set_base_oid(base);q.set_tip_oid(tip);q.set_sample_limit(100);q.set_committer(contributorWorkbenchBasis_->currentIndex()==1);return q;
}
void MainWindow::invalidateContributorWorkbench(){
    if(!contributorWorkbench_)return;
    const bool own=contributorWorkbenchPending_&&active_&&active_->contributorWorkbench&&active_->contributorWorkbenchEpoch==contributorWorkbenchEpoch_&&contributorWorkbenchSubmitted_&&active_->request.request_id()==contributorWorkbenchRequest_&&active_->request.generation()==contributorWorkbenchGeneration_&&generation_==contributorWorkbenchGeneration_&&active_->request.contributors().SerializeAsString()==contributorWorkbenchSubmitted_->SerializeAsString()&&!pending_;
    ++contributorWorkbenchEpoch_;contributorWorkbenchPending_=false;contributorWorkbenchRequest_=0;contributorWorkbenchGeneration_=0;contributorWorkbenchSubmitted_.reset();contributorWorkbenchResult_.reset();contributorWorkbenchExpanded_=-1;
    if(own){++generation_;cancelActive();}
    contributorWorkbenchPainting_=true;contributorWorkbenchGroups_->setRowCount(0);contributorWorkbenchCommits_->setRowCount(0);contributorWorkbenchPainting_=false;
    contributorWorkbenchSummary_->setText(tr("尚未统计"));contributorWorkbenchStatus_->setText(tr("选择变化，需要显式重新统计。"));
    // Do not leave a verified-sample footer after editing its scope.
    // Only this current page may retire its own status; another active or
    // queued job (and the page we navigated to) keeps its own status.
    if(hasRepo_&&pages_->currentWidget()==contributorWorkbench_&&!pending_&&(!active_||own))
        setStatus(contributorWorkbenchStatus_->text());
}
bool MainWindow::contributorWorkbenchCurrent()const{
    const auto q=contributorWorkbenchQuery();return hasRepo_&&!active_&&!pending_&&!contributorWorkbenchPending_&&pages_->currentWidget()==contributorWorkbench_&&contributorWorkbenchResult_&&contributorWorkbenchSubmitted_&&contributorWorkbenchGeneration_==generation_&&q&&sameContributorRange(*q,*contributorWorkbenchSubmitted_);
}
int MainWindow::contributorWorkbenchGroup()const{
    if(!contributorWorkbenchCurrent())return -1;
    const auto rows=contributorWorkbenchGroups_->selectionModel()->selectedRows(0);if(rows.size()!=1)return -1;
    const auto i=rows.first().row();return i>=0&&i<contributorWorkbenchResult_->groups_size()&&contributorWorkbenchGroups_->item(i,0)&&contributorWorkbenchGroups_->item(i,0)->data(Qt::UserRole).toInt()==i?i:-1;
}
QString MainWindow::contributorWorkbenchCommit()const{
    const int group=contributorWorkbenchGroup();if(group<0||group!=contributorWorkbenchExpanded_||!contributorWorkbenchResult_->has_expanded_group())return {};
    const auto rows=contributorWorkbenchCommits_->selectionModel()->selectedRows(0);if(rows.size()!=1)return {};
    const int i=rows.first().row();const auto &v=contributorWorkbenchResult_->expanded_group();if(i<0||i>=v.commit_oids_size())return {};
    const auto oid=qs(v.commit_oids(i));auto *item=contributorWorkbenchCommits_->item(i,0);return item&&item->data(Qt::UserRole).toString()==oid&&queryPageOid(utf8(oid),repo_.object_format())?oid:QString{};
}
void MainWindow::updateContributorWorkbench(){
    if(!contributorWorkbench_)return;
    if((contributorWorkbenchResult_||contributorWorkbenchPending_)&&(!hasRepo_||contributorWorkbenchGeneration_!=generation_))invalidateContributorWorkbench();
    const bool current=hasRepo_&&pages_->currentWidget()==contributorWorkbench_;
    contributorWorkbenchNav_->setEnabled(hasRepo_&&!active_&&!pending_&&!repo_.head_oid().empty());
    contributorWorkbenchBase_->setEnabled(current);contributorWorkbenchTip_->setEnabled(current);contributorWorkbenchBasis_->setEnabled(current);
    contributorWorkbenchRun_->setEnabled(current&&!active_&&!pending_&&contributorWorkbenchQuery().has_value());contributorWorkbenchExpand_->setEnabled(contributorWorkbenchGroup()>=0);contributorWorkbenchOpen_->setEnabled(!contributorWorkbenchCommit().isEmpty());contributorWorkbenchClose_->setEnabled(current);
    if(current&&repo_.shallow()&&!contributorWorkbenchPending_)contributorWorkbenchStatus_->setText(tr("浅克隆历史不完整；本页不回退统计全部历史或假称零记录。"));
}
void MainWindow::submitContributorWorkbench(bool expand){
    auto q=contributorWorkbenchQuery();if(!q||active_||pending_||pages_->currentWidget()!=contributorWorkbench_)return;
    if(expand){
        const auto group=contributorWorkbenchGroup();if(group<0)return;
        auto *e=q->mutable_expansion();e->set_expected_sample_id(contributorWorkbenchResult_->sample_id());for(const auto &oid:contributorWorkbenchResult_->groups(group).commit_oids())e->add_expected_group_oids(oid);
    }
    // Expansion uses the retained sample token, but does not expose any
    // retained commit list during the independent fresh query.
    invalidateContributorWorkbench();contributorWorkbenchSubmitted_=*q;contributorWorkbenchGeneration_=generation_+1;contributorWorkbenchRequest_=id_+1;contributorWorkbenchPending_=true;
    contributorWorkbenchStatus_->setText(tr("正在独立读取固定范围；编辑条件会取消旧选择。"));contributorWorkbenchSummary_->setText(tr("正在统计…"));
    gitdock::v1::Request r;*r.mutable_contributors()=*q;Job job{Kind::Contributors,std::move(r)};job.contributorWorkbench=true;job.contributorWorkbenchEpoch=contributorWorkbenchEpoch_;queue(std::move(job));
}
void MainWindow::completeContributorWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!contributorWorkbenchPending_||!contributorWorkbenchSubmitted_||job.contributorWorkbenchEpoch!=contributorWorkbenchEpoch_||job.request.generation()!=contributorWorkbenchGeneration_||job.request.request_id()!=contributorWorkbenchRequest_||!job.request.has_contributors()||job.request.contributors().SerializeAsString()!=contributorWorkbenchSubmitted_->SerializeAsString())return;
    const auto q=contributorWorkbenchQuery();
    contributorWorkbenchPending_=false;
    if(!current||!q||pages_->currentWidget()!=contributorWorkbench_||generation_!=contributorWorkbenchGeneration_||r.request_id()!=contributorWorkbenchRequest_||r.generation()!=contributorWorkbenchGeneration_||!sameContributorRange(*q,*contributorWorkbenchSubmitted_)){
        const bool ownVisible=pages_->currentWidget()==contributorWorkbench_&&!active_&&!pending_;
        invalidateContributorWorkbench();if(ownVisible){contributorWorkbenchStatus_->setText(tr("旧统计已取消或失效；未显示原结果。"));setStatus(contributorWorkbenchStatus_->text());}updateContributorWorkbench();return;
    }
    if(r.has_failure()){invalidateContributorWorkbench();contributorWorkbenchStatus_->setText(qs(r.failure().message()));setStatus(contributorWorkbenchStatus_->text());updateContributorWorkbench();return;}
    if(!r.has_contributors()){invalidateContributorWorkbench();offline(tr("固定贡献者响应类型不一致"));return;}
    const auto &v=r.contributors();const auto &s=*contributorWorkbenchSubmitted_;int expanded=-1;int prior=101;QSet<QString> seen;
    bool valid=v.tree_id()==s.tree_id()&&v.base_oid()==s.base_oid()&&v.tip_oid()==s.tip_oid()&&v.scope().empty()&&v.committer()==s.committer()&&v.sample_limit()==s.sample_limit()&&v.sampled()<=v.sample_limit()&&v.groups_size()<=int(v.sampled())&&(!v.truncated()||v.sampled()==v.sample_limit())&&queryPageOid(v.sample_id(),"sha256")&&v.has_expanded_group()==s.has_expansion();
    for(int i=0;valid&&i<v.groups_size();++i){const auto &g=v.groups(i);const int count=g.commit_oids_size();if(count<1||count>prior||g.display_author().size()>512||g.display_author().find('@')!=std::string::npos){valid=false;break;}prior=count;
        for(const auto &oid:g.commit_oids()){if(!queryPageOid(oid,repo_.object_format())||seen.contains(qs(oid))){valid=false;break;}seen.insert(qs(oid));}
        if(v.has_expanded_group()&&g.SerializeAsString()==v.expanded_group().SerializeAsString()){if(expanded!=-1)valid=false;expanded=i;}
    }
    if(s.has_expansion()){const auto &e=s.expansion();valid=valid&&expanded>=0&&v.sample_id()==e.expected_sample_id()&&v.expanded_group().commit_oids_size()==e.expected_group_oids_size();for(int i=0;valid&&i<e.expected_group_oids_size();++i)valid=v.expanded_group().commit_oids(i)==e.expected_group_oids(i);}
    if(!valid||seen.size()!=int(v.sampled())){invalidateContributorWorkbench();offline(tr("固定贡献者样本或分组响应不一致"));return;}
    contributorWorkbenchResult_=v;contributorWorkbenchExpanded_=expanded;contributorWorkbenchPainting_=true;contributorWorkbenchGroups_->setRowCount(v.groups_size());contributorWorkbenchCommits_->setRowCount(expanded<0?0:v.expanded_group().commit_oids_size());
    for(int i=0;i<v.groups_size();++i){const auto &g=v.groups(i);QStringList fields{QString::number(i+1),qs(g.display_author()),QString::number(g.commit_oids_size()),QString::number(100.0*g.commit_oids_size()/std::max(1u,v.sampled()),'f',1)+"%"};for(int j=0;j<fields.size();++j){auto *item=new QTableWidgetItem(fields[j]);item->setToolTip(QStringLiteral("<qt>")+fields[j].toHtmlEscaped()+QStringLiteral("</qt>"));if(j==0)item->setData(Qt::UserRole,i);contributorWorkbenchGroups_->setItem(i,j,item);}}
    if(v.groups_size())contributorWorkbenchGroups_->selectRow(expanded<0?0:expanded);
    if(expanded>=0)for(int i=0;i<v.expanded_group().commit_oids_size();++i){const auto oid=qs(v.expanded_group().commit_oids(i));auto *item=new QTableWidgetItem(oid);item->setData(Qt::UserRole,oid);item->setToolTip(QStringLiteral("<qt>")+oid.toHtmlEscaped()+QStringLiteral("</qt>"));contributorWorkbenchCommits_->setItem(i,0,item);}
    if(contributorWorkbenchCommits_->rowCount())contributorWorkbenchCommits_->selectRow(0);contributorWorkbenchPainting_=false;
    contributorWorkbenchSummary_->setText(tr("固定区间 · %1 次提交 · %2 个分组%3").arg(v.sampled()).arg(v.groups_size()).arg(v.truncated()?tr("（已截断，不是全部历史）"):QString()));
    contributorWorkbenchStatus_->setText(v.sampled()==0?tr("该固定区间为零记录，未回退到全部历史。"):expanded>=0?tr("同一样本已独立核对：所选分组 %1 次提交。").arg(v.expanded_group().commit_oids_size()):tr("选择贡献者并独立核对后才显示该分组提交。"));
    setStatus(contributorWorkbenchStatus_->text());updateContributorWorkbench();
}
