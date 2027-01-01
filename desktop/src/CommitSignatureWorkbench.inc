// GD080: immutable commit metadata; separate explicit selected SSH public-key verification below.
namespace {
// Native delegate size hints can round wrapped lines short on macOS.
// Reserve the actual styled text rectangle height after measuring every cell.
void fitCommitSignatureRows(QTableWidget *rows){
    rows->resizeRowsToContents();
    for(int row=0;row<rows->rowCount();++row){
        const int base=rows->rowHeight(row);int extra=0;
        for(int col=0;col<rows->columnCount();++col){
            auto *cell=rows->item(row,col);if(!cell)continue;
            const auto rect=rows->visualItemRect(cell);if(!rect.isValid())continue;
            QStyleOptionViewItem opt;opt.initFrom(rows);opt.rect=rect;opt.widget=rows;
            opt.font=rows->font();opt.fontMetrics=rows->fontMetrics();opt.index=rows->model()->index(row,col);
            opt.text=cell->text();opt.features=QStyleOptionViewItem::HasDisplay|QStyleOptionViewItem::WrapText;opt.textElideMode=Qt::ElideNone;
            const auto area=rows->style()->subElementRect(QStyle::SE_ItemViewItemText,&opt,rows);
            if(area.width()<=0)continue;
            QTextLayout layout(opt.text,opt.font);QTextOption option;option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);layout.setTextOption(option);
            layout.beginLayout();qreal height=0;
            while(true){auto line=layout.createLine();if(!line.isValid())break;line.setLineWidth(area.width());height+=line.height();}
            layout.endLayout();
            extra=std::max(extra,int(height)+2-area.height());
        }
        if(extra>0)rows->setRowHeight(row,base+extra);
    }
    int total=0;for(int row=0;row<rows->rowCount();++row)total+=rows->rowHeight(row);
    const int needed=rows->rowCount()?std::max(rows->horizontalHeader()->height(),rows->horizontalHeader()->sizeHint().height())+total+2*rows->frameWidth()+rows->horizontalScrollBar()->sizeHint().height()+2:0;
    if(rows->minimumHeight()!=needed)rows->setMinimumHeight(needed);
}
}
bool MainWindow::commitSignatureOidValid(const QString &oid) const{
    const int size=repo_.object_format()=="sha256"?64:repo_.object_format()=="sha1"?40:0;
    return size>0&&oid.size()==size&&std::all_of(oid.cbegin(),oid.cend(),[](QChar c){return (c>='0'&&c<='9')||(c>='a'&&c<='f');})&&oid!=QString(size,QChar('0'));
}
void MainWindow::buildCommitSignatureWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("提交签名校验 · 元数据"),QStringLiteral("verify-commit · 不执行验证"));commitSignaturePage_=f.page;f.page->setObjectName("commitSignatureWorkbench");f.page->setAccessibleName(tr("提交签名元数据"));
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,6,6,6);pane->setSpacing(4);}
    f.resultActions->setSpacing(4);f.actions->setSpacing(4);
    f.page->setStyleSheet(QStringLiteral("QWidget#commitSignatureWorkbench QLabel#section {font-size:15px;} QWidget#commitSignatureWorkbench QLabel#info, QWidget#commitSignatureWorkbench QLabel#commitSignatureStatus {padding:3px 4px;} QWidget#commitSignatureWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;} QWidget#commitSignatureWorkbench QPushButton {padding:4px 8px;} QWidget#commitSignatureWorkbench QLineEdit {padding:3px 6px;} QWidget#commitSignatureWorkbench QHeaderView::section {padding:3px 4px;} QWidget#commitSignatureWorkbench QTableView::item {padding:2px 4px;}"));
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({420,500});
    auto oidFont=QFontDatabase::systemFont(QFontDatabase::FixedFont);oidFont.setPixelSize(13);
    f.conditions->addWidget(label(tr("待核对提交"),"section"));commitSignatureOid_=new QLineEdit;commitSignatureOid_->setObjectName("commitSignatureOid");commitSignatureOid_->setAccessibleName(tr("完整提交对象标识"));commitSignatureOid_->setPlaceholderText(tr("完整提交对象标识"));commitSignatureOid_->setFont(oidFont);commitSignatureOid_->setMinimumWidth(0);commitSignatureOid_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);commitSignatureOid_->setMaxLength(128);f.conditions->addWidget(commitSignatureOid_);
    f.conditions->addWidget(label(tr("读取选定提交自身的签名封装。此元数据操作不会启动验证程序、读取公钥或信任库，不会下载密钥。"),"info"));
