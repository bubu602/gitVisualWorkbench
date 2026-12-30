void MainWindow::openPrivateAuth(){
    if(!hasRepo_||active_)return;
    // The GD225 entry must select an actual direct-config target, not imply a
    // generic loopback diagnostic was the user's external server response.
    remoteReviewTab_=3;leavePreview();pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request r;r.mutable_remote_config()->set_tree_id(repo_.tree_id());queue({Kind::RemoteConfig,std::move(r)});
}
void MainWindow::openSelectedAuth(const std::string &remote,const std::string &tree,gitdock::v1::SelectedAuthDirection direction){
    if(!hasRepo_||active_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_selected_auth_prepare();q->set_tree_id(tree);q->set_remote_name(remote);q->set_direction(direction);
    queue({Kind::SelectedAuthPrepare,std::move(r)});
}
void MainWindow::showSelectedAuthPlan(const gitdock::v1::SelectedAuthPlan &p,const gitdock::v1::SelectedAuthPrepare &q){
    using namespace gitdock::v1;
    const bool push=p.direction()==SELECTED_AUTH_DIRECTION_PUSH;const auto selected=push&&p.push_url_count()?p.push_url_count():p.fetch_url_count();
    const bool exactEligible=selected==1&&(p.direct_transport()=="http"||p.direct_transport()=="https")&&!p.include_present()&&!p.rewrite_present();
    if(p.remote_name()!=q.remote_name()||p.direction()!=q.direction()||(p.direction()!=SELECTED_AUTH_DIRECTION_PUSH&&p.direction()!=SELECTED_AUTH_DIRECTION_FETCH)||
       p.local_head_oid()!=repo_.head_oid()||p.fetch_url_count()>1024||p.push_url_count()>1024||selected!=p.selected_url_count()||
       p.push_uses_fetch_record()!=(push&&!p.push_url_count())||!p.production_auth_unknown()||
       (p.local_diagnostic_eligible()?(!exactEligible||p.receipt_id().size()!=32):!p.receipt_id().empty())){
        offline(tr("选中远端认证复核与请求不一致。"));return;
    }
    QDialog d(this);d.setWindowTitle(tr("选中远端认证复核 · 外部状态未知"));d.resize(750,510);auto *l=column(&d);
    l->addWidget(label(tr("远端：%1 · 方向：%2 · 打开时本地提交：%3。\n仅直接地址语法类型：%4；抓取记录 %5，独立推送记录 %6，选中方向 %7。%8")
        .arg(qs(p.remote_name()),push?tr("推送"):tr("抓取"),qs(p.local_head_oid()),qs(p.direct_transport())).arg(p.fetch_url_count()).arg(p.push_url_count()).arg(p.selected_url_count())
        .arg(p.push_uses_fetch_record()?tr("未配置独立推送地址，仅展示直接抓取记录，不推断有效推送目标。"):QString())));
    l->addWidget(label(tr("地址、主机、路径及凭据均不披露；直接配置包含凭据/HTTP 相关设置：%1、可能含敏感地址形态：%2。include：%3；重写：%4。生产服务器认证、账号和写入权限未知。")
        .arg(p.credential_config_present()?tr("是"):tr("未见"),p.sensitive_address_shape_present()?tr("是"):tr("未见"),p.include_present()?tr("存在"):tr("未见"),p.rewrite_present()?tr("存在"):tr("未见"))));
    l->addWidget(label(p.local_diagnostic_eligible()?tr("可另行明确确认一次本机回环 HTTP 拒绝观察，仅独立临时服务，绝不使用所选远端地址、凭据或助手。"):
        tr("当前选择不是唯一不含 include/重写的直接 HTTP(S) 记录，或平台不支持；不给出诊断授权。")));
    auto *consent=new QCheckBox(tr("明确同意单次本机 HTTP 401 诊断，外部服务器仍未知"));consent->setObjectName("selectedAuthConsent");consent->setEnabled(p.local_diagnostic_eligible());l->addWidget(consent);
    auto *run=button(tr("仅运行本机诊断"));run->setObjectName("selectedAuthRun");run->setEnabled(false);l->addWidget(run);
    auto *close=button(tr("取消 / 返回"));l->addWidget(close);connect(consent,&QCheckBox::toggled,&d,[&](bool yes){run->setEnabled(yes&&p.local_diagnostic_eligible());});
    connect(run,&QPushButton::clicked,&d,&QDialog::accept);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()!=QDialog::Accepted||!consent->isChecked()||!p.local_diagnostic_eligible()||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=p.tree_id()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *next=r.mutable_selected_auth_run();next->set_tree_id(p.tree_id());next->set_remote_name(p.remote_name());next->set_direction(p.direction());next->set_receipt_id(p.receipt_id());next->set_explicitly_confirm_local(true);queue({Kind::SelectedAuthRun,std::move(r)});
}
void MainWindow::showSelectedAuthObservation(const gitdock::v1::SelectedAuthObservation &v,const gitdock::v1::SelectedAuthRun &q){
    if(v.remote_name()!=q.remote_name()||v.direction()!=q.direction()||v.receipt_id()!=q.receipt_id()||v.receipt_id().size()!=32||v.local_head_oid()!=repo_.head_oid()||
       (v.direct_transport()!="http"&&v.direct_transport()!="https")||v.http_status()!=401||v.requests()!=1||v.exit_code()==0||!v.loopback_only()||v.credentials_sent()||!v.production_auth_unknown()||
       !v.source_identity_config_head_verified()||v.automatic_retry()||v.remote_write_performed()||!v.receipt_consumed()){offline(tr("所选远端本机认证证据不一致。"));return;}
    QDialog d(this);d.setWindowTitle(tr("本机真实认证拒绝观察 · 原远端未知"));d.resize(720,410);auto *l=column(&d);
    auto *state=label(tr("选中远端：%1；方向：%2；本地提交：%3。独立本机服务实际 HTTP 401，原生 Git 退出码 %4，单次请求。未发送凭据；不是所选服务器的响应。")
        .arg(qs(v.remote_name()),v.direction()==gitdock::v1::SELECTED_AUTH_DIRECTION_PUSH?tr("推送"):tr("抓取"),qs(v.local_head_oid())).arg(v.exit_code()));state->setObjectName("selectedAuthObserved");l->addWidget(state);
    l->addWidget(label(tr("源身份、直接配置与 HEAD 重新核验通过。单次诊断收据已消费，不自动重试、重新认证、清除身份或进行远端写入。外部授权仍未知。")));
    auto *settings=button(tr("查看本地凭据设置（只读）"));auto *back=button(tr("返回所选远端复核"));auto *close=button(tr("关闭"));l->addWidget(settings);l->addWidget(back);l->addWidget(close);
    bool inspect=false,review=false;connect(settings,&QPushButton::clicked,&d,[&]{inspect=true;d.accept();});connect(back,&QPushButton::clicked,&d,[&]{review=true;d.accept();});connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=v.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(inspect)openConnectionSecurity();
    if(review){remoteReviewTab_=v.direction()==gitdock::v1::SELECTED_AUTH_DIRECTION_PUSH?3:0;gitdock::v1::Request r;auto *next=r.mutable_remote_review();next->set_tree_id(v.tree_id());next->set_remote_name(v.remote_name());queue({Kind::RemoteReview,std::move(r)});}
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
