// GD120: the actual selected input stays editable while a native read is
// pending. Old receipts never own the current form or either copy action.
void MainWindow::openColumnReview(){
    if(!hasRepo_||active_||columnReviewSink_)return;
    leavePreview();pages_->setCurrentWidget(historyPage_);
    const auto tree=repo_.tree_id();const auto objectFormat=repo_.object_format();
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
    auto *close=button(tr("关闭"));buttons->addWidget(close);auto *run=button(tr("生成排版预览"),true);run->setObjectName("textColumnRun");buttons->addWidget(run);
    using Q=gitdock::v1::TextPresentationQuery;using R=gitdock::v1::TextPresentationResult;
    std::optional<Q> submitted;std::optional<R> receipt;quint64 selectedGeneration=0;
    const auto form=[&]{Q q;q.set_tree_id(tree);q.set_mode("column");if(blob->text().isEmpty())q.set_text(utf8(input->toPlainText()));else q.set_input_blob_oid(utf8(blob->text()));q.set_width(width->value());q.set_column_major(order->currentIndex()==1);q.set_compact(compact->isChecked());return q;};
    const auto oidValid=[&](const std::string &oid){const size_t n=objectFormat=="sha256"?64:objectFormat=="sha1"?40:0;return n&&oid.size()==n&&oid.find_first_not_of("0123456789abcdef")==std::string::npos;};
    const auto current=[&]{return hasRepo_&&!active_&&repo_.tree_id()==tree&&pages_->currentWidget()==historyPage_&&receipt&&submitted&&selectedGeneration==generation_&&form().SerializeAsString()==submitted->SerializeAsString();};
    const auto update=[&]{const auto q=form();const bool replace=active_&&active_->kind==Kind::TextPresentation&&active_->request.text_presentation().mode()=="column";
        run->setEnabled(hasRepo_&&repo_.tree_id()==tree&&pages_->currentWidget()==historyPage_&&(!active_||replace)&&((!q.text().empty()&&q.text().size()<=65536)||oidValid(q.input_blob_oid())));
        input->setEnabled(blob->text().isEmpty());copy->setEnabled(current()&&receipt->status()=="ok");copyOriginal->setEnabled(current()&&receipt->status()=="ok");};
    const auto clear=[&]{submitted.reset();receipt.reset();selectedGeneration=0;preview->clear();original->clear();state->setText(tr("选择已变化；旧结果已失效，请重新生成。"));update();};
    connect(input,&QTextEdit::textChanged,&dlg,clear);connect(blob,&QLineEdit::textChanged,&dlg,clear);connect(order,&QComboBox::currentIndexChanged,&dlg,clear);connect(width,&QSpinBox::valueChanged,&dlg,clear);connect(compact,&QCheckBox::toggled,&dlg,clear);
    connect(run,&QPushButton::clicked,&dlg,[&]{if(!run->isEnabled())return;const auto q=form();if(!hasRepo_||repo_.tree_id()!=tree)return;
        submitted=q;receipt.reset();selectedGeneration=generation_+1;preview->clear();original->clear();state->setText(tr("正在读取所选记录；可以重新选择，不会保留旧结果。"));
        gitdock::v1::Request r;*r.mutable_text_presentation()=q;queue({Kind::TextPresentation,std::move(r)});update();
    });
    columnReviewSink_=[&](const Q&q,const R*v,const QString &failure){
        if(!submitted||selectedGeneration!=generation_||q.SerializeAsString()!=submitted->SerializeAsString()||form().SerializeAsString()!=q.SerializeAsString()||!hasRepo_||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        receipt.reset();preview->clear();original->clear();
        if(!v){state->setText(tr("查询未完成：%1").arg(failure));update();return;}
        const bool scope=v->tree_id()==tree&&v->mode()=="column"&&v->column_width()==q.width()&&v->column_major()==q.column_major()&&v->column_compact()==q.compact()&&v->column_input_blob_oid()==q.input_blob_oid();
        const bool hidden=v->status()=="sensitive_hidden"&&!q.input_blob_oid().empty()&&!v->native_confirmed()&&v->output().empty()&&v->column_source_text().empty();
        const auto bytes=QByteArray::fromStdString(v->column_source_text());bool exactSource=false;
        if(!q.input_blob_oid().empty()&&oidValid(q.input_blob_oid())&&bytes.size()<=65536){
            QByteArray body="blob "+QByteArray::number(bytes.size());body.append('\0');body.append(bytes);
            exactSource=QCryptographicHash::hash(body,objectFormat=="sha256"?QCryptographicHash::Sha256:QCryptographicHash::Sha1).toHex().toStdString()==q.input_blob_oid();
        }else exactSource=q.input_blob_oid().empty()&&v->column_source_text()==q.text();
        const bool valid=v->status()=="ok"&&v->native_confirmed()&&!bytes.isEmpty()&&bytes.size()<=65536&&exactSource&&utf8(qs(v->column_source_text()))==v->column_source_text();
        if(!scope||(!hidden&&!valid)){state->setText(tr("原生结果或所选来源不一致；不显示或复制。"));update();return;}
        receipt=*v;
        if(hidden)state->setText(tr("已存储文本包含疑似敏感内容，未展示或复制。"));
        else{preview->setPlainText(qs(v->output()));original->setPlainText(qs(v->column_source_text()));state->setText(tr("当前选择的原生排版已完成；完整原始记录可单独复制。"));}
        update();
    };
    connect(copy,&QPushButton::clicked,&dlg,[&]{if(current()&&receipt->status()=="ok")QApplication::clipboard()->setText(qs(receipt->output()));});
    connect(copyOriginal,&QPushButton::clicked,&dlg,[&]{if(current()&&receipt->status()=="ok")QApplication::clipboard()->setText(qs(receipt->column_source_text()));});
    connect(close,&QPushButton::clicked,&dlg,&QDialog::reject);update();dlg.exec();
    columnReviewSink_={};
    if(active_&&active_->kind==Kind::TextPresentation&&active_->request.text_presentation().mode()=="column"){
        if(pending_&&pending_->kind==Kind::TextPresentation&&pending_->request.text_presentation().mode()=="column")pending_.reset();
        ++generation_;cancelActive();
    }
}
