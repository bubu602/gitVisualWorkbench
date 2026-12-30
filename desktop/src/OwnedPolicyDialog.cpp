#include "OwnedPolicyDialog.h"
#include "CoreClient.h"
#include <QCheckBox>
#include <QComboBox>
#include <QDialog>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QVBoxLayout>
#include <QFileDialog>
#include <QFileInfo>
#include <QHBoxLayout>

void showOwnedPolicyDialog(QWidget *parent,const QString &hint){
    using namespace gitdock::v1;
    QDialog dialog(parent);dialog.setWindowTitle(QObject::tr("本地接收策略与版本变化实证"));dialog.resize(720,540);
    auto *layout=new QVBoxLayout(&dialog);
    auto *intro=new QLabel(QObject::tr("仅在新生成的私有源和裸仓库内运行本机安装期固定 Git 接收协议。不会访问普通仓库或网络，不提供强推；外部认证及服务器保护仍未验证。"),&dialog);
    intro->setWordWrap(true);layout->addWidget(intro);
    auto *row=new QHBoxLayout;layout->addLayout(row);
    auto *path=new QLineEdit(hint,&dialog);path->setReadOnly(true);row->addWidget(path);
    auto *choose=new QPushButton(QObject::tr("选择可信 Git…"),&dialog);row->addWidget(choose);
    auto *format=new QComboBox(&dialog);format->addItems({"sha1","sha256"});layout->addWidget(format);
    auto *consent=new QCheckBox(QObject::tr("明确允许新建一次性本地仓库并观察真实接收策略拒绝"),&dialog);consent->setObjectName("ownedPolicyConsent");layout->addWidget(consent);
    auto *probe=new QPushButton(QObject::tr("运行独立本地策略演练"),&dialog);probe->setObjectName("ownedPolicyProbe");probe->setAutoDefault(false);layout->addWidget(probe);
    auto *status=new QLabel(QObject::tr("尚未取得实证。"),&dialog);status->setObjectName("ownedPolicyStatus");status->setTextFormat(Qt::PlainText);status->setWordWrap(true);status->setTextInteractionFlags(Qt::TextSelectableByMouse);layout->addWidget(status,1);
    auto *close=new QPushButton(QObject::tr("关闭"),&dialog);close->setDefault(true);layout->addWidget(close);
    CoreClient core(&dialog);enum Phase{Idle,Starting,Hello,Probe,Done};auto phase=Idle;QString selected;
    auto refresh=[&]{probe->setEnabled(phase==Idle&&consent->isChecked()&&!path->text().isEmpty());choose->setEnabled(phase==Idle);consent->setEnabled(phase==Idle);format->setEnabled(phase==Idle);};
    auto fail=[&](const QString &m){phase=Done;status->setText(m+QObject::tr("。未取得完整实证，不自动重试。"));refresh();};
    auto hello=[&]{Request r;r.set_request_id(1);r.set_generation(1);auto *q=r.mutable_hello();q->set_major(1);q->set_git_executable(path->text().toStdString());phase=Hello;if(!core.send(r))fail(QObject::tr("握手提交失败"));};
    QObject::connect(&core,&CoreClient::online,&dialog,[&]{if(phase==Starting)hello();});
    QObject::connect(&core,&CoreClient::offline,&dialog,[&](const QString &m){if(phase!=Done)fail(m);});
    QObject::connect(&core,&CoreClient::response,&dialog,[&](const Response &r){
        if((phase==Hello&&(r.request_id()!=1||r.generation()!=1))||(phase==Probe&&(r.request_id()!=2||r.generation()!=2))||(phase!=Hello&&phase!=Probe))return;
        if(r.has_failure()){fail(QString::fromStdString(r.failure().message()));return;}
        if(phase==Hello){
            if(!r.has_hello()||r.hello().major()!=1||!r.hello().read_only()){fail(QObject::tr("核心握手不匹配"));return;}
            Request req;req.set_request_id(2);req.set_generation(2);auto *q=req.mutable_owned_policy_probe();q->set_object_format(selected.toStdString());q->set_explicitly_create_fixture(true);phase=Probe;if(!core.send(req))fail(QObject::tr("演练请求提交失败"));return;
        }
        if(!r.has_owned_policy_observation()){fail(QObject::tr("响应不匹配"));return;}
        const auto &o=r.owned_policy_observation();const int n=selected=="sha1"?40:64;
        const auto oid=[&](const std::string &s){return int(s.size())==n&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
        if(o.object_format()!=selected.toStdString()||!oid(o.reviewed_tip())||!oid(o.advanced_tip())||!oid(o.divergent_candidate())||o.reviewed_tip()==o.advanced_tip()||o.divergent_candidate()==o.advanced_tip()||o.observed_tip()!=o.advanced_tip()||!o.initial_transfer_verified()||!o.fast_forward_verified()||!o.non_fast_forward_rejected()||!o.stale_expected_tip_rejected()||!o.source_unchanged_during_attempts()||!o.new_branch_absent_verified()||o.new_branch_preview()!="refs/heads/gitdock-review"||o.external_auth_verified()){fail(QObject::tr("接收实证不完整"));return;}
        phase=Done;status->setText(QObject::tr("真实本地接收：首次写入、快进均通过。\n非快进更新被接收策略拒绝；过期旧值被引用 CAS 拒绝。\n原核对尖端：%1\n变化后及实际读回尖端：%2\n分叉候选：%3\n安全新分支预览：%4（已核对不存在，未创建）。\n源内容未更改；外部认证及真实服务器规则未知。").arg(QString::fromStdString(o.reviewed_tip()),QString::fromStdString(o.observed_tip()),QString::fromStdString(o.divergent_candidate()),QString::fromStdString(o.new_branch_preview())));refresh();
    });
    QObject::connect(choose,&QPushButton::clicked,&dialog,[&]{const auto p=QFileDialog::getOpenFileName(&dialog,QObject::tr("选择可信 Git"),path->text());if(!p.isEmpty())path->setText(QFileInfo(p).canonicalFilePath());refresh();});
    QObject::connect(consent,&QCheckBox::toggled,&dialog,refresh);
    QObject::connect(probe,&QPushButton::clicked,&dialog,[&]{if(!probe->isEnabled())return;selected=format->currentText();phase=Starting;status->setText(QObject::tr("正在观察生成仓库实际接收结果；不会联网。"));refresh();core.start();});
    QObject::connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);refresh();dialog.exec();QObject::disconnect(&core,nullptr,&dialog,nullptr);core.closeSession();
}
