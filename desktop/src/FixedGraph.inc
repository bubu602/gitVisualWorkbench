// Included by MainWindow.cpp: keeps the two read-only graph surfaces together.
void MainWindow::queryFixedGraph(bool tracking){
    if(!hasRepo_||active_)return;
    if(pages_->currentWidget()!=historyPage_){leavePreview();pages_->setCurrentWidget(historyPage_);}
    const auto tree=repo_.tree_id();const auto gen=generation_;
    auto live=[&]{return hasRepo_&&!active_&&tree==repo_.tree_id()&&gen==generation_&&pages_->currentWidget()==historyPage_;};
    bool ok=false;gitdock::v1::Request r;
    if(tracking){
        QStringList names;
        for(const auto &b:repo_.branches())names<<qs(b.name())+"  "+qs(b.oid());
        if(names.isEmpty())return;
        auto name=QInputDialog::getItem(this,tr("固定本地分支"),tr("选择打开仓库时的分支快照"),names,0,false,&ok);
        if(!ok||!live()||names.count(name)!=1)return;
        const auto oid=repo_.branches(names.indexOf(name)).oid();
        auto ref=QInputDialog::getText(this,tr("本地跟踪引用"),tr("输入完整本地跟踪引用，不会联系远端"),QLineEdit::Normal,"refs/remotes/origin/main",&ok);
        if(!ok||!live())return;
        auto *q=r.mutable_tracking_draft();q->set_tree_id(tree);q->set_local_oid(oid);q->set_remote_ref(utf8(ref));
        queue({Kind::TrackingDraft,std::move(r)});return;
    }
    QStringList ids;auto rows=history_->selectionModel()->selectedRows();
    std::sort(rows.begin(),rows.end(),[](const QModelIndex &a,const QModelIndex &b){return a.row()<b.row();});
    for(const auto &row:rows)if(auto rev=model_.revision(row.row()))ids<<qs(rev->oid());
    if(ids.size()!=2){
        if(ids.isEmpty()&&!detailOid_.isEmpty())ids<<detailOid_;
        auto input=QInputDialog::getMultiLineText(this,tr("比较共同祖先"),tr("每行一个完整提交 ID，共两行"),ids.join('\n'),&ok);
        if(!ok||!live())return;
        ids=input.trimmed().split('\n');
    }
    if(ids.size()!=2){setStatus(tr("需要两个完整提交 ID。"));return;}
    auto *q=r.mutable_commit_ancestors();q->set_tree_id(tree);q->set_left_oid(utf8(ids[0].trimmed()));q->set_right_oid(utf8(ids[1].trimmed()));
    queue({Kind::CommitAncestors,std::move(r)});
}
void MainWindow::showFixedGraph(const gitdock::v1::Request &request,const gitdock::v1::Response &response){
    auto oid=[this](const std::string &s){return s.size()==(repo_.object_format()=="sha256"?64u:40u)&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    auto invalid=[this]{offline(tr("图查询响应与请求不一致，请重新打开仓库。"));};
    const auto tree=repo_.tree_id();const auto gen=generation_;
    if(request.generation()!=gen||response.generation()!=gen||request.request_id()!=response.request_id()){invalid();return;}
    if(request.has_tracking_draft()){
        const auto &q=request.tracking_draft();const auto &p=response.tracking_draft();
        if(q.tree_id()!=tree||!p.has_query()||q.tree_id()!=p.query().tree_id()||q.local_oid()!=p.query().local_oid()||
           q.remote_ref()!=p.query().remote_ref()||!oid(q.local_oid())||!oid(p.observed_remote_oid())||!oid(p.merge_base_oid())||
           p.ahead()>100000||p.behind()>100000||(p.ahead()==0)!=(q.local_oid()==p.merge_base_oid())||
           (p.behind()==0)!=(p.observed_remote_oid()==p.merge_base_oid())){invalid();return;}
        if(pages_->currentWidget()!=historyPage_)return;
        QMessageBox box(this);box.setWindowTitle(tr("离线跟踪比较"));box.setTextFormat(Qt::PlainText);
        box.setText(tr("本地领先 %1，落后 %2。只比较本地记录，不代表服务器现状。\n本地：%3\n%4：%5\n共同祖先：%6")
            .arg(p.ahead()).arg(p.behind()).arg(qs(q.local_oid()),qs(q.remote_ref()),qs(p.observed_remote_oid()),qs(p.merge_base_oid())));box.exec();return;
    }
    const auto &q=request.commit_ancestors();const auto &p=response.commit_ancestors();
    if(q.tree_id()!=tree||p.tree_id()!=tree||p.left_oid()!=q.left_oid()||p.right_oid()!=q.right_oid()||
       !oid(p.left_oid())||!oid(p.right_oid())||p.merge_bases_size()>32){invalid();return;}
    QStringList ids;for(const auto &v:p.merge_bases()){
        if(!oid(v)||ids.contains(qs(v))){invalid();return;}ids<<qs(v);
    }
    if(pages_->currentWidget()!=historyPage_)return;
    if(ids.isEmpty()){QMessageBox::information(this,tr("共同祖先"),tr("两个提交没有共同祖先。"));return;}
    const auto relation=ids.contains(qs(p.left_oid()))&&ids.contains(qs(p.right_oid()))?tr("两端为同一提交"):ids.contains(qs(p.left_oid()))?tr("左侧是右侧祖先"):ids.contains(qs(p.right_oid()))?tr("右侧是左侧祖先"):tr("两端均不是另一端的祖先");
    bool ok=false;const auto selected=QInputDialog::getItem(this,tr("共同祖先"),tr("%1；共 %2 个最佳共同祖先；确定查看提交详情").arg(relation).arg(ids.size()),ids,0,false,&ok);
    if(ok&&ids.contains(selected)&&hasRepo_&&repo_.tree_id()==tree&&generation_==gen&&pages_->currentWidget()==historyPage_)openListedDetail(selected);
}
