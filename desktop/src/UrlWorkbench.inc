// GD119 local URL component read only. Input is masked, only host may be copied.
namespace {
QByteArray urlWorkbenchScopeDigest(const gitdock::v1::TextPresentationQuery &q){return QCryptographicHash::hash(QByteArray::fromStdString(q.SerializeAsString()),QCryptographicHash::Sha256);}
bool urlWorkbenchHost(const std::string &host){
    if(host.empty()||host.size()>253)return false;const bool ipv6=host.find(':')!=std::string::npos;
    if(ipv6)return host.find_first_not_of("0123456789abcdef:") == std::string::npos;
    if(host.find_first_not_of("abcdefghijklmnopqrstuvwxyz0123456789.-")!=std::string::npos||host.front()=='.'||host.back()=='.'||host.find("..")!=std::string::npos)return false;
    for(const auto &part:qs(host).split('.'))if(part.isEmpty()||part.startsWith('-')||part.endsWith('-'))return false;
    return true;
}
}
void MainWindow::buildUrlWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("解析远程地址"),QStringLiteral("git url-parse · local only"));urlWorkbench_=f.page;f.page->setObjectName("urlWorkbench");
    f.conditions->addWidget(label(tr("解析条件 · 当前仓库"),"section"));f.conditions->addWidget(label(tr("远程地址 / 本地路径")));
    urlWorkbenchInput_=new QLineEdit;urlWorkbenchInput_->setObjectName("urlWorkbenchInput");urlWorkbenchInput_->setEchoMode(QLineEdit::Password);urlWorkbenchInput_->setPlaceholderText(tr("粘贴待解析地址；输入始终隐藏"));urlWorkbenchInput_->setContextMenuPolicy(Qt::NoContextMenu);urlWorkbenchInput_->setInputMethodHints(Qt::ImhHiddenText|Qt::ImhSensitiveData|Qt::ImhNoPredictiveText);f.conditions->addWidget(urlWorkbenchInput_);
    auto *hide=new QCheckBox(tr("隐藏认证及敏感查询"));hide->setChecked(true);hide->setEnabled(false);f.conditions->addWidget(hide);
    urlWorkbenchHostOnly_=new QCheckBox(tr("仅显示主机名"));f.conditions->addWidget(urlWorkbenchHostOnly_);
    f.conditions->addWidget(label(tr("本地解析，不联网。输入始终隐藏，路径默认不展示，认证与查询参数不会复制。只允许复制已规范化主机。"),"info"));urlWorkbenchState_=label(tr("需要显式解析。"),"info");urlWorkbenchState_->setTextFormat(Qt::PlainText);f.conditions->addWidget(urlWorkbenchState_);f.conditions->addStretch();
    f.results->addWidget(label(tr("地址组成 · 安全本机观察"),"section"));urlWorkbenchRows_=new QTableWidget(0,3);urlWorkbenchRows_->setObjectName("urlWorkbenchRows");urlWorkbenchRows_->setHorizontalHeaderLabels({tr("字段"),tr("解析结果"),tr("含义")});urlWorkbenchRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);urlWorkbenchRows_->verticalHeader()->hide();urlWorkbenchRows_->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);urlWorkbenchRows_->setColumnWidth(0,110);urlWorkbenchRows_->setColumnWidth(1,230);urlWorkbenchRows_->setColumnWidth(2,230);f.results->addWidget(urlWorkbenchRows_,1);
    urlWorkbenchHost_=new QLineEdit;urlWorkbenchHost_->setObjectName("urlWorkbenchHost");urlWorkbenchHost_->setReadOnly(true);urlWorkbenchHost_->setPlaceholderText(tr("规范化主机（本地来源无主机）"));f.results->addWidget(urlWorkbenchHost_);
    f.resultActions->addStretch();urlWorkbenchCopy_=button(tr("复制主机名"),true);f.resultActions->addWidget(urlWorkbenchCopy_);auto *preview=commandPreviewLabel(tr("git url-parse · 不联网 · 原始输出未采集"),"urlWorkbenchCommand");f.actions->addWidget(commandPreviewPane(preview,"urlWorkbenchCommandScroll"),1);urlWorkbenchClose_=button(tr("返回历史"));f.actions->addWidget(urlWorkbenchClose_);urlWorkbenchRun_=button(tr("解析地址"),true);f.actions->addWidget(urlWorkbenchRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,urlWorkbenchNav_,pages_,f.page);
    connect(urlWorkbenchInput_,&QLineEdit::textChanged,this,[this]{invalidateUrlWorkbench();updateUrlWorkbench();});connect(urlWorkbenchHostOnly_,&QCheckBox::toggled,this,&MainWindow::renderUrlWorkbench);
    connect(urlWorkbenchRun_,&QPushButton::clicked,this,&MainWindow::submitUrlWorkbench);connect(urlWorkbenchClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});connect(urlWorkbenchCopy_,&QPushButton::clicked,this,[this]{if(urlWorkbenchCurrent()&&!urlWorkbenchResult_->local()&&urlWorkbenchHost(urlWorkbenchResult_->host()))QApplication::clipboard()->setText(qs(urlWorkbenchResult_->host()));});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==urlWorkbench_;if(urlWorkbenchVisible_&&!now){invalidateUrlWorkbench();QSignalBlocker b(urlWorkbenchInput_);urlWorkbenchInput_->clear();}urlWorkbenchVisible_=now;updateUrlWorkbench();});updateUrlWorkbench();
}
void MainWindow::openUrlWorkbench(){
    if(!hasRepo_||active_||pending_||!urlWorkbench_||pages_->currentWidget()==urlWorkbench_)return;leavePreview();invalidateUrlWorkbench();{QSignalBlocker a(urlWorkbenchInput_),b(urlWorkbenchHostOnly_);urlWorkbenchInput_->clear();urlWorkbenchHostOnly_->setChecked(false);}pages_->setCurrentWidget(urlWorkbench_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(urlWorkbenchNav_,0,6);updateUrlWorkbench();
}
std::optional<gitdock::v1::TextPresentationQuery> MainWindow::urlWorkbenchQuery()const{
    if(!hasRepo_||!urlWorkbench_)return std::nullopt;const auto text=urlWorkbenchInput_->text();const auto raw=utf8(text);if(raw.empty()||raw.size()>2048)return std::nullopt;for(QChar c:text){const auto u=c.unicode();if(c.category()==QChar::Other_Control||(u>=0x202a&&u<=0x202e)||(u>=0x2066&&u<=0x2069))return std::nullopt;}
    gitdock::v1::TextPresentationQuery q;q.set_tree_id(repo_.tree_id());q.set_mode("url");q.set_text(raw);return q;
}
bool MainWindow::urlWorkbenchCurrent()const{
    const auto q=urlWorkbenchQuery();return q&&pages_->currentWidget()==urlWorkbench_&&!active_&&!pending_&&!urlWorkbenchPending_&&urlWorkbenchResult_&&urlWorkbenchGeneration_==generation_&&urlWorkbenchDigest_==urlWorkbenchScopeDigest(*q)&&urlWorkbenchResult_->tree_id()==q->tree_id()&&urlWorkbenchResult_->mode()=="url";
}
void MainWindow::invalidateUrlWorkbench(){
    if(!urlWorkbench_)return;const bool own=urlWorkbenchPending_&&active_&&!pending_&&active_->kind==Kind::UrlWorkbench&&active_->request.generation()==urlWorkbenchGeneration_&&generation_==urlWorkbenchGeneration_&&urlWorkbenchScopeDigest(active_->request.text_presentation())==urlWorkbenchDigest_;urlWorkbenchPending_=false;urlWorkbenchDigest_.clear();urlWorkbenchResult_.reset();urlWorkbenchGeneration_=0;if(own){++generation_;cancelActive();}
    urlWorkbenchRows_->setRowCount(0);urlWorkbenchHost_->clear();urlWorkbenchState_->setText(tr("选择变化，需要显式重新解析。"));
}
void MainWindow::updateUrlWorkbench(){
    if(!urlWorkbench_)return;if((urlWorkbenchPending_||urlWorkbenchResult_)&&urlWorkbenchGeneration_!=generation_)invalidateUrlWorkbench();const bool visible=pages_->currentWidget()==urlWorkbench_,enabled=visible&&hasRepo_;urlWorkbenchNav_->setEnabled(hasRepo_&&!active_);urlWorkbenchInput_->setEnabled(enabled);urlWorkbenchHostOnly_->setEnabled(enabled);urlWorkbenchRun_->setEnabled(enabled&&!active_&&!pending_&&urlWorkbenchQuery().has_value());urlWorkbenchCopy_->setEnabled(urlWorkbenchCurrent()&&!urlWorkbenchResult_->local()&&urlWorkbenchHost(urlWorkbenchResult_->host()));if(enabled&&!active_&&!pending_&&!urlWorkbenchPending_)setStatus(urlWorkbenchState_->text());
}
void MainWindow::submitUrlWorkbench(){
    const auto q=urlWorkbenchQuery();if(!q||active_||pending_||pages_->currentWidget()!=urlWorkbench_)return;invalidateUrlWorkbench();urlWorkbenchPending_=true;urlWorkbenchDigest_=urlWorkbenchScopeDigest(*q);urlWorkbenchGeneration_=generation_+1;urlWorkbenchState_->setText(tr("正在本地解析；改变选择将取消旧结果。"));gitdock::v1::Request r;*r.mutable_text_presentation()=*q;queue({Kind::UrlWorkbench,std::move(r)});
}
void MainWindow::failUrlWorkbench(const gitdock::v1::TextPresentationQuery &q){
    if(!urlWorkbenchPending_||urlWorkbenchGeneration_!=generation_||urlWorkbenchScopeDigest(q)!=urlWorkbenchDigest_)return;invalidateUrlWorkbench();urlWorkbenchState_->setText(tr("地址不可解析或读取未完成；没有结果。"));updateUrlWorkbench();
}
void MainWindow::showUrlWorkbench(const gitdock::v1::TextPresentationQuery &q,const gitdock::v1::TextPresentationResult &v,bool canceled){
    const auto current=urlWorkbenchQuery();if(canceled||!current||!urlWorkbenchPending_||urlWorkbenchGeneration_!=generation_||urlWorkbenchScopeDigest(q)!=urlWorkbenchDigest_||urlWorkbenchScopeDigest(*current)!=urlWorkbenchDigest_){invalidateUrlWorkbench();updateUrlWorkbench();return;}
    const auto &s=v.status();const auto &scheme=v.scheme();const auto &port=v.port();bool portOk=port.empty();if(!port.empty()&&port.size()<=5&&port.find_first_not_of("0123456789")==std::string::npos){const auto n=qs(port).toUInt();portOk=n>0&&n<=65535&&QString::number(n)==qs(port);}
    const bool local=v.local(),known=local?s=="local"&&!v.native_confirmed()&&scheme.empty()&&v.host().empty()&&port.empty():((s=="ok"&&v.native_confirmed())||(s=="local_parser_only"&&!v.native_confirmed()))&&(scheme=="http"||scheme=="https"||scheme=="ssh"||scheme=="git")&&urlWorkbenchHost(v.host())&&portOk;
    if(!known||v.tree_id()!=q.tree_id()||v.mode()!="url"||!v.output().empty()||v.column_width()!=0||v.column_major()||v.column_compact()||!v.column_input_blob_oid().empty()||!v.column_source_text().empty()){invalidateUrlWorkbench();urlWorkbenchState_->setText(tr("解析回应不一致；结果未知。"));updateUrlWorkbench();return;}
    urlWorkbenchPending_=false;urlWorkbenchResult_=v;
    // Do not retain any path component in the persistent page receipt.
    urlWorkbenchResult_->clear_path_hint();urlWorkbenchState_->setText(local?tr("本地来源，无主机或网络协议；未联网。"):v.native_confirmed()?tr("已通过本机原生主机解析；未联网。"):tr("严格本地语法解析，原生解析器不可用；未联网。"));renderUrlWorkbench();updateUrlWorkbench();
}
void MainWindow::renderUrlWorkbench(){
    if(!urlWorkbenchCurrent())return;const auto &v=*urlWorkbenchResult_;const QString none=tr("无 / 未提供");QStringList heads,values,notes;
    auto add=[&](const QString &field,const QString &value,const QString &note){heads.append(field);values.append(value);notes.append(note);};
    if(urlWorkbenchHostOnly_->isChecked())add(tr("主机名"),v.local()?none:qs(v.host()),tr("仅规范化主机可复制"));
    else{add(tr("来源"),v.local()?tr("本地路径"):tr("网络地址语法"),tr("未连接"));add(tr("协议"),v.local()?none:qs(v.scheme()),tr("仅本机语法"));add(tr("主机名"),v.local()?none:qs(v.host()),tr("仅规范化主机可复制"));add(tr("端口"),v.port().empty()?none:qs(v.port()),tr("未推断默认端口"));add(tr("路径"),tr("默认隐藏"),tr("不保留或复制路径"));add(tr("认证 / 查询"),v.credentials_hidden()?tr("已检测并隐藏"):tr("未报告敏感成分"),tr("不显示原输入"));add(tr("原生确认"),v.native_confirmed()?tr("主机已确认"):tr("无原生主机确认"),tr("不代表网络可达"));}
    urlWorkbenchRows_->setRowCount(heads.size());for(int i=0;i<heads.size();++i){const QStringList row{heads[i],values[i],notes[i]};for(int j=0;j<3;++j){auto *item=new QTableWidgetItem(row[j]);item->setToolTip(row[j]);urlWorkbenchRows_->setItem(i,j,item);}}urlWorkbenchHost_->setText(v.local()?QString{}:qs(v.host()));
}
