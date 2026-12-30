// GD-147 actual private info/refs and objects/info/packs generation/readback.
void MainWindow::showStorageStaticInfo(const gitdock::v1::StorageStaticInfo &info){
    QDialog dialog(this);dialog.setWindowTitle(tr("静态服务元数据（独立副本模拟）"));dialog.resize(880,470);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("存储与传输 / GD-147"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,2);auto *l=column(left);
    l->addWidget(label(tr("目标：当前仓库的独立对象副本，安全替代引用名称")));
    l->addWidget(label(tr("更新范围：静态传输辅助文件（模拟）")));
    auto *force=new QCheckBox(tr("强制重写源服务文件（不可用）"));force->setEnabled(false);l->addWidget(force);
    l->addWidget(label(tr("命令：git update-server-info（仅私有副本）")));
    l->addWidget(label(tr("不假设当前仓库已配置静态服务，不部署服务或修改源文件。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,3);auto *r=column(right);
    auto *status=label(info.verified()?tr("私有元数据已生成并按映射验证；源仓库未更新。"):tr("模拟未通过，禁止依赖结果。"));
    status->setObjectName("storageStaticStatus");r->addWidget(status);
    auto *table=new QTableWidget(2,3);table->setObjectName("storageStaticRows");r->addWidget(table);
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("文件"),tr("模拟条目"),tr("已读回 SHA-256")});table->horizontalHeader()->setStretchLastSection(true);
    table->setItem(0,0,new QTableWidgetItem("info/refs"));table->setItem(0,1,new QTableWidgetItem(QString::number(info.direct_refs())));table->setItem(0,2,new QTableWidgetItem(qs(info.info_refs_sha256())));
    table->setItem(1,0,new QTableWidgetItem("objects/info/packs"));table->setItem(1,1,new QTableWidgetItem(QString::number(info.packs())));table->setItem(1,2,new QTableWidgetItem(qs(info.info_packs_sha256())));
    auto *close=button(tr("关闭"));outer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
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
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();bool ok=false;const auto names=storageComponentNames();
    const auto selected=QInputDialog::getItem(this,tr("选择传输组件诊断"),tr("前四项仅展开既有任务记录；其余仅观察本机 Git 命令清单。不启动服务、连接远端或推断服务器历史。"),names,0,false,&ok);
    const int i=names.indexOf(selected);
    if(!ok||i<0||!hasRepo_||active_||repo_.tree_id()!=tree)return;
    if(i<4){core_.taskAudit().showTransferDiagnostic(this,i+1,[this](const QString &workspace,const QString &plan){
        showOwnedRemoteDialog(this,gitPath_,&core_.taskAudit(),workspace,plan,true);
    });return;}
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;auto *v=q.mutable_storage_capability();v->set_tree_id(tree);
    v->set_kind(static_cast<gitdock::v1::StorageComponentKind>(i+1));queue({Kind::StorageCapability,std::move(q)});
}
// GD-142–146/148–150: only observed local support; no invented runtime.
void MainWindow::showStorageCapability(const gitdock::v1::StorageCapability &cap){
    const int kind=int(cap.kind());const auto names=storageComponentNames();if(kind<1||kind>names.size())return;
    QDialog dialog(this);dialog.setWindowTitle(names[kind-1]+tr("（组件诊断）"));dialog.resize(860,460);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("存储与传输 / 只读组件诊断"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,3);auto *l=column(left);
    l->addWidget(label(tr("调用记录"),"section"));auto *history=label(cap.history_collected()?tr("已采集记录"):tr("未采集上层传输/服务器/登录会话记录；不能判断运行、停止、身份、监听端口或真实阶段。"));
    history->setObjectName("storageCapabilityHistory");l->addWidget(history);
    l->addWidget(label(tr("组件关系（说明，不执行）：%1").arg(storageComponentRelation(kind))));
    l->addWidget(label(tr("不执行内部传输工具，不重新连接或改变远端，不启动进程，不开放服务端口。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,2);auto *r=column(right);r->addWidget(label(tr("本机观察"),"section"));
    r->addWidget(label(tr("Git：%1").arg(qs(cap.git_version()))));
    auto *status=label(tr("组件：%1\n%2").arg(qs(cap.command()),!cap.checked()?tr("未检测"):cap.command_present()?tr("已在本机 Git 命令清单中检测到；不等于服务已部署"):tr("未在本机 Git 命令清单中检测到；服务状态未知")));
    status->setObjectName("storageCapabilityStatus");r->addWidget(status);
    r->addWidget(label(tr("当前仓库：本地诊断范围（未采集服务器记录）")));
    auto *actions=new QHBoxLayout;outer->addLayout(actions);auto *close=button(tr("关闭"));auto *again=button(tr("选择其他组件"));
    auto *local=button(tr("查看本地远端配置（只读）"));auto *logs=button(tr("操作日志（未采集）"));logs->setEnabled(false);
    actions->addWidget(close);actions->addWidget(logs);actions->addWidget(local);actions->addWidget(again);
    enum Next{None,Again,Local};Next next=None;
    connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);connect(again,&QPushButton::clicked,&dialog,[&]{next=Again;dialog.accept();});connect(local,&QPushButton::clicked,&dialog,[&]{next=Local;dialog.accept();});
    dialog.exec();if(!hasRepo_||active_||repo_.tree_id()!=cap.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(next==Again)queryStorageCapability();
    if(next==Local){gitdock::v1::Request q;q.mutable_remote_config()->set_tree_id(cap.tree_id());queue({Kind::RemoteConfig,std::move(q)});}
}
