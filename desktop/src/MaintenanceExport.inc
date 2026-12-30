// GD-135/136: core prepares bounded safe payloads; only explicit local
// destination choice and new-file publication occur in the Qt application.
#include <QCryptographicHash>
#include <QFileDialog>
#include <QTemporaryFile>
#include <QRegularExpression>
#include <QtEndian>
#include <filesystem>
#include <system_error>
namespace {
QString maintenanceDigest(const QByteArray &data){
    return QString::fromLatin1(QCryptographicHash::hash(data,QCryptographicHash::Sha256).toHex());
}
QString normalizedMaintenancePath(QString value){
    value=QDir::fromNativeSeparators(value);
#ifdef Q_OS_WIN
    if(value.startsWith("//?/UNC/",Qt::CaseInsensitive))value="//"+value.mid(8);
    else if(value.startsWith("//?/"))value=value.mid(4);
#endif
    return QDir::cleanPath(value);
}
QString canonicalMaintenanceDirectory(const QString &value){
    if(value.isEmpty())return {};
    const auto normalized=normalizedMaintenancePath(value);
    if(!QDir::isAbsolutePath(normalized)||!QFileInfo(normalized).isDir())return {};
    const auto path=QFileInfo(normalized).canonicalFilePath();
    return path.isEmpty()?QString():normalizedMaintenancePath(path);
}
Qt::CaseSensitivity maintenancePathCase(){
#if defined(Q_OS_WIN) || defined(Q_OS_MACOS)
    return Qt::CaseInsensitive;
#else
    return Qt::CaseSensitive;
#endif
}
bool withinMaintenancePath(const QString &path,const QString &parent){
    if(parent.isEmpty())return false;auto root=parent;if(!root.endsWith('/'))root+='/';
    return path.compare(parent,maintenancePathCase())==0||path.startsWith(root,maintenancePathCase());
}
bool allowedMaintenanceDirectory(const QString &dir,const QStringList &sourceDirs){
    if(dir.isEmpty())return false;
    for(const auto &source:sourceDirs){
        const auto canonical=canonicalMaintenanceDirectory(normalizedMaintenancePath(source));
        if(canonical.isEmpty()||withinMaintenancePath(dir,canonical))return false;
    }
    for(const auto &part:dir.split('/'))if(part.compare(".git",Qt::CaseInsensitive)==0)return false;
    // Also refuse other ordinary bare-metadata roots and descendants.
    QDir ancestor(dir);
    for(int n=0;n<64;++n){
        if(QFileInfo(ancestor.filePath("HEAD")).isFile()&&QFileInfo(ancestor.filePath("objects")).isDir()&&QFileInfo(ancestor.filePath("refs")).isDir())return false;
        const auto previous=ancestor.absolutePath();if(!ancestor.cdUp()||ancestor.absolutePath()==previous)return true;
    }
    return false;
}
std::filesystem::path maintenanceNativePath(const QString &path){
#ifdef Q_OS_WIN
    return std::filesystem::path(QDir::toNativeSeparators(path).toStdWString());
#else
    const auto bytes=QFile::encodeName(path);
    return std::filesystem::path(std::string(bytes.constData(),size_t(bytes.size())));
#endif
}
struct MaintenancePublishResult{QString path,message;bool complete=false;};
MaintenancePublishResult publishMaintenanceFile(const QString &directory,const QString &id,const QString &prefix,const QString &suffix,const QByteArray &data,const QStringList &sourceDirs,qsizetype maxBytes=128*1024){
    // Scope is deliberately an existing directory plus safe report identifier;
    // no raw absolute path can be supplied by the core payload or identifier.
    static const QRegularExpression safe("^[A-Za-z0-9][A-Za-z0-9_-]{0,47}$");
    if(!safe.match(id).hasMatch())return {{},QObject::tr("报告标识须为 1–48 个字母、数字、下划线或连字符。"),false};
    if(data.isEmpty()||data.size()>maxBytes)return {{},QObject::tr("报告内容为空或超过安全预算；未生成文件。"),false};
    const auto dir=canonicalMaintenanceDirectory(directory);
    if(!allowedMaintenanceDirectory(dir,sourceDirs))return {{},QObject::tr("输出目录不可用，或位于仓库/元数据目录中；未生成文件。"),false};
    const QString target=QDir(dir).filePath(prefix+id+suffix);
    if(QFileInfo(target).exists()||QFileInfo(target).isSymLink())return {{},QObject::tr("同名文件已存在；保留旧文件，请另存或取消。"),false};
    // Stage the entire verified payload in an exclusive temporary file in the
    // chosen directory, then publish with a same-directory hard link. Hard
    // link creation is new-only, unlike overwrite-capable file rename.
    QTemporaryFile candidate(QDir(dir).filePath(".gitdock-output-XXXXXX.tmp"));
    if(!candidate.open()||candidate.write(data)!=data.size()||!candidate.flush()||!candidate.seek(0)||candidate.readAll()!=data)
        return {{},QObject::tr("候选文件写入或读回失败；未公布完成文件。"),false};
    const QString staged=candidate.fileName();candidate.close();
    if(canonicalMaintenanceDirectory(directory)!=dir||!allowedMaintenanceDirectory(dir,sourceDirs))
        return {{},QObject::tr("输出目录在校验期间变化；未公布完成文件。"),false};
    std::error_code ec;std::filesystem::create_hard_link(maintenanceNativePath(staged),maintenanceNativePath(target),ec);
    if(ec)return {{},QObject::tr("无法安全公布新文件（可能同名或文件系统不支持安全新建）；未覆盖旧文件。"),false};
    QFile published(target);if(QFileInfo(target).isSymLink()||canonicalMaintenanceDirectory(directory)!=dir||!published.open(QIODevice::ReadOnly)||published.read(data.size()+1)!=data)
        return {target,QObject::tr("本机文件已产生，但读回校验失败；未标记完成，不自行删除。"),false};
    return {target,QObject::tr("已生成本机文件并读回校验：%1\nSHA-256: %2").arg(visiblePath(target),maintenanceDigest(data)),true};
}
bool verifyMaintenanceManifest(const gitdock::v1::MaintenanceDiagnosticArchive &a,const QByteArray &raw){
    if(a.privacy()!=gitdock::v1::DIAGNOSTIC_METADATA_REVIEW_REQUIRED||raw.size()>64*1024||raw.isEmpty()||maintenanceDigest(raw)!=qs(a.sha256())||a.entries_size()!=2)return false;
    qsizetype at=0;QSet<QString> names;
    for(const auto &entry:a.entries()){
        const QString name=qs(entry.name());if((name!="summary.json"&&name!="README.txt")||names.contains(name)||at+30>raw.size())return false;names.insert(name);
        const auto *p=reinterpret_cast<const uchar*>(raw.constData()+at);
        if(qFromLittleEndian<quint32>(p)!=0x04034b50||qFromLittleEndian<quint16>(p+6)!=0||qFromLittleEndian<quint16>(p+8)!=0||
           qFromLittleEndian<quint32>(p+18)!=entry.bytes()||qFromLittleEndian<quint32>(p+22)!=entry.bytes()||qFromLittleEndian<quint16>(p+28)!=0)return false;
        const auto length=qFromLittleEndian<quint16>(p+26);at+=30;
        if(at+length+entry.bytes()>raw.size()||raw.mid(at,length)!=name.toUtf8())return false;at+=length;
        if(maintenanceDigest(raw.mid(at,entry.bytes()))!=qs(entry.sha256()))return false;at+=entry.bytes();
    }
    return at+4<=raw.size()&&qFromLittleEndian<quint32>(reinterpret_cast<const uchar*>(raw.constData()+at))==0x02014b50;
}
}
void MainWindow::showMaintenanceDiagnosticArchive(const gitdock::v1::MaintenanceDiagnosticArchive &archive){
    QDialog dialog(this);dialog.setWindowTitle(tr("导出诊断包（统计模式）"));dialog.resize(1020,720);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-135"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body,1);auto *left=new QWidget;left->setMinimumWidth(320);auto *l=column(left,10);l->setSpacing(8);
    auto *settings=new QScrollArea;settings->setObjectName("maintenanceDiagnosticSettingsScroll");settings->setWidgetResizable(true);settings->setFrameShape(QFrame::NoFrame);settings->setMinimumWidth(350);settings->setMaximumWidth(430);settings->setWidget(left);body->addWidget(settings,2);
    l->addWidget(label(tr("输出目录（必须是现有独立本机目录）")));
    auto *dir=new QLineEdit;dir->setObjectName("maintenanceDiagnosticDirectory");l->addWidget(dir);
    auto *browse=button(tr("选择目录…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{auto s=QFileDialog::getExistingDirectory(&dialog,tr("选择诊断包输出目录"));if(!s.isEmpty())dir->setText(s);});
    l->addWidget(label(tr("报告标识")));auto *id=new QLineEdit("diagnostic");id->setObjectName("maintenanceDiagnosticId");l->addWidget(id);
    l->addWidget(label(tr("采集范围：GitDock 统计模式")));
    auto *full=new QCheckBox(tr("包含完整元数据（不可用）"));full->setEnabled(false);l->addWidget(full);
    auto fitWarning=[l](QLabel *warning){warning->setWordWrap(true);warning->setSizePolicy(QSizePolicy::Preferred,QSizePolicy::Minimum);warning->setMinimumHeight(std::max(warning->fontMetrics().lineSpacing()*2+6,warning->heightForWidth(300)+8));warning->setToolTip(warning->text());l->addWidget(warning);};
    fitWarning(label(tr("不采集原始 git diagnose、路径、对象标识、配置、日志或身份。")));
    auto *risk=label(tr("隐私风险：无法保证匿名化或彻底清除敏感信息。平台、架构、对象格式和数字版本可能识别环境。"));
    risk->setObjectName("maintenanceDiagnosticPrivacyRisk");risk->setTextFormat(Qt::PlainText);fitWarning(risk);
    auto *observed=label(tr("本次统计：%1；卷可用空间：%2。").arg(archive.stats_available()?tr("包含对象数量及大小"):tr("不可用（未填零）"),archive.volume_free_observed()?tr("已包含"):tr("未包含")));observed->setObjectName("maintenanceDiagnosticObservedMetadata");fitWarning(observed);
    auto *share=button(tr("直接分享 / 上传（已禁用）"));share->setObjectName("maintenanceDiagnosticShare");share->setEnabled(false);share->setToolTip(tr("没有匿名化保证或分享授权；仅允许保存到本机。"));l->addWidget(share);l->addStretch();
    auto *right=new QWidget;right->setMinimumWidth(440);body->addWidget(right,3);auto *r=column(right,10);r->setSpacing(8);
    r->addWidget(label(tr("诊断包清单"),"section"));
    auto *table=new QTableWidget(archive.entries_size(),3);table->setObjectName("maintenanceDiagnosticManifest");r->addWidget(table);
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("内容"),tr("字节"),tr("SHA-256")});reviewPathTable(table);table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::ResizeToContents);table->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);table->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);
    for(int i=0;i<archive.entries_size();++i){const auto &e=archive.entries(i);table->setItem(i,0,new QTableWidgetItem(qs(e.name())));table->setItem(i,1,new QTableWidgetItem(QString::number(e.bytes())));auto *digest=new QTableWidgetItem(qs(e.sha256()));digest->setToolTip(digest->text());table->setItem(i,2,digest);}
    const QByteArray data(archive.data().data(),qsizetype(archive.data().size()));const bool valid=verifyMaintenanceManifest(archive,data);
    auto *status=label(valid?(archive.stats_available()?tr("已预览并验证统计包，尚未输出文件。"):tr("已预览统计不可用报告（不填零），尚未输出文件。")):tr("包或清单校验失败，禁止输出。"));
    status->setTextFormat(Qt::PlainText);status->setWordWrap(true);status->setTextInteractionFlags(Qt::TextSelectableByMouse);status->setObjectName("maintenanceDiagnosticStatus");auto *statusScroll=new QScrollArea;statusScroll->setObjectName("maintenanceDiagnosticStatusScroll");statusScroll->setWidgetResizable(true);statusScroll->setWidget(status);statusScroll->setFrameShape(QFrame::NoFrame);statusScroll->setMinimumHeight(status->fontMetrics().lineSpacing()*4+statusScroll->horizontalScrollBar()->sizeHint().height()+14);statusScroll->setMaximumHeight(statusScroll->minimumHeight()+30);r->addWidget(statusScroll);
    auto *copyStatus=button(tr("复制完整本地输出状态"));copyStatus->setObjectName("maintenanceDiagnosticCopyStatus");r->addWidget(copyStatus);connect(copyStatus,&QPushButton::clicked,&dialog,[status]{QApplication::clipboard()->setText(status->text());});
    auto *write=button(tr("生成诊断包（新文件）"));write->setObjectName("maintenanceDiagnosticWrite");write->setEnabled(valid);r->addWidget(write);
    connect(write,&QPushButton::clicked,&dialog,[&]{
        if(!valid||!hasRepo_||repo_.tree_id()!=archive.tree_id())return;
        auto result=publishMaintenanceFile(dir->text(),id->text(),"gitdock-diagnostic-",".zip",data,{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())});
        status->setText(result.message);status->setToolTip(result.message);
    });
    auto *close=button(tr("关闭"));outer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
}
void MainWindow::showMaintenanceIssueDraft(const gitdock::v1::MaintenanceIssueDraft &draft){
    QDialog dialog(this);dialog.setWindowTitle(tr("生成问题报告（本地草稿）"));dialog.resize(960,520);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-136"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,2);auto *l=column(left);
    l->addWidget(label(tr("输出目录（必须是现有独立本机目录）")));auto *dir=new QLineEdit;dir->setObjectName("maintenanceIssueDirectory");l->addWidget(dir);
    auto *browse=button(tr("选择目录…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{auto s=QFileDialog::getExistingDirectory(&dialog,tr("选择本地问题草稿目录"));if(!s.isEmpty())dir->setText(s);});
    l->addWidget(label(tr("报告标识")));auto *id=new QLineEdit("issue");id->setObjectName("maintenanceIssueId");l->addWidget(id);
    l->addWidget(label(tr("在右侧内置编辑器核对和补充复现步骤。不会启动外部编辑器、上传、提交或分享。")));
    auto *attachment=new QCheckBox(tr("额外生成诊断包（请独立选择 GD-135）"));attachment->setEnabled(false);l->addWidget(attachment);
    l->addWidget(label(tr("你手工填写的内容可能敏感；保存前核对。后续可按显示的本机路径手动打开。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,3);auto *r=column(right);r->addWidget(label(tr("报告草稿（可编辑）"),"section"));
    const QByteArray initial(draft.text().data(),qsizetype(draft.text().size()));const bool valid=initial.size()<=128*1024&&maintenanceDigest(initial)==qs(draft.sha256());
    auto *editor=new QTextEdit;editor->setObjectName("maintenanceIssueEditor");editor->setPlainText(valid?QString::fromUtf8(initial):QString());editor->setReadOnly(!valid);r->addWidget(editor);
    auto *status=label(valid?tr("本地模板已校验，尚未保存；统计不可用时已明示。"):tr("模板校验失败，禁止输出。"));
    status->setObjectName("maintenanceIssueStatus");status->setTextFormat(Qt::PlainText);status->setWordWrap(true);status->setTextInteractionFlags(Qt::TextSelectableByMouse);r->addWidget(status);
    auto *write=button(tr("创建本地草稿（新文件）"));write->setObjectName("maintenanceIssueWrite");write->setEnabled(valid);r->addWidget(write);
    connect(write,&QPushButton::clicked,&dialog,[&]{
        if(!valid||!hasRepo_||repo_.tree_id()!=draft.tree_id())return;
        auto result=publishMaintenanceFile(dir->text(),id->text(),"gitdock-issue-",".md",editor->toPlainText().toUtf8(),{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())});
        status->setText(result.message);
    });
    auto *close=button(tr("关闭"));outer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
}
