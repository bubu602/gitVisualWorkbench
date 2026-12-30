#include "OwnedFirstDialog.h"
#include "CoreClient.h"
#include <QCheckBox>
#include <QComboBox>
#include <QDialog>
#include <QFileDialog>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QVBoxLayout>
#include <optional>
#include <algorithm>
namespace {
using namespace gitdock::v1;
QString tr(const char *s){return QObject::tr(s);}
bool hexOid(const std::string &s,int len){return int(s.size())==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos;}
bool idValid(const std::string &s){return s.size()==16&&std::all_of(s.begin(),s.end(),[](unsigned char c){return (c>='0'&&c<='9')||(c>='a'&&c<='z')||(c>='A'&&c<='Z');});}
QString state(FirstCommitTaskState s){
    switch(s){
    case FIRST_COMMIT_TASK_STATE_QUEUED:return tr("排队，未证明提交");
    case FIRST_COMMIT_TASK_STATE_RUNNING:return tr("执行状态待核实");
    case FIRST_COMMIT_TASK_STATE_CANCEL_REQUESTED:return tr("已请求取消，不代表回滚");
    case FIRST_COMMIT_TASK_STATE_PARTIAL:return tr("部分状态，需人工核对");
    case FIRST_COMMIT_TASK_STATE_UNKNOWN:return tr("结果未知，请重新核验");
    case FIRST_COMMIT_TASK_STATE_COMPLETED:return tr("已核验应用自有本地提交");
    case FIRST_COMMIT_TASK_STATE_FAILED:return tr("失败，未证明提交");
    case FIRST_COMMIT_TASK_STATE_CANCELED:return tr("已取消");
    case FIRST_COMMIT_TASK_STATE_ABANDONED:return tr("已放弃，不会重试");
    default:return tr("未核实");
    }
}
}
void showOwnedFirstDialog(QWidget *parent,const QString &gitExecutableHint){
    QDialog dialog(parent);dialog.setWindowTitle(tr("应用自有临时工作区 · 首次提交"));dialog.resize(760,680);
    CoreClient core(&dialog);
    auto *l=new QVBoxLayout(&dialog);
    auto *notice=new QLabel(tr("仅创建 GitDock 自有的临时工作区和固定 draft.txt，不读取或改变当前用户仓库，不联网、不推送。此能力要求安装时固定 Git 校验标识；普通安装可能拒绝。临时目录可能被系统清理。"),&dialog);
    notice->setWordWrap(true);notice->setTextFormat(Qt::PlainText);l->addWidget(notice);
    auto *gitRow=new QHBoxLayout;auto *gitPath=new QLineEdit(gitExecutableHint,&dialog);gitPath->setReadOnly(true);
    auto *choose=new QPushButton(tr("选择可信 Git 可执行文件…"),&dialog);gitRow->addWidget(gitPath,1);gitRow->addWidget(choose);l->addLayout(gitRow);
    auto *format=new QComboBox(&dialog);format->addItems({QStringLiteral("sha1"),QStringLiteral("sha256")});
    l->addWidget(new QLabel(tr("对象格式（仅自有工作区）"),&dialog));l->addWidget(format);
    auto *draft=new QPlainTextEdit(&dialog);draft->setObjectName("ownedFirstDraft");draft->setPlaceholderText(tr("输入少量 UTF-8 文本，保存在新建的 draft.txt"));l->addWidget(draft,1);
    auto *message=new QPlainTextEdit(&dialog);message->setObjectName("ownedFirstMessage");message->setPlaceholderText(tr("提交说明（将按原文复核）"));message->setMaximumHeight(96);l->addWidget(message);
    auto *create=new QCheckBox(tr("明确创建并暂存到全新的应用自有临时工作区"),&dialog);l->addWidget(create);
    auto *planButton=new QPushButton(tr("创建并生成独立复核"),&dialog);planButton->setObjectName("ownedFirstPlan");l->addWidget(planButton);
    auto *review=new QLabel(tr("尚未生成候选。"),&dialog);review->setTextFormat(Qt::PlainText);review->setWordWrap(true);review->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(review);
    auto *consent=new QCheckBox(tr("确认上述候选对象、固定身份及暂存范围；仅保存自有本地提交，不执行钩子或签名"),&dialog);l->addWidget(consent);
    auto *confirm=new QPushButton(tr("确认应用自有首次提交"),&dialog);confirm->setObjectName("ownedFirstConfirm");l->addWidget(confirm);
    auto *recoveryRow=new QHBoxLayout;auto *workspace=new QLineEdit(&dialog);workspace->setObjectName("ownedFirstWorkspaceId");workspace->setMaxLength(16);
    workspace->setPlaceholderText(tr("工作区标识（重启后只读核验）"));auto *recover=new QPushButton(tr("核验已有工作区"),&dialog);
    recoveryRow->addWidget(workspace,1);recoveryRow->addWidget(recover);l->addLayout(recoveryRow);
    auto *status=new QLabel(&dialog);status->setWordWrap(true);status->setTextFormat(Qt::PlainText);status->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(status);
    auto *close=new QPushButton(tr("关闭"),&dialog);l->addWidget(close);close->setDefault(true);
    quint64 requestId=0,generation=0,pendingId=0,pendingGeneration=0,reviewGeneration=0;
    enum Phase {Idle,HelloPlan,HelloRecover,Plan,Confirm,Recover};Phase phase=Idle;
    bool handshaken=false,submitted=false;std::optional<OwnedFirstPlan> plan;OwnedFirstPlanRequest plannedInput;
    QString recoverId;
    auto refresh=[&]{
        const bool busy=phase!=Idle;
        choose->setEnabled(!busy&&!handshaken&&!plan);
        format->setEnabled(!busy&&!plan);draft->setReadOnly(busy||plan.has_value());message->setReadOnly(busy||plan.has_value());
        create->setEnabled(!busy&&!plan);
        planButton->setEnabled(!busy&&!plan&&create->isChecked()&&!gitPath->text().isEmpty()&&!draft->toPlainText().isEmpty()&&!message->toPlainText().trimmed().isEmpty());
        consent->setEnabled(!busy&&plan&&!submitted);confirm->setEnabled(!busy&&plan&&!submitted&&consent->isChecked());
        workspace->setEnabled(!busy);recover->setEnabled(!busy&&!plan&&idValid(workspace->text().toStdString())&&!gitPath->text().isEmpty());
    };
    auto send=[&](Request r,Phase p,quint64 gen){
        r.set_request_id(++requestId);r.set_generation(gen);pendingId=requestId;pendingGeneration=gen;phase=p;
        if(!core.send(r)){phase=Idle;status->setText(tr("无法连接核心。已提交动作不自动重试，请保留工作区标识。"));refresh();return false;}
        refresh();return true;
    };
    auto sendPlan=[&]{Request r;*r.mutable_owned_first_plan()=plannedInput;reviewGeneration=++generation;send(std::move(r),Plan,reviewGeneration);};
    auto sendRecovery=[&]{Request r;r.mutable_owned_first_recover()->set_workspace_id(recoverId.toStdString());send(std::move(r),Recover,++generation);};
    auto hello=[&](Phase p){
        phase=p;refresh();if(!core.ready())core.start();else{Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath->text().toStdString());send(std::move(r),p,++generation);}
    };
    QObject::connect(&core,&CoreClient::online,&dialog,[&]{
        if(phase!=HelloPlan&&phase!=HelloRecover)return;
        const auto p=phase;Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath->text().toStdString());send(std::move(r),p,++generation);
    });
    QObject::connect(&core,&CoreClient::offline,&dialog,[&](const QString &text){phase=Idle;status->setText(text+tr("。不会自动重放；请重新打开本窗口核验工作区标识。"));handshaken=false;refresh();});
    QObject::connect(&core,&CoreClient::response,&dialog,[&](const Response &r){
        if(phase==Idle||r.request_id()!=pendingId||r.generation()!=pendingGeneration)return;
        const auto completed=phase;phase=Idle;
        if(r.has_failure()){status->setText(QString::fromStdString(r.failure().message())+tr("。未证明提交成功；不会自动重试。"));refresh();return;}
        if(completed==HelloPlan||completed==HelloRecover){
            if(!r.has_hello()||r.hello().major()!=1||!r.hello().read_only()){status->setText(tr("核心握手无效。"));refresh();return;}
            handshaken=true;if(completed==HelloPlan)sendPlan();else sendRecovery();return;
        }
        if(completed==Plan&&r.has_owned_first_plan()){
            const auto &v=r.owned_first_plan();const auto len=plannedInput.object_format()=="sha256"?64:40;
            if(!idValid(v.workspace_id())||!v.independently_restored()||v.plan_id().size()!=32||v.receipt_digest().size()!=32||v.challenge().size()!=32||
                !hexOid(v.candidate_oid(),len)||!hexOid(v.tree_oid(),len)||v.author()!="GitDock Owned Workspace <owned@example.invalid>"){
                status->setText(tr("候选复核响应不一致，禁止提交。"));refresh();return;}
            plan=v;workspace->setText(QString::fromStdString(v.workspace_id()));
            review->setText(tr("自有工作区标识：%1\n独立备份恢复已核验\n固定身份：%2\n暂存行数：%3\n候选提交：%4\n候选树：%5")
                .arg(workspace->text(),QString::fromStdString(v.author())).arg(v.staged_lines()).arg(QString::fromStdString(v.candidate_oid()),QString::fromStdString(v.tree_oid())));
            status->setText(tr("请核对草稿与候选；尚未创建提交。"));
        }else if((completed==Confirm&&r.has_owned_first_confirm())||(completed==Recover&&r.has_owned_first_recover())){
            const auto &v=completed==Confirm?r.owned_first_confirm():r.owned_first_recover();
            const bool bound=completed==Confirm&&plan?v.workspace_id()==plan->workspace_id()&&v.plan_id()==plan->plan_id():v.workspace_id()==recoverId.toStdString();
            if(!bound||v.task_id()<=0||v.sequence()<=0||v.plan_id().size()!=32||
                (v.state()==FIRST_COMMIT_TASK_STATE_COMPLETED&&(!hexOid(v.verified_commit_oid(),40)&&!hexOid(v.verified_commit_oid(),64)))||
                (v.state()==FIRST_COMMIT_TASK_STATE_COMPLETED&&completed==Confirm&&plan&&v.verified_commit_oid()!=plan->candidate_oid())||
                (v.state()!=FIRST_COMMIT_TASK_STATE_COMPLETED&&!v.verified_commit_oid().empty())){
                status->setText(tr("回执未核实。请保留工作区标识，不重试。"));refresh();return;
            }
            status->setText(tr("任务 %1 · %2%3\n仅应用自有临时工作区；未推送。").arg(v.task_id()).arg(state(v.state()),v.verified_commit_oid().empty()?QString{}:tr("\n已核验对象：%1").arg(QString::fromStdString(v.verified_commit_oid()))));
        }else status->setText(tr("意外核心响应，不会自动重试。"));
        refresh();
    });
    QObject::connect(choose,&QPushButton::clicked,&dialog,[&]{
        const auto p=QFileDialog::getOpenFileName(&dialog,tr("选择已信任的 Git 可执行文件"),gitPath->text());if(!p.isEmpty())gitPath->setText(QFileInfo(p).canonicalFilePath());refresh();
    });
    QObject::connect(draft,&QPlainTextEdit::textChanged,&dialog,refresh);QObject::connect(message,&QPlainTextEdit::textChanged,&dialog,refresh);
    QObject::connect(create,&QCheckBox::toggled,&dialog,[&](bool){refresh();});QObject::connect(consent,&QCheckBox::toggled,&dialog,[&](bool){refresh();});
    QObject::connect(workspace,&QLineEdit::textChanged,&dialog,[&](const QString&){refresh();});
    QObject::connect(planButton,&QPushButton::clicked,&dialog,[&]{
        if(!planButton->isEnabled())return;
        const auto text=draft->toPlainText().toUtf8(),msg=message->toPlainText().toUtf8();
        if(text.size()>64*1024||msg.size()>4096){status->setText(tr("文本不得超过 64 KiB，说明不得超过 4096 字节。"));return;}
        QMessageBox c(QMessageBox::Question,tr("确认可信 Git 与自有工作区"),tr("将使用所选 Git，仅在安装校验标识通过时创建新的临时工作区。不会打开现有仓库。"),QMessageBox::Yes|QMessageBox::No,&dialog);
        c.setDefaultButton(QMessageBox::No);if(c.exec()!=QMessageBox::Yes)return;
        plannedInput.set_draft_text(text.toStdString());plannedInput.set_message(msg.toStdString());plannedInput.set_object_format(format->currentText().toStdString());plannedInput.set_explicitly_create_owned(true);
        status->setText(tr("正在生成应用自有工作区及独立复核；未提交。"));if(handshaken)sendPlan();else hello(HelloPlan);
    });
    QObject::connect(confirm,&QPushButton::clicked,&dialog,[&]{
        if(!confirm->isEnabled()||!plan)return;
        QMessageBox c(QMessageBox::Question,tr("最终确认应用自有提交"),tr("只创建已复核候选的本地首次提交。不会更改任何普通仓库，也不会推送。"),QMessageBox::Yes|QMessageBox::No,&dialog);
        c.setDefaultButton(QMessageBox::No);if(c.exec()!=QMessageBox::Yes)return;
        Request r;auto *q=r.mutable_owned_first_confirm();q->set_workspace_id(plan->workspace_id());q->set_plan_id(plan->plan_id());q->set_receipt_digest(plan->receipt_digest());
        q->set_challenge(plan->challenge());q->set_explicitly_confirmed(true);submitted=true;
        status->setText(tr("提交请求已发送。关闭窗口不代表回滚；保留工作区标识以便重新核验。"));send(std::move(r),Confirm,reviewGeneration);
    });
    QObject::connect(recover,&QPushButton::clicked,&dialog,[&]{if(!recover->isEnabled())return;recoverId=workspace->text();if(handshaken)sendRecovery();else hello(HelloRecover);});
    QObject::connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    refresh();dialog.exec();
    // Disconnect callbacks while their captured local state is still alive.
    QObject::disconnect(&core,nullptr,&dialog,nullptr);core.closeSession();
}
