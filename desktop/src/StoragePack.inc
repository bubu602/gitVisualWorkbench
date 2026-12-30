// GD-137/138/139. Explicit local pack content scope; no network, source
// import, overwrite or arbitrary backend path access.
namespace {
constexpr qsizetype storagePackLimit=384*1024,storageIndexLimit=192*1024;
bool fullStorageOid(const QString &value,int len){
    if(value.size()!=len)return false;
    return std::all_of(value.begin(),value.end(),[](QChar c){return (c>='0'&&c<='9')||(c>='a'&&c<='f');});
}
QByteArray readStoragePackFile(const QString &input){
    if(input.isEmpty()||!QDir::isAbsolutePath(input))return {};
    QFileInfo info(input);if(!info.isFile()||info.isSymLink()||info.size()<12||info.size()>storagePackLimit)return {};
    const auto canonical=info.canonicalFilePath();if(canonical.isEmpty())return {};
    QFile file(canonical);if(!file.open(QIODevice::ReadOnly)||file.read(4)!="PACK"||!file.seek(0))return {};
    const auto bytes=file.read(storagePackLimit+1);
    if(bytes.size()!=info.size()||bytes.size()>storagePackLimit||QFileInfo(input).canonicalFilePath()!=canonical||QFileInfo(input).size()!=info.size())return {};
    return bytes;
}
}
void MainWindow::prepareStoragePack(){
    if(!hasRepo_||active_)return;
    const auto tree=repo_.tree_id();bool ok=false;
    const auto source=detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_;
    const auto text=QInputDialog::getMultiLineText(this,tr("创建本地对象包"),
        tr("输入完整提交标识（最多 16 个，每行一个）。包将包含这些提交可达的文件内容、树及历史，可能敏感；不自动上传或分享。"),source,&ok);
    if(!ok||!hasRepo_||active_||repo_.tree_id()!=tree)return;
    const auto ids=text.split(QRegularExpression("\\s+"),Qt::SkipEmptyParts);
    const int len=repo_.object_format()=="sha256"?64:40;
    QSet<QString> seen;for(const auto &oid:ids)if(!fullStorageOid(oid,len)||seen.contains(oid)){setStatus(tr("提交清单须由不同的完整小写对象标识组成"));return;}else seen.insert(oid);
    if(ids.isEmpty()||ids.size()>16){setStatus(tr("提交清单需要 1 至 16 个完整标识"));return;}
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;auto *v=q.mutable_storage_pack();v->set_tree_id(tree);
    for(const auto &oid:ids)v->add_commit_oids(utf8(oid));queue({Kind::StoragePack,std::move(q)});
}
void MainWindow::prepareStorageInput(bool unpack){
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id(),head=repo_.head_oid();const auto gen=generation_;
    QDialog dialog(this);dialog.setWindowTitle(unpack?tr("选择对象包进行解包预检"):tr("选择对象包进行严格索引"));auto *l=column(&dialog);
    l->addWidget(label(tr("输入来源：明确选择不超过 384 KiB 的普通本机 .pack 文件。只读取快照字节，不导入当前仓库。")));
    auto *path=new QLineEdit;path->setObjectName("storageInputPath");l->addWidget(path);
    auto *browse=button(tr("选择包文件…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{const auto s=QFileDialog::getOpenFileName(&dialog,tr("选择对象包"),{},tr("Git pack (*.pack)"));if(!s.isEmpty())path->setText(s);});
    auto *ok=button(unpack?tr("检查对象包"):tr("建立私有包索引"));ok->setObjectName("storageInputConfirm");l->addWidget(ok);connect(ok,&QPushButton::clicked,&dialog,&QDialog::accept);
#ifdef Q_OS_LINUX
    QCheckBox *selectedConsent=nullptr;
    if(unpack){selectedConsent=new QCheckBox(tr("明确同意读取所选独立本机包的有限字节、核对物理身份并只读预检当前目标；不会导入"));selectedConsent->setObjectName("storageUnpackSelectedConsent");l->addWidget(selectedConsent);ok->setEnabled(false);
        auto *consent=selectedConsent;connect(path,&QLineEdit::textChanged,&dialog,[consent,ok]{consent->setChecked(false);ok->setEnabled(false);});connect(consent,&QCheckBox::toggled,&dialog,[path,ok](bool checked){ok->setEnabled(checked&&!path->text().isEmpty());});
        l->addWidget(label(tr("先验证包头、完整校验和与严格原生检查。发现损坏时停止并显示实际可确认的范围；没有正式导入。")));
    }
#endif
    auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||repo_.tree_id()!=tree||repo_.head_oid()!=head)return;
#ifdef Q_OS_LINUX
    if(unpack){if(!selectedConsent||!selectedConsent->isChecked()||!ok->isEnabled())return;leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request request;auto *v=request.mutable_selected_pack_unpack();v->set_tree_id(tree);v->set_pack_path(utf8(path->text()));v->set_explicitly_read_selected(true);queue({Kind::SelectedPackUnpack,std::move(request)});return;}
#endif
    const auto bytes=readStoragePackFile(path->text());if(bytes.isEmpty()){setStatus(tr("输入包不可读、不是 PACK 文件、超限或发生变化；未提交预检。"));return;}
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;
    auto *v=unpack?q.mutable_storage_unpack():q.mutable_storage_index();v->set_tree_id(tree);v->set_pack(bytes.constData(),size_t(bytes.size()));
    queue({unpack?Kind::StorageUnpack:Kind::StorageIndex,std::move(q)});
}
void MainWindow::showStoragePack(const gitdock::v1::StoragePackResult &pack,quint64 requestId){
    using namespace gitdock::v1;
    const int width=repo_.object_format()=="sha256"?64:40;bool rejected=false;
    bool inputsValid=pack.source_snapshot_rechecked()&&pack.commit_oids_size()>0&&pack.commit_oids_size()<=16&&pack.input_rows_size()==pack.commit_oids_size();
    for(int i=0;inputsValid&&i<pack.input_rows_size();++i){
        const auto &row=pack.input_rows(i);
        inputsValid=fullStorageOid(qs(row.oid()),width)&&row.oid()==pack.commit_oids(i)&&
            ((row.state()==PACK_INPUT_COMMIT&&row.object_type()=="commit")||(row.state()==PACK_INPUT_MISSING&&row.object_type().empty())||(row.state()==PACK_INPUT_NOT_COMMIT&&(row.object_type()=="tree"||row.object_type()=="blob"||row.object_type()=="tag")));
        rejected|=row.state()!=PACK_INPUT_COMMIT;
    }
    if(!inputsValid||rejected!=pack.inputs_rejected()||pack.packing_attempted()==rejected||
       (rejected&&(!pack.pack().empty()||!pack.index().empty()||!pack.pack_id().empty()||!pack.pack_sha256().empty()||!pack.index_sha256().empty()||pack.objects()!=0||!pack.export_plan_id().empty()))){
        if(pack.export_plan_id().size()==32)retireScopedReadReceipt(requestId);offline(tr("对象包输入核对响应不一致；禁止输出。"));return;
    }
    if(rejected){
        QDialog d(this);d.setWindowTitle(tr("GD-137 · 对象包输入未通过"));d.resize(960,560);auto *l=column(&d);
        auto *status=label(tr("选择的完整对象标识含缺失对象或非提交对象；整批停止，未执行打包，未生成包、索引或输出授权。"));status->setWordWrap(true);status->setTextFormat(Qt::PlainText);status->setObjectName("storagePackRejectedStatus");l->addWidget(status);
        auto *rows=new QTableWidget(pack.input_rows_size(),3);rows->setObjectName("storagePackInputRows");rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setHorizontalHeaderLabels({tr("所选完整对象标识"),tr("实际类型"),tr("结果")});rows->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);rows->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);rows->horizontalHeader()->setSectionResizeMode(2,QHeaderView::ResizeToContents);l->addWidget(rows,1);
        for(int i=0;i<pack.input_rows_size();++i){const auto &row=pack.input_rows(i);auto *oid=new QTableWidgetItem(qs(row.oid()));oid->setToolTip(qs(row.oid()));oid->setData(Qt::AccessibleTextRole,qs(row.oid()));rows->setItem(i,0,oid);rows->setItem(i,1,new QTableWidgetItem(row.object_type().empty()?tr("未找到"):qs(row.object_type())));rows->setItem(i,2,new QTableWidgetItem(row.state()==PACK_INPUT_COMMIT?tr("已核对；整批停止"):row.state()==PACK_INPUT_MISSING?tr("未知对象"):tr("不是提交")));}
        auto *packOut=button(tr("保存 .pack（禁止）"));packOut->setObjectName("storagePackWrite");packOut->setEnabled(false);auto *indexOut=button(tr("保存 .idx（禁止）"));indexOut->setObjectName("storagePackIndexWrite");indexOut->setEnabled(false);auto *close=button(tr("关闭"));l->addWidget(packOut);l->addWidget(indexOut);l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);d.exec();return;
    }
    const QByteArray data(pack.pack().data(),qsizetype(pack.pack().size())),index(pack.index().data(),qsizetype(pack.index().size()));
    const bool valid=!data.isEmpty()&&data.size()<=storagePackLimit&&!index.isEmpty()&&index.size()<=storageIndexLimit&&
        maintenanceDigest(data)==qs(pack.pack_sha256())&&maintenanceDigest(index)==qs(pack.index_sha256())&&fullStorageOid(qs(pack.pack_id()),repo_.object_format()=="sha256"?64:40);
    QDialog dialog(this);dialog.setWindowTitle(tr("创建对象包（本地输出）"));dialog.resize(1020,700);auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("存储与传输 / GD-137"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body,1);auto *left=new QWidget;left->setMinimumWidth(340);left->setMaximumWidth(430);body->addWidget(left,2);auto *l=column(left,10);l->setSpacing(8);
    l->addWidget(label(tr("操作设置"),"section"));
    l->addWidget(label(tr("对象清单：%1 个明确选定的提交及其可达闭包").arg(pack.commit_oids_size())));
    auto *inputs=new QPlainTextEdit;inputs->setObjectName("storagePackExactInputs");inputs->setReadOnly(true);inputs->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);inputs->setAccessibleName(tr("实际选定完整提交标识（可复制）"));QStringList ids;for(const auto &oid:pack.commit_oids())ids<<qs(oid);inputs->setPlainText(ids.join("\n"));inputs->setToolTip(inputs->toPlainText());inputs->setMinimumHeight(inputs->fontMetrics().lineSpacing()*3+16);inputs->setMaximumHeight(inputs->fontMetrics().lineSpacing()*5+16);l->addWidget(inputs);
    l->addWidget(label(tr("包含实际历史及文件内容，可能敏感；只允许明确本机新文件输出，无自动分享。")));
    l->addWidget(label(tr("输出目录")));auto *dir=new QLineEdit;dir->setObjectName("storagePackDirectory");l->addWidget(dir);
    auto *browse=button(tr("选择目录…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{auto s=QFileDialog::getExistingDirectory(&dialog,tr("选择本机对象包输出目录"));if(!s.isEmpty())dir->setText(s);});
    l->addWidget(label(tr("文件前缀")));auto *id=new QLineEdit("export");id->setObjectName("storagePackId");l->addWidget(id);
    auto *right=new QWidget;right->setMinimumWidth(470);body->addWidget(right,3);auto *r=column(right,10);r->setSpacing(8);
    r->addWidget(label(tr("打包预览"),"section"));
    auto *identity=new QPlainTextEdit(qs(pack.pack_id()));identity->setObjectName("storagePackExactIdentity");identity->setReadOnly(true);identity->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);identity->setAccessibleName(tr("实际完整包标识（可复制）"));identity->setToolTip(identity->toPlainText());identity->setFixedHeight(identity->fontMetrics().lineSpacing()*3+16);r->addWidget(label(tr("包标识")));r->addWidget(identity);
    auto *preview=new QTableWidget(3,3);preview->setObjectName("storagePackVerifiedPreview");preview->setEditTriggers(QAbstractItemView::NoEditTriggers);preview->setHorizontalHeaderLabels({tr("内容"),tr("数量 / 大小"),tr("结果")});reviewPathTable(preview);preview->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);r->addWidget(preview,1);
    const QStringList items{tr("可达对象"),tr("数据包 .pack"),tr("配套索引 .idx")};const QStringList measures{QString::number(pack.objects()),QString::number(data.size())+" B",QString::number(index.size())+" B"};const QStringList evidence{qs(pack.pack_id()),qs(pack.pack_sha256()),qs(pack.index_sha256())};
    for(int row=0;row<3;++row){preview->setItem(row,0,new QTableWidgetItem(items[row]));preview->setItem(row,1,new QTableWidgetItem(valid?measures[row]:QString("—")));auto *state=new QTableWidgetItem(valid?tr("已严格校验"):tr("未核实"));state->setToolTip(valid?evidence[row]:tr("不可依赖"));preview->setItem(row,2,state);}preview->ensurePolished();preview->setMinimumHeight(preview->horizontalHeader()->sizeHint().height()+3*preview->verticalHeader()->defaultSectionSize()+2*preview->frameWidth()+8);
    auto *copyDigest=button(tr("复制所选完整校验标识"));copyDigest->setObjectName("storagePackCopyEvidence");copyDigest->setEnabled(false);r->addWidget(copyDigest);preview->setSelectionBehavior(QAbstractItemView::SelectRows);connect(preview,&QTableWidget::itemSelectionChanged,&dialog,[&,copyDigest]{copyDigest->setEnabled(valid&&preview->currentRow()>=0);});connect(copyDigest,&QPushButton::clicked,&dialog,[&]{if(valid&&preview->currentRow()>=0)QApplication::clipboard()->setText(evidence.at(preview->currentRow()));});
    auto *status=label(valid?tr("包和配套索引已在隔离目标严格校验。分别选择输出文件；不会覆盖。"):tr("包或索引校验不一致，禁止输出。"));status->setObjectName("storagePackStatus");r->addWidget(status);
    auto *actions=new QHBoxLayout;actions->addStretch();outer->addLayout(actions);auto *packButton=button(tr("保存 .pack（新文件）"),true);packButton->setObjectName("storagePackWrite");packButton->setEnabled(valid);
    auto *indexButton=button(tr("保存 .idx（新文件）"));indexButton->setObjectName("storagePackIndexWrite");indexButton->setEnabled(valid);
