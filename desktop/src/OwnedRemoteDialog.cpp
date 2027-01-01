#include "OwnedRemoteDialog.h"
#include "OwnedUpstreamDialog.h"
#include "CoreClient.h"
#include "TaskAudit.h"
#include <QApplication>
#include <QCheckBox>
#include <QClipboard>
#include <QComboBox>
#include <QDialog>
#include <QDateTime>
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
    auto *nativeResult=new QPushButton(tr("核对实时远程结果"),&dialog);nativeResult->setObjectName("ownedRemoteResultQuery");recoveryRow->addWidget(nativeResult);
    auto *protectedReview=new QPushButton(tr("实际差异与本地保护规则复核…"),&dialog);protectedReview->setObjectName("ownedRemoteProtectedReview");layout->addWidget(protectedReview);
    auto *status=plain(QString(),&dialog);status->setObjectName("ownedRemoteStatus");layout->addWidget(status,1);
    auto *nextUpstream=new QPushButton(tr("另行核对本地跟踪配置…"),&dialog);nextUpstream->setObjectName("ownedRemoteNextUpstream");layout->addWidget(nextUpstream);
    auto *copySource=new QPushButton(tr("复制受控普通源路径，关闭本窗口后在仓库入口打开"),&dialog);copySource->setObjectName("ownedFetchProfileCopySource");layout->addWidget(copySource);
    if(recoveryOnly){
        nextUpstream->hide();profile->hide();copySource->hide();create->hide();format->hide();prepare->hide();review->hide();consent->hide();confirm->hide();
        workspace->setText(prefillWorkspace);planId->setText(prefillPlan);
        dialog.setWindowTitle(tr("只读核验选中自有远端任务"));
    }
    auto *close=new QPushButton(tr("关闭"),&dialog);close->setDefault(true);layout->addWidget(close);
    for(auto *b:{choose,prepare,confirm,copy,recover,nativeResult,protectedReview,nextUpstream,copySource})b->setAutoDefault(false);
    quint64 requestId=0,generation=0,pendingId=0,pendingGeneration=0,planGeneration=0,targetEpoch=0,resultEpoch=0;
    enum Phase{Idle,HelloPrepare,HelloRecover,HelloResult,Prepare,Confirm,Recover,RemoteQuery,ProtectedReview};Phase phase=Idle;
    bool handshaken=false,submitted=false,offline=false,verifiedTransfer=false,openUpstream=false,profileSelected=false;std::optional<OwnedRemotePlan> plan;OwnedRemotePrepare input;OwnedRemoteRecheck recovery;OwnedRemoteResultQuery resultQuery;OwnedProtectedReviewQuery protectedQuery;std::optional<OwnedRemoteResultObservation> lastResult;
    auto idsValid=[&]{return idValid(workspace->text().toStdString())&&hex(planId->text().toStdString(),64);};
    auto resultCurrent=[&]{return resultQuery.explicitly_read()&&resultEpoch==targetEpoch&&idsValid()&&
        resultQuery.workspace_id()==workspace->text().toStdString()&&resultQuery.plan_id()==QByteArray::fromHex(planId->text().toLatin1()).toStdString();};
    auto refresh=[&]{
        const bool idle=phase==Idle&&!offline;
        choose->setEnabled(idle&&!handshaken&&!plan);format->setEnabled(idle&&!plan);create->setEnabled(idle&&!plan);profile->setEnabled(!recoveryOnly&&idle&&!plan);
        prepare->setEnabled(!recoveryOnly&&idle&&!plan&&create->isChecked()&&!gitPath->text().isEmpty());
        consent->setEnabled(!recoveryOnly&&idle&&plan&&!submitted&&handshaken);confirm->setEnabled(!recoveryOnly&&idle&&plan&&!submitted&&handshaken&&consent->isChecked());
        // Only the general manual readback target may be edited during
        // a read-only query/handshake. Selected audit recovery and actual
        // generated transfer plans stay locked; no writing phase changes.
        const bool editable=!recoveryOnly&&!plan&&!offline&&(idle||phase==HelloResult||phase==RemoteQuery);
        workspace->setReadOnly(!editable);planId->setReadOnly(!editable);
        copy->setEnabled(idsValid());recover->setEnabled(idle&&idsValid()&&!gitPath->text().isEmpty()&&(!plan||submitted));nativeResult->setEnabled(recover->isEnabled());
        protectedReview->setEnabled(idle&&handshaken&&lastResult&&lastResult->state()==OWNED_REMOTE_RESULT_STATE_CHANGED&&
            lastResult->workspace_id()==workspace->text().toStdString()&&lastResult->plan_id()==QByteArray::fromHex(planId->text().toLatin1()).toStdString());
        nextUpstream->setEnabled(!recoveryOnly&&idle&&verifiedTransfer&&idsValid()&&!profileSelected);copySource->setEnabled(!recoveryOnly&&idle&&verifiedTransfer&&idsValid()&&profileSelected);
    };
    auto invalidateInspection=[&](Phase p){if(!audit)return;std::string id,token;
        if(p==RemoteQuery||p==HelloResult){id=resultQuery.workspace_id();token=resultQuery.plan_id();}
        else if(p==ProtectedReview){id=protectedQuery.workspace_id();token=protectedQuery.plan_id();}
        else if(p==Recover||p==HelloRecover){id=recovery.workspace_id();token=recovery.plan_id();}
        else return;
        audit->invalidateOwnedInspection(QString::fromStdString(id),QString::fromLatin1(toHex(token)));
    };
    auto send=[&](Request r,Phase p,quint64 gen){
        r.set_request_id(++requestId);r.set_generation(gen);pendingId=requestId;pendingGeneration=gen;phase=p;
        if(!core.send(r)){invalidateInspection(p);phase=Idle;offline=true;status->setText(tr("核心请求未完成。已发送的确认不自动重试；请保留核验标识。"));refresh();return false;}
        refresh();return true;
    };
    auto sendPrepare=[&]{Request r;if(profileSelected){auto *q=r.mutable_owned_fetch_profile();q->set_object_format(input.object_format());q->set_explicitly_create_owned(true);}else *r.mutable_owned_remote_prepare()=input;planGeneration=++generation;send(std::move(r),Prepare,planGeneration);};
    auto sendRecover=[&]{Request r;*r.mutable_owned_remote_recheck()=recovery;send(std::move(r),Recover,++generation);};
    auto sendResult=[&]{
        if(!resultCurrent()){phase=Idle;verifiedTransfer=false;lastResult.reset();
            status->setText(tr("原查询选择已失效；当前选择的远程状态未知，请另行核验。"));refresh();return;}
        invalidateInspection(RemoteQuery);Request r;*r.mutable_owned_remote_result_query()=resultQuery;send(std::move(r),RemoteQuery,++generation);};
    auto sendHello=[&](Phase p){Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath->text().toStdString());send(std::move(r),p,++generation);};
    auto hello=[&](Phase p){phase=p;refresh();if(!core.ready())core.start();else sendHello(p);};
    QObject::connect(&dialog,&QDialog::finished,&dialog,[&](int){if((phase!=HelloResult&&phase!=RemoteQuery)||resultCurrent())invalidateInspection(phase);});
    QObject::connect(&core,&CoreClient::online,&dialog,[&]{if(phase==HelloPrepare||phase==HelloRecover||phase==HelloResult)sendHello(phase);});
    QObject::connect(&core,&CoreClient::offline,&dialog,[&](const QString &message){
        const bool retired=(phase==HelloResult||phase==RemoteQuery)&&!resultCurrent();
        if(!retired)invalidateInspection(phase);phase=Idle;handshaken=false;offline=true;
        if(retired){verifiedTransfer=false;lastResult.reset();status->setText(tr("核心已离线；当前选择的远程状态未知。请重新打开并另行核验，不重放。"));}
        else status->setText(message+tr("。不自动重放。若已确认，请保留标识并重新打开核验。"));refresh();
    });
    QObject::connect(&core,&CoreClient::response,&dialog,[&](const Response &r){
        if(phase==Idle||r.request_id()!=pendingId||r.generation()!=pendingGeneration)return;
        const auto finished=phase;phase=Idle;
        if((finished==HelloResult||finished==RemoteQuery)&&!resultCurrent()){
            // Do not rebind an old terminal to the edited fields, including
            // A→B→A. A sent query already invalidated its own previous
            // inspection at dispatch; never erase a distinct later audit
            // observation or publish this stale one.
            verifiedTransfer=false;lastResult.reset();
            if(finished==HelloResult&&r.has_hello()&&r.hello().major()==1&&r.hello().read_only())handshaken=true;
            status->setText(tr("原只读查询已结束或未发起；当前选择的远程状态未知，请另行核验。"));refresh();return;
        }
        if(r.has_failure()){invalidateInspection(finished);if(finished==RemoteQuery||finished==HelloResult||finished==ProtectedReview){verifiedTransfer=false;lastResult.reset();}status->setText(QString::fromStdString(r.failure().message())+tr("。未证明转移成功；不会自动重试。"));refresh();return;}
        if(finished==HelloPrepare||finished==HelloRecover||finished==HelloResult){
            if(!r.has_hello()||r.hello().major()!=1||!r.hello().read_only()){invalidateInspection(finished);status->setText(tr("核心握手无效。"));refresh();return;}
            handshaken=true;if(finished==HelloPrepare)sendPrepare();else if(finished==HelloResult)sendResult();else sendRecover();return;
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
        }else if(finished==RemoteQuery&&r.has_owned_remote_result_observation()){
            const auto &v=r.owned_remote_result_observation();const auto len=v.object_format()=="sha256"?64:v.object_format()=="sha1"?40:0;
            auto oid=[&](const std::string &id){return len>0&&hex(id,len)&&id.find_first_not_of('0')!=std::string::npos;};
            const bool match=v.state()==OWNED_REMOTE_RESULT_STATE_MATCH,absent=v.state()==OWNED_REMOTE_RESULT_STATE_ABSENT,
                changed=v.state()==OWNED_REMOTE_RESULT_STATE_CHANGED,unknown=v.state()==OWNED_REMOTE_RESULT_STATE_UNKNOWN;
            const bool valid=v.workspace_id()==resultQuery.workspace_id()&&v.plan_id()==resultQuery.plan_id()&&idValid(v.workspace_id())&&v.plan_id().size()==32&&v.task_id()>0&&v.sequence()>0&&
                v.target_ref()=="refs/heads/main"&&oid(v.expected_oid())&&(!plan||v.expected_oid()==plan->candidate_oid())&&v.queried_unix_ms()>0&&
                !v.network_used()&&!v.remote_write_performed()&&!v.replay_performed()&&
                ((match&&v.native_read_verified()&&v.observed_oid()==v.expected_oid())||
                 (changed&&v.native_read_verified()&&oid(v.observed_oid())&&v.observed_oid()!=v.expected_oid())||
                 (absent&&v.native_read_verified()&&v.observed_oid().empty())||
                 (unknown&&!v.native_read_verified()&&v.observed_oid().empty()));
            if(!valid){invalidateInspection(finished);verifiedTransfer=false;status->setText(tr("远程查询证据不一致；保持未知，不重放。"));refresh();return;}
            if(!match)verifiedTransfer=false;lastResult=v;if(audit)audit->ownedRemoteResultObserved(v);
            const auto decision=match?tr("目标实际指向期望提交。可另行核验已有任务收据，再进入上游核对；不再次发送。"):
                changed?tr("目标实际已变化。请返回差异复核，不覆盖推送。"):
                absent?tr("已明确核实目标引用不存在。返回发布复核，不自动重新发送。"):
                tr("未取得可信远程结果，保持未知。可稍后再查询；不重放。");
            status->setText(tr("实际只读远程查询 · %1 UTC\n任务 %2 · 序号 %3（未改变）\n目标 refs/heads/main（受控本地接收器）\n期望：%4\n观测：%5\n%6\n未联网、未写入远端、未重放。")
                .arg(QDateTime::fromMSecsSinceEpoch(v.queried_unix_ms(),Qt::UTC).toString("yyyy-MM-dd HH:mm:ss")).arg(v.task_id()).arg(v.sequence())
                .arg(QString::fromStdString(v.expected_oid()),v.observed_oid().empty()?absent?tr("明确不存在"):tr("未核实"):QString::fromStdString(v.observed_oid()),decision));
        }else if(finished==ProtectedReview&&r.has_owned_protected_review_observation()){
            const auto &v=r.owned_protected_review_observation();const auto len=v.object_format()=="sha256"?64:v.object_format()=="sha1"?40:0;
            const bool valid=lastResult&&lastResult->state()==OWNED_REMOTE_RESULT_STATE_CHANGED&&v.plan_id()==protectedQuery.plan_id()&&v.workspace_id()==protectedQuery.workspace_id()&&
                v.task_id()==lastResult->task_id()&&v.sequence()==lastResult->sequence()&&v.object_format()==lastResult->object_format()&&v.target_ref()=="refs/heads/main"&&
                len>0&&hex(v.expected_oid(),len)&&hex(v.observed_remote_oid(),len)&&v.expected_oid()==lastResult->expected_oid()&&v.observed_remote_oid()==protectedQuery.reviewed_remote_oid()&&
                v.remote_only_commits()>0&&v.remote_only_commits()<=100000&&v.candidate_only_commits()<=100000&&v.actual_non_fast_forward_verified()&&v.generated_policy_rejected()&&
                v.sanitized_rejection()=="non-fast-forward"&&v.new_branch_preview()=="refs/heads/gitdock-review"&&v.new_branch_absent_verified()&&v.enrolled_source_unchanged()&&
                v.enrolled_receiver_unchanged()&&v.task_unchanged()&&!v.external_policy_verified()&&!v.remote_write_performed()&&!v.network_used();
            if(!valid){invalidateInspection(finished);lastResult.reset();verifiedTransfer=false;status->setText(tr("差异及保护复核证据不一致；未授权任何写入。"));refresh();return;}
            if(audit)audit->ownedRemotePolicyObserved(v);
            status->setText(tr("实际登记目标的历史差异：远端独有 %1，本地候选独有 %2。当前直接发布非快进。\n期望：%3\n观测：%4\n实际独立临时接收库的生成禁止非快进规则拒绝：non-fast-forward。\n这不是目标服务器的保护规则证明。原登记源、远端与任务均未变更。\n替代分支预览：refs/heads/gitdock-review（实际登记目标当前不存在）；未创建、未切换、未发送。")
                .arg(v.remote_only_commits()).arg(v.candidate_only_commits()).arg(QString::fromStdString(v.expected_oid()),QString::fromStdString(v.observed_remote_oid())));
        }else if((finished==Confirm||finished==Recover)&&r.has_owned_remote_status()){
            const auto &v=r.owned_remote_status();
            const auto expectedId=finished==Confirm&&plan?plan->workspace_id():recovery.workspace_id();
            const auto expectedPlan=finished==Confirm&&plan?plan->plan_id():recovery.plan_id();
            const auto len=int(v.candidate_oid().size());
            const bool valid=idValid(v.workspace_id())&&v.workspace_id()==expectedId&&v.plan_id()==expectedPlan&&v.plan_id().size()==32&&v.task_id()>0&&v.sequence()>0&&
                (len==40||len==64)&&hex(v.candidate_oid(),len)&&(!plan||v.candidate_oid()==plan->candidate_oid())&&
                (v.observed_remote_oid().empty()||hex(v.observed_remote_oid(),len))&&v.completed()!=v.unknown()&&!v.upstream_configured()&&
                (!v.completed()||(v.remote_read_verified()&&v.verified_source_unchanged()&&v.observed_remote_oid()==v.candidate_oid()));
            if(!valid){invalidateInspection(finished);status->setText(tr("回执未核实；请保留工作区和计划标识，不重试。"));refresh();return;}
            if(audit)audit->ownedRemoteObserved(v);
            verifiedTransfer=v.completed();
            status->setText(tr("任务 %1 · 记录序号 %2\n%3\n%4\n%5")
                .arg(v.task_id()).arg(v.sequence())
                .arg(v.completed()?tr("实际生成裸库对象与目标引用已核验，源仓库未变更。"):tr("结果未知或目标已变化；不会重放转移。"))
                .arg(v.observed_remote_oid().empty()?tr("未核实目标尖端"):tr("观测到的目标：%1").arg(QString::fromStdString(v.observed_remote_oid())))
                .arg(tr("未设置上游。")));
        }else{invalidateInspection(finished);status->setText(tr("收到不匹配响应；不会自动重试。"));}
        refresh();
    });
    QObject::connect(choose,&QPushButton::clicked,&dialog,[&]{const auto p=QFileDialog::getOpenFileName(&dialog,tr("选择可信 Git 可执行文件"),gitPath->text());if(!p.isEmpty())gitPath->setText(QFileInfo(p).canonicalFilePath());refresh();});
    QObject::connect(create,&QCheckBox::toggled,&dialog,refresh);QObject::connect(consent,&QCheckBox::toggled,&dialog,refresh);
    auto targetChanged=[&]{
        ++targetEpoch;verifiedTransfer=false;lastResult.reset();
        if(!recoveryOnly&&!plan)status->setText((phase==HelloResult||phase==RemoteQuery)?
            tr("核验目标已改变；原只读查询正在结束，当前选择的远程状态未知。请另行核验。"):
            tr("核验目标已改变；当前选择的远程状态未知。请另行核验。"));
        refresh();
    };
    QObject::connect(workspace,&QLineEdit::textChanged,&dialog,targetChanged);QObject::connect(planId,&QLineEdit::textChanged,&dialog,targetChanged);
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
    QObject::connect(nativeResult,&QPushButton::clicked,&dialog,[&]{
        if(!nativeResult->isEnabled())return;
        const auto selectedWorkspace=workspace->text(),selectedPlan=planId->text();const auto selectedEpoch=targetEpoch;
        auto sameSelection=[&]{return phase==Idle&&!offline&&nativeResult->isEnabled()&&idsValid()&&targetEpoch==selectedEpoch&&
            workspace->text()==selectedWorkspace&&planId->text()==selectedPlan;};
        if((!handshaken&&!trust())||!sameSelection())return;
        const auto consent=QMessageBox::question(&dialog,tr("确认实时只读查询"),tr("仅查询所选任务登记的本地接收器固定 main。\n工作区：%1\n计划：%2\n不会写入、联网或重放转移。").arg(selectedWorkspace,selectedPlan),QMessageBox::Yes|QMessageBox::No,QMessageBox::No);
        if(consent!=QMessageBox::Yes||!sameSelection())return;
        resultEpoch=selectedEpoch;resultQuery.set_workspace_id(selectedWorkspace.toStdString());resultQuery.set_plan_id(QByteArray::fromHex(selectedPlan.toLatin1()).toStdString());resultQuery.set_explicitly_read(true);
        lastResult.reset();status->setText(tr("正在实际读取固定远端引用；不会重放。"));
        if(handshaken)sendResult();else hello(HelloResult);
    });
    QObject::connect(protectedReview,&QPushButton::clicked,&dialog,[&]{
        if(!protectedReview->isEnabled()||!lastResult)return;
        const auto consent=QMessageBox::question(&dialog,tr("明确复核实际历史及临时保护规则"),tr("仅复制实际固定候选和当前目标对象到独立临时接收库，验证历史差异和生成禁止非快进规则。登记源、目标和任务不会更改，也不证明目标服务器实际规则。"),QMessageBox::Yes|QMessageBox::No,QMessageBox::No);
        if(consent!=QMessageBox::Yes)return;
        protectedQuery.set_workspace_id(lastResult->workspace_id());protectedQuery.set_plan_id(lastResult->plan_id());protectedQuery.set_reviewed_remote_oid(lastResult->observed_oid());protectedQuery.set_explicitly_review_private_policy(true);
        Request r;*r.mutable_owned_protected_review()=protectedQuery;status->setText(tr("正在只读核对实际历史并验证独立临时保护规则。"));send(std::move(r),ProtectedReview,++generation);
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
