// GD118 local source only. A selected role is a fixed isolated native var
// check, not the actual environment identity. The email remains masked.
void MainWindow::openIdentityVariableReview(){
    if(!hasRepo_||active_||identityVariableSink_)return;
    leavePreview();pages_->setCurrentWidget(historyPage_);
    const auto tree=repo_.tree_id();
    QDialog dlg(this);dlg.setObjectName("identityVariableReviewDialog");dlg.setWindowTitle(tr("Git 逻辑变量 · 所选身份"));dlg.resize(890,490);auto *l=column(&dlg,16);
    l->addWidget(label(tr("直接仓库配置，不展开包含配置、全局设置或环境覆盖。不执行提交、不写设置，邮箱原值隐藏。"),"info"));
    auto *role=new QComboBox;role->setObjectName("identityVariableRole");role->addItem(tr("作者 · GIT_AUTHOR_IDENT"),"author");role->addItem(tr("提交者 · GIT_COMMITTER_IDENT"),"committer");l->addWidget(role);
    auto *state=label(tr("尚未读取所选身份。"),"info");state->setObjectName("identityVariableStatus");state->setTextFormat(Qt::PlainText);l->addWidget(state);
    auto *table=new QTableWidget(0,3);table->setObjectName("identityVariableRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("字段"),tr("内容"),tr("来源")});table->verticalHeader()->hide();table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);table->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);table->horizontalHeader()->setSectionResizeMode(2,QHeaderView::ResizeToContents);l->addWidget(table,1);
    auto *actions=new QHBoxLayout;l->addLayout(actions);auto *settings=button(tr("进入仓库配置与身份"));settings->setObjectName("identityVariableSettings");actions->addWidget(settings);actions->addStretch();auto *close=button(tr("关闭"));actions->addWidget(close);auto *run=button(tr("读取所选身份"),true);run->setObjectName("identityVariableRun");actions->addWidget(run);
    using Q=gitdock::v1::IdentityVariableQuery;using R=gitdock::v1::IdentityVariableResult;
    std::optional<Q> selected;std::optional<R> receipt;quint64 requestGeneration=0;
    const auto form=[&]{Q q;q.set_tree_id(tree);q.set_role(utf8(role->currentData().toString()));return q;};
    const auto current=[&]{return hasRepo_&&!active_&&repo_.tree_id()==tree&&pages_->currentWidget()==historyPage_&&selected&&receipt&&requestGeneration==generation_&&form().SerializeAsString()==selected->SerializeAsString();};
    const auto update=[&]{run->setEnabled(hasRepo_&&repo_.tree_id()==tree&&pages_->currentWidget()==historyPage_&&(!active_||active_->kind==Kind::IdentityVariable));settings->setEnabled(current());};
    connect(role,&QComboBox::currentIndexChanged,&dlg,[&]{selected.reset();receipt.reset();requestGeneration=0;table->setRowCount(0);state->setText(tr("身份选择已变化，旧结果失效；请重新读取。"));update();});
    connect(run,&QPushButton::clicked,&dlg,[&]{if(!run->isEnabled()||!hasRepo_||repo_.tree_id()!=tree)return;selected=form();receipt.reset();requestGeneration=generation_+1;table->setRowCount(0);state->setText(tr("正在读取所选角色；可以更换角色。"));gitdock::v1::Request r;*r.mutable_identity_variable()=*selected;queue({Kind::IdentityVariable,std::move(r)});update();});
    identityVariableSink_=[&](const Q&q,const R*v,const QString &error){
        if(!selected||requestGeneration!=generation_||q.SerializeAsString()!=selected->SerializeAsString()||form().SerializeAsString()!=q.SerializeAsString()||!hasRepo_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        receipt.reset();table->setRowCount(0);
        if(!v){state->setText(tr("查询未完成：%1").arg(error));update();return;}
        const bool verified=v->status()=="local_pair_verified",invalid=v->status()=="local_pair_invalid",missing=v->status()=="missing",ambiguous=v->status()=="ambiguous";
        if(v->tree_id()!=tree||v->role()!=q.role()||v->effective_available()||v->native_local_check()!=verified||(!verified&&!invalid&&!missing&&!ambiguous)||((verified||invalid)&&(v->name_count()!=1||v->email_count()!=1||!v->email_configured()))||(v->name_count()!=1&&!v->display_name().empty())||(v->email_count()!=1&&v->email_configured())){
            state->setText(tr("实际身份响应与当前选择不一致；未展示。"));update();return;
        }
        receipt=*v;const auto roleName=q.role()=="author"?tr("作者"):tr("提交者");
        state->setText(tr("%1 · %2；实际生效身份未知%3").arg(roleName,verified?tr("本地身份对通过隔离原生校验"):invalid?tr("本地身份对未通过隔离校验"):missing?tr("本地身份缺少必要配置"):tr("本地身份配置重复"),v->include_present()?tr("（包含配置未展开）"):QString()));
        const QStringList fields={tr("姓名"),tr("邮箱"),tr("有效身份")};
        const QStringList values={v->name_count()>1?tr("重复，未披露单值"):v->display_name().empty()?tr("缺少"):qs(v->display_name()),v->email_count()>1?tr("重复，未披露单值"):v->email_configured()?tr("已配置（原值隐藏）"):tr("缺少"),tr("未知（未读取）")};
        const QStringList sources={tr("直接 user.name"),tr("直接 user.email"),tr("未读取环境和外部配置")};
        table->setRowCount(3);for(int i=0;i<3;++i)for(int j=0;j<3;++j){const auto text=j==0?fields[i]:j==1?values[i]:sources[i];auto *item=new QTableWidgetItem(text);item->setToolTip(QStringLiteral("<qt>%1</qt>").arg(text.toHtmlEscaped()));item->setData(Qt::AccessibleTextRole,text);table->setItem(i,j,item);}
        update();
    };
    connect(settings,&QPushButton::clicked,&dlg,[&]{if(current())dlg.accept();});connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);update();
    const auto outcome=dlg.exec();const bool enter=outcome==QDialog::Accepted&&current();identityVariableSink_={};
    if(active_&&active_->kind==Kind::IdentityVariable){if(pending_&&pending_->kind==Kind::IdentityVariable)pending_.reset();++generation_;cancelActive();}
    if(enter&&!active_&&hasRepo_&&repo_.tree_id()==tree&&pages_->currentWidget()==historyPage_)localConfig_->click();
}
