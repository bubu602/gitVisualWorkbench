// GD067/068/069: three read-only modes within the actual existing shell.
// The quick inspectors and their historical/Flow callers remain independent.
namespace {
QString historyComparisonName(int mode){
    return mode==0?QObject::tr("分支历史对照"):mode==1?QObject::tr("补丁等价检查"):QObject::tr("两轮提交对比");
}
QString historyComparisonCommand(int mode){
    return mode==0?QStringLiteral("git show-branch / rev-list"):mode==1?QStringLiteral("git cherry"):QStringLiteral("git range-diff");
}
QString fixedComparisonChoice(QComboBox *box){
    return box->currentIndex()>=0&&box->currentText()==box->itemText(box->currentIndex())?box->currentData().toString():box->currentText().trimmed();
}
bool openedBranchComparisonOid(const gitdock::v1::Repository &repo,const std::string &oid){
    return queryPageOid(oid,repo.object_format())&&(oid==repo.head_oid()||
        std::any_of(repo.branches().begin(),repo.branches().end(),[&](const auto &branch){return branch.oid()==oid;}));
}
bool sameHistoryComparisonQuery(const gitdock::v1::Request &a,const gitdock::v1::Request &b){
    if(a.action_case()!=b.action_case())return false;
    if(a.has_branch_comparison())return a.branch_comparison().SerializeAsString()==b.branch_comparison().SerializeAsString();
    if(a.has_cherry_review())return a.cherry_review().SerializeAsString()==b.cherry_review().SerializeAsString();
    if(a.has_patch_range())return a.patch_range().SerializeAsString()==b.patch_range().SerializeAsString();
    return false;
}
}
void MainWindow::buildHistoryComparisonPage(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("历史对照"),QStringLiteral("git · fixed history comparison"));historyComparisonPage_=f.page;f.page->setObjectName("historyComparisonPage");
    f.conditions->addWidget(label(tr("查询条件 · 固定范围"),"section"));
    historyComparisonMode_=new QComboBox;historyComparisonMode_->setObjectName("historyComparisonMode");historyComparisonMode_->addItems({tr("GD-067 分支历史对照"),tr("GD-068 补丁等价检查"),tr("GD-069 两轮提交对比")});f.conditions->addWidget(historyComparisonMode_);
    for(int i=0;i<4;++i){auto *caption=label();historyComparisonLabels_[i]=caption;f.conditions->addWidget(caption);
        auto *box=new QComboBox;historyComparisonInputs_[i]=box;box->setEditable(true);box->setObjectName(QStringLiteral("historyComparisonInput%1").arg(i));box->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);box->setMinimumContentsLength(12);box->setInsertPolicy(QComboBox::NoInsert);box->lineEdit()->setPlaceholderText(tr("选择或输入完整对象 ID"));f.conditions->addWidget(box);}
    f.conditions->addWidget(label(tr("分支对照仅接受打开时本地分支或 HEAD 的完整固定 ID；补丁对照可输入完整提交 ID。不重新解析分支名，不切换工作树。"),"info"));
    historyComparisonStatus_=label({},"info");historyComparisonStatus_->setObjectName("historyComparisonStatus");f.conditions->addWidget(historyComparisonStatus_);f.conditions->addStretch();
    historyComparisonTitle_=label({},"section");f.results->addWidget(historyComparisonTitle_);
    // Four complete range endpoints wrap into many lines at the compact
    // viewport. Keep exact selectable text independently scrollable so it
    // cannot move the actual comparison rows below the visible result pane.
    historyComparisonSummary_=label(tr("尚未查询"));historyComparisonSummary_->setObjectName("historyComparisonSummary");
    historyComparisonSummary_->setTextFormat(Qt::PlainText);historyComparisonSummary_->setWordWrap(true);
    historyComparisonSummary_->setTextInteractionFlags(Qt::TextSelectableByMouse|Qt::TextSelectableByKeyboard);
    historyComparisonSummary_->setSizePolicy(QSizePolicy::Preferred,QSizePolicy::Minimum);
    auto *scopeScroll=new QScrollArea;scopeScroll->setObjectName("historyComparisonSummaryScroll");scopeScroll->setAccessibleName(tr("完整固定查询范围与结果计数"));
    scopeScroll->setFrameShape(QFrame::NoFrame);scopeScroll->setWidgetResizable(true);scopeScroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAsNeeded);
    scopeScroll->setFixedHeight(100);scopeScroll->setWidget(historyComparisonSummary_);f.results->addWidget(scopeScroll);
    historyComparisonFilter_=new QCheckBox;historyComparisonFilter_->setObjectName("historyComparisonFilter");f.results->addWidget(historyComparisonFilter_);
    historyComparisonRows_=new QTableWidget(0,3);historyComparisonRows_->setObjectName("historyComparisonRows");historyComparisonRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);historyComparisonRows_->setSelectionBehavior(QAbstractItemView::SelectRows);historyComparisonRows_->setSelectionMode(QAbstractItemView::SingleSelection);historyComparisonRows_->verticalHeader()->hide();historyComparisonRows_->setMinimumHeight(145);reviewPathTable(historyComparisonRows_);f.results->addWidget(historyComparisonRows_,1);
    historyComparisonSelectionLabel_=label(tr("尚未选择条目"),"info");historyComparisonSelectionLabel_->setObjectName("historyComparisonSelected");f.results->addWidget(historyComparisonSelectionLabel_);
    historyComparisonBases_=new QListWidget;historyComparisonBases_->setObjectName("historyComparisonBases");historyComparisonBases_->setAccessibleName(tr("固定共同祖先"));historyComparisonBases_->setMaximumHeight(90);f.results->addWidget(historyComparisonBases_);
    historyComparisonDifference_=new QPlainTextEdit;historyComparisonDifference_->setObjectName("historyComparisonDifference");historyComparisonDifference_->setReadOnly(true);historyComparisonDifference_->setMaximumHeight(170);historyComparisonDifference_->setPlaceholderText(tr("选择实际变化配对后展开已读取内容"));f.results->addWidget(historyComparisonDifference_);
    historyComparisonCopy_=button(tr("复制标识"));historyComparisonCopy_->setObjectName("historyComparisonCopy");f.resultActions->addWidget(historyComparisonCopy_);
    historyComparisonBase_=button(tr("查看共同祖先"));historyComparisonBase_->setObjectName("historyComparisonOpenBase");f.resultActions->addWidget(historyComparisonBase_);
    f.resultActions->addStretch();historyComparisonOpen_=button(tr("查看所选提交"),true);historyComparisonOpen_->setObjectName("historyComparisonOpen");f.resultActions->addWidget(historyComparisonOpen_);
    historyComparisonCommand_=commandPreviewLabel(QStringLiteral("git · fixed history"),"historyComparisonCommand");historyComparisonCommand_->setMinimumHeight(44);f.actions->addWidget(commandPreviewPane(historyComparisonCommand_,"historyComparisonCommandScroll"),1);
    historyComparisonClose_=button(tr("返回历史"));historyComparisonClose_->setObjectName("historyComparisonClose");f.actions->addWidget(historyComparisonClose_);
    historyComparisonRun_=button(tr("运行查询"),true);historyComparisonRun_->setObjectName("historyComparisonRun");f.actions->addWidget(historyComparisonRun_);
    pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,historyComparisonNav_,pages_,historyComparisonPage_);
    connect(historyComparisonMode_,qOverload<int>(&QComboBox::currentIndexChanged),this,[this](int){configureHistoryComparisonMode();});
    for(auto *box:historyComparisonInputs_)connect(box,&QComboBox::currentTextChanged,this,[this]{invalidateHistoryComparisonPage();updateHistoryComparisonPage();});
    connect(historyComparisonRun_,&QPushButton::clicked,this,&MainWindow::submitHistoryComparisonPage);
    connect(historyComparisonClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(historyComparisonFilter_,&QCheckBox::toggled,this,[this](bool filtered){
        historyComparisonRows_->clearSelection();historyComparisonDifference_->clear();
        if(historyComparisonResultCurrent()){
            const auto &r=*historyComparisonResult_;
            for(int i=0;i<historyComparisonRows_->rowCount();++i){
                const bool hide=r.has_branch_comparison()?!(r.branch_comparison().membership(i).left()&&r.branch_comparison().membership(i).right()):
                    r.has_cherry_review()?r.cherry_review().rows(i).equivalent():(!r.patch_range().pairs(i).left_index()||!r.patch_range().pairs(i).right_index());
                historyComparisonRows_->setRowHidden(i,filtered&&hide);
            }
        }
        updateHistoryComparisonSelection();
    });
    connect(historyComparisonRows_,&QTableWidget::itemSelectionChanged,this,[this]{historyComparisonDifference_->clear();updateHistoryComparisonSelection();});
    connect(historyComparisonBases_,&QListWidget::itemSelectionChanged,this,&MainWindow::updateHistoryComparisonSelection);
    connect(historyComparisonCopy_,&QPushButton::clicked,this,[this]{
        if(!historyComparisonResultCurrent())return;const int row=historyComparisonRows_->currentRow();if(row<0||row>=historyComparisonRows_->rowCount()||historyComparisonRows_->selectedItems().isEmpty()||historyComparisonRows_->isRowHidden(row))return;
        const auto &r=*historyComparisonResult_;QString value;
        if(r.has_branch_comparison())value=qs(r.branch_comparison().membership(row).oid());
        else if(r.has_cherry_review())value=qs(r.cherry_review().rows(row).oid());
        else{const auto &p=r.patch_range().pairs(row);value=qs(p.left_oid());if(!p.right_oid().empty()){if(!value.isEmpty())value+="\n";value+=qs(p.right_oid());}}
        if(!value.isEmpty())QApplication::clipboard()->setText(value);
    });
    connect(historyComparisonOpen_,&QPushButton::clicked,this,[this]{
        if(!historyComparisonResultCurrent())return;const int row=historyComparisonRows_->currentRow();if(row<0||row>=historyComparisonRows_->rowCount()||historyComparisonRows_->selectedItems().isEmpty()||historyComparisonRows_->isRowHidden(row))return;
        const auto &r=*historyComparisonResult_;QString oid;
        if(r.has_branch_comparison())oid=qs(r.branch_comparison().membership(row).oid());
        else if(r.has_cherry_review())oid=qs(r.cherry_review().rows(row).oid());
        else{const auto &p=r.patch_range().pairs(row);if(p.relation()!="!")return;QStringList lines;for(const auto &line:p.difference())lines<<qs(line);if(p.truncated())lines<<tr("[有界结果已截断]");historyComparisonDifference_->setPlainText(lines.isEmpty()?tr("已核验配对；本次未提供可显示差异行。"):lines.join('\n'));return;}
        if(queryPageOid(utf8(oid),repo_.object_format())){pages_->setCurrentWidget(historyPage_);openListedDetail(oid);}
    });
    connect(historyComparisonBase_,&QPushButton::clicked,this,[this]{
        if(!historyComparisonResultCurrent()||!historyComparisonResult_->has_branch_comparison()||historyComparisonBases_->selectedItems().isEmpty())return;
        const int i=historyComparisonBases_->currentRow();const auto &v=historyComparisonResult_->branch_comparison();if(i<0||i>=v.merge_bases_size())return;const auto value=qs(v.merge_bases(i));pages_->setCurrentWidget(historyPage_);openListedDetail(value);
    });
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==historyComparisonPage_;const bool leaving=historyComparisonVisible_&&!now;historyComparisonVisible_=now;if(leaving)invalidateHistoryComparisonPage();updateHistoryComparisonPage();});
    configureHistoryComparisonMode();
}
void MainWindow::openHistoryComparisonPage(){
    if(!hasRepo_||active_||!historyComparisonPage_||pages_->currentWidget()==historyComparisonPage_)return;
    leavePreview();configureHistoryComparisonMode();pages_->setCurrentWidget(historyComparisonPage_);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(historyComparisonNav_,0,6);
    updateHistoryComparisonPage();
}
void MainWindow::configureHistoryComparisonMode(){
    if(!historyComparisonPage_)return;
    invalidateHistoryComparisonPage();const int mode=historyComparisonMode_->currentIndex();
    historyComparisonPage_->setAccessibleName(historyComparisonName(mode));historyComparisonTitle_->setText(historyComparisonName(mode)+tr(" · 结果"));
    const QStringList fields=mode==0?QStringList{tr("左侧固定提交"),tr("右侧固定提交")}:
        mode==1?QStringList{tr("上游固定提交"),tr("待检查固定提交")}:
        QStringList{tr("第一轮基准（不含）"),tr("第一轮末端"),tr("第二轮基准（不含）"),tr("第二轮末端")};
    for(int i=0;i<4;++i){auto *box=historyComparisonInputs_[i];QSignalBlocker block(box);box->clear();box->addItem(tr("请选择"),QString{});
        if(hasRepo_){for(const auto &b:repo_.branches())if(queryPageOid(b.oid(),repo_.object_format()))box->addItem(qs(b.name())+" · "+qs(b.oid()),qs(b.oid()));
            if(queryPageOid(repo_.head_oid(),repo_.object_format()))box->addItem(tr("打开时 HEAD · %1").arg(qs(repo_.head_oid())),qs(repo_.head_oid()));}
        box->setCurrentIndex(0);box->lineEdit()->setPlaceholderText(mode==0?tr("选择或输入已观察的完整分支 ID"):tr("选择或输入完整提交 ID"));box->setVisible(i<fields.size());historyComparisonLabels_[i]->setVisible(i<fields.size());historyComparisonLabels_[i]->setText(i<fields.size()?fields[i]:QString{});}
    historyComparisonFilter_->setText(mode==0?tr("仅看共同提交"):mode==1?tr("仅看未匹配"):tr("隐藏未配对"));
    historyComparisonBases_->setVisible(mode==0);historyComparisonDifference_->setVisible(mode==2);historyComparisonBase_->setVisible(mode==0);
    historyComparisonOpen_->setText(mode==2?tr("展开已读取变化"):tr("查看所选提交"));
    if(pages_->currentWidget()==historyComparisonPage_)if(auto *context=findChild<QLabel*>("shellPageContext"))context->setText(historyComparisonName(mode));
    updateHistoryComparisonPage();
}
std::optional<gitdock::v1::Request> MainWindow::historyComparisonQuery()const{
    if(!hasRepo_||!historyComparisonMode_)return std::nullopt;const int mode=historyComparisonMode_->currentIndex();if(mode<0||mode>2)return std::nullopt;
    std::string ids[4];for(int i=0;i<(mode==2?4:2);++i){ids[i]=utf8(fixedComparisonChoice(historyComparisonInputs_[i]));if(!queryPageOid(ids[i],repo_.object_format()))return std::nullopt;}
    gitdock::v1::Request r;
    if(mode==0){if(!openedBranchComparisonOid(repo_,ids[0])||!openedBranchComparisonOid(repo_,ids[1]))return std::nullopt;auto *q=r.mutable_branch_comparison();q->set_tree_id(repo_.tree_id());q->set_left_oid(ids[0]);q->set_right_oid(ids[1]);}
    else if(mode==1){auto *q=r.mutable_cherry_review();q->set_tree_id(repo_.tree_id());q->set_upstream_oid(ids[0]);q->set_target_oid(ids[1]);}
    else{auto *q=r.mutable_patch_range();q->set_tree_id(repo_.tree_id());q->set_left_base(ids[0]);q->set_left_tip(ids[1]);q->set_right_base(ids[2]);q->set_right_tip(ids[3]);}
    return r;
}
void MainWindow::invalidateHistoryComparisonPage(){
    if(!historyComparisonPage_)return;
    const bool own=historyComparisonPending_&&historyComparisonSelection_&&active_&&!pending_&&active_->request.generation()==historyComparisonGeneration_&&generation_==historyComparisonGeneration_&&sameHistoryComparisonQuery(active_->request,*historyComparisonSelection_);
    historyComparisonPending_=false;historyComparisonSelection_.reset();historyComparisonResult_.reset();historyComparisonGeneration_=0;
    if(own){++generation_;cancelActive();}
    historyComparisonRows_->setRowCount(0);historyComparisonBases_->clear();historyComparisonDifference_->clear();historyComparisonSummary_->setText(tr("尚未查询"));historyComparisonStatus_->setText(tr("选择变化，需要显式重新查询。"));
    {QSignalBlocker b(historyComparisonFilter_);historyComparisonFilter_->setChecked(false);}
    updateHistoryComparisonSelection();
}
bool MainWindow::historyComparisonResultCurrent()const{
    const auto q=historyComparisonQuery();return hasRepo_&&!active_&&!pending_&&pages_->currentWidget()==historyComparisonPage_&&historyComparisonResult_&&historyComparisonSelection_&&historyComparisonGeneration_==generation_&&q&&sameHistoryComparisonQuery(*q,*historyComparisonSelection_);
}
void MainWindow::updateHistoryComparisonPage(){
    if(!historyComparisonPage_)return;
    const bool current=pages_->currentWidget()==historyComparisonPage_;
    if((historyComparisonResult_||historyComparisonPending_)&&historyComparisonGeneration_!=generation_)invalidateHistoryComparisonPage();
    historyComparisonNav_->setEnabled(hasRepo_&&!active_);
    historyComparisonMode_->setEnabled(current&&hasRepo_);for(auto *box:historyComparisonInputs_)box->setEnabled(current&&hasRepo_);
    const auto q=historyComparisonQuery();historyComparisonRun_->setEnabled(current&&!active_&&!pending_&&q.has_value());
    if(current&&!active_&&!pending_&&hasRepo_&&historyComparisonMode_->currentIndex()==0&&!q){
        const auto left=utf8(fixedComparisonChoice(historyComparisonInputs_[0])),right=utf8(fixedComparisonChoice(historyComparisonInputs_[1]));
        if(queryPageOid(left,repo_.object_format())&&queryPageOid(right,repo_.object_format()))
            historyComparisonStatus_->setText(tr("分支对照只接受打开时已观察到的本地分支或 HEAD 完整 ID；其他提交不发查询。"));
    }
    historyComparisonCommand_->setText(historyComparisonCommand(historyComparisonMode_->currentIndex())+tr(" · 完整固定对象 ID · 只读，未采集原始输出"));
    historyComparisonFilter_->setEnabled(historyComparisonResultCurrent());updateHistoryComparisonSelection();
}
void MainWindow::submitHistoryComparisonPage(){
    const auto q=historyComparisonQuery();if(!q||active_||pending_||pages_->currentWidget()!=historyComparisonPage_)return;
    invalidateHistoryComparisonPage();historyComparisonSelection_=*q;historyComparisonGeneration_=generation_+1;historyComparisonPending_=true;
    historyComparisonSummary_->setText(tr("正在读取固定范围…"));historyComparisonStatus_->setText(tr("查询中，改变范围将取消旧选择。"));
    const auto kind=q->has_branch_comparison()?Kind::BranchComparison:q->has_cherry_review()?Kind::CherryReview:Kind::PatchRange;
    queue({kind,*q});
}
void MainWindow::failHistoryComparisonPage(const gitdock::v1::Request &q,const gitdock::v1::Failure &f){
    if(!historyComparisonPending_||!historyComparisonSelection_||historyComparisonGeneration_!=generation_||!sameHistoryComparisonQuery(q,*historyComparisonSelection_))return;
    invalidateHistoryComparisonPage();historyComparisonSummary_->setText(tr("查询未完成"));historyComparisonStatus_->setText(qs(f.message()));updateHistoryComparisonPage();
}
void MainWindow::showHistoryComparisonPage(const gitdock::v1::Request &q,const gitdock::v1::Response &r,bool canceled){
    const auto current=historyComparisonQuery();if(!historyComparisonPending_||!historyComparisonSelection_||historyComparisonGeneration_!=generation_||!sameHistoryComparisonQuery(q,*historyComparisonSelection_)||!current||!sameHistoryComparisonQuery(q,*current)||canceled){
        invalidateHistoryComparisonPage();historyComparisonStatus_->setText(tr("旧查询已取消或选择变化，未显示结果。"));updateHistoryComparisonPage();return;}
    auto valid=[this](const std::string &id){return queryPageOid(id,repo_.object_format());};
    QStringList headers;QString summary;QVector<QStringList> rows;QStringList bases;
    if(q.has_branch_comparison()&&r.has_branch_comparison()){
        const auto &v=r.branch_comparison();const auto &s=q.branch_comparison();
        if(v.tree_id()!=repo_.tree_id()||v.left_oid()!=s.left_oid()||v.right_oid()!=s.right_oid()||v.head_reflog_row()!=0||v.shallow()!=repo_.shallow()||v.merge_bases_size()>32||v.membership_size()>200||(v.shallow()&&v.membership_size())){offline(tr("固定分支对照响应不一致"));return;}
        QSet<QString> seenBase,seen;for(const auto &id:v.merge_bases()){if(!valid(id)||seenBase.contains(qs(id))){offline(tr("共同祖先标识不一致"));return;}seenBase.insert(qs(id));bases<<qs(id);}
        quint64 left=0,right=0;for(const auto &row:v.membership()){
            if(!valid(row.oid())||(!row.left()&&!row.right())||seen.contains(qs(row.oid()))){offline(tr("提交归属不一致"));return;}
            seen.insert(qs(row.oid()));left+=row.left()&&!row.right();right+=row.right()&&!row.left();rows.push_back({qs(row.oid()),row.left()?tr("归属"):tr("—"),row.right()?tr("归属"):tr("—")});}
        if(left>v.left_only()||right>v.right_only()||(!v.shallow()&&!v.membership_truncated()&&(left!=v.left_only()||right!=v.right_only()))){offline(tr("提交归属计数不一致"));return;}
        headers={tr("完整提交 ID"),tr("左侧归属"),tr("右侧归属")};
        summary=tr("左独有 %1 · 右独有 %2 · 共同祖先 %3\n%4").arg(qulonglong(v.left_only())).arg(qulonglong(v.right_only())).arg(bases.size()).arg(v.shallow()?tr("浅克隆，仅本机可见历史，归属列表未提供。"):v.membership_truncated()?tr("有界归属样本，并非全部。"):tr("固定可达关系，不按时间推断。"));summary+=tr("\n左侧：%1\n右侧：%2").arg(qs(s.left_oid()),qs(s.right_oid()));
    }else if(q.has_cherry_review()&&r.has_cherry_review()){
        const auto &v=r.cherry_review();if(!v.has_query()||v.query().SerializeAsString()!=q.cherry_review().SerializeAsString()||v.rows_size()>100){offline(tr("补丁等价响应不一致"));return;}
        QSet<QString> seen;int equivalent=0;for(const auto &row:v.rows()){if(!valid(row.oid())||seen.contains(qs(row.oid()))||row.subject().size()>4096){offline(tr("补丁归属条目不一致"));return;}seen.insert(qs(row.oid()));equivalent+=row.equivalent();rows.push_back({qs(row.oid()),row.equivalent()?tr("- 等价"):tr("+ 未匹配"),qs(row.subject())});}
        headers={tr("完整提交 ID"),tr("补丁标记"),tr("提交说明")};summary=tr("等价 %1 · 未匹配 %2 · %3 条\n等价补丁不代表提交 ID 相同；未匹配不等于自动拣选。").arg(equivalent).arg(v.rows_size()-equivalent).arg(v.rows_size());summary+=tr("\n上游：%1\n待检查：%2").arg(qs(q.cherry_review().upstream_oid()),qs(q.cherry_review().target_oid()));
    }else if(q.has_patch_range()&&r.has_patch_range()){
        const auto &v=r.patch_range();const auto &s=q.patch_range();
        if(!v.has_query()||v.query().SerializeAsString()!=s.SerializeAsString()){offline(tr("两轮固定范围响应不一致"));return;}
        auto chain=[&](const auto &list,const std::string &base,const std::string &tip){if(list.size()>8)return false;auto parent=base;QSet<QString> seen;for(const auto &item:list){if(item.tree_id()!=s.tree_id()||item.parent_oid()!=parent||!valid(item.oid())||!valid(item.stable_id())||seen.contains(qs(item.oid())))return false;parent=item.oid();seen.insert(qs(item.oid()));}return parent==tip;};
        if(!chain(v.left(),s.left_base(),s.left_tip())||!chain(v.right(),s.right_base(),s.right_tip())||v.pairs_size()>16){offline(tr("两轮提交范围不一致"));return;}
        QSet<int> left,right;int changed=0;
        for(const auto &p:v.pairs()){
            auto side=[](uint32_t i,const std::string &id,const auto &list,QSet<int>&seen){if(!i)return id.empty();if(i>uint32_t(list.size())||seen.contains(int(i))||list.Get(i-1).oid()!=id)return false;seen.insert(int(i));return true;};
            const bool relation=(p.relation()=="="||p.relation()=="!")?p.left_index()&&p.right_index():p.relation()=="<"?p.left_index()&&!p.right_index():p.relation()==">"?!p.left_index()&&p.right_index():false;
            if(!side(p.left_index(),p.left_oid(),v.left(),left)||!side(p.right_index(),p.right_oid(),v.right(),right)||!relation||p.difference_size()>160||p.subject().size()>4096){offline(tr("两轮配对条目不一致"));return;}
            changed+=p.relation()=="!";rows.push_back({qs(p.subject()),p.left_oid().empty()?tr("未提交"):qs(p.left_oid()),p.right_oid().empty()?tr("未提交"):qs(p.right_oid()),qs(p.relation())});
        }
        if(left.size()!=v.left_size()||right.size()!=v.right_size()){offline(tr("两轮配对范围不完整"));return;}
        headers={tr("提交说明"),tr("第一轮完整 ID"),tr("第二轮完整 ID"),tr("关系")};summary=tr("第一轮 %1 · 第二轮 %2 · 变化配对 %3\n= 无变化；! 变化；< 移除；> 新增。基准不含在范围内。").arg(v.left_size()).arg(v.right_size()).arg(changed);summary+=tr("\n第一轮：%1 → %2\n第二轮：%3 → %4").arg(qs(s.left_base()),qs(s.left_tip()),qs(s.right_base()),qs(s.right_tip()));
    }else{offline(tr("历史对照响应类型不一致"));return;}
    historyComparisonPending_=false;historyComparisonResult_=r;
    historyComparisonRows_->setColumnCount(headers.size());historyComparisonRows_->setHorizontalHeaderLabels(headers);historyComparisonRows_->setRowCount(rows.size());
    for(int i=0;i<rows.size();++i){historyComparisonRows_->setRowHidden(i,false);for(int j=0;j<rows[i].size();++j){auto *item=new QTableWidgetItem(rows[i][j]);item->setToolTip(rows[i][j]);if(r.has_branch_comparison()&&j>0&&rows[i][j]==tr("归属"))item->setBackground(QColor("#edf3ff"));if(r.has_cherry_review()&&j==1)item->setBackground(QColor(r.cherry_review().rows(i).equivalent()?"#e5f5e9":"#edf3ff"));if(r.has_patch_range()&&j==3)item->setBackground(QColor(rows[i][j]=="!"?"#fff1d6":"#edf3ff"));historyComparisonRows_->setItem(i,j,item);}}
    for(int j=0;j<headers.size();++j){historyComparisonRows_->horizontalHeader()->setSectionResizeMode(j,QHeaderView::Interactive);historyComparisonRows_->setColumnWidth(j,r.has_patch_range()?(j==1||j==2?300:j==3?80:180):j==0?300:r.has_cherry_review()&&j==2?240:105);}
    historyComparisonBases_->clear();historyComparisonBases_->addItems(bases);historyComparisonDifference_->clear();historyComparisonSummary_->setText(summary);historyComparisonStatus_->setText(tr("已读取当前固定范围；原始命令输出未采集，未修改仓库。"));
    historyComparisonRows_->clearSelection();updateHistoryComparisonPage();
}
void MainWindow::updateHistoryComparisonSelection(){
    if(!historyComparisonRows_)return;
    const bool current=historyComparisonResultCurrent();const int i=historyComparisonRows_->currentRow();
    const bool selected=current&&i>=0&&i<historyComparisonRows_->rowCount()&&!historyComparisonRows_->isRowHidden(i)&&!historyComparisonRows_->selectedItems().isEmpty();
    historyComparisonCopy_->setEnabled(selected);historyComparisonOpen_->setEnabled(false);historyComparisonBase_->setEnabled(false);
    historyComparisonSelectionLabel_->setText(tr("尚未选择条目"));
    historyComparisonOpen_->setText(historyComparisonMode_->currentIndex()==2?tr("展开已读取变化"):historyComparisonMode_->currentIndex()==1?tr("查看待应用提交"):tr("查看所选提交"));
    if(current&&historyComparisonResult_->has_branch_comparison()&&!historyComparisonBases_->selectedItems().isEmpty()){
        const int j=historyComparisonBases_->currentRow();historyComparisonBase_->setEnabled(j>=0&&j<historyComparisonResult_->branch_comparison().merge_bases_size());}
    if(!selected)return;const auto &r=*historyComparisonResult_;
    if(r.has_branch_comparison()){const auto &v=r.branch_comparison().membership(i);historyComparisonSelectionLabel_->setText(tr("所选提交：%1\n左侧：%2 · 右侧：%3").arg(qs(v.oid()),v.left()?tr("归属"):tr("不归属"),v.right()?tr("归属"):tr("不归属")));historyComparisonOpen_->setText(v.left()&&v.right()?tr("查看共同提交"):tr("查看所选提交"));historyComparisonOpen_->setEnabled(true);}
    else if(r.has_cherry_review()){const auto &v=r.cherry_review().rows(i);historyComparisonSelectionLabel_->setText(tr("所选提交：%1\n%2").arg(qs(v.oid()),v.equivalent()?tr("找到等价补丁"):tr("未找到等价补丁")));historyComparisonOpen_->setText(v.equivalent()?tr("查看等价提交"):tr("查看待应用提交"));historyComparisonOpen_->setEnabled(true);}
    else{const auto &v=r.patch_range().pairs(i);historyComparisonSelectionLabel_->setText(tr("所选配对：%1\n第一轮：%2\n第二轮：%3").arg(qs(v.relation()),qs(v.left_oid()),qs(v.right_oid())));historyComparisonOpen_->setEnabled(v.relation()=="!");}
}
