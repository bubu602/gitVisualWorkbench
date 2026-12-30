// GD154 dependency inventory only; the raw archive identifier never enters IPC.
void MainWindow::buildArchWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("GNU Arch 依赖预检"),QStringLiteral("archimport / tla · local observation"));archWorkbench_=f.page;f.page->setObjectName("archWorkbench");
    f.conditions->addWidget(label(tr("来源范围 · 当前仓库"),"section"));archWorkbenchRepo_=new QPlainTextEdit;archWorkbenchRepo_->setReadOnly(true);archWorkbenchRepo_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);archWorkbenchRepo_->setFixedHeight(68);f.conditions->addWidget(archWorkbenchRepo_);
    f.conditions->addWidget(label(tr("GNU Arch 档案标识（仅本机保存当前输入）")));archWorkbenchInput_=new QLineEdit;archWorkbenchInput_->setObjectName("archWorkbenchInput");archWorkbenchInput_->setEchoMode(QLineEdit::Password);archWorkbenchInput_->setMaxLength(1024);archWorkbenchInput_->setPlaceholderText(tr("输入档案标识；始终隐藏"));archWorkbenchInput_->setContextMenuPolicy(Qt::NoContextMenu);archWorkbenchInput_->setInputMethodHints(Qt::ImhHiddenText|Qt::ImhSensitiveData|Qt::ImhNoPredictiveText);f.conditions->addWidget(archWorkbenchInput_);
    f.conditions->addWidget(label(tr("只检查本机命令清单、CLI 文件观察。不会访问档案、扫描目标、运行迁移依赖或归档脚本。"),"info"));archWorkbenchState_=label(tr("需要显式检查。"),"info");archWorkbenchState_->setTextFormat(Qt::PlainText);f.conditions->addWidget(archWorkbenchState_);f.conditions->addStretch();
    f.results->addWidget(label(tr("依赖与来源 · 只读观察"),"section"));archWorkbenchRows_=new QTableWidget(0,3);archWorkbenchRows_->setObjectName("archWorkbenchRows");archWorkbenchRows_->setHorizontalHeaderLabels({tr("观察项"),tr("实际状态"),tr("含义")});archWorkbenchRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);archWorkbenchRows_->verticalHeader()->hide();archWorkbenchRows_->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);archWorkbenchRows_->setColumnWidth(0,140);archWorkbenchRows_->setColumnWidth(1,210);archWorkbenchRows_->setColumnWidth(2,250);f.results->addWidget(archWorkbenchRows_,1);
    f.results->addWidget(label(tr("无可执行导入计划。若工具未找到，可查看本机环境或返回当前仓库内置历史；内置历史不是 Arch 导入。"),"info"));
    f.resultActions->addStretch();archWorkbenchEnvironment_=button(tr("查看本机环境"));archWorkbenchEnvironment_->setObjectName("archWorkbenchEnvironment");f.resultActions->addWidget(archWorkbenchEnvironment_);archWorkbenchDisabled_=button(tr("导入（不可执行）"));archWorkbenchDisabled_->setObjectName("archWorkbenchDisabled");archWorkbenchDisabled_->setEnabled(false);f.resultActions->addWidget(archWorkbenchDisabled_);
    auto *preview=commandPreviewLabel(tr("仅本机 Git 命令清单 / tla 文件观察 · 不执行归档脚本"),"archWorkbenchCommand");f.actions->addWidget(commandPreviewPane(preview,"archWorkbenchCommandScroll"),1);archWorkbenchClose_=button(tr("返回内置历史"));f.actions->addWidget(archWorkbenchClose_);archWorkbenchRun_=button(tr("检查依赖"),true);archWorkbenchRun_->setObjectName("archWorkbenchRun");f.actions->addWidget(archWorkbenchRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,archWorkbenchNav_,pages_,f.page);
    connect(archWorkbenchInput_,&QLineEdit::textChanged,this,[this]{invalidateArchWorkbench();updateArchWorkbench();});connect(archWorkbenchRun_,&QPushButton::clicked,this,&MainWindow::submitArchWorkbench);connect(archWorkbenchClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(archWorkbenchEnvironment_,&QPushButton::clicked,this,[this]{if(archWorkbenchCurrent()&&environment_&&environment_->isEnabled())environment_->click();});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==archWorkbench_;if(archWorkbenchVisible_&&!now){invalidateArchWorkbench();QSignalBlocker b(archWorkbenchInput_);archWorkbenchInput_->clear();}archWorkbenchVisible_=now;updateArchWorkbench();});updateArchWorkbench();
}
void MainWindow::openArchWorkbench(){
    if(!hasRepo_||active_||pending_||!archWorkbench_||pages_->currentWidget()==archWorkbench_)return;leavePreview();invalidateArchWorkbench();{QSignalBlocker b(archWorkbenchInput_);archWorkbenchInput_->clear();}pages_->setCurrentWidget(archWorkbench_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(archWorkbenchNav_,0,6);updateArchWorkbench();
}
QByteArray MainWindow::archWorkbenchInputDigest()const{
    if(!archWorkbenchInput_)return {};const auto text=archWorkbenchInput_->text();const auto raw=text.toUtf8();if(text.trimmed().isEmpty()||raw.size()>1024)return {};
    for(QChar c:text){const auto u=c.unicode();if(c.category()==QChar::Other_Control||(u>=0x202a&&u<=0x202e)||(u>=0x2066&&u<=0x2069))return {};}
    return QCryptographicHash::hash(raw,QCryptographicHash::Sha256);
}
std::optional<gitdock::v1::MigrationBridgeQuery> MainWindow::archWorkbenchQuery()const{
    if(!hasRepo_||!archWorkbench_||archWorkbenchInputDigest().isEmpty())return std::nullopt;
    gitdock::v1::MigrationBridgeQuery q;q.set_tree_id(repo_.tree_id());q.set_kind(gitdock::v1::MIGRATION_BRIDGE_KIND_ARCH);q.set_source(gitdock::v1::MIGRATION_SOURCE_KIND_ARCHIVE);q.set_mode(1);return q;
}
bool MainWindow::archWorkbenchCurrent()const{
    const auto q=archWorkbenchQuery();return q&&pages_->currentWidget()==archWorkbench_&&!active_&&!pending_&&!archWorkbenchPending_&&archWorkbenchSelection_&&archWorkbenchResult_&&archWorkbenchGeneration_==generation_&&archWorkbenchDigest_==archWorkbenchInputDigest()&&q->SerializeAsString()==archWorkbenchSelection_->SerializeAsString()&&archWorkbenchResult_->tree_id()==q->tree_id()&&archWorkbenchResult_->kind()==q->kind()&&archWorkbenchResult_->mode()==q->mode()&&archWorkbenchResult_->source()==q->source();
}
void MainWindow::invalidateArchWorkbench(){
    if(!archWorkbench_)return;const bool own=archWorkbenchPending_&&archWorkbenchSelection_&&active_&&!pending_&&active_->kind==Kind::ArchWorkbench&&active_->request.generation()==archWorkbenchGeneration_&&generation_==archWorkbenchGeneration_&&active_->request.migration_bridge().SerializeAsString()==archWorkbenchSelection_->SerializeAsString();archWorkbenchPending_=false;archWorkbenchSelection_.reset();archWorkbenchResult_.reset();archWorkbenchDigest_.clear();archWorkbenchGeneration_=0;if(own){++generation_;cancelActive();}
    archWorkbenchRows_->setRowCount(0);archWorkbenchState_->setText(tr("输入变化，需要显式重新检查；旧观察不可使用。"));
}
void MainWindow::updateArchWorkbench(){
    if(!archWorkbench_)return;if((archWorkbenchPending_||archWorkbenchResult_)&&archWorkbenchGeneration_!=generation_)invalidateArchWorkbench();const bool visible=pages_->currentWidget()==archWorkbench_,enabled=visible&&hasRepo_;archWorkbenchNav_->setEnabled(hasRepo_&&!active_);archWorkbenchInput_->setEnabled(enabled);archWorkbenchRun_->setEnabled(enabled&&!active_&&!pending_&&archWorkbenchQuery().has_value());archWorkbenchEnvironment_->setEnabled(archWorkbenchCurrent());archWorkbenchRepo_->setPlainText(enabled?tr("当前仓库：%1\n对象格式：%2").arg(visiblePath(qs(repo_.root())),qs(repo_.object_format())):QString{});archWorkbenchRepo_->setAccessibleDescription(enabled?qs(repo_.root()):QString{});if(enabled&&!active_&&!pending_&&!archWorkbenchPending_)setStatus(archWorkbenchState_->text());
}
void MainWindow::submitArchWorkbench(){
    const auto q=archWorkbenchQuery();if(!q||active_||pending_||pages_->currentWidget()!=archWorkbench_)return;invalidateArchWorkbench();archWorkbenchPending_=true;archWorkbenchSelection_=q;archWorkbenchDigest_=archWorkbenchInputDigest();archWorkbenchGeneration_=generation_+1;archWorkbenchState_->setText(tr("正在观察本机依赖；改变输入将取消旧结果。"));gitdock::v1::Request r;*r.mutable_migration_bridge()=*q;queue({Kind::ArchWorkbench,std::move(r)});
}
void MainWindow::failArchWorkbench(const gitdock::v1::MigrationBridgeQuery &q){
    if(!archWorkbenchPending_||!archWorkbenchSelection_||archWorkbenchGeneration_!=generation_||q.SerializeAsString()!=archWorkbenchSelection_->SerializeAsString())return;invalidateArchWorkbench();archWorkbenchState_->setText(tr("检查未完成；依赖及来源状态未知。"));updateArchWorkbench();
}
void MainWindow::showArchWorkbench(const gitdock::v1::MigrationBridgeQuery &q,const gitdock::v1::MigrationBridge &v,bool canceled){
    const auto current=archWorkbenchQuery();if(canceled||!current||!archWorkbenchPending_||!archWorkbenchSelection_||archWorkbenchGeneration_!=generation_||archWorkbenchDigest_!=archWorkbenchInputDigest()||q.SerializeAsString()!=archWorkbenchSelection_->SerializeAsString()||q.SerializeAsString()!=current->SerializeAsString()){invalidateArchWorkbench();updateArchWorkbench();return;}
    const bool ok=v.tree_id()==q.tree_id()&&v.kind()==gitdock::v1::MIGRATION_BRIDGE_KIND_ARCH&&v.mode()==1&&v.source()==gitdock::v1::MIGRATION_SOURCE_KIND_ARCHIVE&&q.authors().empty()&&v.dependency()=="tla"&&!v.cvsps_present()&&!v.authors_supplied()&&!v.author_rows()&&!v.duplicate_lines_size()&&!v.malformed_lines_size();
    if(!ok){invalidateArchWorkbench();archWorkbenchState_->setText(tr("观察回应不一致；依赖和来源状态未知。"));updateArchWorkbench();return;}
    archWorkbenchPending_=false;archWorkbenchResult_=v;
    const QStringList heads{tr("来源类型"),tr("archimport"),tr("tla"),tr("档案存在 / 可访问"),tr("导入计划")};
    const QStringList values{tr("GNU Arch 档案标识（已隐藏）"),v.command_present()?tr("命令清单检测到"):tr("命令清单未检测到"),v.dependency_present()?tr("观察到 CLI 文件"):tr("观察范围未找到 CLI 文件"),tr("未知"),tr("无可执行计划")};
    const QStringList notes{tr("当前输入已绑定，未传入核心"),tr("未运行桥接命令"),tr("未运行依赖，不保证可用"),tr("未访问、未读取来源"),tr("不执行迁移或脚本")};
    archWorkbenchRows_->setRowCount(heads.size());for(int i=0;i<heads.size();++i){const QStringList row{heads[i],values[i],notes[i]};for(int j=0;j<3;++j){auto *item=new QTableWidgetItem(row[j]);item->setToolTip(row[j]);archWorkbenchRows_->setItem(i,j,item);}}
    archWorkbenchState_->setText(!v.command_present()||!v.dependency_present()?tr("本机观察有依赖未检测到；可查看环境或返回内置历史。来源未知。"):tr("本机观察检测到命令和 CLI 文件；未验证可执行性或来源，无导入计划。"));updateArchWorkbench();
}
