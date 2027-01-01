// GD039-C: persistent local-tag selection, exact native read, no writer.
// The legacy modal tag list/signature and its existing actions are unchanged.
namespace {
bool tagManagementKind(const std::string &kind){return kind=="tag"||kind=="commit"||kind=="tree"||kind=="blob";}
bool tagManagementExactRef(const std::string &ref){
    if(ref.size()>240||ref.rfind("refs/tags/",0)!=0||ref.size()<=10||ref.find("..")!=std::string::npos)return false;
    const auto parts=qs(ref).mid(10).split('/');
    for(const auto &part:parts){
        if(part.isEmpty()||part.startsWith('.')||part.endsWith('.')||part.endsWith(".lock",Qt::CaseInsensitive))return false;
        for(auto c:part)if(!((c>='A'&&c<='Z')||(c>='a'&&c<='z')||(c>='0'&&c<='9')||c=='.'||c=='_'||c=='-'))return false;
    }
    return true;
}
QString tagManagementType(const std::string &kind){return kind=="tag"?QObject::tr("附注标签"):QObject::tr("轻量标签");}
}
void MainWindow::buildTagManagementWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("标签管理 · 所选标签"),QStringLiteral("local tags · read only"));tagManagementPage_=f.page;f.page->setObjectName("tagManagementWorkbench");
    f.outer->setContentsMargins(8,6,8,6);f.outer->setSpacing(3);for(auto *pane:{f.conditions,f.results}){pane->setContentsMargins(6,4,6,4);pane->setSpacing(3);}
    f.page->setStyleSheet(QStringLiteral("QWidget#tagManagementWorkbench QLabel#section {font-size:15px;} QWidget#tagManagementWorkbench QPushButton {padding:4px 8px;} QWidget#tagManagementWorkbench QLabel[commandPreview=\"true\"] {padding:4px 8px;} QWidget#tagManagementWorkbench QHeaderView::section {padding:3px 4px;} QWidget#tagManagementWorkbench QTableView::item {padding:2px 4px;}"));
    for(auto *badge:f.page->findChildren<QLabel*>())if(badge->property("queryCapability").toBool()){badge->setObjectName("tagManagementCapability");badge->setWordWrap(false);badge->setSizePolicy(QSizePolicy::Minimum,QSizePolicy::Fixed);}
    // Both real result controls already own scrollbars; avoid nested clipping.
    for(int i=0;i<2;++i){auto *wrapper=qobject_cast<QScrollArea*>(f.split->widget(i));if(!wrapper)continue;auto *pane=wrapper->takeWidget();if(!pane)continue;pane->setMinimumWidth(180);pane->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);auto *retired=f.split->replaceWidget(i,pane);if(retired)retired->deleteLater();}
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,2);f.split->setSizes({380,620});
    auto *policy=label(tr("仅本地直接标签及实际对象哈希；不验证签名、不运行验证程序、不创建、删除或检出标签。"));policy->setObjectName("tagManagementPolicy");f.outer->insertWidget(f.outer->indexOf(f.split),policy);
    tagManagementCatalogScope_=label(tr("本地直接标签 · 尚未读取"));tagManagementCatalogScope_->setObjectName("tagManagementCatalogScope");f.conditions->addWidget(tagManagementCatalogScope_);
    tagManagementRows_=new QTableWidget(0,2);tagManagementRows_->setObjectName("tagManagementRows");tagManagementRows_->setHorizontalHeaderLabels({tr("精确引用"),tr("类型")});tagManagementRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);tagManagementRows_->setSelectionMode(QAbstractItemView::SingleSelection);tagManagementRows_->setSelectionBehavior(QAbstractItemView::SelectRows);tagManagementRows_->verticalHeader()->hide();tagManagementRows_->verticalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);tagManagementRows_->setWordWrap(false);tagManagementRows_->setTextElideMode(Qt::ElideNone);tagManagementRows_->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);tagManagementRows_->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);tagManagementRows_->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);tagManagementRows_->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);f.conditions->addWidget(tagManagementRows_,1);
    // GD081-C: the exact selected-row action requests fresh read-only metadata.
    // Keep existing GD039 geometry and plain metadata action unchanged.
    tagManagementSignatureAction_=new QAction(tr("所选标签签名详情（未验证）"),tagManagementRows_);tagManagementSignatureAction_->setObjectName("tagManagementSignatureAction");
    tagManagementSignatureAction_->setToolTip(tr("读取当前完整标签对象和目标；不读取密钥、不执行验证程序。"));tagManagementRows_->addAction(tagManagementSignatureAction_);tagManagementRows_->setContextMenuPolicy(Qt::ActionsContextMenu);
    tagManagementRows_->setToolTip(tr("选择标签后右键菜单或双击所选行，查看签名详情（未验证）。"));tagManagementRows_->setAccessibleDescription(tagManagementRows_->toolTip());
    connect(tagManagementSignatureAction_,&QAction::triggered,this,&MainWindow::submitTagManagementSignatureRead);
    connect(tagManagementRows_,&QTableWidget::cellDoubleClicked,this,[this](int row,int){if(row==tagManagementRows_->currentRow())submitTagManagementSignatureRead();});
    f.results->addWidget(label(tr("当前所选标签 · 实际核对"),"section"));
    tagManagementProof_=new QPlainTextEdit;tagManagementProof_->setObjectName("tagManagementProof");tagManagementProof_->setAccessibleName(tr("所选标签完整实际标识和核对摘要"));tagManagementProof_->setReadOnly(true);auto fixed=QFontDatabase::systemFont(QFontDatabase::FixedFont);fixed.setPixelSize(13);tagManagementProof_->setFont(fixed);tagManagementProof_->setWordWrapMode(QTextOption::WrapAnywhere);tagManagementProof_->setSizeAdjustPolicy(QAbstractScrollArea::AdjustIgnored);tagManagementProof_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Expanding);tagManagementProof_->setMinimumSize(0,100);f.results->addWidget(tagManagementProof_,1);
    tagManagementStatus_=label(tr("请选择并明确读取标签。"));tagManagementStatus_->setObjectName("tagManagementStatus");f.resultActions->addWidget(tagManagementStatus_,1);
    tagManagementCopy_=button(tr("复制本次完整引用对象 ID"));tagManagementCopy_->setObjectName("tagManagementCopy");f.resultActions->addWidget(tagManagementCopy_);
    auto *command=commandPreviewLabel(tr("本地标签 · 仅读取"),"tagManagementCommand");command->setWordWrap(true);f.actions->addWidget(command,1);
    tagManagementClose_=button(tr("返回历史"));tagManagementClose_->setObjectName("tagManagementClose");f.actions->addWidget(tagManagementClose_);
    tagManagementStop_=button(tr("停止查询"));tagManagementStop_->setObjectName("tagManagementStop");f.actions->addWidget(tagManagementStop_);
    tagManagementCatalogRun_=button(tr("读取本地标签"));tagManagementCatalogRun_->setObjectName("tagManagementCatalogRun");f.actions->addWidget(tagManagementCatalogRun_);
    tagManagementRun_=button(tr("核对所选标签"),true);tagManagementRun_->setObjectName("tagManagementRun");f.actions->addWidget(tagManagementRun_);pages_->addWidget(f.page);
    if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,tagManagementNav_,pages_,f.page);
    auto changed=[this]{const auto q=tagManagementQuery();if(tagManagementSubmitted_&&(!q||q->SerializeAsString()!=tagManagementSubmitted_->SerializeAsString()))retireTagManagementWorkbench(false);updateTagManagementWorkbench();};
    connect(tagManagementRows_,&QTableWidget::currentCellChanged,this,[changed](int,int,int,int){changed();});connect(tagManagementRows_,&QTableWidget::itemSelectionChanged,this,changed);
    connect(tagManagementCatalogRun_,&QPushButton::clicked,this,&MainWindow::submitTagManagementCatalog);connect(tagManagementRun_,&QPushButton::clicked,this,&MainWindow::submitTagManagementRead);
    connect(tagManagementStop_,&QPushButton::clicked,this,[this]{retireTagManagementWorkbench(!tagManagementCatalog_);updateTagManagementWorkbench();});
    connect(tagManagementClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(tagManagementCopy_,&QPushButton::clicked,this,[this]{if(tagManagementCurrent())QApplication::clipboard()->setText(qs(tagManagementSubmitted_->expected_oid()));});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool visible=pages_->currentWidget()==tagManagementPage_;if(tagManagementVisible_&&!visible)retireTagManagementWorkbench(true);tagManagementVisible_=visible;updateTagManagementWorkbench();});updateTagManagementWorkbench();
}
void MainWindow::openTagManagementWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==tagManagementPage_)return;
    leavePreview();retireTagManagementWorkbench(true);tagManagementTree_=repo_.tree_id();tagManagementRepo_=repo_.repo_id();tagManagementHead_=repo_.head_oid();tagManagementRoot_=repo_.root();pages_->setCurrentWidget(tagManagementPage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(tagManagementNav_,0,6);updateTagManagementWorkbench();
}
bool MainWindow::tagManagementScope() const{
    return tagManagementPage_&&hasRepo_&&handshaken_&&core_.ready()&&pages_->currentWidget()==tagManagementPage_&&!tagManagementTree_.empty()&&tagManagementTree_==repo_.tree_id()&&tagManagementRepo_==repo_.repo_id()&&tagManagementHead_==repo_.head_oid()&&tagManagementRoot_==repo_.root();
}
std::optional<gitdock::v1::TagSignatureReviewQuery> MainWindow::tagManagementQuery() const{
    if(!tagManagementScope()||!tagManagementCatalog_)return {};
    const auto picked=tagManagementRows_->selectionModel()->selectedRows(0);const int row=tagManagementRows_->currentRow();
    if(row<0||picked.size()!=1||picked.first().row()!=row||tagManagementRows_->isRowHidden(row))return {};
    const auto *cell=tagManagementRows_->item(row,0),*kind=tagManagementRows_->item(row,1);
    if(!cell||!kind||!cell->isSelected()||cell->data(Qt::AccessibleTextRole).toString()!=cell->text())return {};
    for(const auto &entry:tagManagementCatalog_->refs())if(tagManagementExactRef(entry.exact_tag_ref())&&entry.symbolic_target().empty()&&qs(entry.exact_tag_ref())==cell->text()&&entry.exact_tag_ref()==cell->data(Qt::UserRole).toString().toStdString()&&entry.oid()==cell->data(Qt::UserRole+1).toString().toStdString()&&entry.object_type()==cell->data(Qt::UserRole+2).toString().toStdString()&&entry.commit_oid()==cell->data(Qt::UserRole+3).toString().toStdString()&&kind->text()==tagManagementType(entry.object_type())){
        gitdock::v1::TagSignatureReviewQuery q;q.set_tree_id(tagManagementTree_);q.set_exact_ref(entry.exact_tag_ref());q.set_expected_oid(entry.oid());q.set_expected_type(entry.object_type());q.set_expected_commit_oid(entry.commit_oid());return q;
    }return {};
}
void MainWindow::retireTagManagementWorkbench(bool clearCatalog){
    if(!tagManagementPage_)return;const bool own=tagManagementPending_&&active_&&!pending_&&(active_->kind==Kind::TagManagementCatalog||active_->kind==Kind::TagManagementRead)&&active_->request.request_id()==tagManagementRequest_&&active_->request.generation()==tagManagementGeneration_&&generation_==tagManagementGeneration_;
    ++tagManagementEpoch_;tagManagementPending_=false;tagManagementSignaturePending_=false;
    if(auto *dialog=tagManagementSignatureDialog_.data()){tagManagementSignatureDialog_.clear();dialog->reject();}
    tagManagementSubmitted_.reset();tagManagementResult_.reset();tagManagementRequest_=tagManagementGeneration_=tagManagementSubmittedEpoch_=0;tagManagementProof_->clear();tagManagementStatus_->setText(tr("旧标签观察已失效；需要明确读取。"));
    if(clearCatalog){QSignalBlocker blocker(tagManagementRows_);tagManagementCatalog_.reset();tagManagementRows_->setRowCount(0);tagManagementCatalogScope_->setText(tr("本地直接标签 · 尚未读取"));}
    if(own){++generation_;cancelActive();}
}
bool MainWindow::tagManagementCurrent() const{
    const auto q=tagManagementQuery();return q&&!active_&&!pending_&&!tagManagementPending_&&tagManagementSubmitted_&&tagManagementResult_&&tagManagementGeneration_==generation_&&tagManagementSubmittedEpoch_==tagManagementEpoch_&&q->SerializeAsString()==tagManagementSubmitted_->SerializeAsString();
}
void MainWindow::updateTagManagementWorkbench(){
    if(!tagManagementPage_)return;const bool visible=pages_->currentWidget()==tagManagementPage_,scope=tagManagementScope();const auto q=tagManagementQuery();
    if((tagManagementCatalog_||tagManagementPending_||tagManagementResult_)&&!scope)retireTagManagementWorkbench(true);
    else if((tagManagementPending_||tagManagementResult_)&&(tagManagementGeneration_!=generation_||tagManagementSubmittedEpoch_!=tagManagementEpoch_||(tagManagementSubmitted_&&(!q||q->SerializeAsString()!=tagManagementSubmitted_->SerializeAsString()))))retireTagManagementWorkbench(!tagManagementCatalog_);
    tagManagementNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());tagManagementRows_->setEnabled(scope&&tagManagementCatalog_.has_value());tagManagementCatalogRun_->setEnabled(scope&&!active_&&!pending_);tagManagementRun_->setEnabled(tagManagementQuery()&&!active_&&!pending_);tagManagementSignatureAction_->setEnabled(tagManagementRun_->isEnabled());tagManagementStop_->setEnabled(visible&&tagManagementPending_&&active_&&!pending_);tagManagementClose_->setEnabled(visible);tagManagementCopy_->setEnabled(tagManagementCurrent());
    if(visible&&!scope)tagManagementStatus_->setText(tr("仓库上下文变化；请重新打开。"));if(visible&&!active_&&!pending_)setStatus(tagManagementStatus_->text());
}
void MainWindow::submitTagManagementCatalog(){
    updateTagManagementWorkbench();if(!tagManagementCatalogRun_->isEnabled())return;retireTagManagementWorkbench(true);tagManagementPending_=true;tagManagementSubmittedEpoch_=tagManagementEpoch_;tagManagementGeneration_=generation_+1;tagManagementRequest_=id_+1;tagManagementStatus_->setText(tr("正在读取本地标签目录。"));
    gitdock::v1::Request r;auto *q=r.mutable_ref_list();q->set_tree_id(tagManagementTree_);q->set_kind(gitdock::v1::REF_LIST_TAGS);queue({Kind::TagManagementCatalog,std::move(r)});
}
void MainWindow::submitTagManagementRead(){submitTagManagementReadImpl(false);}
void MainWindow::submitTagManagementSignatureRead(){submitTagManagementReadImpl(true);}
void MainWindow::submitTagManagementReadImpl(bool signatureDetails){
    updateTagManagementWorkbench();const auto q=tagManagementQuery();if(!q||!tagManagementRun_->isEnabled()||(signatureDetails&&!tagManagementSignatureAction_->isEnabled()))return;
    retireTagManagementWorkbench(false);tagManagementPending_=true;tagManagementSignaturePending_=signatureDetails;tagManagementSubmitted_=q;tagManagementSubmittedEpoch_=tagManagementEpoch_;tagManagementGeneration_=generation_+1;tagManagementRequest_=id_+1;
    tagManagementStatus_->setText(signatureDetails?tr("正在读取所选标签签名详情；不执行验证。"):tr("正在核对所选标签；未执行签名验证。"));
    gitdock::v1::Request r;*r.mutable_tag_signature_review()=*q;queue({Kind::TagManagementRead,std::move(r)});
}
void MainWindow::completeTagManagementWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!tagManagementPending_||job.request.request_id()!=tagManagementRequest_||job.request.generation()!=tagManagementGeneration_)return;
    const bool catalog=job.kind==Kind::TagManagementCatalog;auto refuse=[this,catalog](const QString &why){retireTagManagementWorkbench(catalog);tagManagementStatus_->setText(why);updateTagManagementWorkbench();};
    if(!current||!tagManagementScope()||tagManagementGeneration_!=generation_||tagManagementSubmittedEpoch_!=tagManagementEpoch_){refuse(tr("旧选择已失效；未展示结果。"));return;}
    const auto valid=[this](const std::string &oid){return queryPageOid(oid,repo_.object_format());};
    if(catalog){
        const auto &q=job.request.ref_list();if(!job.request.has_ref_list()||q.tree_id()!=tagManagementTree_||q.kind()!=gitdock::v1::REF_LIST_TAGS||!r.has_ref_list()){refuse(tr("未取得本地标签目录。"));return;}
        const auto &v=r.ref_list();if(v.tree_id()!=q.tree_id()||v.kind()!=q.kind()||v.refs_size()>200||(v.truncated()&&v.refs_size()!=200)||!v.head_reflog_sha256().empty()){refuse(tr("本地标签目录范围不一致。"));return;}
        QSet<QString> seen;
        for(const auto &e:v.refs()){
            if(!valid(e.oid())||!tagManagementKind(e.object_type())||(!e.commit_oid().empty()&&!valid(e.commit_oid()))||(e.object_type()=="commit"?e.commit_oid()!=e.oid():e.object_type()!="tag"&&!e.commit_oid().empty())||!e.reflog_message().empty()||!e.reflog_actor().empty()||e.stash_parents_size()||(!e.exact_tag_ref().empty()&&(!tagManagementExactRef(e.exact_tag_ref())||!e.symbolic_target().empty()||e.display_name()!=e.exact_tag_ref().substr(10)||seen.contains(qs(e.exact_tag_ref()))))){refuse(tr("本地标签目录条目不一致。"));return;}
            if(!e.exact_tag_ref().empty())seen.insert(qs(e.exact_tag_ref()));
        }
        tagManagementPending_=false;tagManagementCatalog_=v;QSignalBlocker blocker(tagManagementRows_);tagManagementRows_->setRowCount(0);
        for(const auto &e:v.refs()){if(e.exact_tag_ref().empty())continue;const int i=tagManagementRows_->rowCount();tagManagementRows_->insertRow(i);auto *cell=new QTableWidgetItem(qs(e.exact_tag_ref()));cell->setData(Qt::UserRole,qs(e.exact_tag_ref()));cell->setData(Qt::UserRole+1,qs(e.oid()));cell->setData(Qt::UserRole+2,qs(e.object_type()));cell->setData(Qt::UserRole+3,qs(e.commit_oid()));cell->setData(Qt::AccessibleTextRole,cell->text());cell->setToolTip(QStringLiteral("<qt>")+cell->text().toHtmlEscaped()+QStringLiteral("</qt>"));tagManagementRows_->setItem(i,0,cell);tagManagementRows_->setItem(i,1,new QTableWidgetItem(tagManagementType(e.object_type())));}
        tagManagementRows_->clearSelection();tagManagementRows_->setCurrentCell(-1,-1);tagManagementCatalogScope_->setText(tr("本地目录：已读 %1 项；安全直接标签 %2 项；%3。").arg(v.refs_size()).arg(tagManagementRows_->rowCount()).arg(v.truncated()?tr("已截断，非全集"):tr("未截断")));tagManagementStatus_->setText(tr("请选择标签并明确读取；未核验签名。"));updateTagManagementWorkbench();return;
    }
    const auto q=tagManagementQuery();if(!q||!tagManagementSubmitted_||!job.request.has_tag_signature_review()||job.request.tag_signature_review().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=tagManagementSubmitted_->SerializeAsString()||!r.has_tag_signature_review()){refuse(tr("未取得当前所选标签的核对。请重新读取目录。"));return;}
    const auto &v=r.tag_signature_review();const bool annotated=q->expected_type()=="tag";
    const auto state=annotated&&v.has_tag_metadata()?actualSignatureState(v.tag_metadata()):std::optional<QString>{};
    const bool binding=v.has_query()&&v.query().SerializeAsString()==q->SerializeAsString()&&valid(v.target_oid())&&tagManagementKind(v.target_type())&&v.target_hash_verified()&&!v.verifier_executed()&&v.has_tag_object()==annotated&&v.has_tag_metadata()==annotated&&(v.target_type()=="commit"?q->expected_commit_oid()==v.target_oid():q->expected_commit_oid().empty());
    const bool shape=annotated?(state&&v.tag_metadata().tree_id()==q->tree_id()&&v.tag_metadata().object_type()=="tag"&&v.tag_metadata().oid()==q->expected_oid()&&v.tag_metadata().target_oid()==v.target_oid()&&v.tag_metadata().target_type()==v.target_type()):(v.target_oid()==q->expected_oid()&&v.target_type()==q->expected_type()&&v.target_type()!="tag");
    const auto &excerpt=v.annotation_excerpt();const bool annotation=v.annotation_observed()==annotated&&excerpt.size()<=2048&&(annotated?(!v.annotation_redacted()||(excerpt.empty()&&!v.annotation_truncated())):excerpt.empty()&&!v.annotation_redacted()&&!v.annotation_truncated());
    if(!binding||!shape||!annotation){refuse(tr("所选标签核对响应不一致。"));return;}
    const bool signatureDetails=tagManagementSignaturePending_;tagManagementSignaturePending_=false;
    tagManagementPending_=false;tagManagementResult_=v;
    QString proof=tr("当前引用：%1\n类型：%2 (%3)\n引用对象：\n%4\n独立目标 (%5)：\n%6\n目标对象内容哈希吻合；未验证签名。").arg(qs(q->exact_ref()),tagManagementType(q->expected_type()),qs(q->expected_type()),qs(q->expected_oid()),qs(v.target_type()),qs(v.target_oid()));
    if(annotated){proof+=tr("\n独立标签对象哈希吻合。\n%1\n附注（有界脱敏%2）：\n%3").arg(*state,v.annotation_truncated()?tr("，已截断"):QString{},v.annotation_redacted()?tr("敏感或无法安全显示，已隐藏"):excerpt.empty()?tr("为空"):qs(excerpt));}
    else proof+=tr("\n无独立标签对象；标签签名不适用。");
    tagManagementProof_->setPlainText(proof);tagManagementStatus_->setText(tr("本次所选标签已读取；未验证签名，未修改源。"));updateTagManagementWorkbench();
    if(signatureDetails){
        // Complete the response first; revalidate the exact owner at the
        // eventual presentation boundary, never open a dialog from a retired
        // epoch (including select-away-and-back or a newer same-tag read).
        const auto epoch=tagManagementEpoch_,request=tagManagementRequest_,generation=tagManagementGeneration_;
        const auto exact=q->SerializeAsString();
        QTimer::singleShot(0,this,[this,epoch,request,generation,exact]{
            if(tagManagementEpoch_==epoch&&tagManagementRequest_==request&&tagManagementGeneration_==generation&&
               tagManagementCurrent()&&tagManagementSubmitted_->SerializeAsString()==exact)showTagManagementSignatureDetails();
        });
    }
}
void MainWindow::showTagManagementSignatureDetails(){
    if(!tagManagementCurrent()||tagManagementSignatureDialog_)return;
    const auto q=*tagManagementSubmitted_;const auto v=*tagManagementResult_;
    const bool annotated=q.expected_type()=="tag";
    const auto state=annotated&&v.has_tag_metadata()?actualSignatureState(v.tag_metadata()):std::optional<QString>{};
    if(annotated&&!state)return;
    auto *dialog=new QDialog(this);tagManagementSignatureDialog_=dialog;dialog->setAttribute(Qt::WA_DeleteOnClose);
    dialog->setObjectName("tagManagementSignatureDetailDialog");dialog->setWindowTitle(tr("所选标签 · 签名详情（未验证）"));dialog->resize(920,660);
    auto *layout=column(dialog,12);
    auto *scope=label(tr("精确标签：%1\n标签引用对象：%2").arg(qs(q.exact_ref()),qs(q.expected_oid())));scope->setObjectName("tagManagementSignatureScope");scope->setTextFormat(Qt::PlainText);layout->addWidget(scope);
    auto *target=label(tr("独立目标：%1 (%2)\n目标对象哈希已核对；没有执行目标签名验证。").arg(qs(v.target_oid()),qs(v.target_type())));target->setObjectName("tagManagementSignatureTarget");target->setTextFormat(Qt::PlainText);layout->addWidget(target);
    auto *notice=label(annotated?tr("独立标签对象哈希已核对；签名有效性与信任未知，未执行密码学校验。"):tr("轻量标签没有独立标签对象；标签签名不适用，不替代目标签名验证。"));notice->setObjectName("tagManagementSignatureState");notice->setTextFormat(Qt::PlainText);layout->addWidget(notice);
    if(annotated){
        auto *annotation=new QPlainTextEdit(dialog);annotation->setObjectName("tagManagementSignatureAnnotation");annotation->setReadOnly(true);annotation->setPlainText(v.annotation_redacted()?tr("附注因敏感或无法安全显示而隐藏。"):v.annotation_excerpt().empty()?tr("附注为空。"):qs(v.annotation_excerpt()));annotation->setMaximumHeight(96);layout->addWidget(annotation);
        if(v.annotation_truncated())layout->addWidget(label(tr("附注为有界脱敏摘录，已截断。"),"info"));
        addSignaturePrerequisiteRows(layout,dialog,v.tag_metadata(),*state);
    }else layout->addStretch();
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,dialog);layout->addWidget(buttons);connect(buttons,&QDialogButtonBox::rejected,dialog,&QDialog::reject);
    connect(dialog,&QDialog::finished,this,[this,dialog]{if(tagManagementSignatureDialog_.data()==dialog)tagManagementSignatureDialog_.clear();});
    dialog->open();
}
