// Explicit selected direct refs are observations only, never execution authority.
const gitdock::v1::MergeDirectionBinding *MainWindow::mergeDirectionOf(const gitdock::v1::Request &r){
    if(r.has_merge_preview()&&r.merge_preview().has_direction())return &r.merge_preview().direction();
    if(r.has_merge_conflict()&&r.merge_conflict().has_direction())return &r.merge_conflict().direction();
    if(r.has_three_way_file()&&r.three_way_file().has_direction())return &r.three_way_file().direction();
    return nullptr;
}
// Rust canonicalize may report a native Windows drive route with the
// verbatim prefix. Normalize only that exact namespace spelling, never UNC,
// a device route, traversal or a different filesystem alias.
std::optional<QString> MainWindow::mergeDirectionLocalPath(QString path,bool windows){
    if(path.isEmpty()||path.size()>8192||path.contains(QChar(u'\0')))return {};
    if(windows){
        path.replace('\\','/');
        if(path.startsWith("//?/"))path=path.mid(4);
        if(path.size()<4||!QRegularExpression("^[A-Za-z]:/").match(path).hasMatch()||path.mid(2).contains(':'))return {};
        // Drive letter case is not a different route; Qt canonical paths
        // use an uppercase drive. All path components remain exact.
        path[0]=path.at(0).toUpper();
        const auto parts=path.mid(3).split('/');
        for(const auto &part:parts){
            if(part.isEmpty()||part=="."||part==".."||part.endsWith('.')||part.endsWith(' ')||part.contains('~')||
               part.contains(QRegularExpression("[<>\"|?*\\x00-\\x1f]")))return {};
            const auto stem=part.section('.',0,0).trimmed().toUpper();
            if(QRegularExpression("^(CON|PRN|AUX|NUL|CONIN\\$|CONOUT\\$|CLOCK\\$|COM[0-9¹²³]|LPT[0-9¹²³])$").match(stem).hasMatch())return {};
        }
    }else{
        if(!path.startsWith('/')||path.startsWith("//")||path.contains('\\'))return {};
        const auto parts=path.mid(1).split('/');
        for(const auto &part:parts)if(part.isEmpty()||part=="."||part=="..")return {};
    }
    return path;
}
std::optional<QByteArray> MainWindow::mergeDirectionPhysical(const gitdock::v1::MergeDirectionBinding &d,const std::string &left,const std::string &right) const{
    using namespace PatchSelectedInput;
    const auto valid=[](const QString &name){
        if(!name.startsWith("refs/heads/")||name.size()>256||name.contains("..")||name.contains("@{"))return false;
        const auto parts=name.mid(11).split('/');if(parts.size()>16)return false;
        for(const auto &part:parts)if(part.isEmpty()||part.startsWith('.')||part.endsWith('.')||part.endsWith(".lock")||!QRegularExpression("^[A-Za-z0-9._-]+$").match(part).hasMatch())return false;
        return true;
    };
    const auto target=qs(d.target_ref()),source=qs(d.source_ref());
#if defined(Q_OS_WIN)
    constexpr bool windows=true;
#else
    constexpr bool windows=false;
#endif
    const auto rootPath=mergeDirectionLocalPath(qs(repo_.root()),windows),metaPath=mergeDirectionLocalPath(qs(repo_.git_dir()),windows);
    if(!rootPath||!metaPath)return {};const auto root=*rootPath,metadata=*metaPath;
    const auto len=repo_.object_format()=="sha256"?64u:40u;
    auto oid=[len](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    if(!hasRepo_||repo_.bare()||repo_.shallow()||repo_.common_dir()!=repo_.git_dir()||metadata!=QDir(root).filePath(".git")||
       target==source||!valid(target)||!valid(source)||!oid(left)||!oid(right)||left==right||repo_.head_ref()!=d.target_ref()||repo_.head_oid()!=left)return {};
    auto known=[&](const std::string &name,const std::string &v){return std::any_of(repo_.branches().begin(),repo_.branches().end(),[&](const auto &b){return b.name()==name&&b.oid()==v;});};
    if(!known(d.target_ref(),left)||!known(d.source_ref(),right))return {};
    auto readOnce=[&]()->std::optional<QByteArray>{
    const auto repoRoot=readDirectory(root),gitRoot=readDirectory(metadata);if(!repoRoot||!gitRoot)return {};
    QCryptographicHash hash(QCryptographicHash::Sha256);auto add=[&](const QByteArray &v){hash.addData(QByteArray::number(v.size())+':');hash.addData(v);};
    add(repoRoot->identity);add(gitRoot->identity);
    const QStringList names={"HEAD",target,source};const QList<QByteArray> values={QByteArray("ref: ")+target.toUtf8()+"\n",QByteArray::fromStdString(left)+"\n",QByteArray::fromStdString(right)+"\n"};
    const ReadPolicy policy{512,false,metadata,gitRoot->identity};
    for(int i=0;i<names.size();++i){
        const auto path=QDir(metadata).filePath(names[i]);const auto parent=readDirectory(QFileInfo(path).absolutePath());
        if(!parent)return {};const auto observed=read(path,path,policy);if(!observed||observed->bytes!=values[i])return {};
        const auto after=readDirectory(parent->canonical);if(!after||after->identity!=parent->identity)return {};
        add(names[i].toUtf8());add(parent->identity);add(observed->identity);add(observed->bytes);
    }
    const auto reopened=readDirectory(metadata),reopenedRepo=readDirectory(root);
    if(!reopened||!reopenedRepo||reopened->identity!=gitRoot->identity||reopenedRepo->identity!=repoRoot->identity)return {};
    return hash.result();
    };
    const auto first=readOnce(),second=readOnce();if(!first||!second||*first!=*second)return {};return first;
}
bool MainWindow::mergeDirectionCurrent(const gitdock::v1::MergeDirectionBinding &d,const std::string &left,const std::string &right) const{
    if(!mergeDirection_||!hasRepo_||!handshaken_||!core_.ready()||pending_||pages_->currentWidget()!=historyPage_)return false;
    const auto &v=*mergeDirection_;
    if(v.repository!=repo_.repo_id()||v.tree!=repo_.tree_id()||v.root!=repo_.root()||v.git!=repo_.git_dir()||v.common!=repo_.common_dir()||
       v.navigation!=mergeDirectionNavigation_||v.left!=left||v.right!=right||v.binding.SerializeAsString()!=d.SerializeAsString())return false;
    const auto current=mergeDirectionPhysical(d,left,right);return current&&*current==v.physical;
}
bool MainWindow::mergeDirectionJobCurrent(const Job &job)const{
    const auto *d=mergeDirectionOf(job.request);if(!d)return false;
    const auto &r=job.request;
    return mergeDirectionCurrent(*d,r.has_merge_preview()?r.merge_preview().left_oid():r.has_merge_conflict()?r.merge_conflict().left_oid():r.three_way_file().left_oid(),
        r.has_merge_preview()?r.merge_preview().right_oid():r.has_merge_conflict()?r.merge_conflict().right_oid():r.three_way_file().right_oid());
}
bool MainWindow::mergeDirectionStatusOwns(const Job &job)const{
    return job.mergeDirectionStatusEpoch==mergeDirectionStatusEpoch_&&
        (status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…"));
}
void MainWindow::retireMergeDirection(){
    mergeDirection_.reset();setStatus(tr("原选择的合并方向已失效；请重新打开仓库并重新预览。未应用旧结果。"));
}
void MainWindow::guardMergeDirectionModal(QDialog &dialog,const gitdock::v1::MergeDirectionBinding &bound,const std::string &left,const std::string &right){
    auto *timer=new QTimer(&dialog);timer->setInterval(350);
    connect(timer,&QTimer::timeout,&dialog,[this,&dialog,bound,left,right]{
        if(!mergeDirectionCurrent(bound,left,right)){
            if(mergeDirection_&&mergeDirection_->binding.SerializeAsString()==bound.SerializeAsString())retireMergeDirection();
            dialog.reject();
        }
    });timer->start();
}
void MainWindow::completeMergeDirection(const Job &job,const gitdock::v1::Response &r,bool current){
    const auto *d=mergeDirectionOf(job.request);if(!d)return;
    const auto &request=job.request;
    const auto left=request.has_merge_preview()?request.merge_preview().left_oid():request.has_merge_conflict()?request.merge_conflict().left_oid():request.three_way_file().left_oid();
    const auto right=request.has_merge_preview()?request.merge_preview().right_oid():request.has_merge_conflict()?request.merge_conflict().right_oid():request.three_way_file().right_oid();
    const bool owner=mergeDirectionStatusOwns(job);
    if(!current||!owner||!mergeDirectionCurrent(*d,left,right)||(reuseReviewJob(job)&&(!reuseReviewViewOwns(job)||!reuseReviewStatusOwns(job)))){
        if(mergeDirection_&&mergeDirection_->binding.SerializeAsString()==d->SerializeAsString()){
            if(owner&&!pending_)retireMergeDirection();else mergeDirection_.reset();
        }return;
    }
    if(r.has_failure()){retireMergeDirection();return;}
    if(request.has_merge_preview()&&r.has_merge_preview()){
        const auto &v=r.merge_preview();const auto &binding=v.direction();
        if(v.has_direction()&&v.tree_id()==request.merge_preview().tree_id()&&v.left_oid()==left&&v.right_oid()==right&&
           binding.target_ref()==d->target_ref()&&binding.source_ref()==d->source_ref()&&binding.native_observation().size()==32&&
           (d->native_observation().empty()||binding.native_observation()==d->native_observation())){
            mergeDirection_->binding=binding;showMergePreview(v,job.mergeDraftMode);return;
        }
    }else if(request.has_merge_conflict()&&r.has_merge_conflict()){
        const auto &v=r.merge_conflict();const auto &q=request.merge_conflict();
        if(v.has_direction()&&v.direction().SerializeAsString()==d->SerializeAsString()&&v.tree_id()==q.tree_id()&&v.left_oid()==left&&v.right_oid()==right&&v.base_oid()==q.base_oid()&&v.path_key()==q.path_key()&&v.offset()==q.offset()){
            showMergeConflict(v,request.request_id(),request.generation());return;
        }
    }else if(request.has_three_way_file()&&r.has_three_way_file()&&r.three_way_file().has_query()&&r.three_way_file().query().SerializeAsString()==request.three_way_file().SerializeAsString()){
        showThreeWayFile(request.three_way_file(),r.three_way_file());return;
    }
    retireMergeDirection();
}
