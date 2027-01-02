void MainWindow::openPrivateClone(){
    if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);const auto tree=repo_.tree_id();const auto gen=generation_;
    const bool retained=privateCloneDraftRepo_==repo_.repo_id()&&privateCloneDraftTree_==tree;
    if(retained&&privateClonePreflightReceipt_){showPrivateClonePreflight();return;}
    QDialog d(this);d.setWindowTitle(tr("GD-011 克隆仓库 · 私有本地候选"));d.resize(720,350);auto *l=column(&d);
    l->addWidget(label(tr("从当前可信仓库的明确本地分支生成独立对象包并实际克隆、检出到全新应用自有临时目录。不会访问网络、现有目标、子模块或未提交内容。")));
    auto *branch=new QComboBox;branch->setObjectName("privateCloneBranch");for(const auto &b:repo_.branches()){const auto n=qs(b.name());if(n.startsWith("refs/heads/"))branch->addItem(n.mid(11));}
    if(!repo_.head_ref().empty()){const auto n=qs(repo_.head_ref());if(n.startsWith("refs/heads/")&&branch->findText(n.mid(11))<0)branch->addItem(n.mid(11));}
    if(retained&&!privateCloneDraftBranch_.empty()){
        const auto old=qs(privateCloneDraftBranch_);if(branch->findText(old)<0)branch->addItem(old);branch->setCurrentText(old);
    }
    l->addWidget(label(tr("指定本地分支")));l->addWidget(branch);
    auto *remote=new QCheckBox(tr("网络地址与认证（未开放）"));remote->setEnabled(false);l->addWidget(remote);
    auto *modules=new QCheckBox(tr("递归子模块（未开放）"));modules->setEnabled(false);l->addWidget(modules);
    auto *consent=new QCheckBox(tr("明确创建仅本次会话保留的全新私有本地克隆"));consent->setObjectName("privateCloneConsent");l->addWidget(consent);
    auto *preflight=new QCheckBox(tr("仅检查所选本地分支（不启动克隆、不创建目录）"));preflight->setObjectName("privateClonePreflightOnly");preflight->setChecked(retained);l->addWidget(preflight);
    auto *go=button(tr("实际私有克隆"));go->setObjectName("privateCloneGo");go->setEnabled(false);auto *close=button(tr("取消"));l->addWidget(go);l->addWidget(close);
    auto update=[&]{consent->setEnabled(!preflight->isChecked());go->setText(preflight->isChecked()?tr("只读分支预检"):tr("实际私有克隆"));go->setEnabled(branch->count()>0&&(preflight->isChecked()||consent->isChecked()));};
    connect(preflight,&QCheckBox::toggled,&d,[&](bool checked){if(checked)consent->setChecked(false);update();});
    connect(consent,&QCheckBox::toggled,&d,[&]{update();});connect(go,&QPushButton::clicked,&d,&QDialog::accept);connect(close,&QPushButton::clicked,&d,&QDialog::reject);update();
    if(d.exec()!=QDialog::Accepted||(!preflight->isChecked()&&!consent->isChecked())||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *v=r.mutable_private_clone();v->set_tree_id(tree);v->set_branch(utf8(branch->currentText()));v->set_confirm_private(!preflight->isChecked()&&consent->isChecked());v->set_preflight_only(preflight->isChecked());
    if(preflight->isChecked()){privateCloneDraftRepo_=repo_.repo_id();privateCloneDraftTree_=tree;privateCloneDraftBranch_=v->branch();}
    else{privateClonePreflightReceipt_.reset();privateCloneDraftRepo_.clear();privateCloneDraftTree_.clear();privateCloneDraftBranch_.clear();}
    queue({Kind::PrivateClone,std::move(r)});
}
void MainWindow::showPrivateClone(const gitdock::v1::PrivateCloneResult &v){
    if(!v.verified()||!v.private_only()||v.output_path().empty()||v.file_count()>128||v.file_bytes()>16*1024*1024)return;
    QDialog d(this);d.setWindowTitle(tr("克隆结果 · 已独立读回"));d.resize(760,400);auto *l=column(&d);
    auto *summary=new QLabel(tr("实际临时克隆分支：%1\nHEAD %2\n树标识 %3\n对象格式 %4\n实际检出并逐字节核对 %5 个文件，共 %6 字节。\n对象包 SHA-256：%7\n私有目录：%8")
         .arg(qs(v.branch()),qs(v.commit_oid()),qs(v.tree_oid()),qs(v.object_format())).arg(v.file_count()).arg(v.file_bytes()).arg(qs(v.bundle_sha256()),visiblePath(qs(v.output_path()))));summary->setTextFormat(Qt::PlainText);summary->setWordWrap(true);summary->setObjectName("privateCloneResult");summary->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(summary);
    l->addWidget(label(tr("当前源仓库和最近列表未改变。该目录只在当前源仓库会话内保留；不作为普通持久克隆，不递归子模块、不连接网络。")));
    auto *copy=button(tr("复制临时目录位置"));connect(copy,&QPushButton::clicked,&d,[&]{QApplication::clipboard()->setText(qs(v.output_path()));});l->addWidget(copy);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::accept);d.exec();
}


