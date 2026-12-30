#include "MainWindow.h"
#include <QCheckBox>
#include <QComboBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QLabel>
#include <QMessageBox>
#include <QLineEdit>
#include <QRegularExpression>
#include <QHeaderView>
#include <QPushButton>
#include <QSpinBox>
#include <QStackedWidget>
#include <QStandardPaths>
#include <QTableWidget>
#include <QTextEdit>
#include <QVBoxLayout>
#include <QHBoxLayout>
namespace{
QString cs(const std::string &v){return QString::fromUtf8(v.data(),qsizetype(v.size()));}
QLabel *text(QString s){auto *l=new QLabel(s);l->setTextFormat(Qt::PlainText);l->setWordWrap(true);return l;}
bool directRemoteName(const QString &name){
    return QRegularExpression("^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$").match(name).hasMatch()&&
        !name.contains("..")&&!name.endsWith('.')&&!name.endsWith(".lock");
}

}
void MainWindow::openConnectionSecurity(){openConnectionSecurityForm(false);}
void MainWindow::openConnectionSecurityForm(bool credentialsOnly){
    if(!hasRepo_||active_)return;
    leavePreview();pages_->setCurrentWidget(historyPage_);
    const auto bound=repo_.tree_id();const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("身份与连接 · 安全观察"));d.resize(720,425);
    auto *l=new QVBoxLayout(&d);l->addWidget(text(tr("仅直接本仓库配置。全局、系统和实际生效来源未验证；不读取凭据文件、不运行助手或脚本、不启动浏览器。")));
    auto *mode=new QComboBox;mode->setObjectName("connectionSecurityMode");
    mode->addItem(tr("GD-164 / 166 凭据助手和明文风险"));if(!credentialsOnly)mode->addItems({tr("GD-165 缓存策略预览"),tr("GD-167 标准钩子"),tr("GD-168 浏览器诊断")});l->addWidget(mode);
    if(credentialsOnly){d.setObjectName("componentCredentialSettings");l->addWidget(text(tr("GD-197：独立查看当前仓库的直接凭据助手配置。不属于活动认证请求；不读取凭据、不启动图形提示、不向原任务返回同意。")));}
    auto *unit=new QComboBox;unit->addItems({tr("分钟"),tr("秒")});
    auto *period=new QSpinBox;period->setRange(1,10080);period->setValue(15);period->setObjectName("credentialCachePeriod");
    auto *cache=new QWidget;auto *cl=new QHBoxLayout(cache);cl->addWidget(text(tr("拟定后续缓存期限")));cl->addWidget(period);cl->addWidget(unit);
    auto *clear=new QCheckBox(tr("立即清除已有共享缓存（未开放）"));clear->setEnabled(false);cl->addWidget(clear);l->addWidget(cache);
    auto *hookBox=new QWidget;auto *hl=new QVBoxLayout(hookBox);
    auto *hook=new QComboBox;hook->setObjectName("securityHookName");
    for(const auto *n:{"pre-commit","prepare-commit-msg","commit-msg","post-commit","pre-push","pre-rebase","post-checkout","post-merge","pre-merge-commit","pre-receive","update","post-receive"})hook->addItem(n);
    auto *read=new QCheckBox(tr("明确授权读取所选标准钩子有限文本（不执行）"));read->setObjectName("securityHookRead");hl->addWidget(hook);hl->addWidget(read);l->addWidget(hookBox);
    auto update=[&]{cache->setVisible(mode->currentIndex()==1);hookBox->setVisible(mode->currentIndex()==2);read->setChecked(false);};connect(mode,&QComboBox::currentIndexChanged,&d,update);update();
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *go=buttons->addButton(tr("观察 / 预览（只读）"),QDialogButtonBox::AcceptRole);go->setObjectName("connectionSecurityCheck");l->addWidget(buttons);connect(buttons,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=bound||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request req;auto *v=req.mutable_connection_security();v->set_tree_id(bound);v->set_kind(mode->currentIndex()+1);
    if(mode->currentIndex()==1)v->set_cache_draft_seconds(static_cast<uint32_t>(period->value())*(unit->currentIndex()==0?60u:1u));
    if(mode->currentIndex()==2){v->set_hook_name(hook->currentText().toStdString());v->set_explicitly_read_hook(read->isChecked());}
    if(credentialsOnly&&v->kind()!=1)return;
    Job job{Kind::ConnectionSecurity,std::move(req)};job.componentCredentialSettings=credentialsOnly;queue(std::move(job));
}
void MainWindow::showConnectionSecurity(const gitdock::v1::ConnectionSecurity &v){
    if(v.kind()<1||v.kind()>4||v.write_allowed()||!v.effective_unknown())return;
    const auto gen=generation_;
    QDialog d(this);d.resize(920,560);
    d.setWindowTitle(v.kind()==1?tr("凭据助手（本地直接配置）"):v.kind()==2?tr("凭据缓存策略预览"):v.kind()==3?tr("标准钩子审查（不执行）"):tr("浏览器诊断"));
    auto *l=new QVBoxLayout(&d);l->addWidget(text(tr("作用域：当前仓库直接配置；有效环境未知。include 记录 %1。未授予写入或启动授权。").arg(v.includes())));
    if(v.kind()==1||v.kind()==2){
        auto *table=new QTableWidget(v.helpers_size(),4,&d);table->setObjectName("securityHelpers");table->setHorizontalHeaderLabels({tr("顺序"),tr("类型"),tr("范围"),tr("风险 / 已观察超时")});table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);table->setEditTriggers(QAbstractItemView::NoEditTriggers);
        bool store=false;int i=0;for(auto &h:v.helpers()){store|=h.plaintext_risk();table->setItem(i,0,new QTableWidgetItem(QString::number(i+1)));table->setItem(i,1,new QTableWidgetItem(cs(h.kind())));table->setItem(i,2,new QTableWidgetItem(h.scoped()?tr("限定范围（已隐藏）"):tr("直接本仓库")));table->setItem(i,3,new QTableWidgetItem(h.plaintext_risk()?tr("明文存储风险"):h.timeout_known()?tr("%1 秒").arg(h.timeout_seconds()):tr("未确认")));++i;}
        l->addWidget(table);l->addWidget(text(v.capability_list_observed()?(v.cache_builtin()?tr("已检测到内建缓存助手；运行状态未验证。"):tr("未检测到内建缓存助手；可选择系统助手，不自动降级。")):tr("缓存助手能力未知。")));
        if(v.kind()==2)l->addWidget(text(tr("拟定缓存期限：%1 秒。未保存、未清除共享缓存。").arg(v.cache_draft_seconds())));
        auto *risk=new QPushButton(tr("GD-166 明文存储风险"));risk->setObjectName("credentialPlaintextRisk");l->addWidget(risk);connect(risk,&QPushButton::clicked,&d,[&d,store]{QMessageBox box(QMessageBox::Warning,tr("明文存储风险"),store?tr("直接配置中发现明文存储助手。未读取凭据文件或验证实际生效状态；请选择其它助手。"):tr("直接配置未观察到明文助手；有效配置未知。保持原选择，不启用明文保存。"),QMessageBox::Close,&d);box.setObjectName("credentialPlaintextRiskNotice");box.setTextFormat(Qt::PlainText);box.exec();});
        auto *save=new QPushButton(tr("保存助手或缓存策略（待独立写入授权）"));save->setEnabled(false);l->addWidget(save);
    }else if(v.kind()==3){
        l->addWidget(text(tr("标准位置仅在没有直接自定义路径或 include 时观察；全局钩子路径仍未知。自定义路径记录：%1。").arg(v.custom_hooks_path_count())));
        auto *table=new QTableWidget(v.hooks_size(),4,&d);table->setObjectName("securityHookRows");table->setHorizontalHeaderLabels({tr("钩子"),tr("状态"),tr("字节"),tr("可执行位")});table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);table->setEditTriggers(QAbstractItemView::NoEditTriggers);int i=0;
        for(const auto &h:v.hooks()){table->setItem(i,0,new QTableWidgetItem(cs(h.name())));table->setItem(i,1,new QTableWidgetItem(cs(h.state())));table->setItem(i,2,new QTableWidgetItem(QString::number(h.bytes())));table->setItem(i,3,new QTableWidgetItem(h.executable_known()?(h.executable()?tr("有"):tr("无")):tr("未知")));++i;}l->addWidget(table);
        auto *state=text(tr("选中钩子读取：%1。敏感提示行出现时整段文本隐藏，不执行脚本。").arg(cs(v.selected_hook_state())));state->setObjectName("securityHookState");l->addWidget(state);
        if(v.script_lines_size()){auto *body=new QTextEdit;body->setReadOnly(true);body->setObjectName("securityHookText");QStringList lines;for(const auto &s:v.script_lines())lines<<cs(s);body->setPlainText(lines.join('\n'));l->addWidget(body);}
        auto *run=new QPushButton(tr("试运行（未开放）"));run->setEnabled(false);l->addWidget(run);
    }else{
        const auto browser=v.browser_choice()=="custom"?tr("未知或自定义程序（原字符串隐藏）"):
            v.browser_choice().empty()?tr("未观察到直接选择"):cs(v.browser_choice());
        auto *source=text(tr("仓库直接浏览器字段：%1；自定义启动配置：%2；观察到的选择：%3。有效配置未知，未运行配置字符串。").arg(v.browser_config_count()).arg(v.custom_browser_count()).arg(browser));
        source->setObjectName("browserDiagnosticSource");l->addWidget(source);
        auto *table=new QTableWidget(4,2,&d);table->setHorizontalHeaderLabels({tr("本地路径候选"),tr("仅查找可执行文件")});table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);table->setEditTriggers(QAbstractItemView::NoEditTriggers);
        const QStringList names{"firefox","chrome","chromium","xdg-open"};for(int i=0;i<names.size();++i){table->setItem(i,0,new QTableWidgetItem(names[i]));table->setItem(i,1,new QTableWidgetItem(QStandardPaths::findExecutable(names[i]).isEmpty()?tr("当前 PATH 未找到"):tr("找到，启动能力未检测")));}l->addWidget(table);
        auto *back=new QPushButton(tr("返回浏览器帮助主题"));back->setObjectName("browserDiagnosticHelp");l->addWidget(back);connect(back,&QPushButton::clicked,&d,&QDialog::accept);
    }
    auto *close=new QPushButton(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()==QDialog::Accepted&&v.kind()==4&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==v.tree_id()&&pages_->currentWidget()==historyPage_)showCommandCenter(true,QStringLiteral("GD-168"));
}

