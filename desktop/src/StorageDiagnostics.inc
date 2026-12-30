// GD-147 actual private info/refs and objects/info/packs generation/readback.
void MainWindow::showStorageStaticInfo(const gitdock::v1::StorageStaticInfo &info,quint64 requestId){
    QDialog dialog(this);dialog.setWindowTitle(tr("静态服务元数据（独立副本模拟）"));dialog.resize(1020,760);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("存储与传输 / GD-147"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body,1);auto *left=new QWidget;left->setMaximumWidth(430);left->setMinimumWidth(330);body->addWidget(left,2);auto *l=column(left,10);l->setSpacing(6);
    l->addWidget(label(tr("目标：当前仓库的独立对象副本，安全替代引用名称")));
    auto *source=new QPlainTextEdit(tr("当前源：%1").arg(visiblePath(qs(repo_.root()))));source->setReadOnly(true);source->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);source->setToolTip(source->toPlainText());source->setFixedHeight(source->fontMetrics().lineSpacing()*3+12);l->addWidget(source);
    l->addWidget(label(tr("更新范围：静态传输辅助文件（模拟）")));
    auto *force=new QCheckBox(tr("强制重写源服务文件（不可用）"));force->setEnabled(false);l->addWidget(force);
    l->addWidget(label(tr("命令：git update-server-info（仅私有副本）")));
    l->addWidget(label(tr("不假设当前仓库已配置静态服务，不部署服务或修改源文件。")));
    auto *right=new QWidget;right->setMinimumWidth(480);body->addWidget(right,3);auto *r=column(right,10);r->setSpacing(8);
    const bool verified=info.verified()&&info.independent_ref_catalog_verified()&&info.source_snapshot_rechecked();
    auto *status=label(verified?tr("私有元数据已生成并按映射验证；独立原生引用目录与对象包清单一致；源仓库未更新。"):tr("模拟未通过，禁止依赖结果。"));
    status->setObjectName("storageStaticStatus");r->addWidget(status);
    auto *table=new QTableWidget(2,3);table->setObjectName("storageStaticRows");r->addWidget(table);
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("文件"),tr("模拟条目"),tr("已读回 SHA-256")});reviewPathTable(table);table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);table->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);table->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);table->setSelectionBehavior(QAbstractItemView::SelectRows);
    table->setItem(0,0,new QTableWidgetItem("info/refs"));table->setItem(0,1,new QTableWidgetItem(QString::number(info.direct_refs())));table->setItem(0,2,new QTableWidgetItem(qs(info.info_refs_sha256())));
    table->setItem(1,0,new QTableWidgetItem("objects/info/packs"));table->setItem(1,1,new QTableWidgetItem(QString::number(info.packs())));table->setItem(1,2,new QTableWidgetItem(qs(info.info_packs_sha256())));
    auto *exact=label(verified?tr("实际私有文件读回：直接引用 %1，剥离标签引用 %2；info/refs %3 字节，objects/info/packs %4 字节。私有副本已释放，不是源或已发布服务器元数据。")
        .arg(info.direct_refs()).arg(info.peeled_refs()).arg(info.info_refs_bytes()).arg(info.info_packs_bytes()):tr("缺少完整验证证据，不能依赖摘要。"));
    exact->setObjectName("storageStaticExactReadback");r->addWidget(exact);
    for(int row=0;row<2;++row)if(auto *item=table->item(row,2))item->setToolTip(verified?item->text():tr("未核实"));
    auto *copyHash=button(tr("复制所选完整 SHA-256"));copyHash->setObjectName("storageStaticCopyHash");r->addWidget(copyHash);copyHash->setEnabled(false);
    connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&,copyHash]{copyHash->setEnabled(verified&&table->currentRow()>=0);});
    connect(copyHash,&QPushButton::clicked,&dialog,[&,copyHash]{if(copyHash->isEnabled())if(auto *item=table->item(table->currentRow(),2))QApplication::clipboard()->setText(item->text());});
    if(!verified)table->setEnabled(false);
    const bool exportReady=verified&&info.export_plan_id().size()==32&&QRegularExpression("^[0-9a-f]{64}$").match(qs(info.export_zip_sha256())).hasMatch()&&info.export_zip_bytes()>0&&info.export_zip_bytes()<=64*1024;
    auto *destination=new QLineEdit;destination->setObjectName("storageStaticExportDirectory");destination->setReadOnly(true);
    auto *choose=button(tr("选择独立输出目录…"));choose->setObjectName("storageStaticExportChoose");choose->setEnabled(exportReady);
    auto *name=new QLineEdit("metadata");name->setObjectName("storageStaticExportName");name->setEnabled(exportReady);
    auto *consent=new QCheckBox(tr("明确同意仅本机新建 ZIP"));
    consent->setObjectName("storageStaticExportConsent");consent->setEnabled(exportReady);
    auto *publish=button(tr("输出已核验私有元数据（新文件）"));publish->setObjectName("storageStaticExportConfirm");publish->setEnabled(false);
    l->addWidget(label(exportReady?tr("可选输出：仅两份实际私有文件（%1 字节）。选定安全独立目录，永不覆盖。").arg(info.export_zip_bytes()):tr("当前平台或预算未提供安全新文件发布；仍可查看私有结果。")));
    if(exportReady){auto *digest=new QPlainTextEdit(qs(info.export_zip_sha256()));digest->setObjectName("storageStaticExportExactHash");digest->setReadOnly(true);digest->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);digest->setAccessibleName(tr("ZIP SHA-256（完整可复制）"));digest->setToolTip(digest->toPlainText());digest->setFixedHeight(digest->fontMetrics().lineSpacing()*3+12);l->addWidget(digest);}
    l->addWidget(label(tr("ZIP 含实际对象标识和替代引用；替代引用不是实际服务器配置。不会部署或联网。")));
    l->addWidget(destination);l->addWidget(choose);l->addWidget(label(tr("输出标识（gitdock-static-标识.zip）")));l->addWidget(name);l->addWidget(consent);l->addWidget(publish);l->addStretch();
    auto update=[&]{publish->setEnabled(exportReady&&consent->isChecked()&&!destination->text().isEmpty()&&QRegularExpression("^[A-Za-z0-9][A-Za-z0-9_-]{0,47}$").match(name->text()).hasMatch());};
    connect(choose,&QPushButton::clicked,&dialog,[&]{const auto dir=QFileDialog::getExistingDirectory(&dialog,tr("选择安全独立输出目录"));if(!dir.isEmpty()){destination->setText(canonicalMaintenanceDirectory(dir));consent->setChecked(false);update();}});
    connect(name,&QLineEdit::textChanged,&dialog,[&]{consent->setChecked(false);update();});
    connect(destination,&QLineEdit::textChanged,&dialog,[&]{consent->setChecked(false);update();});
    connect(consent,&QCheckBox::toggled,&dialog,[&]{update();});bool accepted=false;const auto gen=generation_;
    connect(publish,&QPushButton::clicked,&dialog,[&]{if(publish->isEnabled()){accepted=true;dialog.accept();}});
    auto *close=button(tr("关闭"));outer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
    if(accepted&&exportReady&&consent->isChecked()&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==info.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request request;auto *q=request.mutable_storage_static_export();q->set_tree_id(info.tree_id());q->set_export_plan_id(info.export_plan_id());
        q->set_destination_path(utf8(QDir(destination->text()).filePath("gitdock-static-"+name->text()+".zip")));q->set_explicitly_publish_local(true);q->set_expected_zip_sha256(info.export_zip_sha256());q->set_expected_zip_bytes(info.export_zip_bytes());queue({Kind::StorageStaticExport,std::move(request)});
    }else if(exportReady&&!active_&&generation_==gen)retireScopedReadReceipt(requestId);
}
namespace {
QStringList storageComponentNames(){return {"GD-142 · 接收远程对象","GD-143 · 发送对象包","GD-144 · 抓取服务端","GD-145 · 推送接收端","GD-146 · 远程归档服务","GD-148 · Git 服务状态","GD-149 · HTTP 服务适配","GD-150 · 受限登录环境"};}
QString storageComponentRelation(int kind){
    const QStringList relations={"fetch → fetch-pack → index-pack","push → send-pack → receive-pack",
      "fetch → upload-pack → pack-objects","push → receive-pack","archive → upload-archive",
      "Git daemon · 服务状态","HTTP → http-backend → upload-pack","SSH → git-shell → Git service"};
    return kind>=1&&kind<=relations.size()?relations[kind-1]:QString();
}
}
void MainWindow::queryStorageCapability(){
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();const auto gen=generation_;const auto origin=pages_->currentWidget();const auto originalDetail=detailOid_,originalScope=scope_->currentData().toString();bool ok=false;const auto names=storageComponentNames();
    const auto selected=QInputDialog::getItem(this,tr("选择传输组件诊断"),tr("前四项及 HTTP/受限登录仅展开既有任务；服务状态可观察选定本机 TCP 端口，不识别服务归属。不启动服务、连接远端或推断服务器历史。"),names,0,false,&ok);
    const int i=names.indexOf(selected);
    if(!ok||i<0||!hasRepo_||active_||repo_.tree_id()!=tree||generation_!=gen||pages_->currentWidget()!=origin)return;
    if(i<4||i==6||i==7){core_.taskAudit().showTransferDiagnostic(this,i+1,[this,tree,gen,origin](const QString &workspace,const QString &plan){
        if(hasRepo_&&!active_&&repo_.tree_id()==tree&&generation_==gen&&pages_->currentWidget()==origin)showOwnedRemoteDialog(this,gitPath_,&core_.taskAudit(),workspace,plan,true);
    },[this,tree,gen,origin]{if(hasRepo_&&!active_&&repo_.tree_id()==tree&&generation_==gen&&pages_->currentWidget()==origin)openConnectionSecurity();},[this,tree,gen,origin]{return hasRepo_&&!active_&&repo_.tree_id()==tree&&generation_==gen&&pages_->currentWidget()==origin;});return;}
    uint port=0;if(i==5){
        // A named native widget form exposes the same actual integer control
        // and explicit OK on all platforms; do not rely on QInputDialog's
        // platform-specific integer-edit/implicit acceptance semantics.
        const auto gen=generation_;
        QDialog selector(this);selector.setObjectName("storageListenerPortSelector");selector.setWindowTitle(tr("选择本机监听端口"));
        auto *layout=column(&selector);
        layout->addWidget(label(tr("只读本机当前网络命名空间 TCP 监听表，不绑定、不连接、不识别服务归属。")));
        auto *entry=new QSpinBox(&selector);entry->setObjectName("storageListenerPort");entry->setAccessibleName(tr("本机 TCP 端口"));
        entry->setRange(1,65535);entry->setValue(9418);entry->setKeyboardTracking(true);layout->addWidget(entry);
        auto *buttons=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel,&selector);
        buttons->setObjectName("storageListenerPortActions");connect(buttons,&QDialogButtonBox::accepted,&selector,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&selector,&QDialog::reject);
        layout->addWidget(buttons);selector.resize(540,180);
        if(selector.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree||generation_!=gen)return;
        entry->interpretText();const int chosen=entry->value();if(chosen<1||chosen>65535)return;port=uint(chosen);
    }
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;auto *v=q.mutable_storage_capability();v->set_tree_id(tree);
    v->set_kind(static_cast<gitdock::v1::StorageComponentKind>(i+1));v->set_listener_port(port);
    Job job{Kind::StorageCapability,std::move(q)};
    if(i==4){
        // Retain the actual selected historical version, never silently
        // substitute current HEAD when a selected immutable commit exists.
        if(origin==historyPage_&&(originalDetail!=detailOid_||originalScope!=scope_->currentData().toString()))return;
        job.storageArchiveDetail=detailOid_;job.storageArchiveScope=scope_->currentData().toString();
        const auto selected=origin==historyPage_&&!detailOid_.isEmpty()?detailOid_:qs(repo_.head_oid());
        if(queryPageOid(utf8(selected),repo_.object_format()))job.storageArchiveRevision=selected;
        else if(origin==historyPage_&&!detailOid_.isEmpty())return;
    }
    queue(std::move(job));
}
// GD-142–146/148–150: only observed local support; no invented runtime.
void MainWindow::showStorageCapability(const gitdock::v1::StorageCapability &cap,const Job &origin){
    const int kind=int(cap.kind());const auto gen=generation_;const auto names=storageComponentNames();if(kind<1||kind>names.size())return;
    QDialog dialog(this);dialog.setWindowTitle(names[kind-1]+tr("（组件诊断）"));dialog.resize(860,460);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(names[kind-1]+tr(" / 只读组件诊断"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,3);auto *l=column(left);
    l->addWidget(label(tr("调用记录"),"section"));auto *history=label(cap.history_collected()?tr("已采集记录"):tr("未采集上层传输/服务器/登录会话记录；不能判断远端运行、停止、身份、监听端口或真实阶段。"));
    history->setObjectName("storageCapabilityHistory");l->addWidget(history);
    l->addWidget(label(tr("组件关系（说明，不执行）：%1").arg(storageComponentRelation(kind))));
    l->addWidget(label(tr("不执行内部传输工具，不重新连接或改变远端，不启动进程，不开放服务端口。")));auto *nonBusiness=label(tr("此记录仅表示本机组件能力观察（非业务任务），不表示远程服务已执行。"));nonBusiness->setObjectName("storageCapabilityNonBusiness");l->addWidget(nonBusiness);l->addStretch();
    auto *right=new QWidget;body->addWidget(right,2);auto *r=column(right);r->addWidget(label(tr("本机观察"),"section"));
    r->addWidget(label(tr("Git：%1").arg(qs(cap.git_version()))));
    auto *status=label(tr("组件：%1\n%2").arg(qs(cap.command()),!cap.checked()?tr("未检测"):cap.command_present()?tr("已在本机 Git 命令清单中检测到；不等于服务已部署"):tr("未在本机 Git 命令清单中检测到；服务状态未知")));
    status->setObjectName("storageCapabilityStatus");r->addWidget(status);
    if(kind==6&&cap.listener_port()){
        auto *listener=label(tr("本机 TCP 端口 %1：IPv4 %2；IPv6 %3。仅观察当前网络命名空间监听表，未识别进程/服务归属；零条记录不能宣称 Git 服务已停止。未绑定、未连接。")
            .arg(cap.listener_port()).arg(cap.ipv4_observed()?tr("观测监听记录 %1").arg(cap.ipv4_listening()):tr("未知"),cap.ipv6_observed()?tr("观测监听记录 %1").arg(cap.ipv6_listening()):tr("未知")));
        listener->setObjectName("storageListenerObservation");listener->setAccessibleName(tr("选定本机 TCP 端口监听观察（只读）"));r->addWidget(listener);
    }
    r->addWidget(label(tr("当前仓库：本地诊断范围（未采集服务器记录）")));
    auto *actions=new QHBoxLayout;outer->addLayout(actions);auto *close=button(tr("关闭"));auto *again=button(tr("选择其他组件"));
    auto *local=button(tr("查看本地远端配置（只读）"));auto *logs=button(tr("操作日志（未采集）"));logs->setEnabled(false);
    actions->addWidget(close);actions->addWidget(logs);actions->addWidget(local);actions->addWidget(again);
    auto *archive=button(tr("本地版本导出（另行确认）"));archive->setObjectName("storageLocalArchiveFallback");
    if(kind==5){l->addWidget(label(tr("远程归档能力、版本和参数未获取；没有已知远程归档记录，不重新传输。只可另行明确选择本地对象导出。")));
        auto *fixed=new QLineEdit(origin.storageArchiveRevision);fixed->setReadOnly(true);fixed->setObjectName("storageArchiveLocalRevision");fixed->setAccessibleName(tr("本地导出初始版本（完整对象 ID，不是远程记录）"));fixed->setToolTip(fixed->text());l->addWidget(label(tr("保留的本地导出初始版本（非远程参数）")));l->addWidget(fixed);actions->addWidget(archive);}else{archive->setParent(&dialog);archive->hide();}
    enum Next{None,Again,Local,Archive};Next next=None;
    connect(archive,&QPushButton::clicked,&dialog,[&]{next=Archive;dialog.accept();});
    connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);connect(again,&QPushButton::clicked,&dialog,[&]{next=Again;dialog.accept();});connect(local,&QPushButton::clicked,&dialog,[&]{next=Local;dialog.accept();});
    dialog.exec();if(!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=cap.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(next==Again)queryStorageCapability();
    if(next==Archive&&kind==5&&origin.storageArchiveDetail==detailOid_&&origin.storageArchiveScope==scope_->currentData().toString())
        prepareSnapshotExport(false,origin.storageArchiveRevision);
    if(next==Local){gitdock::v1::Request q;q.mutable_remote_config()->set_tree_id(cap.tree_id());queue({Kind::RemoteConfig,std::move(q)});}
}
