// GD151–163 actual local preflight and capability observations. No bridge,
// external client, web service or source migration execution here.
#include <QUrl>
#include <QUuid>
#include <QSpinBox>
#include <optional>
namespace {
std::optional<QByteArray> chosenMigrationFile(const QString &path,qsizetype cap){
    if(path.isEmpty()||!QDir::isAbsolutePath(path))return std::nullopt;
    QFileInfo info(path);if(!info.isFile()||info.isSymLink()||info.size()<0||info.size()>cap)return std::nullopt;
    const auto canonical=info.canonicalFilePath();if(canonical.isEmpty())return std::nullopt;
    QFile file(canonical);if(!file.open(QIODevice::ReadOnly))return std::nullopt;
    auto bytes=file.read(cap+1);if(bytes.size()!=info.size()||bytes.size()>cap||QFileInfo(path).canonicalFilePath()!=canonical||QFileInfo(path).size()!=info.size())return std::nullopt;
    return bytes;
}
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
void MainWindow::prepareMigrationBridge(){
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();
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
    const auto canonical=canonicalMaintenanceDirectory(target->text());
    if(!allowedMaintenanceDirectory(canonical,{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())})){setStatus(tr("目标目录不存在、位于仓库或元数据目录中；请另选"));return;}
    QByteArray mapping;
    if(k==3&&!authors->text().isEmpty()){auto bytes=chosenMigrationFile(authors->text(),64*1024);if(!bytes){setStatus(tr("作者映射不可安全读取"));return;}mapping=*bytes;}
    migrationBridgeTarget_=canonical;leavePreview();pages_->setCurrentWidget(historyPage_);
    Request q;auto *v=q.mutable_migration_bridge();v->set_tree_id(tree);v->set_kind(static_cast<MigrationBridgeKind>(k+1));v->set_mode(mode->currentData().toUInt());v->set_source(category);v->set_authors(mapping.constData(),size_t(mapping.size()));queue({Kind::MigrationBridge,std::move(q)});
}
void MainWindow::showMigrationBridge(const gitdock::v1::MigrationBridge &bridge){
    QDialog dialog(this);dialog.setWindowTitle(tr("迁移桥接预检结果"));dialog.resize(850,470);auto *l=column(&dialog);
    const auto name=bridgeNames.value(int(bridge.kind())-1);l->addWidget(label(name,"section"));
    const bool targetSafe=allowedMaintenanceDirectory(canonicalMaintenanceDirectory(migrationBridgeTarget_),{qs(repo_.root()),qs(repo_.git_dir()),qs(repo_.common_dir())});
    const bool empty=targetSafe&&emptyMigrationDirectory(migrationBridgeTarget_);
    auto *status=label(tr("Git 桥接命令：%1；%2 CLI：%3\n目标：%4\n%5")
        .arg(bridge.command_present()?tr("已检测到"):tr("未检测到"),qs(bridge.dependency()),bridge.dependency_present()?tr("检测到文件"):tr("未检测到文件"),visiblePath(migrationBridgeTarget_),
            empty?tr("观察时为空；不保证未来可写"):tr("目标非空/不可用；禁止覆盖")));
    status->setObjectName("migrationBridgeStatus");l->addWidget(status);
    QString mapping;
    switch(bridge.kind()){
    case gitdock::v1::MIGRATION_BRIDGE_KIND_SVN:mapping=bridge.mode()==1?tr("计划映射：trunk → main；branches/tags 待核查"):tr("计划映射：仅 trunk；未核查远端布局");break;
    case gitdock::v1::MIGRATION_BRIDGE_KIND_P4:mapping=bridge.mode()==1?tr("计划读取当前快照；未访问 depot"):tr("计划读取全部修订；未访问 depot");break;
    case gitdock::v1::MIGRATION_BRIDGE_KIND_ARCH:mapping=tr("档案标识已在本机输入校验；未读取归档或运行脚本");break;
    default:{
        QStringList problems;for(auto i:bridge.duplicate_lines())problems<<QString::number(i);
        QStringList malformed;for(auto i:bridge.malformed_lines())malformed<<QString::number(i);
        mapping=tr("cvsps：%1；作者映射：%2 行；重复行：%3；格式异常行：%4。未读取真实模块版本。")
        .arg(bridge.cvsps_present()?tr("检测到文件"):tr("未检测到文件")).arg(bridge.author_rows()).arg(problems.join(", "),malformed.join(", "));break;}
    }
    auto *map=label(mapping);map->setObjectName("migrationBridgeMapping");l->addWidget(map);
    l->addWidget(label(tr("真实远程来源可访问性、有效依赖组合、实际写权限及版本映射均未验证；没有导入或可执行计划。")));
    auto *again=button(tr("重新检查输入"));l->addWidget(again);connect(again,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&repo_.tree_id()==bridge.tree_id())prepareMigrationBridge();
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
void MainWindow::prepareMigrationQuilt(){
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();
    QDialog dialog(this);dialog.setWindowTitle(tr("Quilt 补丁队列预检"));auto *l=column(&dialog);
    auto *base=new QLineEdit(detailOid_.isEmpty()?qs(repo_.head_oid()):detailOid_);base->setObjectName("migrationQuiltBase");l->addWidget(label(tr("基准完整提交")));l->addWidget(base);
    auto *dir=new QLineEdit;dir->setObjectName("migrationQuiltDir");l->addWidget(label(tr("明确选择补丁目录")));l->addWidget(dir);
    auto *browse=button(tr("选择目录…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&dialog,[&]{auto s=QFileDialog::getExistingDirectory(&dialog,tr("选择可信 Quilt 补丁目录"));if(!s.isEmpty())dir->setText(s);});
    auto *series=new QLineEdit("series");series->setObjectName("migrationQuiltSeries");l->addWidget(label(tr("相对顺序文件")));l->addWidget(series);
    auto *skip=new QCheckBox(tr("跳过真正的空补丁"));skip->setObjectName("migrationQuiltSkip");l->addWidget(skip);
    l->addWidget(label(tr("仅有限安全相对路径与 -p1 顺序；实际 Git 在独立暂存索引逐项预检，不运行 quiltimport 脚本或创建提交。")));
    auto *run=button(tr("预检补丁队列"));run->setObjectName("migrationQuiltRun");l->addWidget(run);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree)return;
    const auto selected=canonicalMaintenanceDirectory(dir->text());const int len=repo_.object_format()=="sha256"?64:40;
    if(selected.isEmpty()||!safeQuiltName(series->text())||!fullStorageOid(base->text(),len)){setStatus(tr("基准提交、补丁目录或 series 文件名无效"));return;}
    auto readInside=[&](const QString &name,qsizetype limit)->std::optional<QByteArray>{
        if(!safeQuiltName(name))return std::nullopt;const auto path=QDir(selected).filePath(name);
        const auto canonical=QFileInfo(path).canonicalFilePath();if(!withinMaintenancePath(canonical,selected)||canonical==selected)return std::nullopt;
        return chosenMigrationFile(path,limit);
    };
    auto order=readInside(series->text(),16*1024);if(!order){setStatus(tr("无法安全读取顺序文件（路径越界或不可读）"));return;}
    gitdock::v1::Request q;auto *v=q.mutable_migration_quilt();v->set_tree_id(tree);v->set_base_oid(utf8(base->text()));v->set_skip_empty(skip->isChecked());v->set_series(order->constData(),size_t(order->size()));
    QSet<QString> seen;qsizetype bytes=0;int line=0;
    for(const auto &raw:QString::fromUtf8(*order).split('\n')){
        ++line;const auto entry=raw.trimmed();if(entry.isEmpty()||entry.startsWith('#'))continue;
        const auto fields=entry.split(QRegularExpression("\\s+"),Qt::SkipEmptyParts);
        if(fields.isEmpty()||fields.size()>2||(fields.size()==2&&fields[1]!="-p1")||!safeQuiltName(fields[0])||seen.contains(fields[0])||seen.size()>=32){setStatus(tr("series 第 %1 行路径、选项或重复项不安全；停止队列").arg(line));return;}
        auto patch=readInside(fields[0],128*1024);if(!patch||(bytes+=patch->size())>512*1024){setStatus(tr("series 第 %1 行缺失、越界或超限；停止队列").arg(line));return;}
        seen.insert(fields[0]);auto *item=v->add_patches();item->set_name(utf8(fields[0]));item->set_data(patch->constData(),size_t(patch->size()));
    }
    if(seen.isEmpty()){setStatus(tr("补丁顺序为空"));return;}
    leavePreview();pages_->setCurrentWidget(historyPage_);queue({Kind::MigrationQuilt,std::move(q)});
}
void MainWindow::showMigrationQuilt(const gitdock::v1::MigrationQuilt &quilt){
    QDialog dialog(this);dialog.setWindowTitle(tr("Quilt 补丁队列预检结果"));dialog.resize(860,480);auto *l=column(&dialog);
    auto *status=label(quilt.complete()?tr("独立暂存索引逐项预检完成；未创建提交。"):tr("第 %1 行未通过，后续补丁未执行。").arg(quilt.failed_line()));status->setObjectName("migrationQuiltStatus");l->addWidget(status);
    auto *rows=new QTableWidget(quilt.rows_size(),4);rows->setObjectName("migrationQuiltRows");l->addWidget(rows);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setHorizontalHeaderLabels({tr("顺序文件行"),tr("补丁 / 主题"),tr("作者"),tr("状态")});rows->horizontalHeader()->setStretchLastSection(true);
    for(int i=0;i<quilt.rows_size();++i){const auto &row=quilt.rows(i);const QStringList cols={QString::number(row.line()),qs(row.name())+" / "+(row.subject_present()?qs(row.subject()):tr("未提供主题")),row.author_present()?tr("存在（未展示身份）"):tr("缺失"),row.skipped()?tr("跳过空项"):row.checked()?tr("私有预检通过"):tr("未通过/未执行")};
        for(int j=0;j<cols.size();++j)rows->setItem(i,j,new QTableWidgetItem(cols[j]));}
    if(quilt.complete())l->addWidget(label(tr("私有树读回：%1").arg(qs(quilt.private_tree_oid()))));
    auto *again=button(tr("重新选择队列"));l->addWidget(again);connect(again,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&repo_.tree_id()==quilt.tree_id())prepareMigrationQuilt();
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
    QStringList names={tr("GD157 CVS 服务端"),tr("GD158 filter-branch"),tr("GD159 git-gui"),tr("GD160 gitk"),tr("GD161 citool"),tr("GD163 gitweb")};
    bool ok=false;auto name=QInputDialog::getItem(this,tr("外部工具能力检测"),tr("选择工具（不启动）"),names,0,false,&ok);
    if(!ok||!hasRepo_||active_)return;
    int index=names.indexOf(name);if(index<0)return;
    leavePreview();pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request q;auto *v=q.mutable_migration_tool();v->set_tree_id(repo_.tree_id());v->set_kind(static_cast<gitdock::v1::MigrationToolKind>(index+1));queue({Kind::MigrationTool,std::move(q)});
}
void MainWindow::showMigrationTool(const gitdock::v1::MigrationTool &tool){
    QDialog dialog(this);dialog.setWindowTitle(tr("外部工具能力检测"));dialog.resize(680,400);auto *l=column(&dialog);
    auto *status=label(tr("Git 版本：%1\n命令：%2\n命令列表：%3；PATH 文件：%4。")
        .arg(qs(tool.git_version()),qs(tool.command()),tool.command_present()?tr("存在"):tr("未检测"),tool.path_executable_visible()?tr("存在"):tr("未检测")));
    status->setObjectName("migrationToolStatus");l->addWidget(status);
    l->addWidget(label(tr("仅检测本机命令和文件可见性，不验证依赖完整性、启动成功、历史、外部仓库或网络访问。内置工具仅提供相关工作区视图，不替代迁移或历史改写。")));
    auto *fallback=button(tr("打开相关内置视图"));fallback->setObjectName("migrationToolFallback");l->addWidget(fallback);
    connect(fallback,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tool.tree_id())return;
    switch(tool.kind()){
      case gitdock::v1::MIGRATION_TOOL_KIND_CVS_SERVER: prepareMigrationBridge();break;
      case gitdock::v1::MIGRATION_TOOL_KIND_FILTER_BRANCH: compareBranches();break;
      case gitdock::v1::MIGRATION_TOOL_KIND_GUI:
      case gitdock::v1::MIGRATION_TOOL_KIND_CITOOL: workspaceNav_->click();break;
      case gitdock::v1::MIGRATION_TOOL_KIND_GITK: historyNav_->click();break;
      case gitdock::v1::MIGRATION_TOOL_KIND_GITWEB: prepareMigrationWeb();break;
      default: break;
    }
}
void MainWindow::prepareMigrationWeb(){
    if(!hasRepo_||active_)return;const auto tree=repo_.tree_id();
    QDialog dialog(this);dialog.setWindowTitle(tr("本地网页预览预检"));auto *l=column(&dialog);
    l->addWidget(label(tr("仅 IPv4 回环地址 127.0.0.1；不启动服务，不监听 LAN，不打开浏览器。")));
    auto *port=new QSpinBox;port->setRange(1,65535);port->setValue(1234);port->setObjectName("migrationWebPort");l->addWidget(port);
    auto *run=button(tr("瞬时端口预检"));run->setObjectName("migrationWebRun");l->addWidget(run);
    connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *cancel=button(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=tree)return;
    leavePreview();pages_->setCurrentWidget(historyPage_);gitdock::v1::Request q;auto *v=q.mutable_migration_web();v->set_tree_id(tree);v->set_port(port->value());queue({Kind::MigrationWeb,std::move(q)});
}
void MainWindow::showMigrationWeb(const gitdock::v1::MigrationWeb &web){
    QDialog dialog(this);dialog.setWindowTitle(tr("本地网页预览预检结果"));auto *l=column(&dialog);
    const auto state=web.port_state()==gitdock::v1::MIGRATION_PORT_STATE_AVAILABLE?tr("瞬时可用"):
        web.port_state()==gitdock::v1::MIGRATION_PORT_STATE_OCCUPIED?tr("占用"):tr("未知（权限或其他错误）");
    auto *status=label(tr("127.0.0.1:%1：%2\ninstaweb 命令：%3；可见 HTTP 服务程序候选：%4")
        .arg(web.port()).arg(state,web.instaweb_present()?tr("已检测"):tr("未检测")).arg(web.visible_server_candidates()));
    status->setObjectName("migrationWebStatus");l->addWidget(status);
    l->addWidget(label(tr("检测后立即释放端口。结果不保证随后可用、服务依赖完整、权限或 LAN 暴露安全。没有启动任何网页服务。")));
    auto *again=button(tr("重新选择端口"));l->addWidget(again);connect(again,&QPushButton::clicked,&dialog,&QDialog::accept);
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&repo_.tree_id()==web.tree_id())prepareMigrationWeb();
}
