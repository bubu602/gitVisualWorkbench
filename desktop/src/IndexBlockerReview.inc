namespace {
using IndexBlockers=google::protobuf::RepeatedPtrField<gitdock::v1::IndexPreflightBlocker>;
bool objectReviewHex(const std::string &s,size_t n){return s.size()==n&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;}
bool exactIndexBlockerRows(const IndexBlockers &rows,const std::string &snapshot,const std::string &identity,size_t len){
    using namespace gitdock::v1;
    if(rows.empty()||rows.size()>512||!objectReviewHex(snapshot,64)||!objectReviewHex(identity,64))return false;
    IndexInspectResult inventory;inventory.set_index_present(true);inventory.set_snapshot_id(snapshot);inventory.set_index_identity(identity);
    for(const auto &b:rows){
        if(!b.has_row())return false;const auto &row=b.row();
        const bool unresolved=std::any_of(row.stages().begin(),row.stages().end(),[](const auto &s){return s.stage()!=0;});
        if((b.reason()!=INDEX_PREFLIGHT_UNMERGED&&b.reason()!=INDEX_PREFLIGHT_SPECIAL_OR_FLAGS)||unresolved!=(b.reason()==INDEX_PREFLIGHT_UNMERGED))return false;
        *inventory.add_rows()=row;
    }
    return exactIndexInventory(inventory,len);
}
bool exactPrivateExportOutput(const gitdock::v1::PrivateExportResult &v,size_t len){
    const auto &q=v.selection();if(!v.private_only()||!q.confirm_private()||q.external_destination()||q.auto_open()||!v.blockers().empty()||!v.conflicts().empty())return false;
    if(q.mode()=="blob"&&v.observed_object_type()!="blob")return false;
    if(q.mode()=="index"&&!v.observed_object_type().empty())return false;
    if(v.status()!="private_exported")return (v.status()=="index_absent"||v.status()=="empty")&&!v.private_output_verified()&&v.output_path().empty()&&v.rows().empty();
    if(!v.private_output_verified()||v.output_path().empty()||v.rows_size()<1||v.rows_size()>128)return false;
    QSet<QByteArray> seen,requested;
    for(const auto &p:q.paths())requested.insert(QByteArray::fromStdString(p));
    quint64 total=0;for(const auto &row:v.rows()){
        const auto path=QByteArray::fromStdString(row.path_key());if(path.isEmpty()||path.size()>4096||path.contains('\0')||seen.contains(path)||!row.readback_verified()||
            !objectReviewHex(row.oid(),len)||!objectReviewHex(row.sha256(),64)||(row.mode()!=0100644&&row.mode()!=0100755)||row.size()>4*1024*1024)return false;
        for(const auto &part:path.split('/'))if(part.isEmpty()||part=="."||part=="..")return false;
        total+=row.size();if(total>16*1024*1024)return false;seen.insert(path);
        if(q.mode()=="blob"){
            if(v.rows_size()!=1||path!="blob.bin"||row.oid()!=q.blob_oid()||!v.index_identity().empty()||!v.snapshot_id().empty())return false;
        }else if(q.mode()=="index"){
            if(!objectReviewHex(v.snapshot_id(),64)||!objectReviewHex(v.index_identity(),64)||(!q.all()&&!requested.contains(path)))return false;
        }else return false;
    }
    return q.mode()!="index"||q.all()||seen==requested;
}
}
void MainWindow::showIndexBlockers(const std::string &tree,const std::string &snapshot,const std::string &identity,const google::protobuf::RepeatedPtrField<gitdock::v1::IndexPreflightBlocker> &rows,bool treeWrite){
    using namespace gitdock::v1;const auto gen=generation_;QDialog d(this);d.setObjectName("indexBlockerDialog");d.setWindowTitle(treeWrite?tr("保存索引树 · 冲突阻止"):tr("导出索引文件 · 预检阻止"));d.resize(970,560);auto *l=column(&d);
    auto *status=label(treeWrite?tr("存在未合并项；未执行树写入，未生成树，不进入提交或引用更新。请先复核选中冲突路径。"):tr("存在未合并或特殊索引项；此次选区全部停止，未生成任何临时输出（包括正常同批文件）。外部目录和真实工作区不是允许的输出目标。"),"info");
    status->setObjectName(treeWrite?"indexObjectStatus":"privateExportStatus");l->addWidget(status);
    auto *table=new QTableWidget(rows.size(),3,&d);table->setObjectName("indexBlockerRows");table->setHorizontalHeaderLabels({tr("实际阻止路径"),tr("索引阶段"),tr("原因")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);table->horizontalHeader()->setStretchLastSection(true);
    for(int i=0;i<rows.size();++i){
        const auto &b=rows.Get(i);const auto &row=b.row();QStringList stages;for(const auto &s:row.stages())stages<<QString::number(s.stage());const auto raw=QByteArray::fromStdString(row.path_key());const auto name=qs(row.display_path());
        auto *path=new QTableWidgetItem(name);path->setToolTip(name);
        // Only an exactly displayed path is actionable, not an ambiguous
        // lossy or redacted display string.
        if(b.reason()==INDEX_PREFLIGHT_UNMERGED&&QString::fromUtf8(raw)==name&&name.toUtf8()==raw)path->setData(Qt::UserRole,raw);
        table->setItem(i,0,path);table->setItem(i,1,new QTableWidgetItem(stages.join(", ")));
        auto *reason=new QTableWidgetItem(b.reason()==INDEX_PREFLIGHT_UNMERGED?tr("未合并 · 缺失阶段不等于空文件"):tr("特殊类型或索引标志 · 不可按普通文件输出"));reason->setForeground(Qt::red);table->setItem(i,2,reason);
    }l->addWidget(table,1);
    auto *review=button(tr("复核所选未合并路径"));review->setObjectName("indexBlockerConflictRun");review->setEnabled(false);l->addWidget(review);
    QByteArray chosen;connect(table,&QTableWidget::currentCellChanged,&d,[&](int row,int,int,int){auto *item=row<0?nullptr:table->item(row,0);chosen=item?item->data(Qt::UserRole).toByteArray():QByteArray();review->setEnabled(!chosen.isEmpty());});
    bool inspect=false;connect(review,&QPushButton::clicked,&d,[&]{if(review->isEnabled()){inspect=true;d.accept();}});
    auto *write=blocked(treeWrite?tr("保存树 / 生成提交（未开放）"):tr("导出 / 覆盖（已阻止）"));write->setObjectName("indexBlockerOperationBlocked");l->addWidget(write);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()==QDialog::Accepted&&inspect&&!chosen.isEmpty()&&hasRepo_&&!active_&&gen==generation_&&tree==repo_.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request r;auto *q=r.mutable_index_conflict();q->set_tree_id(tree);q->set_snapshot_id(snapshot);q->set_expected_index_identity(identity);q->set_path_key(chosen.constData(),chosen.size());queue({Kind::IndexConflict,std::move(r)});
    }
}
void MainWindow::showIndexTreeConflict(const gitdock::v1::IndexObjectResult &v){
    using namespace gitdock::v1;const auto len=repo_.object_format()=="sha256"?64u:40u;
    if(!v.private_only()||v.selection().mode()!="write_tree"||v.status()!="conflict"||!v.tree_oid().empty()||v.selection().production_write()||v.selection().sync_worktree()||
        !exactIndexBlockerRows(v.blockers(),v.snapshot_id(),v.index_identity(),len)){offline(tr("索引树阻止回执不一致"));return;}
    // The blocker list must correspond to every actual unresolved path in
    // the same copied index catalog, never a second guessed selection.
    IndexInspectResult inventory;inventory.set_index_present(true);inventory.set_snapshot_id(v.snapshot_id());inventory.set_index_identity(v.index_identity());
    int blockedCount=0;for(const auto &row:v.rows()){
        *inventory.add_rows()=row;
        if(std::any_of(row.stages().begin(),row.stages().end(),[](const auto &s){return s.stage()!=0;})){
            ++blockedCount;const bool exact=std::any_of(v.blockers().begin(),v.blockers().end(),[&](const auto &b){return b.reason()==INDEX_PREFLIGHT_UNMERGED&&b.row().SerializeAsString()==row.SerializeAsString();});
            if(!exact){offline(tr("未合并路径与索引树阻止回执不一致"));return;}
        }
    }
    if(blockedCount!=v.blockers_size()||!exactIndexInventory(inventory,len)){offline(tr("索引树阻止路径不完整"));return;}
    showIndexBlockers(v.selection().tree_id(),v.snapshot_id(),v.index_identity(),v.blockers(),true);
}
void MainWindow::showPrivateExportBlocked(const gitdock::v1::PrivateExportResult &v){
    const auto len=repo_.object_format()=="sha256"?64u:40u;const auto &q=v.selection();
    if(!v.private_only()||!q.confirm_private()||q.external_destination()||q.auto_open()||q.mode()!="index"||v.status()!="blocked_special_or_conflict"||
        !v.output_path().empty()||!v.rows().empty()||v.private_output_verified()||v.conflicts_size()!=v.blockers_size()||
        !exactIndexBlockerRows(v.blockers(),v.snapshot_id(),v.index_identity(),len)){offline(tr("私有导出阻止回执不一致"));return;}
    for(int i=0;i<v.blockers_size();++i){const auto &row=v.blockers(i).row();
        if(v.conflicts(i)!=row.display_path()||(!q.all()&&std::find(q.paths().begin(),q.paths().end(),row.path_key())==q.paths().end())){
            offline(tr("私有导出阻止路径超出所选范围"));return;
        }
    }
    showIndexBlockers(q.tree_id(),v.snapshot_id(),v.index_identity(),v.blockers(),false);
}
