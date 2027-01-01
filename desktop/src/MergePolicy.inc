bool MainWindow::reuseReviewJob(const Job &job){
    return job.kind==Kind::ThreeWayFile&&job.request.has_three_way_file()&&job.request.three_way_file().include_reuse();
}
bool MainWindow::reuseReviewViewOwns(const Job &job) const{
    if(!reuseReviewJob(job)||!job.reuseReviewPresentation||!hasRepo_||!handshaken_||!core_.ready()||pending_||pages_->currentWidget()!=historyPage_)return false;
    const auto &scope=*job.reuseReviewPresentation;
    return scope.navigation==reuseReviewNavigation_&&scope.selectedHistory==detailOid_&&scope.repository==repo_.repo_id()&&scope.tree==repo_.tree_id()&&
        scope.head==repo_.head_oid()&&scope.root==repo_.root()&&scope.tree==job.request.three_way_file().tree_id()&&scope.query==job.request.three_way_file().SerializeAsString();
}
bool MainWindow::reuseReviewStatusOwns(const Job &job) const{
    return job.reuseReviewPresentation&&job.reuseReviewPresentation->statusEpoch==reuseReviewStatusEpoch_&&
        (status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…"));
}
bool MainWindow::reuseReviewCancelAckMayUpdateStatus(const gitdock::v1::Response &r) const{
    return active_&&reuseReviewJob(*active_)&&active_->reuseReviewPresentation&&cancelSent_&&!pending_&&r.has_cancel()&&r.cancel().accepted()&&
        r.request_id()==id_&&r.request_id()==active_->reuseReviewPresentation->cancelId&&
        r.generation()==generation_&&r.generation()==active_->reuseReviewPresentation->cancelGeneration&&r.generation()==active_->request.generation()+1&&
        r.cancel().target_request_id()==active_->request.request_id()&&reuseReviewViewOwns(*active_)&&reuseReviewStatusOwns(*active_);
}
void MainWindow::completeReuseReview(const Job &job,const gitdock::v1::Response &r,bool current){
    const auto &query=job.request.three_way_file();
    const bool bound=r.request_id()==job.request.request_id()&&r.generation()==job.request.generation();
    // Capture/validation of the old native frame remains part of its task
    // audit. A retired view never applies its candidate or generic failure.
    if(!current||!bound||!reuseReviewViewOwns(job)||!reuseReviewStatusOwns(job)){
        const bool exactTerminal=(r.has_failure()&&r.failure().code()>=gitdock::v1::INVALID_REQUEST&&r.failure().code()<=gitdock::v1::UNSUPPORTED&&!r.failure().message().empty())||
            (r.has_three_way_file()&&r.three_way_file().has_query()&&r.three_way_file().query().SerializeAsString()==query.SerializeAsString());
        if(!active_&&!pending_&&reuseReviewStatusOwns(job))setStatus(bound&&exactTerminal?tr("原冲突复用只读查询已退出；当前选择未应用旧候选。"):tr("原冲突复用查询响应未核验；未应用候选。"));
        return;
    }
    if(r.has_failure()){setStatus(qs(r.failure().message()));return;}
    if(!r.has_three_way_file()){offline(tr("当前冲突复用响应不一致；未应用候选。"));return;}
    showThreeWayFile(query,r.three_way_file());
}
void MainWindow::showThreeWayFile(const gitdock::v1::MergeConflictQuery &q,const gitdock::v1::ThreeWayFileResult &r){
    if(q.has_direction()&&!mergeDirectionCurrent(q.direction(),q.left_oid(),q.right_oid())){retireMergeDirection();return;}
    if(!r.has_query()||r.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||
        r.base_blob()!=q.expected_base_blob()||r.left_blob()!=q.expected_left_blob()||r.right_blob()!=q.expected_right_blob()||
        r.conflicts()>127||r.original_conflicts()>127||
        (q.preference()==gitdock::v1::CONFLICT_PREFERENCE_NONE?r.original_conflicts()!=r.conflicts():r.conflicts()!=0)||r.total_lines()>65536||r.lines_size()!=static_cast<int>(std::min(400u,r.total_lines()))||r.truncated()!=(r.total_lines()>400)){offline(tr("三方文件合并结果不一致"));return;}
    for(int i=0;i<r.lines_size();++i)if(r.lines(i).line()!=static_cast<uint32_t>(i+1)){offline(tr("三方结果行号不一致"));return;}
    if(r.has_reuse()!=q.include_reuse()){offline(tr("冲突复用响应与请求不一致"));return;}
    if(pages_->currentWidget()!=historyPage_)return;
    const auto gen=generation_;const auto reviewNavigation=reuseReviewNavigation_;const auto reviewHistory=detailOid_;
    QDialog d(this);d.resize(1100,650);d.setWindowTitle(tr("三方文件合并结果（只读）"));auto *l=column(&d);
    l->addWidget(label(tr("共同祖先：%1\n目标：%2\n来源：%3\n%4；仅生成临时文本，三个源文件和索引未改写。").arg(qs(q.base_oid()),qs(q.left_oid()),qs(q.right_oid()),r.conflicts()?tr("发现 %1 个冲突片段").arg(r.conflicts()):tr("文件内容模拟无冲突"))));
    if(q.preference()!=gitdock::v1::CONFLICT_PREFERENCE_NONE)l->addWidget(label(tr("原始三方模拟有 %1 个冲突；本结果仅对冲突片段偏向 %2，同时保留可无冲突合入部分，不是整个树策略或真实冲突已解决。").arg(r.original_conflicts()).arg(q.preference()==gitdock::v1::CONFLICT_PREFERENCE_TARGET?tr("目标左侧"):tr("来源右侧"))));
    QStringList values;for(const auto &line:r.lines())values<<qs(line.text());if(r.truncated())values<<tr("[仅显示前400行，剩余内容未展示]");
    auto *text=new QTextEdit(&d);text->setReadOnly(true);text->setPlainText(values.join('\n'));l->addWidget(text,1);
    if(r.has_reuse()){
        auto *path=label(tr("所选冲突路径：%1").arg(visiblePath(QString::fromUtf8(QByteArray::fromStdString(q.path_key())))));path->setObjectName("reuseReviewSelectedPath");path->setTextFormat(Qt::PlainText);path->setWordWrap(true);l->addWidget(path);
        const auto &v=r.reuse();const bool matched=v.status()=="matched";const auto len=repo_.object_format()=="sha256"?64u:40u;
        const bool known=v.status()=="matched"||v.status()=="metadata_only"||v.status()=="not_found"||v.status()=="ambiguous"||v.status()=="no_conflict";
        if(!known||((matched||v.status()=="metadata_only")?(v.cache_id().size()!=len||v.cache_id().find_first_not_of("0123456789abcdef")!=std::string::npos):!v.cache_id().empty())||(!matched&&(v.lines_size()||v.total_lines()||v.truncated()))){offline(tr("历史复用候选不一致"));return;}

        if(matched){if(v.total_lines()>131072||v.lines_size()!=static_cast<int>(std::min(400u,v.total_lines()))||v.truncated()!=(v.total_lines()>400)){offline(tr("历史复用候选范围不一致"));return;}
            QStringList historical;for(int i=0;i<v.lines_size();++i){if(v.lines(i).line()!=static_cast<uint32_t>(i+1)){offline(tr("历史复用候选行号不一致"));return;}historical<<qs(v.lines(i).text());}
            l->addWidget(label(tr("匹配到唯一历史复用记录 %1（只按标准化完整前像逐字节匹配；不能自动视为已解决）").arg(qs(v.cache_id()))));
            if(v.truncated())historical<<tr("[仅显示前400行]");auto *candidate=new QTextEdit(&d);candidate->setReadOnly(true);candidate->setPlainText(historical.join('\n'));l->addWidget(candidate,1);
        }else l->addWidget(label(v.status()=="ambiguous"?tr("存在多个完全匹配的复用记录，需要人工选择；未建议应用。"):v.status()=="metadata_only"?tr("匹配记录不可显示文本；不自动应用。"):v.status()=="no_conflict"?tr("当前文件模拟无冲突，不需要复用。"):tr("未发现精确匹配的默认历史冲突记录；请手动处理。")));
    }
    if(q.has_direction()){auto *direction=label(tr("当前目标引用：%1\n所选来源引用：%2").arg(qs(q.direction().target_ref()),qs(q.direction().source_ref())));direction->setObjectName("mergeBoundDirection");direction->setTextFormat(Qt::PlainText);l->addWidget(direction);guardMergeDirectionModal(d,q.direction(),q.left_oid(),q.right_oid());}
    if(q.include_reuse())setStatus(tr("已读取所选冲突复用候选；未应用候选或标记已解决。"));
    auto *b=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *back=b->addButton(tr("返回三方源文件"),QDialogButtonBox::ActionRole);connect(back,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(b);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||q.tree_id()!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(q.has_direction()&&!mergeDirectionCurrent(q.direction(),q.left_oid(),q.right_oid())){retireMergeDirection();return;}
    if(q.include_reuse()&&(reviewNavigation!=reuseReviewNavigation_||reviewHistory!=detailOid_||pending_))return;
    gitdock::v1::Request request;*request.mutable_merge_conflict()=q;request.mutable_merge_conflict()->clear_expected_base_blob();request.mutable_merge_conflict()->clear_expected_left_blob();request.mutable_merge_conflict()->clear_expected_right_blob();request.mutable_merge_conflict()->set_include_reuse(false);request.mutable_merge_conflict()->set_preference(gitdock::v1::CONFLICT_PREFERENCE_NONE);queue({Kind::MergeConflict,std::move(request)});
}
void MainWindow::showMergeMessageFailure(const QString &message,const std::optional<QString> &candidate){
    const auto gen=generation_;const auto tree=repo_.tree_id();QDialog d(this);d.resize(820,500);d.setWindowTitle(tr("合并说明来源需重新选择"));auto *l=column(&d);
    auto *why=label(message+tr("\n未更新专用说明草稿，不执行合并或提交；请重新打开仓库并选择来源。"));why->setTextFormat(Qt::PlainText);why->setObjectName("mergeMessageSourceFailure");l->addWidget(why);
    if(!mergeMessageDraft_.isEmpty()){l->addWidget(label(tr("原有手工说明（已保留）")));auto *old=new QTextEdit;old->setObjectName("mergeMessageRetainedDraft");old->setReadOnly(true);old->setPlainText(mergeMessageDraft_);l->addWidget(old,1);}
    if(candidate){l->addWidget(label(tr("本次未应用的文字（可复制）")));auto *draft=new QTextEdit;draft->setObjectName("mergeMessageUnappliedDraft");draft->setReadOnly(true);draft->setPlainText(*candidate);l->addWidget(draft,1);}
    auto *reload=button(tr("重新打开仓库（然后重选来源）"));reload->setObjectName("mergeMessageReopen");l->addWidget(reload);connect(reload,&QPushButton::clicked,&d,&QDialog::accept);
    auto *close=button(tr("关闭，保留原说明"));close->setObjectName("mergeMessageFailureClose");l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()==QDialog::Accepted&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==tree&&pages_->currentWidget()==historyPage_&&!authorizedPath_.isEmpty())openTrusted(authorizedPath_);
}
void MainWindow::showMergeMessage(const gitdock::v1::MergeMessageQuery &q,const gitdock::v1::MergeMessageDraft &r,const std::optional<QString> &candidate){
    if(!r.has_query()||r.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||r.sources_size()<1||r.sources_size()>30||r.text().size()>4096||
        !r.source_rechecked()||r.source_binding().size()!=32||candidate.has_value()!=!q.expected_source_binding().empty()||
        (candidate&&q.expected_source_binding()!=r.source_binding())){offline(tr("合并说明来源不一致"));return;}
    auto len=repo_.object_format()=="sha256"?64u:40u;QSet<QString> seen;
    auto oid=[len](const std::string &v){return v.size()==len&&v.find_first_not_of("0123456789abcdef")==std::string::npos&&v.find_first_not_of('0')!=std::string::npos;};
    if(!oid(q.left_oid())||!oid(q.right_oid())||!oid(q.base_oid())||q.left_oid()==q.right_oid()){offline(tr("合并说明固定范围不一致"));return;}
    std::string expected="Merge "+q.right_oid().substr(0,12)+" into "+q.left_oid().substr(0,12)+"\n\n";
    for(const auto &source:r.sources()){if(!oid(source.oid())||seen.contains(qs(source.oid()))){offline(tr("合并说明来源对象不一致"));return;}seen.insert(qs(source.oid()));expected+="- "+source.subject()+" ("+source.oid().substr(0,12)+")\n";}
    auto aliases=[&](const std::string &id,const auto &actual){QStringList opened,observed;for(const auto &b:repo_.branches())if(b.oid()==id)opened<<qs(b.name());for(const auto &n:actual)observed<<qs(n);opened.removeDuplicates();opened.sort();observed.sort();return !opened.empty()&&opened==observed;};
    if(expected!=r.text()||!aliases(q.left_oid(),r.target_refs())||!aliases(q.right_oid(),r.source_refs())){offline(tr("合并说明来源或文本不一致"));return;}
    if(pages_->currentWidget()!=historyPage_)return;
    if(candidate){
        if(utf8(*candidate).size()>4096){setStatus(tr("说明超过4096字节，未覆盖原草稿。"));return;}
        mergeMessageTree_=qs(q.tree_id());mergeMessageLeft_=qs(q.left_oid());mergeMessageRight_=qs(q.right_oid());mergeMessageDraft_=*candidate;
        setStatus(tr("来源已重新核验，已更新专用合并说明草稿；未修改当前提交草稿，未执行合并或提交。"));return;
    }
    const auto gen=generation_;QDialog d(this);d.resize(1000,620);d.setWindowTitle(tr("合并说明草稿"));auto *l=column(&d);
    QStringList targets,sources;for(const auto &n:r.target_refs())targets<<qs(n);for(const auto &n:r.source_refs())sources<<qs(n);
    auto *scope=label(tr("目标：%1\n来源：%2\n已核对本机原始引用记录及固定源提交；按使用时重新核验来源，仅更新会话草稿。").arg(targets.join(", ")+" / "+qs(q.left_oid()),sources.join(", ")+" / "+qs(q.right_oid())));scope->setObjectName("mergeMessageSourceScope");scope->setTextFormat(Qt::PlainText);l->addWidget(scope);
    auto *edit=new QTextEdit(&d);edit->setObjectName("mergeMessageEditor");edit->setPlainText(mergeMessageTree_==qs(q.tree_id())&&mergeMessageLeft_==qs(q.left_oid())&&mergeMessageRight_==qs(q.right_oid())?mergeMessageDraft_:qs(r.text()));l->addWidget(edit,1);
    if(!mergeMessageDraft_.isEmpty())l->addWidget(label(tr("已有手写说明；只有来源再次核验成功才覆盖当前编辑器草稿。取消保持原文。")));
    auto *b=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *use=b->addButton(tr("使用合并说明"),QDialogButtonBox::AcceptRole);use->setObjectName("mergeMessageUse");connect(use,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(b);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||q.tree_id()!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    const auto draft=edit->toPlainText();if(utf8(draft).size()>4096){setStatus(tr("说明超过4096字节，未覆盖原草稿。"));return;}
    gitdock::v1::Request req;auto *next=req.mutable_merge_message();*next=q;next->set_expected_source_binding(r.source_binding());
    Job job{Kind::MergeMessage,std::move(req)};job.mergeMessageCandidate=draft;queue(std::move(job));
}

std::optional<gitdock::v1::PreviewObjectScope> MainWindow::externalDiffScope() const {
    if(!hasRepo_||previewStaged_||pages_->currentWidget()!=previewPage_||previewPath_.isEmpty()||detailOid_.isEmpty())return {};
    gitdock::v1::PreviewObjectScope scope;
    if(previewSnapshot_.size()==64)scope.set_snapshot_id(previewSnapshot_);
    else if(previewMetadataScope_&&previewMetadataScope_->snapshot_id().size()==64&&
            previewMetadataScope_->path_key()==previewPath_.toStdString()&&
            previewMetadataScope_->base_oid()==utf8(baseOid_)&&previewMetadataScope_->target_oid()==utf8(detailOid_))
        scope.set_snapshot_id(previewMetadataScope_->snapshot_id());
    else return {};
    scope.set_base_oid(utf8(baseOid_));scope.set_target_oid(utf8(detailOid_));scope.set_path_key(previewPath_.toStdString());
    return scope;
}
void MainWindow::queryExternalDiffConfig(){
    if(active_)return;auto scope=externalDiffScope();if(!scope)return;
    gitdock::v1::Request request;request.mutable_local_config()->set_tree_id(repo_.tree_id());
    Job job{Kind::ExternalDiffConfig,std::move(request)};job.externalDiffScope=std::move(scope);queue(std::move(job));
}
void MainWindow::showExternalDiffConfig(const gitdock::v1::LocalConfigOverview &config,const gitdock::v1::PreviewObjectScope &scope){
    const auto current=externalDiffScope();
    if(active_||!current||current->SerializeAsString()!=scope.SerializeAsString()||config.tree_id()!=repo_.tree_id())return;
    const auto &tool=config.direct_known_diff_tool();
    if(!tool.empty()&&(config.direct_diff_tool_count()!=1||(tool!="meld"&&tool!="kdiff3"&&tool!="bcompare"))){
        offline(tr("外部差异工具的直接配置观察不一致。"));return;
    }
    showExternalToolPolicy(false,tr("基准：%1\n目标：%2\n所选路径：%3").arg(baseOid_.isEmpty()?tr("空树"):baseOid_,detailOid_,visiblePath(QString::fromUtf8(previewPath_))),&config);
}
void MainWindow::showExternalToolPolicy(bool merge,const QString &context,const gitdock::v1::LocalConfigOverview *config,const std::optional<TaskAudit::Record> &mergeRecord){
    QDialog d(this);d.resize(900,500);d.setObjectName(merge?"externalMergePolicyDialog":"externalDiffPolicyDialog");d.setWindowTitle(merge?tr("外部合并工具"):tr("外部差异工具"));auto *l=column(&d);
    auto *scope=label(context);scope->setTextFormat(Qt::PlainText);scope->setObjectName("externalToolExactScope");l->addWidget(scope);
    const auto generation=generation_;const auto tree=repo_.tree_id();const auto preview=merge?std::optional<gitdock::v1::PreviewObjectScope>{}:externalDiffScope();
    auto *t=new QTableWidget(3,2,&d);t->setObjectName("externalToolRows");t->setHorizontalHeaderLabels({tr("工具"),tr("PATH 可执行文件观察")});t->setEditTriggers(QAbstractItemView::NoEditTriggers);t->horizontalHeader()->setStretchLastSection(true);const QStringList candidates={"meld","kdiff3","bcompare"};
    const auto configured=config?qs(config->direct_known_diff_tool()):QString();
    bool configuredFound=false;
    for(int i=0;i<candidates.size();++i){
        const bool found=!QStandardPaths::findExecutable(candidates[i]).isEmpty();
        if(candidates[i]==configured)configuredFound=found;
        t->setItem(i,0,new QTableWidgetItem(candidates[i]));t->setItem(i,1,new QTableWidgetItem(found?tr("可发现；未启动"):tr("未发现")));
        if(candidates[i]==configured)t->selectRow(i);
    }
    l->addWidget(t,1);
    QString direct;
    if(config){
        if(config->direct_diff_tool_count()==0)direct=tr("本仓库未直接配置 diff.tool；有效工具未知。");
        else if(configured.isEmpty())direct=tr("直接 diff.tool 不是唯一已知工具；不显示任意配置值，有效工具未知。");
        else if(config->include_count()||config->worktree_config_count()||config->direct_diff_tool_override_present()){
            direct=tr("直接 diff.tool：%1；存在包含、工作树配置或自定义命令／路径，实际工具未知，不解析或启动。").arg(configured);
        }else{
            direct=tr("直接 diff.tool：%1；%2。用户和系统配置未读取，不推断有效工具。").arg(configured,configuredFound?tr("应用 PATH 可发现，未启动"):tr("应用 PATH 未发现，请使用内置差异"));
        }
    }else direct=tr("未查询外部工具有效配置；仅观察固定 PATH 名称。");
    auto *observed=label(direct,"info");observed->setTextFormat(Qt::PlainText);observed->setObjectName("externalToolConfiguredObservation");l->addWidget(observed);
    l->addWidget(label(tr("尚未独立授权外部程序，也没有经过验证的沙箱输入/输出闭环。不会启动程序、修改文件或仅凭进程退出标记冲突已解决。返回可继续使用内置只读预览。")));
    auto *b=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *open=b->addButton(tr("启动外部工具（未授权）"),QDialogButtonBox::ActionRole);open->setObjectName("externalToolExecuteBlocked");open->setEnabled(false);
    if(merge){
        // GD186 diagnostic reads only an already observed upper request.
        // Keep the same exact selected task and repository, never the
        // general log dialog's business/replay or retention controls.
        auto selected=[this,&mergeRecord,tree,generation]()->std::optional<TaskAudit::Record>{
            if(!mergeRecord||!hasRepo_||active_||pending_||!core_.ready()||generation_!=generation||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return {};
            const auto &old=*mergeRecord;auto &audit=core_.taskAudit();
            if(!old.request||old.generation!=generation||old.action!=gitdock::v1::Request::kMergeConflict||old.id.isEmpty()||!audit.fetchScopeMatches(tree)||old.repository!=audit.currentRepository()||old.tree!=audit.currentTree())return {};
            std::optional<TaskAudit::Record> found;int matches=0;
            for(const auto &r:audit.records())if(r.id==old.id&&r.request==old.request&&r.generation==old.generation&&r.action==old.action&&r.repository==old.repository&&r.tree==old.tree&&r.started==old.started&&r.finished==old.finished&&r.state==TaskAudit::Completed&&r.error==old.error){++matches;found=r;}
            return matches==1?found:std::nullopt;
        };
        auto *log=b->addButton(tr("操作日志（所关联只读查询）"),QDialogButtonBox::ActionRole);log->setObjectName("externalMergeSelectedLog");log->setEnabled(selected().has_value());
        auto *logStatus=label(log->isEnabled()?tr("此处关联的是原三方文件只读查询记录，不是已启动的合并工具任务。"):tr("没有当前可核验的关联记录；未构造业务任务。"));logStatus->setObjectName("externalMergeLogStatus");l->addWidget(logStatus);
        auto retire=[selected,log,logStatus]{if(log->isEnabled()&&!selected()){log->setEnabled(false);logStatus->setText(tr("原查询范围或记录已失效；不打开其他任务。"));}};
        // Retire visible authority on a scope/record change while the
        // diagnostic is open; this timer only reads local in-memory state.
        auto *watch=new QTimer(&d);watch->setInterval(100);connect(watch,&QTimer::timeout,&d,retire);watch->start();
        connect(log,&QPushButton::clicked,&d,[this,&d,selected,log,retire]{
            const auto exact=selected();
            if(!exact){retire();return;}
            core_.taskAudit().showDialog(&d,{}, {},&*exact,[selected]{return selected().has_value();});
            retire();
        });
    }
    auto *fallback=b->addButton(tr("返回内置预览"),QDialogButtonBox::AcceptRole);fallback->setObjectName("externalToolBuiltinFallback");
    b->button(QDialogButtonBox::Cancel)->setObjectName("externalToolCancel");b->button(QDialogButtonBox::Cancel)->setDefault(true);
    connect(b,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(b);
    const auto result=d.exec();
    // The authorized built-in preview was never replaced or rebuilt. Return
    // to its exact selected model; no stale scope is revived on page change.
    if(!merge&&preview&&hasRepo_&&!active_&&repo_.tree_id()==tree&&generation_==generation){
        const auto current=externalDiffScope();
        if(current&&current->SerializeAsString()==preview->SerializeAsString())
            setStatus(result==QDialog::Accepted?tr("已返回相同版本与路径的内置差异，未启动外部工具。"):tr("已取消外部工具确认，原差异选区保留，未启动外部工具。"));
    }
}