#ifdef Q_OS_LINUX
    const bool ready=valid&&pack.export_plan_id().size()==32;const auto gen=generation_;
    auto *companion=new QCheckBox(tr("同时输出匹配的 .idx（独立新文件）"));companion->setObjectName("storagePackCompanion");companion->setChecked(true);r->addWidget(companion);
    auto *consent=new QCheckBox(tr("明确同意保存实际历史与文件内容"));consent->setObjectName("storagePackConsent");l->addWidget(consent);l->addWidget(label(tr("仅所选本机独立目录，不覆盖、不上传。")));l->addStretch();
    auto update=[&]{const bool allowed=ready&&consent->isChecked()&&!dir->text().isEmpty()&&QRegularExpression("^[A-Za-z0-9][A-Za-z0-9_-]{0,47}$").match(id->text()).hasMatch();packButton->setEnabled(allowed);indexButton->setEnabled(allowed);};
    connect(dir,&QLineEdit::textChanged,&dialog,[&]{consent->setChecked(false);update();});connect(id,&QLineEdit::textChanged,&dialog,[&]{consent->setChecked(false);update();});connect(companion,&QCheckBox::toggled,&dialog,[&]{consent->setChecked(false);update();});connect(consent,&QCheckBox::toggled,&dialog,[&]{update();});update();
    status->setText(ready?tr("严格校验完成；明确授权后，先核对两个新文件名，再逐一持久化和读回。若第二项失败，保留第一项并标注不完整。不会覆盖。"):tr("无法取得安全输出计划；只显示校验摘要，不输出文件。"));
    bool wantPack=false,wantIndex=false;connect(packButton,&QPushButton::clicked,&dialog,[&]{if(packButton->isEnabled()){wantPack=true;wantIndex=companion->isChecked();dialog.accept();}});connect(indexButton,&QPushButton::clicked,&dialog,[&]{if(indexButton->isEnabled()){wantIndex=true;dialog.accept();}});
    auto *close=button(tr("关闭"));actions->addWidget(close);actions->addWidget(indexButton);actions->addWidget(packButton);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()==QDialog::Accepted&&ready&&consent->isChecked()&&(wantPack||wantIndex)&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==pack.tree_id()&&pages_->currentWidget()==historyPage_){gitdock::v1::Request q;auto *v=q.mutable_storage_pack_publish();v->set_tree_id(pack.tree_id());v->set_export_plan_id(pack.export_plan_id());v->set_pack_id(pack.pack_id());v->set_destination_directory(utf8(dir->text()));v->set_file_id(utf8(id->text()));v->set_explicitly_publish_local(true);v->set_publish_pack(wantPack);v->set_publish_index(wantIndex);v->set_expected_pack_sha256(pack.pack_sha256());v->set_expected_index_sha256(pack.index_sha256());v->set_expected_pack_bytes(data.size());v->set_expected_index_bytes(index.size());queue({Kind::StoragePackPublish,std::move(q)});}
    else if(ready&&!active_&&generation_==gen)retireScopedReadReceipt(requestId);
