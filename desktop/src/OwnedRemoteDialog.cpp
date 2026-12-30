#include "OwnedRemoteDialog.h"
#include "OwnedUpstreamDialog.h"
#include "CoreClient.h"
#include "TaskAudit.h"
#include <QApplication>
#include <QCheckBox>
#include <QClipboard>
#include <QComboBox>
#include <QDialog>
#include <QFileDialog>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPushButton>
#include <QTimer>
#include <QVBoxLayout>
#include <optional>
#include <algorithm>

namespace {
using namespace gitdock::v1;
QString tr(const char *s){return QObject::tr(s);}
bool hex(const std::string &s,int n){return int(s.size())==n&&s.find_first_not_of("0123456789abcdef")==std::string::npos;}
bool idValid(const std::string &s){return s.size()==16&&std::all_of(s.begin(),s.end(),[](unsigned char c){return (c>='0'&&c<='9')||(c>='a'&&c<='z')||(c>='A'&&c<='Z');});}
QByteArray toHex(const std::string &s){return QByteArray(s.data(),qsizetype(s.size())).toHex();}
QLabel *plain(const QString &s,QWidget *p){auto *l=new QLabel(s,p);l->setWordWrap(true);l->setTextFormat(Qt::PlainText);l->setTextInteractionFlags(Qt::TextSelectableByMouse);return l;}
}
void showOwnedRemoteDialog(QWidget *parent,const QString &gitExecutableHint){
    showOwnedRemoteDialog(parent,gitExecutableHint,nullptr,QString(),QString(),false);
}
void showOwnedRemoteDialog(QWidget *parent,const QString &gitExecutableHint,TaskAudit *audit,const QString &prefillWorkspace,const QString &prefillPlan,bool recoveryOnly){
    QDialog dialog(parent);dialog.setWindowTitle(tr("应用自有本地远端 · 转移与核验"));dialog.resize(800,620);
    CoreClient core(&dialog);auto *layout=new QVBoxLayout(&dialog);
    layout->addWidget(plain(tr("只创建 GitDock 自有的全新临时源仓库、独立校验库和本地裸接收库。不会访问现有仓库或网络，不执行普通 Git 推送，也不会设置上游。仅支持有安装期 Git 摘要校验的 Linux 环境；普通安装可能拒绝。临时目录可能被系统清理。"),&dialog));
    auto *gitRow=new QHBoxLayout;layout->addLayout(gitRow);auto *gitPath=new QLineEdit(gitExecutableHint,&dialog);gitPath->setReadOnly(true);
    auto *choose=new QPushButton(tr("选择可信 Git…"),&dialog);gitRow->addWidget(gitPath,1);gitRow->addWidget(choose);
    auto *format=new QComboBox(&dialog);format->setObjectName("ownedRemoteFormat");format->addItems({"sha1","sha256"});layout->addWidget(format);
    auto *create=new QCheckBox(tr("明确创建新的应用自有源仓库及本地裸接收库"),&dialog);create->setObjectName("ownedRemoteCreate");layout->addWidget(create);
    auto *profile=new QCheckBox(tr("生成可普通打开的受控抓取源（仅后续经独立确认建立本地 tracking）"),&dialog);profile->setObjectName("ownedFetchProfile");layout->addWidget(profile);
    auto *prepare=new QPushButton(tr("生成独立校验转移计划"),&dialog);prepare->setObjectName("ownedRemotePrepare");layout->addWidget(prepare);
    auto *review=plain(tr("尚未生成候选。"),&dialog);review->setObjectName("ownedRemoteReview");layout->addWidget(review);
    auto *consent=new QCheckBox(tr("确认上述候选，只向生成裸仓库转移已核验对象并建立固定引用；不会覆盖现有引用"),&dialog);consent->setObjectName("ownedRemoteConsent");layout->addWidget(consent);
    auto *confirm=new QPushButton(tr("确认自有本地转移"),&dialog);confirm->setObjectName("ownedRemoteConfirm");layout->addWidget(confirm);
    auto *workspace=new QLineEdit(&dialog);workspace->setObjectName("ownedRemoteWorkspace");workspace->setMaxLength(16);workspace->setPlaceholderText(tr("生成工作区标识（16 字符）"));layout->addWidget(workspace);
    auto *planId=new QLineEdit(&dialog);planId->setObjectName("ownedRemotePlanId");planId->setMaxLength(64);planId->setPlaceholderText(tr("转移计划标识（64 位十六进制）"));layout->addWidget(planId);
    auto *recoveryRow=new QHBoxLayout;layout->addLayout(recoveryRow);
    auto *copy=new QPushButton(tr("复制核验标识"),&dialog);auto *recover=new QPushButton(tr("只读核验已有工作区"),&dialog);recover->setObjectName("ownedRemoteRecover");recoveryRow->addWidget(copy);recoveryRow->addWidget(recover);
    auto *status=plain(QString(),&dialog);status->setObjectName("ownedRemoteStatus");layout->addWidget(status,1);
    auto *nextUpstream=new QPushButton(tr("另行核对本地跟踪配置…"),&dialog);nextUpstream->setObjectName("ownedRemoteNextUpstream");layout->addWidget(nextUpstream);
    auto *copySource=new QPushButton(tr("复制受控普通源路径，关闭本窗口后在仓库入口打开"),&dialog);copySource->setObjectName("ownedFetchProfileCopySource");layout->addWidget(copySource);
    if(recoveryOnly){
        nextUpstream->hide();profile->hide();copySource->hide();create->hide();format->hide();prepare->hide();review->hide();consent->hide();confirm->hide();
        workspace->setText(prefillWorkspace);planId->setText(prefillPlan);
        dialog.setWindowTitle(tr("只读核验选中自有远端任务"));
    }
    auto *close=new QPushButton(tr("关闭"),&dialog);close->setDefault(true);layout->addWidget(close);
    for(auto *b:{choose,prepare,confirm,copy,recover,nextUpstream,copySource})b->setAutoDefault(false);
    quint64 requestId=0,generation=0,pendingId=0,pendingGeneration=0,planGeneration=0;
    enum Phase{Idle,HelloPrepare,HelloRecover,Prepare,Confirm,Recover};Phase phase=Idle;
    bool handshaken=false,submitted=false,offline=false,verifiedTransfer=false,openUpstream=false,profileSelected=false;std::optional<OwnedRemotePlan> plan;OwnedRemotePrepare input;OwnedRemoteRecheck recovery;
    auto idsValid=[&]{return idValid(workspace->text().toStdString())&&hex(planId->text().toStdString(),64);};
    auto refresh=[&]{
        const bool idle=phase==Idle&&!offline;
        choose->setEnabled(idle&&!handshaken&&!plan);format->setEnabled(idle&&!plan);create->setEnabled(idle&&!plan);profile->setEnabled(!recoveryOnly&&idle&&!plan);
        prepare->setEnabled(!recoveryOnly&&idle&&!plan&&create->isChecked()&&!gitPath->text().isEmpty());
        consent->setEnabled(!recoveryOnly&&idle&&plan&&!submitted&&handshaken);confirm->setEnabled(!recoveryOnly&&idle&&plan&&!submitted&&handshaken&&consent->isChecked());
        workspace->setReadOnly(recoveryOnly||!idle||plan.has_value());planId->setReadOnly(recoveryOnly||!idle||plan.has_value());
        copy->setEnabled(idsValid());recover->setEnabled(idle&&idsValid()&&!gitPath->text().isEmpty()&&(!plan||submitted));
        nextUpstream->setEnabled(!recoveryOnly&&idle&&verifiedTransfer&&idsValid()&&!profileSelected);copySource->setEnabled(!recoveryOnly&&idle&&verifiedTransfer&&idsValid()&&profileSelected);
    };
    auto send=[&](Request r,Phase p,quint64 gen){
        r.set_request_id(++requestId);r.set_generation(gen);pendingId=requestId;pendingGeneration=gen;phase=p;
        if(!core.send(r)){phase=Idle;offline=true;status->setText(tr("核心请求未完成。已发送的确认不自动重试；请保留核验标识。"));refresh();return false;}
        refresh();return true;
    };
    auto sendPrepare=[&]{Request r;if(profileSelected){auto *q=r.mutable_owned_fetch_profile();q->set_object_format(input.object_format());q->set_explicitly_create_owned(true);}else *r.mutable_owned_remote_prepare()=input;planGeneration=++generation;send(std::move(r),Prepare,planGeneration);};
    auto sendRecover=[&]{Request r;*r.mutable_owned_remote_recheck()=recovery;send(std::move(r),Recover,++generation);};
    auto sendHello=[&](Phase p){Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath->text().toStdString());send(std::move(r),p,++generation);};
    auto hello=[&](Phase p){phase=p;refresh();if(!core.ready())core.start();else sendHello(p);};
    QObject::connect(&core,&CoreClient::online,&dialog,[&]{if(phase==HelloPrepare||phase==HelloRecover)sendHello(phase);});
    QObject::connect(&core,&CoreClient::offline,&dialog,[&](const QString &message){
        phase=Idle;handshaken=false;offline=true;status->setText(message+tr("。不自动重放。若已确认，请保留标识并重新打开核验。"));refresh();
    });
    QObject::connect(&core,&CoreClient::response,&dialog,[&](const Response &r){
        if(phase==Idle||r.request_id()!=pendingId||r.generation()!=pendingGeneration)return;
        const auto finished=phase;phase=Idle;
        if(r.has_failure()){status->setText(QString::fromStdString(r.failure().message())+tr("。未证明转移成功；不会自动重试。"));refresh();return;}
        if(finished==HelloPrepare||finished==HelloRecover){
            if(!r.has_hello()||r.hello().major()!=1||!r.hello().read_only()){status->setText(tr("核心握手无效。"));refresh();return;}
            handshaken=true;if(finished==HelloPrepare)sendPrepare();else sendRecover();return;
        }
        if(finished==Prepare&&r.has_owned_remote_plan()){
            const auto &p=r.owned_remote_plan();const int len=input.object_format()=="sha256"?64:40;
            if(!idValid(p.workspace_id())||p.object_format()!=input.object_format()||p.plan_id().size()!=32||p.receipt_digest().size()!=32||p.challenge().size()!=32||
                !p.independent_receiver_verified()||!hex(p.candidate_oid(),len)||p.pack_bytes()==0||p.pack_bytes()>4*1024*1024){
                status->setText(tr("转移计划响应不一致；禁止确认。"));refresh();return;
            }
            plan=p;workspace->setText(QString::fromStdString(p.workspace_id()));planId->setText(QString::fromLatin1(toHex(p.plan_id())));
            review->setText(tr("工作区：%1\n计划：%2\n固定候选：%3\n对象包：%4 字节，独立接收与对象完整性核验通过。固定目标为生成裸库 main；目标初始不存在。")
                .arg(workspace->text(),planId->text(),QString::fromStdString(p.candidate_oid())).arg(p.pack_bytes()));
            status->setText(tr("尚未向生成接收库转移；必须另行确认。"));
        }else if((finished==Confirm||finished==Recover)&&r.has_owned_remote_status()){
            const auto &v=r.owned_remote_status();
            const auto expectedId=finished==Confirm&&plan?plan->workspace_id():recovery.workspace_id();
            const auto expectedPlan=finished==Confirm&&plan?plan->plan_id():recovery.plan_id();
            const auto len=int(v.candidate_oid().size());
            const bool valid=idValid(v.workspace_id())&&v.workspace_id()==expectedId&&v.plan_id()==expectedPlan&&v.plan_id().size()==32&&v.task_id()>0&&v.sequence()>0&&
                (len==40||len==64)&&hex(v.candidate_oid(),len)&&(!plan||v.candidate_oid()==plan->candidate_oid())&&
                (v.observed_remote_oid().empty()||hex(v.observed_remote_oid(),len))&&v.completed()!=v.unknown()&&!v.upstream_configured()&&
                (!v.completed()||(v.remote_read_verified()&&v.verified_source_unchanged()&&v.observed_remote_oid()==v.candidate_oid()));
            if(!valid){status->setText(tr("回执未核实；请保留工作区和计划标识，不重试。"));refresh();return;}
            if(audit)audit->ownedRemoteObserved(v);
            verifiedTransfer=v.completed();
            status->setText(tr("任务 %1 · 记录序号 %2\n%3\n%4\n%5")
                .arg(v.task_id()).arg(v.sequence())
                .arg(v.completed()?tr("实际生成裸库对象与目标引用已核验，源仓库未变更。"):tr("结果未知或目标已变化；不会重放转移。"))
                .arg(v.observed_remote_oid().empty()?tr("未核实目标尖端"):tr("观测到的目标：%1").arg(QString::fromStdString(v.observed_remote_oid())))
                .arg(tr("未设置上游。")));
        }else status->setText(tr("收到不匹配响应；不会自动重试。"));
        refresh();
    });
    QObject::connect(choose,&QPushButton::clicked,&dialog,[&]{const auto p=QFileDialog::getOpenFileName(&dialog,tr("选择可信 Git 可执行文件"),gitPath->text());if(!p.isEmpty())gitPath->setText(QFileInfo(p).canonicalFilePath());refresh();});
    QObject::connect(create,&QCheckBox::toggled,&dialog,refresh);QObject::connect(consent,&QCheckBox::toggled,&dialog,refresh);QObject::connect(workspace,&QLineEdit::textChanged,&dialog,refresh);QObject::connect(planId,&QLineEdit::textChanged,&dialog,refresh);
    auto trust=[&]{QMessageBox c(QMessageBox::Question,tr("确认可信 Git"),tr("只使用所选 Git。核心将检查安装期 executable 摘要；不会打开普通仓库或联网。"),QMessageBox::Yes|QMessageBox::No,&dialog);c.setDefaultButton(QMessageBox::No);return c.exec()==QMessageBox::Yes;};
    QObject::connect(prepare,&QPushButton::clicked,&dialog,[&]{
        if(!prepare->isEnabled()||!trust())return;
        input.set_object_format(format->currentText().toStdString());input.set_explicitly_create_owned(true);profileSelected=profile->isChecked();
        status->setText(tr("生成源、独立校验和空接收库，未转移。"));if(handshaken)sendPrepare();else hello(HelloPrepare);
    });
    QObject::connect(confirm,&QPushButton::clicked,&dialog,[&]{
        if(!confirm->isEnabled()||!plan)return;
        QMessageBox c(QMessageBox::Question,tr("最终确认自有本地转移"),tr("只转移已独立核验的对象包到本次生成的裸仓库，且仅在目标引用不存在时建立它。不会联网或修改普通仓库。"),QMessageBox::Yes|QMessageBox::No,&dialog);
        c.setDefaultButton(QMessageBox::No);if(c.exec()!=QMessageBox::Yes)return;
        Request r;auto *q=r.mutable_owned_remote_confirm();q->set_workspace_id(plan->workspace_id());q->set_plan_id(plan->plan_id());q->set_receipt_digest(plan->receipt_digest());q->set_challenge(plan->challenge());q->set_explicitly_confirmed(true);submitted=true;
        if(audit)audit->ownedRemoteSubmitted(workspace->text(),planId->text(),QString::fromStdString(plan->candidate_oid()));
        status->setText(tr("确认已发送。关闭窗口不代表回滚；请保留核验标识。"));send(std::move(r),Confirm,planGeneration);
    });
    QObject::connect(copySource,&QPushButton::clicked,&dialog,[&]{if(copySource->isEnabled())QApplication::clipboard()->setText("/tmp/gitdock-owned-remote-"+workspace->text()+"/source");});
    QObject::connect(copy,&QPushButton::clicked,&dialog,[&]{if(idsValid())QApplication::clipboard()->setText(workspace->text()+"\n"+planId->text());});
    QObject::connect(recover,&QPushButton::clicked,&dialog,[&]{
        if(!recover->isEnabled()||(!handshaken&&!trust()))return;
        recovery.set_workspace_id(workspace->text().toStdString());recovery.set_plan_id(QByteArray::fromHex(planId->text().toLatin1()).toStdString());
        if(handshaken)sendRecover();else hello(HelloRecover);
    });
    QObject::connect(nextUpstream,&QPushButton::clicked,&dialog,[&]{if(nextUpstream->isEnabled()){openUpstream=true;dialog.accept();}});
    QObject::connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);refresh();dialog.exec();
    QObject::disconnect(&core,nullptr,&dialog,nullptr);core.closeSession();
    if(openUpstream&&parent){
        const auto exe=gitPath->text(),id=workspace->text(),base=planId->text();
        // The callback runs only after this dialog/core destructor releases
        // the durable Store lock. No implicit configure action is issued.
        QTimer::singleShot(0,parent,[parent,exe,id,base]{showOwnedUpstreamDialog(parent,exe,id,base);});
    }
}
