// GD163: direct repository web configuration, no browser or service action.
// Only the explicitly selected pre-existing GD162 loopback preflight route
// is reachable from this page. No configuration writer or URL launcher.
namespace {
// Keep the configuration/observation pane large enough on supported
// compact windows without changing the shared shell or user drag at a
// fixed viewport. The pane's own scrolling remains available.
class WebWorkbenchSplitGeometry final : public QObject {
    QPointer<QSplitter> split_;int lastWidth_=0;bool queued_=false;
    void schedule(){if(queued_)return;queued_=true;QTimer::singleShot(0,this,[this]{
        queued_=false;if(!split_||!split_->isVisible())return;
        const int width=split_->width()-split_->handleWidth();if(width<420||width==lastWidth_)return;
        lastWidth_=width;const int left=width>=1100?width*55/100:std::clamp(width*40/100,180,width-240);
        split_->setSizes({left,width-left});
    });}
public:
    explicit WebWorkbenchSplitGeometry(QSplitter *split):QObject(split),split_(split){split->installEventFilter(this);schedule();}
private:
    bool eventFilter(QObject *watched,QEvent *event)override{if(event->type()==QEvent::Resize||event->type()==QEvent::Show)schedule();return QObject::eventFilter(watched,event);}
};
bool safeWebWorkbenchAddress(const gitdock::v1::MigrationTool &v){
    const auto raw=qs(v.web_address()),scheme=qs(v.web_scheme()),host=qs(v.web_host()),port=qs(v.web_port());
    if(!v.web_config_observed()||v.web_address_state()!="configured"||raw.isEmpty()||raw.size()>512||
       (scheme!="http"&&scheme!="https")||host.isEmpty()||host.size()>253||
       !QRegularExpression("^(?:[a-z0-9.-]+|[0-9a-f:]+)$").match(host).hasMatch())return false;
    bool ok=false;const int n=port.toInt(&ok);if(!port.isEmpty()&&(!ok||n<1||n>65535||port!=QString::number(n)))return false;
    const auto authority=(host.contains(':')?"["+host+"]":host)+(port.isEmpty()?QString{}:":"+port);
    const auto prefix=scheme+"://"+authority;if(!raw.startsWith(prefix))return false;
    const auto path=raw.mid(prefix.size());if((!path.isEmpty()&&!path.startsWith('/'))||path.contains("//")||!QRegularExpression("^[a-zA-Z0-9/_.-]*$").match(path).hasMatch())return false;
    for(const auto &part:path.split('/'))if(part=="."||part==".."||part.size()>96)return false;
    const QUrl url(raw,QUrl::StrictMode);
    // These are display-only normalized literal components from native direct
    // config, not an independent URL inference or service availability test.
    return url.isValid()&&url.scheme()==scheme&&url.host()==host&&url.port(-1)==(port.isEmpty()?-1:n)&&url.userInfo().isEmpty()&&!url.hasQuery()&&!url.hasFragment();
}
}
void MainWindow::buildWebWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("仓库网页视图"),QStringLiteral("gitweb · GD-163"));webWorkbench_=f.page;f.page->setObjectName("webWorkbench");
    f.outer->setContentsMargins(14,10,14,10);f.outer->setSpacing(6);f.conditions->setSpacing(6);f.results->setSpacing(6);
    if(f.split)new WebWorkbenchSplitGeometry(f.split);
    f.conditions->addWidget(label(tr("页面资源（组件说明）"),"section"));
    webWorkbenchResources_=new QTableWidget(3,3);webWorkbenchResources_->setObjectName("webWorkbenchResources");webWorkbenchResources_->setEditTriggers(QAbstractItemView::NoEditTriggers);webWorkbenchResources_->setSelectionMode(QAbstractItemView::NoSelection);
    webWorkbenchResources_->setHorizontalHeaderLabels({tr("区域"),tr("用途"),tr("实际状态")});reviewPathTable(webWorkbenchResources_);
    webWorkbenchResources_->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);webWorkbenchResources_->setWordWrap(true);f.conditions->addWidget(webWorkbenchResources_,1);
    const QStringList names={tr("项目摘要"),tr("短日志"),tr("目录树")};const QStringList uses={tr("仓库说明"),tr("最近的提交"),tr("指定版本")};
    for(int i=0;i<3;++i){webWorkbenchResources_->setItem(i,0,new QTableWidgetItem(names[i]));webWorkbenchResources_->setItem(i,1,new QTableWidgetItem(uses[i]));webWorkbenchResources_->setItem(i,2,new QTableWidgetItem(tr("未访问；未知")));}
    auto *description=label(tr("Gitweb 是独立网页前端。这些资源只说明组件关系，没有读取实际页面，也不声称可浏览。"),"info");description->setTextFormat(Qt::PlainText);description->setWordWrap(true);f.conditions->addWidget(description);
    f.results->addWidget(label(tr("调用信息 / 检查结论"),"section"));
    f.results->addWidget(label(tr("当前项目 / 打开时 HEAD")));
    webWorkbenchProject_=new QPlainTextEdit;webWorkbenchProject_->setObjectName("webWorkbenchProject");webWorkbenchProject_->setReadOnly(true);webWorkbenchProject_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);webWorkbenchProject_->setFixedHeight(webWorkbenchProject_->fontMetrics().lineSpacing()*3+18);f.results->addWidget(webWorkbenchProject_);
    f.results->addWidget(label(tr("直接配置的浏览入口（不访问）")));
    webWorkbenchAddress_=new QPlainTextEdit;webWorkbenchAddress_->setObjectName("webWorkbenchAddress");webWorkbenchAddress_->setReadOnly(true);webWorkbenchAddress_->setAccessibleName(tr("已观察的安全直接浏览地址"));webWorkbenchAddress_->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);
    webWorkbenchAddress_->setPlaceholderText(tr("没有可显示的已核验地址"));webWorkbenchAddress_->setFixedHeight(webWorkbenchAddress_->fontMetrics().lineSpacing()*2+16);f.results->addWidget(webWorkbenchAddress_);
    auto output=[&](const char *name){auto *v=label({});v->setObjectName(name);v->setTextFormat(Qt::PlainText);v->setWordWrap(true);v->setTextInteractionFlags(Qt::TextSelectableByMouse);f.results->addWidget(v);return v;};
    webWorkbenchStatus_=output("webWorkbenchStatus");f.results->removeWidget(webWorkbenchStatus_);f.results->insertWidget(1,webWorkbenchStatus_);webWorkbenchHost_=output("webWorkbenchHost");webWorkbenchCapability_=output("webWorkbenchCapability");webWorkbenchBoundary_=output("webWorkbenchBoundary");
    f.results->addStretch();
    webWorkbenchRefresh_=button(tr("重新核对直接配置"));webWorkbenchRefresh_->setObjectName("webWorkbenchRefresh");f.resultActions->addStretch();f.resultActions->addWidget(webWorkbenchRefresh_);
    auto *relation=commandPreviewLabel(tr("Gitweb · 仅本仓库直接 gitdock.webViewUrl"),"webWorkbenchRelation");relation->setTextFormat(Qt::PlainText);relation->setTextInteractionFlags(Qt::TextSelectableByMouse);auto *relationPane=commandPreviewPane(relation,"webWorkbenchRelationPane");relationPane->setMaximumHeight(relation->fontMetrics().lineSpacing()*2+20);f.actions->addWidget(relationPane,1);
    webWorkbenchClose_=button(tr("返回历史"));webWorkbenchClose_->setObjectName("webWorkbenchClose");f.actions->addWidget(webWorkbenchClose_);
    webWorkbenchLog_=button(tr("操作日志"));webWorkbenchLog_->setObjectName("webWorkbenchLog");f.actions->addWidget(webWorkbenchLog_);
    webWorkbenchPreview_=button(tr("设置本地预览"),true);webWorkbenchPreview_->setObjectName("webWorkbenchPreview");f.actions->addWidget(webWorkbenchPreview_);
    pages_->addWidget(f.page);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,webWorkbenchNav_,pages_,f.page);
    connect(webWorkbenchRefresh_,&QPushButton::clicked,this,&MainWindow::submitWebWorkbench);
    connect(webWorkbenchClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(webWorkbenchPreview_,&QPushButton::clicked,this,[this]{
        if(!webWorkbenchCurrent())return;
        // Existing GD162 modal explicitly binds the same current repository,
        // generation and current page. It performs no query until its own
        // selected port is separately approved; cancel returns here.
        prepareMigrationWeb();updateWebWorkbench();
    });
    connect(webWorkbenchLog_,&QPushButton::clicked,this,[this]{
        const auto record=webWorkbenchAuditRecord();if(!record)return;
        const auto selected=*record;const auto request=webWorkbenchRequest_;
        core_.taskAudit().showDialog(this,{}, {},&selected,[this,selected,request]{
            const auto current=webWorkbenchAuditRecord();
            return current&&webWorkbenchRequest_==request&&current->id==selected.id&&current->request==selected.request&&current->generation==selected.generation;
        });updateWebWorkbench();
    });
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=webWorkbench_)clearWebWorkbench();updateWebWorkbench();});
    updateWebWorkbench();
}
void MainWindow::clearWebWorkbench(){
    if(!webWorkbench_)return;
    webWorkbenchTree_.clear();webWorkbenchRoot_.clear();webWorkbenchHead_.clear();webWorkbenchAuditId_.clear();webWorkbenchRequest_=0;webWorkbenchGeneration_=0;webWorkbenchPending_=false;webWorkbenchObservation_.reset();
    webWorkbenchProject_->clear();webWorkbenchProject_->setAccessibleDescription({});webWorkbenchAddress_->clear();webWorkbenchStatus_->setText(tr("尚未核对直接配置。"));webWorkbenchHost_->clear();webWorkbenchCapability_->clear();webWorkbenchBoundary_->clear();
}
void MainWindow::openWebWorkbench(){
    if(!hasRepo_||!core_.ready()||active_||pending_||pages_->currentWidget()==webWorkbench_)return;
    leavePreview();clearWebWorkbench();webWorkbenchTree_=repo_.tree_id();webWorkbenchRoot_=repo_.root();webWorkbenchHead_=repo_.head_oid();webWorkbenchGeneration_=generation_;
    webWorkbenchProject_->setPlainText(visiblePath(normalizedMaintenancePath(qs(webWorkbenchRoot_)))+"\n"+qs(webWorkbenchHead_));
    webWorkbenchProject_->setAccessibleDescription(qs(webWorkbenchRoot_));
    pages_->setCurrentWidget(webWorkbench_);submitWebWorkbench();
}
bool MainWindow::webWorkbenchCurrent() const{
    return webWorkbench_&&pages_->currentWidget()==webWorkbench_&&hasRepo_&&core_.ready()&&!active_&&!pending_&&!webWorkbenchPending_&&
        !webWorkbenchTree_.empty()&&webWorkbenchTree_==repo_.tree_id()&&webWorkbenchRoot_==repo_.root()&&webWorkbenchHead_==repo_.head_oid()&&webWorkbenchGeneration_==generation_&&webWorkbenchRequest_!=0&&
        webWorkbenchObservation_&&webWorkbenchObservation_->tree_id()==webWorkbenchTree_&&webWorkbenchObservation_->kind()==gitdock::v1::MIGRATION_TOOL_KIND_GITWEB;
}
std::optional<TaskAudit::Record> MainWindow::webWorkbenchAuditRecord(){
    if(!webWorkbenchCurrent()||webWorkbenchAuditId_.isEmpty())return {};
    const auto &audit=core_.taskAudit();if(!audit.fetchScopeMatches(webWorkbenchTree_))return {};
    for(const auto &record:audit.records())if(record.id==webWorkbenchAuditId_&&record.request==webWorkbenchRequest_&&record.generation==webWorkbenchGeneration_&&record.repository==audit.currentRepository()&&record.tree==audit.currentTree()&&record.action==int(gitdock::v1::Request::kMigrationTool)&&record.state==TaskAudit::Completed)return record;
    return {};
}
void MainWindow::updateWebWorkbench(){
    if(!webWorkbench_)return;
    webWorkbenchNav_->setEnabled(hasRepo_&&core_.ready()&&!active_&&!pending_);
    if(pages_->currentWidget()!=webWorkbench_)return;
    const bool project=hasRepo_&&core_.ready()&&!webWorkbenchTree_.empty()&&webWorkbenchTree_==repo_.tree_id()&&webWorkbenchRoot_==repo_.root()&&webWorkbenchHead_==repo_.head_oid();
    // The actual toolbar Stop advances the generation. Keep only the
    // opened project context for this same explicitly canceled read; its
    // observation and audit identity are already cleared, and the retired
    // reply still fails the original request generation check. Unrelated
    // pending requests or a changed project continue to invalidate the page.
    if(project&&active_&&active_->webWorkbench&&webWorkbenchPending_&&!pending_&&cancelSent_&&
       active_->request.generation()==webWorkbenchGeneration_&&generation_!=webWorkbenchGeneration_){
        webWorkbenchGeneration_=generation_;webWorkbenchObservation_.reset();webWorkbenchRequest_=0;webWorkbenchAuditId_.clear();
        webWorkbenchAddress_->clear();webWorkbenchHost_->clear();webWorkbenchCapability_->clear();webWorkbenchBoundary_->clear();webWorkbenchStatus_->setText(tr("已请求取消旧诊断；等待结束，需重新核对。"));
    }
    const bool scope=project&&generation_==webWorkbenchGeneration_;
    if(!scope){clearWebWorkbench();webWorkbenchStatus_->setText(tr("仓库或查询范围变化；请返回后重新打开。"));}
    webWorkbenchRefresh_->setEnabled(scope&&!active_&&!pending_&&!webWorkbenchPending_);
    webWorkbenchPreview_->setEnabled(webWorkbenchCurrent());
    webWorkbenchLog_->setEnabled(webWorkbenchAuditRecord().has_value());
}
void MainWindow::submitWebWorkbench(){
    updateWebWorkbench();if(!webWorkbenchRefresh_->isEnabled())return;
    webWorkbenchObservation_.reset();webWorkbenchAuditId_.clear();webWorkbenchRequest_=0;webWorkbenchPending_=true;
    webWorkbenchAddress_->clear();webWorkbenchHost_->clear();webWorkbenchCapability_->clear();webWorkbenchBoundary_->clear();webWorkbenchStatus_->setText(tr("正在核对当前仓库直接配置…"));
    gitdock::v1::Request request;auto *q=request.mutable_migration_tool();q->set_tree_id(webWorkbenchTree_);q->set_kind(gitdock::v1::MIGRATION_TOOL_KIND_GITWEB);
        // Snapshot the bounded log identity set before dispatch. Never pick a
    // retained older session's coincidentally equal numeric request ID.
    QSet<QString> previous;for(const auto &record:core_.taskAudit().records())previous.insert(record.id);
    webWorkbenchGeneration_=generation_+1;Job job{Kind::MigrationTool,std::move(request)};job.webWorkbench=true;queue(std::move(job));
    if(!active_||!active_->webWorkbench||active_->request.generation()!=webWorkbenchGeneration_||pages_->currentWidget()!=webWorkbench_)return;
    const auto &audit=core_.taskAudit();QString newId;
    for(const auto &record:audit.records())if(!previous.contains(record.id)&&record.request==active_->request.request_id()&&record.generation==webWorkbenchGeneration_&&record.tree==audit.currentTree()&&record.repository==audit.currentRepository()&&record.action==int(gitdock::v1::Request::kMigrationTool)&&record.state==TaskAudit::Submitted){
        if(!newId.isEmpty()){newId.clear();break;}newId=record.id;
    }
    webWorkbenchAuditId_=newId;
}
void MainWindow::completeWebWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(pages_->currentWidget()!=webWorkbench_){
        if(!active_&&!pending_&&job.request.generation()==generation_&&(status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…")))setStatus(tr("原网页入口诊断已结束，旧结果未应用。"));
        return;
    }
    if(!webWorkbenchPending_)return;webWorkbenchPending_=false;
    auto terminal=[this](const QString &message){webWorkbenchStatus_->setText(message);if(!active_&&!pending_)setStatus(message);};
    if(!current||!hasRepo_||repo_.tree_id()!=webWorkbenchTree_||repo_.root()!=webWorkbenchRoot_||repo_.head_oid()!=webWorkbenchHead_||job.request.generation()!=webWorkbenchGeneration_||generation_!=webWorkbenchGeneration_||
       !job.request.has_migration_tool()||job.request.migration_tool().tree_id()!=webWorkbenchTree_||job.request.migration_tool().kind()!=gitdock::v1::MIGRATION_TOOL_KIND_GITWEB){terminal(tr("旧诊断已失效；未显示地址。"));return;}
    if(r.has_failure()){terminal(tr("直接配置诊断未完成；状态未知（%1），未显示地址。").arg(int(r.failure().code())));return;}
    if(!r.has_migration_tool()){terminal(tr("诊断回应类型不匹配；未显示地址。"));return;}
    const auto &v=r.migration_tool();const auto state=v.web_address_state();
    const bool configured=state=="configured"&&safeWebWorkbenchAddress(v);
    const bool empty=v.web_address().empty()&&v.web_scheme().empty()&&v.web_host().empty()&&v.web_port().empty();
    const bool other=empty&&((v.web_config_observed()&&(state=="not_configured"||state=="hidden_or_invalid"||state=="ambiguous"))||(!v.web_config_observed()&&state=="unknown"&&v.web_include_count()==0));
    if(v.tree_id()!=webWorkbenchTree_||v.kind()!=gitdock::v1::MIGRATION_TOOL_KIND_GITWEB||v.command()!="gitweb"||v.history_collected()||v.cvs_config_observed()||v.cvs_ref_mapping_observed()||v.cvs_local_modules_size()||v.cvs_include_count()||(!configured&&!other)){terminal(tr("直接配置回应未通过核对；状态未知，未显示地址。"));return;}
    webWorkbenchObservation_=v;webWorkbenchRequest_=r.request_id();
    if(configured){webWorkbenchAddress_->setPlainText(qs(v.web_address()));webWorkbenchHost_->setText(tr("协议：%1；主机：%2；显式端口：%3").arg(qs(v.web_scheme()),qs(v.web_host()),v.web_port().empty()?tr("未指定"):qs(v.web_port())));}
    else webWorkbenchHost_->setText(tr("协议、主机和端口：未知。"));
    webWorkbenchCapability_->setText(tr("gitweb 命令：%1；本机程序可见性：%2。仅能力观察，未启动。").arg(v.command_present()?tr("已检测"):tr("未检测"),v.path_executable_visible()?tr("可见"):tr("未检测")));
    webWorkbenchBoundary_->setText(v.web_config_observed()?tr("外部配置引用 %1 条未展开。不是克隆地址或有效服务器配置；未访问网页，不启动服务。").arg(v.web_include_count()):tr("未核验直接配置；有效服务器地址及页面资源未知。不会打开浏览器或启动服务。"));
    terminal(configured?tr("已观察本仓库直接配置的浏览地址；只核对语法，未访问。"):state=="not_configured"?tr("本仓库直接配置未配置可用入口；不猜测公网地址。"):state=="ambiguous"?tr("直接浏览地址重复；不选择或披露任一地址。"):state=="hidden_or_invalid"?tr("直接浏览地址格式不支持或包含敏感成分，未披露。"):tr("直接浏览地址无法核验；状态未知，不推断未配置。"));
}