#if defined(Q_OS_LINUX)
    commitSshVerify_=button(tr("使用公钥核验 SSH 签名…"));commitSshVerify_->setObjectName("commitSshVerifySelected");commitSshVerify_->setToolTip(tr("另行明确选择单个 Ed25519 公钥；仅核对所选提交的原始签名，不建立身份或信任。"));
    f.conditions->addWidget(commitSshVerify_);connect(commitSshVerify_,&QPushButton::clicked,this,&MainWindow::submitCommitSshVerification);
#endif
    commitSignatureStatus_=label(tr("尚未读取选定提交。"),"info");commitSignatureStatus_->setTextFormat(Qt::PlainText);commitSignatureStatus_->setWordWrap(true);commitSignatureStatus_->setObjectName("commitSignatureStatus");f.conditions->addWidget(commitSignatureStatus_);f.conditions->addStretch();
    f.results->addWidget(label(tr("实际元数据与未验证条件"),"section"));
    commitSignatureRows_=new QTableWidget(0,3,f.results->parentWidget());commitSignatureRows_->setObjectName("commitSignatureRows");commitSignatureRows_->setHorizontalHeaderLabels({tr("核对项"),tr("观察值"),tr("结论")});commitSignatureRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);commitSignatureRows_->setSelectionMode(QAbstractItemView::NoSelection);commitSignatureRows_->verticalHeader()->hide();commitSignatureRows_->setWordWrap(true);commitSignatureRows_->setTextElideMode(Qt::ElideNone);commitSignatureRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);commitSignatureRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);commitSignatureRows_->horizontalHeader()->setSectionResizeMode(2,QHeaderView::ResizeToContents);commitSignatureRows_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);commitSignatureRows_->ensurePolished();commitSignatureRows_->horizontalHeader()->ensurePolished();f.results->addWidget(commitSignatureRows_,1);
    commitSignatureCopy_=button(tr("复制完整提交标识"));commitSignatureCopy_->setObjectName("commitSignatureCopy");f.resultActions->addWidget(commitSignatureCopy_);f.resultActions->addStretch();
    auto *command=commandPreviewLabel(tr("仅读取对象元数据 · 不运行 git verify-commit"),"commitSignatureCommand");command->setWordWrap(false);
    auto *commandScroll=commandPreviewPane(command,"commitSignatureCommandScroll");f.actions->addWidget(commandScroll,1);commandScroll->ensurePolished();command->ensurePolished();commandScroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);
    commandScroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+commandScroll->horizontalScrollBar()->sizeHint().height()+2);
    commitSignatureClose_=button(tr("返回历史"));commitSignatureClose_->setObjectName("commitSignatureClose");f.actions->addWidget(commitSignatureClose_);
    commitSignatureRun_=button(tr("重新读取元数据"),true);commitSignatureRun_->setObjectName("commitSignatureRun");f.actions->addWidget(commitSignatureRun_);pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,commitSignatureNav_,pages_,f.page);
    connect(commitSignatureOid_,&QLineEdit::textChanged,this,[this]{const auto text=commitSignatureOid_->text();const bool exact=commitSignatureOidValid(text);commitSignatureOid_->setAccessibleDescription(exact?text:QString{});commitSignatureOid_->setToolTip(exact?QStringLiteral("<qt>")+text.toHtmlEscaped()+QStringLiteral("</qt>"):QString{});if(!active_&&!pending_)commitSignatureMetadataStatusEnabled_=true;invalidateCommitSignatureWorkbench();updateCommitSignatureWorkbench();});
    connect(commitSignatureRows_->horizontalHeader(),&QHeaderView::sectionResized,commitSignatureRows_,[rows=commitSignatureRows_]{QTimer::singleShot(0,rows,[rows]{fitCommitSignatureRows(rows);});});
    connect(commitSignatureRun_,&QPushButton::clicked,this,&MainWindow::submitCommitSignatureWorkbench);
    connect(commitSignatureClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(commitSignatureCopy_,&QPushButton::clicked,this,[this]{if(commitSignatureCurrent())QApplication::clipboard()->setText(qs(commitSignatureResult_->oid()));});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool now=pages_->currentWidget()==commitSignaturePage_;if(commitSignatureVisible_&&!now)invalidateCommitSignatureWorkbench();commitSignatureVisible_=now;updateCommitSignatureWorkbench();});
    updateCommitSignatureWorkbench();
}
void MainWindow::openCommitSignatureWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==commitSignaturePage_)return;
    leavePreview();commitSignatureMetadataStatusEnabled_=true;invalidateCommitSignatureWorkbench();commitSignatureTree_=repo_.tree_id();commitSignatureRepo_=repo_.repo_id();commitSignatureHead_=repo_.head_oid();
    commitSignatureOid_->clear();pages_->setCurrentWidget(commitSignaturePage_);if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(commitSignatureNav_,0,6);updateCommitSignatureWorkbench();
}
void MainWindow::invalidateCommitSignatureWorkbench(){
    if(!commitSignaturePage_)return;
    const bool own=commitSignaturePending_&&active_&&!pending_&&active_->kind==Kind::CommitSignatureWorkbench&&active_->request.request_id()==commitSignatureRequest_&&active_->request.generation()==commitSignatureGeneration_&&generation_==commitSignatureGeneration_&&active_->request.signature_metadata().tree_id()==commitSignatureTree_&&active_->request.signature_metadata().oid()==commitSignatureSelected_;
    ++commitSignatureEpoch_;commitSshPresentedScope_.reset();commitSignaturePending_=false;commitSignatureResult_.reset();commitSignatureSubmittedEpoch_=commitSignatureGeneration_=commitSignatureRequest_=0;commitSignatureSelected_.clear();
    commitSignatureRows_->setRowCount(0);commitSignatureRows_->setMinimumHeight(0);commitSignatureStatus_->setText(tr("尚无当前选定提交的观察；需要明确读取。"));
    if(own){++generation_;cancelActive();}
}
bool MainWindow::commitSignatureCurrent() const{
    return commitSignaturePage_&&hasRepo_&&handshaken_&&core_.ready()&&!active_&&!pending_&&!commitSignaturePending_&&pages_->currentWidget()==commitSignaturePage_&&commitSignatureTree_==repo_.tree_id()&&commitSignatureRepo_==repo_.repo_id()&&commitSignatureHead_==repo_.head_oid()&&commitSignatureResult_&&commitSignatureResult_->tree_id()==commitSignatureTree_&&commitSignatureResult_->oid()==commitSignatureSelected_&&commitSignatureSelected_==utf8(commitSignatureOid_->text())&&commitSignatureOidValid(commitSignatureOid_->text())&&commitSignatureGeneration_==generation_&&commitSignatureSubmittedEpoch_==commitSignatureEpoch_;
}
void MainWindow::updateCommitSignatureWorkbench(){
    if(!commitSignaturePage_)return;
    const bool visible=pages_->currentWidget()==commitSignaturePage_,scope=visible&&hasRepo_&&handshaken_&&core_.ready()&&!commitSignatureTree_.empty()&&commitSignatureTree_==repo_.tree_id()&&commitSignatureRepo_==repo_.repo_id()&&commitSignatureHead_==repo_.head_oid();
    if(commitSshPresentedScope_){
        const auto &s=*commitSshPresentedScope_;
        if(!scope||s.epoch!=commitSignatureEpoch_||s.repository!=repo_.repo_id()||s.tree!=repo_.tree_id()||
           s.head!=repo_.head_oid()||s.root!=repo_.root()||s.common!=repo_.common_dir()||s.oid!=utf8(commitSignatureOid_->text())||
           commitSshPresentedGeneration_!=generation_){
            commitSshPresentedScope_.reset();commitSignatureStatus_->setText(tr("尚无当前选定提交的观察；需要明确读取。"));
        }
    }
    if((commitSignaturePending_||commitSignatureResult_)&&(!scope||commitSignatureGeneration_!=generation_||commitSignatureSubmittedEpoch_!=commitSignatureEpoch_||commitSignatureSelected_!=utf8(commitSignatureOid_->text())))invalidateCommitSignatureWorkbench();
    commitSignatureNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());commitSignatureOid_->setEnabled(scope);commitSignatureRun_->setEnabled(scope&&!active_&&!pending_&&commitSignatureOidValid(commitSignatureOid_->text()));commitSignatureCopy_->setEnabled(commitSignatureCurrent());commitSignatureClose_->setEnabled(visible);
    if(commitSshVerify_)commitSshVerify_->setEnabled(scope&&!active_&&!pending_&&commitSignatureOidValid(commitSignatureOid_->text()));
    if(visible&&!scope)commitSignatureStatus_->setText(tr("仓库上下文已变化；返回历史后重新打开。"));
    // Generic control refresh must not acquire the status bar after an explicit
    // SSH request; only a new deliberate metadata selection/action restores it.
    if(visible&&!active_&&!pending_&&commitSignatureMetadataStatusEnabled_)setStatus(commitSignatureStatus_->text());
}
void MainWindow::submitCommitSignatureWorkbench(){
    updateCommitSignatureWorkbench();if(!commitSignatureRun_->isEnabled())return;commitSignatureMetadataStatusEnabled_=true;invalidateCommitSignatureWorkbench();
    commitSignatureSelected_=utf8(commitSignatureOid_->text());commitSignaturePending_=true;commitSignatureGeneration_=generation_+1;commitSignatureRequest_=id_+1;commitSignatureSubmittedEpoch_=commitSignatureEpoch_;commitSignatureStatus_->setText(tr("正在读取选定对象的签名元数据。"));
    gitdock::v1::Request r;auto *q=r.mutable_signature_metadata();q->set_tree_id(commitSignatureTree_);q->set_oid(commitSignatureSelected_);queue({Kind::CommitSignatureWorkbench,std::move(r)});
}
void MainWindow::completeCommitSignatureWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!commitSignaturePending_||job.request.request_id()!=commitSignatureRequest_||job.request.generation()!=commitSignatureGeneration_)return;
    const auto &q=job.request.signature_metadata();
    if(!current||!r.has_signature_metadata()||!hasRepo_||pages_->currentWidget()!=commitSignaturePage_||commitSignatureSubmittedEpoch_!=commitSignatureEpoch_||commitSignatureGeneration_!=generation_||commitSignatureTree_!=repo_.tree_id()||commitSignatureRepo_!=repo_.repo_id()||commitSignatureHead_!=repo_.head_oid()||!commitSignatureOidValid(commitSignatureOid_->text())||q.tree_id()!=commitSignatureTree_||q.oid()!=commitSignatureSelected_||q.oid()!=utf8(commitSignatureOid_->text())){
        invalidateCommitSignatureWorkbench();commitSignatureStatus_->setText(tr("观察未完成或已过期；没有签名校验结果。"));updateCommitSignatureWorkbench();return;
    }
    const auto &v=r.signature_metadata();const auto state=actualSignatureState(v);
    if(!state||v.tree_id()!=q.tree_id()||v.oid()!=q.oid()||v.object_type()!="commit"||!v.target_oid().empty()||!v.target_type().empty()){
        invalidateCommitSignatureWorkbench();commitSignatureStatus_->setText(tr("回应不一致或不是提交对象；没有签名校验结果。"));updateCommitSignatureWorkbench();return;
    }
    commitSignaturePending_=false;commitSignatureResult_=v;const bool absent=v.verification_state()=="unsigned";
    const QStringList names={tr("对象内容"),tr("签名封装"),tr("签名人 / 公钥"),tr("验证程序"),tr("有效性 / 信任")};
    const QStringList values={tr("完整对象哈希吻合"),*state,absent?tr("无签名，不适用"):tr("未读取，未知"),tr("未执行"),absent?tr("无签名，不适用"):tr("未验证，未知")};
    const QStringList conclusions={tr("已核对"),absent?tr("无签名"):tr("仅元数据"),tr("未判定"),tr("无程序结果"),tr("未判定")};
    commitSignatureRows_->setRowCount(names.size());for(int i=0;i<names.size();++i){for(int c=0;c<3;++c){auto *cell=new QTableWidgetItem(c==0?names.at(i):c==1?values.at(i):conclusions.at(i));cell->setToolTip(cell->text().toHtmlEscaped());commitSignatureRows_->setItem(i,c,cell);}}fitCommitSignatureRows(commitSignatureRows_);QTimer::singleShot(0,commitSignatureRows_,[rows=commitSignatureRows_]{fitCommitSignatureRows(rows);});
    commitSignatureStatus_->setText(tr("已核对所选提交对象；签名密码学验证未执行，身份信任未判定。"));updateCommitSignatureWorkbench();
}

