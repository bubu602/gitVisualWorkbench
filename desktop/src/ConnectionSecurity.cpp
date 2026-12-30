#include "MainWindow.h"
#include <QCheckBox>
#include <QComboBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QLabel>
#include <QMessageBox>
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
}
void MainWindow::openConnectionSecurity(){
    if(!hasRepo_||active_)return;
    leavePreview();pages_->setCurrentWidget(historyPage_);
    const auto bound=repo_.tree_id();
    QDialog d(this);d.setWindowTitle(tr("身份与连接 · 安全观察"));d.resize(720,425);
    auto *l=new QVBoxLayout(&d);l->addWidget(text(tr("仅直接本仓库配置。全局、系统和实际生效来源未验证；不读取凭据文件、不运行助手或脚本、不启动浏览器。")));
    auto *mode=new QComboBox;mode->setObjectName("connectionSecurityMode");
    mode->addItems({tr("GD-164 / 166 凭据助手和明文风险"),tr("GD-165 缓存策略预览"),tr("GD-167 标准钩子"),tr("GD-168 浏览器诊断")});l->addWidget(mode);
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
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||repo_.tree_id()!=bound||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request req;auto *v=req.mutable_connection_security();v->set_tree_id(bound);v->set_kind(mode->currentIndex()+1);
    if(mode->currentIndex()==1)v->set_cache_draft_seconds(static_cast<uint32_t>(period->value())*(unit->currentIndex()==0?60u:1u));
    if(mode->currentIndex()==2){v->set_hook_name(hook->currentText().toStdString());v->set_explicitly_read_hook(read->isChecked());}
    queue({Kind::ConnectionSecurity,std::move(req)});
}
void MainWindow::showConnectionSecurity(const gitdock::v1::ConnectionSecurity &v){
    if(v.write_allowed()||!v.effective_unknown())return;
    QDialog d(this);d.resize(920,560);
    d.setWindowTitle(v.kind()==1?tr("凭据助手（本地直接配置）"):v.kind()==2?tr("凭据缓存策略预览"):v.kind()==3?tr("标准钩子审查（不执行）"):tr("浏览器诊断"));
    auto *l=new QVBoxLayout(&d);l->addWidget(text(tr("作用域：当前仓库直接配置；有效环境未知。include 记录 %1。未授予写入或启动授权。").arg(v.includes())));
    if(v.kind()==1||v.kind()==2){
        auto *table=new QTableWidget(v.helpers_size(),4,&d);table->setObjectName("securityHelpers");table->setHorizontalHeaderLabels({tr("顺序"),tr("类型"),tr("范围"),tr("风险 / 已观察超时")});table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);table->setEditTriggers(QAbstractItemView::NoEditTriggers);
        bool store=false;int i=0;for(auto &h:v.helpers()){store|=h.plaintext_risk();table->setItem(i,0,new QTableWidgetItem(QString::number(i+1)));table->setItem(i,1,new QTableWidgetItem(cs(h.kind())));table->setItem(i,2,new QTableWidgetItem(h.scoped()?tr("限定范围（已隐藏）"):tr("直接本仓库")));table->setItem(i,3,new QTableWidgetItem(h.plaintext_risk()?tr("明文存储风险"):h.timeout_known()?tr("%1 秒").arg(h.timeout_seconds()):tr("未确认")));++i;}
        l->addWidget(table);l->addWidget(text(v.capability_list_observed()?(v.cache_builtin()?tr("已检测到内建缓存助手；运行状态未验证。"):tr("未检测到内建缓存助手；可选择系统助手，不自动降级。")):tr("缓存助手能力未知。")));
        if(v.kind()==2)l->addWidget(text(tr("拟定缓存期限：%1 秒。未保存、未清除共享缓存。").arg(v.cache_draft_seconds())));
        auto *risk=new QPushButton(tr("GD-166 明文存储风险"));risk->setObjectName("credentialPlaintextRisk");l->addWidget(risk);connect(risk,&QPushButton::clicked,&d,[&]{QMessageBox box(QMessageBox::Warning,tr("明文存储风险"),store?tr("直接配置中发现明文存储助手。未读取凭据文件或验证实际生效状态；请选择其它助手。"):tr("直接配置未观察到明文助手；有效配置未知。保持原选择，不启用明文保存。"),QMessageBox::Close,&d);box.setTextFormat(Qt::PlainText);box.exec();});
        auto *save=new QPushButton(tr("保存助手或缓存策略（待独立写入授权）"));save->setEnabled(false);l->addWidget(save);
    }else if(v.kind()==3){
        l->addWidget(text(tr("标准位置仅在没有直接自定义路径或 include 时观察；全局钩子路径仍未知。自定义路径记录：%1。").arg(v.custom_hooks_path_count())));
        auto *table=new QTableWidget(v.hooks_size(),4,&d);table->setObjectName("securityHookRows");table->setHorizontalHeaderLabels({tr("钩子"),tr("状态"),tr("字节"),tr("可执行位")});table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);table->setEditTriggers(QAbstractItemView::NoEditTriggers);int i=0;
        for(const auto &h:v.hooks()){table->setItem(i,0,new QTableWidgetItem(cs(h.name())));table->setItem(i,1,new QTableWidgetItem(cs(h.state())));table->setItem(i,2,new QTableWidgetItem(QString::number(h.bytes())));table->setItem(i,3,new QTableWidgetItem(h.executable_known()?(h.executable()?tr("有"):tr("无")):tr("未知")));++i;}l->addWidget(table);
        auto *state=text(tr("选中钩子读取：%1。敏感提示行出现时整段文本隐藏，不执行脚本。").arg(cs(v.selected_hook_state())));state->setObjectName("securityHookState");l->addWidget(state);
        if(v.script_lines_size()){auto *body=new QTextEdit;body->setReadOnly(true);body->setObjectName("securityHookText");QStringList lines;for(const auto &s:v.script_lines())lines<<cs(s);body->setPlainText(lines.join('\n'));l->addWidget(body);}
        auto *run=new QPushButton(tr("试运行（未开放）"));run->setEnabled(false);l->addWidget(run);
    }else{
        l->addWidget(text(tr("仓库直接浏览器字段：%1；自定义启动配置：%2；观察到的已知候选：%3。未执行配置程序。").arg(v.browser_config_count()).arg(v.custom_browser_count()).arg(cs(v.browser_choice()))));
        auto *table=new QTableWidget(4,2,&d);table->setHorizontalHeaderLabels({tr("本地路径候选"),tr("仅查找可执行文件")});table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);table->setEditTriggers(QAbstractItemView::NoEditTriggers);
        const QStringList names{"firefox","chrome","chromium","xdg-open"};for(int i=0;i<names.size();++i){table->setItem(i,0,new QTableWidgetItem(names[i]));table->setItem(i,1,new QTableWidgetItem(QStandardPaths::findExecutable(names[i]).isEmpty()?tr("当前 PATH 未找到"):tr("找到，启动能力未检测")));}l->addWidget(table);
        auto *back=new QPushButton(tr("返回帮助页"));l->addWidget(back);connect(back,&QPushButton::clicked,&d,&QDialog::accept);
    }
    auto *close=new QPushButton(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()==QDialog::Accepted&&v.kind()==4&&hasRepo_&&!active_&&repo_.tree_id()==v.tree_id())showCommandCenter(true);
}
