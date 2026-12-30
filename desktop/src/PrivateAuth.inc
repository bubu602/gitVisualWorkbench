void MainWindow::openPrivateAuth(){
    if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);const auto tree=repo_.tree_id();const auto gen=generation_;
    QMessageBox box(QMessageBox::Question,tr("GD-225 远程认证失败 · 本机受控诊断"),
        tr("是否明确运行一次本机回环 HTTP 401 诊断？使用当前可信 Git 的受限原生 HTTP 组件，仅连接这次创建的 127.0.0.1 服务，不访问原远端、不发送或读取凭据、不修改仓库或缓存。结果不代表外部服务器状态。"),QMessageBox::Yes|QMessageBox::Cancel,this);
    box.setDefaultButton(QMessageBox::Cancel);if(box.exec()!=QMessageBox::Yes||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_private_auth();q->set_tree_id(tree);q->set_explicitly_confirm_local(true);queue({Kind::PrivateAuth,std::move(r)});
}
void MainWindow::showPrivateAuth(const gitdock::v1::PrivateAuthResult &v){
    if(v.http_status()!=401||!v.local_only()||v.external_verified()||v.credentials_sent()||!v.source_unchanged()||!v.requests()||v.exit_code()==0)return;
    QDialog d(this);d.setWindowTitle(tr("本机真实认证拒绝观察"));d.resize(660,350);auto *l=column(&d);
    auto *state=label(tr("受控本机 HTTP 实际响应：401 Unauthorized；本次原生 Git 进程退出码 %1；请求 %2 次。未发送凭据，未访问原服务器，外部授权和账户权限未知。").arg(v.exit_code()).arg(v.requests()));state->setObjectName("privateAuthObserved");l->addWidget(state);
    l->addWidget(label(tr("不会清除其他登录身份或自动重试。外部认证和真实发布需独立能力与明确授权。")));
    auto *settings=button(tr("查看本地凭据设置（只读）"));auto *close=button(tr("关闭"));
    l->addWidget(settings);l->addWidget(close);connect(settings,&QPushButton::clicked,&d,&QDialog::accept);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()==QDialog::Accepted&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==v.tree_id())openConnectionSecurity();
}
