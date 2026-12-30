// Local files only. No mail/network endpoint exists in this dialog.
bool MainWindow::replaceablePatchInput() const {
    if(!hasRepo_||!active_||pending_||cancelSent_||pages_->currentWidget()!=historyPage_||
       active_->kind!=Kind::PatchInput||active_->request.generation()!=generation_||!active_->request.has_patch_input())return false;
    const auto &input=active_->request.patch_input();
    return input.tree_id()==repo_.tree_id()&&!input.explicitly_publish_split()&&
        (input.mode()==gitdock::v1::PATCH_TRAILERS||input.mode()==gitdock::v1::PATCH_STRIPSPACE||
         (input.mode()==gitdock::v1::PATCH_APPLY_CHECK&&qs(input.oid())==(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_)));
}
void MainWindow::openPatchMailTools(){
    if(!hasRepo_)return;
    if(active_){if(replaceablePatchInput())queryPatchInput(active_->request.patch_input().mode());return;}
    leavePreview();pages_->setCurrentWidget(historyPage_);
    QDialog d(this);d.setWindowTitle(tr("本地补丁与邮件"));auto *l=column(&d);l->addWidget(label(tr("只处理固定提交与显式选中的本地文件。补丁文件可能包含真实源代码、作者及邮箱；不会自动联网、发送、上传或应用到当前仓库。")));
    int action=-1;auto add=[&](const QString&name,int id){auto *b=button(name);l->addWidget(b);connect(b,&QPushButton::clicked,&d,[&,id]{action=id;d.accept();});};
    add(tr("生成补丁系列"),0);add(tr("生成本地合入请求摘要"),1);
    add(tr("检查补丁是否可应用（私有索引）"),gitdock::v1::PATCH_APPLY_CHECK+10);
    add(tr("解析单封邮件"),gitdock::v1::PATCH_MAIL_PARSE+10);add(tr("拆分邮箱文件并预览邮件清单"),gitdock::v1::PATCH_MAIL_SPLIT+10);
    add(tr("按序导入邮件补丁预演（私有索引）"),gitdock::v1::PATCH_MAIL_IMPORT_CHECK+10);
    add(tr("计算补丁文件标识"),gitdock::v1::PATCH_ID_INPUT+10);add(tr("解析提交附加信息"),gitdock::v1::PATCH_TRAILERS+10);add(tr("规范提交说明"),gitdock::v1::PATCH_STRIPSPACE+10);
    const auto gen=generation_;const auto tree=repo_.tree_id();
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(action==0||action==1)queryPatchExport(action==1);else if(action>=10)queryPatchInput(action-10);
}
void MainWindow::queryPatchExport(bool summary){
    if(!hasRepo_||active_||repo_.head_oid().empty())return;
    QDialog d(this);d.setWindowTitle(summary?tr("生成本地合入请求"):tr("生成本地补丁系列"));auto *l=column(&d);
    auto *base=new QLineEdit(baseOid_,&d);base->setObjectName("patchExportBase");auto *tip=new QLineEdit(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_,&d);tip->setObjectName("patchExportTip");
    l->addWidget(label(tr("范围起点（完整提交 ID，排除自身）")));l->addWidget(base);l->addWidget(label(tr("终点（完整提交 ID）")));l->addWidget(tip);
    auto *cover=new QCheckBox(tr("包含封面（草稿身份占位，不可直接发送）"),&d);cover->setChecked(true);l->addWidget(cover);cover->setVisible(!summary);
    auto *ref=new QLineEdit(&d);ref->setObjectName("patchRequestRemoteRef");ref->setPlaceholderText("refs/remotes/origin/main");auto *refLabel=label(tr("本地远程跟踪引用（可选；不是服务器发布确认）"));l->addWidget(refLabel);l->addWidget(ref);refLabel->setVisible(summary);ref->setVisible(summary);
    auto *localRead=new QCheckBox(tr("明确同意只读核验所选已登记本地接收器的 main（不联网）"),&d);localRead->setObjectName("patchRequestLocalConsent");localRead->setVisible(summary);localRead->setEnabled(false);l->addWidget(localRead);
    connect(ref,&QLineEdit::textChanged,&d,[localRead](const QString &s){localRead->setChecked(false);const QRegularExpression exact("^refs/remotes/[A-Za-z0-9][A-Za-z0-9._-]{0,63}/main$");localRead->setEnabled(exact.match(s.trimmed()).hasMatch());});
    for(auto *input:{base,tip})connect(input,&QLineEdit::textChanged,&d,[localRead]{localRead->setChecked(false);});
    l->addWidget(label(tr("至多8条线性提交。生成的补丁字节可包含真实作者邮箱和源代码，只有另存时写入你选择的新文件，不会自动发送。")));
    auto *b=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel,&d);
    b->button(QDialogButtonBox::Ok)->setText(summary?tr("生成本地摘要"):tr("生成本地清单"));b->button(QDialogButtonBox::Ok)->setProperty("primary",true);
    b->button(QDialogButtonBox::Cancel)->setText(tr("取消"));
    l->addWidget(b);connect(b,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    const auto gen=generation_;const auto tree=repo_.tree_id();
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_patch_export();q->set_tree_id(tree);q->set_base_oid(utf8(base->text().trimmed()));q->set_tip_oid(utf8(tip->text().trimmed()));q->set_cover_letter(!summary&&cover->isChecked());q->set_request_summary(summary);if(summary){q->set_remote_ref(utf8(ref->text().trimmed()));q->set_explicitly_read_local_receiver(localRead->isEnabled()&&localRead->isChecked());}queue({Kind::PatchExport,std::move(r)});
}
void MainWindow::queryPatchInput(int mode,const gitdock::v1::PatchInputQuery *initial){
    if(!hasRepo_||pending_)return;
    const bool replacing=replaceablePatchInput()&&active_->request.patch_input().mode()==mode;
    if(active_&&!replacing)return;
    std::optional<gitdock::v1::PatchInputQuery> retired;quint64 retiredId=0;
    if(replacing){
        retired=active_->request.patch_input();retiredId=active_->request.request_id();
        // Retire before opening a nested selection modal. Even a genuine
        // old successful response arriving in that modal is stale.
        ++generation_;setStatus(mode==gitdock::v1::PATCH_APPLY_CHECK?tr("旧补丁检查已失效；请选择当前补丁并重新检查。未应用任何补丁。"):tr("旧说明查询已失效；请选择新输入并重新查询。"));updateControls();
    }
    const auto gen=generation_;const auto tree=repo_.tree_id();QByteArray bytes,fileIdentity;QString selectedPath,canonical;QString fixed=detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_;bool strip=false;
    auto retiredStillActive=[&]{return retiredId&&active_&&active_->kind==Kind::PatchInput&&active_->request.request_id()==retiredId;};
    auto abandon=[&]{if(retiredStillActive()&&!pending_)cancelActive();if(replacing&&mode==gitdock::v1::PATCH_APPLY_CHECK&&gen==generation_&&hasRepo_&&tree==repo_.tree_id()&&pages_->currentWidget()==historyPage_)setStatus(tr("旧补丁检查已失效；请重新检查当前输入。未应用任何补丁。"));updateControls();};
    if(mode==gitdock::v1::PATCH_STRIPSPACE){
        QDialog d(this);d.setWindowTitle(tr("规范提交说明"));auto *l=column(&d);
        if(replacing){auto *notice=label(tr("旧查询已失效；请编辑当前说明和规则，重新查询。不覆盖手工提交草稿。"),"info");notice->setObjectName("patchStripRetiredNotice");l->addWidget(notice);}
        auto *edit=new QTextEdit(&d);edit->setObjectName("patchStripInput");const auto *previous=retired?&*retired:initial;edit->setPlainText(previous?qs(previous->input()):commitMessageDraft_);l->addWidget(edit);auto *check=new QCheckBox(tr("移除注释（Git 默认 #）"),&d);check->setObjectName("patchStripComments");check->setChecked(!previous||previous->strip_comments());l->addWidget(check);
        auto *b=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel,&d);l->addWidget(b);connect(b,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);if(d.exec()!=QDialog::Accepted){abandon();return;}bytes=edit->toPlainText().toUtf8();strip=check->isChecked();
    }else{
        const auto path=QFileDialog::getOpenFileName(this,replacing?(mode==gitdock::v1::PATCH_APPLY_CHECK?tr("重新选择当前补丁（旧检查已失效，只读）"):tr("重新选择本地输入（旧查询已失效，只读）")):tr("选择本地输入文件（只读）"));if(path.isEmpty()){abandon();return;}
        if(mode==gitdock::v1::PATCH_APPLY_CHECK){
            auto observed=PatchSelectedInput::read(path);
            if(!observed){setStatus(tr("无法核验所选普通补丁文件的原始身份与完整字节；请重新选择并检查。"));abandon();return;}
            selectedPath=path;canonical=observed->canonical;fileIdentity=observed->identity;bytes=observed->bytes;
        }else{
            QFileInfo info(path);if(!info.isFile()||info.isSymLink()||info.size()>384*1024){setStatus(tr("只接受普通本地文件，最大384 KiB。"));abandon();return;}
            QFile file(path);if(!file.open(QIODevice::ReadOnly)){setStatus(tr("无法读取所选文件。"));abandon();return;}bytes=file.read(384*1024+1);
            if(bytes.size()!=info.size()||QFileInfo(path).isSymLink()||QFileInfo(path).canonicalFilePath()!=info.canonicalFilePath()||QFileInfo(path).lastModified()!=info.lastModified()){setStatus(tr("文件在读取时发生变化，请重新选择。"));abandon();return;}
        }
    }
    const bool emptyAllowed=mode==gitdock::v1::PATCH_ID_INPUT||mode==gitdock::v1::PATCH_TRAILERS||mode==gitdock::v1::PATCH_STRIPSPACE;
    if((bytes.isEmpty()&&!emptyAllowed)||bytes.size()>384*1024||!hasRepo_||pending_||(active_&&!retiredStillActive())||gen!=generation_||tree!=repo_.tree_id()||pages_->currentWidget()!=historyPage_){setStatus(tr("输入为空、超预算或仓库上下文已变化。"));abandon();return;}
    if((mode==gitdock::v1::PATCH_APPLY_CHECK||mode==gitdock::v1::PATCH_MAIL_IMPORT_CHECK)&&fixed!=(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_)){setStatus(tr("固定目标已变化，请重新选择补丁并检查。"));abandon();return;}
    gitdock::v1::Request r;auto *q=r.mutable_patch_input();q->set_tree_id(tree);q->set_mode(static_cast<gitdock::v1::PatchInputMode>(mode));q->set_input(bytes.constData(),bytes.size());q->set_strip_comments(strip);
    if(mode==gitdock::v1::PATCH_APPLY_CHECK||mode==gitdock::v1::PATCH_MAIL_IMPORT_CHECK)q->set_oid(utf8(fixed));
    Job job{Kind::PatchInput,std::move(r)};job.patchApplySelectedPath=selectedPath;job.patchApplyCanonical=canonical;job.patchApplyFileIdentity=fileIdentity;queue(std::move(job));
}
namespace {
template<class Files> bool validPatchFiles(const Files &files){
    if(files.size()>9)return false;size_t total=0;QSet<QString> seen;
    for(const auto &f:files){const auto name=qs(f.name());static const QRegularExpression allowed("^(?:[0-9]{4}(?:-cover-letter)?\\.(?:patch|eml)|message\\.txt|patch\\.diff)$");
        total+=f.data().size();if(total>384*1024||!allowed.match(name).hasMatch()||seen.contains(name)||f.recipient_hints_size()>8||f.embedded_addresses()!=(f.recipient_hints_size()>0))return false;seen.insert(name);}
    return true;
}
// The native filename grammar is already validated and bounded. Reserve
// its measured complete width (and type/bytes/address policy) before giving
// only the subject the remaining viewport. Do not rewrite actual subjects,
// filenames or the mail bytes. A genuinely small dialog scrolls horizontally
// rather than reducing a fixed filename or warning to an ambiguous ellipsis.
class PatchReviewTableSizing final : public QObject {
    QTableWidget *table_;bool pending_=false,dirty_=true;
    int subjectWidth_=-1;
    int completeWidth(int column)const{
        const QFontMetrics fm(table_->font()),heading(table_->horizontalHeader()->font());
        int width=heading.horizontalAdvance(table_->horizontalHeaderItem(column)->text())+32;
        for(int i=0;i<table_->rowCount();++i)if(const auto *item=table_->item(i,column))
            width=std::max(width,fm.horizontalAdvance(item->text())+26);
        return std::max(72,width);
    }
    void schedule(bool dirty=false){
        dirty_=dirty_||dirty;if(pending_)return;pending_=true;
        QTimer::singleShot(0,this,[this]{pending_=false;update();});
    }
    void update(){
        bool changed=false;
        for(const int column:{0,2,3}){
            const auto width=completeWidth(column);
            if(table_->columnWidth(column)!=width){table_->setColumnWidth(column,width);changed=true;}
        }
        const auto current=table_->columnWidth(1);
        if(subjectWidth_!=current){subjectWidth_=current;changed=true;}
        if(changed||dirty_){dirty_=false;table_->resizeRowsToContents();}
    }
public:
    explicit PatchReviewTableSizing(QTableWidget *table):QObject(table),table_(table){
        table_->installEventFilter(this);table_->viewport()->installEventFilter(this);
        connect(table_->horizontalHeader(),&QHeaderView::sectionResized,this,[this](int,int,int){schedule();});
        connect(table_->model(),&QAbstractItemModel::dataChanged,this,[this]{schedule(true);});
        // Complete initial widths before the first visible layout; queued
        // events recalculate if platform fonts or scrollbar geometry settle.
        update();schedule(true);
    }
private:
    bool eventFilter(QObject *obj,QEvent *event)override{
        if(event->type()==QEvent::Resize||event->type()==QEvent::Show)schedule();
        else if(event->type()==QEvent::FontChange||event->type()==QEvent::StyleChange)schedule(true);
        return QObject::eventFilter(obj,event);
    }
};
QTableWidgetItem *patchNameItem(const QString &name){
    auto *item=new QTableWidgetItem(name);item->setToolTip(name);item->setData(Qt::AccessibleTextRole,name);return item;
}
QTableWidgetItem *patchSubjectItem(const QString &subject){
    auto *item=new QTableWidgetItem(subject);
    // The subject is actual core-returned bounded metadata, not a rewritten
    // translation. A plain-escaped tooltip only exposes that same subject.
    item->setToolTip("<qt>"+subject.toHtmlEscaped()+"</qt>");return item;
}
void configurePatchReviewTable(QTableWidget *table,const QString &name){
    table->setAccessibleName(name);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->verticalHeader()->hide();table->setShowGrid(false);
    table->verticalHeader()->setMinimumSectionSize(34);table->verticalHeader()->setDefaultSectionSize(46);
    table->horizontalHeader()->setMinimumSectionSize(72);
    for(const int column:{0,2,3})table->horizontalHeader()->setSectionResizeMode(column,QHeaderView::Fixed);
    table->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);
    table->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);table->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);
    // The bounded wrapping helper is presentation-only; use it on variable
    // subject text, never on the fixed complete filename/policy columns.
    table->setItemDelegateForColumn(1,new StructureWrapDelegate(table,3));
    new PatchReviewTableSizing(table);
}
QPushButton *patchCopyName(QTableWidget *table,QDialog *dialog,const char *objectName){
    auto *copy=button(QObject::tr("复制所选文件名"));copy->setObjectName(objectName);
    copy->setAccessibleName(QObject::tr("复制实际完整文件名"));copy->setEnabled(false);
    auto update=[table,copy]{copy->setEnabled(table->currentRow()>=0&&!table->selectedItems().isEmpty()&&table->item(table->currentRow(),0));};
    QObject::connect(table,&QTableWidget::itemSelectionChanged,dialog,update);
    QObject::connect(table,&QTableWidget::currentCellChanged,dialog,[update](int,int,int,int){update();});
    QObject::connect(copy,&QPushButton::clicked,dialog,[table]{
        if(table->currentRow()>=0&&!table->selectedItems().isEmpty())if(auto *item=table->item(table->currentRow(),0))
            QApplication::clipboard()->setText(item->text());
    });
    return copy;
}
}
#include "PatchSplitOutput.inc"
void MainWindow::saveSplitMailFiles(const gitdock::v1::PatchInputQuery &input,const gitdock::v1::PatchInputResult &preview){
    const auto &files=preview.files();
    if(!exactSplitFiles(files)||!hasRepo_||active_||pages_->currentWidget()!=historyPage_||input.tree_id()!=repo_.tree_id())return;
    const auto tree=repo_.tree_id();const auto gen=generation_;
    auto current=[&]{return hasRepo_&&!active_&&tree==repo_.tree_id()&&gen==generation_&&pages_->currentWidget()==historyPage_;};
    while(current()){
        const auto selected=QFileDialog::getExistingDirectory(this,tr("选择拆分邮件另存目录（只新建，不覆盖）"));if(selected.isEmpty()||!current())return;
        const auto canonical=QFileInfo(selected).canonicalFilePath();
#ifdef Q_OS_WIN
        const auto cs=Qt::CaseInsensitive;
#else
        const auto cs=Qt::CaseSensitive;
#endif
        bool safe=!canonical.isEmpty()&&!QFileInfo(selected).isSymLink()&&QDir::cleanPath(QFileInfo(selected).absoluteFilePath()).compare(QDir::cleanPath(canonical),cs)==0;
        for(const auto &root:{repo_.root(),repo_.git_dir(),repo_.common_dir()}){
            const auto value=QDir::cleanPath(qs(root)),path=QDir::cleanPath(canonical);
            if(path.compare(value,cs)==0||path.startsWith(value+"/",cs))safe=false;
        }
        QStringList collisions;
        if(safe)for(const auto &f:files){const QFileInfo info(QDir(canonical).filePath(qs(f.name())));if(info.exists()||info.isSymLink())collisions<<qs(f.name());}
#ifdef Q_OS_LINUX
        if(safe&&collisions.isEmpty()){
            QMessageBox confirm(QMessageBox::Question,tr("确认只新建拆分邮件"),tr("在所选目录仅新建 %1 个实际编号文件；原文件不会被覆盖。发送、上传和应用均不会发生。").arg(files.size()),QMessageBox::Yes|QMessageBox::Cancel,this);confirm.setObjectName("patchSplitPublishConfirm");confirm.setDefaultButton(QMessageBox::Cancel);confirm.setTextFormat(Qt::PlainText);
            if(confirm.exec()!=QMessageBox::Yes||!current())return;
            gitdock::v1::Request req;auto *q=req.mutable_patch_input();*q=input;q->set_explicitly_publish_split(true);q->set_destination_directory(utf8(canonical));q->clear_expected_split_sha256();
            for(const auto &f:files)q->add_expected_split_sha256(QCryptographicHash::hash(QByteArray::fromStdString(f.data()),QCryptographicHash::Sha256).toHex().toStdString());
            queue({Kind::PatchInput,std::move(req)});return;
        }
#endif
        // Read-only portable collision/reselection. On unsupported platforms
        // there is deliberately no fallback to a path-based local writer.
        QDialog report(this);report.setObjectName("patchSplitOutputReceipt");report.setWindowTitle(tr("拆分邮件另存回执"));report.resize(760,440);auto *l=column(&report);
        const auto reason=!safe?tr("请选择仓库与 Git 元数据之外的实际目录；未写入。"):!collisions.isEmpty()?tr("编号已占用：本次未开始写入。旧文件保持不变。"):tr("当前平台未核验严格锚定目录输出；只读预览，不写入。");
        auto *status=label(reason+tr("\n已核验完成 0 项；未发送、未上传、未应用。"),"info");status->setObjectName("patchSplitOutputStatus");l->addWidget(status);
        auto *rows=new QTableWidget(files.size(),2,&report);rows->setObjectName("patchSplitOutputRows");rows->setHorizontalHeaderLabels({tr("实际编号"),tr("输出回执")});rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->horizontalHeader()->setStretchLastSection(true);
        for(int i=0;i<files.size();++i){const auto name=qs(files.Get(i).name());rows->setItem(i,0,new QTableWidgetItem(name));rows->setItem(i,1,new QTableWidgetItem(collisions.contains(name)?tr("编号占用 · 保留原项"):tr("未写入")));}l->addWidget(rows,1);
        auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&report);buttons->button(QDialogButtonBox::Close)->setText(tr("取消 / 关闭"));connect(buttons,&QDialogButtonBox::rejected,&report,&QDialog::reject);
        bool retry=false;auto *another=buttons->addButton(tr("选择其他另存目录"),QDialogButtonBox::ActionRole);another->setObjectName("patchSplitOutputChooseAnother");connect(another,&QPushButton::clicked,&report,[&]{retry=true;report.accept();});l->addWidget(buttons);report.exec();if(!retry)return;
    }
}
void MainWindow::showSplitPublication(const gitdock::v1::PatchInputQuery &q,const gitdock::v1::PatchInputResult &r){
    using namespace gitdock::v1;
    if(!exactSplitPublication(r,q)){offline(tr("拆分输出回执不一致；请核对原所选目录，不要重放。"));return;}
    const auto &p=r.split_publication();const auto gen=generation_;QDialog d(this);d.setObjectName("patchSplitOutputReceipt");d.setWindowTitle(tr("拆分邮件另存回执"));d.resize(760,470);auto *l=column(&d);
    auto *status=label(splitPublicationSummary(p)+tr("\n不覆盖旧文件；未发送、未上传、未应用。"),"info");status->setObjectName("patchSplitOutputStatus");l->addWidget(status);
    auto *rows=new QTableWidget(p.members_size(),3,&d);rows->setObjectName("patchSplitOutputRows");rows->setHorizontalHeaderLabels({tr("实际编号"),tr("输出回执"),tr("实际候选字节")});rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->horizontalHeader()->setStretchLastSection(true);
    bool any=false;for(int i=0;i<p.members_size();++i){const auto &m=p.members(i);QString state;switch(m.state()){
        case PATCH_SPLIT_PUBLISHED_VERIFIED:state=tr("已新建并回读校验");any=true;break;
        case PATCH_SPLIT_PUBLISHED_UNVERIFIED:state=tr("已公布未核验 · 不计完成");any=true;break;
        case PATCH_SPLIT_BLOCKED:state=tr("未通过安全目标或空闲核验 · 停止");break;
        default:state=tr("未写入");break;}
        rows->setItem(i,0,new QTableWidgetItem(qs(m.file_name())));rows->setItem(i,1,new QTableWidgetItem(state));rows->setItem(i,2,new QTableWidgetItem(QString::number(static_cast<qulonglong>(m.bytes()))));}
    l->addWidget(rows,1);auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&d);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    bool retry=false;auto *again=buttons->addButton(tr("重新拆分并另选目录"),QDialogButtonBox::ActionRole);again->setObjectName("patchSplitOutputChooseAnother");again->setEnabled(!any&&p.source_rechecked());connect(again,&QPushButton::clicked,&d,[&]{retry=true;d.accept();});l->addWidget(buttons);d.exec();
    if(retry&&hasRepo_&&!active_&&gen==generation_&&q.tree_id()==repo_.tree_id()&&pages_->currentWidget()==historyPage_){gitdock::v1::Request req;*req.mutable_patch_input()=q;req.mutable_patch_input()->set_explicitly_publish_split(false);req.mutable_patch_input()->clear_destination_directory();req.mutable_patch_input()->clear_expected_split_sha256();queue({Kind::PatchInput,std::move(req)});}
}
void MainWindow::savePatchFiles(const google::protobuf::RepeatedPtrField<gitdock::v1::PatchMailFile> &files){
    if(!validPatchFiles(files)||files.empty()||!hasRepo_||active_)return;
    if(std::any_of(files.begin(),files.end(),[](const auto &f){return f.status()=="partial_unverified";})){setStatus(tr("邮件候选未完整核验，不作为有效文件另存。"));return;}
    const auto tree=repo_.tree_id();const auto gen=generation_;auto current=[&]{return hasRepo_&&!active_&&tree==repo_.tree_id()&&gen==generation_&&pages_->currentWidget()==historyPage_;};
    while(current()){
    const auto selected=QFileDialog::getExistingDirectory(this,tr("选择另存目录（不会覆盖）"));if(selected.isEmpty()||!current())return;
    const auto canonical=QFileInfo(selected).canonicalFilePath();
#ifdef Q_OS_WIN
    const auto cs=Qt::CaseInsensitive;
#else
    const auto cs=Qt::CaseSensitive;
#endif
    if(canonical.isEmpty()||QFileInfo(selected).isSymLink()||QDir::cleanPath(QFileInfo(selected).absoluteFilePath()).compare(QDir::cleanPath(canonical),cs)!=0){setStatus(tr("请选择实际目录（不接受链接目录）。"));return;}
    for(const auto &root:{repo_.root(),repo_.git_dir(),repo_.common_dir()}){
        auto value=QDir::cleanPath(qs(root));auto path=QDir::cleanPath(canonical);if(path.compare(value,cs)==0||path.startsWith(value+"/",cs)){setStatus(tr("另存目录必须位于当前源仓库和 Git 元数据之外。"));return;}
    }
    QDir dir(canonical);QStringList occupied;for(const auto &f:files){QFileInfo info(dir.filePath(qs(f.name())));if(info.exists()||info.isSymLink())occupied<<qs(f.name());}
    if(!occupied.isEmpty()){
        QMessageBox warning(QMessageBox::Warning,tr("同名文件"),tr("目标目录已有同名项：%1。此次未开始写入，未覆盖任何文件。可另选目录或取消。").arg(occupied.join(tr("、"))),QMessageBox::Ok,this);
        warning.setObjectName("patchSaveDuplicateWarning");warning.setTextFormat(Qt::PlainText);
        auto *retry=warning.addButton(tr("选择其他另存目录"),QMessageBox::ActionRole);retry->setObjectName("patchSaveChooseAnother");warning.button(QMessageBox::Ok)->setText(tr("取消"));warning.setDefaultButton(QMessageBox::Ok);warning.setEscapeButton(warning.button(QMessageBox::Ok));warning.exec();
        if(warning.clickedButton()==retry&&current())continue;return;
    }
    int written=0;for(const auto &f:files){if(QFileInfo(selected).canonicalFilePath().compare(canonical,cs)!=0||QFileInfo(selected).isSymLink()){QMessageBox::warning(this,tr("另存停止"),tr("目录已变化。已完成 %1 项，未继续。").arg(written));return;}QFile out(dir.filePath(qs(f.name())));if(!out.open(QIODevice::WriteOnly|QIODevice::NewOnly)||out.write(f.data().data(),static_cast<qint64>(f.data().size()))!=static_cast<qint64>(f.data().size())||!out.flush()){QMessageBox::warning(this,tr("另存停止"),tr("已完成 %1 个新文件；剩余文件未写入或当前文件写入不完整，不覆盖已有文件。").arg(written));return;}++written;}
    setStatus(tr("已另存 %1 个本地新文件；未发送或应用。").arg(written));return;
    }
}
void MainWindow::previewMailDelivery(const google::protobuf::RepeatedPtrField<gitdock::v1::PatchMailFile> &files){
    if(!validPatchFiles(files)||files.empty()||!hasRepo_||active_||pages_->currentWidget()!=historyPage_)return;
    const auto tree=repo_.tree_id();const auto gen=generation_;auto current=[&]{return hasRepo_&&!active_&&tree==repo_.tree_id()&&gen==generation_&&pages_->currentWidget()==historyPage_;};
    if(std::any_of(files.begin(),files.end(),[](const auto &f){return f.status()=="partial_unverified";})){setStatus(tr("邮件候选未完整核验，不进入发送草稿。"));return;}
    bool ok=false;QString recipient;
    {
        QInputDialog input(this);input.setWindowTitle(tr("邮件草稿复核（不发送）"));input.setLabelText(tr("拟定目标邮箱，仅用于本地清单"));
        input.setInputMode(QInputDialog::TextInput);input.setTextEchoMode(QLineEdit::Normal);
        input.setOkButtonText(tr("复核本地草稿"));input.setCancelButtonText(tr("取消"));
        ok=input.exec()==QDialog::Accepted;if(ok)recipient=input.textValue();
    }
    static const QRegularExpression email("^[^\\s@,;<>]+@[^\\s@,;<>]+\\.[^\\s@,;<>]+$");
    if(!ok||!current()||recipient.size()>254||!email.match(recipient).hasMatch()){setStatus(tr("未提供有效邮箱；未发送或上传。"));return;}
    QDialog d(this);d.resize(960,640);d.setWindowTitle(tr("邮件发送 / 上传草稿复核"));auto *l=column(&d);l->setSpacing(10);
    auto *title=new QHBoxLayout;title->addWidget(label(tr("发信草稿预览"),"title"));title->addWidget(label(QString::number(files.size()),"info"));title->addStretch();title->addWidget(label(tr("仅本地 / 不发送"),"info"));l->addLayout(title);
    auto *destination=label();destination->setObjectName("patchDeliveryRecipient");l->addWidget(destination);
    auto *edit=new QLineEdit(recipient);edit->setObjectName("patchDeliveryRecipientEdit");edit->setAccessibleName(tr("本地草稿拟定目标邮箱"));edit->setMaxLength(1024);auto *review=button(tr("重新复核当前输入"));review->setObjectName("patchDeliveryRecheck");
    auto *editRow=new QHBoxLayout;editRow->addWidget(label(tr("拟定邮箱")));editRow->addWidget(edit,1);editRow->addWidget(review);l->addLayout(editRow);
    auto *scopeStatus=label();scopeStatus->setObjectName("patchDeliveryReviewStatus");l->addWidget(scopeStatus);
    auto *scopeDigest=new QLineEdit;scopeDigest->setObjectName("patchDeliveryScopeDigest");scopeDigest->setReadOnly(true);scopeDigest->setAccessibleName(tr("本地复核范围摘要（不是发送授权）"));scopeDigest->setPlaceholderText(tr("未复核当前输入"));l->addWidget(scopeDigest);
    // A typed, ephemeral local receipt covers exactly this native candidate
    // sequence and recipient. It cannot authorize any upload or send; it is
    // never persisted, transmitted or reused after an input edit.
    struct LocalMailDraftReview {QString recipient,digest;quint64 sequence;};
    std::optional<LocalMailDraftReview> reviewed;quint64 sequence=0;
    auto validRecipient=[&]{return edit->text().size()<=254&&email.match(edit->text()).hasMatch();};
    auto invalidate=[&]{reviewed.reset();scopeDigest->clear();scopeDigest->setToolTip({});destination->setText(tr("原草稿范围已失效；请重新复核当前拟定邮箱。"));scopeStatus->setText(tr("当前输入尚未复核 · 旧摘要已撤销 · 不允许发送或上传。"));review->setEnabled(current()&&validRecipient());};
    auto recheck=[&]{
        if(!current()||!validRecipient()){invalidate();return;}
        QCryptographicHash hash(QCryptographicHash::Sha256);
        auto bind=[&](const QByteArray &v){hash.addData(QByteArray::number(v.size()));hash.addData(QByteArray(":"));hash.addData(v);};
        bind(QByteArray("GitDock-local-mail-review-v1"));bind(QByteArray::fromStdString(tree));bind(QByteArray::number(gen));bind(QByteArray::number(++sequence));bind(edit->text().toUtf8());
        for(const auto &file:files)bind(QByteArray::fromStdString(file.SerializeAsString()));
        reviewed=LocalMailDraftReview{edit->text(),QString::fromLatin1(hash.result().toHex()),sequence};destination->setText(tr("拟定目标：%1").arg(reviewed->recipient));scopeStatus->setText(tr("本地复核 #%1 · 当前输入已复核 · 不授予发送权限。").arg(reviewed->sequence));scopeDigest->setText(reviewed->digest);scopeDigest->setToolTip(reviewed->digest);review->setEnabled(false);
    };
    connect(edit,&QLineEdit::textChanged,&d,[&]{invalidate();});connect(review,&QPushButton::clicked,&d,[&]{recheck();});recheck();
    auto *zero=label(tr("已发送 0，已上传 0；以下只为本地预览。嵌入地址未经确认，不会使用。"),"info");zero->setObjectName("patchDeliveryZero");l->addWidget(zero);
    auto *t=new QTableWidget(files.size(),4,&d);t->setObjectName("patchDeliveryRows");t->setHorizontalHeaderLabels({tr("次序 / 文件"),tr("主题"),tr("字节"),tr("地址策略")});
    for(int i=0;i<files.size();++i){
        const auto &f=files.Get(i);t->setItem(i,0,patchNameItem(qs(f.name())));t->setItem(i,1,patchSubjectItem(qs(f.subject())));
        t->setItem(i,2,new QTableWidgetItem(QString::number(f.data().size())));
        auto *policy=new QTableWidgetItem(f.embedded_addresses()?tr("含额外地址，未确认"):tr("仅拟定目标"));
        policy->setData(Qt::AccessibleTextRole,policy->text());
        if(f.embedded_addresses()){
            policy->setForeground(Qt::red);QStringList hints;for(const auto &v:f.recipient_hints())hints<<qs(v);
            policy->setToolTip("<qt>"+policy->text().toHtmlEscaped()+"<br>"+hints.join('\n').toHtmlEscaped().replace("\n","<br>")+"</qt>");
        }else policy->setToolTip(policy->text());
        t->setItem(i,3,policy);
    }
    configurePatchReviewTable(t,tr("实际本地邮件草稿与地址策略清单"));l->addWidget(t,1);
    auto *warning=label(tr("额外地址仅供复核，不会作为实际收件人；发送和上传功能均未开放。"));
    warning->setObjectName("patchDeliveryPolicyWarning");warning->setStyleSheet("background:#FFF4DF;color:#9B5D0C;padding:8px;border-radius:6px;");l->addWidget(warning);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Close,&d);b->button(QDialogButtonBox::Close)->setText(tr("关闭"));
    auto *send=b->addButton(tr("发送 / 上传（未开放）"),QDialogButtonBox::ActionRole);send->setObjectName("patchDeliverySendBlocked");send->setEnabled(false);
    auto *footer=new QHBoxLayout;footer->addWidget(patchCopyName(t,&d,"patchDeliveryCopyName"));footer->addStretch();footer->addWidget(b);
    connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addLayout(footer);d.exec();
}
void MainWindow::showPatchExport(const gitdock::v1::PatchExportQuery &q,const gitdock::v1::PatchExportResult &r){
    if(!r.has_query()||r.query().SerializeAsString()!=q.SerializeAsString()||q.tree_id()!=repo_.tree_id()||!validPatchFiles(r.files())||r.summary().size()>32*1024||(q.request_summary()&&!r.files().empty())||(!q.request_summary()&&!r.summary().empty())){offline(tr("补丁生成响应不一致"));return;}
    if(pages_->currentWidget()!=historyPage_)return;
    const auto len=repo_.object_format()=="sha256"?64u:40u;auto valid=[len](const std::string &oid){return oid.size()==len&&oid.find_first_not_of("0123456789abcdef")==std::string::npos&&oid.find_first_not_of('0')!=std::string::npos;};
    const auto receiver=r.receiver_state();const bool actual=receiver==gitdock::v1::PATCH_RECEIVER_MATCH||receiver==gitdock::v1::PATCH_RECEIVER_MISMATCH;
    if((!r.observed_remote_oid().empty()&&!valid(r.observed_remote_oid()))||
        r.local_tracking_matches()!=(!r.observed_remote_oid().empty()&&r.observed_remote_oid()==q.tip_oid())||
        (q.remote_ref().empty()&&!r.observed_remote_oid().empty())||
        (!q.explicitly_read_local_receiver()&&(receiver!=gitdock::v1::PATCH_RECEIVER_NOT_REQUESTED||!r.receiver_main_oid().empty()))||
        (q.explicitly_read_local_receiver()&&(!q.request_summary()||q.remote_ref().empty()||
            (receiver!=gitdock::v1::PATCH_RECEIVER_UNKNOWN&&receiver!=gitdock::v1::PATCH_RECEIVER_ABSENT&&!actual)))||
        ((actual||receiver==gitdock::v1::PATCH_RECEIVER_ABSENT)?r.receiver_observed_unix_ms()<=0:r.receiver_observed_unix_ms()!=0)||
        (actual?(!valid(r.receiver_main_oid())||((receiver==gitdock::v1::PATCH_RECEIVER_MATCH)!=(r.receiver_main_oid()==q.tip_oid()))):!r.receiver_main_oid().empty())||
        (q.request_summary()&&r.summary().find("DRAFT ONLY:") == std::string::npos)){offline(tr("合入请求接收器观测不一致"));return;}
    QDialog d(this);d.resize(950,560);d.setWindowTitle(q.request_summary()?tr("本地合入请求草稿"):tr("生成补丁系列"));auto *l=column(&d);
    auto *range=label(q.request_summary()?tr("固定范围：%1..%2。仅本地产生，不发送、上传或联网。").arg(qs(q.base_oid()),qs(q.tip_oid())):
        tr("固定范围（排除起点）\n起点：%1\n终点：%2").arg(qs(q.base_oid()),qs(q.tip_oid())));
    range->setToolTip(range->text());l->addWidget(range);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Close,&d);b->button(QDialogButtonBox::Close)->setText(tr("关闭"));connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(q.request_summary()){
        auto *tracking=label(q.remote_ref().empty()?tr("未选择跟踪引用；远程发布状态未知。"):tr("本地跟踪引用：%1\n期望尖端：%2\n本地观察：%3 · %4").arg(qs(q.remote_ref()),qs(q.tip_oid()),r.observed_remote_oid().empty()?tr("未确认"):qs(r.observed_remote_oid()),r.local_tracking_matches()?tr("匹配（本地记录）"):tr("未找到或不一致")));
        tracking->setObjectName("patchRequestTracking");tracking->setTextFormat(Qt::PlainText);l->addWidget(tracking);
        QString observed;
        switch(receiver){
        case gitdock::v1::PATCH_RECEIVER_MATCH:observed=tr("已核验本地接收器 main 与期望尖端匹配：%1。").arg(qs(r.receiver_main_oid()));break;
        case gitdock::v1::PATCH_RECEIVER_MISMATCH:observed=tr("已核验本地接收器 main 与期望尖端不一致：%1。未发布期望尖端。").arg(qs(r.receiver_main_oid()));break;
        case gitdock::v1::PATCH_RECEIVER_ABSENT:observed=tr("已核验本地接收器尚无 main；未发布期望尖端。");break;
        case gitdock::v1::PATCH_RECEIVER_UNKNOWN:observed=tr("所选接收器未通过核验；实际尖端未知，不能视为不存在。");break;
        default:observed=tr("未授权读取本地接收器；实际尖端未知。");break;
        }
        if(r.receiver_observed_unix_ms()>0)observed+=tr("\n本地观测时间：%1").arg(QDateTime::fromMSecsSinceEpoch(r.receiver_observed_unix_ms(),Qt::UTC).toLocalTime().toString(Qt::ISODate));
        auto *receiverStatus=label(observed+tr("\n真实网络远程发布状态未知。仅供本地草稿，不可直接发送。"),"info");receiverStatus->setObjectName("patchRequestReceiver");receiverStatus->setTextFormat(Qt::PlainText);l->addWidget(receiverStatus);
        auto *send=blocked(tr("发送请求（未开放）"));send->setObjectName("patchRequestSendBlocked");l->addWidget(send);
        // The widget is dialog-owned, but this block-local pointer variable
        // dies before d.exec(). The click happens later: retain its value.
        auto *edit=new QTextEdit(&d);edit->setObjectName("patchRequestSummary");edit->setPlainText(qs(r.summary()));l->addWidget(edit);auto *copy=button(tr("复制可编辑请求摘要"));connect(copy,&QPushButton::clicked,&d,[edit]{QApplication::clipboard()->setText(edit->toPlainText());});l->addWidget(copy);l->addWidget(b);
    }else{
        auto *heading=new QHBoxLayout;heading->addWidget(label(tr("输出清单"),"title"));heading->addWidget(label(QString::number(r.files_size()),"info"));heading->addStretch();heading->addWidget(label(tr("本地候选 · 不联网"),"info"));l->addLayout(heading);
        auto *t=new QTableWidget(r.files_size(),4,&d);t->setObjectName("patchExportRows");t->setHorizontalHeaderLabels({tr("文件名"),tr("主题"),tr("类型"),tr("字节")});
        for(int i=0;i<r.files_size();++i){const auto &f=r.files(i);t->setItem(i,0,patchNameItem(qs(f.name())));t->setItem(i,1,patchSubjectItem(qs(f.subject())));t->setItem(i,2,new QTableWidgetItem(f.cover()?tr("封面"):tr("补丁")));t->setItem(i,3,new QTableWidgetItem(QString::number(f.data().size())));}
        configurePatchReviewTable(t,tr("实际生成的本地补丁系列候选文件"));l->addWidget(t,1);
        l->addWidget(label(tr("实际生成的主题及封面占位符保留原样。另存时明确选择目录，同名文件不覆盖；仅本地产生，不发送、上传或联网。"),"info"));
        auto *save=button(tr("另存全部新文件"),true);save->setObjectName("patchExportSave");save->setEnabled(r.files_size()>0);connect(save,&QPushButton::clicked,&d,[&]{savePatchFiles(r.files());});
        auto *preview=button(tr("预览发送 / 上传草稿"));preview->setObjectName("patchExportDelivery");preview->setEnabled(r.files_size()>0);connect(preview,&QPushButton::clicked,&d,[&]{previewMailDelivery(r.files());});
        auto *actions=new QHBoxLayout;actions->addWidget(patchCopyName(t,&d,"patchExportCopyName"));actions->addStretch();actions->addWidget(preview);actions->addWidget(b);actions->addWidget(save);l->addLayout(actions);
    }
    d.exec();
}
namespace {
bool exactMailParseResult(const gitdock::v1::PatchInputResult &r,qsizetype bytes){
    using namespace gitdock::v1;
    if(!r.has_mail_parse()||r.applicable()||r.rows_size()!=0||!r.ephemeral_tree_oid().empty()||!r.preview_text().empty())return false;
    const auto &m=r.mail_parse();if(!m.native_exit_known()||m.range_start()>m.range_end_exclusive()||m.range_end_exclusive()>quint64(bytes)||m.recognized_author().size()>1027||m.recognized_subject().size()>1027)return false;
    if(m.transfer_check()!=MAIL_TRANSFER_CHECK_NATIVE_ONLY&&m.transfer_check()!=MAIL_TRANSFER_CHECK_TOP_LEVEL_BASE64&&m.transfer_check()!=MAIL_TRANSFER_CHECK_TOP_LEVEL_QUOTED_PRINTABLE)return false;
    if(!m.partial()){if(r.status()!="parsed"||m.native_exit_code()!=0||m.native_warning_observed()||m.reason()!=MAIL_PARSE_REASON_UNSPECIFIED||!m.message_present()||!m.patch_present()||m.range_start()!=0||m.range_end_exclusive()!=0)return false;}
    else{
        if(r.status()!="parsed_partial")return false;
        const auto why=m.reason();const bool range=m.range_start()<m.range_end_exclusive();
        if(why==MAIL_PARSE_REASON_BASE64_MALFORMED){if(m.transfer_check()!=MAIL_TRANSFER_CHECK_TOP_LEVEL_BASE64||!range)return false;}
        else if(why==MAIL_PARSE_REASON_QUOTED_PRINTABLE_MALFORMED){if(m.transfer_check()!=MAIL_TRANSFER_CHECK_TOP_LEVEL_QUOTED_PRINTABLE||!range)return false;}
        else if(why==MAIL_PARSE_REASON_AMBIGUOUS_TRANSFER){if(m.transfer_check()!=MAIL_TRANSFER_CHECK_NATIVE_ONLY||!range)return false;}
        else if(why==MAIL_PARSE_REASON_NATIVE_REJECTED){if(m.native_exit_code()==0||range)return false;}
        else if(why==MAIL_PARSE_REASON_OUTPUT_INCOMPLETE){if(m.native_exit_code()!=0||m.native_warning_observed()||(m.message_present()&&m.patch_present())||range)return false;}
        else if(why==MAIL_PARSE_REASON_NATIVE_WARNING){if(m.native_exit_code()!=0||!m.native_warning_observed()||range)return false;}
        else return false;
    }
    bool message=false,patch=false;for(const auto &f:r.files()){
        if(f.name()=="message.txt"&&!message)message=true;else if(f.name()=="patch.diff"&&!patch)patch=true;else return false;
        if(f.author()!=m.recognized_author()||f.subject()!=m.recognized_subject()||f.cover()||f.status()!=(m.partial()?"partial_unverified":""))return false;
    }
    return message==m.message_present()&&patch==m.patch_present();
}
QString recoveredMailPreview(const std::string &raw){
    const auto size=std::min<size_t>(raw.size(),4096);auto text=QString::fromUtf8(raw.data(),qsizetype(size));
    QString safe;safe.reserve(text.size());for(const auto ch:text){const auto n=ch.unicode();if((n<0x20&&n!='\n'&&n!='\r'&&n!='\t')||n==0x7f||(n>=0x202a&&n<=0x202e)||(n>=0x2066&&n<=0x2069))safe+=QStringLiteral("\\u%1").arg(n,4,16,QChar('0'));else safe+=ch;}
    if(raw.size()>size)safe+=QObject::tr("\n（仅显示前 4096 字节；未完整核验）");return safe;
}
}
void MainWindow::showPatchInput(const gitdock::v1::PatchInputQuery &q,const gitdock::v1::PatchInputResult &r,const QString &selectedPath,const QString &canonical,const QByteArray &identity){
    const auto bytes=QByteArray(q.input().data(),q.input().size());const auto hash=QCryptographicHash::hash(bytes,QCryptographicHash::Sha256).toHex();
    if(r.tree_id()!=q.tree_id()||q.tree_id()!=repo_.tree_id()||r.mode()!=q.mode()||r.oid()!=q.oid()||QByteArray::fromStdString(r.input_digest())!=hash||!validPatchFiles(r.files())||r.rows_size()>1000||r.preview_text().size()>384*1024){offline(tr("补丁输入响应与内容摘要不一致"));return;}
    if(q.explicitly_publish_split()){showSplitPublication(q,r);return;}
    if(r.has_split_publication()){offline(tr("未授权公布拆分文件，回执异常"));return;}
    if(pages_->currentWidget()!=historyPage_)return;
    const bool idInput=q.mode()==gitdock::v1::PATCH_ID_INPUT,trailers=q.mode()==gitdock::v1::PATCH_TRAILERS,stripspace=q.mode()==gitdock::v1::PATCH_STRIPSPACE;
    if(idInput||trailers||stripspace){
        const auto unavailable=idInput?"not_computable":trailers?"no_trailers":"empty_normalized";
        bool valid=r.files().empty()&&r.rows().empty()&&!r.applicable()&&r.ephemeral_tree_oid().empty()&&q.oid().empty()&&
            ((r.status()==unavailable&&r.preview_text().empty())||(r.status()=="ready"&&!qs(r.preview_text()).trimmed().isEmpty()));
        if(idInput&&r.status()=="ready"){
            const auto len=repo_.object_format()=="sha256"?64u:40u;auto hex=[len](const std::string &v){return v.size()==len&&v.find_first_not_of("0123456789abcdef")==std::string::npos;};
            const auto records=QByteArray::fromStdString(r.preview_text()).split('\n');
            if(records.isEmpty()||!records.last().isEmpty())valid=false;
            for(int i=0;i+1<records.size();++i){const auto fields=records.at(i).split(' ');if(fields.size()!=2||!hex(fields.at(0).toStdString())||!hex(fields.at(1).toStdString())||fields.at(0).count('0')==int(len)){valid=false;break;}}
        }
        if(!valid){offline(tr("补丁标识或附加字段结果不一致"));return;}
    }
    const bool apply=q.mode()==gitdock::v1::PATCH_APPLY_CHECK;
    if(!apply&&r.has_apply_check()){offline(tr("非补丁检查响应包含异常检查证据"));return;}
    if(apply){
        using namespace gitdock::v1;
        if(qs(q.oid())!=(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_)){setStatus(tr("固定目标已变化，旧预检未展示。请重新检查当前输入。"));return;}
        // Only file-origin apply checks carry a UI-local selected identity.
        // Text drafts have no source file and remain bound to their exact
        // typed immutable request. Never publish an old file success when
        // its selected path or bytes changed while the native reply was away.
        if(!selectedPath.isEmpty()||!canonical.isEmpty()||!identity.isEmpty()){
            const auto observed=selectedPath.isEmpty()||canonical.isEmpty()||identity.isEmpty()?std::nullopt:PatchSelectedInput::read(selectedPath,canonical);
            if(!observed||observed->identity!=identity||observed->bytes!=bytes){setStatus(tr("所选补丁文件身份或内容已变化，旧补丁检查已失效；请重新检查当前输入。未应用任何补丁。"));return;}
        }
        bool valid=r.files().empty()&&r.preview_text().empty()&&r.ephemeral_tree_oid().empty()&&!r.has_mail_parse()&&!r.has_split_publication();
        if(r.rows_size()==0)valid=valid&&r.status()=="empty_patch"&&!r.applicable()&&!r.has_apply_check();
        else valid=valid&&r.has_apply_check()&&r.apply_check().private_index_unchanged()&&
            r.applicable()==(r.apply_check().native_exit_code()==0)&&r.status()==(r.applicable()?"applicable":"rejected")&&
            r.apply_check().native_exit_code()>=0&&r.apply_check().native_exit_code()<=255;
        auto diagnosticPathSafe=[](const QByteArray &path){return !path.isEmpty()&&std::all_of(path.begin(),path.end(),[](unsigned char c){return (c>='a'&&c<='z')||(c>='A'&&c<='Z')||(c>='0'&&c<='9')||QByteArray("._-/ ").contains(char(c));});};
        QHash<QByteArray,int> paths;bool allDiagnosticPathsSafe=true;for(const auto &row:r.rows()){const auto path=QByteArray::fromStdString(row.path_key());if(++paths[path]>1||!diagnosticPathSafe(path))allDiagnosticPathsSafe=false;}
        for(const auto &row:r.rows()){
            const auto path=QByteArray::fromStdString(row.path_key());const auto state=row.observation();
            bool pathSafe=!path.isEmpty()&&path.size()<=4096&&!path.contains('\0');
            for(const auto &part:path.split('/'))if(part.isEmpty()||part=="."||part=="..")pathSafe=false;
            if(!pathSafe||row.checked()!=r.applicable()||(r.applicable()!=(state==PATCH_APPLY_PASSED))||
                (state!=PATCH_APPLY_UNLOCATED&&state!=PATCH_APPLY_PASSED&&state!=PATCH_APPLY_CONTEXT_FAILED&&state!=PATCH_APPLY_FILE_FAILED&&state!=PATCH_APPLY_TARGET_MISSING&&state!=PATCH_APPLY_TARGET_OCCUPIED)||
                (state==PATCH_APPLY_CONTEXT_FAILED?(row.failed_old_lines_size()<1||row.failed_old_lines_size()>64):row.failed_old_lines_size()!=0)){valid=false;break;}
            if(state!=PATCH_APPLY_UNLOCATED&&state!=PATCH_APPLY_PASSED){
                if(!allDiagnosticPathsSafe||paths.value(path)!=1){valid=false;break;}
            }
            for(int i=1;i<row.failed_old_lines_size();++i)if(row.failed_old_lines(i-1)>=row.failed_old_lines(i)){valid=false;break;}
        }
        if(!valid){offline(tr("补丁检查结果或失败位置不一致，请重新检查"));return;}
    }
    const bool mail=q.mode()==gitdock::v1::PATCH_MAIL_PARSE,split=q.mode()==gitdock::v1::PATCH_MAIL_SPLIT;
    if(split&&(r.status()!="split"||!exactSplitFiles(r.files())||!r.rows().empty()||r.applicable()||!r.preview_text().empty()||!r.ephemeral_tree_oid().empty())){offline(tr("邮件拆分候选清单不一致，未公布文件。"));return;}
    if((mail&&!exactMailParseResult(r,bytes.size()))||(!mail&&r.has_mail_parse())){offline(tr("邮件提取诊断响应不一致；不公布文件。"));return;}
    const bool partial=mail&&r.mail_parse().partial();
    auto statusText=[this](const std::string &s){if(s=="applicable")return tr("固定索引检查通过");if(s=="rejected")return tr("检查未通过");if(s=="not_computable")return tr("不可计算：没有有效差异");if(s=="no_trailers")return tr("未发现有效附加字段");if(s=="empty_normalized")return tr("清理后为空");if(s=="empty_patch"||s=="empty")return tr("没有有效内容");if(s=="parsed")return tr("解析完成");if(s=="parsed_partial")return tr("仅恢复可解析部分，未完整核验");if(s=="partial_unverified")return tr("部分候选 · 不可交付");if(s=="split")return tr("拆分完成");if(s=="private_preview_complete")return tr("私有索引预演完成");if(s=="paused_private_preview")return tr("预演暂停");if(s=="ready")return tr("预览完成");if(s=="no_patch")return tr("无补丁内容（封面或说明）");if(s=="applied_private_index")return tr("已应用至私有索引");if(s=="pending")return tr("待处理");if(s=="parse_failed")return tr("邮件解析失败");if(s=="unsupported_patch")return tr("不支持二进制或特殊文件");return qs(s);};
    const auto gen=generation_;bool adjustStrip=false,splitSave=false,recheckApply=false,editApply=false;
    QDialog d(this);if(mail)d.setObjectName(partial?"patchMailPartialReceipt":"patchMailCompleteReceipt");d.resize(950,580);d.setWindowTitle(tr("补丁 / 邮件只读预览"));auto *l=column(&d);auto *finding=label(tr("输入摘要：%1\n结果：%2。未将补丁应用到源仓库，未发送或上传。").arg(QString::fromLatin1(hash),statusText(r.status())));finding->setObjectName("patchInputFinding");l->addWidget(finding);
    if(mail){const auto &m=r.mail_parse();using namespace gitdock::v1;
        QString reason=tr("原生 mailinfo 提取成功；未验证整棵 MIME 结构、声明字符集或签名。");
        if(m.transfer_check()==MAIL_TRANSFER_CHECK_TOP_LEVEL_BASE64)reason=tr("已核对单层声明的 Base64 传输语法；不证明完整 MIME 或签名。");
        if(m.transfer_check()==MAIL_TRANSFER_CHECK_TOP_LEVEL_QUOTED_PRINTABLE)reason=tr("已核对单层声明的 quoted-printable 转义；不证明完整 MIME 或签名。");
        if(partial){
            switch(m.reason()){
                case MAIL_PARSE_REASON_BASE64_MALFORMED:reason=tr("邮件体 Base64 传输语法不完整或非规范；原生解码可能静默截断或产生错误字节。");break;
                case MAIL_PARSE_REASON_QUOTED_PRINTABLE_MALFORMED:reason=tr("邮件体 quoted-printable 转义不完整或非法；不能保证恢复内容完整。");break;
                case MAIL_PARSE_REASON_AMBIGUOUS_TRANSFER:reason=tr("邮件头存在重复或歧义的内容/传输声明，不能确定完整解码。");break;
                case MAIL_PARSE_REASON_NATIVE_REJECTED:reason=tr("原生 mailinfo 实际返回失败；仅保留已观察到的恢复结果，具体原因未定位。");break;
                case MAIL_PARSE_REASON_OUTPUT_INCOMPLETE:reason=tr("原生进程返回成功但缺少应有的实际输出；不能标记完整。");break;
                case MAIL_PARSE_REASON_NATIVE_WARNING:reason=tr("原生 mailinfo 返回成功但实际产生警告；不能将恢复内容标记为完整。");break;
                default:break;
            }
            if(m.range_start()<m.range_end_exclusive())reason+=tr("\n确认的疑点字节区间 [%1, %2)（左闭右开）；未定位其他可能损坏。").arg(m.range_start()).arg(m.range_end_exclusive());
            reason+=tr("\n原生进程实际退出码 %1。源邮件不修改；部分候选仅供预览，不另存为有效文件、不应用或发送。").arg(m.native_exit_code());
        }
        auto *diagnostic=label(reason);diagnostic->setObjectName("patchMailParseStatus");diagnostic->setTextFormat(Qt::PlainText);l->addWidget(diagnostic);
        auto *recognized=label(tr("实际识别作者：%1\n实际识别主题：%2").arg(qs(m.recognized_author()),qs(m.recognized_subject())));recognized->setObjectName("patchMailParseRecognized");recognized->setTextFormat(Qt::PlainText);l->addWidget(recognized);
    }
    if(apply){
        using namespace gitdock::v1;
        auto *target=label(tr("固定目标提交：%1\n实际检查层：隔离私有索引；未读取或改变真实工作区／索引。").arg(qs(q.oid())),"info");target->setObjectName("patchApplyFixedTarget");l->addWidget(target);
        auto *reason=label(r.applicable()?tr("固定提交的私有索引检查通过；不构成实时工作区应用权限。"):r.rows_size()==0?tr("没有有效补丁路径，未执行应用检查。"):tr("整体检查未通过。仅标出 Git 实际报告且与已核验路径对应的失败旧块起点；未定位项不能视为通过。"),"info");reason->setObjectName("patchApplyFinding");l->addWidget(reason);
        auto *t=new QTableWidget(r.rows_size(),4,&d);t->setObjectName("patchApplyRows");t->setHorizontalHeaderLabels({tr("文件"),tr("新增"),tr("删除"),tr("检查状态 / 失败块")});t->setEditTriggers(QAbstractItemView::NoEditTriggers);t->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);t->horizontalHeader()->setStretchLastSection(true);
        for(int i=0;i<r.rows_size();++i){const auto &row=r.rows(i);QString state;
            switch(row.observation()){
            case PATCH_APPLY_PASSED:state=tr("通过整体检查");break;
            case PATCH_APPLY_CONTEXT_FAILED:{QStringList lines;for(const auto n:row.failed_old_lines())lines<<QString::number(n);state=tr("上下文不匹配 · Git 失败旧块起点：%1").arg(lines.join(", "));break;}
            case PATCH_APPLY_FILE_FAILED:state=tr("Git 报告文件不能应用；块未定位");break;
            case PATCH_APPLY_TARGET_MISSING:state=tr("固定索引不存在目标文件；块未定位");break;
            case PATCH_APPLY_TARGET_OCCUPIED:state=tr("固定索引已存在目标文件；块未定位");break;
            default:state=tr("整体失败，未定位该项；未确认通过");break;
            }
            t->setItem(i,0,new QTableWidgetItem(qs(row.display_path())));t->setItem(i,1,new QTableWidgetItem(QString::number(row.added())));t->setItem(i,2,new QTableWidgetItem(QString::number(row.deleted())));auto *finding=new QTableWidgetItem(state);finding->setToolTip(state);if(row.observation()==PATCH_APPLY_CONTEXT_FAILED||row.observation()==PATCH_APPLY_FILE_FAILED||row.observation()==PATCH_APPLY_TARGET_MISSING||row.observation()==PATCH_APPLY_TARGET_OCCUPIED)finding->setForeground(Qt::red);t->setItem(i,3,finding);
        }l->addWidget(t,1);
        if(r.has_apply_check()){auto *ev=label(tr("原生 Git 退出码：%1；隔离索引已逐字节回读不变。").arg(r.apply_check().native_exit_code()));ev->setObjectName("patchApplyNativeEvidence");l->addWidget(ev);}
        auto *applyNow=blocked(tr("直接应用（未开放）"));applyNow->setObjectName("patchApplyExecuteBlocked");l->addWidget(applyNow);
        auto *again=button(tr("重新选择补丁并检查"));again->setObjectName("patchApplyRecheck");connect(again,&QPushButton::clicked,&d,[&]{recheckApply=true;d.accept();});l->addWidget(again);
        // Only offer a local draft editor for bytes that survive the text
        // widget losslessly. Other input must use the exact file selector.
        const auto candidateText=QString::fromUtf8(bytes);
        auto *editInput=button(tr("编辑当前补丁草稿 / 重新检查"));editInput->setObjectName("patchApplyEditInput");
        const bool textCandidate=!bytes.isEmpty()&&!bytes.contains('\0')&&!bytes.contains('\r')&&candidateText.toUtf8()==bytes;
        editInput->setEnabled(textCandidate);
        connect(editInput,&QPushButton::clicked,&d,[&,textCandidate]{if(textCandidate){editApply=true;d.accept();}});l->addWidget(editInput);
    }else if(r.files_size()||mail||q.mode()==gitdock::v1::PATCH_MAIL_IMPORT_CHECK){
        if(!r.ephemeral_tree_oid().empty())l->addWidget(label(tr("私有索引生成临时树：%1；不是持久化提交或源仓库状态。").arg(qs(r.ephemeral_tree_oid()))));
        auto *t=new QTableWidget(r.files_size(),5,&d);t->setHorizontalHeaderLabels({tr("文件"),tr("主题"),tr("作者"),tr("字节"),tr("状态")});t->setEditTriggers(QAbstractItemView::NoEditTriggers);t->horizontalHeader()->setSectionResizeMode(1,QHeaderView::Stretch);for(int i=0;i<r.files_size();++i){const auto &f=r.files(i);t->setItem(i,0,new QTableWidgetItem(qs(f.name())));t->setItem(i,1,new QTableWidgetItem(qs(f.subject())));t->setItem(i,2,new QTableWidgetItem(qs(f.author())));t->setItem(i,3,new QTableWidgetItem(QString::number(f.data().size())));t->setItem(i,4,new QTableWidgetItem(statusText(f.status())));}if(mail)t->setObjectName("patchMailParseRows");if(split){t->setObjectName("patchMailSplitRows");for(int i=0;i<t->rowCount();++i)t->item(i,4)->setText(tr("候选 · 未另存"));}l->addWidget(t);
        if(partial){auto *recovered=new QPlainTextEdit(&d);recovered->setObjectName("patchMailParsePartialPreview");recovered->setReadOnly(true);QString text;for(const auto &f:r.files())text+=qs(f.name())+tr("（实际恢复候选，未完整核验）\n")+recoveredMailPreview(f.data())+"\n\n";if(text.isEmpty())text=tr("仅识别到上述邮件头，没有可读取的正文输出。");recovered->setPlainText(text);l->addWidget(recovered);}
        auto *save=button(tr("另存全部文件"));if(mail)save->setObjectName("patchMailParseSave");if(split)save->setObjectName("patchMailSplitSave");save->setEnabled(r.files_size()>0&&!partial);connect(save,&QPushButton::clicked,&d,[&]{if(!partial){if(split){splitSave=true;d.accept();}else savePatchFiles(r.files());}});l->addWidget(save);auto *preview=button(tr("预览邮件发送 / 上传草稿"));preview->setEnabled(q.mode()==gitdock::v1::PATCH_MAIL_SPLIT&&!partial);connect(preview,&QPushButton::clicked,&d,[&]{if(q.mode()==gitdock::v1::PATCH_MAIL_SPLIT&&!partial)previewMailDelivery(r.files());});l->addWidget(preview);
    }else{
        if(idInput){auto *explain=label(r.status()=="not_computable"?tr("输入没有可核验的差异，不产生补丁标识，也不视为相同或匹配。请选择含有效差异的文件。"):tr("Git 稳定模式候选标识；原生解析确认输入整体有差异。不表示提交或文件内容完全相同，系列内各项未独立核验。"),"info");explain->setObjectName("patchIdentityBoundary");l->addWidget(explain);}
        if(trailers){auto *explain=label(r.status()=="no_trailers"?tr("Git 未识别有效尾部附加字段。正文中的冒号不作为字段，原文件保持不变。"):tr("仅显示 Git 原生尾部字段解析结果，保留重复字段与顺序；复制不会改写源文件。"),"info");explain->setObjectName("patchTrailerBoundary");l->addWidget(explain);}
        auto *text=new QTextEdit(&d);text->setObjectName("patchPreviewText");text->setReadOnly(true);text->setPlainText(qs(r.preview_text()));
        if(stripspace){
            auto *reason=label(r.status()=="empty_normalized"?tr("清理后没有说明内容。检查 Git 默认 # 注释过滤规则，或调整原文。不会用空说明覆盖原稿。"):tr("原文保留；仅预览去除行尾空白、整合空行和选定注释规则后的 Git 输出。"),"info");reason->setObjectName("patchStripBoundary");l->addWidget(reason);
            auto *split=new QSplitter(Qt::Horizontal,&d);auto *before=new QWidget;auto *bl=column(before);bl->addWidget(label(tr("原文（仅供比较）"),"section"));auto *original=new QTextEdit;original->setObjectName("patchStripOriginal");original->setReadOnly(true);original->setPlainText(qs(q.input()));bl->addWidget(original);split->addWidget(before);
            auto *after=new QWidget;auto *al=column(after);al->addWidget(label(tr("Git 清理结果（只读）"),"section"));al->addWidget(text);split->addWidget(after);l->addWidget(split,1);
            auto *adjust=button(tr("返回原文 / 调整注释规则"));adjust->setObjectName("patchStripAdjust");connect(adjust,&QPushButton::clicked,&d,[&]{adjustStrip=true;d.accept();});l->addWidget(adjust);
        }else l->addWidget(text);auto *copy=button(tr("复制预览结果"));copy->setObjectName("patchPreviewCopy");copy->setEnabled(!r.preview_text().empty()&&!qs(r.preview_text()).trimmed().isEmpty());// Copy the exact decoded native output, not a widget-normalized representation.
        connect(copy,&QPushButton::clicked,&d,[value=qs(r.preview_text())]{QApplication::clipboard()->setText(value);});l->addWidget(copy);if(!copy->isEnabled())l->addWidget(label(tr("结果为空，不覆盖原文。")));
    }
    auto *b=new QDialogButtonBox(QDialogButtonBox::Close,&d);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);l->addWidget(b);d.exec();
    if(recheckApply&&apply&&hasRepo_&&!active_&&gen==generation_&&q.tree_id()==repo_.tree_id()&&pages_->currentWidget()==historyPage_)queryPatchInput(gitdock::v1::PATCH_APPLY_CHECK);
    if(editApply&&apply&&hasRepo_&&!active_&&gen==generation_&&q.tree_id()==repo_.tree_id()&&pages_->currentWidget()==historyPage_&&
       qs(q.oid())==(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_)){
        // Closing the old result is irrevocable for this continuation. This
        // dialog owns a draft, never a reusable application plan.
        const auto editGeneration=++generation_;
        QDialog editor(this);editor.setObjectName("patchApplyDraftDialog");editor.setWindowTitle(tr("编辑补丁草稿 · 重新检查"));editor.resize(950,620);
        auto *layout=column(&editor);
        auto *stale=label(tr("旧检查已失效，不得继续使用。固定目标：%1；旧输入 SHA-256：%2。").arg(qs(q.oid()),QString::fromLatin1(hash)),"info");
        stale->setObjectName("patchApplyRetiredInput");layout->addWidget(stale);
        auto *draft=new QPlainTextEdit(&editor);draft->setObjectName("patchApplyDraftInput");draft->setPlainText(QString::fromUtf8(bytes));layout->addWidget(draft,1);
        if(draft->toPlainText().toUtf8()!=bytes){setStatus(tr("文本编辑器无法无损表示原始补丁；请选择本地文件重新检查。"));return;}
        auto *digest=label({});digest->setObjectName("patchApplyDraftDigest");layout->addWidget(digest);
        auto *status=label(tr("草稿仅保留在当前页面；不会写回原文件，也不会应用到源仓库。"));status->setObjectName("patchApplyDraftStatus");layout->addWidget(status);
        auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&editor);
        auto *check=buttons->addButton(tr("重新检查当前输入"),QDialogButtonBox::AcceptRole);check->setObjectName("patchApplyDraftCheck");
        auto refresh=[&]{const auto current=draft->toPlainText().toUtf8();
            digest->setText(tr("当前草稿 SHA-256：%1").arg(QString::fromLatin1(QCryptographicHash::hash(current,QCryptographicHash::Sha256).toHex())));
            check->setEnabled(!current.isEmpty()&&current.size()<=384*1024&&!current.contains('\0')&&!current.contains('\r'));
        };
        connect(draft,&QPlainTextEdit::textChanged,&editor,refresh);refresh();
        connect(check,&QPushButton::clicked,&editor,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&editor,&QDialog::reject);layout->addWidget(buttons);
        if(editor.exec()!=QDialog::Accepted||!check->isEnabled()||!hasRepo_||active_||generation_!=editGeneration||q.tree_id()!=repo_.tree_id()||
           pages_->currentWidget()!=historyPage_||qs(q.oid())!=(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_)){
            setStatus(tr("旧补丁检查已失效；未应用任何补丁。请重新检查当前输入。"));return;
        }
        const auto edited=draft->toPlainText().toUtf8();
        // Fresh typed read-only request; never copy a prior plan or output
        // capability. Exact new bytes are independently bound by the response.
        gitdock::v1::Request request;auto *next=request.mutable_patch_input();next->set_tree_id(q.tree_id());next->set_mode(gitdock::v1::PATCH_APPLY_CHECK);
        next->set_oid(q.oid());next->set_input(edited.constData(),edited.size());queue({Kind::PatchInput,std::move(request)});
    }
    if(splitSave&&split&&hasRepo_&&!active_&&gen==generation_&&q.tree_id()==repo_.tree_id()&&pages_->currentWidget()==historyPage_)saveSplitMailFiles(q,r);
    if(adjustStrip&&stripspace&&hasRepo_&&!active_&&gen==generation_&&q.tree_id()==repo_.tree_id()&&pages_->currentWidget()==historyPage_)queryPatchInput(gitdock::v1::PATCH_STRIPSPACE,&q);
}
