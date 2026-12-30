namespace {
std::optional<QString> actualSignatureState(const gitdock::v1::SignatureMetadata &meta){
    const auto &v=meta.verification_state();
    const bool known=meta.format_hint()=="openpgp"||meta.format_hint()=="ssh"||meta.format_hint()=="x509";
    if(!meta.object_hash_verified()||meta.helper_executed())return std::nullopt;
    if(v=="unsigned"&&!meta.present()&&!meta.envelope_complete()&&meta.format_hint().empty())return QObject::tr("未发现可识别签名标记。");
    if(v=="unknown_format"&&meta.present()&&!meta.envelope_complete()&&meta.format_hint()=="unknown")return QObject::tr("发现签名字段，但格式未知或多个签名，不能判定有效性。");
    if(v=="malformed_envelope"&&meta.present()&&!meta.envelope_complete()&&known)return QObject::tr("签名封装不完整；未执行密码学校验。");
    if(v=="unverified"&&meta.present()&&meta.envelope_complete()&&known)return QObject::tr("发现疑似签名格式：%1。封装标记完整不等于有效签名。").arg(qs(meta.format_hint()));
    return std::nullopt;
}
void addSignaturePrerequisiteRows(QVBoxLayout *layout,QDialog *dialog,const gitdock::v1::SignatureMetadata &meta,const QString &state){
    auto *text=label(state);text->setObjectName("signatureEnvelopeState");layout->addWidget(text);
    auto *table=new QTableWidget(5,2,dialog);table->setObjectName("signaturePrerequisiteRows");table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setHorizontalHeaderLabels({QObject::tr("核验项目"),QObject::tr("状态 / 证据")});table->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);
    const bool unsignedObject=meta.verification_state()=="unsigned";
    QString helper;if(meta.format_hint()=="openpgp")helper="gpg";else if(meta.format_hint()=="ssh")helper="ssh-keygen";else if(meta.format_hint()=="x509")helper="gpgsm";
    const QString discoverability=helper.isEmpty()?QObject::tr("无已识别默认程序 / 未核验"):
        QObject::tr("默认名称 %1：%2（只查可执行文件路径；不是当前有效配置）").arg(helper,QStandardPaths::findExecutable(helper).isEmpty()?QObject::tr("未发现"):QObject::tr("可发现"));
    const QStringList names={QObject::tr("签名标记"),QObject::tr("公钥"),QObject::tr("验证程序可发现性"),QObject::tr("验证程序结果"),QObject::tr("签名有效性 / 信任")};
    const QStringList values={state,unsignedObject?QObject::tr("无签名，不适用"):QObject::tr("未选择、未读取；不能判断是否缺少公钥"),
        unsignedObject?QObject::tr("无签名，不适用"):discoverability,
        unsignedObject?QObject::tr("无签名，未执行"):QObject::tr("未执行；没有程序错误或验证成功的证据"),
        unsignedObject?QObject::tr("无签名，不适用（不等于签名无效）"):QObject::tr("未验证；不能判定有效、无效或受信任")};
    for(int i=0;i<names.size();++i){table->setItem(i,0,new QTableWidgetItem(names[i]));table->setItem(i,1,new QTableWidgetItem(values[i]));}
    table->setWordWrap(true);table->resizeRowsToContents();layout->addWidget(table,1);
    layout->addWidget(label(QObject::tr("没有读取任何密钥、信任库，也没有运行外部验证程序。程序不存在、缺少公钥、程序执行错误与签名无效是不同证据；未观察到的状态保持未知。")));
}
}

