void MainWindow::showThreeWayFile(const gitdock::v1::MergeConflictQuery &q,const gitdock::v1::ThreeWayFileResult &r){
    if(!r.has_query()||r.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||
        r.base_blob()!=q.expected_base_blob()||r.left_blob()!=q.expected_left_blob()||r.right_blob()!=q.expected_right_blob()||
        r.conflicts()>127||r.original_conflicts()>127||
        (q.preference()==gitdock::v1::CONFLICT_PREFERENCE_NONE?r.original_conflicts()!=r.conflicts():r.conflicts()!=0)||r.total_lines()>65536||r.lines_size()!=static_cast<int>(std::min(400u,r.total_lines()))||r.truncated()!=(r.total_lines()>400)){offline(tr("三方文件合并结果不一致"));return;}
    for(int i=0;i<r.lines_size();++i)if(r.lines(i).line()!=static_cast<uint32_t>(i+1)){offline(tr("三方结果行号不一致"));return;}
    if(r.has_reuse()!=q.include_reuse()){offline(tr("冲突复用响应与请求不一致"));return;}
    if(pages_->currentWidget()!=historyPage_)return;
    const auto gen=generation_;QDialog d(this);d.resize(1100,650);d.setWindowTitle(tr("三方文件合并结果（只读）"));auto *l=column(&d);
    l->addWidget(label(tr("共同祖先：%1\n目标：%2\n来源：%3\n%4；仅生成临时文本，三个源文件和索引未改写。").arg(qs(q.base_oid()),qs(q.left_oid()),qs(q.right_oid()),r.conflicts()?tr("发现 %1 个冲突片段").arg(r.conflicts()):tr("文件内容模拟无冲突"))));
    if(q.preference()!=gitdock::v1::CONFLICT_PREFERENCE_NONE)l->addWidget(label(tr("原始三方模拟有 %1 个冲突；本结果仅对冲突片段偏向 %2，同时保留可无冲突合入部分，不是整个树策略或真实冲突已解决。").arg(r.original_conflicts()).arg(q.preference()==gitdock::v1::CONFLICT_PREFERENCE_TARGET?tr("目标左侧"):tr("来源右侧"))));
    QStringList values;for(const auto &line:r.lines())values<<qs(line.text());if(r.truncated())values<<tr("[仅显示前400行，剩余内容未展示]");
    auto *text=new QTextEdit(&d);text->setReadOnly(true);text->setPlainText(values.join('\n'));l->addWidget(text,1);
    if(r.has_reuse()){
        const auto &v=r.reuse();const bool matched=v.status()=="matched";const auto len=repo_.object_format()=="sha256"?64u:40u;
        const bool known=v.status()=="matched"||v.status()=="metadata_only"||v.status()=="not_found"||v.status()=="ambiguous"||v.status()=="no_conflict";
        if(!known||((matched||v.status()=="metadata_only")?(v.cache_id().size()!=len||v.cache_id().find_first_not_of("0123456789abcdef")!=std::string::npos):!v.cache_id().empty())||(!matched&&(v.lines_size()||v.total_lines()||v.truncated()))){offline(tr("历史复用候选不一致"));return;}

        if(matched){if(v.total_lines()>131072||v.lines_size()!=static_cast<int>(std::min(400u,v.total_lines()))||v.truncated()!=(v.total_lines()>400)){offline(tr("历史复用候选范围不一致"));return;}
            QStringList historical;for(int i=0;i<v.lines_size();++i){if(v.lines(i).line()!=static_cast<uint32_t>(i+1)){offline(tr("历史复用候选行号不一致"));return;}historical<<qs(v.lines(i).text());}
            l->addWidget(label(tr("匹配到唯一历史复用记录 %1（只按标准化完整前像逐字节匹配；不能自动视为已解决）").arg(qs(v.cache_id()))));
            if(v.truncated())historical<<tr("[仅显示前400行]");auto *candidate=new QTextEdit(&d);candidate->setReadOnly(true);candidate->setPlainText(historical.join('\n'));l->addWidget(candidate,1);
        }else l->addWidget(label(v.status()=="ambiguous"?tr("存在多个完全匹配的复用记录，需要人工选择；未建议应用。"):v.status()=="metadata_only"?tr("匹配记录不可显示文本；不自动应用。"):v.status()=="no_conflict"?tr("当前文件模拟无冲突，不需要复用。"):tr("未发现精确匹配的默认历史冲突记录；请手动处理。")));
    }
    auto *b=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *back=b->addButton(tr("返回三方源文件"),QDialogButtonBox::ActionRole);connect(back,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(b);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||q.tree_id()!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request request;*request.mutable_merge_conflict()=q;request.mutable_merge_conflict()->clear_expected_base_blob();request.mutable_merge_conflict()->clear_expected_left_blob();request.mutable_merge_conflict()->clear_expected_right_blob();request.mutable_merge_conflict()->set_include_reuse(false);request.mutable_merge_conflict()->set_preference(gitdock::v1::CONFLICT_PREFERENCE_NONE);queue({Kind::MergeConflict,std::move(request)});
}
void MainWindow::showMergeMessage(const gitdock::v1::MergeMessageQuery &q,const gitdock::v1::MergeMessageDraft &r){
    if(!r.has_query()||r.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||r.sources_size()>30||r.text().size()>4096){offline(tr("合并说明来源不一致"));return;}
    auto len=repo_.object_format()=="sha256"?64u:40u;QSet<QString> seen;for(const auto &source:r.sources()){if(source.oid().size()!=len||source.oid().find_first_not_of("0123456789abcdef")!=std::string::npos||seen.contains(qs(source.oid()))){offline(tr("合并说明来源对象不一致"));return;}seen.insert(qs(source.oid()));}
    if(pages_->currentWidget()!=historyPage_)return;
    const auto gen=generation_;QDialog d(this);d.resize(1000,560);d.setWindowTitle(tr("合并说明草稿"));auto *l=column(&d);l->addWidget(label(tr("目标：%1\n来源：%2\n以下说明取自固定源提交；使用只更新当前编辑器草稿，不执行合并或提交。").arg(qs(q.left_oid()),qs(q.right_oid()))));
    auto *edit=new QTextEdit(&d);edit->setPlainText(mergeMessageTree_==qs(q.tree_id())&&mergeMessageLeft_==qs(q.left_oid())&&mergeMessageRight_==qs(q.right_oid())?mergeMessageDraft_:qs(r.text()));l->addWidget(edit,1);
    if(!mergeMessageDraft_.isEmpty())l->addWidget(label(tr("已有手写说明；只有选择使用才覆盖当前编辑器草稿。取消保持原文。")));
    auto *b=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *use=b->addButton(tr("使用合并说明"),QDialogButtonBox::AcceptRole);connect(use,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(b);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||q.tree_id()!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(utf8(edit->toPlainText()).size()>4096){setStatus(tr("说明超过4096字节，未覆盖原草稿。"));return;}
    mergeMessageTree_=qs(q.tree_id());mergeMessageLeft_=qs(q.left_oid());mergeMessageRight_=qs(q.right_oid());mergeMessageDraft_=edit->toPlainText();setStatus(tr("已更新专用合并说明草稿；未修改当前提交草稿，未执行合并或提交。"));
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
void MainWindow::showExternalToolPolicy(bool merge,const QString &context,const gitdock::v1::LocalConfigOverview *config){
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