// Separate explicit GD080-A selected public-key verification. Existing
// metadata responses and capture contract remain presence-only.
namespace {
std::optional<QByteArray> commitSshPublicKeyBlob(const QString &text){
    const auto raw=text.toLatin1();const QByteArray prefix="ssh-ed25519 ";
    if(QString::fromLatin1(raw)!=text||!raw.startsWith(prefix)||raw.size()!=prefix.size()+68)return {};
    const auto b64=raw.mid(prefix.size());const auto blob=QByteArray::fromBase64(b64);
    if(blob.size()!=51||blob.toBase64()!=b64||!blob.startsWith(QByteArray("\0\0\0\x0bssh-ed25519\0\0\0\x20",19)))return {};
    return blob;
}
std::string commitSshKeySha(const QByteArray &blob){return QCryptographicHash::hash(blob,QCryptographicHash::Sha256).toHex().toStdString();}
bool commitSshHex(const std::string &v){return v.size()==64&&v.find_first_not_of("0123456789abcdef")==std::string::npos;}
}
void MainWindow::submitCommitSshVerification(){
#if defined(Q_OS_LINUX)
    if(!commitSshVerify_||!commitSshVerify_->isEnabled()||!hasRepo_||active_||pending_||pages_->currentWidget()!=commitSignaturePage_)return;
    CommitSshScope scope;scope.epoch=commitSignatureEpoch_;scope.repository=repo_.repo_id();scope.tree=repo_.tree_id();scope.head=repo_.head_oid();
    scope.root=repo_.root();scope.common=repo_.common_dir();scope.oid=utf8(commitSignatureOid_->text());
    const auto generation=generation_,requestId=id_;
    auto current=[&]{return hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready()&&pages_->currentWidget()==commitSignaturePage_&&
        generation_==generation&&id_==requestId&&commitSignatureEpoch_==scope.epoch&&scope.repository==repo_.repo_id()&&scope.tree==repo_.tree_id()&&
        scope.head==repo_.head_oid()&&scope.root==repo_.root()&&scope.common==repo_.common_dir()&&scope.oid==utf8(commitSignatureOid_->text())&&commitSignatureOidValid(commitSignatureOid_->text());};
    QDialog dialog(this);dialog.setObjectName("commitSshPublicKeyDialog");dialog.setWindowTitle(tr("明确选择 SSH Ed25519 公钥"));dialog.resize(670,280);auto *l=column(&dialog);
    auto *info=label(tr("固定提交：%1\n仅粘贴一条 ssh-ed25519 公钥（类型与 Base64，不含注释）。不读取密钥文件、仓库签名程序配置、信任库或代理。匹配公钥的有效签名不等于作者身份或全局信任。").arg(qs(scope.oid)));info->setTextFormat(Qt::PlainText);info->setWordWrap(true);l->addWidget(info);
    auto *key=new QLineEdit;key->setObjectName("commitSshPublicKey");key->setAccessibleName(tr("单条公共 Ed25519 密钥"));key->setPlaceholderText("ssh-ed25519 AAAA…");key->setMaxLength(100);l->addWidget(key);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel);auto *verify=buttons->addButton(tr("仅核验这个公钥"),QDialogButtonBox::ActionRole);verify->setObjectName("commitSshVerifyConfirm");verify->setEnabled(false);l->addWidget(buttons);
    auto *cancel=buttons->button(QDialogButtonBox::Cancel);cancel->setDefault(true);cancel->setFocus();
    connect(key,&QLineEdit::textChanged,&dialog,[&]{verify->setEnabled(current()&&commitSshPublicKeyBlob(key->text()).has_value());});
    connect(verify,&QPushButton::clicked,&dialog,[&]{if(current()&&commitSshPublicKeyBlob(key->text()))dialog.accept();});
    connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!current())return;
    const auto publicKey=key->text();const auto blob=commitSshPublicKeyBlob(publicKey);if(!blob)return;scope.keySha256=commitSshKeySha(*blob);
    gitdock::v1::Request r;auto *q=r.mutable_commit_ssh_verify();q->set_tree_id(scope.tree);q->set_oid(scope.oid);q->set_selected_public_key(utf8(publicKey));q->set_explicitly_selected_public_key(true);
    // Retire the old metadata receipt before the new generation is queued.
    // Consent was bound to the old selection above; active/pending are still false.
    // Bind the SSH request to the new presentation epoch, not the retired receipt.
    invalidateCommitSignatureWorkbench();scope.epoch=commitSignatureEpoch_;
    commitSignatureMetadataStatusEnabled_=false;commitSshPresentedScope_.reset();
    commitSignatureStatus_->setText(tr("需要明确核验当前选择的公钥；旧核验不再适用。"));
    Job job{Kind::CommitSshVerify,std::move(r)};job.commitSshScope=scope;queue(std::move(job));
