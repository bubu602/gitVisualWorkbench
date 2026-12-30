void MainWindow::openPrivateClone(){
    if(!hasRepo_||active_)return;leavePreview();pages_->setCurrentWidget(historyPage_);const auto tree=repo_.tree_id();const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("GD-011 克隆仓库 · 私有本地候选"));d.resize(720,350);auto *l=column(&d);
    l->addWidget(label(tr("从当前可信仓库的明确本地分支生成独立对象包并实际克隆、检出到全新应用自有临时目录。不会访问网络、现有目标、子模块或未提交内容。")));
    auto *branch=new QComboBox;branch->setObjectName("privateCloneBranch");for(const auto &b:repo_.branches()){const auto n=qs(b.name());if(n.startsWith("refs/heads/"))branch->addItem(n.mid(11));}
    if(!repo_.head_ref().empty()){const auto n=qs(repo_.head_ref());if(n.startsWith("refs/heads/")&&branch->findText(n.mid(11))<0)branch->addItem(n.mid(11));}
    l->addWidget(label(tr("指定本地分支")));l->addWidget(branch);
    auto *remote=new QCheckBox(tr("网络地址与认证（未开放）"));remote->setEnabled(false);l->addWidget(remote);
    auto *modules=new QCheckBox(tr("递归子模块（未开放）"));modules->setEnabled(false);l->addWidget(modules);
    auto *consent=new QCheckBox(tr("明确创建仅本次会话保留的全新私有本地克隆"));consent->setObjectName("privateCloneConsent");l->addWidget(consent);
    auto *go=button(tr("实际私有克隆"));go->setObjectName("privateCloneGo");go->setEnabled(false);auto *close=button(tr("取消"));l->addWidget(go);l->addWidget(close);
    connect(consent,&QCheckBox::toggled,&d,[&](bool v){go->setEnabled(v&&branch->count()>0);});connect(go,&QPushButton::clicked,&d,&QDialog::accept);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!consent->isChecked()||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *v=r.mutable_private_clone();v->set_tree_id(tree);v->set_branch(utf8(branch->currentText()));v->set_confirm_private(true);queue({Kind::PrivateClone,std::move(r)});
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
