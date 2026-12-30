// GD121-C: only the current explicit stored-blob selection owns the native
// readback. No live archive-file read, extraction or source mutation.
void MainWindow::openArchiveOriginReview(){
    using namespace gitdock::v1;
    if(!hasRepo_||active_||pending_||archiveOriginSink_)return;
    leavePreview();pages_->setCurrentWidget(historyPage_);
    const auto tree=repo_.tree_id();const auto format=repo_.object_format();
    QDialog dlg(this);dlg.setObjectName("archiveOriginReview");dlg.setWindowTitle(tr("归档来源查询 · 只读"));dlg.resize(800,400);
    auto *l=column(&dlg);l->addWidget(label(tr("仅检查已存储 tar 的来源头，不解包、不读实时文件；只允许定位本地提交。"),"info"));
    auto *blob=new QLineEdit;blob->setObjectName("archiveOriginBlob");blob->setPlaceholderText(tr("完整归档 blob 标识"));l->addWidget(blob);
    auto *state=label(tr("请选择已存储的归档对象。"));state->setObjectName("archiveOriginStatus");state->setTextFormat(Qt::PlainText);state->setWordWrap(true);l->addWidget(state);
    auto *oid=new QLineEdit;oid->setObjectName("archiveOriginCommit");oid->setReadOnly(true);l->addWidget(oid);l->addStretch();
    auto *actions=new QHBoxLayout;l->addLayout(actions);
    auto *close=button(tr("关闭"));actions->addWidget(close);actions->addStretch();
    auto *open=button(tr("跳到来源提交"));open->setObjectName("archiveOriginOpen");actions->addWidget(open);
    auto *run=button(tr("读取归档头"),true);run->setObjectName("archiveOriginRun");actions->addWidget(run);
    std::optional<ArchiveOriginQuery> submitted;std::optional<ArchiveOriginResult> receipt;
    quint64 submittedGeneration=0,submittedRequest=0;QString jump;
    const auto scoped=[&]{return hasRepo_&&handshaken_&&core_.ready()&&repo_.tree_id()==tree&&repo_.object_format()==format&&pages_->currentWidget()==historyPage_;};
    const auto selected=[&]{return scoped()&&!active_&&!pending_&&submitted&&receipt&&submittedGeneration==generation_&&submittedRequest>0&&blob->text()==qs(submitted->blob_oid())&&receipt->blob_oid()==submitted->blob_oid()&&receipt->tree_id()==tree&&receipt->local_commit()&&receipt->status()=="local_commit"&&queryPageOid(receipt->commit_oid(),format)&&oid->text()==qs(receipt->commit_oid());};
    const auto refresh=[&]{run->setEnabled(scoped()&&!active_&&!pending_&&queryPageOid(utf8(blob->text()),format));open->setEnabled(selected());};
    connect(blob,&QLineEdit::textChanged,&dlg,[&]{submitted.reset();receipt.reset();submittedGeneration=submittedRequest=0;oid->clear();state->setText(tr("选择已变化，旧结果已失效。请明确读取新对象。"));refresh();});
    connect(run,&QPushButton::clicked,&dlg,[&]{
        refresh();if(!run->isEnabled())return;
        ArchiveOriginQuery q;q.set_tree_id(tree);q.set_blob_oid(utf8(blob->text()));
        submitted=q;receipt.reset();oid->clear();submittedGeneration=generation_+1;submittedRequest=id_+1;
        state->setText(tr("正在读取当前对象；可更换选择，旧结果不会应用。"));
        Request wire;*wire.mutable_archive_origin()=q;queue({Kind::ArchiveOrigin,std::move(wire)});refresh();
    });
    archiveOriginSink_=[&](const Request &q,const Response &r,bool current){
        if(!submitted||!scoped()||q.request_id()!=submittedRequest||q.generation()!=submittedGeneration||q.archive_origin().SerializeAsString()!=submitted->SerializeAsString()||blob->text()!=qs(submitted->blob_oid())){
            if(!active_&&!pending_&&scoped())setStatus(state->text());refresh();return;
        }
        receipt.reset();oid->clear();
        if(!current||generation_!=submittedGeneration||r.request_id()!=submittedRequest||r.generation()!=submittedGeneration||r.has_failure()){
            state->setText(tr("查询未完成或已经取消；请明确重新读取。"));if(!active_&&!pending_)setStatus(state->text());refresh();return;
        }
        if(r.has_archive_origin()){
            const auto &v=r.archive_origin();
            const bool local=v.status()=="local_commit"&&v.local_commit()&&queryPageOid(v.commit_oid(),format);
            const bool unknown=v.status()=="unknown"&&!v.local_commit()&&v.commit_oid().empty();
            const bool missing=(v.status()=="source_missing"||v.status()=="wrong_type")&&!v.local_commit()&&queryPageOid(v.commit_oid(),format);
            if(v.tree_id()==tree&&v.blob_oid()==submitted->blob_oid()&&(local||unknown||missing)){
                receipt=v;oid->setText(qs(v.commit_oid()));
                state->setText(local?tr("已定位当前归档的本地来源提交"):v.status()=="source_missing"?tr("归档记录的对象在本地缺失"):v.status()=="wrong_type"?tr("来源对象类型不符"):tr("来源未知或格式不支持；不从文件名推断"));
            }else state->setText(tr("原生结果与当前选择不一致；不显示来源。"));
        }else state->setText(tr("未取得当前选择的原生来源结果。"));
        if(!active_&&!pending_)setStatus(state->text());refresh();
    };
    connect(open,&QPushButton::clicked,&dlg,[&]{if(selected()){jump=oid->text();dlg.accept();}});
    connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);
    refresh();const auto accepted=dlg.exec()==QDialog::Accepted;
    const bool allowJump=accepted&&!jump.isEmpty()&&selected()&&jump==oid->text();
    archiveOriginSink_={};
    if(active_&&active_->kind==Kind::ArchiveOrigin&&active_->request.archive_origin().tree_id()==tree&&!pending_){++generation_;cancelActive();}
    if(allowJump&&!active_&&!pending_)openListedDetail(jump);
}
