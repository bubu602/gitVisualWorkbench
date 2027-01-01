// GD151–163 actual local preflight and capability observations. No bridge,
// external client, web service or source migration execution here.
#include <QUrl>
#include <QUuid>
#include <QSpinBox>
#include <optional>
namespace {
const QStringList bridgeNames={"GD-151 · Subversion","GD-152 · Perforce","GD-154 · GNU Arch","GD-155 · CVS 历史"};
bool safeQuiltName(const QString &name){
    static const QRegularExpression chars("^[A-Za-z0-9._/-]{1,512}$");
    if(!chars.match(name).hasMatch()||name.startsWith('/'))return false;
    for(const auto &part:name.split('/'))if(part.isEmpty()||part.startsWith('.')||part.endsWith('.')||part.contains(".."))return false;
    return true;
}
bool emptyMigrationDirectory(const QString &dir){
    return !dir.isEmpty()&&QFileInfo(dir).isDir()&&QDir(dir).entryList(QDir::AllEntries|QDir::Hidden|QDir::System|QDir::NoDotAndDotDot).isEmpty();
}
bool cvsMarker(const QString &dir){
    const QFileInfo meta(QDir(dir).filePath("CVS"));
    const QFileInfo entries(QDir(dir).filePath("CVS/Entries"));
    return meta.isDir()&&!meta.isSymLink()&&entries.isFile()&&!entries.isSymLink();
}
}
// GD155-C: local CVS bridge preflight never grants execution. Bind the
// redacted native response to the exact explicitly selected physical target
// and optional author-map file, without retaining or transmitting the module.
std::optional<std::pair<MainWindow::MigrationCvsImportSelection,gitdock::v1::MigrationBridgeQuery>> MainWindow::readMigrationCvsImportSelection(const QString &target,const QString &authors,QString &problem) const{
    if(!hasRepo_){problem=tr("仓库上下文已失效");return {};}
    const auto chosen=PatchSelectedInput::readDirectory(target);
    if(!chosen||!allowedMaintenanceDirectory(chosen->canonical,{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())})){
        problem=tr("目标目录无法核验原始本机身份或与仓库重叠；请另选");return {};
    }
    const auto directory=PatchSelectedInput::readDirectoryContents(chosen->canonical,chosen->identity);
    if(!directory){problem=tr("目标目录身份或内容状态无法核验；请另选");return {};}
    MigrationCvsImportSelection selection;selection.target=directory->directory.canonical;selection.targetIdentity=directory->directory.identity;
    selection.targetEmpty=directory->empty;selection.repository=repo_.repo_id();selection.head=repo_.head_oid();
    using namespace gitdock::v1;MigrationBridgeQuery query;query.set_tree_id(repo_.tree_id());query.set_kind(MIGRATION_BRIDGE_KIND_CVS);
    query.set_source(MIGRATION_SOURCE_KIND_MODULE);query.set_mode(1);
    if(!authors.isEmpty()){
        const auto raw=QDir::fromNativeSeparators(authors);
        if(!PatchSelectedInput::localDrive(raw)||raw.contains(QChar(u'\0'))){problem=tr("作者映射不可安全读取；请明确选择原始本机文件");return {};}
        for(const auto &part:raw.split('/'))if(part=="."||part==".."){problem=tr("作者映射路径含不可核验的别名");return {};}
        const auto path=QDir::cleanPath(raw);const auto parent=PatchSelectedInput::readDirectory(QFileInfo(path).absolutePath());
        if(!parent){problem=tr("作者映射父目录身份不可核验");return {};}
        const auto observed=PatchSelectedInput::read(path,path,{64*1024,true,parent->canonical,parent->identity});
        if(!observed||observed->identity.isEmpty()||QString::fromUtf8(observed->bytes).toUtf8()!=observed->bytes){
            problem=tr("作者映射不可安全读取；路径、身份、编码或大小不支持");return {};
        }
        selection.authors=path;selection.authorParent=parent->canonical;selection.authorParentIdentity=parent->identity;selection.authorIdentity=observed->identity;
        query.set_authors(observed->bytes.constData(),size_t(observed->bytes.size()));
    }
    return std::make_pair(std::move(selection),std::move(query));
}
bool MainWindow::migrationCvsImportInputsCurrent(const MigrationCvsImportSelection &selection,const gitdock::v1::MigrationBridgeQuery &query) const{
    using namespace gitdock::v1;
    if(!hasRepo_||query.kind()!=MIGRATION_BRIDGE_KIND_CVS||query.source()!=MIGRATION_SOURCE_KIND_MODULE||query.mode()!=1||
       query.tree_id()!=repo_.tree_id()||selection.repository!=repo_.repo_id()||selection.head!=repo_.head_oid()||
       selection.targetIdentity.isEmpty()||!allowedMaintenanceDirectory(selection.target,{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())}))return false;
    const auto targetCurrent=[&]{const auto current=PatchSelectedInput::readDirectoryContents(selection.target,selection.targetIdentity);
        return current&&current->directory.canonical==selection.target&&current->directory.identity==selection.targetIdentity&&current->empty==selection.targetEmpty;};
    if(!targetCurrent())return false;
    if(selection.authors.isEmpty()){
        if(!query.authors().empty()||!selection.authorParent.isEmpty()||!selection.authorParentIdentity.isEmpty()||!selection.authorIdentity.isEmpty())return false;
    }else{
        if(selection.authorParent.isEmpty()||selection.authorParentIdentity.isEmpty()||selection.authorIdentity.isEmpty())return false;
        const auto observed=PatchSelectedInput::read(selection.authors,selection.authors,{64*1024,true,selection.authorParent,selection.authorParentIdentity});
        if(!observed||observed->identity!=selection.authorIdentity||observed->bytes!=QByteArray::fromStdString(query.authors()))return false;
    }
    return targetCurrent();
}
bool MainWindow::migrationCvsImportPresentationCurrent(const Job &job) const{
    if(job.kind!=Kind::MigrationBridge||!job.request.has_migration_bridge()||!job.migrationCvsImportSelection)return false;
    const auto &q=job.request.migration_bridge();const auto &selection=*job.migrationCvsImportSelection;
    return hasRepo_&&!active_&&!pending_&&q.kind()==gitdock::v1::MIGRATION_BRIDGE_KIND_CVS&&
        selection.presentationEpoch==migrationCvsImportPresentationEpoch_&&generation_==job.request.generation()&&pages_->currentWidget()==historyPage_&&
        repo_.tree_id()==q.tree_id()&&repo_.repo_id()==selection.repository&&repo_.head_oid()==selection.head;
}
void MainWindow::prepareMigrationBridge(){prepareMigrationBridgeForm(false,{},{});}
void MainWindow::prepareMigrationBridgeForm(bool cvsFresh,const QString &freshTarget,const QString &freshAuthors){
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id(),repository=repo_.repo_id(),head=repo_.head_oid();const auto gen=generation_,formEpoch=migrationCvsImportPresentationEpoch_;
    QDialog dialog(this);dialog.setWindowTitle(tr("迁移桥接（仅预检）"));dialog.resize(700,420);auto *l=column(&dialog);
    auto *kind=new QComboBox;kind->setObjectName("migrationBridgeKind");kind->addItems(bridgeNames);l->addWidget(kind);
    auto *source=new QLineEdit;source->setObjectName("migrationBridgeSource");source->setEchoMode(QLineEdit::PasswordEchoOnEdit);l->addWidget(label(tr("来源（仅在本机校验语法，不传输地址或凭据）")));l->addWidget(source);
    auto *sourcePick=button(tr("选择本地 SVN 来源目录…"));sourcePick->setObjectName("migrationLocalSourcePick");l->addWidget(sourcePick);
    connect(sourcePick,&QPushButton::clicked,&dialog,[&]{const auto p=QFileDialog::getExistingDirectory(&dialog,tr("明确选择本地 SVN 来源目录"));if(!p.isEmpty())source->setText(p);});
    auto *mode=new QComboBox;mode->setObjectName("migrationBridgeMode");l->addWidget(label(tr("计划范围")));l->addWidget(mode);
    auto *target=new QLineEdit;target->setObjectName("migrationBridgeTarget");l->addWidget(label(tr("已存在的目标目录（必须为空）")));l->addWidget(target);
    auto *browse=button(tr("选择目标目录…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{auto p=QFileDialog::getExistingDirectory(&dialog,tr("选择迁移目标目录"));if(!p.isEmpty())target->setText(p);});
    auto *authors=new QLineEdit;authors->setObjectName("migrationBridgeAuthors");authors->setPlaceholderText(tr("可选 CVS 作者映射文件"));l->addWidget(authors);
    auto *pick=button(tr("选择作者映射…"));l->addWidget(pick);connect(pick,&QPushButton::clicked,&dialog,[&]{auto p=QFileDialog::getOpenFileName(&dialog,tr("选择作者映射文件"));if(!p.isEmpty())authors->setText(p);});
    auto modes=[&]{mode->clear();switch(kind->currentIndex()){
        case 0:source->setPlaceholderText(tr("SVN URL 或本机目录"));mode->addItem(tr("标准 trunk/branches/tags 布局"),1);mode->addItem(tr("仅主干"),2);break;
        case 1:source->setPlaceholderText(tr("//depot/…"));mode->addItem(tr("仅当前快照"),1);mode->addItem(tr("计划全部修订"),2);break;
        case 2:source->setPlaceholderText(tr("Arch 档案标识"));mode->addItem(tr("只检测档案依赖"),1);break;
        default:source->setPlaceholderText(tr("CVS 来源模块"));mode->addItem(tr("作者映射与目标预检"),1);break;
    }sourcePick->setEnabled(kind->currentIndex()==0);authors->setEnabled(kind->currentIndex()==3);pick->setEnabled(kind->currentIndex()==3);};
    connect(kind,&QComboBox::currentIndexChanged,&dialog,[&](int){modes();});modes();
    if(cvsFresh){kind->setCurrentIndex(3);target->setText(freshTarget);authors->setText(freshAuthors);
        // Deliberately require the user to re-enter the masked module. No
        // original module, credential or address is kept in the receipt.
        source->setFocus();}
    l->addWidget(label(tr("不访问外部来源、不启动迁移工具、不创建目标历史。")));
    auto *run=button(tr("检查迁移环境"));run->setObjectName("migrationBridgeRun");l->addWidget(run);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("取消"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree)return;
    const auto raw=source->text();if(raw.isEmpty()||raw.size()>1024||raw.contains(QRegularExpression("[\\x00-\\x1f]"))){setStatus(tr("来源不能为空或包含控制字符"));return;}
    using namespace gitdock::v1;MigrationSourceKind category=MIGRATION_SOURCE_KIND_UNSPECIFIED;
    const int k=kind->currentIndex();
    if(k==0){
        if(QDir::isAbsolutePath(raw)&&!raw.startsWith("//"))category=MIGRATION_SOURCE_KIND_LOCAL;
        else{QUrl u(raw,QUrl::StrictMode);
            if(u.isValid()&&QStringList({"http","https","svn","svn+ssh"}).contains(u.scheme())&&!u.host().isEmpty())category=MIGRATION_SOURCE_KIND_NETWORK;}
    }else if(k==1&&raw.startsWith("//")&&raw.size()>2&&!raw.contains(QRegularExpression("\\s")))category=MIGRATION_SOURCE_KIND_DEPOT;
    else if(k==2)category=MIGRATION_SOURCE_KIND_ARCHIVE;
    else if(k==3)category=MIGRATION_SOURCE_KIND_MODULE;
    if(category==MIGRATION_SOURCE_KIND_UNSPECIFIED){setStatus(tr("来源格式无法识别；未访问外部来源。"));return;}
    if(k<2){
        // Keep exact explicitly selected local spelling; do not canonicalize
        // an alias away or infer emptiness from a failed Qt enumeration.
        if(!QDir::isAbsolutePath(target->text())){setStatus(tr("请明确选择或填写目标绝对路径"));return;}
        Request q;auto *v=q.mutable_migration_target_review();v->set_tree_id(tree);v->set_kind(static_cast<MigrationBridgeKind>(k+1));
        v->set_mode(mode->currentData().toUInt());v->set_source(category);v->set_target_directory(utf8(target->text()));
        if(category==MIGRATION_SOURCE_KIND_LOCAL)v->set_local_source_directory(utf8(raw));
        v->set_explicitly_selected(true);auto id=QUuid::createUuid().toString(QUuid::WithoutBraces);id.remove('-');v->set_input_id(utf8(id));
        leavePreview();pages_->setCurrentWidget(historyPage_);queue({Kind::MigrationTargetReview,std::move(q)});return;
    }
    if(k==3){
        if(pending_||generation_!=gen||migrationCvsImportPresentationEpoch_!=formEpoch||repo_.repo_id()!=repository||repo_.head_oid()!=head)return;
        QString problem;auto inputs=readMigrationCvsImportSelection(target->text(),authors->text(),problem);
        if(!inputs){setStatus(problem);return;}
        if(!migrationCvsImportInputsCurrent(inputs->first,inputs->second)){setStatus(tr("CVS 输入已变化；未启动预检，请重新选择"));return;}
        Request q;*q.mutable_migration_bridge()=std::move(inputs->second);
        Job job{Kind::MigrationBridge,std::move(q)};job.migrationCvsImportSelection=std::move(inputs->first);
        leavePreview();pages_->setCurrentWidget(historyPage_);job.migrationCvsImportSelection->presentationEpoch=migrationCvsImportPresentationEpoch_;
        queue(std::move(job));return;
    }
    // Existing GNU Arch route remains a separate capability observation.
    const auto canonical=canonicalMaintenanceDirectory(target->text());
    if(!allowedMaintenanceDirectory(canonical,{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())})){setStatus(tr("目标目录不存在、位于仓库或元数据目录中；请另选"));return;}
    migrationBridgeTarget_=canonical;leavePreview();pages_->setCurrentWidget(historyPage_);
    Request q;auto *v=q.mutable_migration_bridge();v->set_tree_id(tree);v->set_kind(static_cast<MigrationBridgeKind>(k+1));v->set_mode(mode->currentData().toUInt());v->set_source(category);queue({Kind::MigrationBridge,std::move(q)});
}
void MainWindow::showMigrationBridge(const gitdock::v1::MigrationBridge &bridge,const Job &origin){
    const bool cvs=bridge.kind()==gitdock::v1::MIGRATION_BRIDGE_KIND_CVS;
    const auto &query=origin.request.migration_bridge();
    if(cvs&&(!origin.migrationCvsImportSelection||!origin.request.has_migration_bridge()||bridge.tree_id()!=query.tree_id()||
        bridge.kind()!=query.kind()||bridge.source()!=query.source()||bridge.mode()!=query.mode()||
        bridge.authors_supplied()!=!query.authors().empty()||bridge.dependency()!="cvs"||bridge.author_rows()>1000)){
        setStatus(tr("CVS 预检响应与原始选择不一致；请重新预检"));return;
    }
    const auto sameScope=[&]{return migrationCvsImportPresentationCurrent(origin);};
    const auto currentInputs=[&]{return sameScope()&&migrationCvsImportInputsCurrent(*origin.migrationCvsImportSelection,query);};
    QDialog dialog(this);dialog.setWindowTitle(tr("迁移桥接预检结果"));dialog.resize(850,470);auto *l=column(&dialog);
    const auto name=bridgeNames.value(int(bridge.kind())-1);l->addWidget(label(name,"section"));
    const auto target=cvs?origin.migrationCvsImportSelection->target:migrationBridgeTarget_;
    const bool targetSafe=!cvs&&allowedMaintenanceDirectory(canonicalMaintenanceDirectory(target),{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())});
    const bool empty=cvs?origin.migrationCvsImportSelection->targetEmpty:targetSafe&&emptyMigrationDirectory(target);
    auto *status=label(tr("Git 桥接命令：%1；%2 CLI：%3\n目标：%4\n%5")
        .arg(bridge.command_present()?tr("已检测到"):tr("未检测到"),qs(bridge.dependency()),bridge.dependency_present()?tr("检测到文件"):tr("未检测到文件"),visiblePath(target),
            empty?tr("观察时为空；不保证未来可写"):tr("目标非空/不可用；禁止覆盖")));
    status->setObjectName("migrationBridgeStatus");l->addWidget(status);
    QString mapping;
    switch(bridge.kind()){
    case gitdock::v1::MIGRATION_BRIDGE_KIND_SVN:mapping=bridge.mode()==1?tr("计划映射：trunk → main；branches/tags 待核查"):tr("计划映射：仅 trunk；未核查远端布局");break;
    case gitdock::v1::MIGRATION_BRIDGE_KIND_P4:mapping=bridge.mode()==1?tr("计划读取当前快照；未访问 depot"):tr("计划读取全部修订；未访问 depot");break;
    case gitdock::v1::MIGRATION_BRIDGE_KIND_ARCH:mapping=tr("来源：用户选择的 GNU Arch 档案标识（原文不传入核心）。Git archimport 与 tla 仅能力观察；未验证档案存在、未读取归档或运行脚本。");break;
    default:{
        QStringList problems;for(auto i:bridge.duplicate_lines())problems<<QString::number(i);
        QStringList malformed;for(auto i:bridge.malformed_lines())malformed<<QString::number(i);
        mapping=tr("cvsps：%1；作者映射：%2 行；重复行：%3；格式异常行：%4。未读取真实模块版本。")
        .arg(bridge.cvsps_present()?tr("检测到文件"):tr("未检测到文件")).arg(bridge.author_rows()).arg(problems.join(", "),malformed.join(", "));
        mapping+=bridge.authors_supplied()?tr("\n已提供映射文件；真实模块未读取，无法判断缺失作者、历史与预期引用。"):
            (cvs&&!origin.migrationCvsImportSelection->authors.isEmpty()?tr("\n已明确选择空映射文件（0 行）；真实缺失作者与预期引用未知。"):tr("\n未提供作者映射；真实缺失作者与预期引用未知。"));
        if(bridge.duplicate_lines_size()||bridge.malformed_lines_size())mapping+=tr("\n映射冲突或格式异常；不得用于实际导入。");
        break;}
    }
    auto *map=label(mapping);map->setObjectName("migrationBridgeMapping");l->addWidget(map);
    l->addWidget(label(tr("真实远程来源可访问性、有效依赖组合、实际写权限及版本映射均未验证；没有导入或可执行计划。")));
    int next=0;QPushButton *verify=nullptr,*env=nullptr;bool retired=false;
    if(cvs){verify=button(tr("复核原始输入（只读）"));verify->setObjectName("migrationCvsImportVerify");l->addWidget(verify);}
    auto *again=button(tr("更改输入并重新检查（旧观察失效）"));again->setObjectName("migrationBridgeRecheck");l->addWidget(again);connect(again,&QPushButton::clicked,&dialog,[&]{next=1;dialog.accept();});
    if(bridge.kind()==gitdock::v1::MIGRATION_BRIDGE_KIND_ARCH||cvs){
        env=button(tr("查看版本与环境（不运行迁移依赖）"));env->setObjectName("migrationBridgeEnvironment");l->addWidget(env);
    }
    const auto retire=[&]{retired=true;status->setText(tr("旧 CVS 预检已失效；原目标或作者映射无法再次核验。必须重新选择当前输入，禁止提交旧计划。未执行导入。"));map->clear();map->hide();if(verify)verify->setEnabled(false);if(env)env->setEnabled(false);};
    if(env)connect(env,&QPushButton::clicked,&dialog,[&]{if(retired)return;if(cvs&&!currentInputs()){retire();return;}next=2;dialog.accept();});
    if(cvs){
        status->setTextFormat(Qt::PlainText);map->setTextFormat(Qt::PlainText);
        const auto observedStatus=status->text()+tr("\n仅本次读回原输入一致，其后未知。");
        if(!currentInputs())retire();else status->setText(observedStatus);
        connect(verify,&QPushButton::clicked,&dialog,[&,observedStatus]{if(retired)return;if(!currentInputs())retire();else status->setText(observedStatus);});
    }
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    const auto gen=generation_;
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==bridge.tree_id()&&pages_->currentWidget()==historyPage_){
        if(next==1){
            if(cvs){if(sameScope())prepareMigrationBridgeForm(true,origin.migrationCvsImportSelection->target,origin.migrationCvsImportSelection->authors);}
            else prepareMigrationBridge();
        }else if(next==2&&environment_&&environment_->isEnabled()){
            if(cvs&&(retired||!currentInputs()))setStatus(tr("旧 CVS 预检已失效；请重新选择当前输入"));
            else environment_->click();
        }
    }
}
void MainWindow::showMigrationTargetReview(const gitdock::v1::MigrationTargetReview &review){
    using namespace gitdock::v1;
    const auto &q=review.selection();
    QDialog dialog(this);dialog.setWindowTitle(tr("所选迁移目录 · 只读核验"));dialog.resize(870,480);auto *l=column(&dialog);
    l->addWidget(label(bridgeNames.value(int(q.kind())-1),"section"));
    const auto pathState=[&](int state)->QString{
        switch(state){
        case MIGRATION_PATH_STATE_DIRECTORY_OBSERVED:return tr("已观察本地目录；未验证仓库类型或内容");
        case MIGRATION_PATH_STATE_EMPTY:return tr("已核验目录可枚举且为空；非写入许可");
        case MIGRATION_PATH_STATE_NONEMPTY:return tr("实际目录非空；禁止覆盖");
        case MIGRATION_PATH_STATE_MISSING:return tr("所选路径不存在；不创建");
        case MIGRATION_PATH_STATE_INACCESSIBLE:return tr("目录不可访问；不能判断为空");
        case MIGRATION_PATH_STATE_UNSAFE:return tr("链接、别名、挂载或目录类型不支持；未核验");
        case MIGRATION_PATH_STATE_OVERLAP:return tr("与另一选择或已打开仓库重叠；禁止使用");
        case MIGRATION_PATH_STATE_REMOTE_NOT_CHECKED:return tr("未连接外部来源；可访问性未知");
        default:return tr("未验证");
        }
    };
    QString dependency;
    switch(review.dependency_state()){
    case MIGRATION_DEPENDENCY_STATE_EXECUTABLE_FILE_OBSERVED:dependency=tr("观察到可执行文件元数据（未运行）");break;
    case MIGRATION_DEPENDENCY_STATE_NOT_FOUND:dependency=tr("安全观察范围内未找到");break;
    default:dependency=tr("无法完整核验；不视为已安装");break;
    }
    auto *status=label(tr("Git 已安装桥接命令清单：%1；%2 CLI：%3\n来源：%4\n%5\n目标：%6\n%7")
        .arg(review.command_inventory_observed()?(review.command_present()?tr("已检测到"):tr("未检测到")):tr("未安全检查"),qs(review.dependency()),dependency,
             q.source()==MIGRATION_SOURCE_KIND_LOCAL?visiblePath(qs(q.local_source_directory())):tr("外部来源地址不传入核心"),
             pathState(review.source_state()),visiblePath(qs(q.target_directory())),pathState(review.target_state())));
    status->setObjectName("migrationTargetReviewStatus");status->setWordWrap(true);l->addWidget(status);
    const auto mapping=q.kind()==MIGRATION_BRIDGE_KIND_SVN?(q.mode()==1?tr("计划映射：trunk → main；branches/tags 待核查"):tr("计划映射：仅 trunk；未读取来源布局")):
        (q.mode()==1?tr("计划读取当前快照；未读取 depot"):tr("计划读取全部修订；未读取 depot"));
    auto *map=label(mapping);map->setObjectName("migrationTargetReviewMapping");l->addWidget(map);
    l->addWidget(label(tr("仅限元数据观察；未验证远程连接、目标写权限、实际版本映射或依赖组合。旧观察随输入或目录变化失效；没有导入、克隆、同步或可执行计划。")));
    auto *recheck=button(tr("复核当前选择"));recheck->setObjectName("migrationTargetReviewRecheck");l->addWidget(recheck);
    auto *again=button(tr("更改输入并重新检查"));again->setObjectName("migrationTargetReviewChange");l->addWidget(again);
    auto *close=button(tr("关闭"));l->addWidget(close);
    bool same=false;connect(recheck,&QPushButton::clicked,&dialog,[&]{same=true;dialog.accept();});
    connect(again,&QPushButton::clicked,&dialog,&QDialog::accept);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=q.tree_id())return;
    if(same){Request request;auto *v=request.mutable_migration_target_review();*v=q;v->set_expected_observation_id(review.observation_id());queue({Kind::MigrationTargetReview,std::move(request)});}
    else prepareMigrationBridge();
}
// GD153-C: bind the receipt to the exact selected input bytes and
// identities. Only the explicitly selected ordinary files are read. A
// changed/missing/aliased input retires the old private result; no import.
std::optional<std::pair<MainWindow::MigrationQuiltSelection,gitdock::v1::MigrationQuiltQuery>> MainWindow::readMigrationQuiltSelection(const QString &directory,const QString &series,const QString &base,bool skip,QString &problem) const{
    if(!hasRepo_){problem=tr("仓库上下文已失效");return {};}
    const auto root=PatchSelectedInput::readDirectory(directory);const int len=repo_.object_format()=="sha256"?64:40;
    if(!root||!safeQuiltName(series)||!fullStorageOid(base,len)){problem=tr("基准提交、补丁目录或 series 文件名无效；仅支持可核验的原始本机目录");return {};}
    const auto selected=root->canonical;
    MigrationQuiltSelection selection;selection.directory=selected;selection.directoryIdentity=root->identity;selection.series=series;selection.repository=repo_.repo_id();selection.head=repo_.head_oid();
    auto readInside=[&](const QString &name,qsizetype limit,bool allowEmpty)->std::optional<QByteArray>{
        if(!safeQuiltName(name))return {};
        const auto path=QDir::cleanPath(QDir(selected).filePath(name));
        const auto canonical=QFileInfo(path).canonicalFilePath();
        // Refuse alias components, not merely an escaping final path.
        if(canonical!=path||!withinMaintenancePath(canonical,selected)||canonical==selected)return {};
        auto observed=PatchSelectedInput::read(path,canonical,{limit,allowEmpty,selection.directory,selection.directoryIdentity});
        if(!observed||observed->canonical!=canonical||observed->identity.isEmpty())return {};
        selection.canonicalFiles<<canonical;selection.identities<<observed->identity;
        return std::move(observed->bytes);
    };
    auto order=readInside(series,16*1024,false);if(!order||QString::fromUtf8(*order).toUtf8()!=*order){problem=tr("无法安全读取顺序文件（路径越界、不可读或编码无效）");return {};}
    gitdock::v1::MigrationQuiltQuery query;query.set_tree_id(repo_.tree_id());query.set_base_oid(utf8(base));query.set_skip_empty(skip);query.set_series(order->constData(),size_t(order->size()));
    QSet<QString> seen;qsizetype bytes=0;quint32 line=0;
    for(const auto &raw:QString::fromUtf8(*order).split('\n')){
        ++line;const auto entry=raw.trimmed();if(entry.isEmpty()||entry.startsWith('#'))continue;
        const auto fields=entry.split(QRegularExpression("\\s+"),Qt::SkipEmptyParts);
        if(fields.isEmpty()||fields.size()>2||(fields.size()==2&&fields[1]!="-p1")||!safeQuiltName(fields[0])||seen.contains(fields[0])||seen.size()>=32){problem=tr("series 第 %1 行路径、选项或重复项不安全；停止队列").arg(line);return {};}
        // A true zero-byte patch remains an observed ordinary file, not a
        // missing item; the existing native skip_empty policy decides it.
        auto patch=readInside(fields[0],128*1024,true);if(!patch||(bytes+=patch->size())>512*1024){problem=tr("series 第 %1 行缺失、越界或超限；停止队列").arg(line);return {};}
        seen.insert(fields[0]);selection.lines<<line;auto *item=query.add_patches();item->set_name(utf8(fields[0]));item->set_data(patch->constData(),size_t(patch->size()));
    }
    if(seen.isEmpty()){problem=tr("补丁顺序为空");return {};}
    const auto finalRoot=PatchSelectedInput::readDirectory(selected);
    if(!finalRoot||finalRoot->canonical!=selected||finalRoot->identity!=selection.directoryIdentity){problem=tr("补丁目录身份已变化；未启动预检");return {};}
    return std::make_pair(std::move(selection),std::move(query));
}
bool MainWindow::migrationQuiltInputsCurrent(const MigrationQuiltSelection &selection,const gitdock::v1::MigrationQuiltQuery &query) const{
    if(!hasRepo_||repo_.tree_id()!=query.tree_id()||repo_.repo_id()!=selection.repository||repo_.head_oid()!=selection.head||
        selection.directoryIdentity.isEmpty()||selection.canonicalFiles.size()!=query.patches_size()+1||
        selection.identities.size()!=selection.canonicalFiles.size()||selection.lines.size()!=query.patches_size())return false;
    const auto rootCurrent=[&]{const auto root=PatchSelectedInput::readDirectory(selection.directory);return root&&root->canonical==selection.directory&&root->identity==selection.directoryIdentity;};
    if(!rootCurrent())return false;
    // Never follow a newly introduced series entry during recheck. Only
    // the exact originally authorized file names and byte payloads may be
    // re-observed. A changed series immediately requires fresh consent.
    const auto same=[&](const QString &name,int index,const std::string &bytes,qsizetype limit,bool allowEmpty){
        if(!safeQuiltName(name))return false;const auto path=QDir::cleanPath(QDir(selection.directory).filePath(name));
        if(path!=selection.canonicalFiles.at(index)||QFileInfo(path).canonicalFilePath()!=path)return false;
        const auto observed=PatchSelectedInput::read(path,path,{limit,allowEmpty,selection.directory,selection.directoryIdentity});
        return observed&&observed->identity==selection.identities.at(index)&&observed->bytes==QByteArray::fromStdString(bytes);
    };
    if(!same(selection.series,0,query.series(),16*1024,false))return false;
    for(int i=0;i<query.patches_size();++i)if(!same(qs(query.patches(i).name()),i+1,query.patches(i).data(),128*1024,true))return false;
    return rootCurrent();
}
void MainWindow::prepareMigrationQuilt(){
    prepareMigrationQuiltForm({},QStringLiteral("series"),detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_,false);
}
void MainWindow::prepareMigrationQuiltForm(const QString &directory,const QString &seriesName,const QString &baseOid,bool skipEmpty){
    if(!hasRepo_||active_||pending_)return;const auto tree=repo_.tree_id(),repository=repo_.repo_id(),head=repo_.head_oid();const auto gen=generation_;
    QDialog dialog(this);dialog.setWindowTitle(tr("Quilt 补丁队列预检"));auto *l=column(&dialog);
    auto *base=new QLineEdit(baseOid);base->setObjectName("migrationQuiltBase");l->addWidget(label(tr("基准完整提交")));l->addWidget(base);
    auto *dir=new QLineEdit(directory);dir->setObjectName("migrationQuiltDir");l->addWidget(label(tr("明确选择补丁目录")));l->addWidget(dir);
    auto *browse=button(tr("选择目录…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{auto s=QFileDialog::getExistingDirectory(&dialog,tr("选择可信 Quilt 补丁目录"));if(!s.isEmpty())dir->setText(s);});
    auto *series=new QLineEdit(seriesName);series->setObjectName("migrationQuiltSeries");l->addWidget(label(tr("相对顺序文件")));l->addWidget(series);
    auto *skip=new QCheckBox(tr("跳过真正的空补丁"));skip->setObjectName("migrationQuiltSkip");skip->setChecked(skipEmpty);l->addWidget(skip);
    l->addWidget(label(tr("仅有限安全相对路径与 -p1 顺序；实际 Git 在独立暂存索引逐项预检，不运行 quiltimport 脚本或创建提交。")));
    auto *run=button(tr("预检补丁队列"));run->setObjectName("migrationQuiltRun");l->addWidget(run);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||pending_||generation_!=gen||repo_.tree_id()!=tree||repo_.repo_id()!=repository||repo_.head_oid()!=head)return;
    QString problem;auto inputs=readMigrationQuiltSelection(dir->text(),series->text(),base->text(),skip->isChecked(),problem);
    if(!inputs){setStatus(problem);return;}
    // Check the entire selection twice before queuing. No retained path is
    // transmitted to the core and no source patch is ever applied in place.
    if(!migrationQuiltInputsCurrent(inputs->first,inputs->second)){setStatus(tr("补丁队列输入已变化；未启动预检，请重新选择。"));return;}
    gitdock::v1::Request request;*request.mutable_migration_quilt()=std::move(inputs->second);
    Job job{Kind::MigrationQuilt,std::move(request)};job.migrationQuiltSelection=std::move(inputs->first);
    leavePreview();pages_->setCurrentWidget(historyPage_);queue(std::move(job));
}
void MainWindow::showMigrationQuilt(const gitdock::v1::MigrationQuilt &quilt,const Job &origin){
    if(!origin.migrationQuiltSelection||!origin.request.has_migration_quilt()){setStatus(tr("未核验原补丁队列；需要重新预检。"));return;}
    const auto &selection=*origin.migrationQuiltSelection;const auto &query=origin.request.migration_quilt();
    const int len=repo_.object_format()=="sha256"?64:40;
    bool shape=quilt.tree_id()==query.tree_id()&&quilt.base_oid()==query.base_oid()&&quilt.skip_empty()==query.skip_empty()&&
        quilt.rows_size()==query.patches_size()&&quilt.rows_size()==selection.lines.size()&&selection.identities.size()==quilt.rows_size()+1&&
        selection.canonicalFiles.size()==selection.identities.size()&&!selection.directoryIdentity.isEmpty()&&quilt.complete()==(quilt.failed_line()==0)&&
        (quilt.complete()?fullStorageOid(qs(quilt.private_tree_oid()),len):quilt.private_tree_oid().empty());
    bool failureSeen=false;
    for(int i=0;shape&&i<quilt.rows_size();++i){
        const auto &row=quilt.rows(i);const bool failed=row.line()==quilt.failed_line();
        shape=row.line()==selection.lines.at(i)&&row.name()==query.patches(i).name()&&!(row.checked()&&row.skipped())&&(!row.skipped()||query.skip_empty());
        if(failed){shape=shape&&!failureSeen&&!row.checked()&&!row.skipped();failureSeen=true;}
        else if(failureSeen)shape=shape&&!row.checked()&&!row.skipped();
        else shape=shape&&(row.checked()||row.skipped());
    }
    if(!shape||failureSeen!=!quilt.complete()){setStatus(tr("补丁队列预检响应与原输入不一致；请重新预检。"));return;}
    const auto sameScope=[&]{return hasRepo_&&!active_&&!pending_&&generation_==origin.request.generation()&&pages_->currentWidget()==historyPage_&&
        repo_.tree_id()==query.tree_id()&&repo_.repo_id()==selection.repository&&repo_.head_oid()==selection.head;};
    const auto currentInputs=[&]{return sameScope()&&migrationQuiltInputsCurrent(selection,query);};
    QDialog dialog(this);dialog.setWindowTitle(tr("Quilt 补丁队列预检结果"));dialog.setObjectName("migrationQuiltReceipt");dialog.resize(860,480);auto *l=column(&dialog);
    auto *status=label();status->setObjectName("migrationQuiltStatus");l->addWidget(status);
    auto *rows=new QTableWidget(0,4);rows->setObjectName("migrationQuiltRows");l->addWidget(rows);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setHorizontalHeaderLabels({tr("顺序文件行"),tr("补丁 / 主题"),tr("作者"),tr("状态")});rows->horizontalHeader()->setStretchLastSection(true);
    auto *tree=label();tree->setObjectName("migrationQuiltPrivateTree");l->addWidget(tree);
    auto *recheck=button(tr("复核原输入（只读）"));recheck->setObjectName("migrationQuiltRecheck");l->addWidget(recheck);
    auto *again=button(tr("重新选择队列"));again->setObjectName("migrationQuiltAgain");l->addWidget(again);connect(again,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    bool retired=false;
    const auto retire=[&]{retired=true;rows->setRowCount(0);tree->clear();tree->hide();recheck->setEnabled(false);
        status->setText(tr("旧预检已失效；原队列文件、版本或身份无法再次核对。重新选择当前输入，禁止使用旧计划；未执行导入。"));};
    const auto explain=[&]{status->setText(quilt.complete()?tr("独立暂存索引逐项预检完成；原输入在本次读取时一致，其后未知。未创建提交。"):
        tr("第 %1 行未通过，后续补丁未执行；原输入在本次读取时一致，其后未知。").arg(quilt.failed_line()));};
    if(!currentInputs())retire();
    else{
        explain();rows->setRowCount(quilt.rows_size());
        for(int i=0;i<quilt.rows_size();++i){const auto &row=quilt.rows(i);const QStringList cols={QString::number(row.line()),qs(row.name())+" / "+(row.subject_present()?qs(row.subject()):tr("未提供主题")),row.author_present()?tr("存在（未展示身份）"):tr("缺失"),row.skipped()?tr("跳过空项"):row.checked()?tr("私有预检通过"):tr("未通过/未执行")};
            for(int j=0;j<cols.size();++j)rows->setItem(i,j,new QTableWidgetItem(cols[j]));}
        if(quilt.complete())tree->setText(tr("私有树读回：%1").arg(qs(quilt.private_tree_oid())));else tree->hide();
    }
    connect(recheck,&QPushButton::clicked,&dialog,[&]{if(retired)return;if(!currentInputs())retire();else explain();});
    if(dialog.exec()==QDialog::Accepted&&sameScope())prepareMigrationQuiltForm(selection.directory,selection.series,qs(query.base_oid()),query.skip_empty());
}
void MainWindow::prepareMigrationCvs(){
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();
    QDialog dialog(this);dialog.setWindowTitle(tr("CVS 导出目标复核（不写入）"));auto *l=column(&dialog);
    auto *oid=new QLineEdit(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_);oid->setObjectName("migrationCvsOid");l->addWidget(label(tr("来源完整单提交")));l->addWidget(oid);
    auto *dir=new QLineEdit;dir->setObjectName("migrationCvsDirectory");l->addWidget(label(tr("CVS 工作副本（只检查标记）")));l->addWidget(dir);
    auto *browse=button(tr("选择目录…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{auto p=QFileDialog::getExistingDirectory(&dialog,tr("选择 CVS 工作副本"));if(!p.isEmpty())dir->setText(p);});
    l->addWidget(label(tr("仅复核实际 Git 单提交差异和目标标记，不运行 CVS 导出、覆盖文件或远程提交。")));
    auto *run=button(tr("复核目标"));run->setObjectName("migrationCvsRun");l->addWidget(run);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree)return;
    const auto canonical=canonicalMaintenanceDirectory(dir->text());const int len=repo_.object_format()=="sha256"?64:40;
    if(!allowedMaintenanceDirectory(canonical,{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())})||!fullStorageOid(oid->text(),len)){setStatus(tr("CVS 目标目录或来源提交无效；未写入"));return;}
    migrationCvsTarget_=canonical;leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;auto *v=q.mutable_migration_cvs();v->set_tree_id(tree);v->set_commit_oid(utf8(oid->text()));queue({Kind::MigrationCvs,std::move(q)});
}
void MainWindow::showMigrationCvs(const gitdock::v1::MigrationCvs &cvs){
    QDialog dialog(this);dialog.setWindowTitle(tr("CVS 单提交导出目标复核"));dialog.resize(840,480);auto *l=column(&dialog);
    const bool mark=allowedMaintenanceDirectory(canonicalMaintenanceDirectory(migrationCvsTarget_),{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())})&&cvsMarker(migrationCvsTarget_);
    auto *status=label(tr("来源提交：%1\n目标：%2\nCVS 标记：%3；版本和冲突未知。桥接命令 %4，CVS CLI 文件 %5。")
      .arg(qs(cvs.commit_oid()),visiblePath(migrationCvsTarget_),mark?tr("检测到 CVS/Entries"):tr("缺失/不安全"),cvs.command_present()?tr("已检测"):tr("未检测"),cvs.cvs_present()?tr("已检测"):tr("未检测")));
    status->setObjectName("migrationCvsStatus");l->addWidget(status);
    auto *rows=new QTableWidget(cvs.files_size(),3);rows->setObjectName("migrationCvsRows");l->addWidget(rows);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setHorizontalHeaderLabels({tr("来源提交文件"),tr("增加"),tr("删除")});
    for(int i=0;i<cvs.files_size();++i){const auto &f=cvs.files(i);rows->setItem(i,0,new QTableWidgetItem(qs(f.display_path())));rows->setItem(i,1,new QTableWidgetItem(cvs.stats_available()&&!f.binary()?QString::number(f.added()):tr("—")));rows->setItem(i,2,new QTableWidgetItem(cvs.stats_available()&&!f.binary()?QString::number(f.deleted()):tr("—")));}
    l->addWidget(label(tr("版本匹配、目标覆盖与并发占用未验证，不会写 CVS 工作副本或远端。")));
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
}
void MainWindow::queryMigrationTool(){
    if(!hasRepo_||active_)return;
    const auto tree=repo_.tree_id();const auto gen=generation_;
    auto *origin=pages_->currentWidget();const auto scope=scope_->currentData().toString(),detail=detailOid_,base=baseOid_;
    const auto selectedPath=[&]()->QByteArray{
        if(origin==historyPage_&&files_->currentRow()>=0&&files_->item(files_->currentRow(),0)&&!files_->selectedItems().isEmpty())
            return files_->item(files_->currentRow(),0)->data(Qt::UserRole).toByteArray();
        return {};
    };
    const auto path=selectedPath();
    QStringList names={tr("GD157 CVS 服务端"),tr("GD158 filter-branch"),tr("GD159 git-gui"),tr("GD160 gitk"),tr("GD161 citool"),tr("GD163 gitweb")};
    bool ok=false;auto name=QInputDialog::getItem(this,tr("外部工具能力检测"),tr("选择工具（不启动）"),names,0,false,&ok);
    if(!ok||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=origin||
       scope_->currentData().toString()!=scope||detailOid_!=detail||baseOid_!=base||selectedPath()!=path)return;
    int index=names.indexOf(name);if(index<0)return;
    // Capability detection itself does not leave the current page, clear a
    // selected history range, or close a file preview on cancellation.
    migrationToolOrigin_=origin;migrationToolScope_=scope;migrationToolDetail_=detail;migrationToolBase_=base;migrationToolPath_=path;
    gitdock::v1::Request q;auto *v=q.mutable_migration_tool();v->set_tree_id(tree);v->set_kind(static_cast<gitdock::v1::MigrationToolKind>(index+1));queue({Kind::MigrationTool,std::move(q)});
}
void MainWindow::showMigrationTool(const gitdock::v1::MigrationTool &tool){
    using namespace gitdock::v1;
    if(tool.history_collected()||tool.kind()<MIGRATION_TOOL_KIND_CVS_SERVER||tool.kind()>MIGRATION_TOOL_KIND_GITWEB)return;
    const bool web=tool.kind()==MIGRATION_TOOL_KIND_GITWEB;
    const bool gui=tool.kind()==MIGRATION_TOOL_KIND_GUI||tool.kind()==MIGRATION_TOOL_KIND_CITOOL;
    const auto pathState=tool.gui_path_candidate_state(),execState=tool.gui_exec_path_candidate_state();
    const auto stateOk=[](int v){return v>=MIGRATION_EXECUTABLE_STATE_UNKNOWN&&v<=MIGRATION_EXECUTABLE_STATE_VISIBLE;};
    if(tool.fixed_gui_filename_observed()){
        if(!gui||!stateOk(pathState)||!stateOk(execState)||tool.gui_path_directories_observed()>128||
           (pathState==MIGRATION_EXECUTABLE_STATE_UNKNOWN)!=(tool.gui_path_directories_observed()==0)||
           tool.path_executable_visible()!=(pathState==MIGRATION_EXECUTABLE_STATE_VISIBLE))return;
    }else if(pathState!=MIGRATION_EXECUTABLE_STATE_UNKNOWN||execState!=MIGRATION_EXECUTABLE_STATE_UNKNOWN||tool.gui_path_directories_observed())return;
    if(gui&&tool.command()!=(tool.kind()==MIGRATION_TOOL_KIND_GUI?"gui":"citool"))return;
    if(web){
        const auto state=tool.web_address_state();const bool configured=state=="configured";
        if((state!="unknown"&&state!="not_configured"&&state!="hidden_or_invalid"&&state!="ambiguous"&&!configured)||tool.web_config_observed()!=(state!="unknown")||
            (!tool.web_config_observed()&&tool.web_include_count())||
            (!configured&&(!tool.web_address().empty()||!tool.web_scheme().empty()||!tool.web_host().empty()||!tool.web_port().empty())))return;
        if(configured){
            const auto literal=qs(tool.web_address());const QUrl parsed(literal,QUrl::StrictMode);const auto host=qs(tool.web_host()),port=qs(tool.web_port());
            if(literal.size()>512||!parsed.isValid()||(parsed.scheme()!="http"&&parsed.scheme()!="https")||parsed.scheme()!=qs(tool.web_scheme())||parsed.host()!=host||
                (port.isEmpty()?parsed.port()!=-1:parsed.port()!=port.toInt())||!parsed.userInfo().isEmpty()||parsed.hasQuery()||parsed.hasFragment())return;
        }
    }else if(tool.web_config_observed()||!tool.web_address_state().empty()||!tool.web_address().empty()||!tool.web_scheme().empty()||!tool.web_host().empty()||!tool.web_port().empty()||tool.web_include_count())return;
    if(tool.cvs_local_modules_size()>100||(!tool.cvs_ref_mapping_observed()&&tool.cvs_local_modules_size())||
       (tool.cvs_ref_mapping_observed()&&!tool.cvs_config_observed()))return;
    QSet<QString> cvsNames;for(const auto &row:tool.cvs_local_modules()){
        const auto name=qs(row.name());if(!name.startsWith("refs/heads/")||name.size()<=11||cvsNames.contains(name)||
           !fullStorageOid(qs(row.oid()),repo_.object_format()=="sha256"?64:40))return;
        cvsNames.insert(name);
    }
    const auto gen=generation_;const auto origin=migrationToolOrigin_;const auto scope=migrationToolScope_,detail=migrationToolDetail_,base=migrationToolBase_;
    const auto path=migrationToolPath_;
    auto same=[&]{
        if(!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tool.tree_id()||pages_->currentWidget()!=origin||
           scope_->currentData().toString()!=scope||detailOid_!=detail||baseOid_!=base)return false;
        if(origin==historyPage_){
            const auto *item=files_->currentRow()>=0&&!files_->selectedItems().isEmpty()?files_->item(files_->currentRow(),0):nullptr;
            if((item?item->data(Qt::UserRole).toByteArray():QByteArray())!=path)return false;
        }
        return true;
    };
    if(!same())return;
    QDialog dialog(this);dialog.setWindowTitle(tr("外部工具能力检测"));dialog.resize(800,500);auto *l=column(&dialog,14);
    auto *status=label(tr("Git 版本：%1\n命令：%2\n命令列表：%3；PATH 文件：%4。")
        .arg(qs(tool.git_version()),qs(tool.command()),tool.command_present()?tr("存在"):tr("未检测"),tool.path_executable_visible()?tr("存在"):tr("未检测")));
    status->setObjectName("migrationToolStatus");l->addWidget(status);
    const auto exactProjectRoot=qs(repo_.root());
    // The core's canonical Windows path may carry the native verbatim
    // prefix and backslashes. Normalize only its human-facing spelling;
    // the exact authorized path/tree and same() selection guards stay raw.
    const auto shownProjectRoot=visiblePath(normalizedMaintenancePath(exactProjectRoot));
    auto *context=label(tr("项目：%1\n打开时 HEAD：%2\n历史范围：%3").arg(shownProjectRoot,qs(repo_.head_oid()),scope_->currentText()));
    context->setObjectName("migrationToolContext");context->setAccessibleDescription(exactProjectRoot);
    context->setToolTip(QStringLiteral("<qt>%1</qt>").arg(visiblePath(exactProjectRoot).toHtmlEscaped()));l->addWidget(context);
    l->addWidget(label(tr("仅检测本机命令和文件可见性，不验证依赖完整性、启动成功、历史、外部仓库或网络访问。未启动外部程序。")));
    QPushButton *fallback=nullptr;QComboBox *from=nullptr,*onto=nullptr;QCheckBox *fileOnly=nullptr;int action=0;
    switch(tool.kind()){
      case MIGRATION_TOOL_KIND_CVS_SERVER:{
        auto state=[&](int v)->QString{
            switch(v){
            case MIGRATION_CVS_ENABLE_STATE_ENABLED:return tr("直接配置启用");
            case MIGRATION_CVS_ENABLE_STATE_DISABLED:return tr("直接配置禁用");
            case MIGRATION_CVS_ENABLE_STATE_NOT_CONFIGURED:return tr("直接配置未设置");
            default:return tr("未知");
            }
        };
        auto *config=label(tool.cvs_config_observed()?tr("CVS 仓库直接配置：%1；ext：%2；pserver：%3。未展开 include：%4。有效服务设置及许可未知。")
          .arg(state(tool.cvs_direct_enabled()),state(tool.cvs_ext_enabled()),state(tool.cvs_pserver_enabled())).arg(tool.cvs_include_count()):tr("CVS 直接配置不可核验；模块与服务状态未知，不补写设置。"));
        config->setObjectName("migrationCvsServerConfig");l->addWidget(config);
        auto *mapping=button(tr("查看本仓库模块映射（只读）"));mapping->setObjectName("migrationToolFallback");l->addWidget(mapping);
        connect(mapping,&QPushButton::clicked,&dialog,[&]{
            if(!same())return;QDialog map(&dialog);map.setWindowTitle(tr("CVS 模块映射 · 本仓库"));map.resize(850,440);auto *pane=column(&map);
            pane->addWidget(label(tr("仓库：%1。Git CVS 服务按分支映射模块；此处仅本地引用快照，不代表已有可连接服务或授权。").arg(visiblePath(qs(repo_.root())))));
            pane->addWidget(label(tool.cvs_ref_mapping_observed()?tr("已读取实际本地直接分支；服务端启用与可访问性仍未知。"):tr("未能安全读取完整直接分支，映射未知；不猜测模块。")));
            auto *rows=new QTableWidget(tool.cvs_ref_mapping_observed()?tool.cvs_local_modules_size():0,3);rows->setObjectName("migrationCvsServerModules");pane->addWidget(rows);
            rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setHorizontalHeaderLabels({tr("模块（本地分支）"),tr("引用"),tr("完整对象标识")});rows->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);
            for(int i=0;i<rows->rowCount();++i){const auto &r=tool.cvs_local_modules(i);for(int c=0;c<3;++c){
                const QString value=c==0?qs(r.name()).mid(11):c==1?qs(r.name()):qs(r.oid());
                auto *cell=new QTableWidgetItem(value);cell->setToolTip("<qt>"+value.toHtmlEscaped()+"</qt>");cell->setData(Qt::AccessibleTextRole,value);rows->setItem(i,c,cell);
            }}
            auto *close=button(tr("关闭映射"));pane->addWidget(close);connect(close,&QPushButton::clicked,&map,&QDialog::reject);map.exec();
        });
        break;
      }
      case MIGRATION_TOOL_KIND_FILTER_BRANCH:{
        l->addWidget(label(tr("旧式过滤改写与交互式变基不等价。不会转移过滤器、命令或脚本；仅可手工选择已知源分支与目标范围，重新制定只读变基草稿。")));
        from=new QComboBox;onto=new QComboBox;from->setObjectName("migrationRewriteSource");onto->setObjectName("migrationRewriteTarget");
        from->addItem(tr("明确选择源分支"),QString());onto->addItem(tr("明确选择目标分支"),QString());
        for(const auto &branch:repo_.branches())if(fullStorageOid(qs(branch.oid()),repo_.object_format()=="sha256"?64:40)){
            from->addItem(qs(branch.name())+" · "+qs(branch.oid()).left(12),qs(branch.oid()));
            onto->addItem(qs(branch.name())+" · "+qs(branch.oid()).left(12),qs(branch.oid()));
        }
        // Preselect source only when the chosen range identifies one branch
        // uniquely; identical pointers/aggregate scope require manual choice.
        const auto sourceOid=scope.isEmpty()?qs(repo_.head_oid()):scope;
        int initial=-1,count=0;for(int i=1;i<from->count();++i)if(from->itemData(i).toString()==sourceOid){initial=i;++count;}
        if(count==1)from->setCurrentIndex(initial);
        l->addWidget(from);l->addWidget(onto);
        fallback=button(tr("制定交互式变基草稿（只读）"));fallback->setObjectName("migrationToolFallback");l->addWidget(fallback);
        auto *range=label({},"migrationRewriteRange");l->addWidget(range);
        // The switch case ends before dialog.exec(); retain the widget
        // pointers by value in the dialog-owned signal connections, never a
        // reference to the case-local range pointer's expired stack slot.
        auto update=[this,from,onto,fallback,range]{
            const auto src=from->currentData().toString(),dst=onto->currentData().toString();
            const bool usable=!repo_.shallow()&&!src.isEmpty()&&!dst.isEmpty()&&src!=dst&&from->count()>2;
            fallback->setEnabled(usable);
            range->setText(usable?tr("源：%1\n目标：%2\n实际共同祖先及线性范围将在新草稿独立核验。").arg(src,dst):tr("暂无可安全转换的范围；请手工选择不同的已知本地分支。浅克隆与相同尖端不支持。"));
        };connect(from,&QComboBox::currentIndexChanged,&dialog,update);connect(onto,&QComboBox::currentIndexChanged,&dialog,update);update();
        break;
      }
      case MIGRATION_TOOL_KIND_GITK:{
        l->addWidget(label(tr("保留同一本机项目与当前历史范围；不运行外部历史浏览器，内置历史不会切换检出。")));
        if(origin==historyPage_&&!path.isEmpty()&&fullStorageOid(detail,repo_.object_format()=="sha256"?64:40)){
            fileOnly=new QCheckBox(tr("改为明确选中的固定提交文件历史（仅此路径）"));
            fileOnly->setObjectName("migrationHistorySelectedFile");l->addWidget(fileOnly);
            l->addWidget(label(tr("可选固定版本：%1；实际所选路径：%2").arg(detail,visiblePath(QString::fromUtf8(path)))));
        }
        fallback=button(tr("打开同一范围的内置历史"));break;
      }
      case MIGRATION_TOOL_KIND_GITWEB:{
        dialog.setWindowTitle(tr("仓库网页视图 · 只读入口诊断"));
        const auto state=tool.web_address_state();
        auto *addressState=label(state=="configured"?tr("已观察本仓库直接配置的浏览地址；协议及主机仅语法核对，未访问。"):
          state=="not_configured"?tr("本仓库直接配置未配置可用入口；未查询服务器配置，不猜测公网地址。"):
          state=="ambiguous"?tr("直接浏览地址重复；不选择或披露任一地址。"):
          state=="hidden_or_invalid"?tr("直接浏览地址格式不支持或包含敏感成分，未披露。"):
          tr("直接浏览地址无法核验；状态未知，不推断未配置。"),"info");addressState->setObjectName("migrationWebAddressState");l->addWidget(addressState);
        auto *address=new QLineEdit(qs(tool.web_address()));address->setObjectName("migrationWebConfiguredAddress");address->setReadOnly(true);address->setAccessibleName(tr("直接配置的项目浏览地址"));address->setPlaceholderText(tr("没有可显示的已核验地址"));l->addWidget(address);
        auto *host=label(state=="configured"?tr("协议：%1；主机：%2；显式端口：%3").arg(qs(tool.web_scheme()),qs(tool.web_host()),tool.web_port().empty()?tr("未指定"):qs(tool.web_port())):tr("协议、主机和端口：未知。"));host->setObjectName("migrationWebConfiguredHost");l->addWidget(host);
        l->addWidget(label(tr("范围仅本仓库直接 gitdock.webViewUrl；外部配置引用 %1 条未展开。不是远程克隆地址或真实服务器状态。不会打开浏览器或启动服务。").arg(tool.web_include_count()),"info"));
        auto *logs=button(tr("操作日志（只读）"));logs->setObjectName("migrationWebTaskAudit");l->addWidget(logs);
        connect(logs,&QPushButton::clicked,&dialog,[&]{action=2;dialog.accept();});
        fallback=button(tr("设置本地预览（进入 GD-162）"));break;}

      case MIGRATION_TOOL_KIND_GUI:
      case MIGRATION_TOOL_KIND_CITOOL:{
        const auto fixed=tool.kind()==MIGRATION_TOOL_KIND_GUI?QStringLiteral("git-gui"):QStringLiteral("git-citool");
        auto state=[&](int value){switch(value){
            case MIGRATION_EXECUTABLE_STATE_ABSENT:return tr("此固定名称在已核验目录中未找到（不代表未安装）");
            case MIGRATION_EXECUTABLE_STATE_NON_EXECUTABLE:return tr("找到普通文件，但未发现文件执行位");
            case MIGRATION_EXECUTABLE_STATE_VISIBLE:return tr("找到带执行位的普通文件（可执行性、依赖和启动未核验）");
            default:return tr("未知（未核验完整目录、链接或权限）");}};
        auto *pathLabel=label(tool.fixed_gui_filename_observed()?tr("%1 · 当前 PATH：%2；完整核验目录 %3 个。").arg(fixed,state(pathState)).arg(tool.gui_path_directories_observed()):tr("%1 · 当前平台未提供固定文件元数据核验，PATH 状态未知。").arg(fixed));
        pathLabel->setObjectName("migrationGuiPathObservation");pathLabel->setWordWrap(true);l->addWidget(pathLabel);
        auto *execLabel=label(tr("%1 · Git 自身执行目录：%2。").arg(fixed,state(execState)));execLabel->setObjectName("migrationGuiExecObservation");execLabel->setWordWrap(true);l->addWidget(execLabel);
        auto *boundary=label(tr("这里只核验固定候选名称的本机文件元数据；不读取程序内容、不启动外部程序、不判断安装或退出成功。原仓库、历史范围和文件选择保持不变。"));
        boundary->setObjectName("migrationGuiNoLaunch");boundary->setWordWrap(true);l->addWidget(boundary);
        auto *environment=button(tr("打开环境与版本诊断（保留选区）"));environment->setObjectName("migrationGuiEnvironment");l->addWidget(environment);
        connect(environment,&QPushButton::clicked,&dialog,[&]{if(same()){action=3;dialog.accept();}});
        fallback=button(tr("打开本机工作区（不启动外部窗口）"));break;}

      default:break;
    }
    if(fallback){
        fallback->setObjectName("migrationToolFallback");if(tool.kind()!=MIGRATION_TOOL_KIND_FILTER_BRANCH)l->addWidget(fallback);
        connect(fallback,&QPushButton::clicked,&dialog,[&]{action=1;dialog.accept();});
    }
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!same())return;
    if(action==2&&tool.kind()==MIGRATION_TOOL_KIND_GITWEB){if(auto *audit=findChild<QPushButton*>("taskAuditButton"))audit->click();return;}
    if(action==3&&gui){showEnvironment();return;}
    if(action!=1)return;
    switch(tool.kind()){
      case MIGRATION_TOOL_KIND_FILTER_BRANCH:{
        if(!from||!onto||!fallback->isEnabled())return;
        const auto source=from->currentData().toString(),target=onto->currentData().toString();
        if(source.isEmpty()||target.isEmpty()||source==target)return;
        leavePreview();pages_->setCurrentWidget(historyPage_);
        Request r;auto *q=r.mutable_rebase_plan();q->set_tree_id(tool.tree_id());q->set_source_oid(utf8(source));q->set_target_oid(utf8(target));queue({Kind::RebasePlan,std::move(r)});break;
      }
      case MIGRATION_TOOL_KIND_GUI:
      case MIGRATION_TOOL_KIND_CITOOL: workspaceNav_->click();break;
      case MIGRATION_TOOL_KIND_GITK:
        historyNav_->click();
        if(fileOnly&&fileOnly->isChecked()&&!path.isEmpty()&&detailOid_==detail){
            Request q;auto *v=q.mutable_file_history();v->set_tree_id(tool.tree_id());v->set_oid(utf8(detail));v->set_path_key(path.constData(),size_t(path.size()));queue({Kind::FileHistory,std::move(q)});
        }
        break;
      case MIGRATION_TOOL_KIND_GITWEB: prepareMigrationWeb();break;
      default: break;
    }
}
void MainWindow::prepareMigrationWeb(){
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();const auto gen=generation_;auto *origin=pages_->currentWidget();
    QDialog dialog(this);dialog.setWindowTitle(tr("本地网页预览预检"));auto *l=column(&dialog);
    auto *project=label(tr("项目：%1\n打开时 HEAD：%2").arg(visiblePath(normalizedMaintenancePath(qs(repo_.root()))),qs(repo_.head_oid())));project->setObjectName("migrationWebProject");project->setAccessibleDescription(qs(repo_.root()));project->setToolTip(QStringLiteral("<qt>%1</qt>").arg(visiblePath(qs(repo_.root())).toHtmlEscaped()));l->addWidget(project);
    l->addWidget(label(tr("仅 IPv4 回环地址 127.0.0.1；不启动服务，不监听 LAN，不打开浏览器。")));
    auto *port=new QSpinBox;port->setRange(1,65535);port->setValue(1234);port->setObjectName("migrationWebPort");l->addWidget(port);
    auto *run=button(tr("瞬时端口预检"));run->setObjectName("migrationWebRun");l->addWidget(run);
    connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=origin)return;
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;auto *v=q.mutable_migration_web();v->set_tree_id(tree);v->set_port(port->value());queue({Kind::MigrationWeb,std::move(q)});
}
void MainWindow::showMigrationWeb(const gitdock::v1::MigrationWeb &web){
    QDialog dialog(this);dialog.setWindowTitle(tr("本地网页预览预检结果"));dialog.resize(760,440);auto *l=column(&dialog);
    const auto gen=generation_;const auto tree=web.tree_id();auto current=[&]{return hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==tree&&pages_->currentWidget()==historyPage_;};
    auto *project=label(tr("项目：%1\n打开时 HEAD：%2").arg(visiblePath(normalizedMaintenancePath(qs(repo_.root()))),qs(repo_.head_oid())));project->setObjectName("migrationWebProject");project->setAccessibleDescription(qs(repo_.root()));project->setToolTip(QStringLiteral("<qt>%1</qt>").arg(visiblePath(qs(repo_.root())).toHtmlEscaped()));l->addWidget(project);
    const auto state=web.port_state()==gitdock::v1::MIGRATION_PORT_STATE_AVAILABLE?tr("瞬时可用"):
        web.port_state()==gitdock::v1::MIGRATION_PORT_STATE_OCCUPIED?tr("占用"):tr("未知（权限或其他错误）");
    auto *status=label(tr("127.0.0.1:%1：%2\ninstaweb 命令：%3；可见 HTTP 服务程序候选：%4")
        .arg(web.port()).arg(state,web.instaweb_present()?tr("已检测"):tr("未检测")).arg(web.visible_server_candidates()));
    status->setObjectName("migrationWebStatus");l->addWidget(status);
    l->addWidget(label(tr("检测后立即释放端口。结果不保证随后可用、服务依赖完整、权限或 LAN 暴露安全。没有启动任何网页服务。")));
    l->addWidget(label(tr("重新预检端口（仅回环地址）")));
    auto *port=new QSpinBox;port->setRange(1,65535);port->setValue(int(web.port()));port->setObjectName("migrationWebRecheckPort");port->setAccessibleName(tr("重新选择本机预检端口"));l->addWidget(port);
    auto *retired=label(tr("以上仅为端口 %1 的瞬时观察；不能启动服务。").arg(web.port()));retired->setObjectName("migrationWebObservationScope");l->addWidget(retired);
    auto *again=button(tr("重新核对所选端口"),true);again->setObjectName("migrationWebRecheck");l->addWidget(again);
    // Reverting to the original port does not restore a retired observation:
    // the native bind-and-release snapshot is tied to the old request only.
    auto retire=[&]{status->setText(tr("旧端口 %1 的观察已失效；当前输入尚未重新预检，不判断可用或占用。").arg(web.port()));retired->setText(tr("必须明确重新核对当前输入；不会启动服务。"));again->setEnabled(current()&&port->hasAcceptableInput());};
    connect(port,&QSpinBox::valueChanged,&dialog,[&](int){retire();});
    if(auto *editor=port->findChild<QLineEdit*>())connect(editor,&QLineEdit::textEdited,&dialog,[&](const QString &){retire();});
    unsigned selected=0;connect(again,&QPushButton::clicked,&dialog,[&]{if(!current()||!port->hasAcceptableInput())return;port->interpretText();if(!current()||!port->hasAcceptableInput())return;selected=unsigned(port->value());dialog.accept();});
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()==QDialog::Accepted&&selected>0&&selected<=65535&&current()){
        gitdock::v1::Request q;auto *v=q.mutable_migration_web();v->set_tree_id(tree);v->set_port(selected);queue({Kind::MigrationWeb,std::move(q)});
    }
}
