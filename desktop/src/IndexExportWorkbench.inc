// GD099-C: selected single ordinary root index member, same-name retained
// private copy and alternate. Never accept caller output directories or overwrite.
#include <QTextBlock>
namespace {
// The native receipt contains five exact fields with CJK labels and Latin
// hashes. A nominal fixed-font lineSpacing does not account for the actual
// CJK fallback line heights (the fifth cursor clipped even at 1600x900).
// Fit the real, unchanged document at its current width; no elision, font
// reduction, forced cursor/scroll position or dependence on test dimensions.
class IndexExportReceiptEdit final : public QPlainTextEdit {
    bool scheduled_=false;
    void scheduleHeight(){
        if(scheduled_)return;scheduled_=true;
        QTimer::singleShot(0,this,[this]{scheduled_=false;fitHeight();});
    }
    void fitHeight(){
        // Ignore transient pre-layout widths; the real document lane is
        // much wider at the application minimum. At any exceptionally
        // small viewport the editor still offers ordinary scrolling.
        if(!isVisible()||viewport()->width()<160)return;
        const auto margin=document()->documentMargin();
        const qreal width=std::max(qreal(1),qreal(viewport()->width())-2*margin);
        qreal actual=0,measured=0;
        // Measure each real block via the editor itself. The independent
        // QTextLayout also accounts for lazily laid-out offscreen blocks and
        // the effective document font and wrapping at the actual width.
        for(auto block=document()->begin();block.isValid();block=block.next()){
            actual+=blockBoundingRect(block).height();
            QTextLayout layout(block.text(),document()->defaultFont());
            auto option=document()->defaultTextOption();option.setWrapMode(QTextOption::WrapAnywhere);layout.setTextOption(option);
            layout.beginLayout();bool seen=false;
            for(;;){auto line=layout.createLine();if(!line.isValid())break;line.setLineWidth(width);measured+=line.height();seen=true;}
            layout.endLayout();if(!seen)measured+=fontMetrics().lineSpacing();
        }
        const int content=std::max(5*fontMetrics().lineSpacing(),int(std::max(actual,measured)+0.999));
        const int desired=content+2*int(margin+0.999)+2*frameWidth()+10;
        if(minimumHeight()!=desired||maximumHeight()!=desired)setFixedHeight(desired);
    }
protected:
    void resizeEvent(QResizeEvent *event)override{QPlainTextEdit::resizeEvent(event);scheduleHeight();}
    void showEvent(QShowEvent *event)override{QPlainTextEdit::showEvent(event);scheduleHeight();}
    void changeEvent(QEvent *event)override{QPlainTextEdit::changeEvent(event);if(event->type()==QEvent::FontChange||event->type()==QEvent::StyleChange)scheduleHeight();}
public:
    explicit IndexExportReceiptEdit(QWidget *parent=nullptr):QPlainTextEdit(parent){
        connect(this,&QPlainTextEdit::textChanged,this,[this]{scheduleHeight();});
    }
};
}
void MainWindow::buildIndexExportWorkbench(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("导出索引文件"),QStringLiteral("private index · no overwrite"),true);indexExportPage_=f.page;f.page->setObjectName("indexExportWorkbench");
    f.outer->setContentsMargins(8,8,8,8);f.outer->setSpacing(4);for(auto *p:{f.conditions,f.results}){p->setContentsMargins(6,6,6,6);p->setSpacing(4);}
    f.page->setStyleSheet(QStringLiteral("QWidget#indexExportWorkbench QLabel#section {font-size:15px;} QWidget#indexExportWorkbench QLabel#info, QWidget#indexExportWorkbench QLabel#indexExportBoundary, QWidget#indexExportWorkbench QLabel#indexExportStatus, QWidget#indexExportWorkbench QLabel#indexExportSummary {padding:3px 4px;} QWidget#indexExportWorkbench QLabel[commandPreview=\"true\"] {padding:3px 6px;} QWidget#indexExportWorkbench QPushButton {padding:4px 8px;} QWidget#indexExportWorkbench QLineEdit {padding:3px 6px;}"));
    // The actual path panes contain just their section headings and
    // real wrapped path editors; the editors already own their own scroll
    // views. Mount the existing pane widgets directly in the splitter to
    // avoid a second scroll viewport hiding entire evidence fields.
    for(int i=0;i<2;++i)if(auto *outer=qobject_cast<QScrollArea*>(f.split->widget(i))){
        auto *pane=outer->takeWidget();auto *old=f.split->replaceWidget(i,pane);delete old;
    }
    // Compact fixed labels occupy only their genuine one-line width; the
    // full digest, result receipt and status live outside the path panes.
    for(auto *heading:f.heading->findChildren<QLabel*>()){heading->setWordWrap(false);heading->setSizePolicy(QSizePolicy::Maximum,QSizePolicy::Fixed);}
    f.split->setStretchFactor(0,1);f.split->setStretchFactor(1,1);f.split->setSizes({400,400});auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPixelSize(12);
    auto *selected=new QHBoxLayout;selected->addWidget(label(tr("确切暂存文件名"),"section"));indexExportName_=new QLineEdit;indexExportName_->setObjectName("indexExportName");indexExportName_->setAccessibleName(tr("确切普通根文件名"));indexExportName_->setMaxLength(128);indexExportName_->setPlaceholderText(tr("例如 focus.txt；不接受目录或通配符"));indexExportName_->setMinimumWidth(0);indexExportName_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);indexExportName_->setFont(font);selected->addWidget(indexExportName_,1);f.outer->insertLayout(f.outer->indexOf(f.split),selected);
    auto *boundary=label(tr("仅选择单个普通根文件名；目标由应用分配。不覆盖旧文件，不读取实时工作区内容。"),"info");boundary->setObjectName("indexExportBoundary");f.outer->insertWidget(f.outer->indexOf(f.split),boundary);
    auto pathEditor=[font](const char *name,const QString &accessible){
        auto *editor=new QPlainTextEdit;editor->setObjectName(name);editor->setAccessibleName(accessible);editor->setReadOnly(true);editor->setFont(font);editor->setWordWrapMode(QTextOption::WrapAnywhere);editor->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Expanding);editor->setMinimumSize(0,editor->fontMetrics().lineSpacing()*3+18);return editor;
    };
    indexExportEvidence_=new IndexExportReceiptEdit;indexExportEvidence_->setObjectName("indexExportEvidence");indexExportEvidence_->setAccessibleName(tr("索引快照、索引身份、暂存对象与输出摘要"));indexExportEvidence_->setReadOnly(true);indexExportEvidence_->setFont(font);indexExportEvidence_->setWordWrapMode(QTextOption::WrapAnywhere);indexExportEvidence_->setMinimumWidth(0);indexExportEvidence_->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);indexExportEvidence_->setFixedHeight(indexExportEvidence_->fontMetrics().lineSpacing()*5+18);f.outer->insertWidget(f.outer->indexOf(f.split),indexExportEvidence_);
    auto *prior=label(tr("原有同名索引副本（保留）"),"section");prior->setObjectName("indexExportPriorHeading");f.conditions->addWidget(prior);indexExportPrior_=pathEditor("indexExportPrior",tr("保留的原私有副本路径"));f.conditions->addWidget(indexExportPrior_,1);
    auto *fresh=label(tr("实际独立索引副本"),"section");fresh->setObjectName("indexExportOutputHeading");f.results->addWidget(fresh);indexExportOutput_=pathEditor("indexExportOutput",tr("已核验的新私有副本完整位置"));f.results->addWidget(indexExportOutput_,1);
    indexExportSummary_=label(tr("尚未导出。"),"info");indexExportSummary_->setObjectName("indexExportSummary");f.outer->insertWidget(f.outer->indexOf(f.split)+1,indexExportSummary_);
    indexExportStatus_=label(tr("请输入确切普通根文件名。"),"info");indexExportStatus_->setObjectName("indexExportStatus");f.outer->insertWidget(f.outer->indexOf(indexExportSummary_)+1,indexExportStatus_);
    // One genuine action row, not a second copy-only row consuming height.
    f.outer->removeItem(f.resultActions);delete f.resultActions;f.resultActions=nullptr;
    auto *command=commandPreviewLabel(tr("仅应用私有新文件 · 关闭仓库后清理"),"indexExportCommand");command->setWordWrap(false);auto *scroll=commandPreviewPane(command,"indexExportCommandScroll");f.actions->addWidget(scroll,1);scroll->ensurePolished();command->ensurePolished();scroll->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);scroll->setFixedHeight(std::max(command->minimumHeight(),command->sizeHint().height())+scroll->horizontalScrollBar()->sizeHint().height()+2);
    indexExportCopy_=button(tr("复制新位置"));indexExportCopy_->setObjectName("indexExportCopy");f.actions->addWidget(indexExportCopy_);
    indexExportClose_=button(tr("取消 / 返回历史"));indexExportClose_->setObjectName("indexExportClose");f.actions->addWidget(indexExportClose_);indexExportRun_=button(tr("导出暂存副本"),true);indexExportRun_->setObjectName("indexExportRun");f.actions->addWidget(indexExportRun_);indexExportFresh_=button(tr("另存独立副本"));indexExportFresh_->setObjectName("indexExportFresh");f.actions->addWidget(indexExportFresh_);pages_->addWidget(f.page);
    if(auto *side=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(side,indexExportNav_,pages_,f.page);
    connect(indexExportName_,&QLineEdit::textChanged,this,[this]{invalidateIndexExportWorkbench();updateIndexExportWorkbench();});connect(indexExportRun_,&QPushButton::clicked,this,[this]{submitIndexExportWorkbench(false);});connect(indexExportFresh_,&QPushButton::clicked,this,[this]{submitIndexExportWorkbench(true);});connect(indexExportClose_,&QPushButton::clicked,this,[this]{pages_->setCurrentWidget(historyPage_);});
    connect(indexExportCopy_,&QPushButton::clicked,this,[this]{if(!indexExportCurrent()||indexExportCurrentPath_.isEmpty())return;const auto observed=PatchSelectedInput::read(indexExportCurrentPath_,indexExportCurrentPath_);if(!observed||observed->identity!=indexExportOutputIdentity_||observed->bytes!=indexExportOutputBytes_){indexExportStatus_->setText(tr("当前副本身份或字节已变化；未复制路径。"));updateIndexExportWorkbench();return;}QApplication::clipboard()->setText(indexExportCurrentPath_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{const bool visible=pages_->currentWidget()==indexExportPage_;if(indexExportVisible_&&!visible)invalidateIndexExportWorkbench();indexExportVisible_=visible;updateIndexExportWorkbench();});updateIndexExportWorkbench();
}
void MainWindow::openIndexExportWorkbench(){
    if(!hasRepo_||active_||pending_||!handshaken_||!core_.ready()||pages_->currentWidget()==indexExportPage_)return;
    leavePreview();invalidateIndexExportWorkbench();indexExportTree_=repo_.tree_id();indexExportRepo_=repo_.repo_id();indexExportHead_=repo_.head_oid();indexExportName_->clear();pages_->setCurrentWidget(indexExportPage_);if(auto *side=findChild<QScrollArea*>("sidebarScroll"))side->ensureWidgetVisible(indexExportNav_,0,6);updateIndexExportWorkbench();
}
std::optional<QString> MainWindow::indexExportPrivatePath(const QString &directory,const QString &name) const{
    // The typed core receipt is a private files directory, not a user
    // output path. Only the exact selected portable root member is read.
    auto local=QDir::fromNativeSeparators(directory);
#ifdef Q_OS_WIN
    // The Rust private cache path is canonicalized as a Windows verbatim
    // drive path. Convert only that fixed local-drive syntax, never UNC or
    // another namespace, before the normal localDrive and cache checks.
    if(local.startsWith(QStringLiteral("//?/"))&&QRegularExpression(QStringLiteral("^[A-Za-z]:/")).match(local.mid(4)).hasMatch())local=local.mid(4);
#endif
    if(!PatchSelectedInput::localDrive(local))return {};
    const QFileInfo files(local);if(!files.isAbsolute()||!files.isDir()||files.isSymLink()||files.fileName()!="files")return {};
    const QFileInfo cache(files.absolutePath());if(cache.isSymLink()||!QRegularExpression(QStringLiteral("^gitdock-private-index-v2-[A-Za-z0-9]{16}$")).match(cache.fileName()).hasMatch())return {};
    const auto temp=QFileInfo(QDir::tempPath()).canonicalFilePath();if(temp.isEmpty()||QFileInfo(cache.absolutePath()).canonicalFilePath()!=temp)return {};
    const QFileInfo member(QDir(files.absoluteFilePath()).filePath(name));const auto canonical=member.canonicalFilePath();if(!member.isFile()||member.isSymLink()||member.fileName()!=name||canonical.isEmpty()||QFileInfo(canonical).fileName()!=name||QFileInfo(canonical).absolutePath()!=files.canonicalFilePath())return {};
    return canonical;
}
std::optional<gitdock::v1::PrivateExportQuery> MainWindow::indexExportQuery() const{
    if(!indexExportPage_||!hasRepo_||!handshaken_||!core_.ready()||pages_->currentWidget()!=indexExportPage_||indexExportTree_!=repo_.tree_id()||indexExportRepo_!=repo_.repo_id()||indexExportHead_!=repo_.head_oid())return {};
    const auto name=indexExportName_->text();
    static const QRegularExpression portable(QStringLiteral("^[A-Za-z0-9](?:[A-Za-z0-9._-]{0,126}[A-Za-z0-9_-])?$"));
    static const QRegularExpression reserved(QStringLiteral("^(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:\\.|$)"),QRegularExpression::CaseInsensitiveOption);
    if(!portable.match(name).hasMatch()||portable.match(name).capturedLength()!=name.size()||reserved.match(name).hasMatch())return {};
    gitdock::v1::PrivateExportQuery q;q.set_tree_id(indexExportTree_);q.set_mode("index");q.add_paths(utf8(name));q.set_confirm_private(true);q.set_expected_snapshot(indexExportExpectedSnapshot_);q.set_expected_index_identity(indexExportExpectedIdentity_);return q;
}
void MainWindow::invalidateIndexExportWorkbench(){
    if(!indexExportPage_)return;const bool own=indexExportPending_&&indexExportSubmitted_&&active_&&!pending_&&active_->kind==Kind::IndexExportWorkbench&&active_->request.request_id()==indexExportRequest_&&active_->request.generation()==indexExportGeneration_&&generation_==indexExportGeneration_&&active_->request.has_private_export()&&active_->request.private_export().SerializeAsString()==indexExportSubmitted_->SerializeAsString();
    ++indexExportEpoch_;indexExportPending_=false;indexExportSubmitted_.reset();indexExportResult_.reset();indexExportRequest_=indexExportGeneration_=indexExportSubmittedEpoch_=0;indexExportCurrentPath_.clear();indexExportPriorPath_.clear();indexExportPriorIdentity_.clear();indexExportPriorBytes_.clear();indexExportOutputIdentity_.clear();indexExportOutputBytes_.clear();indexExportCollisionPreserved_=false;indexExportExpectedSnapshot_.clear();indexExportExpectedIdentity_.clear();
    indexExportOutput_->clear();indexExportPrior_->clear();indexExportEvidence_->clear();indexExportEvidence_->setAccessibleDescription({});indexExportSummary_->setText(tr("尚未导出当前索引文件。"));indexExportStatus_->setText(tr("选择变化；请明确导出。旧私有副本不再作为当前结果。"));if(own){++generation_;cancelActive();}
}
bool MainWindow::indexExportCurrent() const{
    auto q=indexExportQuery();return q&&!active_&&!pending_&&!indexExportPending_&&indexExportSubmitted_&&indexExportResult_&&indexExportGeneration_==generation_&&indexExportSubmittedEpoch_==indexExportEpoch_&&q->SerializeAsString()==indexExportSubmitted_->SerializeAsString();
}
void MainWindow::updateIndexExportWorkbench(){
    if(!indexExportPage_)return;const bool visible=pages_->currentWidget()==indexExportPage_;const bool scope=visible&&hasRepo_&&handshaken_&&core_.ready()&&!indexExportTree_.empty()&&indexExportTree_==repo_.tree_id()&&indexExportRepo_==repo_.repo_id()&&indexExportHead_==repo_.head_oid();const auto q=indexExportQuery();
    if((indexExportPending_||indexExportResult_)&&(!q||!indexExportSubmitted_||indexExportGeneration_!=generation_||indexExportSubmittedEpoch_!=indexExportEpoch_||q->SerializeAsString()!=indexExportSubmitted_->SerializeAsString()))invalidateIndexExportWorkbench();
    const bool current=indexExportCurrent(),hasCopy=current&&!indexExportCurrentPath_.isEmpty()&&indexExportResult_->status()=="private_exported";
    indexExportNav_->setEnabled(hasRepo_&&!active_&&!pending_&&handshaken_&&core_.ready());indexExportName_->setEnabled(scope);indexExportRun_->setEnabled(q&&!active_&&!pending_&&!hasCopy);indexExportFresh_->setEnabled(hasCopy&&!indexExportOutputIdentity_.isEmpty());indexExportCopy_->setEnabled(hasCopy&&!indexExportOutputIdentity_.isEmpty());indexExportClose_->setEnabled(visible);
    if(visible&&!scope)indexExportStatus_->setText(tr("仓库上下文变化；请重新打开。"));if(visible&&!active_&&!pending_)setStatus(indexExportStatus_->text());
}
void MainWindow::submitIndexExportWorkbench(bool fresh){
    updateIndexExportWorkbench();auto q=indexExportQuery();if(!q||!(fresh?indexExportFresh_:indexExportRun_)->isEnabled())return;
    QString previous;QByteArray identity,bytes;
    if(fresh){const auto path=indexExportPrivatePath(QFileInfo(indexExportCurrentPath_).absolutePath(),indexExportName_->text());const auto observed=path?PatchSelectedInput::read(*path,*path):std::nullopt;
        if(!observed){indexExportStatus_->setText(tr("原有同名文件无法在受限预算内核验；保留旧文件，不另存。"));updateIndexExportWorkbench();return;}
        previous=*path;identity=observed->identity;bytes=observed->bytes;q->set_expected_snapshot(indexExportResult_->snapshot_id());q->set_expected_index_identity(indexExportResult_->index_identity());}
    invalidateIndexExportWorkbench();indexExportExpectedSnapshot_=q->expected_snapshot();indexExportExpectedIdentity_=q->expected_index_identity();indexExportPriorPath_=previous;indexExportPriorIdentity_=identity;indexExportPriorBytes_=bytes;
    if(fresh)indexExportPrior_->setPlainText(previous);
    indexExportSubmitted_=q;indexExportPending_=true;indexExportGeneration_=generation_+1;indexExportRequest_=id_+1;indexExportSubmittedEpoch_=indexExportEpoch_;indexExportStatus_->setText(fresh?tr("已有同名文件；正在请求另一个独立位置，不覆盖。"):tr("正在导出明确选择的暂存文件。"));
    gitdock::v1::Request r;*r.mutable_private_export()=*q;queue({Kind::IndexExportWorkbench,std::move(r)});
}
void MainWindow::completeIndexExportWorkbench(const Job &job,const gitdock::v1::Response &r,bool current){
    if(!indexExportPending_||!indexExportSubmitted_||job.request.request_id()!=indexExportRequest_||job.request.generation()!=indexExportGeneration_)return;
    const auto q=indexExportQuery();auto refuse=[this](const QString &s){invalidateIndexExportWorkbench();indexExportStatus_->setText(s);updateIndexExportWorkbench();};
    if(!current||!q||indexExportGeneration_!=generation_||indexExportSubmittedEpoch_!=indexExportEpoch_||!job.request.has_private_export()||job.request.private_export().SerializeAsString()!=q->SerializeAsString()||q->SerializeAsString()!=indexExportSubmitted_->SerializeAsString()){refuse(tr("旧选择已失效；私有副本未作为当前结果展示。"));return;}
    if(!r.has_private_export()){refuse(tr("未取得核验回执；原索引可能变化，不会重试或覆盖。"));return;}const auto &v=r.private_export();
    if(!v.has_selection()||v.selection().SerializeAsString()!=q->SerializeAsString()||!v.private_only()){refuse(tr("索引导出回应不一致。"));return;}
    if(v.status()!="private_exported"||!exactPrivateExportOutput(v,repo_.object_format()=="sha256"?64u:40u)||v.rows_size()!=1||v.rows(0).path_key()!=q->paths(0)||
       (!q->expected_snapshot().empty()&&v.snapshot_id()!=q->expected_snapshot())||(!q->expected_index_identity().empty()&&v.index_identity()!=q->expected_index_identity())){
        refuse(tr("未取得当前普通索引文件的完整回读证据；不展示路径。"));return;
    }
    const auto output=indexExportPrivatePath(qs(v.output_path()),indexExportName_->text());if(!output){refuse(tr("实际私有输出位置无法核验；不展示路径。"));return;}
    if(!indexExportPriorPath_.isEmpty()){
        if(*output==indexExportPriorPath_){refuse(tr("另存位置与原有位置相同；拒绝声明成功。"));return;}
        const auto observed=PatchSelectedInput::read(indexExportPriorPath_,indexExportPriorPath_);
        if(!observed||observed->identity!=indexExportPriorIdentity_||observed->bytes!=indexExportPriorBytes_){refuse(tr("原有同名文件身份或内容已变化；不声明保留核验成功。"));return;}
        indexExportCollisionPreserved_=true;
    }
    const auto &row=v.rows(0);const auto hash=qs(row.sha256());
    // Reobserve bounded nonempty copies before offering another operation;
    // larger/empty outputs retain only the verified core receipt.
    if(row.size()>0&&row.size()<=384*1024){
        const auto observed=PatchSelectedInput::read(*output,*output);
        if(!observed||quint64(observed->bytes.size())!=row.size()||QCryptographicHash::hash(observed->bytes,QCryptographicHash::Sha256).toHex().toStdString()!=row.sha256()){refuse(tr("新副本的独立身份或字节复核失败。"));return;}
        indexExportOutputIdentity_=observed->identity;indexExportOutputBytes_=observed->bytes;
    }
    indexExportPending_=false;indexExportResult_=v;indexExportCurrentPath_=*output;indexExportOutput_->setPlainText(*output);
    indexExportEvidence_->setPlainText(tr("快照：%1\n索引身份：%2\n暂存 blob：%3\n模式：%4 · %5 字节\nSHA-256：%6").arg(qs(v.snapshot_id()),qs(v.index_identity()),qs(row.oid()),QString::number(row.mode(),8)).arg(qulonglong(row.size())).arg(hash));indexExportEvidence_->setAccessibleDescription(hash);
    indexExportSummary_->setText(indexExportCollisionPreserved_?tr("原有同名文件身份及字节不变；同一索引快照的新位置已独立回读。"):tr("私有副本已回读核验。当前同名文件已存在，只允许另存独立位置或取消。"));indexExportStatus_->setText(tr("未修改真实索引或工作区；关闭仓库后清理私有副本。"));updateIndexExportWorkbench();
}