#else
    Q_UNUSED(requestId);
    auto publish=[&](const QByteArray &bytes,const QString &suffix,qsizetype cap){if(!valid||!hasRepo_||repo_.tree_id()!=pack.tree_id())return;
        const auto result=publishMaintenanceFile(dir->text(),id->text(),"gitdock-pack-",suffix,bytes,{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())},cap);status->setText(result.message);};
    connect(packButton,&QPushButton::clicked,&dialog,[&]{publish(data,"-"+qs(pack.pack_id())+".pack",storagePackLimit);});
    connect(indexButton,&QPushButton::clicked,&dialog,[&]{publish(index,"-"+qs(pack.pack_id())+".idx",storageIndexLimit);});
    auto *close=button(tr("关闭"));actions->addWidget(close);actions->addWidget(indexButton);actions->addWidget(packButton);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
#endif
}
void MainWindow::showStorageIndex(const gitdock::v1::StorageIndexResult &index,const gitdock::v1::StoragePackInput &input,quint64 requestId){
    const QByteArray data(index.index().data(),qsizetype(index.index().size())),pack(input.pack().data(),qsizetype(input.pack().size()));
    using namespace gitdock::v1;
    const bool bound=index.source_context_rechecked()&&index.input_bytes()==static_cast<unsigned long long>(pack.size())&&pack.size()<=storagePackLimit&&maintenanceDigest(pack)==qs(index.pack_sha256());
    const bool verified=index.state()==INDEX_INPUT_VERIFIED&&index.checksum_checked()&&index.checksum_matches()&&index.native_strict_attempted()&&index.native_strict_verified()&&index.objects()>0&&index.objects()==index.declared_objects();
    if(index.state()!=INDEX_INPUT_VERIFIED){
        QString reason;bool flags=false;
        switch(index.state()){
        case INDEX_INPUT_TRUNCATED:reason=tr("输入过短，无法读取完整包头与校验尾部。");break;
        case INDEX_INPUT_MAGIC_INVALID:reason=tr("输入包标记不匹配。");break;
        case INDEX_INPUT_VERSION_UNSUPPORTED:reason=tr("输入包版本不受支持。");break;
        case INDEX_INPUT_COUNT_UNSUPPORTED:reason=tr("输入声明对象数为空或超出安全预算。");break;
        case INDEX_INPUT_CHECKSUM_MISMATCH:reason=tr("输入包尾部校验值不匹配；无法确定具体损坏字节。");flags=index.checksum_checked()&&!index.checksum_matches()&&!index.native_strict_attempted();break;
        case INDEX_INPUT_NATIVE_STRICT_REJECTED:reason=tr("输入校验值匹配，但独立私有原生严格索引检查拒绝了包；无法确认具体损坏对象。");flags=index.checksum_checked()&&index.checksum_matches()&&index.native_strict_attempted();break;
        default:break;}
        if(index.state()==INDEX_INPUT_TRUNCATED||index.state()==INDEX_INPUT_MAGIC_INVALID||index.state()==INDEX_INPUT_VERSION_UNSUPPORTED||index.state()==INDEX_INPUT_COUNT_UNSUPPORTED)flags=!index.checksum_checked()&&!index.checksum_matches()&&!index.native_strict_attempted();
        if(!bound||!flags||reason.isEmpty()||index.native_strict_verified()||!index.index().empty()||!index.index_sha256().empty()||!index.pack_id().empty()||index.objects()!=0||!index.export_plan_id().empty()){
            if(index.export_plan_id().size()==32)retireScopedReadReceipt(requestId);offline(tr("索引失败结果与固定输入不一致；禁止输出。"));return;
        }
        QDialog d(this);d.setWindowTitle(tr("GD-138 · 创建包索引失败"));d.resize(880,500);auto *l=column(&d);l->addWidget(label(tr("存储与传输 / 所选输入未通过"),"section"));
        auto *status=label(tr("索引创建失败：%1").arg(reason));status->setObjectName("storageIndexRejectedStatus");status->setTextFormat(Qt::PlainText);status->setWordWrap(true);l->addWidget(status);
        auto *evidence=label(tr("输入快照：%1 字节 · SHA-256: %2").arg(index.input_bytes()).arg(qs(index.pack_sha256())));evidence->setObjectName("storageIndexRejectedEvidence");evidence->setTextFormat(Qt::PlainText);evidence->setWordWrap(true);l->addWidget(evidence);
        l->addWidget(label(index.native_strict_attempted()?tr("原生索引操作只在独立私有目标运行；未公布失败产物、未导入对象库。"):tr("输入检查已停止，未运行原生索引操作、未生成可用索引。")));
        auto *write=button(tr("保存 .idx（禁止）"));write->setObjectName("storageIndexWrite");write->setEnabled(false);l->addWidget(write);l->addStretch();
        auto *close=button(tr("关闭并重新选择输入"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);d.exec();return;
    }
    const bool valid=bound&&verified&&!data.isEmpty()&&data.size()<=storageIndexLimit&&maintenanceDigest(data)==qs(index.index_sha256())&&maintenanceDigest(pack)==qs(index.pack_sha256())&&fullStorageOid(qs(index.pack_id()),repo_.object_format()=="sha256"?64:40);
    QDialog dialog(this);dialog.setWindowTitle(tr("创建包索引（本地）"));dialog.resize(1020,650);auto *outer=column(&dialog,14);
    outer->addWidget(label(tr("存储与传输 / GD-138"),"section"));auto *body=new QHBoxLayout;outer->addLayout(body,1);
    auto *left=new QWidget;left->setMinimumWidth(335);left->setMaximumWidth(420);body->addWidget(left,2);auto *l=column(left,10);l->setSpacing(8);
    l->addWidget(label(tr("操作设置"),"section"));l->addWidget(label(tr("已读取的输入包快照 SHA-256")));
    auto *inputDigest=new QPlainTextEdit(qs(index.pack_sha256()));inputDigest->setObjectName("storageIndexExactInputSha");inputDigest->setReadOnly(true);inputDigest->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);inputDigest->setToolTip(inputDigest->toPlainText());inputDigest->setAccessibleName(tr("输入包字节快照完整 SHA-256（可复制）"));inputDigest->setFixedHeight(inputDigest->fontMetrics().lineSpacing()*3+16);l->addWidget(inputDigest);
    l->addWidget(label(tr("严格校验并在私有目标建立索引；未导入当前对象库。")));
    auto *right=new QWidget;right->setMinimumWidth(460);body->addWidget(right,3);auto *r=column(right,10);r->setSpacing(8);r->addWidget(label(tr("索引计划"),"section"));
    r->addWidget(label(tr("实际包标识")));auto *identity=new QPlainTextEdit(valid?qs(index.pack_id()):QString());identity->setObjectName("storageIndexExactPackId");identity->setReadOnly(true);identity->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);identity->setToolTip(identity->toPlainText());identity->setFixedHeight(identity->fontMetrics().lineSpacing()*3+16);r->addWidget(identity);
    auto *preview=new QTableWidget(3,3);preview->setObjectName("storageIndexVerifiedPreview");preview->setEditTriggers(QAbstractItemView::NoEditTriggers);preview->setHorizontalHeaderLabels({tr("项目"),tr("实际值"),tr("状态")});reviewPathTable(preview);preview->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);preview->setSelectionBehavior(QAbstractItemView::SelectRows);r->addWidget(preview,1);
    const QStringList items{tr("输入包快照"),tr("索引候选"),tr("严格校验对象")};const QStringList values{QString::number(pack.size())+" B",QString::number(data.size())+" B",QString::number(index.objects())};const QStringList details{qs(index.pack_sha256()),qs(index.index_sha256()),qs(index.pack_id())};
    for(int row=0;row<3;++row){preview->setItem(row,0,new QTableWidgetItem(items[row]));preview->setItem(row,1,new QTableWidgetItem(valid?values[row]:QString("—")));auto *state=new QTableWidgetItem(valid?tr("已核验"):tr("未核实"));state->setToolTip(valid?details[row]:tr("不可依赖"));preview->setItem(row,2,state);}
    preview->ensurePolished();preview->setMinimumHeight(preview->horizontalHeader()->sizeHint().height()+3*preview->verticalHeader()->defaultSectionSize()+2*preview->frameWidth()+8);
    auto *copy=button(tr("复制完整所选校验标识"));copy->setObjectName("storageIndexCopyEvidence");copy->setEnabled(false);r->addWidget(copy);connect(preview,&QTableWidget::itemSelectionChanged,&dialog,[&]{copy->setEnabled(valid&&preview->currentRow()>=0);});connect(copy,&QPushButton::clicked,&dialog,[&]{if(valid&&preview->currentRow()>=0)QApplication::clipboard()->setText(details.at(preview->currentRow()));});
    auto *dir=new QLineEdit;dir->setObjectName("storageIndexDirectory");l->addWidget(label(tr("输出目录")));l->addWidget(dir);
    auto *browse=button(tr("选择目录…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{auto s=QFileDialog::getExistingDirectory(&dialog,tr("选择本机索引输出目录"));if(!s.isEmpty())dir->setText(s);});
    auto *id=new QLineEdit("export");id->setObjectName("storageIndexId");l->addWidget(label(tr("文件前缀")));l->addWidget(id);
    auto *status=label(valid?tr("索引及输入摘要已校验；尚未输出。"):tr("索引摘要不一致，禁止输出。"));status->setObjectName("storageIndexStatus");r->addWidget(status);
    auto *actions=new QHBoxLayout;actions->addStretch();outer->addLayout(actions);auto *write=button(tr("保存 .idx（新文件）"),true);write->setObjectName("storageIndexWrite");write->setEnabled(valid);
#ifdef Q_OS_LINUX
    const bool ready=valid&&index.export_plan_id().size()==32;const auto gen=generation_;
    auto *consent=new QCheckBox(tr("明确同意保存匹配的新索引"));consent->setObjectName("storageIndexConsent");l->addWidget(consent);l->addWidget(label(tr("仅匹配已核验输入包快照；不导入、不覆盖。")));l->addStretch();
    auto update=[&]{write->setEnabled(ready&&consent->isChecked()&&!dir->text().isEmpty()&&QRegularExpression("^[A-Za-z0-9][A-Za-z0-9_-]{0,47}$").match(id->text()).hasMatch());};connect(dir,&QLineEdit::textChanged,&dialog,[&]{consent->setChecked(false);update();});connect(id,&QLineEdit::textChanged,&dialog,[&]{consent->setChecked(false);update();});connect(consent,&QCheckBox::toggled,&dialog,[&]{update();});update();
    status->setText(ready?tr("严格输入快照及索引摘要已核验；另行授权本机持久化输出，不导入当前对象库。") : tr("无法取得安全新文件输出计划；不公布索引。"));
    connect(write,&QPushButton::clicked,&dialog,[&]{if(write->isEnabled())dialog.accept();});auto *close=button(tr("关闭"));actions->addWidget(close);actions->addWidget(write);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()==QDialog::Accepted&&ready&&consent->isChecked()&&write->isEnabled()&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==index.tree_id()&&pages_->currentWidget()==historyPage_){gitdock::v1::Request q;auto *v=q.mutable_storage_pack_publish();v->set_tree_id(index.tree_id());v->set_export_plan_id(index.export_plan_id());v->set_pack_id(index.pack_id());v->set_destination_directory(utf8(dir->text()));v->set_file_id(utf8(id->text()));v->set_explicitly_publish_local(true);v->set_publish_index(true);v->set_expected_pack_sha256(index.pack_sha256());v->set_expected_index_sha256(index.index_sha256());v->set_expected_pack_bytes(0);v->set_expected_index_bytes(data.size());queue({Kind::StoragePackPublish,std::move(q)});}
    else if(ready&&!active_&&generation_==gen)retireScopedReadReceipt(requestId);
#else
    Q_UNUSED(requestId);
    connect(write,&QPushButton::clicked,&dialog,[&]{if(!valid||!hasRepo_||repo_.tree_id()!=index.tree_id())return;
        status->setText(publishMaintenanceFile(dir->text(),id->text(),"gitdock-pack-","-"+qs(index.pack_id())+".idx",data,{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())},storageIndexLimit).message);});
    auto *close=button(tr("关闭"));actions->addWidget(close);actions->addWidget(write);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