bool MainWindow::scopedPrivateClonePreflight(const Job &j) const{
    return j.kind==Kind::PrivateClone&&j.request.private_clone().preflight_only();
}
bool MainWindow::privateClonePreflightOwns(const Job &j) const{
    return hasRepo_&&!pending_&&repo_.repo_id()==privateCloneDraftRepo_&&repo_.tree_id()==privateCloneDraftTree_&&
        pages_->currentWidget()==historyPage_&&j.privateClonePreflightNav==privateClonePreflightNav_&&j.privateClonePreflightStatus==privateClonePreflightStatus_;
}
void MainWindow::completePrivateClonePreflight(const Job &j,const gitdock::v1::Response &r,bool cancellation){
    using namespace gitdock::v1;const auto &q=j.request;const auto &input=q.private_clone();
    const bool scope=hasRepo_&&repo_.repo_id()==privateCloneDraftRepo_&&repo_.tree_id()==privateCloneDraftTree_&&r.generation()==q.generation();
    const bool owns=scope&&privateClonePreflightOwns(j)&&(generation_==q.generation()||(cancellation&&generation_==q.generation()+1));
    if(!scope)return;
    if(r.has_failure()&&r.failure().has_private_clone_preflight()){
        const auto &v=r.failure().private_clone_preflight();
        const bool shape=v.tree_id()==input.tree_id()&&v.branch()==input.branch()&&v.attempt_request()==q.request_id()&&v.attempt_generation()==q.generation()&&
            !v.native_clone_dispatched()&&!v.private_directory_created()&&
            ((v.selected_direct_ref()=="missing"&&r.failure().code()==STALE_CONTEXT)||(v.selected_direct_ref()=="present"&&r.failure().code()==UNSUPPORTED)||v.selected_direct_ref()=="unknown");
        if(shape){privateClonePreflightReceipt_=v;if(owns){setStatus(tr("只读分支预检已结束；未启动克隆，保留原输入。"));showPrivateClonePreflight();}return;}
    }
    if(owns)setStatus(tr("未获得有效只读预检终态；保留原输入，不自动克隆。"));
}
void MainWindow::showPrivateClonePreflight(){
    if(!hasRepo_||active_||!privateClonePreflightReceipt_||repo_.repo_id()!=privateCloneDraftRepo_||repo_.tree_id()!=privateCloneDraftTree_)return;
    const auto value=*privateClonePreflightReceipt_;const auto nav=privateClonePreflightNav_;const auto gen=generation_;
    QDialog d(this);d.setObjectName("privateClonePreflightReceipt");d.setWindowTitle(tr("本次只读分支预检（未克隆）"));d.resize(700,280);auto *l=column(&d);
    auto *summary=new QLabel(tr("原本地分支：%1\n%2\n仅本次只读直接引用观察；未启动克隆、未创建私有克隆目录，不是克隆成功或残留清理结果。").arg(qs(value.branch()),value.selected_direct_ref()=="missing"?tr("未观察到所选直接引用。"):value.selected_direct_ref()=="present"?tr("观察到所选直接引用。"):tr("所选直接引用状态未知。")));
    summary->setObjectName("privateClonePreflightSummary");summary->setTextFormat(Qt::PlainText);summary->setWordWrap(true);l->addWidget(summary);
    auto *back=button(tr("返回原输入（不自动克隆）"));back->setObjectName("privateClonePreflightReturn");l->addWidget(back);connect(back,&QPushButton::clicked,&d,&QDialog::accept);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||!privateClonePreflightReceipt_||privateClonePreflightNav_!=nav||generation_!=gen||repo_.repo_id()!=privateCloneDraftRepo_||repo_.tree_id()!=privateCloneDraftTree_||privateClonePreflightReceipt_->SerializeAsString()!=value.SerializeAsString())return;
    privateClonePreflightReceipt_.reset();openPrivateClone();
}