void MainWindow::openTransportSecurity(){
    if(!hasRepo_||active_)return;
    leavePreview();pages_->setCurrentWidget(historyPage_);const auto tree=repo_.tree_id();const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("传输组件安全诊断"));d.resize(680,280);auto *l=new QVBoxLayout(&d);
    l->addWidget(text(tr("只观察选定直接远端的脱敏配置和本地 Git 组件清单；不连接，不运行助手，不读取凭据或旧文件描述符。")));
    auto *kind=new QComboBox;kind->setObjectName("transportSecurityKind");
    kind->addItems({tr("GD-169 旧式 HTTP 获取"),tr("GD-170 旧式 HTTP 推送"),tr("GD-171 HTTP 远程助手"),tr("GD-172 HTTPS 远程助手"),tr("GD-173 FTP 兼容助手"),tr("GD-174 FTPS 兼容助手"),tr("GD-175 外部传输程序"),tr("GD-176 文件描述符传输")});l->addWidget(kind);
    l->addWidget(text(tr("明确选择直接远端名称（不是地址）")));auto *remote=new QLineEdit("origin");remote->setMaxLength(64);remote->setObjectName("transportRemoteName");l->addWidget(remote);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *go=b->addButton(tr("只读检测"),QDialogButtonBox::AcceptRole);l->addWidget(b);
    connect(b,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
    const auto name=remote->text();
    if(!directRemoteName(name)){setStatus(tr("输入有效的直接远端名称。"));return;}
    gitdock::v1::Request req;auto *q=req.mutable_transport_security();q->set_tree_id(tree);q->set_remote_name(name.toStdString());q->set_kind(kind->currentIndex()+1);queue({Kind::TransportSecurity,std::move(req)});
}
void MainWindow::showTransportSecurity(const gitdock::v1::TransportSecurity &v){
    if(v.kind()<1||v.kind()>8||v.write_allowed()||v.session_verified()||!directRemoteName(cs(v.remote_name())))return;
    QDialog d(this);d.resize(900,540);const QStringList titles{tr("旧式 HTTP 获取"),tr("旧式 HTTP 推送"),tr("HTTP 远程助手"),tr("HTTPS 远程助手"),tr("FTP 兼容助手"),tr("FTPS 兼容助手"),tr("外部传输程序"),tr("文件描述符传输")};
    d.setWindowTitle(titles.at(v.kind()-1));auto *l=new QVBoxLayout(&d);
    auto *scope=text(tr("远端：%1；组件：%2；来源：本仓库直接配置，不含全局或系统配置。仅展示协议与脱敏主机；地址路径、账号和令牌不显示。").arg(cs(v.remote_name()),cs(v.component())));
    scope->setObjectName("transportSelectedScope");l->addWidget(scope);
    auto *catalog=text(v.catalog_observed()?(v.component_listed()?tr("本地 Git 命令清单包含该组件（运行能力未检测）"):tr("本地 Git 命令清单未发现该组件（不会以其他协议重试）")):tr("本地组件清单未知。"));catalog->setObjectName("transportCatalogState");l->addWidget(catalog);
    auto *table=new QTableWidget(v.endpoints_size(),3,&d);table->setObjectName("transportEndpointRows");table->setHorizontalHeaderLabels({tr("方向"),tr("协议"),tr("脱敏主机")});table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    int i=0;for(const auto &row:v.endpoints()){table->setItem(i,0,new QTableWidgetItem(row.push()?tr("独立推送"):tr("抓取")));table->setItem(i,1,new QTableWidgetItem(cs(row.protocol())));table->setItem(i,2,new QTableWidgetItem(cs(row.host())));++i;}l->addWidget(table);
    l->addWidget(text(tr("直接策略：全局协议项 %1（%2 条），所选协议项 %3（%4 条）。TLS 校验 %5；限定地址的 TLS 项 %6 条。include %7，重写规则 %8。禁止自动降级。").arg(cs(v.global_policy())).arg(v.global_policy_count()).arg(cs(v.protocol_policy())).arg(v.protocol_policy_count()).arg(cs(v.tls_verify())).arg(v.scoped_tls_count()).arg(v.includes()).arg(v.rewrites()?tr("存在"):tr("未观察到"))));
    auto *status=text(v.policy_blocked()?tr("当前观察到阻止条件或高风险组件；不运行，不开放写入。"):tr("服务端能力、认证、证书、历史会话和写入能力均未核实。"));status->setObjectName("transportPolicyState");l->addWidget(status);
    // Each explicit destination selects an existing native offline review tab,
    // rather than inheriting the tab from an unrelated prior remote action.
    // No URL, hidden token or helper configuration crosses this route.
    const QStringList actions{tr("打开抓取页（本地复核，不连接）"),tr("检查所选远端地址与配置（脱敏）"),
        tr("核对所选 HTTP 远端配置"),tr("查看所选远端的本地跟踪引用（不连接）"),
        tr("检查所选镜像设置（本地配置）"),tr("查看所选 FTPS 远端配置"),
        tr("核对所选远端配置（只读）"),tr("核对所选远端配置（只读）")};
    int destination=-1;
    const auto reviewTab=v.kind()==1||v.kind()==4?1:0;
    auto *review=new QPushButton(actions.at(v.kind()-1));review->setObjectName("transportReview");l->addWidget(review);
    connect(review,&QPushButton::clicked,&d,[&]{destination=reviewTab;d.accept();});
    if(v.kind()==1&&v.policy_blocked()){
        auto *draft=new QPushButton(tr("修改所选远端（仅地址草稿，不连接或保存）"));draft->setObjectName("transportRemoteDraft");l->addWidget(draft);
        connect(draft,&QPushButton::clicked,&d,[&]{destination=4;d.accept();});
    }
    if(v.kind()==2){
        auto *push=new QPushButton(tr("查看所选远端的推送风险（无写入授权）"));push->setObjectName("transportPushRisk");l->addWidget(push);
        connect(push,&QPushButton::clicked,&d,[&]{destination=3;d.accept();});
        auto *workbench=new QPushButton(tr("打开完整工作台（重新核对）"));workbench->setObjectName("transportHttpPushWorkbench");l->addWidget(workbench);
        connect(workbench,&QPushButton::clicked,&d,[&]{destination=5;d.accept();});
    }
    if(v.kind()==8){auto *task=new QPushButton(tr("原始任务日志（未收集）"));task->setEnabled(false);l->addWidget(task);}
    auto *log=new QPushButton(tr("历史操作日志（未收集）"));log->setEnabled(false);l->addWidget(log);auto *close=new QPushButton(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()==QDialog::Accepted&&destination>=0&&hasRepo_&&!active_&&generation_==gen&&repo_.tree_id()==v.tree_id()&&pages_->currentWidget()==historyPage_){
        if(destination==4){openRemoteEndpointDraft(v.remote_name(),v.tree_id());return;}
        if(destination==5&&v.kind()==2){openLegacyHttpPushWorkbench(cs(v.remote_name()));return;}
        remoteReviewTab_=destination;
        gitdock::v1::Request req;auto *q=req.mutable_remote_review();q->set_tree_id(v.tree_id());q->set_remote_name(v.remote_name());queue({Kind::RemoteReview,std::move(req)});
    }
}