#endif
}
void MainWindow::showStorageUnpack(const gitdock::v1::StorageUnpackResult &preview,const gitdock::v1::StoragePackInput &input){
    const QByteArray pack(input.pack().data(),qsizetype(input.pack().size()));
    const bool valid=preview.verified()&&maintenanceDigest(pack)==qs(preview.pack_sha256());
    QDialog dialog(this);dialog.setWindowTitle(tr("解包对象（仅预检）"));dialog.resize(760,390);auto *l=column(&dialog);
    l->addWidget(label(tr("存储与传输 / GD-139"),"section"));l->addWidget(label(tr("输入包标识：%1").arg(qs(preview.pack_id()))));
    l->addWidget(label(tr("输入摘要：%1").arg(qs(preview.pack_sha256()))));
    auto *status=label(valid?tr("严格校验通过；%1 个对象在独立空目标进行解包试运行，未导入。当前目标观测：已有 %2，缺失 %3。").arg(preview.objects()).arg(preview.existing_objects()).arg(preview.missing_objects()):tr("预检未通过，禁止导入。"));
    status->setObjectName("storageUnpackStatus");l->addWidget(status);
    l->addWidget(label(tr("没有正式导入按钮。重选输入会废弃旧结果。不会忽略损坏、覆盖分支或写入源对象库。")));
    auto *again=button(tr("重新选择输入"));l->addWidget(again);connect(again,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&repo_.tree_id()==preview.tree_id())prepareStorageInput(true);
}