void MainWindow::showSignature(const gitdock::v1::SignatureMetadata &meta){
    const auto gen=generation_;const auto len=repo_.object_format()=="sha256"?64u:40u;auto valid=[len](const std::string&s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    const auto state=actualSignatureState(meta);
    if(!valid(meta.oid())||!state||(meta.object_type()!="commit"&&meta.object_type()!="tag")||
       (meta.object_type()=="tag"&&!valid(meta.target_oid()))||(meta.object_type()=="commit"&&(!meta.target_oid().empty()||!meta.target_type().empty()))){
        offline(tr("签名策略观察结果不一致"));return;}
    QDialog dialog(this);dialog.setWindowTitle(tr("签名存在性（未验证）"));dialog.resize(1000,620);auto *layout=column(&dialog);
    layout->addWidget(label(tr("对象类型：%1\n完整对象：%2\n对象内容哈希与标识吻合（不等于签名验证）").arg(qs(meta.object_type()),qs(meta.oid()))));
    if(!meta.target_oid().empty())layout->addWidget(label(tr("注释标签指向：%1 (%2)；标签与提交签名须分别核验。").arg(qs(meta.target_oid()),qs(meta.target_type()))));
    addSignaturePrerequisiteRows(layout,&dialog,meta,*state);
    int action=0;auto *b=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);b->button(QDialogButtonBox::Close)->setText(tr("关闭"));
    auto *refresh=b->addButton(tr("重新读取签名元数据"),QDialogButtonBox::ActionRole);connect(refresh,&QPushButton::clicked,&dialog,[&]{action=1;dialog.accept();});
    auto *target=b->addButton(tr("查看标签目标详情"),QDialogButtonBox::ActionRole);target->setEnabled(meta.target_type()=="commit");connect(target,&QPushButton::clicked,&dialog,[&]{action=2;dialog.accept();});connect(b,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(b);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||meta.tree_id()!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(meta.object_type()=="commit"&&qs(meta.oid())!=detailOid_)return;
    if(action==1)requestSignature(meta.oid());else if(action==2)openListedDetail(qs(meta.target_oid()));
}

void MainWindow::showTagSignatureReview(const gitdock::v1::TagSignatureReviewQuery &q,const gitdock::v1::TagSignatureReview &r){
    if(!hasRepo_||q.tree_id()!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    const auto gen=generation_;const auto len=repo_.object_format()=="sha256"?64u:40u;
    const auto valid=[len](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    const bool kindOk=r.target_type()=="commit"||r.target_type()=="tag"||r.target_type()=="tree"||r.target_type()=="blob";
    const bool annotated=q.expected_type()=="tag";
    const bool binding=r.has_query()&&r.query().SerializeAsString()==q.SerializeAsString()&&q.exact_ref().compare(0,10,"refs/tags/")==0&&
        !q.exact_ref().empty()&&q.exact_ref().size()<=240&&valid(q.expected_oid())&&valid(r.target_oid())&&kindOk&&
        r.target_hash_verified()&&!r.verifier_executed()&&r.has_tag_object()==annotated&&r.has_tag_metadata()==annotated&&
        (r.target_type()=="commit"?q.expected_commit_oid()==r.target_oid():q.expected_commit_oid().empty());
    const auto state=annotated&&r.has_tag_metadata()?actualSignatureState(r.tag_metadata()):std::optional<QString>{};
    const bool shape=annotated?(state&&r.tag_metadata().tree_id()==q.tree_id()&&r.tag_metadata().object_type()=="tag"&&
        r.tag_metadata().oid()==q.expected_oid()&&r.tag_metadata().target_oid()==r.target_oid()&&r.tag_metadata().target_type()==r.target_type()):
        (r.target_oid()==q.expected_oid()&&r.target_type()==q.expected_type()&&r.target_type()!="tag");
    const auto &excerpt=r.annotation_excerpt();const bool annotationShape=r.annotation_observed()==annotated&&excerpt.size()<=2048&&
        (annotated?(!r.annotation_redacted()||excerpt.empty()&&!r.annotation_truncated()):excerpt.empty()&&!r.annotation_redacted()&&!r.annotation_truncated());
    if(!binding||!shape||!annotationShape){offline(tr("所选标签签名核验响应不一致"));return;}
    QDialog dialog(this);dialog.setWindowTitle(annotated?tr("附注标签 · 签名元数据"):tr("轻量标签 · 无标签签名对象"));dialog.resize(1260,730);auto *layout=column(&dialog,16);
    auto *scope=label(tr("真实选择：%1\n引用对象：%2").arg(qs(q.exact_ref()),qs(q.expected_oid())));scope->setObjectName("tagSignatureScope");layout->addWidget(scope);
    auto *targetInfo=label(tr("独立目标：%1 (%2)\n目标对象内容哈希与标识吻合；没有执行目标提交签名验证。").arg(qs(r.target_oid()),qs(r.target_type())));targetInfo->setObjectName("tagSignatureTarget");layout->addWidget(targetInfo);
    auto *status=label(annotated?tr("附注标签有独立对象；已核对标签对象与目标，但未验证密码学签名。"):
        tr("这是轻量标签。没有独立可验证的标签对象，所以标签签名核验不适用。即使目标是有签名提交，也不能把提交签名当作标签签名。"));status->setObjectName("tagSignatureState");layout->addWidget(status);
    if(annotated){
        auto *split=new QSplitter(Qt::Horizontal,&dialog);split->setChildrenCollapsible(false);layout->addWidget(split,1);
        auto *annotationPane=new QWidget(split);auto *al=column(annotationPane,8);al->addWidget(label(tr("附注说明 · 已核对标签对象"),"title"));
        auto *annotation=new QPlainTextEdit(annotationPane);annotation->setObjectName("tagAnnotationExcerpt");annotation->setReadOnly(true);annotation->setPlainText(r.annotation_redacted()?tr("附注说明因敏感或无法安全显示而隐藏。"):excerpt.empty()?tr("附注说明为空。"):qs(excerpt));al->addWidget(annotation,1);
        al->addWidget(label(r.annotation_truncated()?tr("有界脱敏摘录（已截断），不展示标签头部或签名封装。"):tr("有界显示；不展示标签头部、签名封装或原始字节。"),"info"));split->addWidget(annotationPane);
        auto *verificationPane=new QWidget(split);auto *vl=column(verificationPane,8);vl->addWidget(label(tr("签名核验依据（未执行）"),"title"));addSignaturePrerequisiteRows(vl,&dialog,r.tag_metadata(),*state);split->addWidget(verificationPane);split->setSizes({510,690});
    }else layout->addStretch(1);
    const auto comparisonHead=repo_.head_oid();int action=0;auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);buttons->button(QDialogButtonBox::Close)->setText(tr("关闭"));
    auto *open=buttons->addButton(tr("查看目标详情"),QDialogButtonBox::ActionRole);open->setObjectName("tagSignatureTargetButton");open->setEnabled(r.target_type()=="commit"&&r.target_hash_verified());
    connect(open,&QPushButton::clicked,&dialog,[&]{if(open->isEnabled()){action=1;dialog.accept();}});
    auto *compare=buttons->addButton(tr("与打开时 HEAD 比较版本"),QDialogButtonBox::ActionRole);compare->setObjectName("tagCompareOpenedHead");compare->setEnabled(r.target_type()=="commit"&&r.target_hash_verified()&&valid(comparisonHead)&&r.target_oid()!=comparisonHead);compare->setToolTip(tr("只读比较固定打开时 HEAD 到已验证标签目标；不移动引用，不切换工作树。"));
    connect(compare,&QPushButton::clicked,&dialog,[&]{if(compare->isEnabled()){action=3;dialog.accept();}});
    auto *again=buttons->addButton(tr("重新核对所选标签"),QDialogButtonBox::ActionRole);connect(again,&QPushButton::clicked,&dialog,[&]{action=2;dialog.accept();});
    connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);layout->addWidget(buttons);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||q.tree_id()!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(action==1&&r.target_type()=="commit")openListedDetail(qs(r.target_oid()));
    else if(action==2){gitdock::v1::Request req;*req.mutable_tag_signature_review()=q;queue({Kind::TagSignatureReview,std::move(req)});}
    else if(action==3&&compare->isEnabled()&&repo_.head_oid()==comparisonHead){
        {QSignalBlocker block(history_->selectionModel());history_->clearSelection();}swap_=false;listedDetailOid_=qs(r.target_oid());requestDetail(qs(comparisonHead));
    }
}
