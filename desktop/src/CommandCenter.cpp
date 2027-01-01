#include "MainWindow.h"
#include <QApplication>
#include <QCheckBox>
#include <QClipboard>
#include <QComboBox>
#include <QDialog>
#include <QHeaderView>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QPointer>
#include <QRegularExpression>
#include <QSet>
#include <QPlainTextEdit>
#include <QFileInfo>
#include <QPushButton>
#include <QStackedWidget>
#include <QSignalBlocker>
#include <QTableWidget>
#include <QTimer>
#include <QVBoxLayout>

namespace {
bool commandAliasLiteral(const QString &literal){
    if(QStringList{"status","status -s","status --short","log","log --oneline","branch --list","show --stat","diff --stat"}.contains(literal))return true;
    const auto m=QRegularExpression(QRegularExpression::anchoredPattern(QStringLiteral("log -([1-9][0-9]{0,2})(?: --oneline)?"))).match(literal);
    return m.hasMatch()&&m.captured(1).toInt()<=100;
}
bool commandAliasName(const QString &name){
    return QRegularExpression(QRegularExpression::anchoredPattern(QStringLiteral("[A-Za-z0-9_-]{1,64}"))).match(name).hasMatch();
}
bool commandAliasReceiptValid(const gitdock::v1::AliasConfigOverview &v){
    if(!v.direct_source_observed()||v.aliases_size()>100)return false;
    QSet<QString> names;
    for(const auto &r:v.aliases()){
        const auto name=QString::fromStdString(r.display_name()),literal=QString::fromStdString(r.safe_literal_preview());
        const bool hidden=name==QStringLiteral("[名称已隐藏]");
        if((!hidden&&(!commandAliasName(name)||names.contains(name)))||!r.definitions()||r.empty_count()>r.definitions()||
           r.shell_like_count()>r.definitions()-r.empty_count()||(r.shell_like_count()&&!r.external_possible())||
           (!literal.isEmpty()&&(!commandAliasLiteral(literal)||hidden||r.definitions()!=1||r.empty_count()||r.external_possible()||r.cycle_possible())))return false;
        if(!hidden)names.insert(name);
    }
    return true;
}
bool commandAliasPreviewEligible(const gitdock::v1::AliasConfigRow &r,const gitdock::v1::AliasConfigOverview &v){
    return v.include_count()==0&&r.definitions()==1&&!r.empty_count()&&!r.shell_like_count()&&!r.external_possible()&&!r.cycle_possible()&&!r.expansion_unknown()&&
        commandAliasName(QString::fromStdString(r.display_name()))&&commandAliasLiteral(QString::fromStdString(r.safe_literal_preview()));
}
}
bool MainWindow::commandAliasViewOwns(const Job &job) const{
    if(job.kind!=Kind::CommandCenterAlias||!job.commandAliasScope||!job.request.has_alias_config()||!hasRepo_||!handshaken_||!core_.ready()||pending_||pages_->currentWidget()!=historyPage_)return false;
    const auto &scope=*job.commandAliasScope;
    return scope.navigation==commandAliasNavigation_&&scope.repository==repo_.repo_id()&&scope.tree==repo_.tree_id()&&scope.head==repo_.head_oid()&&scope.root==repo_.root()&&
        scope.tree==job.request.alias_config().tree_id()&&scope.selectedHistory==detailOid_&&scope.stagedSnapshot==stagedList_.snapshot_id();
}
bool MainWindow::commandAliasStatusOwns(const Job &job) const{
    return job.commandAliasScope&&job.commandAliasScope->statusEpoch==commandAliasStatusEpoch_&&
        (status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…"));
}
bool MainWindow::commandAliasCancelAckMayUpdateStatus(const gitdock::v1::Response &r) const{
    return active_&&active_->kind==Kind::CommandCenterAlias&&active_->commandAliasScope&&cancelSent_&&!pending_&&r.has_cancel()&&r.cancel().accepted()&&
        r.request_id()==id_&&r.request_id()==active_->commandAliasScope->cancelId&&r.generation()==generation_&&r.generation()==active_->commandAliasScope->cancelGeneration&&
        r.generation()==active_->request.generation()+1&&r.cancel().target_request_id()==active_->request.request_id()&&commandAliasViewOwns(*active_)&&commandAliasStatusOwns(*active_);
}
void MainWindow::completeCommandAlias(const Job &job,const gitdock::v1::Response &r,bool current){
    const bool bound=r.request_id()==job.request.request_id()&&r.generation()==job.request.generation();
    const bool valid=r.has_alias_config()&&r.alias_config().tree_id()==job.request.alias_config().tree_id()&&commandAliasReceiptValid(r.alias_config());
    if(!bound||!current||!commandAliasViewOwns(job)||!commandAliasStatusOwns(job)){
        if(!active_&&!pending_&&commandAliasStatusOwns(job))setStatus(bound&&(valid||r.has_failure())?tr("原命令中心别名观察已退出；未应用旧查询。"):tr("原命令中心别名响应未核验；未添加预览。"));
        return;
    }
    if(!valid){setStatus(tr("本仓库直接别名未核验；未添加字面预览。"));return;}
    setStatus(tr("本仓库直接别名已观察；未保存或执行别名。"));
    showCommandCenter(false,job.commandAliasScope->search,r.alias_config());
}

QVector<MainWindow::CommandCenterEntry> MainWindow::commandCenterEntries() const {
    return {
        {"log",tr("提交历史"),"GD-001 GD-060 history 历史 查看提交",tr("查看本地对象和提交历史，不切换分支。"),historyNav_},
        {"log",tr("搜索提交说明"),"search message 搜索 查找",tr("按提交说明检索现有历史范围。"),messageSearch_},
        {"log",tr("高级参数编辑（固定只读日志）"),"GD-234 FLOW-12 log 参数 高级",tr("打开已有逐行参数表，保持路径空格；只运行受限日志语法，未知参数不执行。"),findChild<QPushButton*>("advancedLogButton")},
        {"git",tr("仓库终端与输出（受控查询）"),"GD-235 FLOW-12 terminal 终端 会话 输出",tr("查看实际受控 Git 查询会话及退出码；不开放交互式 Shell。"),findChild<QPushButton*>("terminalOutputButton"),true},
        {"status",tr("工作区"),"GD-002 GD-021 status index 暂存 状态",tr("打开暂存与工作区，实时文件读取仍需单独请求。"),workspaceNav_},
        {"diff",tr("刷新文件状态"),"GD-025 GD-219 diff 文件 差异",tr("在文件清单中重新核对索引；不会暂存内容。"),inventoryRefresh_},
        {"ls-tree",tr("提交文件树"),"GD-009 tree 对象 文件",tr("从已选提交读取固定树对象；不读取当前工作树。"),commitTree_},
        {"bisect",tr("二分定位（只读）"),"GD-008 GD-064 bisect 排查 查错",tr("选择已知正常与异常提交，计算候选；不启动 Git 写入序列。"),bisectDraft_},
        {"branch",tr("比较本地分支"),"GD-035 branch 分支 分歧",tr("比较本地分支与共同历史，不更新引用。"),branchCompare_},
        {"merge",tr("合并预览"),"GD-004 merge 合并",tr("生成只读预览，不合并到工作树。"),topMerge_},
        {"tag",tr("本地标签"),"GD-039 tag 标签",tr("查询已经存在的本地标签。"),tagList_},
        {"reflog",tr("引用日志"),"GD-007 reflog 引用 日志",tr("查看本地 HEAD 引用日志。"),reflog_},
        {"stash",tr("贮藏记录"),"GD-030 stash 贮藏",tr("只查看现有贮藏，不应用或删除。"),stashList_},
        {"worktree",tr("关联工作树"),"worktree 工作树",tr("查看本地关联工作树记录。"),worktreeList_},
        {"submodule",tr("子模块记录"),"submodule 子模块",tr("查看固定 HEAD 的子模块记录，不下载。"),submoduleList_},
        {"config",tr("仓库配置与身份"),"GD-014 GD-015 config 配置 身份",tr("仅查询直接配置的脱敏元数据，不展开 include。"),localConfig_},
        {"config",tr("本地配置、身份与别名编辑草稿"),"GD-014 GD-015 GD-016 config alias identity 编辑 草稿",tr("只读核对指定本地配置的拟议变更，不写入。"),configDraft_},
        {"config",tr("本地别名"),"GD-016 alias 别名",tr("仅统计别名元数据，不执行或展开命令。"),aliasConfig_},
        {"remote",tr("本地远端"),"GD-047 remote 远端",tr("查看直接配置的脱敏元数据，不访问网络。"),remoteConfig_},
        {"scalar",tr("大型仓库维护诊断"),"GD-019 scalar maintenance 大型仓库",tr("只检查直接本地维护配置，不注册、不执行维护。"),maintenanceConfig_},
        {"for-each-repo",tr("批量检查仓库"),"GD-020 batch 批量 仓库检查",tr("逐项选择已知仓库，仅检查分支与暂存状态。"),batchCheck_},
        {"version",tr("版本与环境"),"GD-018 version 环境 版本",tr("独立检测明确选择的 Git 可执行文件，展示实际内建命令与构建信息。"),environment_},
        {"restore",tr("恢复文件"),"GD-026 restore 恢复 撤销",tr("恢复可能覆盖索引或工作树。尚未开放写入执行。"),nullptr},
        {"reset",tr("重置风险预览"),"GD-043 reset restore 重置",tr("仅检查重置风险；不会移动 HEAD 或覆盖文件。"),resetRisk_},
        {"history",tr("编辑提交历史 · 拆分预览"),"GD-044 history split 拆分",tr("重新读取固定提交的真实路径并划分两组草稿；不运行实验性 history 命令。"),historyEditPreview_},
        {"replay",tr("重放提交计划（只读）"),"GD-045 replay 重放",tr("核对固定新基点和准确提交范围、阻断非线性结构，不生成对象或更新引用。"),replayPlan_},
        {"switch",tr("切换风险预览"),"GD-037 switch restore checkout 切换",tr("仅检查切换风险；不会切换工作树。"),switchRisk_},
        {"commit",tr("提交前复核"),"GD-023 commit 提交",tr("只读检查已暂存内容；不创建提交。"),commitReview_},
        {"push",tr("推送前只读复核"),"GD-003 GD-050 push 推送 发布",tr("仅核对本地远端快照与分歧；不会推送。"),pushReview_},
        {"fetch",tr("抓取前只读复核"),"GD-048 fetch 抓取",tr("仅检查本地远端及映射；不会联网或更新引用。"),fetchReview_},
        {"pull",tr("拉取前只读复核"),"GD-049 pull 拉取 整合",tr("依据本地快照比较分叉；不执行合并、变基。"),pullReview_},
        {"init",tr("初始化仓库预检"),"GD-012 init 初始化",tr("经确认扫描所选目录；不创建仓库。"),findChild<QPushButton*>("initRepository")},
        {"whatchanged",tr("历史文件变化"),"GD-070 history 删除",tr("按固定提交和路径查询非合并历史。"),historicalChanges_},
        {"log",tr("目录最后变更"),"GD-071 目录 最后变更",tr("查询固定目录中每个路径的最后变更。"),lastModified_},
        {"check-ref-format",tr("引用名称检查"),"GD-082 分支 标签 引用",tr("检查命名与已知冲突，不创建引用。"),findChild<QPushButton*>("refNameCheckButton")},
        {"hash-object",tr("固定文件对象标识"),"GD-096 hash 对象 标识",tr("计算固定普通 blob 的标识，不读取实时工作树。"),findChild<QPushButton*>("fileHashButton")},
        {"count-objects",tr("对象空间诊断"),"GD-125 GD-132 verify-pack 维护 校验 包",tr("读取有界对象空间和私有副本中的包校验结果。"),maintenanceSpace_},
        {"rev-parse",tr("仓库结构"),"GD-013 仓库 结构 路径",tr("查询当前已验证仓库的真实目录和引用存储。"),repoOverview_},
        {"cat-file",tr("对象检查器"),"GD-095 对象 检查",tr("读取私有对象视图中的完整对象标识、类型和大小。"),findChild<QPushButton*>("objectQueryPageNav")},
        {"ls-files",tr("索引文件"),"GD-097 index 索引",tr("检查隔离的索引快照及冲突阶段，不修改索引。"),findChild<QPushButton*>("indexInspectButton")},
        {"refs",tr("引用存储检查"),"GD-110 refs 引用 校验",tr("在私有快照上运行有界引用存储检查。"),findChild<QPushButton*>("refStorageButton")},
        {"for-each-ref",tr("遍历引用"),"GD-111 引用 遍历",tr("读取经验证的本地引用清单。"),findChild<QPushButton*>("refEnumerateButton")},
        {"show-ref",tr("查找本地引用"),"GD-112 引用 查找",tr("读取经验证的完整或后缀匹配。"),findChild<QPushButton*>("refLookupButton")},
        {"fsck",tr("仓库完整性"),"GD-124 对象 完整性",tr("有界私有对象及根快照检查；不声称完整仓库健康证明。"),maintenanceIntegrity_},
        {"git",tr("任务与操作日志"),"GD-231 GD-233 任务 占用",tr("查看真实只读任务、按需检查写入锁；默认不持久化。"),findChild<QPushButton*>("taskAuditButton"),true},
        {"git",tr("本地备份核验"),"GD-210 GD-213 备份 恢复",tr("核验明确选择的备份并预检目标，不执行恢复。"),findChild<QPushButton*>("backupInspectButton"),true},
        {"web--browse",tr("浏览器选择与帮助"),"GD-168 browser 浏览器 选择",tr("返回当前浏览器帮助主题；仅阅读内置资料或复制官方文档链接。不启动浏览器或配置字符串。"),nullptr},
        {"credential",tr("身份与连接安全诊断"),"GD-164 GD-165 GD-166 GD-167 credential hook 凭据 钩子",tr("仅观测直接配置、受选标准钩子和已知本机能力，不执行助手。"),connectionSecurity_},
        {"gitrevisions",tr("修订范围指南"),"revision restore 版本 范围",tr("Git 修订名可能歧义；图形入口使用已验证的完整对象 ID。"),nullptr,true},
    };
}
void MainWindow::showCommandCenter(bool helpMode,const QString &initialTopic,const std::optional<gitdock::v1::AliasConfigOverview> &aliases) {
    using Entry=CommandCenterEntry;
    auto entries=commandCenterEntries();int eligibleAliases=0;
    if(aliases&&commandAliasReceiptValid(*aliases)&&aliases->tree_id()==repo_.tree_id()){
        for(const auto &r:aliases->aliases())if(commandAliasPreviewEligible(r,*aliases)){
            const auto name=QString::fromStdString(r.display_name()),literal=QString::fromStdString(r.safe_literal_preview());
            entries.append(Entry{name,tr("直接本地别名：%1").arg(name),QStringLiteral("GD-016 alias ")+name,
                tr("查询时观察到的唯一直接字面值；未读取全局配置，不解析有效展开，不保存或执行。"),nullptr,false,true,literal});
            ++eligibleAliases;
        }
    }
    const QPointer<QWidget> source=pages_->currentWidget(), focus=QApplication::focusWidget();
    const auto generation=generation_; const auto tree=repo_.tree_id(); const auto oid=detailOid_;
    const auto snapshot=stagedList_.snapshot_id();const auto aliasNavigation=commandAliasNavigation_;
    const auto aliasRepo=repo_.repo_id(),aliasHead=repo_.head_oid(),aliasRoot=repo_.root();
    auto sameSource=[&]{return source && source==pages_->currentWidget() && generation==generation_ && tree==repo_.tree_id() && oid==detailOid_ && snapshot==stagedList_.snapshot_id();};
    const auto sameAliasSource=[&]{return sameSource()&&source==historyPage_&&hasRepo_&&handshaken_&&core_.ready()&&!active_&&!pending_&&
        aliasNavigation==commandAliasNavigation_&&aliasRepo==repo_.repo_id()&&aliasHead==repo_.head_oid()&&aliasRoot==repo_.root();};
    auto availability=[&](const Entry &e)->QString{
        if(e.aliasPreview)return sameAliasSource()?tr("仅字面预览 / 不执行"):tr("来源已变化，请重新读取");
        if(!e.target)return tr("未开放执行");
        if(!sameSource())return tr("来源已变化，请重新打开");
        if(e.target!=environment_ && active_)return tr("查询进行中");
        if(!e.target->isVisible())return tr("请先进入对应业务页面");
        if(!e.target->isEnabled())return tr("需要有效的仓库、选择或能力");
        return {};
    };
    QDialog dialog(this);dialog.setWindowTitle(helpMode?tr("Git 帮助"):tr("命令中心"));dialog.resize(1220,650);
    auto *layout=new QVBoxLayout(&dialog);
    auto *title=new QLabel(helpMode?tr("Git 帮助 · git help"):tr("命令中心 · 安全业务入口"));layout->addWidget(title);
    auto *context=new QLabel(tr("来源：%1 · %2").arg(source==historyPage_?tr("提交历史"):source==workspacePage_?tr("工作区"):source==worktreePage_?tr("文件清单"):source==previewPage_?tr("差异预览"):source==objectQueryPage_?tr("对象检查器"):source==historyComparisonPage_?historyComparisonPage_->accessibleName():tr("最近仓库"),hasRepo_?repoName_->text():tr("未打开仓库")));
    context->setTextFormat(Qt::PlainText);layout->addWidget(context);
    auto *columns=new QHBoxLayout;layout->addLayout(columns,1);
    auto *filters=new QVBoxLayout;columns->addLayout(filters,2);
    filters->addWidget(new QLabel(tr("关键词 / 中文意图 / GD 编号")));
    auto *search=new QLineEdit;search->setObjectName("commandSearch");search->setClearButtonEnabled(true);filters->addWidget(search);
    auto *scope=new QComboBox;scope->addItem(tr("内置简要帮助（非版本专属）"));scope->setAccessibleName(tr("文档范围"));filters->addWidget(scope);
    auto *guides=new QCheckBox(tr("包含指南"));guides->setChecked(true);filters->addWidget(guides);
    auto *installed=new QCheckBox(tr("仅显示已安装手册"));installed->setObjectName("installedHelpOnly");filters->addWidget(installed);
    auto *sourceInfo=new QLabel(handshaken_?tr("Git 已握手：%1。手册安装状态未知，未调用本机查看器。").arg(gitVersion_->text()):tr("尚未检测 Git；提供内置简要帮助。"));
    sourceInfo->setTextFormat(Qt::PlainText);sourceInfo->setWordWrap(true);filters->addWidget(sourceInfo);
    auto *aliasRead=new QPushButton(tr("读取本仓库已保存的直接别名"));aliasRead->setObjectName("commandAliasRead");aliasRead->setVisible(!helpMode);filters->addWidget(aliasRead);
    auto *aliasObservation=new QLabel(aliases?tr("本次直接观察 %1 项；普通受限字面预览 %2 项。配置变化后请重新读取，未验证有效展开。").arg(aliases->aliases_size()).arg(eligibleAliases):tr("尚未读取本仓库直接别名。"));aliasObservation->setObjectName("commandAliasObservation");aliasObservation->setTextFormat(Qt::PlainText);aliasObservation->setWordWrap(true);aliasObservation->setVisible(!helpMode);filters->addWidget(aliasObservation);filters->addStretch();
    auto *results=new QVBoxLayout;columns->addLayout(results,4);results->addWidget(new QLabel(tr("已识别业务入口")));
    auto *table=new QTableWidget(0,3);table->setObjectName("commandResults");table->setHorizontalHeaderLabels({tr("主题"),tr("操作"),tr("能力")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);results->addWidget(table,1);
    auto *selectedPane=new QVBoxLayout;columns->addLayout(selectedPane,3);auto *selectedTitle=new QLabel(tr("选择业务入口"));selectedTitle->setObjectName("commandSelectedTitle");selectedTitle->setTextFormat(Qt::PlainText);selectedTitle->setWordWrap(true);selectedPane->addWidget(selectedTitle);
    auto *detail=new QLabel;detail->setTextFormat(Qt::PlainText);detail->setWordWrap(true);selectedPane->addWidget(detail);
    auto *preview=new QLabel;preview->setObjectName("commandAliasLiteralPreview");preview->setTextFormat(Qt::PlainText);preview->setWordWrap(true);selectedPane->addWidget(preview);
    auto *nativeStatus=new QLabel(tr("本机简明用法尚未核对；完整手册与查看器仍未知。"));nativeStatus->setObjectName("nativeHelpStatus");nativeStatus->setTextFormat(Qt::PlainText);nativeStatus->setWordWrap(true);selectedPane->addWidget(nativeStatus);
    auto *nativeUsage=new QPlainTextEdit;nativeUsage->setObjectName("nativeHelpUsage");nativeUsage->setReadOnly(true);nativeUsage->setMinimumHeight(180);nativeUsage->hide();selectedPane->addWidget(nativeUsage,1);selectedPane->addStretch();
    auto *buttons=new QHBoxLayout;layout->addLayout(buttons);
    auto *help=new QPushButton(tr("打开帮助"));auto *nativeHelp=new QPushButton(tr("读取本机简明用法"));nativeHelp->setObjectName("nativeHelpRead");nativeHelp->setToolTip(tr("只读取固定已安装 Git 内建主题的 -h 用法，不使用手册查看器、别名或外部命令。"));auto *params=new QPushButton(tr("结构化入口 / 参数"));auto *go=new QPushButton(tr("打开业务入口"));auto *close=new QPushButton(tr("返回来源"));
    help->setObjectName("commandHelp");params->setObjectName("commandStructuredParameters");go->setObjectName("commandOpenBusiness");close->setObjectName("commandReturn");
    for(auto *b:{help,nativeHelp,params,go,close}){b->setAutoDefault(false);buttons->addWidget(b);}
    const QStringList nativeTopics={"restore","status","log","diff","switch"};
    CoreClient *probe=nullptr;quint64 epoch=0;QTimer nativeDeadline;nativeDeadline.setSingleShot(true);
    auto retireNative=[&]{nativeDeadline.stop();if(probe){auto *old=probe;probe=nullptr;old->disconnect(&dialog);old->closeSession();old->deleteLater();}};
    auto invalidateNative=[&]{++epoch;retireNative();nativeUsage->clear();nativeUsage->hide();nativeStatus->setAccessibleDescription({});nativeStatus->setText(tr("当前选择尚未核对本机简明用法；完整手册与查看器仍未知。"));};
    QVector<int> shown;
    auto selected=[&]()->int{const auto row=table->currentRow();return row>=0&&row<shown.size()?shown[row]:-1;};
    auto refresh=[&]{
        if(aliases&&!sameAliasSource()){dialog.reject();return;}
        aliasRead->setEnabled(!helpMode&&sameAliasSource()&&search->text().size()<=128);
        const auto i=selected();const bool literal=i>=0&&entries[i].aliasPreview;
        help->setEnabled(i>=0&&!literal);params->setEnabled(i>=0&&!literal);
        if(probe&&!sameSource())invalidateNative();
        nativeHelp->setEnabled(i>=0&&!literal&&sameSource()&&handshaken_&&!observedGitPath_.isEmpty()&&nativeTopics.contains(entries[i].topic)&&!probe);
        go->setEnabled(i>=0&&availability(entries[i]).isEmpty());
        if(i<0){selectedTitle->setText(tr("未选中业务入口"));detail->setText(installed->isChecked()?tr("未验证本机手册安装状态；清除此筛选可阅读内置资料。"):tr("无匹配项。未知命令或自由参数不享受只读保证；不会执行或转终端。"));preview->clear();return;}
        const auto &e=entries[i];selectedTitle->setText(e.title);detail->setText(e.summary);preview->setText(e.aliasPreview?tr("查得直接字面值：alias.%1 = %2\n仅预览；不执行，不是有效展开或保存结果。").arg(e.topic,e.aliasLiteral):tr("帮助主题：%1 · 内置资料；原命令名：%2").arg(e.topic,e.guide?e.topic:"git "+e.topic));
        for(int r=0;r<shown.size();++r){const auto reason=availability(entries[shown[r]]);const auto value=reason.isEmpty()?tr("可打开"):reason;if(table->item(r,2)->text()!=value)table->item(r,2)->setText(value);}
    };
    auto rebuild=[&]{
        invalidateNative();
        const QSignalBlocker block(table);shown.clear();table->setRowCount(0);
        auto query=search->text().trimmed().toLower();if(query.startsWith("git "))query=query.mid(4).trimmed();
        for(int i=0;i<entries.size();++i){const auto &e=entries[i];if(installed->isChecked()||(!guides->isChecked()&&e.guide)||!QString(e.topic+" "+e.title+" "+e.keywords).contains(query,Qt::CaseInsensitive))continue;
            int row=table->rowCount();table->insertRow(row);shown.append(i);table->setItem(row,0,new QTableWidgetItem(e.aliasPreview?"alias."+e.topic:e.guide?e.topic:"git "+e.topic));table->setItem(row,1,new QTableWidgetItem(e.title));table->setItem(row,2,new QTableWidgetItem);
        }
        if(!shown.isEmpty())table->selectRow(0);refresh();
    };
    connect(search,&QLineEdit::textChanged,&dialog,rebuild);connect(guides,&QCheckBox::toggled,&dialog,rebuild);connect(installed,&QCheckBox::toggled,&dialog,rebuild);connect(table,&QTableWidget::itemSelectionChanged,&dialog,[&]{invalidateNative();refresh();});
    connect(&nativeDeadline,&QTimer::timeout,&dialog,[&]{++epoch;retireNative();nativeUsage->hide();nativeStatus->setText(tr("本机简明用法核对超时。可阅读内置简要帮助并复制官方链接；未启动查看器。"));refresh();});
    connect(nativeHelp,&QPushButton::clicked,&dialog,[&]{
        const auto i=selected();if(!nativeHelp->isEnabled()||i<0||entries[i].aliasPreview||!nativeTopics.contains(entries[i].topic)||!sameSource())return;
        const auto topic=entries[i].topic,keyword=search->text(),exe=observedGitPath_,version=gitVersion_->text();
        if(!QFileInfo(exe).isFile()||QFileInfo(exe).canonicalFilePath()!=exe){invalidateNative();nativeStatus->setText(tr("已可信 Git 路径已变化；请先重新检测版本。"));refresh();return;}
        invalidateNative();const auto requestEpoch=epoch;probe=new CoreClient(&dialog);auto *session=probe;session->setObjectName("nativeHelpProbe");
        nativeStatus->setText(tr("正在核对所选 %1 的实际内建简明用法…").arg(topic));nativeStatus->setAccessibleDescription(topic);refresh();
        const auto current=[&,session,requestEpoch,i,keyword,topic,exe,version]{return probe==session&&epoch==requestEpoch&&sameSource()&&selected()==i&&search->text()==keyword&&entries[i].topic==topic&&handshaken_&&observedGitPath_==exe&&gitVersion_->text()==version;};
        const auto fail=[&,current](const QString &why){if(!current())return;retireNative();nativeUsage->hide();nativeStatus->setText(why);refresh();};
        connect(session,&CoreClient::offline,&dialog,[fail](const QString&){fail(QObject::tr("独立本机用法读取失败；可返回内置简要帮助。未启动查看器。"));});
        connect(session,&CoreClient::online,&dialog,[&,session,current,fail,requestEpoch,exe]{
            if(!current())return;gitdock::v1::Request q;q.set_request_id(1);q.set_generation(requestEpoch);q.mutable_hello()->set_major(1);q.mutable_hello()->set_git_executable(exe.toStdString());
            if(!session->send(q))fail(tr("无法提交独立本机 Git 核对；未启动查看器。"));
        });
        connect(session,&CoreClient::response,&dialog,[&,session,current,fail,requestEpoch,topic,version](const gitdock::v1::Response&r){
            if(!current()||r.generation()!=requestEpoch)return;
            if(r.has_failure()){fail(tr("本机用法未核对；可阅读内置简要帮助与官方链接。未启动查看器。"));return;}
            if(r.request_id()==1&&r.has_hello()&&r.hello().major()==1&&r.hello().read_only()&&QString::fromStdString(r.hello().git_version())==version){
                gitdock::v1::Request q;q.set_request_id(2);q.set_generation(requestEpoch);q.mutable_native_help()->set_topic(topic.toStdString());q.mutable_native_help()->set_explicitly_read_builtin_usage(true);
                if(!session->send(q))fail(tr("无法提交本机用法核对；未启动查看器。"));return;
            }
            if(r.request_id()!=2||!r.has_native_help()){fail(tr("已可信 Git 或响应范围变化；请重新检测。"));return;}
            // Apply a real returned observation on the next event turn.
            // A newer selection/search invalidates even an already received
            // payload before it can overwrite the new selected help pane.
            const auto receipt=r.native_help();
            QTimer::singleShot(0,&dialog,[&,current,fail,receipt,topic,version]{
                if(!current())return;
                using namespace gitdock::v1;const auto usage=QString::fromStdString(receipt.usage());
                const bool valid=QString::fromStdString(receipt.topic())==topic&&QString::fromStdString(receipt.git_version())==version&&!receipt.viewer_invoked()&&!receipt.full_manual_verified();
                if(!valid){fail(tr("本机用法响应范围不一致；未应用。"));return;}
                const bool bounded=receipt.stdout_bytes()<=32*1024&&receipt.stderr_bytes()<=32*1024;
                const bool allowedExit=receipt.exit_status_observed()&&(receipt.exit_status()==0||receipt.exit_status()==129);
                const bool singleStream=(receipt.stdout_bytes()>0)!=(receipt.stderr_bytes()>0);
                if(receipt.state()==NATIVE_HELP_BUILTIN_USAGE_OBSERVED&&receipt.builtin_listed()&&bounded&&allowedExit&&singleStream&&receipt.unavailable_reason().empty()&&!usage.isEmpty()&&usage.size()<=32*1024&&usage.startsWith(QStringLiteral("usage: git ")+topic+QStringLiteral(" "))){
                    nativeStatus->setText(tr("实际本机 Git %1 · 内建 %2 -h 简明用法。完整手册未核对；未启动查看器。").arg(version,topic));nativeStatus->setAccessibleDescription(topic);
                    nativeUsage->setPlainText(usage);nativeUsage->show();retireNative();refresh();return;
                }
                if(receipt.state()==NATIVE_HELP_NOT_LISTED&&!receipt.builtin_listed()&&usage.isEmpty()&&receipt.unavailable_reason().empty()&&!receipt.exit_status_observed()&&!receipt.stdout_bytes()&&!receipt.stderr_bytes()){
                    fail(tr("本机未列出所选内建命令；请阅读内置简要帮助或复制官方链接。未启动查看器。"));return;
                }
                if(receipt.state()==NATIVE_HELP_USAGE_UNAVAILABLE&&receipt.builtin_listed()&&usage.isEmpty()&&bounded){
                    const auto reason=QString::fromStdString(receipt.unavailable_reason());QString why;
                    if(reason=="unexpected_exit"&&!allowedExit)why=tr("退出状态不符合简明用法");
                    else if(reason=="mixed_output_streams"&&allowedExit&&receipt.stdout_bytes()&&receipt.stderr_bytes())why=tr("输出与诊断流混杂");
                    else if(reason=="empty_output"&&allowedExit&&!receipt.stdout_bytes()&&!receipt.stderr_bytes())why=tr("无用法输出");
                    else if(allowedExit&&singleStream){
                        if(reason=="invalid_utf8")why=tr("用法编码无法验证");
                        else if(reason=="wrong_usage_header")why=tr("用法标题与选中命令不一致");
                        else if(reason=="output_bound")why=tr("用法超出安全边界");
                        else if(reason=="invalid_usage_character")why=tr("用法包含不支持的字符");
                    }
                    if(!why.isEmpty()){
                        fail(tr("本机所选内建用法不可用（%1）；请阅读内置简要帮助或复制官方链接。未启动查看器。").arg(why));return;
                    }
                }
                fail(tr("本机用法证据不一致；未应用。"));
            });
        });
        nativeDeadline.start(25000);session->start();
    });
    connect(help,&QPushButton::clicked,&dialog,[&]{const int i=selected();if(i<0||entries[i].aliasPreview)return;const auto &e=entries[i];
        QDialog doc(&dialog);doc.setWindowTitle(tr("内置简要帮助"));auto *v=new QVBoxLayout(&doc);auto *text=new QLabel((e.guide?e.topic:"git "+e.topic)+"\n"+e.summary+"\n"+tr("来源：GitDock 内置简要帮助（未核实本机手册）。"));text->setTextFormat(Qt::PlainText);text->setWordWrap(true);v->addWidget(text);
        const auto url="https://git-scm.com/docs/"+(e.guide?e.topic:"git-"+e.topic);auto *copy=new QPushButton(tr("复制官方文档链接"));v->addWidget(copy);connect(copy,&QPushButton::clicked,&doc,[url]{QApplication::clipboard()->setText(url);});auto *back=new QPushButton(tr("返回检索"));v->addWidget(back);connect(back,&QPushButton::clicked,&doc,&QDialog::accept);doc.resize(510,260);doc.exec();
    });
    int chosen=-1;bool aliasRequested=false;QString aliasSearch;
    connect(aliasRead,&QPushButton::clicked,&dialog,[&]{if(aliasRead->isEnabled()&&sameAliasSource()){aliasRequested=true;aliasSearch=search->text();dialog.accept();}});
    connect(go,&QPushButton::clicked,&dialog,[&]{int i=selected();if(i>=0&&availability(entries[i]).isEmpty()){chosen=i;dialog.accept();}});
    connect(params,&QPushButton::clicked,&dialog,[&]{int i=selected();if(i<0||entries[i].aliasPreview)return;const auto &e=entries[i];QDialog structured(&dialog);structured.setWindowTitle(tr("高级参数 · 结构化业务入口"));auto *v=new QVBoxLayout(&structured);
        auto *info=new QLabel(tr("GD-234 · %1\n%2\n参数由对应业务表单校验；此处不解析命令行或执行未知参数。").arg(e.title,e.summary));info->setTextFormat(Qt::PlainText);info->setWordWrap(true);v->addWidget(info);
        auto *fields=new QTableWidget(2,2);fields->setHorizontalHeaderLabels({tr("上下文"),tr("已绑定值")});fields->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);fields->setEditTriggers(QAbstractItemView::NoEditTriggers);fields->setItem(0,0,new QTableWidgetItem(tr("命令主题")));fields->setItem(0,1,new QTableWidgetItem(e.topic));fields->setItem(1,0,new QTableWidgetItem(tr("当前提交")));fields->setItem(1,1,new QTableWidgetItem(oid.isEmpty()?tr("未选"):oid));v->addWidget(fields);
        auto *open=new QPushButton(tr("打开已识别业务入口"));open->setEnabled(availability(e).isEmpty());v->addWidget(open);auto *back=new QPushButton(tr("返回检索"));v->addWidget(back);connect(back,&QPushButton::clicked,&structured,&QDialog::reject);connect(open,&QPushButton::clicked,&structured,[&]{if(availability(e).isEmpty()){chosen=i;structured.accept();}});structured.resize(640,350);if(structured.exec()==QDialog::Accepted)dialog.accept();
    });
    connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    QTimer timer;connect(&timer,&QTimer::timeout,&dialog,refresh);timer.start(250);
    search->setText(initialTopic);rebuild();search->setFocus();
    const bool accepted=dialog.exec()==QDialog::Accepted;++epoch;retireNative();
    if(accepted&&aliasRequested&&sameAliasSource()&&aliasSearch.size()<=128){
        CommandAliasScope owner;owner.navigation=aliasNavigation;owner.search=aliasSearch;owner.selectedHistory=oid;owner.repository=aliasRepo;owner.tree=tree;owner.head=aliasHead;owner.root=aliasRoot;owner.stagedSnapshot=snapshot;
        gitdock::v1::Request request;request.mutable_alias_config()->set_tree_id(tree);
        Job job{Kind::CommandCenterAlias,std::move(request)};job.commandAliasScope=std::move(owner);queue(std::move(job));
    }else if(accepted&&chosen>=0&&availability(entries[chosen]).isEmpty()&&!entries[chosen].aliasPreview)entries[chosen].target->click();
    else if(sameSource()&&focus&&focus->isVisible()&&focus->isEnabled())focus->setFocus();
}
