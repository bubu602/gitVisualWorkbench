// GD004 candidate-only session; it never touches live stagedList or CommitReview.
std::optional<QByteArray> MainWindow::privateSquashPhysical(const gitdock::v1::PrivateSquashQuery &q) const{
#ifdef Q_OS_LINUX
    if(!q.explicitly_prepare()||!q.has_direction()||!q.direction().native_observation().empty()||q.tree_id()!=repo_.tree_id())return {};
    using namespace PatchSelectedInput;
    const QString metadata=qs(repo_.git_dir());
    auto sample=[&]()->std::optional<QByteArray>{
        const auto direction=mergeDirectionPhysical(q.direction(),q.left_oid(),q.right_oid());const auto root=readDirectory(metadata);
        if(!direction||!root)return {};
        auto unlocked=[&]{for(const auto &name:{QStringLiteral("HEAD.lock"),QStringLiteral("packed-refs.lock"),QStringLiteral("index.lock"),QStringLiteral("config.lock"),QStringLiteral("MERGE_HEAD"),QStringLiteral("REBASE_HEAD"),QStringLiteral("CHERRY_PICK_HEAD"),QStringLiteral("REVERT_HEAD"),QStringLiteral("rebase-merge"),QStringLiteral("rebase-apply"),QStringLiteral("sequencer"),QStringLiteral("BISECT_START"),qs(q.direction().source_ref())+".lock",qs(q.direction().target_ref())+".lock"}){
            QFileInfo file(QDir(metadata).filePath(name));if(file.exists()||file.isSymLink())return false;
        }return true;};
        if(!unlocked())return {};
        QCryptographicHash hash(QCryptographicHash::Sha256);hash.addData(*direction);hash.addData(root->identity);
        for(const auto &name:{QStringLiteral("config"),QStringLiteral("index")}){
            const auto path=QDir(metadata).filePath(name);
            const auto file=read(path,path,ReadPolicy{limit,false,metadata,root->identity});
            if(!file)return {};hash.addData(QByteArray::number(file->identity.size())+':');hash.addData(file->identity);hash.addData(QCryptographicHash::hash(file->bytes,QCryptographicHash::Sha256));
        }
        const auto after=readDirectory(metadata);const auto dirAfter=mergeDirectionPhysical(q.direction(),q.left_oid(),q.right_oid());
        if(!after||after->identity!=root->identity||!dirAfter||*dirAfter!=*direction||!unlocked())return {};
        return hash.result();
    };
    const auto a=sample(),b=sample();if(a&&b&&*a==*b)return a;
#else
    Q_UNUSED(q);
#endif
    return {};
}
bool MainWindow::privateSquashCurrent(const Job &job,bool requireGeneration)const{
    if(job.kind!=Kind::PrivateSquash||!job.privateSquashPresentation||!job.request.has_private_squash()||!hasRepo_||pending_||!core_.ready()||!handshaken_||
        pages_->currentWidget()!=historyPage_||(requireGeneration&&job.request.generation()!=generation_))return false;
    const auto &scope=*job.privateSquashPresentation;
    if(scope.navigation!=privateSquashNavigation_||scope.repository!=repo_.repo_id()||scope.tree!=repo_.tree_id()||scope.root!=repo_.root()||scope.git!=repo_.git_dir()||scope.common!=repo_.common_dir())return false;
    const auto physical=privateSquashPhysical(job.request.private_squash());return physical&&*physical==scope.physical;
}
bool MainWindow::privateSquashStatusOwns(const Job &job)const{
    return job.privateSquashPresentation&&job.privateSquashPresentation->statusEpoch==privateSquashStatusEpoch_&&
        (status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…"));
}
bool MainWindow::privateSquashCancelAck(const gitdock::v1::Response &r)const{
    if(!active_||!active_->privateSquashPresentation||!cancelSent_||!privateSquashCurrent(*active_,false)||!privateSquashStatusOwns(*active_))return false;
    const auto &s=*active_->privateSquashPresentation;
    return r.request_id()==id_&&r.request_id()==s.cancelId&&r.request_id()==active_->request.request_id()+1&&r.generation()==generation_&&
        r.generation()==s.cancelGeneration&&status_->text()==tr("取消已请求，等待核心确认…");
}
void MainWindow::completePrivateSquash(const Job &job,const gitdock::v1::Response &r,bool current){
    const bool matched=r.request_id()==job.request.request_id()&&r.generation()==job.request.generation();
    const bool owns=privateSquashStatusOwns(job);
    if(!matched||!owns||!current||!privateSquashCurrent(job)){
        if(matched&&owns&&!pending_)setStatus(tr("原私有压缩核验已结束；未提供旧候选。"));
        return;
    }
    if(r.has_failure()){setStatus(tr("私有压缩没有生成可核验候选；请重新检查选择。"));return;}
    if(!r.has_private_squash()){setStatus(tr("私有压缩响应异常；未提供候选。"));return;}
    showPrivateSquashPending(job,r.private_squash());
}
void MainWindow::showPrivateSquashPending(const Job &job,const gitdock::v1::PrivateSquashCandidate &value){
    using namespace gitdock::v1;
    const auto &q=job.request.private_squash();const auto len=repo_.object_format()=="sha256"?64u:40u;
    auto oid=[len](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    auto valid=[&]{
        if(!value.has_query()||value.query().SerializeAsString()!=q.SerializeAsString()||!value.has_observed_direction()||
           value.observed_direction().source_ref()!=q.direction().source_ref()||value.observed_direction().target_ref()!=q.direction().target_ref()||
           value.observed_direction().native_observation().size()!=32||!value.private_index_verified()||!value.source_rechecked()||
           !oid(value.base_oid())||value.base_oid()==q.right_oid()||!oid(value.result_tree_oid())||
           value.stage_zero_count()>2000||value.changes_size()<1||value.changes_size()>200||value.file_proofs_size()!=value.changes_size())return false;
        QSet<QByteArray> paths;
        auto side=[&](const std::string &id,uint32_t mode,uint64_t size){return id.empty()?mode==0&&size==0:oid(id)&&(mode==0100644||mode==0100755)&&size<=2*1024*1024;};
        for(int i=0;i<value.changes_size();++i){
            const auto &entry=value.changes(i);const auto &p=value.file_proofs(i);const QByteArray key=QByteArray::fromStdString(entry.path_key());
            if(key.isEmpty()||key.size()>4096||key.contains('\0')||paths.contains(key)||entry.path_key()!=p.path_key()||
                !side(p.left_blob_oid(),p.left_mode(),p.left_bytes())||!side(p.result_blob_oid(),p.result_mode(),p.result_bytes()))return false;
            paths.insert(key);
            const bool old=!p.left_blob_oid().empty(),fresh=!p.result_blob_oid().empty();
            if(entry.kind()==MERGE_CHANGE_ADDED){if(old||!fresh)return false;}
            else if(entry.kind()==MERGE_CHANGE_DELETED){if(!old||fresh)return false;}
            else if(entry.kind()==MERGE_CHANGE_MODIFIED){if(!old||!fresh||(p.left_blob_oid()==p.result_blob_oid()&&p.left_mode()==p.result_mode()))return false;}
            else return false;
        }
        return true;
    };
    if(!valid()||!privateSquashCurrent(job)){setStatus(tr("私有压缩结果无法核验；未进入提交草稿。"));return;}
    QDialog d(this);d.setObjectName("privateSquashPendingGd023");d.setWindowTitle(tr("GD-023 · 提交更改（私有压缩待提交候选）"));d.resize(1000,660);auto *l=column(&d,16);
    auto *scope=label(tr("来源 %1 · %2\n目标 %3 · %4\n核验后的私有树 %5 · %6 个阶段 0 项")
        .arg(qs(q.direction().source_ref()),qs(q.right_oid()),qs(q.direction().target_ref()),qs(q.left_oid()),qs(value.result_tree_oid())).arg(value.stage_zero_count()),"info");
    scope->setObjectName("privateSquashScope");scope->setTextFormat(Qt::PlainText);l->addWidget(scope);
    auto *paths=new QTableWidget(value.changes_size(),4,&d);paths->setObjectName("privateSquashPendingPaths");paths->setHorizontalHeaderLabels({tr("路径"),tr("状态"),tr("旧对象"),tr("私有结果对象")});paths->setEditTriggers(QAbstractItemView::NoEditTriggers);
    for(int i=0;i<value.changes_size();++i){const auto &e=value.changes(i);const auto &p=value.file_proofs(i);const QStringList fields{qs(e.display_path()),e.kind()==MERGE_CHANGE_ADDED?tr("新增"):e.kind()==MERGE_CHANGE_DELETED?tr("删除"):tr("修改"),qs(p.left_blob_oid()),qs(p.result_blob_oid())};for(int j=0;j<fields.size();++j)paths->setItem(i,j,new QTableWidgetItem(fields[j]));}
    paths->horizontalHeader()->setStretchLastSection(true);l->addWidget(paths,1);
    auto *message=new QPlainTextEdit(&d);message->setObjectName("privateSquashMessage");message->setPlaceholderText(tr("编辑私有待提交说明（不提交）"));l->addWidget(message);
    auto *note=label(tr("实际隔离索引已经过 read-tree、阶段 0 清单和 write-tree 核验。临时对象与索引已释放；源 HEAD、索引和工作区未被本操作修改。此草稿不可作为正式提交的凭据。"),"info");note->setWordWrap(true);l->addWidget(note);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *write=blocked(tr("提交到源仓库（未开放）"));write->setObjectName("privateSquashWriteBlocked");buttons->addButton(write,QDialogButtonBox::ActionRole);l->addWidget(buttons);
    connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    connect(message,&QPlainTextEdit::textChanged,&d,[message]{if(message->toPlainText().toUtf8().size()>4096){QSignalBlocker block(message);message->setPlainText({});}});
    QTimer guard(&d);guard.setInterval(150);connect(&guard,&QTimer::timeout,&d,[&]{if(!privateSquashCurrent(job))d.reject();});guard.start();
    setStatus(tr("私有压缩已核验；仅提供 GD-023 待提交说明编辑，不修改源仓库。"));const auto epoch=privateSquashStatusEpoch_;
    d.exec();guard.stop();
    if(privateSquashStatusEpoch_==epoch&&!privateSquashCurrent(job))setStatus(tr("原私有压缩候选已失效；请重新选择。"));
}
