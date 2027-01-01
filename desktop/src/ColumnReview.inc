// GD120: the actual selected input stays editable while a native read is
// pending. Old receipts never own the current form or either copy action.
void MainWindow::openColumnReview(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||columnReviewSink_)return;
    leavePreview();pages_->setCurrentWidget(historyPage_);
    const auto tree=repo_.tree_id(),repository=repo_.repo_id(),head=repo_.head_oid(),headRef=repo_.head_ref(),objectFormat=repo_.object_format();
    QDialog dlg(this);dlg.setObjectName("textColumnReviewDialog");dlg.setWindowTitle(tr("多列文本排版 · 只读原生预览"));dlg.resize(1060,600);
    auto *layout=column(&dlg,16);layout->addWidget(label(tr("输入记录或选择已存储的完整文本 blob。调整宽度、方向或来源即失效；只有当前选择的真实原生结果可复制。"),"info"));
    auto *split=new QSplitter(Qt::Horizontal);split->setChildrenCollapsible(false);
    auto *source=new QWidget;auto *sl=column(source,10);sl->addWidget(label(tr("排版条件"),"section"));
    auto *input=new QTextEdit;input->setObjectName("textColumnInput");input->setAcceptRichText(false);input->setPlainText("main\ndevelop\nrelease");sl->addWidget(input,1);
    auto *blob=new QLineEdit;blob->setObjectName("textColumnBlob");blob->setPlaceholderText(tr("或输入已存储文本 blob 的完整标识"));sl->addWidget(blob);
    auto *order=new QComboBox;order->setObjectName("textColumnOrder");order->addItems({tr("按行排列"),tr("按列排列")});sl->addWidget(order);
    auto *width=new QSpinBox;width->setObjectName("textColumnWidth");width->setRange(20,240);width->setValue(60);sl->addWidget(width);
    auto *compact=new QCheckBox(tr("紧凑显示"));compact->setObjectName("textColumnCompact");sl->addWidget(compact);split->addWidget(source);
    auto *result=new QWidget;auto *rl=column(result,10);rl->addWidget(label(tr("实际原生排版"),"section"));
    auto *preview=new QTextEdit;preview->setObjectName("textColumnOutput");preview->setReadOnly(true);preview->setLineWrapMode(QTextEdit::NoWrap);preview->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));rl->addWidget(preview,2);
    rl->addWidget(label(tr("实际原始记录（原顺序，不按列改写）")));
    auto *original=new QTextEdit;original->setObjectName("textColumnOriginal");original->setReadOnly(true);original->setLineWrapMode(QTextEdit::NoWrap);rl->addWidget(original,1);split->addWidget(result);split->setSizes({430,590});split->setStretchFactor(1,1);layout->addWidget(split,1);
    auto *state=label(tr("尚未查询。"),"info");state->setObjectName("textColumnStatus");state->setTextFormat(Qt::PlainText);layout->addWidget(state);
    auto *buttons=new QHBoxLayout;layout->addLayout(buttons);
    auto *copy=button(tr("复制排版文本"));copy->setObjectName("textColumnCopy");buttons->addWidget(copy);
    auto *copyOriginal=button(tr("复制完整原始记录"));copyOriginal->setObjectName("textColumnCopyOriginal");buttons->addWidget(copyOriginal);buttons->addStretch();
    auto *close=button(tr("关闭"));close->setObjectName("textColumnClose");buttons->addWidget(close);auto *run=button(tr("生成排版预览"),true);run->setObjectName("textColumnRun");buttons->addWidget(run);
    using Q=gitdock::v1::TextPresentationQuery;using R=gitdock::v1::TextPresentationResult;
    using Request=gitdock::v1::Request;using Response=gitdock::v1::Response;
    std::optional<Request> submitted,draining;std::optional<R> receipt;quint64 epoch=0,submittedEpoch=0;bool closing=false;
    const auto form=[&]{Q q;q.set_tree_id(tree);q.set_mode("column");if(blob->text().isEmpty())q.set_text(utf8(input->toPlainText()));else q.set_input_blob_oid(utf8(blob->text()));q.set_width(width->value());q.set_column_major(order->currentIndex()==1);q.set_compact(compact->isChecked());return q;};
    const auto oidValid=[&](const std::string &oid){const size_t n=objectFormat=="sha256"?64:objectFormat=="sha1"?40:0;return n&&oid.size()==n&&oid.find_first_not_of("0123456789abcdef")==std::string::npos&&oid.find_first_not_of('0')!=std::string::npos;};
    const auto scoped=[&]{return !closing&&hasRepo_&&handshaken_&&core_.ready()&&repo_.tree_id()==tree&&repo_.repo_id()==repository&&repo_.head_oid()==head&&repo_.head_ref()==headRef&&repo_.object_format()==objectFormat&&pages_->currentWidget()==historyPage_;};
    const auto owns=[&]{return submitted&&active_&&!pending_&&active_->kind==Kind::ColumnReviewOwned&&generation_==submitted->generation()&&
        active_->request.SerializeAsString()==submitted->SerializeAsString();};
    const auto ownDrain=[&]{return draining&&active_&&!pending_&&active_->kind==Kind::ColumnReviewOwned&&active_->request.SerializeAsString()==draining->SerializeAsString();};
    const auto selected=[&]{return submitted&&submittedEpoch==epoch&&submitted->has_text_presentation()&&submitted->generation()==generation_&&
        form().SerializeAsString()==submitted->text_presentation().SerializeAsString();};
    const auto current=[&]{return scoped()&&!active_&&!pending_&&receipt&&selected();};
    // Retire only this dialog's exact still-active request. A later user
    // action, another dialog, or an unrelated same-kind request is not owned.
    const auto retire=[&](const QString &message){
        const bool own=owns();if(own)draining=submitted;
        ++epoch;submittedEpoch=0;submitted.reset();receipt.reset();preview->clear();original->clear();state->setText(message);
        if(own){++generation_;cancelActive();}
    };
    const auto update=[&]{
        if(submitted&&(!scoped()||!selected()))retire(tr("选择或仓库上下文已变化；旧结果未应用。"));
        const auto q=form();const bool idle=!active_&&!pending_,editable=scoped()&&(idle||owns()||ownDrain());
        const bool valid=(q.input_blob_oid().empty()&&!q.text().empty()&&q.text().size()<=65536&&q.text().find('\0')==std::string::npos)||
            (q.text().empty()&&oidValid(q.input_blob_oid()));
        blob->setEnabled(editable);input->setEnabled(editable&&blob->text().isEmpty());
        order->setEnabled(editable);width->setEnabled(editable);compact->setEnabled(editable);
        run->setEnabled(scoped()&&idle&&valid);copy->setEnabled(current()&&receipt->status()=="ok");copyOriginal->setEnabled(current()&&receipt->status()=="ok");
    };
    const auto clear=[&]{retire(tr("选择已变化；旧结果已失效，请重新生成。"));update();};
    connect(input,&QTextEdit::textChanged,&dlg,clear);connect(blob,&QLineEdit::textChanged,&dlg,clear);connect(order,&QComboBox::currentIndexChanged,&dlg,clear);connect(width,&QSpinBox::valueChanged,&dlg,clear);connect(compact,&QCheckBox::toggled,&dlg,clear);
    connect(pages_,&QStackedWidget::currentChanged,&dlg,[&]{if(!scoped())retire(tr("离开当前范围；旧结果已失效。"));update();});
    connect(run,&QPushButton::clicked,&dlg,[&]{
        update();if(!run->isEnabled())return;const auto q=form();if(!scoped()||active_||pending_)return;
        ++epoch;receipt.reset();preview->clear();original->clear();state->setText(tr("正在读取所选记录；可以更换选择，旧查询将失效。"));
        Request r;*r.mutable_text_presentation()=q;r.set_request_id(id_+1);r.set_generation(generation_+1);
        submitted=r;submittedEpoch=epoch;queue({Kind::ColumnReviewOwned,std::move(r)});update();
    });
    columnReviewSink_=[&](const Request &request,const Response &response,bool accepted){
        if(draining&&request.SerializeAsString()==draining->SerializeAsString()){
            draining.reset();if(!active_&&!pending_&&scoped())setStatus(state->text());update();return;
        }
        if(!submitted||request.SerializeAsString()!=submitted->SerializeAsString()){update();return;}
        receipt.reset();preview->clear();original->clear();
        if(!accepted||!scoped()||!selected()||request.request_id()!=response.request_id()||request.generation()!=response.generation()||!response.has_text_presentation()){
            retire(tr("查询已取消、过期或未完成；请明确重新生成。"));update();return;
        }
        const auto &q=request.text_presentation();const auto &v=response.text_presentation();
        const bool scope=v.tree_id()==tree&&v.mode()=="column"&&v.column_width()==q.width()&&v.column_major()==q.column_major()&&v.column_compact()==q.compact()&&v.column_input_blob_oid()==q.input_blob_oid();
        const bool hidden=v.status()=="sensitive_hidden"&&!q.input_blob_oid().empty()&&!v.native_confirmed()&&v.output().empty()&&v.column_source_text().empty();
        const auto bytes=QByteArray::fromStdString(v.column_source_text());bool exactSource=false;
        if(!q.input_blob_oid().empty()&&oidValid(q.input_blob_oid())&&bytes.size()<=65536){
            QByteArray body="blob "+QByteArray::number(bytes.size());body.append('\0');body.append(bytes);
            exactSource=QCryptographicHash::hash(body,objectFormat=="sha256"?QCryptographicHash::Sha256:QCryptographicHash::Sha1).toHex().toStdString()==q.input_blob_oid();
        }else exactSource=q.input_blob_oid().empty()&&v.column_source_text()==q.text();
        const bool valid=v.status()=="ok"&&v.native_confirmed()&&!bytes.isEmpty()&&bytes.size()<=65536&&exactSource&&utf8(qs(v.column_source_text()))==v.column_source_text()&&
            v.output().size()<=512u*1024u&&utf8(qs(v.output()))==v.output();
        if(!scope||(!hidden&&!valid)){retire(tr("原生结果或所选来源不一致；不显示或复制。"));update();return;}
        receipt=v;
        if(hidden)state->setText(tr("已存储文本包含疑似敏感内容，未展示或复制。"));
        else{preview->setPlainText(qs(v.output()));original->setPlainText(qs(v.column_source_text()));state->setText(tr("当前选择的原生排版已完成；完整原始记录可单独复制。"));}
        update();
    };
    columnReviewRefresh_=update;
    connect(copy,&QPushButton::clicked,&dlg,[&]{if(current()&&receipt->status()=="ok")QApplication::clipboard()->setText(qs(receipt->output()));});
    connect(copyOriginal,&QPushButton::clicked,&dlg,[&]{if(current()&&receipt->status()=="ok")QApplication::clipboard()->setText(qs(receipt->column_source_text()));});
    // Retire at the real dialog finish boundary, before its nested event
    // loop unwinds. Closing never discards another pending job or cancels
    // another same-kind request; an already retired read can still drain.
    const auto finish=[&]{if(closing)return;closing=true;retire(tr("排版选择已关闭。"));update();};
    connect(&dlg,&QDialog::finished,&dlg,[&](int){finish();});
    connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);update();dlg.exec();
    finish();columnReviewRefresh_={};columnReviewSink_={};updateControls();
}
