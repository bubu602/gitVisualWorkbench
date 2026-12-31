// GD087-A: actual selected patch-file pair, fixed native stable ID input.
// Stream-declared source IDs are not proof of a repository commit or equality.
void MainWindow::buildPatchFileCompareWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("补丁标识 · 文件比较"),QStringLiteral("patch-id --stable"),true);patchFileComparePage_=f.page;f.page->setObjectName("patchFileCompareWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *p:{f.conditions,f.results}){p->setContentsMargins(6,6,6,6);p->setSpacing(4);}
    f.page->setStyleSheet(QStringLiteral("QWidget#patchFileCompareWorkbench QLabel#section {font-size:15px;} QWidget#patchFileCompareWorkbench QLabel#info, QWidget#patchFileCompareWorkbench QLabel#patchFileCompareSummary, QWidget#patchFileCompareWorkbench QLabel#patchFileCompareStatus {padding:3px 4px;} QWidget#patchFileCompareWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;} QWidget#patchFileCompareWorkbench QPushButton {padding:4px 8px;} QWidget#patchFileCompareWorkbench QLineEdit {padding:3px 6px;}"));
    for(auto *heading:f.heading->findChildren<QLabel*>()){heading->setWordWrap(false);heading->setSizePolicy(QSizePolicy::Maximum,QSizePolicy::Fixed);}
    // Only these two exact evidence editors scroll; do not hide their
    // actual receipt fields in nested scrollable result panes.
    for(int i=0;i<2;++i)if(auto *outer=qobject_cast<QScrollArea*>(f.split->widget(i))){auto *pane=outer->takeWidget();auto *old=f.split->replaceWidget(i,pane);delete old;}
    auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPixelSize(12);f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({400,400});
    for(int i=0;i<2;++i){
        auto *line=new QHBoxLayout;line->addWidget(label(i==0?tr("左侧补丁（只读）"):tr("右侧补丁（只读）"),"section"));
        auto *field=new QLineEdit;field->setObjectName(i==0?"patchFileCompareLeftFile":"patchFileCompareRightFile");field->setReadOnly(true);field->setFont(font);field->setMinimumWidth(0);field->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);patchFileCompareFile_[i]=field;line->addWidget(field,1);
        auto *choose=button(tr("选择文件"));choose->setObjectName(i==0?"patchFileCompareLeftChoose":"patchFileCompareRightChoose");patchFileCompareChoose_[i]=choose;line->addWidget(choose);f.outer->insertLayout(f.outer->indexOf(f.split),line);
        auto *pane=i==0?f.conditions:f.results;auto *title=label(i==0?tr("左侧实际原生记录"):tr("右侧实际原生记录"),"section");pane->addWidget(title);
        auto *e=new QPlainTextEdit;e->setObjectName(i==0?"patchFileCompareLeftEvidence":"patchFileCompareRightEvidence");e->setAccessibleName(i==0?tr("左侧输入摘要和原生补丁标识"):tr("右侧输入摘要和原生补丁标识"));e->setReadOnly(true);e->setFont(font);e->setWordWrapMode(QTextOption::WrapAnywhere);e->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Expanding);e->setMinimumSize(0,e->fontMetrics().lineSpacing()*8+18);patchFileCompareEvidence_[i]=e;pane->addWidget(e,1);
        connect(choose,&QPushButton::clicked,this,[this,i]{selectPatchFileCompareWorkbench(i);});
    }
    patchFileCompareSummary_=label(tr("请选择两份补丁文件；仅稳定模式，单条原生记录。"),"info");patchFileCompareSummary_->setObjectName("patchFileCompareSummary");f.outer->insertWidget(f.outer->indexOf(f.split),patchFileCompareSummary_);
    patchFileCompareStatus_=label(tr("尚未比较。"),"info");patchFileCompareStatus_->setObjectName("patchFileCompareStatus");f.resultActions->addWidget(patchFileCompareStatus_,1);
    auto *command=commandPreviewLabel(tr("只读比较 · 不应用、不发送"),"patchFileCompareCommand");command->setWordWrap(false);auto *scroll=commandPreviewPane(command,"patchFileCompareCommandScroll");f.actions->addWidget(scroll,1);scroll->ensurePolished();command->ensurePolished();scroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);scroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+scroll->horizontalScrollBar()->sizeHint().height()+2);
    patchFileCompareClose_=button(tr("取消 / 返回历史"));patchFileCompareClose_->setObjectName("patchFileCompareClose");f.actions->addWidget(patchFileCompareClose_);patchFileCompareRun_=button(tr("比较重复补丁"),true);patchFileCompareRun_->setObjectName("patchFileCompareRun");f.actions->addWidget(patchFileCompareRun_);pages_->addWidget(f.page);
    if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,patchFileCompareNav_,pages_,f.page);
    connect(patchFileCompareRun_,&QPushButton::clicked,this,&MainWindow::submitPatchFileCompareWorkbench);connect(patchFileCompareClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool visible=pages_->currentWidget()==patchFileComparePage_;if(patchFileCompareVisible_&&!visible){invalidatePatchFileCompareWorkbench();for(int i=0;i<2;++i){patchFileCompareInputs_[i]={};patchFileCompareFile_[i]->clear();patchFileCompareFile_[i]->setAccessibleDescription({});}}patchFileCompareVisible_=visible;updatePatchFileCompareWorkbench();});updatePatchFileCompareWorkbench();
}
bool MainWindow::patchFileCompareScope() const{
    return patchFileComparePage_&&hasRepo_&&handshaken_&&core_.ready()&&pages_->currentWidget()==patchFileComparePage_&&!patchFileCompareTree_.empty()&&patchFileCompareTree_==repo_.tree_id()&&patchFileCompareRepo_==repo_.repo_id()&&patchFileCompareHead_==repo_.head_oid();
}
void MainWindow::openPatchFileCompareWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==patchFileComparePage_)return;
    leavePreview();invalidatePatchFileCompareWorkbench();patchFileCompareTree_=repo_.tree_id();patchFileCompareRepo_=repo_.repo_id();patchFileCompareHead_=repo_.head_oid();pages_->setCurrentWidget(patchFileComparePage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(patchFileCompareNav_,0,6);updatePatchFileCompareWorkbench();
}
bool MainWindow::patchFileCompareSelectionMatches() const{
    if(!patchFileCompareScope()||patchFileCompareSelecting_||patchFileCompareInputs_[0].canonical==patchFileCompareInputs_[1].canonical)return false;
    for(const auto &input:patchFileCompareInputs_){if(input.path.isEmpty()||input.canonical.isEmpty()||input.identity.isEmpty()||input.bytes.isEmpty())return false;const auto observed=PatchSelectedInput::read(input.path,input.canonical);if(!observed||observed->identity!=input.identity||observed->bytes!=input.bytes)return false;}return true;
}
void MainWindow::selectPatchFileCompareWorkbench(int side){
    if(side<0||side>1||!patchFileCompareChoose_[side]->isEnabled()||patchFileCompareSelecting_)return;
    invalidatePatchFileCompareWorkbench();patchFileCompareInputs_[side]={};patchFileCompareFile_[side]->clear();patchFileCompareFile_[side]->setAccessibleDescription({});
    patchFileCompareSelecting_=true;const auto gen=generation_,epoch=patchFileCompareEpoch_;updatePatchFileCompareWorkbench();const auto path=QFileDialog::getOpenFileName(this,tr("选择补丁文件（只读）"));patchFileCompareSelecting_=false;
    if(path.isEmpty()||gen!=generation_||epoch!=patchFileCompareEpoch_||!patchFileCompareScope()){updatePatchFileCompareWorkbench();return;}
    // No explicit UNC or mapped Windows drives; mounted Unix files may
    // still be backed by remote storage, and are not claimed physically local.
    const auto observed=PatchSelectedInput::read(path);if(!observed){patchFileCompareStatus_->setText(tr("无法核验所选普通文件的完整字节。"));updatePatchFileCompareWorkbench();return;}
    patchFileCompareInputs_[side]={path,observed->canonical,observed->identity,observed->bytes};patchFileCompareFile_[side]->setText(observed->canonical);patchFileCompareFile_[side]->setAccessibleDescription(observed->canonical);patchFileCompareStatus_->setText(tr("选择变化；请明确比较两份输入。"));updatePatchFileCompareWorkbench();
}
void MainWindow::invalidatePatchFileCompareWorkbench(){
    if(!patchFileComparePage_)return;const bool own=patchFileComparePending_&&patchFileCompareSubmitted_&&active_&&!pending_&&active_->kind==Kind::PatchFileCompareWorkbench&&active_->request.request_id()==patchFileCompareRequest_&&active_->request.generation()==patchFileCompareGeneration_&&generation_==patchFileCompareGeneration_&&active_->request.has_patch_input()&&active_->request.patch_input().SerializeAsString()==patchFileCompareSubmitted_->SerializeAsString();
    ++patchFileCompareEpoch_;patchFileComparePending_=false;patchFileCompareSubmitted_.reset();patchFileCompareRequest_=patchFileCompareGeneration_=patchFileCompareSubmittedEpoch_=0;
    for(int i=0;i<2;++i){patchFileCompareResults_[i].reset();patchFileCompareEvidence_[i]->clear();}
    patchFileCompareSummary_->setText(tr("尚未取得当前双文件比较。"));patchFileCompareStatus_->setText(tr("旧选择已失效；请重新比较。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::patchFileCompareCurrent() const{
    return patchFileCompareScope()&&!active_&&!pending_&&!patchFileCompareSelecting_&&!patchFileComparePending_&&patchFileCompareResults_[0]&&patchFileCompareResults_[1]&&patchFileCompareGeneration_==generation_&&patchFileCompareSubmittedEpoch_==patchFileCompareEpoch_;
}
void MainWindow::updatePatchFileCompareWorkbench(){
    if(!patchFileComparePage_)return;const bool scope=patchFileCompareScope();const bool visible=pages_->currentWidget()==patchFileComparePage_;
    if((patchFileComparePending_||patchFileCompareResults_[0]||patchFileCompareResults_[1])&&(!scope||patchFileCompareGeneration_!=generation_||patchFileCompareSubmittedEpoch_!=patchFileCompareEpoch_))invalidatePatchFileCompareWorkbench();
    patchFileCompareNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());for(auto *choose:patchFileCompareChoose_)choose->setEnabled(scope&&!patchFileCompareSelecting_&&!pending_&&(!active_||active_->kind==Kind::PatchFileCompareWorkbench));
    patchFileCompareRun_->setEnabled(scope&&!active_&&!pending_&&!patchFileCompareSelecting_&&!patchFileCompareInputs_[0].bytes.isEmpty()&&!patchFileCompareInputs_[1].bytes.isEmpty()&&patchFileCompareInputs_[0].canonical!=patchFileCompareInputs_[1].canonical);
    patchFileCompareClose_->setEnabled(visible&&!patchFileCompareSelecting_);if(visible&&!scope)patchFileCompareStatus_->setText(tr("仓库上下文变化；请重新打开。"));if(visible&&!active_&&!pending_)setStatus(patchFileCompareStatus_->text());
}
void MainWindow::submitPatchFileCompareWorkbench(){
    updatePatchFileCompareWorkbench();if(!patchFileCompareRun_->isEnabled())return;if(!patchFileCompareSelectionMatches()){invalidatePatchFileCompareWorkbench();patchFileCompareStatus_->setText(tr("所选文件身份或字节变化；请重新选择。"));updatePatchFileCompareWorkbench();return;}
    invalidatePatchFileCompareWorkbench();queuePatchFileCompareWorkbench(0);
}
void MainWindow::queuePatchFileCompareWorkbench(int side){
    gitdock::v1::PatchInputQuery q;q.set_tree_id(patchFileCompareTree_);q.set_mode(gitdock::v1::PATCH_ID_INPUT);const auto &b=patchFileCompareInputs_[side].bytes;q.set_input(b.constData(),b.size());
    patchFileCompareSubmitted_=q;patchFileCompareSide_=side;patchFileComparePending_=true;patchFileCompareGeneration_=generation_+1;patchFileCompareRequest_=id_+1;patchFileCompareSubmittedEpoch_=patchFileCompareEpoch_;patchFileCompareStatus_->setText(side==0?tr("正在核验左侧实际输入。"):tr("正在核验右侧实际输入。"));
    gitdock::v1::Request r;*r.mutable_patch_input()=q;queue({Kind::PatchFileCompareWorkbench,std::move(r)});
}
void MainWindow::completePatchFileCompareWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!patchFileComparePending_||!patchFileCompareSubmitted_||job.request.request_id()!=patchFileCompareRequest_||job.request.generation()!=patchFileCompareGeneration_)return;
    const int side=patchFileCompareSide_;auto refuse=[this](const QString &s){invalidatePatchFileCompareWorkbench();patchFileCompareStatus_->setText(s);updatePatchFileCompareWorkbench();};const auto &q=*patchFileCompareSubmitted_;
    if(!current||!patchFileCompareScope()||patchFileCompareGeneration_!=generation_||patchFileCompareSubmittedEpoch_!=patchFileCompareEpoch_||!job.request.has_patch_input()||job.request.patch_input().SerializeAsString()!=q.SerializeAsString()||q.input()!=patchFileCompareInputs_[side].bytes.toStdString()||!patchFileCompareSelectionMatches()){refuse(tr("旧选择或原始字节已失效；不作等价判断。"));return;}
    if(!r.has_patch_input()){refuse(tr("原生查询未完成；不作等价判断。"));return;}const auto &v=r.patch_input();const auto raw=QByteArray::fromStdString(v.preview_text());
    if(v.tree_id()!=q.tree_id()||v.mode()!=q.mode()||!v.oid().empty()||v.input_digest()!=QCryptographicHash::hash(patchFileCompareInputs_[side].bytes,QCryptographicHash::Sha256).toHex().toStdString()||v.applicable()||v.files_size()||v.rows_size()||v.has_split_publication()||v.has_mail_parse()||v.has_apply_check()||!v.ephemeral_tree_oid().empty()){refuse(tr("原生补丁标识回执不一致。"));return;}
    if(v.status()!="ready"||!raw.endsWith('\n')||raw.count('\n')!=1){refuse(tr("不可计算或存在多条原生记录；不作双文件等价判断。"));return;}
    const auto fields=raw.chopped(1).split(' ');const auto width=repo_.object_format()=="sha256"?64:40;
    auto hex=[width](const QByteArray &s){return s.size()==width&&std::all_of(s.begin(),s.end(),[](char c){return (c>='0'&&c<='9')||(c>='a'&&c<='f');});};
    if(fields.size()!=2||!hex(fields[0])||!hex(fields[1])||fields[0]==QByteArray(width,'0')){refuse(tr("原生补丁标识格式不一致。"));return;}
    patchFileCompareResults_[side]=v;patchFileComparePending_=false;
    if(side==0){queuePatchFileCompareWorkbench(1);return;}
    if(!patchFileCompareResults_[0]){refuse(tr("左侧原生记录缺失；不作等价判断。"));return;}
    for(int i=0;i<2;++i){const auto &receipt=*patchFileCompareResults_[i];const auto pair=QByteArray::fromStdString(receipt.preview_text()).chopped(1).split(' ');
        patchFileCompareEvidence_[i]->setPlainText(tr("输入 SHA-256：\n%1\n稳定补丁标识：\n%2\n流声明来源（全零为未提供）：\n%3").arg(qs(receipt.input_digest()),QString::fromLatin1(pair[0]),QString::fromLatin1(pair[1])));}
    const bool equal=QByteArray::fromStdString(patchFileCompareResults_[0]->preview_text()).split(' ')[0]==fields[0];
    patchFileCompareSummary_->setText(equal?tr("稳定补丁等价候选；不表示提交对象或文件字节相同。流声明来源未验证为仓库提交。"):tr("稳定补丁标识不同；未观察到等价候选。流声明来源未验证为仓库提交。"));
    patchFileCompareStatus_->setText(tr("已核验两份原始输入；只读比较，未改变分支、索引或工作树。"));updatePatchFileCompareWorkbench();
}