void MainWindow::showStoragePackPublish(const gitdock::v1::StoragePackPublishResult &v,const gitdock::v1::StoragePackPublishQuery &q){
    const bool complete=exactStoragePackReceipt(v,q);QDialog d(this);d.setWindowTitle(tr("对象包与索引本机输出结果"));d.resize(880,450);auto *l=column(&d);
    auto *status=label(complete?tr("请求的本机新文件已逐一持久化及独立读回校验，源仓库未写入。") : tr("未完成或部分输出；请核对原目录中的实际文件。不会删除已经产生的文件或自动重试。"));status->setTextFormat(Qt::PlainText);status->setObjectName("storagePackPublishStatus");l->addWidget(status);
    auto *directory=label(tr("原目标：%1").arg(visiblePath(qs(q.destination_directory()))));directory->setTextFormat(Qt::PlainText);l->addWidget(directory);
    auto member=[&](bool index){const bool selected=index?q.publish_index():q.publish_pack();if(!selected)return;const auto name=QStringLiteral("gitdock-pack-")+qs(q.file_id())+"-"+qs(q.pack_id())+(index?".idx":".pack");const bool present=index?v.has_index():v.has_pack();const auto &p=index?v.index():v.pack();const bool verified=present&&p.created()&&p.verified()&&qs(p.file_name())==name&&p.sha256()==(index?q.expected_index_sha256():q.expected_pack_sha256())&&p.bytes()==(index?q.expected_index_bytes():q.expected_pack_bytes());auto *row=label(verified?tr("%1\nSHA-256: %2\n%3 字节 · 已读回").arg(name,qs(p.sha256())).arg(p.bytes()):tr("%1 · 未核验完成；不作为有效交付。").arg(name));row->setTextFormat(Qt::PlainText);l->addWidget(row);};member(false);member(true);
    l->addStretch();auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);d.exec();
}


