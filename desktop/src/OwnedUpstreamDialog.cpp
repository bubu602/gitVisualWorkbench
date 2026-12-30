#include "OwnedUpstreamDialog.h"
#include "CoreClient.h"
#include <QApplication>
#include <QCheckBox>
#include <QClipboard>
#include <QDialog>
#include <QFileDialog>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPushButton>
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
void showOwnedUpstreamDialog(QWidget *parent,const QString &gitExecutableHint,const QString &workspaceHint,const QString &remotePlanHint){
    QDialog dialog(parent);dialog.setWindowTitle(tr("应用自有本地跟踪 · 独立配置与核验"));dialog.resize(800,650);
    CoreClient core(&dialog);auto *layout=new QVBoxLayout(&dialog);
    layout->addWidget(plain(tr("只能使用已完成、已核验的应用自有本地转移标识。仅为固定生成源配置 owned/main 跟踪关系，不再向接收库转移对象或写入其引用，不修改普通仓库，不联网。未观察到服务器认证或保护规则；不提供远程登录、强推或服务器保护策略修改。"),&dialog));
    auto *gitRow=new QHBoxLayout;layout->addLayout(gitRow);auto *gitPath=new QLineEdit(gitExecutableHint,&dialog);gitPath->setReadOnly(true);
    auto *choose=new QPushButton(tr("选择可信 Git…"),&dialog);gitRow->addWidget(gitPath,1);gitRow->addWidget(choose);
    auto *workspace=new QLineEdit(workspaceHint,&dialog);workspace->setObjectName("ownedUpstreamWorkspace");workspace->setMaxLength(16);workspace->setPlaceholderText(tr("生成工作区标识"));layout->addWidget(workspace);
    auto *remoteId=new QLineEdit(remotePlanHint,&dialog);remoteId->setObjectName("ownedUpstreamRemoteId");remoteId->setMaxLength(64);remoteId->setPlaceholderText(tr("原已完成转移计划标识（64 位十六进制）"));layout->addWidget(remoteId);
    auto *reviewConsent=new QCheckBox(tr("核对实际接收尖端，独立生成本地配置备份与修改计划"),&dialog);reviewConsent->setObjectName("ownedUpstreamReviewConsent");layout->addWidget(reviewConsent);
    auto *prepare=new QPushButton(tr("生成本地跟踪配置复核"),&dialog);prepare->setObjectName("ownedUpstreamPrepare");layout->addWidget(prepare);
    auto *review=plain(tr("尚未核对配置。"),&dialog);review->setObjectName("ownedUpstreamReview");layout->addWidget(review);
    auto *consent=new QCheckBox(tr("仅确认固定本地跟踪引用及仓库配置变更；不重放转移"),&dialog);consent->setObjectName("ownedUpstreamConsent");layout->addWidget(consent);
    auto *confirm=new QPushButton(tr("确认设置自有本地跟踪"),&dialog);confirm->setObjectName("ownedUpstreamConfirm");layout->addWidget(confirm);
    auto *upstreamId=new QLineEdit(&dialog);upstreamId->setObjectName("ownedUpstreamPlanId");upstreamId->setMaxLength(64);upstreamId->setPlaceholderText(tr("本地跟踪配置计划标识（64 位十六进制）"));layout->addWidget(upstreamId);
    auto *recoverRow=new QHBoxLayout;layout->addLayout(recoverRow);
    auto *copy=new QPushButton(tr("复制核验标识"),&dialog);auto *recover=new QPushButton(tr("只读核验本地跟踪"),&dialog);recover->setObjectName("ownedUpstreamRecover");recoverRow->addWidget(copy);recoverRow->addWidget(recover);
    auto *status=plain(QString(),&dialog);status->setObjectName("ownedUpstreamStatus");layout->addWidget(status,1);
    auto *close=new QPushButton(tr("关闭"),&dialog);close->setDefault(true);layout->addWidget(close);
    for(auto *b:{choose,prepare,confirm,copy,recover})b->setAutoDefault(false);
    quint64 requestId=0,generation=0,pendingId=0,pendingGeneration=0,planGeneration=0;
    enum Phase{Idle,HelloPrepare,HelloRecover,Prepare,Confirm,Recover};Phase phase=Idle;
    bool handshaken=false,submitted=false,offline=false;std::optional<OwnedUpstreamPlan> plan;OwnedUpstreamPrepare input;OwnedUpstreamRecheck recovery;
    auto baseValid=[&]{return idValid(workspace->text().toStdString())&&hex(remoteId->text().toStdString(),64);};
    auto idsValid=[&]{return baseValid()&&hex(upstreamId->text().toStdString(),64);};
    auto refresh=[&]{
        const bool idle=phase==Idle&&!offline;
        choose->setEnabled(idle&&!handshaken&&!plan);workspace->setReadOnly(!idle||plan.has_value());remoteId->setReadOnly(!idle||plan.has_value());reviewConsent->setEnabled(idle&&!plan);
        prepare->setEnabled(idle&&!plan&&baseValid()&&reviewConsent->isChecked()&&!gitPath->text().isEmpty());
        consent->setEnabled(idle&&plan&&!submitted&&handshaken);confirm->setEnabled(idle&&plan&&!submitted&&handshaken&&consent->isChecked());
        upstreamId->setReadOnly(!idle||plan.has_value());copy->setEnabled(idsValid());recover->setEnabled(idle&&idsValid()&&!gitPath->text().isEmpty()&&(!plan||submitted));
    };
    auto send=[&](Request r,Phase p,quint64 gen){
        r.set_request_id(++requestId);r.set_generation(gen);pendingId=requestId;pendingGeneration=gen;phase=p;
        if(!core.send(r)){phase=Idle;offline=true;status->setText(tr("请求未完成，不重试；请保留标识并重新打开核验。"));refresh();return false;}refresh();return true;
    };
    auto sendPrepare=[&]{Request r;*r.mutable_owned_upstream_prepare()=input;planGeneration=++generation;send(std::move(r),Prepare,planGeneration);};
    auto sendRecover=[&]{Request r;*r.mutable_owned_upstream_recheck()=recovery;send(std::move(r),Recover,++generation);};
    auto sendHello=[&](Phase p){Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath->text().toStdString());send(std::move(r),p,++generation);};
    auto hello=[&](Phase p){phase=p;refresh();if(!core.ready())core.start();else sendHello(p);};
    QObject::connect(&core,&CoreClient::online,&dialog,[&]{if(phase==HelloPrepare||phase==HelloRecover)sendHello(phase);});
    QObject::connect(&core,&CoreClient::offline,&dialog,[&](const QString &message){phase=Idle;handshaken=false;offline=true;status->setText(message+tr("。不自动重放，请重新打开核验。"));refresh();});
    QObject::connect(&core,&CoreClient::response,&dialog,[&](const Response &r){
        if(phase==Idle||r.request_id()!=pendingId||r.generation()!=pendingGeneration)return;
        const auto finished=phase;phase=Idle;
        if(r.has_failure()){status->setText(QString::fromStdString(r.failure().message())+tr("。未证明跟踪配置完成；不会自动重试。"));refresh();return;}
        if(finished==HelloPrepare||finished==HelloRecover){
            if(!r.has_hello()||r.hello().major()!=1||!r.hello().read_only()){status->setText(tr("核心握手无效。"));refresh();return;}
            handshaken=true;if(finished==HelloPrepare)sendPrepare();else sendRecover();return;
        }
        if(finished==Prepare&&r.has_owned_upstream_plan()){
            const auto &p=r.owned_upstream_plan();const auto len=int(p.candidate_oid().size());
            if(p.workspace_id()!=input.workspace_id()||p.remote_plan_id()!=input.remote_plan_id()||p.plan_id().size()!=32||p.receipt_digest().size()!=32||p.challenge().size()!=32||
                !p.exact_old_config_backed_up()||(len!=40&&len!=64)||!hex(p.candidate_oid(),len)||p.tracking_ref()!="refs/remotes/owned/main"){
                status->setText(tr("配置复核响应不一致；禁止确认。"));refresh();return;}
            plan=p;upstreamId->setText(QString::fromLatin1(toHex(p.plan_id())));
            review->setText(tr("配置计划：%1\n已核对接收尖端：%2\n固定本地跟踪引用：%3\n已持久保存确切旧配置；只追加生成的本地 owned/main 配置。")
                .arg(upstreamId->text(),QString::fromStdString(p.candidate_oid()),QString::fromStdString(p.tracking_ref())));
            status->setText(tr("尚未设置跟踪；需独立确认。"));
        }else if((finished==Confirm||finished==Recover)&&r.has_owned_upstream_status()){
            const auto &v=r.owned_upstream_status();const auto ws=finished==Confirm&&plan?plan->workspace_id():recovery.workspace_id();
            const auto base=finished==Confirm&&plan?plan->remote_plan_id():recovery.remote_plan_id();const auto key=finished==Confirm&&plan?plan->plan_id():recovery.plan_id();
            int len=int(v.candidate_oid().size());
            const bool valid=v.workspace_id()==ws&&v.remote_plan_id()==base&&v.plan_id()==key&&v.task_id()>0&&v.sequence()>0&&(len==40||len==64)&&hex(v.candidate_oid(),len)&&
                (!plan||v.candidate_oid()==plan->candidate_oid())&&v.completed()!=v.unknown()&&
                (v.observed_receiver_oid().empty()||hex(v.observed_receiver_oid(),len))&&(v.observed_tracking_oid().empty()||hex(v.observed_tracking_oid(),len))&&
                (!v.completed()||(v.config_verified()&&v.binding_verified()&&v.source_other_bytes_unchanged()&&v.counts_verified()&&v.ahead()==0&&v.behind()==0&&v.observed_receiver_oid()==v.candidate_oid()&&v.observed_tracking_oid()==v.candidate_oid()));
            if(!valid){status->setText(tr("回执未核实，保留标识并重新核验。"));refresh();return;}
            status->setText(tr("任务 %1 · 序号 %2\n%3\n配置：%4；本地跟踪尖端：%5\n%6")
                .arg(v.task_id()).arg(v.sequence()).arg(v.completed()?tr("已实际核验本地上游绑定；领先 0 / 落后 0。"):tr("结果未知、部分完成或已变化；不会重放。"))
                .arg(v.config_verified()?tr("已核对"):tr("未核实")).arg(v.observed_tracking_oid().empty()?tr("未核实"):QString::fromStdString(v.observed_tracking_oid()))
                .arg(v.source_other_bytes_unchanged()?tr("源仓库其他内容未变更。"):tr("源仓库其他内容未获验证。")));
        }else status->setText(tr("收到不匹配响应；不会自动重试。"));
        refresh();
    });
    auto trust=[&]{QMessageBox c(QMessageBox::Question,tr("确认可信 Git"),tr("只核对指定的应用自有生成工作区，本机安装期 Git pin 必须匹配。"),QMessageBox::Yes|QMessageBox::No,&dialog);c.setDefaultButton(QMessageBox::No);return c.exec()==QMessageBox::Yes;};
    QObject::connect(choose,&QPushButton::clicked,&dialog,[&]{const auto p=QFileDialog::getOpenFileName(&dialog,tr("选择可信 Git 可执行文件"),gitPath->text());if(!p.isEmpty())gitPath->setText(QFileInfo(p).canonicalFilePath());refresh();});
    QObject::connect(reviewConsent,&QCheckBox::toggled,&dialog,refresh);QObject::connect(consent,&QCheckBox::toggled,&dialog,refresh);
    for(auto *e:{workspace,remoteId,upstreamId})QObject::connect(e,&QLineEdit::textChanged,&dialog,refresh);
    QObject::connect(prepare,&QPushButton::clicked,&dialog,[&]{if(!prepare->isEnabled()||(!handshaken&&!trust()))return;
        input.set_workspace_id(workspace->text().toStdString());input.set_remote_plan_id(QByteArray::fromHex(remoteId->text().toLatin1()).toStdString());input.set_explicitly_review(true);
        status->setText(tr("只读核对当前尖端并持久保存旧配置；尚未修改。"));if(handshaken)sendPrepare();else hello(HelloPrepare);
    });
    QObject::connect(confirm,&QPushButton::clicked,&dialog,[&]{if(!confirm->isEnabled()||!plan)return;
        QMessageBox c(QMessageBox::Question,tr("最终确认自有本地跟踪"),tr("仅建立固定生成跟踪引用并按旧值 CAS 更新自有仓库的配置。不会再次转移到接收库。"),QMessageBox::Yes|QMessageBox::No,&dialog);
        c.setDefaultButton(QMessageBox::No);if(c.exec()!=QMessageBox::Yes)return;
        Request r;auto *q=r.mutable_owned_upstream_confirm();q->set_workspace_id(plan->workspace_id());q->set_remote_plan_id(plan->remote_plan_id());q->set_plan_id(plan->plan_id());q->set_receipt_digest(plan->receipt_digest());q->set_challenge(plan->challenge());q->set_explicitly_confirmed(true);
        submitted=true;status->setText(tr("确认已发送；关闭不代表回滚，请保留核验标识。"));send(std::move(r),Confirm,planGeneration);
    });
    QObject::connect(copy,&QPushButton::clicked,&dialog,[&]{if(idsValid())QApplication::clipboard()->setText(workspace->text()+"\n"+remoteId->text()+"\n"+upstreamId->text());});
    QObject::connect(recover,&QPushButton::clicked,&dialog,[&]{if(!recover->isEnabled()||(!handshaken&&!trust()))return;
        recovery.set_workspace_id(workspace->text().toStdString());recovery.set_remote_plan_id(QByteArray::fromHex(remoteId->text().toLatin1()).toStdString());recovery.set_plan_id(QByteArray::fromHex(upstreamId->text().toLatin1()).toStdString());
        if(handshaken)sendRecover();else hello(HelloRecover);
    });
    QObject::connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);refresh();dialog.exec();
    QObject::disconnect(&core,nullptr,&dialog,nullptr);core.closeSession();
}
