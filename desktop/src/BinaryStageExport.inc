// GD205-B: two real native conflict observations bracket the existing
// independent private blob export. No obsolete stage exposes a candidate.
bool MainWindow::binaryStageExportCurrent(const BinaryStageExportScope &s)const{
    using namespace gitdock::v1;const auto &v=s.observation;const auto &q=v.query();
    if(!hasRepo_||active_||pending_||!s.page||s.navigation!=binaryStageExportNavigation_||pages_->currentWidget()!=s.page.data()||(s.page.data()!=historyPage_&&s.page.data()!=recoveryPage_)||!v.has_query()||q.tree_id()!=repo_.tree_id()||v.head_oid()!=repo_.head_oid()||q.path_key().empty()||q.snapshot_id().size()!=64||q.choice()!=BINARY_CONFLICT_OBSERVE||!q.expected_binding().empty()||!q.explicit_review()||v.binding().size()!=32||v.sides_size()!=3||!v.source_index_head_rechecked()||v.execution_allowed()||v.candidate_verified()||v.before_conflicts()==0||v.before_conflicts()!=v.after_conflicts()||(s.stage!=2&&s.stage!=3))return false;
    const auto &side=v.sides(int(s.stage)-1);return side.stage()==s.stage&&(side.status()=="verified_binary"||side.status()=="verified_whole")&&queryPageOid(side.oid(),repo_.object_format())&&side.sha256().size()==32&&side.byte_length()<=4u*1024u*1024u&&(side.mode()==0100644||side.mode()==0100755);
}
void MainWindow::binaryStageExportUnavailable(){
    setStatus(tr("原冲突选择或私有回读无法核验；不显示任何成功路径。可能存在应用私有临时副本，关闭仓库后由既有机制清理。请重新读取冲突，不自动重试。"));
}
void MainWindow::queueBinaryStageExportObservation(const BinaryStageExportScope &s,bool after){
    if(!binaryStageExportCurrent(s)||after!=s.privateOutput.has_value()){binaryStageExportUnavailable();return;}
    gitdock::v1::Request r;*r.mutable_binary_conflict()=s.observation.query();
    Job job{after?Kind::BinaryStageExportAfter:Kind::BinaryStageExportVerify,std::move(r)};job.binaryStageExport=s;queue(std::move(job));
}
void MainWindow::completeBinaryStageExportObservation(const BinaryStageExportScope &s,const gitdock::v1::BinaryConflictPreview &v,bool after,bool canceled){
    if(canceled||!binaryStageExportCurrent(s)||after!=s.privateOutput.has_value()||v.SerializeAsString()!=s.observation.SerializeAsString()){binaryStageExportUnavailable();return;}
    if(after){showBinaryStageExportReceipt(s);return;}
    gitdock::v1::Request r;auto *q=r.mutable_private_export();q->set_tree_id(v.query().tree_id());q->set_mode("blob");q->set_blob_oid(v.sides(int(s.stage)-1).oid());q->set_confirm_private(true);
    Job job{Kind::BinaryStageExportCopy,std::move(r)};job.binaryStageExport=s;queue(std::move(job));
}
void MainWindow::completeBinaryStageExportCopy(const BinaryStageExportScope &s,const gitdock::v1::PrivateExportResult &v,bool canceled){
    if(canceled||!binaryStageExportCurrent(s)||s.privateOutput||!v.has_selection()||v.status()!="private_exported"||!exactPrivateExportOutput(v,repo_.object_format()=="sha256"?64u:40u)||v.rows_size()!=1){binaryStageExportUnavailable();return;}
    const auto &side=s.observation.sides(int(s.stage)-1);const auto &q=v.selection();const auto &row=v.rows(0);const auto digest=QByteArray::fromStdString(side.sha256()).toHex().toStdString();
    if(q.tree_id()!=s.observation.query().tree_id()||q.mode()!="blob"||q.blob_oid()!=side.oid()||q.all()||!q.paths().empty()||!q.expected_snapshot().empty()||!q.expected_index_identity().empty()||row.oid()!=side.oid()||row.size()!=side.byte_length()||row.sha256()!=digest||row.mode()!=0100644){binaryStageExportUnavailable();return;}
    auto next=s;next.privateOutput=v;queueBinaryStageExportObservation(next,true);
}
void MainWindow::showBinaryStageExportReceipt(const BinaryStageExportScope &s){
    if(!binaryStageExportCurrent(s)||!s.privateOutput){binaryStageExportUnavailable();return;}
    const auto &v=*s.privateOutput;const auto &side=s.observation.sides(int(s.stage)-1);const auto &row=v.rows(0);const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("冲突原始阶段 · 私有临时副本"));d.setObjectName("binaryStageExportReceipt");d.setProperty("binaryStageExportStage",int(s.stage));d.setProperty("binaryStageExportTree",qs(s.observation.query().tree_id()));d.resize(890,520);auto *l=column(&d);
    auto *status=label(tr("Stage %1 导出完成时原生已校验；之后源冲突绑定复核通过。私有文件不保证持续不变。不是外部文件发布、实际索引解决或工作文件导入。").arg(s.stage));status->setObjectName("binaryStageExportStatus");status->setTextFormat(Qt::PlainText);l->addWidget(status);
    auto *proof=new QPlainTextEdit(tr("冲突路径：%1\n固定 HEAD：%2\n原始阶段对象：%3\n原始模式：%4（只导出字节，不导入模式）\n导出时副本：%5 字节；SHA-256：%6").arg(qs(s.observation.display_path()),qs(s.observation.head_oid()),qs(side.oid()),QString::number(side.mode(),8)).arg(qulonglong(row.size())).arg(qs(row.sha256())));proof->setObjectName("binaryStageExportProof");proof->setReadOnly(true);proof->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);l->addWidget(proof,1);
    auto *path=new QLineEdit(qs(v.output_path()));path->setReadOnly(true);path->setObjectName("binaryStageExportPath");path->setToolTip(path->text());l->addWidget(path);
    l->addWidget(label(tr("仓库关闭前可能保留；路径仅代表已校验的历史导出回执，不证明当前文件内容。不自动打开，不从预览或摘要重建。另一阶段需重新选择并明确同意；任意外部文件导入未开放。")));
    auto *copy=button(tr("复制历史导出路径"));copy->setObjectName("binaryStageExportCopyPath");l->addWidget(copy);connect(copy,&QPushButton::clicked,&d,[this,&s,gen]{if(generation_==gen&&binaryStageExportCurrent(s))QApplication::clipboard()->setText(qs(s.privateOutput->output_path()));});
    auto *close=button(tr("关闭"));close->setObjectName("binaryStageExportClose");l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);d.exec();
}