void MainWindow::showSelectedPackUnpack(const gitdock::v1::SelectedPackUnpackReview &v){
    using namespace gitdock::v1;const auto &q=v.selection();const auto state=v.state();const int oidLen=repo_.object_format()=="sha256"?64:40;
    const bool bound=q.explicitly_read_selected()&&v.selected_input_rechecked()&&v.target_snapshot_rechecked()&&!v.execution_allowed()&&v.input_bytes()<=384*1024&&QRegularExpression("^[0-9a-f]{64}$").match(qs(v.input_sha256())).hasMatch();
    const bool fullTrailer=v.input_bytes()>=quint64(12+oidLen/2)&&v.trailer_start()==v.input_bytes()-quint64(oidLen/2);
    const bool ready=bound&&state==SELECTED_PACK_UNPACK_STATE_VERIFIED&&fullTrailer&&v.range_start()==0&&v.range_end_exclusive()==0&&v.checksum_checked()&&v.checksum_matches()&&v.native_strict_attempted()&&v.native_strict_verified()&&v.private_unpack_verified()&&v.declared_objects()>0&&v.declared_objects()<=5000&&quint64(v.existing_objects())+v.missing_objects()==v.declared_objects()&&fullStorageOid(qs(v.pack_id()),oidLen)&&QRegularExpression("^[0-9a-f]{64}$").match(qs(v.observation_id())).hasMatch()&&(q.expected_observation_id().empty()||q.expected_observation_id()==v.observation_id());
    QDialog d(this);d.setWindowTitle(tr("解包对象（仅预检）"));d.resize(880,520);auto *l=column(&d);l->addWidget(label(tr("存储与传输 / GD-139 所选输入的实际预检"),"section"));
    auto *path=label(tr("所选输入：%1").arg(visiblePath(qs(q.pack_path()))));path->setTextFormat(Qt::PlainText);path->setToolTip(path->text());l->addWidget(path);
    l->addWidget(label(tr("输入摘要 SHA-256：%1 · %2 字节").arg(qs(v.input_sha256())).arg(v.input_bytes())));
    auto *target=label(tr("当前目标对象库（只读）：%1").arg(visiblePath(qs(repo_.common_dir()))));target->setTextFormat(Qt::PlainText);target->setToolTip(target->text());l->addWidget(target);
    QString message=tr("预检未通过；无法核验结果，不继续。");
    const bool blocked=bound&&!ready&&!v.private_unpack_verified()&&v.observation_id().empty()&&v.range_start()<=v.range_end_exclusive()&&v.range_end_exclusive()<=v.input_bytes();
    if(ready)message=tr("严格校验通过；%1 个对象在独立空目标进行解包试运行，未导入。当前目标观测：已有 %2，缺失 %3。").arg(v.declared_objects()).arg(v.existing_objects()).arg(v.missing_objects());
    else if(blocked){
        if(state==SELECTED_PACK_UNPACK_STATE_TRUNCATED&&v.input_bytes()<quint64(12+oidLen/2)&&v.range_start()==0&&v.range_end_exclusive()==v.input_bytes()&&!v.checksum_checked()&&!v.native_strict_attempted())message=tr("校验失败：输入不足以包含完整包头与格式匹配的尾部校验值。");
        else if(state==SELECTED_PACK_UNPACK_STATE_MAGIC_INVALID&&v.range_start()==0&&v.range_end_exclusive()==4&&!v.checksum_checked()&&!v.native_strict_attempted())message=tr("校验失败：包头标识不是 PACK。");
        else if(state==SELECTED_PACK_UNPACK_STATE_VERSION_UNSUPPORTED&&v.range_start()==4&&v.range_end_exclusive()==8&&!v.checksum_checked()&&!v.native_strict_attempted())message=tr("包格式版本不在支持范围；不能判断其损坏。");
        else if(state==SELECTED_PACK_UNPACK_STATE_COUNT_UNSUPPORTED&&v.range_start()==8&&v.range_end_exclusive()==12&&!v.checksum_checked()&&!v.native_strict_attempted())message=tr("包头对象声明数不在支持预算；不能判断其损坏。");
        else if(state==SELECTED_PACK_UNPACK_STATE_CHECKSUM_MISMATCH&&fullTrailer&&v.range_start()==0&&v.range_end_exclusive()==v.input_bytes()&&v.checksum_checked()&&!v.checksum_matches()&&!v.native_strict_attempted()&&v.trailer_start()<v.input_bytes())message=tr("校验失败：包主体与记录的尾部校验值不一致。覆盖范围从 0 至 %1（不含尾部）；尾部 [%1, %2)。无法确定是主体、尾部还是哪个对象损坏。").arg(v.trailer_start()).arg(v.input_bytes());
        else if(state==SELECTED_PACK_UNPACK_STATE_NATIVE_STRICT_REJECTED&&fullTrailer&&v.range_start()==12&&v.range_end_exclusive()==v.trailer_start()&&v.checksum_checked()&&v.checksum_matches()&&v.native_strict_attempted()&&!v.native_strict_verified())message=tr("严格原生校验失败：目标格式校验和匹配，但实际原生严格检查返回拒绝；对象候选区间已标出，具体对象和失败原因未知。");
        if(!message.startsWith(tr("预检未通过")))message+=tr("\n检查范围 [%1, %2) 字节（左闭右开）；没有导入、没有忽略损坏。").arg(v.range_start()).arg(v.range_end_exclusive());
    }
    auto *status=label(message);status->setObjectName("storageUnpackStatus");status->setTextFormat(Qt::PlainText);l->addWidget(status);
    if(ready){auto *proof=label(tr("实际核验包标识：%1\n预检标识：%2").arg(qs(v.pack_id()),qs(v.observation_id())));proof->setObjectName("storageUnpackObservation");proof->setTextFormat(Qt::PlainText);l->addWidget(proof);}
    l->addWidget(label(tr("没有正式导入按钮。重新核对须匹配原输入物理身份、完整字节与目标对象/引用快照；变化后旧预检无效。")));
    l->addStretch();auto *recheck=button(tr("重新核对原输入（不导入）"));recheck->setObjectName("storageUnpackRecheck");recheck->setEnabled(ready);l->addWidget(recheck);connect(recheck,&QPushButton::clicked,&d,[&]{if(recheck->isEnabled())d.done(2);});
    auto *again=button(tr("重新选择输入"));again->setObjectName("storageUnpackChooseAgain");l->addWidget(again);connect(again,&QPushButton::clicked,&d,[&]{d.done(3);});auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;const auto head=repo_.head_oid();const auto next=d.exec();if(!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=q.tree_id()||repo_.head_oid()!=head||pages_->currentWidget()!=historyPage_)return;
    if(next==2&&ready){Request request;*request.mutable_selected_pack_unpack()=q;request.mutable_selected_pack_unpack()->set_expected_observation_id(v.observation_id());queue({Kind::SelectedPackUnpack,std::move(request)});}
    if(next==3)prepareStorageInput(true);
}


