// GD167-C: real selected fixed hook metadata and separately consented
// bounded native text. No script, helper, browser or repository write route.
namespace {
const QStringList& standardHookReviewNames(){
    static const QStringList names{"pre-commit","prepare-commit-msg","commit-msg","post-commit","pre-push","pre-rebase","post-checkout","post-merge","pre-merge-commit","pre-receive","update","post-receive"};
    return names;
}
QString hookReviewMetadataState(const std::string &state){
    if(state=="readable_metadata")return QObject::tr("可读元数据");
    if(state=="missing")return QObject::tr("缺失");
    if(state=="unreadable")return QObject::tr("不可读");
    if(state=="unsupported_type")return QObject::tr("不支持类型");
    return {};
}
bool exactHookReviewReceipt(const gitdock::v1::ConnectionSecurityQuery &q,const gitdock::v1::ConnectionSecurity &v){
    if(q.kind()!=3||q.cache_draft_seconds()!=0||v.kind()!=3||v.tree_id()!=q.tree_id()||v.write_allowed()||!v.effective_unknown()||v.cache_draft_seconds()!=0||v.capability_list_observed()||v.cache_builtin()||v.store_builtin())return false;
    const auto state=v.selected_hook_state();
    if(v.includes()||v.custom_hooks_path_count())return state=="effective_path_unknown"&&v.hooks().empty()&&v.script_lines().empty();
    if(state=="directory_unavailable")return v.hooks().empty()&&v.script_lines().empty();
    if(v.hooks_size()!=standardHookReviewNames().size())return false;
    const gitdock::v1::HookObservation *selected=nullptr;
    for(int i=0;i<v.hooks_size();++i){const auto &h=v.hooks(i);
        if(qs(h.name())!=standardHookReviewNames().at(i)||hookReviewMetadataState(h.state()).isEmpty()||(!h.executable_known()&&h.executable())||
           (h.state()!="readable_metadata"&&(h.bytes()!=0||h.executable_known()||h.executable())))return false;
        if(h.name()==q.hook_name())selected=&h;
    }
    if(!q.explicitly_read_hook())return state=="not_requested"&&v.script_lines().empty();
    if(!selected)return false;
    if(selected->state()!="readable_metadata")return state==selected->state()&&v.script_lines().empty();
    if(state!="read_only_text")return (state=="too_large"||state=="binary_or_encoding"||state=="withheld_sensitive"||state=="too_many_lines")&&v.script_lines().empty();
    if(selected->bytes()>64*1024||v.script_lines_size()>400)return false;
    for(const auto &line:v.script_lines()){
        const auto text=qs(line);if(text.size()>2002||utf8(text)!=line||text.contains('\n')||text.contains('\r')||text.contains(QChar(u'\0')))return false;
    }
    return true;
}
}
void MainWindow::buildHookReviewWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("钩子管理"),QStringLiteral("standard hooks · read only"),true);hookReviewPage_=f.page;f.page->setObjectName("hookReviewWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *p:{f.conditions,f.results}){p->setContentsMargins(6,6,6,6);p->setSpacing(4);}
    f.page->setStyleSheet(QStringLiteral("QWidget#hookReviewWorkbench QLabel#section {font-size:15px;} QWidget#hookReviewWorkbench QLabel#info, QWidget#hookReviewWorkbench QLabel#hookReviewState, QWidget#hookReviewWorkbench QLabel#hookReviewStatus, QWidget#hookReviewWorkbench QLabel#hookReviewScope {padding:3px 4px;} QWidget#hookReviewWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;} QWidget#hookReviewWorkbench QPushButton {padding:4px 8px;} QWidget#hookReviewWorkbench QHeaderView::section {padding:3px 4px;} QWidget#hookReviewWorkbench QTableView::item {padding:2px;}"));
    // These are three fixed, short heading labels followed by a stretch.
    // Do not cap them at the style's preferred hint: native font fallback
    // can need a larger line box or advance than that hint (notably macOS).
    // Reserve the polished text metrics plus the actual style/margin insets,
    // without changing fonts, wrapping, badge wording or padding.
    for(auto *heading:f.heading->findChildren<QLabel*>()){
        heading->setWordWrap(false);heading->setSizePolicy(QSizePolicy::Minimum,QSizePolicy::Fixed);
        heading->ensurePolished();
        const auto metrics=heading->fontMetrics();const auto ink=metrics.boundingRect(heading->text());
        const auto insets=heading->size()-heading->contentsRect().size();
        const int margin=2*heading->margin();
        const QSize measured(std::max(metrics.horizontalAdvance(heading->text()),ink.width())+std::max(0,insets.width())+margin+4,
                             std::max(metrics.height(),ink.height())+std::max(0,insets.height())+margin+2);
        heading->setMinimumSize(heading->sizeHint().expandedTo(measured));
    }
    f.heading->layout()->invalidate();f.heading->updateGeometry();
    // The actual catalog and text already scroll independently. Avoid a
    // nested parent scroll area hiding the selected receipt or actions.
    for(int i=0;i<2;++i)if(auto *outer=qobject_cast<QScrollArea*>(f.split->widget(i))){auto *pane=outer->takeWidget();auto *old=f.split->replaceWidget(i,pane);delete old;}
    auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPixelSize(12);f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({440,440});
    auto *select=new QHBoxLayout;select->addWidget(label(tr("所选标准钩子"),"section"));hookReviewName_=new QComboBox;hookReviewName_->setObjectName("hookReviewName");hookReviewName_->addItem(tr("未选择"),QString{});for(const auto &name:standardHookReviewNames())hookReviewName_->addItem(name,name);hookReviewName_->setEditable(false);select->addWidget(hookReviewName_,1);
    hookReviewConsent_=new QCheckBox(tr("明确同意读取当前钩子有限文本（不执行）"));hookReviewConsent_->setObjectName("hookReviewConsent");hookReviewConsent_->setChecked(false);select->addWidget(hookReviewConsent_);f.outer->insertLayout(f.outer->indexOf(f.split),select);
    hookReviewScopeLabel_=label(tr("仅当前仓库直接配置和标准位置；全局、系统及实际生效钩子路径未知。"),"info");hookReviewScopeLabel_->setObjectName("hookReviewScope");f.outer->insertWidget(f.outer->indexOf(f.split),hookReviewScopeLabel_);
    f.conditions->addWidget(label(tr("实际标准钩子元数据"),"section"));hookReviewRows_=new QTableWidget(0,4);hookReviewRows_->setObjectName("hookReviewRows");hookReviewRows_->setHorizontalHeaderLabels({tr("固定名称"),tr("状态"),tr("字节"),tr("执行位")});hookReviewRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);hookReviewRows_->setSelectionMode(QAbstractItemView::NoSelection);hookReviewRows_->verticalHeader()->hide();hookReviewRows_->setFont(font);hookReviewRows_->setWordWrap(false);hookReviewRows_->setTextElideMode(Qt::ElideNone);for(int j=0;j<4;++j)hookReviewRows_->horizontalHeader()->setSectionResizeMode(j,QHeaderView::ResizeToContents);hookReviewRows_->horizontalHeader()->setStretchLastSection(true);f.conditions->addWidget(hookReviewRows_,1);
    f.results->addWidget(label(tr("所选有限文本（只读）"),"section"));hookReviewState_=label(tr("没有当前选中回执。"),"info");hookReviewState_->setObjectName("hookReviewState");f.results->addWidget(hookReviewState_);
    hookReviewText_=new QPlainTextEdit;hookReviewText_->setObjectName("hookReviewText");hookReviewText_->setAccessibleName(tr("当前选中钩子有限展示文本"));hookReviewText_->setReadOnly(true);hookReviewText_->setFont(font);hookReviewText_->setWordWrapMode(QTextOption::WrapAnywhere);hookReviewText_->setMinimumWidth(0);hookReviewText_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Expanding);f.results->addWidget(hookReviewText_,1);
    hookReviewStatus_=label(tr("请选择标准钩子，读取文本需要单独同意。"),"info");hookReviewStatus_->setObjectName("hookReviewStatus");f.resultActions->addWidget(hookReviewStatus_,1);
    hookReviewMetadata_=button(tr("观察元数据"));hookReviewMetadata_->setObjectName("hookReviewMetadata");f.resultActions->addWidget(hookReviewMetadata_);hookReviewRead_=button(tr("读取所选文本"),true);hookReviewRead_->setObjectName("hookReviewRead");f.resultActions->addWidget(hookReviewRead_);
    auto *command=commandPreviewLabel(tr("只读 · 不执行钩子或助手"),"hookReviewCommand");command->setWordWrap(false);auto *scroll=commandPreviewPane(command,"hookReviewCommandScroll");f.actions->addWidget(scroll,1);scroll->ensurePolished();command->ensurePolished();scroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);scroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+scroll->horizontalScrollBar()->sizeHint().height()+2);
    hookReviewTry_=button(tr("试运行（未开放）"));hookReviewTry_->setObjectName("hookReviewTry");hookReviewTry_->setEnabled(false);f.actions->addWidget(hookReviewTry_);hookReviewClose_=button(tr("取消 / 返回历史"));hookReviewClose_->setObjectName("hookReviewClose");f.actions->addWidget(hookReviewClose_);pages_->addWidget(f.page);
    if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,hookReviewNav_,pages_,f.page);
    connect(hookReviewName_,&QComboBox::currentIndexChanged,this,[this]{QSignalBlocker blocker(hookReviewConsent_);hookReviewConsent_->setChecked(false);invalidateHookReviewWorkbench();updateHookReviewWorkbench();});
    connect(hookReviewConsent_,&QCheckBox::toggled,this,[this]{invalidateHookReviewWorkbench();updateHookReviewWorkbench();});
    connect(hookReviewMetadata_,&QPushButton::clicked,this,[this]{submitHookReviewWorkbench(false);});connect(hookReviewRead_,&QPushButton::clicked,this,[this]{submitHookReviewWorkbench(true);});
    connect(hookReviewClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool visible=pages_->currentWidget()==hookReviewPage_;if(hookReviewVisible_&&!visible){QSignalBlocker a(hookReviewName_),b(hookReviewConsent_);hookReviewName_->setCurrentIndex(0);hookReviewConsent_->setChecked(false);invalidateHookReviewWorkbench();}hookReviewVisible_=visible;updateHookReviewWorkbench();});updateHookReviewWorkbench();
}
bool MainWindow::hookReviewScope() const{
    return hookReviewPage_&&hasRepo_&&handshaken_&&core_.ready()&&pages_->currentWidget()==hookReviewPage_&&!hookReviewTree_.empty()&&hookReviewTree_==repo_.tree_id()&&hookReviewRepo_==repo_.repo_id()&&hookReviewHead_==repo_.head_oid();
}
void MainWindow::openHookReviewWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==hookReviewPage_)return;
    leavePreview();invalidateHookReviewWorkbench();hookReviewTree_=repo_.tree_id();hookReviewRepo_=repo_.repo_id();hookReviewHead_=repo_.head_oid();
    {QSignalBlocker a(hookReviewName_),b(hookReviewConsent_);hookReviewName_->setCurrentIndex(0);hookReviewConsent_->setChecked(false);}
    pages_->setCurrentWidget(hookReviewPage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(hookReviewNav_,0,6);updateHookReviewWorkbench();
}
std::optional<gitdock::v1::ConnectionSecurityQuery> MainWindow::hookReviewQuery(bool read) const{
    if(!hookReviewScope())return {};const auto name=hookReviewName_->currentData().toString();
    if((!name.isEmpty()&&!standardHookReviewNames().contains(name))||(read&&(name.isEmpty()||!hookReviewConsent_->isChecked())))return {};
    gitdock::v1::ConnectionSecurityQuery q;q.set_tree_id(hookReviewTree_);q.set_kind(3);q.set_hook_name(utf8(name));q.set_explicitly_read_hook(read);return q;
}
void MainWindow::invalidateHookReviewWorkbench(){
    if(!hookReviewPage_)return;const bool own=hookReviewPending_&&hookReviewSubmitted_&&active_&&!pending_&&active_->kind==Kind::HookReviewWorkbench&&active_->request.request_id()==hookReviewRequest_&&active_->request.generation()==hookReviewGeneration_&&generation_==hookReviewGeneration_&&active_->request.has_connection_security()&&active_->request.connection_security().SerializeAsString()==hookReviewSubmitted_->SerializeAsString();
    ++hookReviewEpoch_;hookReviewPending_=false;hookReviewSubmitted_.reset();hookReviewResult_.reset();hookReviewRequest_=hookReviewGeneration_=hookReviewSubmittedEpoch_=0;hookReviewRows_->setRowCount(0);hookReviewText_->clear();hookReviewState_->setText(tr("没有当前选中回执。"));hookReviewScopeLabel_->setText(tr("仅当前仓库直接配置和标准位置；全局、系统及实际生效钩子路径未知。"));hookReviewStatus_->setText(tr("旧选择已失效；请明确重新观察。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::hookReviewCurrent() const{
    if(!hookReviewSubmitted_||!hookReviewResult_||active_||pending_||hookReviewPending_||hookReviewGeneration_!=generation_||hookReviewSubmittedEpoch_!=hookReviewEpoch_)return false;
    const auto q=hookReviewQuery(hookReviewSubmitted_->explicitly_read_hook());return q&&q->SerializeAsString()==hookReviewSubmitted_->SerializeAsString();
}
void MainWindow::updateHookReviewWorkbench(){
    if(!hookReviewPage_)return;const bool visible=pages_->currentWidget()==hookReviewPage_,scope=hookReviewScope();
    const auto q=hookReviewSubmitted_?hookReviewQuery(hookReviewSubmitted_->explicitly_read_hook()):std::nullopt;
    if((hookReviewPending_||hookReviewResult_)&&(!q||!hookReviewSubmitted_||hookReviewGeneration_!=generation_||hookReviewSubmittedEpoch_!=hookReviewEpoch_||q->SerializeAsString()!=hookReviewSubmitted_->SerializeAsString())){
        const QSignalBlocker blocker(hookReviewConsent_);hookReviewConsent_->setChecked(false);invalidateHookReviewWorkbench();
    }
    if(!scope&&hookReviewConsent_->isChecked()){const QSignalBlocker blocker(hookReviewConsent_);hookReviewConsent_->setChecked(false);}
    hookReviewNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());hookReviewName_->setEnabled(scope&&!pending_&&(!active_||active_->kind==Kind::HookReviewWorkbench));hookReviewConsent_->setEnabled(scope&&!pending_&&(!active_||active_->kind==Kind::HookReviewWorkbench)&&!hookReviewName_->currentData().toString().isEmpty());hookReviewMetadata_->setEnabled(scope&&!active_&&!pending_);hookReviewRead_->setEnabled(scope&&!active_&&!pending_&&hookReviewQuery(true).has_value());hookReviewClose_->setEnabled(visible);hookReviewTry_->setEnabled(false);
    if(visible&&!scope)hookReviewStatus_->setText(tr("仓库上下文变化；请重新打开。"));if(visible&&!active_&&!pending_)setStatus(hookReviewStatus_->text());
}
void MainWindow::submitHookReviewWorkbench(bool read){
    updateHookReviewWorkbench();if(!(read?hookReviewRead_:hookReviewMetadata_)->isEnabled())return;
    if(!read){const QSignalBlocker blocker(hookReviewConsent_);hookReviewConsent_->setChecked(false);}
    const auto q=hookReviewQuery(read);if(!q)return;invalidateHookReviewWorkbench();hookReviewSubmitted_=q;hookReviewPending_=true;hookReviewGeneration_=generation_+1;hookReviewRequest_=id_+1;hookReviewSubmittedEpoch_=hookReviewEpoch_;hookReviewStatus_->setText(read?tr("正在只读核验明确选中钩子的有限文本。"):tr("正在观察标准位置元数据，不读取脚本文本。"));
    gitdock::v1::Request r;*r.mutable_connection_security()=*q;queue({Kind::HookReviewWorkbench,std::move(r)});
}
void MainWindow::completeHookReviewWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!hookReviewPending_||!hookReviewSubmitted_||job.request.request_id()!=hookReviewRequest_||job.request.generation()!=hookReviewGeneration_)return;
    const auto q=hookReviewQuery(hookReviewSubmitted_->explicitly_read_hook());auto refuse=[this](const QString &s){const QSignalBlocker blocker(hookReviewConsent_);hookReviewConsent_->setChecked(false);invalidateHookReviewWorkbench();hookReviewStatus_->setText(s);updateHookReviewWorkbench();};
    // The native result carries the exact tree/kind but no hook-name echo.
    // Only this exact dispatch selector, request, generation and epoch may
    // bind its selected text to the current selected name.
    if(!current||!q||hookReviewGeneration_!=generation_||hookReviewSubmittedEpoch_!=hookReviewEpoch_||!job.request.has_connection_security()||job.request.connection_security().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=hookReviewSubmitted_->SerializeAsString()){refuse(tr("旧选择已失效；不会展示钩子文本。"));return;}
    if(!r.has_connection_security()||!exactHookReviewReceipt(*q,r.connection_security())){refuse(tr("未取得一致的只读钩子观察；不展示文本。"));return;}
    const auto &v=r.connection_security();hookReviewPending_=false;hookReviewResult_=v;hookReviewRows_->setRowCount(v.hooks_size());
    for(int i=0;i<v.hooks_size();++i){const auto &h=v.hooks(i);const QStringList cells{qs(h.name()),hookReviewMetadataState(h.state()),QString::number(h.bytes()),h.executable_known()?(h.executable()?tr("有"):tr("无")):tr("未知")};for(int j=0;j<4;++j){auto *cell=new QTableWidgetItem(cells[j]);cell->setData(Qt::AccessibleTextRole,cells[j]);cell->setData(Qt::UserRole,j==1?qs(h.state()):cells[j]);hookReviewRows_->setItem(i,j,cell);}}
    hookReviewScopeLabel_->setText(tr("仅当前仓库直接配置和标准位置；实际生效未知。include %1 · 自定义路径 %2。").arg(v.includes()).arg(v.custom_hooks_path_count()));
    const auto state=v.selected_hook_state();const auto selected=q->hook_name().empty()?tr("未选择"):qs(q->hook_name());
    if(state=="read_only_text"){QStringList lines;for(const auto &line:v.script_lines())lines<<qs(line);hookReviewText_->setPlainText(lines.join('\n'));hookReviewState_->setText(tr("%1：已取得有限展示文本；不是逐字节原文或执行许可。").arg(selected));}
    else if(state=="withheld_sensitive")hookReviewState_->setText(tr("%1：发现敏感提示，整段文本隐藏。").arg(selected));
    else if(state=="effective_path_unknown")hookReviewState_->setText(tr("存在 include 或自定义路径；实际路径未知，不读取脚本。"));
    else if(state=="not_requested")hookReviewState_->setText(tr("%1：仅元数据；未读取脚本文本。").arg(selected));
    else if(state=="directory_unavailable")hookReviewState_->setText(tr("标准目录不可观察；未读取脚本。"));
    else if(state=="missing"||state=="unreadable"||state=="unsupported_type")hookReviewState_->setText(tr("%1：%2；未读取文本。").arg(selected,hookReviewMetadataState(state)));
    else hookReviewState_->setText(tr("%1：超出有限文本读取条件；未展示脚本。").arg(selected));
    hookReviewStatus_->setText(tr("只读观察；未执行钩子，未改变分支、索引或工作树。"));updateHookReviewWorkbench();
}