#endif
}
bool MainWindow::commitSshViewOwns(const Job &job) const{
    const auto &s=job.commitSshScope;
    if(job.kind!=Kind::CommitSshVerify||!s||!job.request.has_commit_ssh_verify()||!hasRepo_||pending_||!handshaken_||!core_.ready()||
       pages_->currentWidget()!=commitSignaturePage_||commitSignatureEpoch_!=s->epoch||s->repository!=repo_.repo_id()||s->tree!=repo_.tree_id()||
       s->head!=repo_.head_oid()||s->root!=repo_.root()||s->common!=repo_.common_dir()||s->oid!=utf8(commitSignatureOid_->text())||!commitSignatureOidValid(commitSignatureOid_->text()))return false;
    const auto &q=job.request.commit_ssh_verify();const auto blob=commitSshPublicKeyBlob(qs(q.selected_public_key()));
    return q.explicitly_selected_public_key()&&q.tree_id()==s->tree&&q.oid()==s->oid&&blob&&commitSshKeySha(*blob)==s->keySha256;
}
bool MainWindow::commitSshStatusOwns(const Job &job) const{
    return job.commitSshScope&&job.commitSshScope->statusEpoch==commitSshStatusEpoch_&&
        (status_->text()==tr("正在只读核验所选公钥签名…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…"));
}
bool MainWindow::commitSshCancelAckMayUpdateStatus(const gitdock::v1::Response &r) const{
    return active_&&active_->commitSshScope&&cancelSent_&&r.has_cancel()&&r.cancel().accepted()&&r.cancel().target_request_id()==active_->request.request_id()&&
        r.request_id()==id_&&r.generation()==generation_&&r.request_id()==active_->commitSshScope->cancelId&&r.generation()==active_->commitSshScope->cancelGeneration&&
        r.generation()==active_->request.generation()+1&&commitSshViewOwns(*active_)&&commitSshStatusOwns(*active_)&&status_->text()==tr("取消已请求，等待核心确认…");
}
void MainWindow::completeCommitSshVerification(const Job &job,const gitdock::v1::Response &r,bool current){
    const bool owned=commitSshViewOwns(job)&&commitSshStatusOwns(job);
    if(!current||!owned){
        if(!pending_&&r.generation()==job.request.generation()&&commitSshStatusOwns(job))setStatus(tr("原公钥核验已结束；旧结果未应用。"));
        return;
    }
    if(r.has_failure()){setStatus(qs(r.failure().message()));return;}
    if(!r.has_commit_ssh_verification()||!job.commitSshScope){offline(tr("所选公钥签名核验响应不一致。"));return;}
    const auto &v=r.commit_ssh_verification();const auto &scope=*job.commitSshScope;
    if(!v.object_hash_verified()||v.global_trust_established()||v.tree_id()!=scope.tree||v.oid()!=scope.oid||v.selected_key_sha256()!=scope.keySha256||
       !commitSshHex(v.selected_key_sha256())||(!v.embedded_key_sha256().empty()&&!commitSshHex(v.embedded_key_sha256()))||
       (v.verifier_completed()&&!v.provider_attempted())){offline(tr("所选签名或公钥绑定不一致。"));return;}
    const auto &state=v.state();const bool attempted=v.provider_attempted(),completed=v.verifier_completed();
    const bool embedded=!v.embedded_key_sha256().empty(),matched=embedded&&v.embedded_key_sha256()==v.selected_key_sha256();
    QString verdict;
    if(state=="verified_selected_key"&&matched&&attempted&&completed)verdict=tr("签名有效：与明确选择的公钥匹配，已执行密码学校验。");
    else if(state=="invalid_signature"&&matched&&attempted&&completed)verdict=tr("签名无效：固定验证程序明确报告签名错误。");
    else if(state=="selected_key_mismatch"&&embedded&&!matched&&!attempted&&!completed)verdict=tr("所选公钥与封装公钥不同；未执行验证，不据此判定签名无效。");
    else if(state=="unsigned"&&!embedded&&!attempted&&!completed)verdict=tr("未发现签名；不适用。");
    else if(state=="unsupported_signature"&&!embedded&&!attempted&&!completed)verdict=tr("签名格式或签名对象配置不在受支持范围，未知。");
    else if(state=="malformed_signature"&&!embedded&&!attempted&&!completed)verdict=tr("签名封装无法严格解析；未验证，未知。");
    else if(state=="provider_unavailable"&&matched&&!attempted&&!completed)verdict=tr("固定系统验证程序不可用或身份未核验；签名未知。");
    else if(state=="provider_changed"&&matched&&attempted&&!completed)verdict=tr("验证程序身份变化；程序结果未采信，签名未知。");
    else if(state=="verification_error"&&matched&&attempted)verdict=tr("验证程序未给出可核验结论；签名未知。");
    else {offline(tr("所选公钥核验状态与证据不一致。"));return;}
    // Only bounded typed observations. Never show signature armor, selected
    // raw key, commit body, provider stderr or inferred author identity.
    QDialog dialog(this);dialog.setObjectName("commitSshVerificationResult");dialog.setWindowTitle(tr("所选公钥签名核验 · 不建立身份信任"));dialog.resize(760,360);auto *l=column(&dialog);
    auto add=[&](const QString &text,const char *name){auto *w=label(text);w->setTextFormat(Qt::PlainText);w->setWordWrap(true);w->setObjectName(name);w->setTextInteractionFlags(Qt::TextSelectableByMouse|Qt::TextSelectableByKeyboard);l->addWidget(w);};
    add(tr("固定提交：%1；完整对象哈希已核对。").arg(qs(v.oid())),"commitSshResultOid");
    add(verdict,"commitSshResultState");
    add(tr("所选公钥 SHA-256：%1\n封装公钥 SHA-256：%2").arg(qs(v.selected_key_sha256()),embedded?qs(v.embedded_key_sha256()):tr("未观察")),"commitSshKeyFingerprint");
    add(tr("签名者身份与全局信任：未判定。仅验证选中公钥与原始提交的密码学关系；没有读取私钥、信任库或运行配置的验证程序。"),"commitSshTrust");
    auto *close=button(tr("关闭"));close->setObjectName("commitSshResultClose");l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::accept);close->setDefault(true);close->setFocus();
    commitSshPresentedScope_=scope;commitSshPresentedGeneration_=generation_;
    commitSignatureStatus_->setText(tr("所选公钥核验：%1").arg(verdict));
    setStatus(verdict);dialog.exec();
}
