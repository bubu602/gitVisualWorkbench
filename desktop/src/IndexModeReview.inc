namespace {
bool exactIndexInventory(const gitdock::v1::IndexInspectResult &v,size_t len){
    auto hex=[](const std::string &s,size_t n){return s.size()==n&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    if(!v.index_present())return v.rows().empty()&&v.snapshot_id().empty()&&v.index_identity().empty();
    if(!hex(v.snapshot_id(),64)||!hex(v.index_identity(),64)||v.rows_size()>512)return false;
    QSet<QByteArray> paths;
    for(const auto &r:v.rows()){
        const auto path=QByteArray::fromStdString(r.path_key());if(path.isEmpty()||path.size()>4096||path.contains('\0')||paths.contains(path)||r.stages_size()<1||r.stages_size()>3)return false;
        for(const auto &seg:path.split('/'))if(seg.isEmpty()||seg=="."||seg=="..")return false;
        paths.insert(path);
        const bool normal=r.stages(0).stage()==0;
        if((normal&&r.stages_size()!=1)||(v.conflicts_only()&&normal))return false;
        unsigned previous=0;
        for(int i=0;i<r.stages_size();++i){const auto &s=r.stages(i);
            if(!hex(s.oid(),len)||s.stage()>3||(normal!=(s.stage()==0))||(i>0&&s.stage()<=previous)||
                (s.mode()!=0100644&&s.mode()!=0100755&&s.mode()!=0120000&&s.mode()!=0160000&&s.mode()!=0040000)||(s.mode()==0040000&&!normal))return false;
            previous=s.stage();
        }
    }
    return true;
}
QString missingIndexMeaning(unsigned stage){
    if(stage==1)return QObject::tr("阶段 1 缺失：没有记录共同祖先版本。可能是两侧分别新增；不能假定存在空基准文件。");
    if(stage==2)return QObject::tr("阶段 2 缺失：该侧没有索引版本。可能是删除或路径变化；不是空文件。");
    return QObject::tr("阶段 3 缺失：该侧没有索引版本。可能是删除或路径变化；不是空文件。");
}
}
void MainWindow::openSelectedIndexMode(const gitdock::v1::IndexInspectResult &v,const QByteArray &key,const QString &display,uint oldMode){
#ifndef Q_OS_LINUX
    Q_UNUSED(v);Q_UNUSED(key);Q_UNUSED(display);Q_UNUSED(oldMode);return;
#else
    if(!hasRepo_||active_||pages_->currentWidget()!=historyPage_||v.tree_id()!=repo_.tree_id()||key.isEmpty()||QString::fromUtf8(key).toUtf8()!=key||QString::fromUtf8(key)!=display)return;
    const auto gen=generation_;const auto tree=repo_.tree_id();
    QDialog d(this);d.setObjectName("indexModeReviewDialog");d.setWindowTitle(tr("所选索引模式 · 实时内容核验"));auto *l=column(&d);
    auto *fixed=label(tr("实际选中路径：%1\n索引内容快照：%2\n原模式：%3").arg(display,qs(v.snapshot_id()),QString::number(oldMode,8)),"info");fixed->setObjectName("indexModeSelectedPath");l->addWidget(fixed);
    auto *mode=new QCheckBox(tr("设置可执行位"),&d);mode->setObjectName("indexModeExecutable");mode->setChecked(oldMode==0100644);l->addWidget(mode);
    auto *consent=new QCheckBox(tr("明确同意仅读取此普通文件的原始字节，计算标识并与索引比较（不执行过滤器）"),&d);consent->setObjectName("indexModeLiveConsent");l->addWidget(consent);
    l->addWidget(label(tr("若工作文件内容与索引不同，停止模式候选，先刷新并处理差异。即使相同，也仅构建私有模式候选，不写真实索引或工作文件。")));
    auto *run=button(tr("核验选中文件并模拟模式"));run->setObjectName("indexModeReviewRun");run->setEnabled(false);l->addWidget(run);connect(consent,&QCheckBox::toggled,run,&QPushButton::setEnabled);connect(run,&QPushButton::clicked,&d,&QDialog::accept);
    auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!consent->isChecked()||!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_index_object();q->set_tree_id(tree);q->set_mode("chmod");q->set_path_key(key.constData(),key.size());q->set_executable(mode->isChecked());q->set_expected_snapshot(v.snapshot_id());q->set_expected_index_identity(v.index_identity());q->set_explicitly_verify_live(true);queue({Kind::IndexObject,std::move(r)});
#endif
}
void MainWindow::showGuardedIndexMode(const gitdock::v1::IndexObjectResult &v){
    const auto &q=v.selection();const auto len=repo_.object_format()=="sha256"?64u:40u;auto valid=[len](const std::string &id){return id.size()==len&&id.find_first_not_of("0123456789abcdef")==std::string::npos&&id.find_first_not_of('0')!=std::string::npos;};
    const bool matches=v.status()=="mode_simulated_live_verified",blockedState=v.status()=="mode_blocked_live_differs";
    if(!v.private_only()||!q.explicitly_verify_live()||q.mode()!="chmod"||!v.live_raw_verified()||v.live_bytes()>4*1024*1024||!valid(v.content_oid())||!valid(v.live_oid())||
        (!matches&&!blockedState)||matches!=(v.live_oid()==v.content_oid())||matches!=v.private_mode_candidate_verified()||q.expected_snapshot()!=v.snapshot_id()||q.expected_index_identity().size()!=64||q.expected_index_identity()!=v.index_identity()||
        (v.old_mode()!=0100644&&v.old_mode()!=0100755)||v.new_mode()!=(q.executable()?0100755:0100644)||!v.tree_oid().empty()){offline(tr("模式核验响应不一致，未开放真实写入"));return;}
    bool selected=false;for(const auto &r:v.rows())if(r.path_key()==q.path_key()){
        if(selected||r.stages_size()!=1||r.stages(0).stage()!=0||r.stages(0).oid()!=v.content_oid()||r.stages(0).mode()!=(matches?v.new_mode():v.old_mode())){offline(tr("选中索引项与模式候选不一致"));return;}selected=true;
    }
    if(!selected){offline(tr("模式核验未包含所选原始索引项"));return;}
    const auto gen=generation_;QDialog d(this);d.setWindowTitle(tr("所选索引模式核验结果"));d.resize(920,500);auto *l=column(&d);
    auto *status=label(blockedState?tr("已暂停：实际工作文件内容与索引不同。没有构建模式候选。请先刷新并处理内容差异。"):tr("实际工作内容与索引标识一致。私有索引仅改变选定模式；内容对象标识不变。"),"info");status->setObjectName("indexModeLiveStatus");l->addWidget(status);
    auto *proof=label(tr("所选路径：%1\n索引对象：%2\n实际工作文件原始标识：%3\n原始字节：%4\n原模式：%5 · 拟选模式：%6\n真实索引、工作文件和对象库均未写入。").arg(visiblePath(qs(q.path_key())),qs(v.content_oid()),qs(v.live_oid())).arg(static_cast<qulonglong>(v.live_bytes())).arg(v.old_mode(),0,8).arg(v.new_mode(),0,8));proof->setObjectName("indexModeLiveProof");l->addWidget(proof);
    auto *rows=new QTableWidget(1,4,&d);rows->setObjectName("indexModeCandidateRows");rows->setHorizontalHeaderLabels({tr("所选路径"),tr("原模式"),tr("实际候选模式"),tr("索引内容对象")});rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->horizontalHeader()->setStretchLastSection(true);
    const QStringList values={visiblePath(qs(q.path_key())),QString::number(v.old_mode(),8),QString::number(matches?v.new_mode():v.old_mode(),8),qs(v.content_oid())};for(int i=0;i<4;++i)rows->setItem(0,i,new QTableWidgetItem(values[i]));l->addWidget(rows);
    auto *write=blocked(tr("更新真实索引（未开放）"));write->setObjectName("indexModeWriteBlocked");l->addWidget(write);
    bool refresh=false;auto *again=button(tr("重新读取所选索引并复核"));again->setObjectName("indexModeRefresh");connect(again,&QPushButton::clicked,&d,[&]{refresh=true;d.accept();});l->addWidget(again);auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);d.exec();
    if(refresh&&hasRepo_&&!active_&&gen==generation_&&q.tree_id()==repo_.tree_id()&&pages_->currentWidget()==historyPage_){gitdock::v1::Request r;auto *n=r.mutable_index_inspect();n->set_tree_id(q.tree_id());n->set_path_prefix(q.path_key());queue({Kind::IndexInspect,std::move(r)});}
}