void MainWindow::showSelectedPackUnpackStale(const gitdock::v1::SelectedPackUnpackQuery &q){
    if(!hasRepo_||active_||pages_->currentWidget()!=historyPage_||q.tree_id()!=repo_.tree_id()||!q.explicitly_read_selected()||!fullStorageOid(qs(q.expected_observation_id()),64))return;
    const auto gen=generation_;const auto tree=repo_.tree_id(),head=repo_.head_oid();
    // Only a matching StaleContext for the actual old observation enters
    // this dialog. No old input/path/token is retained in the fresh form.
    QDialog d(this);d.setObjectName("storageUnpackStale");d.setWindowTitle(tr("解包旧预检已失效"));d.resize(680,300);auto *l=column(&d,16);
    auto *warning=label(tr("所选对象包或目标状态无法再次核验，旧预检已失效。不会提交旧计划、导入对象或自动重试。"),"info");
    warning->setObjectName("storageUnpackStaleStatus");warning->setWordWrap(true);warning->setTextFormat(Qt::PlainText);l->addWidget(warning);
    auto *note=label(tr("请重新选择要检查的当前输入并单独授权读取。如果目标仓库 HEAD 已变化，请先重新打开仓库。本次旧结果不能使用。"));note->setWordWrap(true);l->addWidget(note);l->addStretch();
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *fresh=buttons->addButton(tr("重新选择并独立检查"),QDialogButtonBox::ActionRole);
    fresh->setObjectName("storageUnpackFreshCheck");fresh->setAutoDefault(false);fresh->setDefault(false);
    auto *close=buttons->button(QDialogButtonBox::Close);close->setObjectName("storageUnpackStaleClose");close->setAutoDefault(true);close->setDefault(true);l->addWidget(buttons);close->setFocus(Qt::OtherFocusReason);
    connect(fresh,&QPushButton::clicked,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||gen!=generation_||tree!=repo_.tree_id()||head!=repo_.head_oid()||pages_->currentWidget()!=historyPage_)return;
    prepareStorageInput(true);
}
