#include "OwnedFirstDialog.h"
#include "CoreClient.h"
#include "FirstCommitRemoteReview.h"
#include <QCheckBox>
#include <QCloseEvent>
#include <QComboBox>
#include <QDialog>
#include <QFileDialog>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QMessageBox>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QStringList>
#include <QSignalBlocker>
#include <QPointer>
#include <QVBoxLayout>
#include <optional>
#include <algorithm>
#include <functional>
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
static void showOwnedChangeDialog(QWidget *,const QString &,const QString &);
static void showOwnedBranchDialog(QWidget *,const QString &,const QString &);
static void showOwnedNavDialog(QWidget *,const QString &,const QString &);
static void showOwnedRevertDialog(QWidget *,const QString &,const QString &);
static void showOwnedReplayDialog(QWidget *,const QString &,const QString &);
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
    auto *next=new QPushButton(tr("自有工作区 · 选行暂存与后续提交"),&dialog);l->addWidget(next);bool followup=false;auto *branchNext=new QPushButton(tr("自有工作区 · 本地分支引用"),&dialog);l->addWidget(branchNext);bool branchFollow=false;auto *navNext=new QPushButton(tr("自有工作区 · 标签及同提交检出"),&dialog);l->addWidget(navNext);bool navFollow=false;auto *revertNext=new QPushButton(tr("自有工作区 · 还原一次提交"),&dialog);l->addWidget(revertNext);bool revertFollow=false;
#ifdef Q_OS_LINUX
    auto *navProgress=new QPushButton(tr("自有导航 · 持久进度与只读恢复"),&dialog);navProgress->setObjectName("ownedNavProgressEntry");l->addWidget(navProgress);bool navProgressFollow=false;
#endif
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
        next->setEnabled(!busy&&idValid(workspace->text().toStdString())&&!gitPath->text().isEmpty());branchNext->setEnabled(next->isEnabled());navNext->setEnabled(next->isEnabled());revertNext->setEnabled(next->isEnabled());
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
    QObject::connect(next,&QPushButton::clicked,&dialog,[&]{if(next->isEnabled()){followup=true;dialog.accept();}});
    QObject::connect(branchNext,&QPushButton::clicked,&dialog,[&]{if(branchNext->isEnabled()){branchFollow=true;dialog.accept();}});
    QObject::connect(navNext,&QPushButton::clicked,&dialog,[&]{if(navNext->isEnabled()){navFollow=true;dialog.accept();}});
    QObject::connect(revertNext,&QPushButton::clicked,&dialog,[&]{if(revertNext->isEnabled()){revertFollow=true;dialog.accept();}});
#ifdef Q_OS_LINUX
    QObject::connect(navProgress,&QPushButton::clicked,&dialog,[&]{if(phase==Idle&&!plan){navProgressFollow=true;dialog.accept();}});
#endif
    QObject::connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    refresh();dialog.exec();
    // Disconnect callbacks while their captured local state is still alive.
    QObject::disconnect(&core,nullptr,&dialog,nullptr);core.closeSession();
    if(followup)showOwnedChangeDialog(parent,gitPath->text(),workspace->text());
    else if(branchFollow)showOwnedBranchDialog(parent,gitPath->text(),workspace->text());
    else if(navFollow)showOwnedNavDialog(parent,gitPath->text(),workspace->text());
    else if(revertFollow)showOwnedRevertDialog(parent,gitPath->text(),workspace->text());
#ifdef Q_OS_LINUX
    else if(navProgressFollow)showOwnedNavProgressDialog(parent,gitPath->text(),workspace->text());
#endif
}


static void showOwnedChangeDialog(QWidget *parent,const QString &gitPath,const QString &id){
    QDialog d(parent);d.setWindowTitle(tr("应用自有工作区 · 选行及后续提交"));d.resize(800,720);CoreClient core(&d);
    auto *layout=new QVBoxLayout(&d);auto *note=new QLabel(tr("限于已完成首次提交的该应用自有工作区。选行将更新暂存索引，工作文件保持原样；之后另行核对并提交选中内容。所有写入均需独立备份恢复，普通仓库不受影响。此初始能力仅支持一次暂存及后续提交。"),&d);
    note->setWordWrap(true);note->setTextFormat(Qt::PlainText);layout->addWidget(note);
    auto *workspace=new QLineEdit(id,&d);workspace->setReadOnly(true);layout->addWidget(workspace);
    auto *draft=new QPlainTextEdit(&d);draft->setPlaceholderText(tr("拟暂存的新文本（不会直接修改工作文件）"));layout->addWidget(draft,1);
    auto *preview=new QPushButton(tr("预览选择项"),&d);layout->addWidget(preview);
    auto *rows=new QListWidget(&d);rows->setSelectionMode(QAbstractItemView::NoSelection);layout->addWidget(rows,1);
    auto *planStage=new QPushButton(tr("复核选中行的暂存候选"),&d);layout->addWidget(planStage);
    auto *message=new QPlainTextEdit(&d);message->setPlaceholderText(tr("后续提交说明"));message->setMaximumHeight(85);layout->addWidget(message);
    auto *planCommit=new QPushButton(tr("复核后续提交候选"),&d);layout->addWidget(planCommit);
    auto *result=new QLabel(tr("尚未核验候选。"),&d);result->setWordWrap(true);result->setTextFormat(Qt::PlainText);result->setTextInteractionFlags(Qt::TextSelectableByMouse);layout->addWidget(result);
    auto *confirm=new QPushButton(tr("确认已复核的单项操作"),&d);layout->addWidget(confirm);
    auto *recovery=new QHBoxLayout;auto *recoverStage=new QPushButton(tr("只读核验暂存回执"),&d);auto *recoverCommit=new QPushButton(tr("只读核验提交回执"),&d);
    recovery->addWidget(recoverStage);recovery->addWidget(recoverCommit);layout->addLayout(recovery);auto *branchNext=new QPushButton(tr("后续：自有本地分支引用"),&d);layout->addWidget(branchNext);bool branchFollow=false,bornCompleted=false;auto *revertNext=new QPushButton(tr("或：还原该自有后续提交"),&d);layout->addWidget(revertNext);bool revertFollow=false;auto *close=new QPushButton(tr("关闭"),&d);layout->addWidget(close);
    enum Phase{Idle,Hello,Preview,StagePlan,CommitPlan,Confirm,StageRecovery,CommitRecovery};Phase phase=Idle,afterHello=Idle;
    quint64 serial=0,gen=0,pending=0,pendingGen=0,previewGen=0,planGen=0;bool handshaken=false,submitted=false,staged=false;
    std::optional<OwnedChangePlan> prev,plan;QString frozenText;
    auto checked=[&]{for(int i=0;i<rows->count();++i)if(rows->item(i)->checkState()==Qt::Checked)return true;return false;};
    auto refresh=[&]{bool busy=phase!=Idle;draft->setReadOnly(busy||plan.has_value()||staged);rows->setEnabled(!busy&&!plan&&prev.has_value());message->setReadOnly(busy||plan.has_value());
        preview->setEnabled(!busy&&!plan&&!staged&&!draft->toPlainText().isEmpty());planStage->setEnabled(!busy&&!plan&&!staged&&prev&&checked()&&frozenText==draft->toPlainText());
        planCommit->setEnabled(!busy&&!plan&&staged&&!message->toPlainText().trimmed().isEmpty());confirm->setEnabled(!busy&&plan&&!submitted);
        recoverStage->setEnabled(!busy&&!plan);recoverCommit->setEnabled(!busy&&!plan);branchNext->setEnabled(!busy&&!plan&&bornCompleted);revertNext->setEnabled(branchNext->isEnabled());};
    auto send=[&](Request r,Phase p,quint64 g){r.set_request_id(++serial);r.set_generation(g);phase=p;pending=serial;pendingGen=g;
        if(!core.send(r)){phase=Idle;result->setText(tr("核心不可用；操作不自动重放。"));}refresh();};
    std::function<void(Phase)> start;
    start=[&](Phase p){
        if(!handshaken){afterHello=p;phase=Hello;refresh();if(!core.ready())core.start();else{
            Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath.toStdString());send(std::move(r),Hello,++gen);}return;}
        Request r;
        if(p==Preview){auto *q=r.mutable_owned_change_plan();q->set_workspace_id(id.toStdString());frozenText=draft->toPlainText();q->set_proposed_text(frozenText.toUtf8().toStdString());q->set_preview_only(true);
            previewGen=++gen;send(std::move(r),p,previewGen);}
        else if(p==StagePlan&&prev){auto *q=r.mutable_owned_change_plan();q->set_workspace_id(id.toStdString());q->set_proposed_text(frozenText.toUtf8().toStdString());q->set_preview_seal(prev->preview_seal());q->set_explicitly_stage_selected(true);
            for(int i=0;i<rows->count();++i)if(rows->item(i)->checkState()==Qt::Checked)*q->add_selected()=prev->edits(i);planGen=previewGen;send(std::move(r),p,planGen);}
        else if(p==CommitPlan){auto *q=r.mutable_owned_change_plan();q->set_workspace_id(id.toStdString());q->set_commit_message(message->toPlainText().toUtf8().toStdString());planGen=++gen;send(std::move(r),p,planGen);}
        else if(p==StageRecovery||p==CommitRecovery){auto *q=r.mutable_owned_change_confirm();q->set_workspace_id(id.toStdString());q->set_recover_only(true);q->set_commit(p==CommitRecovery);send(std::move(r),p,++gen);}
    };
    QObject::connect(&core,&CoreClient::online,&d,[&]{if(phase!=Hello)return;Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath.toStdString());send(std::move(r),Hello,++gen);});
    QObject::connect(&core,&CoreClient::offline,&d,[&](const QString&t){phase=Idle;handshaken=false;result->setText(t+tr("。请保留标识并只读核验，不自动重放。"));refresh();});
    QObject::connect(&core,&CoreClient::response,&d,[&](const Response &r){
        if(phase==Idle||r.request_id()!=pending||r.generation()!=pendingGen)return;auto p=phase;phase=Idle;
        if(r.has_failure()){result->setText(QString::fromStdString(r.failure().message())+tr("。未证明成功，不自动重放。"));refresh();return;}
        if(p==Hello){if(!r.has_hello()||r.hello().major()!=1||!r.hello().read_only()){result->setText(tr("握手无效"));refresh();return;}handshaken=true;start(afterHello);return;}
        if(p==Preview&&r.has_owned_change_plan()){
            const auto &v=r.owned_change_plan();if(v.workspace_id()!=id.toStdString()||!v.preview_only()||!v.worktree_unchanged()||v.preview_seal().size()!=32||
                v.edits_size()==0||v.edits_size()!=v.edit_rows_size()||v.edits_size()>128){result->setText(tr("预览响应无效"));refresh();return;}
            prev=v;rows->clear();for(int i=0;i<v.edits_size();++i){const auto &e=v.edits(i);const auto &x=v.edit_rows(i);
                if(!x.has_id()||x.id().SerializeAsString()!=e.SerializeAsString()){rows->clear();prev.reset();break;}
                auto *item=new QListWidgetItem(tr("%1 %2 · %3").arg(e.added()?tr("新增"):tr("删除")).arg(x.source_line()).arg(x.masked()?tr("[内容隐藏]"):QString::fromStdString(x.display_text())),rows);
                item->setFlags(item->flags()|Qt::ItemIsUserCheckable);item->setCheckState(Qt::Unchecked);}
            result->setText(tr("请勾选需要暂存的新增或删除行。工作文件保持原样。"));
        }else if((p==StagePlan||p==CommitPlan)&&r.has_owned_change_plan()){
            const auto &v=r.owned_change_plan();if(v.workspace_id()!=id.toStdString()||v.preview_only()||!v.independently_restored()||!v.worktree_unchanged()||v.commit()!=(p==CommitPlan)||
                v.plan_id().size()!=32||v.receipt_digest().size()!=32||v.challenge().size()!=32||(!hexOid(v.candidate_oid(),40)&&!hexOid(v.candidate_oid(),64))||
                (p==CommitPlan&&(!hexOid(v.expected_old_oid(),int(v.candidate_oid().size()))||!hexOid(v.tree_oid(),int(v.candidate_oid().size()))))){result->setText(tr("候选核验响应无效"));refresh();return;}
            plan=v;submitted=false;
            result->setText(p==StagePlan?tr("独立恢复已核验。候选暂存对象：%1\n已选变更：%2；工作文件和 HEAD 均保持原样。").arg(QString::fromStdString(v.candidate_oid())).arg(v.selected_edits()):
                tr("独立恢复已核验。当前提交：%1\n候选提交：%2\n候选树：%3。暂存及工作文件不变。").arg(QString::fromStdString(v.expected_old_oid()),QString::fromStdString(v.candidate_oid()),QString::fromStdString(v.tree_oid())));
        }else if((p==Confirm||p==StageRecovery||p==CommitRecovery)&&r.has_owned_change_confirm()){
            const auto &v=r.owned_change_confirm();bool isCommit=p==CommitRecovery||(p==Confirm&&plan&&plan->commit());
            bool complete=v.state()==FIRST_COMMIT_TASK_STATE_COMPLETED;
            if(v.workspace_id()!=id.toStdString()||v.task_id()<=0||v.sequence()<=0||v.plan_id().size()!=32||
                (p==Confirm&&(!plan||v.plan_id()!=plan->plan_id()))||
                (complete&&(!hexOid(v.verified_staged_oid(),40)&&!hexOid(v.verified_staged_oid(),64)))||
                (complete&&p==Confirm&&plan&&(isCommit?v.verified_commit_oid()!=plan->candidate_oid():v.verified_staged_oid()!=plan->candidate_oid()))||
                (complete&&isCommit&&(!hexOid(v.verified_commit_oid(),40)&&!hexOid(v.verified_commit_oid(),64)))||
                (!complete&&(!v.verified_commit_oid().empty()||!v.verified_staged_oid().empty()))){result->setText(tr("回执无效，请只读核验"));refresh();return;}
            result->setText(complete?tr("任务 %1 · 已核验%2\n对象：%3").arg(v.task_id()).arg(isCommit?tr("后续本地提交"):tr("选行暂存"),QString::fromStdString(isCommit?v.verified_commit_oid():v.verified_staged_oid())):
                tr("任务 %1 · %2；不会自动重放。").arg(v.task_id()).arg(state(v.state())));
            if(complete){staged=!isCommit;bornCompleted=isCommit;plan.reset();prev.reset();rows->clear();if(isCommit){draft->clear();message->clear();}}
        }else result->setText(tr("意外核心响应，不会自动重放。"));refresh();
    });
    QObject::connect(draft,&QPlainTextEdit::textChanged,&d,[&]{if(frozenText!=draft->toPlainText()){prev.reset();rows->clear();}refresh();});
    QObject::connect(rows,&QListWidget::itemChanged,&d,[&](QListWidgetItem*){refresh();});QObject::connect(message,&QPlainTextEdit::textChanged,&d,refresh);
    QObject::connect(preview,&QPushButton::clicked,&d,[&]{if(preview->isEnabled())start(Preview);});
    QObject::connect(planStage,&QPushButton::clicked,&d,[&]{if(planStage->isEnabled())start(StagePlan);});
    QObject::connect(planCommit,&QPushButton::clicked,&d,[&]{if(planCommit->isEnabled())start(CommitPlan);});
    QObject::connect(confirm,&QPushButton::clicked,&d,[&]{if(!confirm->isEnabled()||!plan)return;
        QMessageBox box(QMessageBox::Question,tr("最终确认"),plan->commit()?tr("仅创建已核验的自有后续提交，不推送。"):tr("仅暂存已核验选中行；工作文件和 HEAD 原样保留。"),QMessageBox::Yes|QMessageBox::No,&d);
        box.setDefaultButton(QMessageBox::No);if(box.exec()!=QMessageBox::Yes)return;
        Request r;auto *q=r.mutable_owned_change_confirm();q->set_workspace_id(plan->workspace_id());q->set_plan_id(plan->plan_id());q->set_receipt_digest(plan->receipt_digest());q->set_challenge(plan->challenge());q->set_commit(plan->commit());q->set_explicitly_confirmed(true);submitted=true;send(std::move(r),Confirm,planGen);
    });
    QObject::connect(recoverStage,&QPushButton::clicked,&d,[&]{if(recoverStage->isEnabled())start(StageRecovery);});QObject::connect(recoverCommit,&QPushButton::clicked,&d,[&]{if(recoverCommit->isEnabled())start(CommitRecovery);});
    QObject::connect(branchNext,&QPushButton::clicked,&d,[&]{if(branchNext->isEnabled()){branchFollow=true;d.accept();}});
    QObject::connect(revertNext,&QPushButton::clicked,&d,[&]{if(revertNext->isEnabled()){revertFollow=true;d.accept();}});
    QObject::connect(close,&QPushButton::clicked,&d,&QDialog::reject);refresh();d.exec();QObject::disconnect(&core,nullptr,&d,nullptr);core.closeSession();
    if(branchFollow)showOwnedBranchDialog(parent,gitPath,id);
    else if(revertFollow)showOwnedRevertDialog(parent,gitPath,id);
}


static void showOwnedBranchDialog(QWidget *parent,const QString &gitPath,const QString &id){
    QDialog d(parent);d.setWindowTitle(tr("应用自有工作区 · 本地分支引用"));d.resize(720,520);CoreClient core(&d);auto *l=new QVBoxLayout(&d);
    auto *note=new QLabel(tr("仅限已完成自有后续提交的工作区。新建一个非当前本地引用，指向已核验当前提交；随后可将该引用原子移动到另一个名称。不会切换 HEAD、改变暂存或工作文件，不迁移跟踪配置，也不会创建或删除已有 reflog。普通用户仓库不可用。"),&d);
    note->setWordWrap(true);note->setTextFormat(Qt::PlainText);l->addWidget(note);
    auto *workspace=new QLineEdit(id,&d);workspace->setReadOnly(true);l->addWidget(workspace);
    auto *mode=new QComboBox(&d);mode->addItems({tr("新建非当前引用"),tr("移动已创建引用（仅 ref）")});l->addWidget(mode);
    auto *old=new QLineEdit(&d);old->setPlaceholderText(tr("旧分支短名称，仅移动时填写"));l->addWidget(old);
    auto *name=new QLineEdit(&d);name->setPlaceholderText(tr("目标分支短名称（不可为 main）"));l->addWidget(name);
    auto *accept=new QCheckBox(tr("明确接受仅创建/移动本地引用，不处理跟踪配置或 reflog 历史"),&d);l->addWidget(accept);
    auto *planButton=new QPushButton(tr("生成独立复核"),&d);l->addWidget(planButton);
    auto *review=new QLabel(tr("尚未核验候选。"),&d);review->setTextFormat(Qt::PlainText);review->setWordWrap(true);review->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(review);
    auto *confirm=new QPushButton(tr("确认已核验引用操作"),&d);l->addWidget(confirm);
    auto *recoverRow=new QHBoxLayout;auto *recoverCreate=new QPushButton(tr("只读核验创建回执"),&d);auto *recoverRename=new QPushButton(tr("只读核验移动回执"),&d);
    recoverRow->addWidget(recoverCreate);recoverRow->addWidget(recoverRename);l->addLayout(recoverRow);
    auto *navNext=new QPushButton(tr("后续：自有标签及同提交检出"),&d);l->addWidget(navNext);bool navFollow=false;
    auto *close=new QPushButton(tr("关闭"),&d);l->addWidget(close);
    enum Phase{Idle,Hello,Plan,Confirm,RecoverCreate,RecoverRename};Phase phase=Idle,next=Idle;quint64 serial=0,gen=0,pending=0,pendingGen=0,planGen=0;
    bool handshaken=false,submitted=false,finishedRename=false;std::optional<OwnedBranchPlan> plan;OwnedBranchPlanRequest draft;
    auto refresh=[&]{bool busy=phase!=Idle;mode->setEnabled(!busy&&!plan&&!finishedRename);old->setEnabled(!busy&&!plan&&!finishedRename&&mode->currentIndex()==1);
        name->setEnabled(!busy&&!plan&&!finishedRename);accept->setEnabled(!busy&&!plan&&!finishedRename);
        planButton->setEnabled(!busy&&!plan&&!finishedRename&&accept->isChecked()&&!name->text().isEmpty()&&(mode->currentIndex()==0||!old->text().isEmpty()));
        confirm->setEnabled(!busy&&plan&&!submitted);recoverCreate->setEnabled(!busy&&!plan);recoverRename->setEnabled(!busy&&!plan);navNext->setEnabled(!busy&&!plan&&finishedRename);};
    auto send=[&](Request r,Phase p,quint64 g){r.set_request_id(++serial);r.set_generation(g);pending=serial;pendingGen=g;phase=p;if(!core.send(r)){phase=Idle;review->setText(tr("无法连接核心；不会自动重放。"));}refresh();};
    std::function<void(Phase)> start;
    start=[&](Phase p){
        if(!handshaken){next=p;phase=Hello;refresh();if(!core.ready())core.start();else{Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath.toStdString());send(std::move(r),Hello,++gen);}return;}
        Request r;if(p==Plan){*r.mutable_owned_branch_plan()=draft;planGen=++gen;send(std::move(r),p,planGen);}
        else if(p==RecoverCreate||p==RecoverRename){auto *q=r.mutable_owned_branch_recover();q->set_workspace_id(id.toStdString());q->set_rename(p==RecoverRename);send(std::move(r),p,++gen);}
    };
    QObject::connect(&core,&CoreClient::online,&d,[&]{if(phase!=Hello)return;Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath.toStdString());send(std::move(r),Hello,++gen);});
    QObject::connect(&core,&CoreClient::offline,&d,[&](const QString&t){phase=Idle;handshaken=false;review->setText(t+tr("。请保留标识，只读核验；不自动重放。"));refresh();});
    QObject::connect(&core,&CoreClient::response,&d,[&](const Response&r){
        if(phase==Idle||r.request_id()!=pending||r.generation()!=pendingGen)return;auto p=phase;phase=Idle;
        if(r.has_failure()){review->setText(QString::fromStdString(r.failure().message())+tr("。未证明成功；不自动重放。"));refresh();return;}
        if(p==Hello){if(!r.has_hello()||r.hello().major()!=1||!r.hello().read_only()){review->setText(tr("握手无效"));refresh();return;}handshaken=true;start(next);return;}
        if(p==Plan&&r.has_owned_branch_plan()){
            const auto &v=r.owned_branch_plan();if(v.workspace_id()!=id.toStdString()||v.rename()!=draft.rename()||v.old_name()!=draft.old_name()||v.new_name()!=draft.new_name()||
                !v.independently_restored()||!v.ref_only_no_reflog()||(!hexOid(v.target_oid(),40)&&!hexOid(v.target_oid(),64))||v.plan_id().size()!=32||v.receipt_digest().size()!=32||v.challenge().size()!=32){
                review->setText(tr("候选复核响应无效"));refresh();return;}
            plan=v;submitted=false;review->setText(tr("独立恢复已核验。\n%1 → %2\n目标提交：%3\nHEAD 与索引保持原样；仅 ref。").arg(v.rename()?QString::fromStdString(v.old_name()):tr("不存在"),QString::fromStdString(v.new_name()),QString::fromStdString(v.target_oid())));
        }else if((p==Confirm&&r.has_owned_branch_confirm())||((p==RecoverCreate||p==RecoverRename)&&r.has_owned_branch_recover())){
            const auto &v=p==Confirm?r.owned_branch_confirm():r.owned_branch_recover();const bool rename=p==Confirm&&plan?plan->rename():p==RecoverRename;
            const bool complete=v.state()==FIRST_COMMIT_TASK_STATE_COMPLETED;
            if(v.workspace_id()!=id.toStdString()||v.rename()!=rename||v.task_id()<=0||v.sequence()<=0||v.plan_id().size()!=32||
               (p==Confirm&&(!plan||v.plan_id()!=plan->plan_id()))||
               (complete&&(v.verified_branch().empty()||(!hexOid(v.verified_target_oid(),40)&&!hexOid(v.verified_target_oid(),64))))||
               (complete&&p==Confirm&&plan&&(v.verified_branch()!=plan->new_name()||v.verified_target_oid()!=plan->target_oid()))||
               (!complete&&(!v.verified_branch().empty()||!v.verified_target_oid().empty()))){review->setText(tr("回执无效，请只读核验"));refresh();return;}
            review->setText(complete?tr("任务 %1 · 已核验引用%2\n%3 → %4\n当前 HEAD 未改变。").arg(v.task_id()).arg(rename?tr("移动"):tr("创建"),QString::fromStdString(v.verified_branch()),QString::fromStdString(v.verified_target_oid())):
                tr("任务 %1 · %2；不会自动重放。").arg(v.task_id()).arg(state(v.state())));
            if(complete){plan.reset();accept->setChecked(false);finishedRename=rename;if(!rename){mode->setCurrentIndex(1);old->setText(QString::fromStdString(v.verified_branch()));name->clear();}}
        }else review->setText(tr("意外核心响应，不会自动重放。"));refresh();
    });
    QObject::connect(mode,&QComboBox::currentIndexChanged,&d,[&](int){refresh();});QObject::connect(name,&QLineEdit::textChanged,&d,[&](const QString&){refresh();});
    QObject::connect(old,&QLineEdit::textChanged,&d,[&](const QString&){refresh();});QObject::connect(accept,&QCheckBox::toggled,&d,[&](bool){refresh();});
    QObject::connect(planButton,&QPushButton::clicked,&d,[&]{if(!planButton->isEnabled())return;draft.Clear();draft.set_workspace_id(id.toStdString());draft.set_rename(mode->currentIndex()==1);
        draft.set_old_name(draft.rename()?old->text().toStdString():std::string{});draft.set_new_name(name->text().toStdString());draft.set_explicit_ref_only(true);start(Plan);});
    QObject::connect(confirm,&QPushButton::clicked,&d,[&]{if(!confirm->isEnabled()||!plan)return;
        QMessageBox box(QMessageBox::Question,tr("最终确认本地引用"),tr("仅执行已复核非当前引用的原子操作；不切换 HEAD、不推送。"),QMessageBox::Yes|QMessageBox::No,&d);
        box.setDefaultButton(QMessageBox::No);if(box.exec()!=QMessageBox::Yes)return;Request r;auto *q=r.mutable_owned_branch_confirm();q->set_workspace_id(plan->workspace_id());q->set_rename(plan->rename());
        q->set_plan_id(plan->plan_id());q->set_receipt_digest(plan->receipt_digest());q->set_challenge(plan->challenge());q->set_explicitly_confirmed(true);submitted=true;send(std::move(r),Confirm,planGen);});
    QObject::connect(recoverCreate,&QPushButton::clicked,&d,[&]{if(recoverCreate->isEnabled())start(RecoverCreate);});QObject::connect(recoverRename,&QPushButton::clicked,&d,[&]{if(recoverRename->isEnabled())start(RecoverRename);});
    QObject::connect(navNext,&QPushButton::clicked,&d,[&]{if(navNext->isEnabled()){navFollow=true;d.accept();}});
    QObject::connect(close,&QPushButton::clicked,&d,&QDialog::reject);refresh();d.exec();QObject::disconnect(&core,nullptr,&d,nullptr);core.closeSession();
    if(navFollow)showOwnedNavDialog(parent,gitPath,id);
}


static void showOwnedNavDialog(QWidget *parent,const QString &gitPath,const QString &id){
    QDialog d(parent);d.setWindowTitle(tr("自有工作区 · 标签及同提交检出"));d.resize(740,570);CoreClient core(&d);auto *l=new QVBoxLayout(&d);
    auto *notice=new QLabel(tr("仅限已完成自有分支引用移动的工作区。可新建轻量及无签名附注标签，再切换到指向完全相同提交的已核验分支，或从该分支分离 HEAD 至已核验标签。不会改变暂存、工作文件或已有分支尖端，不执行 checkout 钩子，不强制覆盖，不联网。不同提交、贮藏、冲突和普通仓库操作尚未授权。"),&d);
    notice->setWordWrap(true);notice->setTextFormat(Qt::PlainText);l->addWidget(notice);
    auto *workspace=new QLineEdit(id,&d);workspace->setReadOnly(true);l->addWidget(workspace);
    auto *mode=new QComboBox(&d);mode->addItems({tr("轻量标签"),tr("无签名附注标签"),tr("同一提交的分支切换"),tr("同一提交标签的分离 HEAD")});l->addWidget(mode);
    auto *name=new QLineEdit(&d);name->setPlaceholderText(tr("标签短名称或已核验目标分支短名称"));l->addWidget(name);
    auto *message=new QPlainTextEdit(&d);message->setPlaceholderText(tr("附注说明（仅附注标签；末尾保证换行）"));message->setMaximumHeight(105);l->addWidget(message);
    auto *consent=new QCheckBox(tr("明确接受以上限定范围，仅本地无签名标签或同提交 HEAD 变化"),&d);l->addWidget(consent);
    auto *planButton=new QPushButton(tr("生成独立备份与候选复核"),&d);l->addWidget(planButton);
    auto *review=new QLabel(tr("尚未生成候选。"),&d);review->setTextFormat(Qt::PlainText);review->setWordWrap(true);review->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(review);
    auto *confirm=new QPushButton(tr("确认已复核操作"),&d);l->addWidget(confirm);
    auto *recover=new QPushButton(tr("按所选操作只读核验持久回执"),&d);l->addWidget(recover);auto *close=new QPushButton(tr("关闭"),&d);l->addWidget(close);
#ifdef Q_OS_LINUX
    auto *progress=new QPushButton(tr("同提交导航 · 独立持久进度视图"),&d);l->addWidget(progress);bool progressFollow=false;
#endif
    enum Phase{Idle,Hello,Plan,Confirm,Recover};Phase phase=Idle,next=Idle;quint64 serial=0,gen=0,pending=0,pendingGen=0,planGen=0;
    bool handshaken=false,submitted=false;int recoverOp=0;std::optional<OwnedNavPlan> plan;OwnedNavPlanRequest draft;
    auto operation=[&]{return mode->currentIndex()+1;};
    auto refresh=[&]{bool busy=phase!=Idle;mode->setEnabled(!busy&&!plan);name->setEnabled(!busy&&!plan);consent->setEnabled(!busy&&!plan);message->setReadOnly(busy||plan||operation()!=2);
        planButton->setEnabled(!busy&&!plan&&consent->isChecked()&&!name->text().isEmpty()&&(operation()!=2||!message->toPlainText().trimmed().isEmpty()));confirm->setEnabled(!busy&&plan&&!submitted);recover->setEnabled(!busy&&!plan);};
    auto send=[&](Request r,Phase p,quint64 g){r.set_request_id(++serial);r.set_generation(g);pending=serial;pendingGen=g;phase=p;if(!core.send(r)){phase=Idle;review->setText(tr("核心不可用；不自动重放。"));}refresh();};
    std::function<void(Phase)> start;
    start=[&](Phase p){if(!handshaken){next=p;phase=Hello;refresh();if(!core.ready())core.start();else{Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath.toStdString());send(std::move(r),Hello,++gen);}return;}
        Request r;if(p==Plan){if(draft.operation()<=2)*r.mutable_owned_tag_plan()=draft;else *r.mutable_owned_switch_plan()=draft;planGen=++gen;send(std::move(r),Plan,planGen);}
        else if(p==Recover){auto *q=recoverOp<=2?r.mutable_owned_tag_recover():r.mutable_owned_switch_recover();q->set_workspace_id(id.toStdString());q->set_operation(recoverOp);send(std::move(r),Recover,++gen);}
    };
    QObject::connect(&core,&CoreClient::online,&d,[&]{if(phase!=Hello)return;Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath.toStdString());send(std::move(r),Hello,++gen);});
    QObject::connect(&core,&CoreClient::offline,&d,[&](const QString&t){phase=Idle;handshaken=false;review->setText(t+tr("。请保留标识，只读核验，不自动重放。"));refresh();});
    QObject::connect(&core,&CoreClient::response,&d,[&](const Response&r){
        if(phase==Idle||r.request_id()!=pending||r.generation()!=pendingGen)return;auto p=phase;phase=Idle;
        if(r.has_failure()){review->setText(QString::fromStdString(r.failure().message())+tr("。未证明成功；不自动重放。"));refresh();return;}
        if(p==Hello){if(!r.has_hello()||r.hello().major()!=1||!r.hello().read_only()){review->setText(tr("握手无效"));refresh();return;}handshaken=true;start(next);return;}
        if(p==Plan&&((draft.operation()<=2&&r.has_owned_tag_plan())||(draft.operation()>2&&r.has_owned_switch_plan()))){
            const auto &v=draft.operation()<=2?r.owned_tag_plan():r.owned_switch_plan();
            if(v.workspace_id()!=id.toStdString()||v.operation()!=draft.operation()||v.name()!=draft.name()||!v.independently_restored()||!v.same_commit_no_worktree_write()||!v.unsigned_()||
                (!hexOid(v.target_oid(),40)&&!hexOid(v.target_oid(),64))||!hexOid(v.object_oid(),int(v.target_oid().size()))||v.plan_id().size()!=32||v.receipt_digest().size()!=32||v.challenge().size()!=32){
                review->setText(tr("候选核验响应无效"));refresh();return;}
            plan=v;submitted=false;review->setText(tr("独立恢复及原始索引备份已核验。\n名称：%1\n目标提交：%2\n对象：%3\n之前 HEAD：%4\n工作文件和索引保持原样。")
                .arg(QString::fromStdString(v.name()),QString::fromStdString(v.target_oid()),QString::fromStdString(v.object_oid()),QString::fromStdString(v.previous_head_ref())));
        }else if(p==Confirm||p==Recover){
            int op=p==Confirm&&plan?plan->operation():recoverOp;
            bool present=p==Confirm?(op<=2?r.has_owned_tag_confirm():r.has_owned_switch_confirm()):(op<=2?r.has_owned_tag_recover():r.has_owned_switch_recover());
            if(!present){review->setText(tr("未核验回执"));refresh();return;}
            const auto &v=p==Confirm?(op<=2?r.owned_tag_confirm():r.owned_switch_confirm()):(op<=2?r.owned_tag_recover():r.owned_switch_recover());
            bool complete=v.state()==FIRST_COMMIT_TASK_STATE_COMPLETED;
            if(v.workspace_id()!=id.toStdString()||v.operation()!=op||v.task_id()<=0||v.sequence()<=0||v.plan_id().size()!=32||
                (p==Confirm&&(!plan||v.plan_id()!=plan->plan_id()))||
                (complete&&(!hexOid(v.verified_target_oid(),40)&&!hexOid(v.verified_target_oid(),64)))||
                (complete&&p==Confirm&&plan&&v.verified_target_oid()!=plan->target_oid())||
                (complete&&op<=2&&p==Confirm&&plan&&(v.verified_name()!=plan->name()||v.verified_object_oid()!=plan->object_oid()))||
                (complete&&op==3&&(v.detached()||v.verified_head_ref().empty()))||(complete&&op==4&&(!v.detached()||!v.verified_head_ref().empty()))){
                review->setText(tr("回执无效，请只读核验。"));refresh();return;}
            review->setText(complete?tr("任务 %1 · 已核验。\n%2\n目标提交：%3").arg(v.task_id()).arg(op<=2?QString::fromStdString(v.verified_name()):v.detached()?tr("分离 HEAD"):QString::fromStdString(v.verified_head_ref()),QString::fromStdString(v.verified_target_oid())):
                tr("任务 %1 · %2。不自动重放。").arg(v.task_id()).arg(state(v.state())));
            if(complete){plan.reset();consent->setChecked(false);if(op<4){mode->setCurrentIndex(op);name->clear();message->clear();}}
        }else review->setText(tr("意外核心响应，不会自动重放。"));refresh();
    });
    QObject::connect(mode,&QComboBox::currentIndexChanged,&d,[&](int){refresh();});QObject::connect(name,&QLineEdit::textChanged,&d,[&](const QString&){refresh();});QObject::connect(message,&QPlainTextEdit::textChanged,&d,refresh);QObject::connect(consent,&QCheckBox::toggled,&d,[&](bool){refresh();});
    QObject::connect(planButton,&QPushButton::clicked,&d,[&]{if(!planButton->isEnabled())return;draft.Clear();draft.set_workspace_id(id.toStdString());draft.set_operation(operation());draft.set_name(name->text().toStdString());if(operation()==2)draft.set_message(message->toPlainText().toUtf8().toStdString());draft.set_explicit_scoped(true);start(Plan);});
    QObject::connect(confirm,&QPushButton::clicked,&d,[&]{if(!confirm->isEnabled()||!plan)return;
        QMessageBox box(QMessageBox::Question,tr("最终确认限定操作"),tr("仅执行已核验本地标签或同提交 HEAD 变化；不修改工作文件，不推送。"),QMessageBox::Yes|QMessageBox::No,&d);
        box.setDefaultButton(QMessageBox::No);if(box.exec()!=QMessageBox::Yes)return;Request r;auto *q=plan->operation()<=2?r.mutable_owned_tag_confirm():r.mutable_owned_switch_confirm();
        q->set_workspace_id(plan->workspace_id());q->set_operation(plan->operation());q->set_plan_id(plan->plan_id());q->set_receipt_digest(plan->receipt_digest());q->set_challenge(plan->challenge());q->set_explicitly_confirmed(true);submitted=true;send(std::move(r),Confirm,planGen);});
    QObject::connect(recover,&QPushButton::clicked,&d,[&]{if(recover->isEnabled()){recoverOp=operation();start(Recover);}});
#ifdef Q_OS_LINUX
    QObject::connect(progress,&QPushButton::clicked,&d,[&]{if(phase==Idle&&!plan){progressFollow=true;d.accept();}});
#endif
    QObject::connect(close,&QPushButton::clicked,&d,&QDialog::reject);refresh();d.exec();QObject::disconnect(&core,nullptr,&d,nullptr);core.closeSession();
#ifdef Q_OS_LINUX
    if(progressFollow)showOwnedNavProgressDialog(parent,gitPath,id);
#endif
}


namespace {
class OwnedNavProgressDialog final:public QDialog{
    CoreClient core_;
    QString gitPath_;
    QLineEdit *workspace_,*name_;
    QComboBox *mode_,*history_;
    QCheckBox *consent_,*retain_;
    QPushButton *prepare_,*confirm_,*read_,*hide_;
    QLabel *report_;
    enum Phase{Idle,Hello,Plan,Confirm};Phase phase_=Idle,next_=Idle;
    bool hello_=false;quint64 handshakeEpoch_=0,terminalEpoch_=0,readTerminalEpoch_=0,serial_=0,generation_=0,request_=0,requestGen_=0,planGen_=0,readId_=0,readGen_=0;
    OwnedNavPlanRequest draft_;
    std::optional<OwnedNavPlan> plan_;
    std::optional<OwnedNavProgressQuery> selected_,readScope_;
    static QString labelState(int s){if(s==FIRST_COMMIT_TASK_STATE_COMPLETED)return tr("已核验原自有导航");return s?state(static_cast<FirstCommitTaskState>(s)):tr("尚无实际任务终态");}
    static bool same(const OwnedNavProgressQuery &a,const OwnedNavProgressQuery &b){
        return a.workspace_id()==b.workspace_id()&&a.operation()==b.operation()&&a.plan_id()==b.plan_id()&&a.receipt_digest()==b.receipt_digest()&&
            (!a.task_id()||!b.task_id()||a.task_id()==b.task_id());
    }
    bool send(Request q,Phase p,quint64 gen){
        q.set_request_id(++serial_);q.set_generation(gen);request_=serial_;requestGen_=gen;phase_=p;
        if(!core_.send(q)){phase_=Idle;request_=0;plan_.reset();report_->setText(tr("核心不可用；不自动重放。"));refresh();return false;}refresh();return true;
    }
    void refresh(){
        const bool editing=phase_==Idle&&!plan_&&!readId_;
        workspace_->setEnabled(editing);name_->setEnabled(editing);mode_->setEnabled(editing);consent_->setEnabled(editing);retain_->setEnabled(editing);
        prepare_->setEnabled(editing&&idValid(workspace_->text().toStdString())&&!name_->text().isEmpty()&&consent_->isChecked()&&!gitPath_.isEmpty());
        confirm_->setEnabled(phase_==Idle&&plan_.has_value()&&!readId_);history_->setEnabled(phase_==Idle&&!plan_&&!readId_);
        read_->setEnabled(selected_.has_value()&&!readId_&&(phase_==Idle||phase_==Confirm));
        const QSignalBlocker block(history_);history_->clear();history_->addItem(tr("选择原任务（只读）"));
        for(const auto &r:core_.taskAudit().ownedNavRecords()){
            auto text=tr("%1 · %2 · 历史记录：%3（须只读核验）").arg(QString::fromStdString(r.selector.workspace_id()),r.selector.operation()==3?tr("同提交切换"):tr("分离 HEAD"),labelState(r.recorded));
            history_->addItem(text,QByteArray::fromStdString(r.selector.SerializeAsString()));
            if(selected_&&same(*selected_,r.selector)){history_->setCurrentIndex(history_->count()-1);if(r.selector.task_id())selected_->set_task_id(r.selector.task_id());}
        }
    }
    void handshake(Phase next){
        next_=next;phase_=Hello;refresh();
        const auto attempt=++handshakeEpoch_;QTimer::singleShot(15000,this,[this,attempt]{if(phase_==Hello&&handshakeEpoch_==attempt){phase_=Idle;request_=0;hello_=false;core_.closeSession();report_->setText(tr("握手未核验；请明确重新只读查询。"));refresh();}});
        if(!core_.ready())core_.start();else sendHello();
    }
    void sendHello(){
        if(phase_!=Hello||request_)return;
        Request q;q.mutable_hello()->set_major(1);q.mutable_hello()->set_git_executable(gitPath_.toStdString());send(std::move(q),Hello,++generation_);
    }
    void sendPlan(){Request q;*q.mutable_owned_switch_plan()=draft_;planGen_=++generation_;send(std::move(q),Plan,planGen_);}
    void requestRead(){
        if(!selected_||readId_||(phase_!=Idle&&phase_!=Confirm))return;
        if(!hello_){if(phase_==Idle){readScope_=selected_;handshake(Idle);}return;}
        readScope_=selected_;Request q;*q.mutable_owned_nav_progress()=*readScope_;q.set_request_id(++serial_);q.set_generation(++generation_);
        readId_=q.request_id();readGen_=q.generation();readTerminalEpoch_=terminalEpoch_;
        if(!core_.send(q)){readId_=0;readScope_.reset();report_->setText(tr("只读核验尚未发送；不自动重试。"));}refresh();
    }
    void received(const Response &r){
        if(readId_&&r.request_id()==readId_&&r.generation()==readGen_){
            readId_=0;const auto scope=readScope_;readScope_.reset();
            if(readTerminalEpoch_!=terminalEpoch_){refresh();return;}
            if(scope&&r.has_owned_nav_progress()&&core_.taskAudit().ownedNavObserved(*scope,r.owned_nav_progress())){
                const auto &v=r.owned_nav_progress();
                if(selected_&&same(*selected_,*scope)&&readTerminalEpoch_==terminalEpoch_){
                    selected_->set_task_id(v.task_id());
                    report_->setText(tr("原自有任务 %1 · 序列 %2\n持久阶段 %3（历史观察，不证明当前子进程存活）\n记录：%4\n当前核验：%5%6\n不重新执行。")
                        .arg(v.task_id()).arg(v.sequence()).arg(v.durable_phase()).arg(labelState(v.recorded_state()),labelState(v.observed_state()),
                            v.readback_fresh()?tr(" · 刚完成独立读回"):tr(" · 非本次新读回")));
                }
            }else if(scope&&selected_&&same(*selected_,*scope)&&readTerminalEpoch_==terminalEpoch_)report_->setText(tr("所选原任务当前未核验；保留历史，不重试执行。"));
            refresh();return;
        }
        if(!request_||r.request_id()!=request_||r.generation()!=requestGen_)return;
        auto p=phase_;request_=0;phase_=Idle;if(p==Confirm)++terminalEpoch_;
        if(r.has_failure()){plan_.reset();report_->setText(tr("本次操作未核验；保留原任务，只读检查，不自动执行。"));refresh();return;}
        if(p==Hello){
            if(!r.has_hello()||r.hello().major()!=1||!r.hello().read_only()){report_->setText(tr("核心握手无效"));refresh();return;}
            hello_=true;if(next_==Plan)sendPlan();else requestRead();return;
        }
        if(p==Plan&&r.has_owned_switch_plan()){
            const auto &v=r.owned_switch_plan();const auto width=int(v.target_oid().size());
            if(v.workspace_id()!=draft_.workspace_id()||v.operation()!=draft_.operation()||v.name()!=draft_.name()||!v.durable_progress()||
               !v.independently_restored()||!v.same_commit_no_worktree_write()||!v.unsigned_()||(width!=40&&width!=64)||!hexOid(v.target_oid(),width)||
               !hexOid(v.object_oid(),width)||v.plan_id().size()!=32||v.receipt_digest().size()!=32||v.challenge().size()!=32){
                report_->setText(tr("候选范围未通过核验。"));refresh();return;
            }
            plan_=v;report_->setText(tr("已独立核验备份与同提交候选。\n目标：%1\n原 HEAD：%2\n必须明确确认后才执行一次。")
                .arg(QString::fromStdString(v.name()),QString::fromStdString(v.previous_head_ref())));
        }else if(p==Confirm&&r.has_owned_switch_confirm()&&plan_&&selected_){
            const auto &v=r.owned_switch_confirm();const auto &x=*plan_;
            const bool shape=v.workspace_id()==x.workspace_id()&&v.operation()==x.operation()&&v.plan_id()==x.plan_id()&&v.task_id()>0&&v.sequence()>0&&
                (v.state()!=FIRST_COMMIT_TASK_STATE_COMPLETED||(v.verified_target_oid()==x.target_oid()&&
                    (x.operation()==3?!v.detached()&&v.verified_head_ref()=="refs/heads/"+x.name():v.detached()&&v.verified_head_ref().empty())));
            if(shape&&core_.taskAudit().ownedNavTerminal(*selected_,v)){
                selected_->set_task_id(v.task_id());report_->setText(tr("原自有任务 %1 · %2\n保留原任务记录；本次确认不会重放。").arg(v.task_id()).arg(labelState(v.state())));
            }else report_->setText(tr("原任务终态未核验；请明确只读查询，不重放。"));
            plan_.reset();consent_->setChecked(false);
        }else{plan_.reset();report_->setText(tr("意外回应；不自动执行。"));}
        refresh();
    }
public:
    OwnedNavProgressDialog(QWidget *parent,const QString &gitPath,const QString &hint):QDialog(parent),core_(this),gitPath_(gitPath){
        setObjectName("ownedNavProgressDialog");setWindowTitle(tr("应用自有导航 · 持久进度（仅同提交）"));resize(720,520);setModal(false);
        auto *l=new QVBoxLayout(this);auto *notice=new QLabel(tr("仅限已登记应用自有临时工作区。关闭本视图只隐藏，不取消或重放。不是当前普通仓库，不联网、不修改工作文件或索引。重启后未核实的任务保持未知。"),this);notice->setWordWrap(true);l->addWidget(notice);
        workspace_=new QLineEdit(hint,this);workspace_->setObjectName("ownedNavProgressWorkspace");workspace_->setMaxLength(16);workspace_->setPlaceholderText(tr("原自有工作区标识"));l->addWidget(workspace_);
        mode_=new QComboBox(this);mode_->setObjectName("ownedNavProgressOperation");mode_->addItem(tr("同提交分支切换"),3);mode_->addItem(tr("同提交标签分离 HEAD"),4);l->addWidget(mode_);
        name_=new QLineEdit(this);name_->setObjectName("ownedNavProgressName");name_->setPlaceholderText(tr("已核验分支或标签短名称"));name_->setMaxLength(80);l->addWidget(name_);
        consent_=new QCheckBox(tr("明确选择这一个自有同提交导航范围"),this);consent_->setObjectName("ownedNavProgressConsent");l->addWidget(consent_);
        retain_=new QCheckBox(tr("本地保存本次只读任务标识（不保存确认凭据，供重启核验）"),this);retain_->setObjectName("ownedNavProgressRetain");l->addWidget(retain_);
        prepare_=new QPushButton(tr("生成独立备份及候选"),this);prepare_->setObjectName("ownedNavProgressPrepare");l->addWidget(prepare_);
        confirm_=new QPushButton(tr("明确确认一次执行"),this);confirm_->setObjectName("ownedNavProgressConfirm");l->addWidget(confirm_);
        history_=new QComboBox(this);history_->setObjectName("ownedNavProgressHistory");l->addWidget(history_);
        read_=new QPushButton(tr("只读核验原任务"),this);read_->setObjectName("ownedNavProgressRead");l->addWidget(read_);
        report_=new QLabel(tr("没有执行任务；可选择原只读记录。"),this);report_->setObjectName("ownedNavProgressReport");report_->setTextFormat(Qt::PlainText);report_->setWordWrap(true);report_->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(report_);
        hide_=new QPushButton(tr("隐藏视图（不取消）"),this);hide_->setObjectName("ownedNavProgressHide");l->addWidget(hide_);
        connect(&core_,&CoreClient::online,this,[this]{sendHello();});
        connect(&core_,&CoreClient::offline,this,[this](const QString &){phase_=Idle;hello_=false;request_=readId_=0;++terminalEpoch_;plan_.reset();readScope_.reset();report_->setText(tr("核心连接结束；执行结果未知。保留原任务，只读核验，不重放。"));refresh();});
        connect(&core_,&CoreClient::response,this,[this](const Response &r){received(r);});
        connect(workspace_,&QLineEdit::textChanged,this,[this]{refresh();});connect(name_,&QLineEdit::textChanged,this,[this]{refresh();});connect(mode_,&QComboBox::currentIndexChanged,this,[this]{refresh();});connect(consent_,&QCheckBox::toggled,this,[this]{refresh();});
        connect(prepare_,&QPushButton::clicked,this,[this]{if(!prepare_->isEnabled())return;
            draft_.Clear();draft_.set_workspace_id(workspace_->text().toStdString());draft_.set_operation(mode_->currentData().toInt());draft_.set_name(name_->text().toStdString());draft_.set_explicit_scoped(true);draft_.set_durable_progress(true);
            selected_.reset();if(hello_)sendPlan();else handshake(Plan);});
        connect(confirm_,&QPushButton::clicked,this,[this]{if(!confirm_->isEnabled()||!plan_)return;
            const auto before=plan_->SerializeAsString();QMessageBox box(QMessageBox::Question,tr("确认一次自有导航"),tr("只执行原已核验同提交导航；不改变普通仓库。"),QMessageBox::Yes|QMessageBox::No,this);box.setDefaultButton(QMessageBox::No);
            if(box.exec()!=QMessageBox::Yes||phase_!=Idle||!plan_||plan_->SerializeAsString()!=before)return;
            OwnedNavProgressQuery scope;scope.set_workspace_id(plan_->workspace_id());scope.set_operation(plan_->operation());scope.set_plan_id(plan_->plan_id());scope.set_receipt_digest(plan_->receipt_digest());
            if(!core_.taskAudit().ownedNavSubmitted(scope,retain_->isChecked())){report_->setText(tr("任务标识未能登记；未执行。"));return;}
            selected_=scope;Request q;auto *v=q.mutable_owned_switch_confirm();v->set_workspace_id(scope.workspace_id());v->set_operation(scope.operation());v->set_plan_id(scope.plan_id());v->set_receipt_digest(scope.receipt_digest());v->set_challenge(plan_->challenge());v->set_explicitly_confirmed(true);
            report_->setText(tr("一次明确确认已提交；实际进度尚待核验。"));send(std::move(q),Confirm,planGen_);});
        connect(history_,&QComboBox::currentIndexChanged,this,[this](int i){if(phase_!=Idle||plan_||readId_)return;if(i<=0){selected_.reset();report_->setText(tr("未选择原任务；没有发送查询。"));refresh();return;}OwnedNavProgressQuery q;auto bytes=history_->itemData(i).toByteArray();if(q.ParseFromArray(bytes.constData(),int(bytes.size()))){selected_=q;report_->setText(tr("已选择原任务；当前状态须明确只读核验。"));refresh();}});
        connect(read_,&QPushButton::clicked,this,[this]{requestRead();});connect(hide_,&QPushButton::clicked,this,[this]{hide();});refresh();
    }
    ~OwnedNavProgressDialog()override{
        // CoreClient may process pipe output during its own blocking destructor.
        // Disconnect every UI receiver while all dialog members are still alive.
        QObject::disconnect(&core_,nullptr,this,nullptr);core_.closeSession();
    }
    void reopen(const QString &gitHint,const QString &hint){if(phase_==Idle&&!plan_&&!selected_&&!hello_&&!gitHint.isEmpty())gitPath_=gitHint;if(phase_==Idle&&!plan_&&!selected_&&workspace_->text().isEmpty()&&!hint.isEmpty())workspace_->setText(hint);refresh();show();raise();activateWindow();}
    void reject()override{hide();}
protected:
    void closeEvent(QCloseEvent *e)override{e->ignore();hide();}
};
}
void showOwnedNavProgressDialog(QWidget *parent,const QString &gitExecutableHint,const QString &workspaceHint){
#ifdef Q_OS_LINUX
    if(!parent)return;
    auto *d=dynamic_cast<OwnedNavProgressDialog*>(parent->findChild<QDialog*>("ownedNavProgressDialog",Qt::FindDirectChildrenOnly));
    if(!d)d=new OwnedNavProgressDialog(parent,gitExecutableHint,workspaceHint);
    d->reopen(gitExecutableHint,workspaceHint);
#else
    Q_UNUSED(parent);Q_UNUSED(gitExecutableHint);Q_UNUSED(workspaceHint);
#endif
}

static void showOwnedRevertDialog(QWidget *parent,const QString &gitPath,const QString &id){
    QDialog d(parent);d.setWindowTitle(tr("应用自有工作区 · 还原一次提交"));d.resize(740,560);CoreClient core(&d);auto *l=new QVBoxLayout(&d);
    auto *notice=new QLabel(tr("仅限最近一次已核验自有后续提交（尚未执行后续分支、标签或检出）。反向暂存其唯一父提交的原始内容，之后另行确认创建新的反向提交；原提交不被改写，工作文件原样保留。不执行普通仓库还原、冲突合并、重置或强制覆盖。"),&d);
    notice->setWordWrap(true);notice->setTextFormat(Qt::PlainText);l->addWidget(notice);auto *workspace=new QLineEdit(id,&d);workspace->setReadOnly(true);l->addWidget(workspace);
    auto *mode=new QComboBox(&d);mode->addItems({tr("复核反向暂存"),tr("复核新反向提交")});l->addWidget(mode);
    auto *reason=new QPlainTextEdit(&d);reason->setPlaceholderText(tr("可选补充还原原因（新提交固定包含原提交标识）"));reason->setMaximumHeight(90);l->addWidget(reason);
    auto *consent=new QCheckBox(tr("明确选择该自有提交的完整反向内容，保留历史及工作文件"),&d);l->addWidget(consent);
    auto *planButton=new QPushButton(tr("生成独立备份与候选复核"),&d);l->addWidget(planButton);
    auto *review=new QLabel(tr("尚未核验。"),&d);review->setTextFormat(Qt::PlainText);review->setWordWrap(true);review->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(review);
    auto *confirm=new QPushButton(tr("确认此已复核单项操作"),&d);l->addWidget(confirm);
    auto *recover=new QPushButton(tr("按所选阶段只读核验回执"),&d);l->addWidget(recover);auto *replayNext=new QPushButton(tr("后续：重放原提交"),&d);l->addWidget(replayNext);bool replayFollow=false,revertCompleted=false;auto *close=new QPushButton(tr("关闭"),&d);l->addWidget(close);
    enum Phase{Idle,Hello,Plan,Confirm,Recover};Phase phase=Idle,next=Idle;quint64 serial=0,gen=0,pending=0,pendingGen=0,planGen=0;
    bool handshaken=false,submitted=false,recoverCommit=false;std::optional<OwnedRevertPlan> plan;OwnedRevertPlanRequest draft;
    auto refresh=[&]{bool busy=phase!=Idle;mode->setEnabled(!busy&&!plan);reason->setReadOnly(busy||plan||mode->currentIndex()==0);consent->setEnabled(!busy&&!plan);
        planButton->setEnabled(!busy&&!plan&&consent->isChecked());confirm->setEnabled(!busy&&plan&&!submitted);recover->setEnabled(!busy&&!plan);replayNext->setEnabled(!busy&&!plan&&revertCompleted);};
    auto send=[&](Request r,Phase p,quint64 g){r.set_request_id(++serial);r.set_generation(g);phase=p;pending=serial;pendingGen=g;if(!core.send(r)){phase=Idle;review->setText(tr("核心不可用；不会自动重放。"));}refresh();};
    std::function<void(Phase)> start;
    start=[&](Phase p){if(!handshaken){next=p;phase=Hello;refresh();if(!core.ready())core.start();else{Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath.toStdString());send(std::move(r),Hello,++gen);}return;}
        Request r;if(p==Plan){*r.mutable_owned_revert_plan()=draft;planGen=++gen;send(std::move(r),Plan,planGen);}
        else if(p==Recover){auto *q=r.mutable_owned_revert_recover();q->set_workspace_id(id.toStdString());q->set_commit(recoverCommit);send(std::move(r),Recover,++gen);}
    };
    QObject::connect(&core,&CoreClient::online,&d,[&]{if(phase!=Hello)return;Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath.toStdString());send(std::move(r),Hello,++gen);});
    QObject::connect(&core,&CoreClient::offline,&d,[&](const QString&t){phase=Idle;handshaken=false;review->setText(t+tr("。请保留标识，只读核验，不自动重放。"));refresh();});
    QObject::connect(&core,&CoreClient::response,&d,[&](const Response&r){
        if(phase==Idle||r.request_id()!=pending||r.generation()!=pendingGen)return;auto p=phase;phase=Idle;
        if(r.has_failure()){review->setText(QString::fromStdString(r.failure().message())+tr("。未证明成功；不自动重放。"));refresh();return;}
        if(p==Hello){if(!r.has_hello()||r.hello().major()!=1||!r.hello().read_only()){review->setText(tr("握手无效"));refresh();return;}handshaken=true;start(next);return;}
        if(p==Plan&&r.has_owned_revert_plan()){
            const auto &v=r.owned_revert_plan();if(!v.has_candidate()){review->setText(tr("候选无效"));refresh();return;}const auto &x=v.candidate();
            int len=int(v.original_commit_oid().size());
            if(x.workspace_id()!=id.toStdString()||x.commit()!=draft.commit()||!x.independently_restored()||!x.worktree_unchanged()||
                (!hexOid(v.original_commit_oid(),40)&&!hexOid(v.original_commit_oid(),64))||!hexOid(v.parent_commit_oid(),len)||!hexOid(v.inverse_tree_oid(),len)||!hexOid(x.candidate_oid(),len)||
                v.fixed_author()!="GitDock Owned Workspace <owned@example.invalid>"||x.plan_id().size()!=32||x.receipt_digest().size()!=32||x.challenge().size()!=32||
                (x.commit()&&(x.expected_old_oid()!=v.original_commit_oid()||x.tree_oid()!=v.inverse_tree_oid()||v.message().empty()))){
                review->setText(tr("候选复核响应无效"));refresh();return;}
            plan=v;submitted=false;review->setText(tr("独立恢复已核验。\n原提交：%1\n原父提交：%2\n反向结果树：%3\n候选对象：%4\n固定作者：%5\n工作文件保持原样。")
                .arg(QString::fromStdString(v.original_commit_oid()),QString::fromStdString(v.parent_commit_oid()),QString::fromStdString(v.inverse_tree_oid()),QString::fromStdString(x.candidate_oid()),QString::fromStdString(v.fixed_author()))+
                (x.commit()?tr("\n新提交说明：%1").arg(QString::fromStdString(v.message())):QString{}));
        }else if((p==Confirm&&r.has_owned_revert_confirm())||(p==Recover&&r.has_owned_revert_recover())){
            const auto &v=p==Confirm?r.owned_revert_confirm():r.owned_revert_recover();bool commit=p==Confirm&&plan?plan->candidate().commit():recoverCommit;bool complete=v.state()==FIRST_COMMIT_TASK_STATE_COMPLETED;
            if(v.workspace_id()!=id.toStdString()||v.task_id()<=0||v.sequence()<=0||v.plan_id().size()!=32||
                (p==Confirm&&(!plan||v.plan_id()!=plan->candidate().plan_id()))||
                (complete&&(!hexOid(v.verified_staged_oid(),40)&&!hexOid(v.verified_staged_oid(),64)))||
                (complete&&commit&&(!hexOid(v.verified_commit_oid(),40)&&!hexOid(v.verified_commit_oid(),64)))||
                (complete&&p==Confirm&&plan&&(commit?v.verified_commit_oid()!=plan->candidate().candidate_oid():v.verified_staged_oid()!=plan->candidate().candidate_oid()))){
                review->setText(tr("回执不一致，请只读核验。"));refresh();return;}
            review->setText(complete?tr("任务 %1 · 已核验%2\n对象：%3").arg(v.task_id()).arg(commit?tr("新反向提交"):tr("反向暂存"),QString::fromStdString(commit?v.verified_commit_oid():v.verified_staged_oid())):
                tr("任务 %1 · %2。不自动重放。").arg(v.task_id()).arg(state(v.state())));
            if(complete){if(commit)revertCompleted=true;plan.reset();consent->setChecked(false);if(!commit)mode->setCurrentIndex(1);}
        }else review->setText(tr("意外核心响应，不自动重放。"));refresh();
    });
    QObject::connect(mode,&QComboBox::currentIndexChanged,&d,[&](int){refresh();});QObject::connect(consent,&QCheckBox::toggled,&d,[&](bool){refresh();});
    QObject::connect(planButton,&QPushButton::clicked,&d,[&]{if(!planButton->isEnabled())return;draft.Clear();draft.set_workspace_id(id.toStdString());draft.set_commit(mode->currentIndex()==1);if(draft.commit())draft.set_reason(reason->toPlainText().toUtf8().toStdString());draft.set_explicitly_inverse(true);start(Plan);});
    QObject::connect(confirm,&QPushButton::clicked,&d,[&]{if(!confirm->isEnabled()||!plan)return;QMessageBox box(QMessageBox::Question,tr("最终确认反向操作"),plan->candidate().commit()?tr("只创建已核验反向内容的新提交，不改写原提交。"):tr("只暂存已核验的完整反向内容，工作文件与 HEAD 不变。"),QMessageBox::Yes|QMessageBox::No,&d);
        box.setDefaultButton(QMessageBox::No);if(box.exec()!=QMessageBox::Yes)return;Request r;auto *q=r.mutable_owned_revert_confirm();const auto &x=plan->candidate();q->set_workspace_id(x.workspace_id());q->set_commit(x.commit());q->set_plan_id(x.plan_id());q->set_receipt_digest(x.receipt_digest());q->set_challenge(x.challenge());q->set_explicitly_confirmed(true);submitted=true;send(std::move(r),Confirm,planGen);});
    QObject::connect(recover,&QPushButton::clicked,&d,[&]{if(recover->isEnabled()){recoverCommit=mode->currentIndex()==1;start(Recover);}});
    QObject::connect(replayNext,&QPushButton::clicked,&d,[&]{if(replayNext->isEnabled()){replayFollow=true;d.accept();}});QObject::connect(close,&QPushButton::clicked,&d,&QDialog::reject);refresh();d.exec();QObject::disconnect(&core,nullptr,&d,nullptr);core.closeSession();if(replayFollow)showOwnedReplayDialog(parent,gitPath,id);
}

static void showOwnedReplayDialog(QWidget *parent,const QString &gitPath,const QString &id){
    QDialog d(parent);d.setWindowTitle(tr("应用自有工作区 · 重放原提交"));d.resize(740,560);CoreClient core(&d);auto *l=new QVBoxLayout(&d);
    auto *notice=new QLabel(tr("仅限已核验自有重放提交及其原提交。先暂存原提交的完整内容，再独立确认新提交；保留原始作者与来源、工作文件和历史。普通仓库、任意版本与冲突处理仍不受支持。"),&d);
    notice->setWordWrap(true);notice->setTextFormat(Qt::PlainText);l->addWidget(notice);auto *workspace=new QLineEdit(id,&d);workspace->setReadOnly(true);l->addWidget(workspace);
    auto *mode=new QComboBox(&d);mode->addItems({tr("复核重放暂存"),tr("复核新重放提交")});l->addWidget(mode);
    auto *consent=new QCheckBox(tr("明确选择该自有提交的完整重放内容，保留历史及工作文件"),&d);l->addWidget(consent);
    auto *planButton=new QPushButton(tr("生成独立备份与候选复核"),&d);l->addWidget(planButton);
    auto *review=new QLabel(tr("尚未核验。"),&d);review->setTextFormat(Qt::PlainText);review->setWordWrap(true);review->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(review);
    auto *confirm=new QPushButton(tr("确认此已复核单项操作"),&d);l->addWidget(confirm);
    auto *recover=new QPushButton(tr("按所选阶段只读核验回执"),&d);l->addWidget(recover);auto *close=new QPushButton(tr("关闭"),&d);l->addWidget(close);
    enum Phase{Idle,Hello,Plan,Confirm,Recover};Phase phase=Idle,next=Idle;quint64 serial=0,gen=0,pending=0,pendingGen=0,planGen=0;
    bool handshaken=false,submitted=false,recoverCommit=false;std::optional<OwnedReplayPlan> plan;OwnedReplayPlanRequest draft;
    auto refresh=[&]{bool busy=phase!=Idle;mode->setEnabled(!busy&&!plan);consent->setEnabled(!busy&&!plan);
        planButton->setEnabled(!busy&&!plan&&consent->isChecked());confirm->setEnabled(!busy&&plan&&!submitted);recover->setEnabled(!busy&&!plan);};
    auto send=[&](Request r,Phase p,quint64 g){r.set_request_id(++serial);r.set_generation(g);phase=p;pending=serial;pendingGen=g;if(!core.send(r)){phase=Idle;review->setText(tr("核心不可用；不会自动重放。"));}refresh();};
    std::function<void(Phase)> start;
    start=[&](Phase p){if(!handshaken){next=p;phase=Hello;refresh();if(!core.ready())core.start();else{Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath.toStdString());send(std::move(r),Hello,++gen);}return;}
        Request r;if(p==Plan){*r.mutable_owned_replay_plan()=draft;planGen=++gen;send(std::move(r),Plan,planGen);}
        else if(p==Recover){auto *q=r.mutable_owned_replay_recover();q->set_workspace_id(id.toStdString());q->set_commit(recoverCommit);send(std::move(r),Recover,++gen);}
    };
    QObject::connect(&core,&CoreClient::online,&d,[&]{if(phase!=Hello)return;Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath.toStdString());send(std::move(r),Hello,++gen);});
    QObject::connect(&core,&CoreClient::offline,&d,[&](const QString&t){phase=Idle;handshaken=false;review->setText(t+tr("。请保留标识，只读核验，不自动重放。"));refresh();});
    QObject::connect(&core,&CoreClient::response,&d,[&](const Response&r){
        if(phase==Idle||r.request_id()!=pending||r.generation()!=pendingGen)return;auto p=phase;phase=Idle;
        if(r.has_failure()){review->setText(QString::fromStdString(r.failure().message())+tr("。未证明成功；不自动重放。"));refresh();return;}
        if(p==Hello){if(!r.has_hello()||r.hello().major()!=1||!r.hello().read_only()){review->setText(tr("握手无效"));refresh();return;}handshaken=true;start(next);return;}
        if(p==Plan&&r.has_owned_replay_plan()){
            const auto &v=r.owned_replay_plan();if(!v.has_candidate()){review->setText(tr("候选无效"));refresh();return;}const auto &x=v.candidate();
            int len=int(v.original_commit_oid().size());
            if(x.workspace_id()!=id.toStdString()||x.commit()!=draft.commit()||!x.independently_restored()||!x.worktree_unchanged()||
                (!hexOid(v.original_commit_oid(),40)&&!hexOid(v.original_commit_oid(),64))||!hexOid(v.original_parent_oid(),len)||!hexOid(v.result_tree_oid(),len)||!hexOid(x.candidate_oid(),len)||
                v.original_author_header().compare(0,sizeof("author GitDock Owned Workspace <owned@example.invalid> ")-1,"author GitDock Owned Workspace <owned@example.invalid> ")!=0||!hexOid(v.current_inverse_oid(),len)||x.plan_id().size()!=32||x.receipt_digest().size()!=32||x.challenge().size()!=32||
                (x.commit()&&(x.expected_old_oid()!=v.current_inverse_oid()||x.tree_oid()!=v.result_tree_oid()||v.message().empty()))){
                review->setText(tr("候选复核响应无效"));refresh();return;}
            plan=v;submitted=false;review->setText(tr("独立恢复已核验。\n原提交：%1\n原父提交：%2\n重放结果树：%3\n候选对象：%4\n原始作者：%5\n工作文件保持原样。")
                .arg(QString::fromStdString(v.original_commit_oid()),QString::fromStdString(v.original_parent_oid()),QString::fromStdString(v.result_tree_oid()),QString::fromStdString(x.candidate_oid()),QString::fromStdString(v.original_author_header()))+
                tr("\n当前反向提交：%1\n新提交来源及说明：%2").arg(QString::fromStdString(v.current_inverse_oid()),QString::fromStdString(v.message())));
        }else if((p==Confirm&&r.has_owned_replay_confirm())||(p==Recover&&r.has_owned_replay_recover())){
            const auto &v=p==Confirm?r.owned_replay_confirm():r.owned_replay_recover();bool commit=p==Confirm&&plan?plan->candidate().commit():recoverCommit;bool complete=v.state()==FIRST_COMMIT_TASK_STATE_COMPLETED;
            if(v.workspace_id()!=id.toStdString()||v.task_id()<=0||v.sequence()<=0||v.plan_id().size()!=32||
                (p==Confirm&&(!plan||v.plan_id()!=plan->candidate().plan_id()))||
                (complete&&(!hexOid(v.verified_staged_oid(),40)&&!hexOid(v.verified_staged_oid(),64)))||
                (complete&&commit&&(!hexOid(v.verified_commit_oid(),40)&&!hexOid(v.verified_commit_oid(),64)))||
                (complete&&p==Confirm&&plan&&(commit?v.verified_commit_oid()!=plan->candidate().candidate_oid():v.verified_staged_oid()!=plan->candidate().candidate_oid()))){
                review->setText(tr("回执不一致，请只读核验。"));refresh();return;}
            review->setText(complete?tr("任务 %1 · 已核验%2\n对象：%3").arg(v.task_id()).arg(commit?tr("新重放提交"):tr("重放暂存"),QString::fromStdString(commit?v.verified_commit_oid():v.verified_staged_oid())):
                tr("任务 %1 · %2。不自动重放。").arg(v.task_id()).arg(state(v.state())));
            if(complete){plan.reset();consent->setChecked(false);if(!commit)mode->setCurrentIndex(1);}
        }else review->setText(tr("意外核心响应，不自动重放。"));refresh();
    });
    QObject::connect(mode,&QComboBox::currentIndexChanged,&d,[&](int){refresh();});QObject::connect(consent,&QCheckBox::toggled,&d,[&](bool){refresh();});
    QObject::connect(planButton,&QPushButton::clicked,&d,[&]{if(!planButton->isEnabled())return;draft.Clear();draft.set_workspace_id(id.toStdString());draft.set_commit(mode->currentIndex()==1);draft.set_explicitly_replay(true);start(Plan);});
    QObject::connect(confirm,&QPushButton::clicked,&d,[&]{if(!confirm->isEnabled()||!plan)return;QMessageBox box(QMessageBox::Question,tr("最终确认重放操作"),plan->candidate().commit()?tr("只创建已核验重放内容的新提交，不改写原提交。"):tr("只暂存已核验的完整重放内容，工作文件与 HEAD 不变。"),QMessageBox::Yes|QMessageBox::No,&d);
        box.setDefaultButton(QMessageBox::No);if(box.exec()!=QMessageBox::Yes)return;Request r;auto *q=r.mutable_owned_replay_confirm();const auto &x=plan->candidate();q->set_workspace_id(x.workspace_id());q->set_commit(x.commit());q->set_plan_id(x.plan_id());q->set_receipt_digest(x.receipt_digest());q->set_challenge(x.challenge());q->set_explicitly_confirmed(true);submitted=true;send(std::move(r),Confirm,planGen);});
    QObject::connect(recover,&QPushButton::clicked,&d,[&]{if(recover->isEnabled()){recoverCommit=mode->currentIndex()==1;start(Recover);}});
    QObject::connect(close,&QPushButton::clicked,&d,&QDialog::reject);refresh();d.exec();QObject::disconnect(&core,nullptr,&d,nullptr);core.closeSession();
}

static bool showOrdinaryFirstDialogImpl(QWidget *parent,const QString &gitPath,const QString &repoPath,const std::vector<std::string> &pathKeys,const QString &message,bool multi,FirstCommitRemoteReview::Receipt *remoteAuthority){
    if(remoteAuthority)remoteAuthority->verifiedCommit.clear();
    auto keys=pathKeys;std::sort(keys.begin(),keys.end());const std::string pathKey=keys.size()==1?keys.front():std::string{};
    QDialog d(parent);d.setWindowTitle(multi?tr("普通仓库 · 多文件首次提交"):tr("普通仓库 · 严格首次提交"));d.resize(800,670);CoreClient core(&d);auto *l=new QVBoxLayout(&d);
    auto *notice=new QLabel(multi?tr("只支持受信任直接 Linux 未出生 main 仓库，最多四个根层普通文件，必须明确选择全部暂存成员。暂存内容和实际工作文件分别独立备份恢复；首次提交仅使用暂存内容，保留未暂存的工作文件。默认无额外工作文件；可单独选择严格四文件模式，保留一项字面共享规则忽略文件。存在任意源钩子时拒绝，不执行、不绕过；不推送、不自动重试。"):tr("只支持受信任的直接 Linux 未出生 main 仓库、单个根层普通暂存文件、工作文件与暂存内容相同且没有额外文件。复核时生成独立私有备份与原始索引副本。提交后索引和工作文件不变，不推送、不调用钩子、不自动重试。"),&d);
    notice->setTextFormat(Qt::PlainText);notice->setWordWrap(true);l->addWidget(notice);
    QStringList paths;for(const auto &key:keys)paths.append(QString::fromUtf8(key.data(),int(key.size())));auto *scope=new QLabel(tr("仓库：%1\n已选全部暂存文件：%2").arg(repoPath,paths.join(", ")),&d);scope->setTextFormat(Qt::PlainText);scope->setWordWrap(true);l->addWidget(scope);
    auto *four=new QCheckBox(tr("单独复核三份暂存文件及一份由字面共享规则忽略的根层文件（严格四文件模式）"),&d);four->setObjectName("ordinaryFirstFourScope");four->setVisible(multi);l->addWidget(four);
    auto *kept=new QLineEdit(&d);kept->setObjectName("ordinaryFirstFourKeptPath");kept->setPlaceholderText(tr("明确保留的第四个根层文件名，不提交；独立备份含原始内容"));kept->setVisible(multi);l->addWidget(kept);
    auto *auditedHook=new QCheckBox(tr("仅授权精确审计的 commit-msg 摘要前缀策略：固定脚本与解释器在独立私有仓库运行。存在其他脚本或未固定解释器拒绝；不执行任意源钩子。"),&d);auditedHook->setObjectName("ordinaryFirstAuditedHookScope");auditedHook->setVisible(multi);l->addWidget(auditedHook);
    auto *name=new QLineEdit(&d);name->setObjectName("ordinaryFirstAuthor");name->setPlaceholderText(tr("明确提交者姓名"));l->addWidget(name);auto *email=new QLineEdit(&d);email->setObjectName("ordinaryFirstEmail");email->setPlaceholderText(tr("明确提交者邮箱"));l->addWidget(email);
    auto *msg=new QPlainTextEdit(message,&d);msg->setObjectName("ordinaryFirstMessage");msg->setMaximumHeight(110);l->addWidget(msg);
    auto *consent=new QCheckBox(multi?tr("明确选择全部暂存文件，授权独立备份并保留未暂存工作内容，使用以上身份和说明"):tr("授权此次候选的独立私有备份，明确使用以上身份和说明"),&d);consent->setObjectName("ordinaryFirstConsent");l->addWidget(consent);
    auto *planButton=new QPushButton(tr("生成并复核首次提交候选（不修改来源）"),&d);planButton->setObjectName("ordinaryFirstPlanRun");l->addWidget(planButton);
    auto *review=new QLabel(tr("尚未核验。"),&d);review->setObjectName("ordinaryFirstReviewResult");review->setTextFormat(Qt::PlainText);review->setWordWrap(true);review->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(review);
    auto *confirm=new QPushButton(tr("最终确认首次提交"),&d);confirm->setObjectName("ordinaryFirstConfirmRun");l->addWidget(confirm);
    auto *vault=new QLineEdit(&d);vault->setPlaceholderText(tr("已知私有备份标识，可重新打开后只读核验"));l->addWidget(vault);
    auto *recover=new QPushButton(tr("只读核验已知回执"),&d);l->addWidget(recover);
    auto *remoteReview=new QPushButton(tr("核对远程配置（GD-047，只读）"),&d);remoteReview->setObjectName("ordinaryFirstRemoteReview");remoteReview->hide();l->addWidget(remoteReview);
    auto *close=new QPushButton(tr("关闭"),&d);close->setObjectName("ordinaryFirstClose");l->addWidget(close);
    enum Phase{Idle,Hello,Open,Plan,Confirm,Recover};Phase phase=Idle,next=Idle;quint64 serial=0,gen=0,pending=0,pendingGen=0,planGen=0;
    bool handshaken=false,submitted=false,changed=false,remoteOpened=false;std::string completedForRemote;std::optional<OrdinaryFirstPlan> plan;std::string tree;OrdinaryFirstPlanRequest draft;OrdinaryFirstMultiPlanRequest multiDraft;OrdinaryFirstFourPlanRequest fourDraft;bool fourMode=false,hookMode=false;
    auto refresh=[&]{const bool busy=phase!=Idle;name->setEnabled(!busy&&!plan);email->setEnabled(!busy&&!plan);msg->setReadOnly(busy||plan);consent->setEnabled(!busy&&!plan);four->setEnabled(multi&&!busy&&!plan);kept->setEnabled(multi&&four->isChecked()&&!busy&&!plan);auditedHook->setEnabled(multi&&four->isChecked()&&!busy&&!plan);
        planButton->setEnabled(!busy&&!plan&&!keys.empty()&&keys.size()<=(multi?4u:1u)&&(!four->isChecked()||(keys.size()==3&&!kept->text().isEmpty()))&&consent->isChecked()&&!name->text().isEmpty()&&!email->text().isEmpty()&&!msg->toPlainText().trimmed().isEmpty());
        confirm->setEnabled(!busy&&plan&&plan->publication_authorized()&&!submitted);recover->setEnabled(!busy&&idValid(vault->text().toStdString())&&(!plan||submitted));
        const bool remoteReady=remoteAuthority&&remoteOpened&&!busy&&handshaken&&plan&&submitted&&!completedForRemote.empty()&&completedForRemote==plan->candidate_oid()&&remoteAuthority->headCurrent(completedForRemote);
        remoteReview->setVisible(remoteReady);remoteReview->setEnabled(remoteReady);};
    auto send=[&](Request r,Phase p,quint64 g){r.set_request_id(++serial);r.set_generation(g);phase=p;pending=serial;pendingGen=g;if(!core.send(r)){phase=Idle;review->setText(tr("核心不可用；不会自动重放。"));}refresh();};
    std::function<void(Phase)> start;
    start=[&](Phase p){if(!handshaken){next=p;phase=Hello;refresh();if(!core.ready())core.start();else{Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath.toStdString());send(std::move(r),Hello,++gen);}return;}
        if(tree.empty()){next=p;Request r;auto *o=r.mutable_open();o->set_directory(repoPath.toStdString());o->set_trusted(true);send(std::move(r),Open,++gen);return;}
        Request r;if(p==Plan){if(fourMode){fourDraft.set_tree_id(tree);if(hookMode){auto *h=r.mutable_ordinary_first_hook_plan();*h->mutable_scope()=fourDraft;h->set_explicitly_run_audited_commit_msg(true);}else *r.mutable_ordinary_first_four_plan()=fourDraft;}else if(multi){multiDraft.set_tree_id(tree);*r.mutable_ordinary_first_multi_plan()=multiDraft;}else{draft.set_tree_id(tree);*r.mutable_ordinary_first_plan()=draft;}planGen=++gen;send(std::move(r),Plan,planGen);}
        else if(p==Recover){auto *q=hookMode?r.mutable_ordinary_first_hook_recover():fourMode?r.mutable_ordinary_first_four_recover():multi?r.mutable_ordinary_first_multi_recover():r.mutable_ordinary_first_recover();q->set_tree_id(tree);q->set_vault_id(vault->text().toStdString());send(std::move(r),Recover,++gen);}
    };
    QObject::connect(&core,&CoreClient::online,&d,[&]{if(phase!=Hello)return;Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath.toStdString());send(std::move(r),Hello,++gen);});
    QObject::connect(&core,&CoreClient::offline,&d,[&](const QString&t){phase=Idle;handshaken=false;tree.clear();remoteOpened=false;completedForRemote.clear();review->setText(t+tr("。保留备份标识，只读核验；不重放。"));refresh();});
    QObject::connect(&core,&CoreClient::response,&d,[&](const Response&r){
        if(phase==Idle||r.request_id()!=pending||r.generation()!=pendingGen)return;auto p=phase;phase=Idle;
        if(r.has_failure()){review->setText(QString::fromStdString(r.failure().message())+tr("。未证明提交成功，不自动重放。"));refresh();return;}
        if(p==Hello){if(!r.has_hello()||r.hello().major()!=1||!r.hello().read_only()){review->setText(tr("握手无效。"));refresh();return;}handshaken=true;start(next);return;}
        if(p==Open){if(!r.has_repository()||r.repository().root()!=repoPath.toStdString()||r.repository().bare()||r.repository().head_ref()!="refs/heads/main"){review->setText(tr("仓库身份或范围不符。"));refresh();return;}tree=r.repository().tree_id();remoteOpened=remoteAuthority&&remoteAuthority->matchesUnborn(r.repository());start(next);return;}
        if(p==Plan&&((hookMode&&r.has_ordinary_first_hook_plan())||(!hookMode&&fourMode&&r.has_ordinary_first_four_plan())||(!fourMode&&multi&&r.has_ordinary_first_multi_plan())||(!multi&&r.has_ordinary_first_plan()))){
            if(hookMode&&(!r.ordinary_first_hook_plan().has_plan()||!r.ordinary_first_hook_plan().exact_policy_verified()||!r.ordinary_first_hook_plan().hook_run_pending()||r.ordinary_first_hook_plan().hook_digest().size()!=32||r.ordinary_first_hook_plan().interpreter_digest().size()!=32)){review->setText(tr("精确审计钩子证明不一致；禁止执行。"));refresh();return;}
            const auto &v=hookMode?r.ordinary_first_hook_plan().plan():fourMode?r.ordinary_first_four_plan():multi?r.ordinary_first_multi_plan():r.ordinary_first_plan();const auto len=int(v.candidate_oid().size());
            const auto expectedAuthor=fourMode?fourDraft.author_name()+" <"+fourDraft.author_email()+">":multi?multiDraft.author_name()+" <"+multiDraft.author_email()+">":draft.author_name()+" <"+draft.author_email()+">";
            const auto expectedMessage=fourMode?fourDraft.message():multi?multiDraft.message():draft.message();
            if(v.tree_id()!=tree||v.explicit_multi_scope()!=multi||v.exact_fourth_verified()!=fourMode||
                (fourMode?(v.kept_path()!=fourDraft.kept_path()||(v.kept_mode()!=0600&&v.kept_mode()!=0644)||v.kept_bytes()>65536):(!v.kept_path().empty()||v.kept_mode()!=0||v.kept_bytes()!=0))||v.author()!=expectedAuthor||v.message()!=expectedMessage||
                !idValid(v.vault_id())||(len!=40&&len!=64)||!hexOid(v.candidate_oid(),len)||!hexOid(v.tree_oid(),len)||v.raw_index_digest().size()!=32||
                v.plan_id().size()!=32||v.receipt_digest().size()!=32||v.challenge().size()!=32||!v.independently_restored()||!v.source_unchanged()||
                (!multi&&(v.path_key()!=pathKey||v.members_size()!=0))||(multi&&(!v.path_key().empty()||v.members_size()!=int(keys.size())))){
                review->setText(tr("候选响应不一致。"));refresh();return;}
            QStringList members;
            if(multi){
                for(int i=0;i<v.members_size();++i){const auto &m=v.members(i);
                    if(m.path_key()!=keys[size_t(i)]||!hexOid(m.staged_oid(),len)||m.staged_bytes()>65536||m.live_bytes()>65536){review->setText(tr("暂存成员响应不一致。"));refresh();return;}
                    members.append(tr("%1：暂存 %2 字节，工作文件 %3 字节%4").arg(QString::fromStdString(m.path_key())).arg(m.staged_bytes()).arg(m.live_bytes()).arg(m.live_differs()?tr("，保留未暂存差异"):tr("，内容一致")));
                }
            }
            plan=v;submitted=false;vault->setText(QString::fromStdString(v.vault_id()));review->setText(tr("独立恢复已核验；来源未改变。\n候选：%1\n结果树：%2\n提交者：%3\n说明：%4\n备份标识：%5")
                .arg(QString::fromStdString(v.candidate_oid()),QString::fromStdString(v.tree_oid()),QString::fromStdString(v.author()),QString::fromStdString(v.message()),QString::fromStdString(v.vault_id()))+
                (members.isEmpty()?QString{}:QString("\n")+members.join("\n"))+
                (fourMode?tr("\n第四文件 %1：%2 字节，独立恢复核验；不进入索引或提交，保留原权限和内容。").arg(QString::fromStdString(v.kept_path())).arg(v.kept_bytes()):QString{})+
                (hookMode?tr("\n审计的 commit-msg 钩子已核对，尚未执行。最终确认时仅执行固定私有前缀策略，失败保留草稿、无提交。\n脚本 SHA256：%1\n解释器 SHA256：%2").arg(QString::fromLatin1(QByteArray::fromStdString(r.ordinary_first_hook_plan().hook_digest()).toHex()),QString::fromLatin1(QByteArray::fromStdString(r.ordinary_first_hook_plan().interpreter_digest()).toHex())):QString{})+
                (v.publication_authorized()?tr("\n可单独最终确认。"):tr("\n只允许候选复核。")));
        }else if(p==Confirm&&hookMode&&r.has_ordinary_first_hook_confirm()){
            const auto &h=r.ordinary_first_hook_confirm();if(!plan||h.tree_id()!=tree||h.plan_id()!=plan->plan_id()||!h.hook_executed()){review->setText(tr("审计钩子回执不一致；禁止重试。"));refresh();return;}
            if(h.hook_exit_code()==1&&h.source_unchanged()&&!h.publication_attempted()&&!h.publication_unknown()&&!h.has_result()&&h.safe_reason()=="summary-prefix-required"){
                review->setText(tr("提交校验失败 · commit-msg · 退出码 1\n摘要需使用 chore: 前缀。工作文件、索引、HEAD 未修改，未创建提交。修改摘要后必须重新复核并确认，固定钩子将再次执行。"));plan.reset();submitted=false;consent->setChecked(false);changed=false;refresh();return;
            }
            if(h.hook_exit_code()!=0||!h.publication_attempted()||!h.safe_reason().empty()||h.publication_unknown()||!h.has_result()){review->setText(tr("固定钩子或发布结果未证实；保留备份，不自动重试。"));refresh();return;}
            const auto &v=h.result();const bool complete=v.state()==FIRST_COMMIT_TASK_STATE_COMPLETED;
            if(v.workspace_id()!=vault->text().toStdString()||v.task_id()<=0||v.sequence()<=0||v.plan_id()!=plan->plan_id()||(complete&&v.verified_commit_oid()!=plan->candidate_oid())){review->setText(tr("发布回执不一致；只读核验。"));refresh();return;}
            if(complete){changed=true;completedForRemote=v.verified_commit_oid();review->setText(tr("commit-msg 退出码 0；首次提交已实际核验：%1").arg(QString::fromStdString(v.verified_commit_oid())));}else review->setText(tr("钩子通过，但提交未确认成功；保留备份，不重试。"));
        }else if((p==Confirm&&!hookMode&&(fourMode?r.has_ordinary_first_four_confirm():multi?r.has_ordinary_first_multi_confirm():r.has_ordinary_first_confirm()))||(p==Recover&&(hookMode?r.has_ordinary_first_hook_recover():fourMode?r.has_ordinary_first_four_recover():multi?r.has_ordinary_first_multi_recover():r.has_ordinary_first_recover()))){
            const auto &v=p==Confirm?(fourMode?r.ordinary_first_four_confirm():multi?r.ordinary_first_multi_confirm():r.ordinary_first_confirm()):(hookMode?r.ordinary_first_hook_recover():fourMode?r.ordinary_first_four_recover():multi?r.ordinary_first_multi_recover():r.ordinary_first_recover());
            const bool complete=v.state()==FIRST_COMMIT_TASK_STATE_COMPLETED;
            if(v.workspace_id()!=vault->text().toStdString()||v.task_id()<=0||v.sequence()<=0||v.plan_id().size()!=32||
                (p==Confirm&&(!plan||v.plan_id()!=plan->plan_id()))||(complete&&!hexOid(v.verified_commit_oid(),40)&&!hexOid(v.verified_commit_oid(),64))||
                (complete&&plan&&v.verified_commit_oid()!=plan->candidate_oid())){review->setText(tr("回执不一致；只读核验。"));refresh();return;}
            if(complete){changed=true;if(p==Confirm)completedForRemote=v.verified_commit_oid();review->setText(tr("任务 %1 · 普通仓库首次提交已核验：\n%2").arg(v.task_id()).arg(QString::fromStdString(v.verified_commit_oid())));}
            else review->setText(tr("任务 %1 · 尚未确认成功。只读核验，不重试。").arg(v.task_id()));
        }else review->setText(tr("意外核心响应。"));refresh();
    });
    QObject::connect(four,&QCheckBox::toggled,&d,[&](bool on){if(!on)auditedHook->setChecked(false);consent->setChecked(false);refresh();});QObject::connect(auditedHook,&QCheckBox::toggled,&d,[&](bool){consent->setChecked(false);refresh();});QObject::connect(kept,&QLineEdit::textChanged,&d,[&]{consent->setChecked(false);refresh();});
    QObject::connect(name,&QLineEdit::textChanged,&d,[&]{refresh();});QObject::connect(email,&QLineEdit::textChanged,&d,[&]{refresh();});QObject::connect(msg,&QPlainTextEdit::textChanged,&d,[&]{refresh();});QObject::connect(consent,&QCheckBox::toggled,&d,[&]{refresh();});QObject::connect(vault,&QLineEdit::textChanged,&d,[&]{refresh();});
    QObject::connect(planButton,&QPushButton::clicked,&d,[&]{if(!planButton->isEnabled())return;fourMode=multi&&four->isChecked();hookMode=fourMode&&auditedHook->isChecked();if(fourMode){fourDraft.Clear();for(const auto &key:keys)fourDraft.add_path_keys(key);fourDraft.set_kept_path(kept->text().toUtf8().toStdString());fourDraft.set_author_name(name->text().toUtf8().toStdString());fourDraft.set_author_email(email->text().toUtf8().toStdString());fourDraft.set_message(msg->toPlainText().toUtf8().toStdString());fourDraft.set_explicitly_all_staged(true);fourDraft.set_explicitly_private_backup(true);fourDraft.set_explicitly_preserve_live(true);fourDraft.set_explicitly_preserve_fourth(true);}
        else if(multi){multiDraft.Clear();for(const auto &key:keys)multiDraft.add_path_keys(key);multiDraft.set_author_name(name->text().toUtf8().toStdString());multiDraft.set_author_email(email->text().toUtf8().toStdString());multiDraft.set_message(msg->toPlainText().toUtf8().toStdString());multiDraft.set_explicitly_all_staged(true);multiDraft.set_explicitly_private_backup(true);multiDraft.set_explicitly_preserve_live(true);}
        else{draft.Clear();draft.set_path_key(pathKey);draft.set_author_name(name->text().toUtf8().toStdString());draft.set_author_email(email->text().toUtf8().toStdString());draft.set_message(msg->toPlainText().toUtf8().toStdString());draft.set_explicitly_review(true);draft.set_explicitly_private_backup(true);}start(Plan);});
    QObject::connect(confirm,&QPushButton::clicked,&d,[&]{if(!confirm->isEnabled()||!plan)return;QMessageBox box(QMessageBox::Warning,tr("最终确认普通仓库首次提交"),hookMode?tr("明确执行固定审计 commit-msg 前缀策略；仅退出码 0 才发布已复核首次提交。退出码 1 保留草稿，无源提交；不执行其他脚本、不推送。"):tr("仅写入已复核的首次提交，索引和工作文件原样保留，不推送。"),QMessageBox::Yes|QMessageBox::No,&d);box.setObjectName("ordinaryFirstFinalConfirm");box.setDefaultButton(QMessageBox::No);if(box.exec()!=QMessageBox::Yes)return;
        Request r;OrdinaryFirstConfirmRequest *q=nullptr;if(hookMode){auto *h=r.mutable_ordinary_first_hook_confirm();h->set_explicitly_run_audited_commit_msg(true);q=h->mutable_confirmation();}else q=fourMode?r.mutable_ordinary_first_four_confirm():multi?r.mutable_ordinary_first_multi_confirm():r.mutable_ordinary_first_confirm();q->set_tree_id(tree);q->set_vault_id(plan->vault_id());q->set_plan_id(plan->plan_id());q->set_receipt_digest(plan->receipt_digest());q->set_challenge(plan->challenge());q->set_explicitly_confirmed(true);submitted=true;changed=true;send(std::move(r),Confirm,planGen);});
    QObject::connect(recover,&QPushButton::clicked,&d,[&]{if(recover->isEnabled()){completedForRemote.clear();if(!plan){fourMode=multi&&four->isChecked();hookMode=fourMode&&auditedHook->isChecked();}start(Recover);}});
    QObject::connect(remoteReview,&QPushButton::clicked,&d,[&]{
        if(!remoteReview->isEnabled())return;
        if(remoteAuthority&&remoteOpened&&plan&&completedForRemote==plan->candidate_oid()&&remoteAuthority->headCurrent(completedForRemote)){
            remoteAuthority->verifiedCommit=completedForRemote;d.accept();
        }else{completedForRemote.clear();review->setText(tr("已核验提交后的仓库或 HEAD 已变化；远程状态未知。请重新打开仓库。"));refresh();}
    });
    QObject::connect(close,&QPushButton::clicked,&d,&QDialog::reject);refresh();d.exec();QObject::disconnect(&core,nullptr,&d,nullptr);core.closeSession();return changed;
}

bool showOrdinaryFirstDialog(QWidget *p,const QString &git,const QString &repo,const std::string &path,const QString &message,FirstCommitRemoteReview::Receipt *remoteAuthority){return showOrdinaryFirstDialogImpl(p,git,repo,path.empty()?std::vector<std::string>{}:std::vector<std::string>{path},message,false,remoteAuthority);}
bool showOrdinaryFirstMultiDialog(QWidget *p,const QString &git,const QString &repo,const std::vector<std::string> &paths,const QString &message,FirstCommitRemoteReview::Receipt *remoteAuthority){return showOrdinaryFirstDialogImpl(p,git,repo,paths,message,true,remoteAuthority);}

// A confirmed write may reach its native CAS before a cancellation request.
 // Do not close/kill the independent core while waiting for its durable reply.
namespace {
class ConfirmWaitDialog final:public QDialog{
public:
    explicit ConfirmWaitDialog(QWidget *p):QDialog(p){}
    bool confirmationRunning=false;
    void reject() override{if(!confirmationRunning)QDialog::reject();}
protected:
    void closeEvent(QCloseEvent *e) override{if(confirmationRunning)e->ignore();else QDialog::closeEvent(e);}
};
}
bool showOrdinaryBornDialog(QWidget *parent,const QString &gitPath,const QString &repoPath,const std::vector<std::string> &pathKeys,const QString &expectedOld,const QString &message,bool amend,bool stash){
    if(amend&&stash)return false;
    auto keys=pathKeys;std::sort(keys.begin(),keys.end());
    ConfirmWaitDialog d(parent);d.setWindowTitle(stash?tr("普通仓库 · 首次贮藏并保留暂存区"):amend?tr("普通仓库 · 严格仅修订说明"):tr("普通仓库 · 严格后续提交"));d.resize(800,670);CoreClient core(&d);auto *l=new QVBoxLayout(&d);
    auto *notice=new QLabel(stash?tr("仅限首次贮藏，所有当前已跟踪暂存修改、工作文件与暂存内容完全一致，无其他未跟踪或忽略文件。只新增贮藏引用与日志，保留全部暂存及工作文件，独立备份。不清理未暂存内容，不切换分支。"):amend?tr("仅修订当前 main 提交说明；原作者及作者日期、原提交树、0 或 1 个原始父提交以及所有暂存和工作文件不变。使用明确的新提交者。会改写历史，仅适用于尚未共享的提交；本地检查不能证明历史从未共享。严格 Linux 直接仓库，独立备份；拒绝钩子、签名和复杂仓库。"):tr("只支持受信任直接 Linux 当前 main 仓库，最多四个根层普通文件，明确选择全部已暂存变更；暂存和工作文件独立备份恢复。新提交仅包含暂存内容，保留未暂存工作内容，不改写旧提交，不推送，拒绝不受支持的钩子和配置。"),&d);
    notice->setTextFormat(Qt::PlainText);notice->setWordWrap(true);l->addWidget(notice);
    QStringList paths;for(const auto &key:keys)paths.append(QString::fromUtf8(key.data(),int(key.size())));auto *scope=new QLabel(stash?tr("仓库：%1\n当前 HEAD：%2\n范围：所有已暂存跟踪修改，工作文件原样保留").arg(repoPath,expectedOld):amend?tr("仓库：%1\n仅原 HEAD 树；全部暂存内容保留\n旧提交：%2").arg(repoPath,expectedOld):tr("仓库：%1\n已选全部暂存变更：%2\n预期旧提交：%3").arg(repoPath,paths.join(", "),expectedOld),&d);scope->setTextFormat(Qt::PlainText);scope->setWordWrap(true);l->addWidget(scope);
    auto *name=new QLineEdit(&d);name->setObjectName("ordinaryBornAuthor");name->setPlaceholderText(tr("明确提交者姓名"));l->addWidget(name);auto *email=new QLineEdit(&d);email->setObjectName("ordinaryBornEmail");email->setPlaceholderText(tr("明确提交者邮箱"));l->addWidget(email);
    auto *msg=new QPlainTextEdit(message,&d);msg->setObjectName("ordinaryBornMessage");msg->setMaximumHeight(110);if(stash)msg->setPlaceholderText(tr("单行贮藏说明（不超过 256 UTF-8 字节，不含连续空格）"));l->addWidget(msg);
    auto *consent=new QCheckBox(stash?tr("确认首次贮藏、全部已暂存跟踪修改、保留暂存区和工作文件，授权独立旧历史备份；不包含未跟踪文件"):amend?tr("确认当前提交未推送或分享；明确授权改写当前 HEAD 说明，保留原作者及日期，独立备份原历史，保留原树、暂存区和工作区"):tr("明确选择全部暂存变更，授权独立历史/索引备份并保留工作文件，使用以上身份和说明"),&d);consent->setObjectName("ordinaryBornConsent");l->addWidget(consent);
    auto *fourCheck=new QCheckBox(tr("首次四文件提交后的第一次后续提交（显式使用原 GDOF04 备份，保留受保护规则和忽略文件）"),&d);fourCheck->setObjectName("ordinaryBornFourScope");fourCheck->setVisible(!amend&&!stash);l->addWidget(fourCheck);
    auto *firstFourVault=new QLineEdit(&d);firstFourVault->setObjectName("ordinaryBornFourAnchor");firstFourVault->setPlaceholderText(tr("原四文件首次提交的备份标识"));firstFourVault->setVisible(false);l->addWidget(firstFourVault);
    auto *planButton=new QPushButton(stash?tr("生成并复核首次贮藏候选（不修改来源）"):amend?tr("生成并复核仅修订说明候选（不修改来源）"):tr("生成并复核后续提交候选（不修改来源）"),&d);planButton->setObjectName("ordinaryBornPlanRun");l->addWidget(planButton);
    auto *review=new QLabel(tr("尚未核验。"),&d);review->setObjectName("ordinaryBornReviewResult");review->setTextFormat(Qt::PlainText);review->setWordWrap(true);review->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(review);
    auto *confirm=new QPushButton(stash?tr("最终确认保存贮藏"):amend?tr("最终确认仅修订说明"):tr("最终确认后续提交"),&d);confirm->setObjectName("ordinaryBornConfirmRun");l->addWidget(confirm);
    auto *vault=new QLineEdit(&d);vault->setObjectName("ordinaryBornVault");vault->setPlaceholderText(tr("已知私有备份标识，可重新打开后只读核验"));l->addWidget(vault);
    auto *recover=new QPushButton(tr("只读核验已知回执"),&d);l->addWidget(recover);
    auto *close=new QPushButton(tr("关闭"),&d);close->setObjectName("ordinaryBornClose");l->addWidget(close);
    enum Phase{Idle,Hello,Open,Plan,Confirm,Recover};Phase phase=Idle,next=Idle;quint64 serial=0,gen=0,pending=0,pendingGen=0,planGen=0;
    bool handshaken=false,submitted=false,changed=false,four=false;std::optional<OrdinaryBornPlan> plan;std::string tree;OrdinaryBornPlanRequest draft;
    auto refresh=[&]{const bool busy=phase!=Idle;d.confirmationRunning=phase==Confirm;close->setEnabled(!d.confirmationRunning);vault->setEnabled(!busy&&(!plan||submitted));name->setEnabled(!busy&&!plan);email->setEnabled(!busy&&!plan);msg->setReadOnly(busy||plan);consent->setEnabled(!busy&&!plan);fourCheck->setEnabled(!busy&&!plan);firstFourVault->setVisible(fourCheck->isChecked());firstFourVault->setEnabled(!busy&&!plan);
        const auto draftText=msg->toPlainText();const bool stashMessageOk=!stash||(draftText.trimmed()==draftText&&!draftText.startsWith('-')&&!draftText.contains(QStringLiteral("  "))&&draftText.toUtf8().size()<=256&&!draftText.contains(QChar('\n'))&&!draftText.contains(QChar('\r'))&&!draftText.contains(QChar('\t')));
        planButton->setEnabled(!busy&&!plan&&(stash||amend||(!keys.empty()&&keys.size()<=4u))&&consent->isChecked()&&!name->text().isEmpty()&&!email->text().isEmpty()&&!draftText.trimmed().isEmpty()&&stashMessageOk&&(!fourCheck->isChecked()||idValid(firstFourVault->text().toStdString())));
        confirm->setEnabled(!busy&&plan&&plan->publication_authorized()&&!submitted);recover->setEnabled(!busy&&idValid(vault->text().toStdString())&&(!plan||submitted));};
    auto send=[&](Request r,Phase p,quint64 g){r.set_request_id(++serial);r.set_generation(g);phase=p;pending=serial;pendingGen=g;if(!core.send(r)){phase=Idle;review->setText(tr("核心不可用；不会自动重放。"));}refresh();};
    std::function<void(Phase)> start;
    start=[&](Phase p){if(!handshaken){next=p;phase=Hello;refresh();if(!core.ready())core.start();else{Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath.toStdString());send(std::move(r),Hello,++gen);}return;}
        if(tree.empty()){next=p;Request r;auto *o=r.mutable_open();o->set_directory(repoPath.toStdString());o->set_trusted(true);send(std::move(r),Open,++gen);return;}
        Request r;if(p==Plan){draft.set_tree_id(tree);if(stash){auto *q=r.mutable_ordinary_stash_keep_plan();q->set_tree_id(tree);q->set_expected_old_oid(draft.expected_old_oid());q->set_author_name(draft.author_name());q->set_author_email(draft.author_email());q->set_message(draft.message());q->set_explicitly_keep_index(true);q->set_explicitly_first_stash(true);q->set_explicitly_private_backup(true);q->set_explicitly_staged_only(true);q->set_include_untracked(false);}else if(amend){auto *q=r.mutable_ordinary_amend_plan();q->set_tree_id(tree);q->set_expected_old_oid(draft.expected_old_oid());q->set_author_name(draft.author_name());q->set_author_email(draft.author_email());q->set_message(draft.message());q->set_explicitly_rewrite_message(true);q->set_explicitly_private_backup(true);q->set_explicitly_preserve_live(true);q->set_explicitly_preserve_index(true);q->set_explicitly_not_shared(consent->isChecked());}else if(four){auto *q=r.mutable_ordinary_born_four_plan();q->set_tree_id(tree);*q->mutable_plan()=draft;q->set_first_four_vault_id(firstFourVault->text().toStdString());q->set_explicitly_preserve_fourth(true);}else *r.mutable_ordinary_born_plan()=draft;planGen=++gen;send(std::move(r),Plan,planGen);}
        else if(p==Recover){auto *q=stash?r.mutable_ordinary_stash_keep_recover():amend?r.mutable_ordinary_amend_recover():four?r.mutable_ordinary_born_four_recover():r.mutable_ordinary_born_recover();q->set_tree_id(tree);q->set_vault_id(vault->text().toStdString());send(std::move(r),Recover,++gen);}
    };
    QObject::connect(&core,&CoreClient::online,&d,[&]{if(phase!=Hello)return;Request r;auto *h=r.mutable_hello();h->set_major(1);h->set_git_executable(gitPath.toStdString());send(std::move(r),Hello,++gen);});
    QObject::connect(&core,&CoreClient::offline,&d,[&](const QString&t){phase=Idle;handshaken=false;tree.clear();review->setText(t+tr("。保留备份标识，只读核验；不重放。"));refresh();});
    QObject::connect(&core,&CoreClient::response,&d,[&](const Response&r){
        if(phase==Idle||r.request_id()!=pending||r.generation()!=pendingGen)return;auto p=phase;phase=Idle;
        if(r.has_failure()){review->setText(QString::fromStdString(r.failure().message())+tr("。未证明操作成功，不自动重放。"));refresh();return;}
        if(p==Hello){if(!r.has_hello()||r.hello().major()!=1||!r.hello().read_only()){review->setText(tr("握手无效。"));refresh();return;}handshaken=true;start(next);return;}
        if(p==Open){if(!r.has_repository()||r.repository().root()!=repoPath.toStdString()||r.repository().bare()||r.repository().head_ref()!="refs/heads/main"||(next==Plan&&r.repository().head_oid()!=expectedOld.toStdString())){review->setText(tr("仓库身份或范围不符。"));refresh();return;}tree=r.repository().tree_id();start(next);return;}
        if(p==Plan&&(stash?r.has_ordinary_stash_keep_plan():amend?r.has_ordinary_amend_plan():four?r.has_ordinary_born_four_plan():r.has_ordinary_born_plan())){
            const auto &v=stash?r.ordinary_stash_keep_plan():amend?r.ordinary_amend_plan():four?r.ordinary_born_four_plan():r.ordinary_born_plan();const int len=int(v.candidate_oid().size());
            const auto expectedAuthor=draft.author_name()+" <"+draft.author_email()+">";
            if(v.tree_id()!=tree||v.expected_old_oid()!=expectedOld.toStdString()||!hexOid(v.expected_old_oid(),len)||v.author()!=expectedAuthor||v.message()!=draft.message()||
                !idValid(v.vault_id())||(len!=40&&len!=64)||!hexOid(v.candidate_oid(),len)||!hexOid(v.tree_oid(),len)||v.raw_index_digest().size()!=32||
                v.plan_id().size()!=32||v.receipt_digest().size()!=32||v.challenge().size()!=32||!v.independently_restored()||!v.source_unchanged()||
                v.members_size()==0||v.members_size()<int(keys.size())||v.members_size()>4||(stash?(v.changed_path_keys_size()<1||v.changed_path_keys_size()>v.members_size()):v.changed_path_keys_size()!=int(keys.size()))){
                review->setText(tr("候选响应不一致。"));refresh();return;}
            if(v.exact_fourth_verified()!=four||(four?(v.members_size()!=3||v.kept_path().empty()||(v.kept_mode()!=0600&&v.kept_mode()!=0644)||v.kept_bytes()>65536):(!v.kept_path().empty()||v.kept_mode()!=0||v.kept_bytes()!=0))){review->setText(tr("四文件保护范围不一致。"));refresh();return;}
            if(amend&&(v.amend_preserved_author_header().rfind("author ",0)!=0||v.amend_preserved_author_header().size()>512||!v.amend_preserves_index()||v.amend_original_tree_oid()!=v.tree_oid()||v.amend_preserved_parent_oids_size()>1||
                (v.amend_preserved_parent_oids_size()==1&&!hexOid(v.amend_preserved_parent_oids(0),len)))){review->setText(tr("原始树、原始父提交或索引保留证明不一致。"));refresh();return;}
            if(stash&&(!v.stash_keeps_index()||!hexOid(v.stash_index_oid(),len)||v.stash_index_oid()==v.candidate_oid()||v.stash_index_oid()==v.expected_old_oid()||v.amend_preserves_index())){review->setText(tr("贮藏索引父提交证明不一致。"));refresh();return;}
            for(int i=0;i<v.changed_path_keys_size()&&!stash;++i)if(v.changed_path_keys(i)!=keys[size_t(i)]){review->setText(tr("暂存变更选择不一致。"));refresh();return;}
            QStringList members;std::vector<std::string> all;
            for(int i=0;i<v.members_size();++i){const auto &m=v.members(i);
                if(m.path_key().empty()||(!all.empty()&&all.back()>=m.path_key())||!hexOid(m.staged_oid(),len)||m.staged_bytes()>65536||m.live_bytes()>65536||(stash&&(m.live_differs()||m.staged_bytes()!=m.live_bytes()))){review->setText(tr("完整索引成员不一致。"));refresh();return;}
                all.push_back(m.path_key());
                members.append(tr("%1：暂存 %2 字节，工作文件 %3 字节%4").arg(QString::fromStdString(m.path_key())).arg(m.staged_bytes()).arg(m.live_bytes()).arg(m.live_differs()?tr("，保留未暂存差异"):tr("，内容一致")));
            }
            if(stash){std::vector<std::string> changed(v.changed_path_keys().begin(),v.changed_path_keys().end());if(!std::is_sorted(changed.begin(),changed.end())||std::adjacent_find(changed.begin(),changed.end())!=changed.end()||!std::includes(all.begin(),all.end(),changed.begin(),changed.end())){review->setText(tr("贮藏范围不一致。"));refresh();return;}}
            if(!std::includes(all.begin(),all.end(),keys.begin(),keys.end())){review->setText(tr("成员与已选变更不一致。"));refresh();return;}
            QStringList changedPaths;for(const auto &key:v.changed_path_keys())changedPaths.append(QString::fromStdString(key));
            plan=v;submitted=false;vault->setText(QString::fromStdString(v.vault_id()));review->setText(tr("独立完整历史恢复已核验；来源未改变。\n旧提交：%1\n新候选：%2\n结果树：%3\n提交者：%4\n说明：%5\n备份标识：%6")
                .arg(QString::fromStdString(v.expected_old_oid()),QString::fromStdString(v.candidate_oid()),QString::fromStdString(v.tree_oid()),QString::fromStdString(v.author()),QString::fromStdString(v.message()),QString::fromStdString(v.vault_id()))+
                QString("\n")+members.join("\n")+(four?tr("\n已核验原首次提交备份；忽略文件 %1（%2 字节，模式 %3）保留，实际共享规则原样保留。").arg(QString::fromStdString(v.kept_path())).arg(v.kept_bytes()).arg(QString::number(v.kept_mode(),8)):QString{})+(stash?tr("\n贮藏修改范围：%1\n贮藏索引父提交：%2；工作文件与索引原样保留。").arg(changedPaths.join(", "),QString::fromStdString(v.stash_index_oid())):amend?tr("\n原树不变；保留父提交数量 %1，索引不变。\n原作者及日期：%2\n上方身份仅作新提交者。").arg(v.amend_preserved_parent_oids_size()).arg(QString::fromStdString(v.amend_preserved_author_header())):QString{})+(v.publication_authorized()?tr("\n可单独最终确认。"):tr("\n只允许候选复核。")));
        }else if((p==Confirm&&(stash?r.has_ordinary_stash_keep_confirm():amend?r.has_ordinary_amend_confirm():four?r.has_ordinary_born_four_confirm():r.has_ordinary_born_confirm()))||(p==Recover&&(stash?r.has_ordinary_stash_keep_recover():amend?r.has_ordinary_amend_recover():four?r.has_ordinary_born_four_recover():r.has_ordinary_born_recover()))){
            const auto &v=stash?(p==Confirm?r.ordinary_stash_keep_confirm():r.ordinary_stash_keep_recover()):amend?(p==Confirm?r.ordinary_amend_confirm():r.ordinary_amend_recover()):four?(p==Confirm?r.ordinary_born_four_confirm():r.ordinary_born_four_recover()):(p==Confirm?r.ordinary_born_confirm():r.ordinary_born_recover());
            const bool complete=v.state()==FIRST_COMMIT_TASK_STATE_COMPLETED;
            if(v.workspace_id()!=vault->text().toStdString()||v.task_id()<=0||v.sequence()<=0||v.plan_id().size()!=32||
                (p==Confirm&&(!plan||v.plan_id()!=plan->plan_id()))||(complete&&!hexOid(v.verified_commit_oid(),40)&&!hexOid(v.verified_commit_oid(),64))||
                (complete&&plan&&v.verified_commit_oid()!=plan->candidate_oid())){review->setText(tr("回执不一致；只读核验。"));refresh();return;}
            if(complete){changed=true;review->setText((stash?tr("任务 %1 · 首次贮藏已核验：\n%2"):amend?tr("任务 %1 · 仅修订说明已核验：\n%2"):tr("任务 %1 · 普通仓库后续提交已核验：\n%2")).arg(v.task_id()).arg(QString::fromStdString(v.verified_commit_oid())));}
            else review->setText(tr("任务 %1 · 尚未确认成功。只读核验，不重试。").arg(v.task_id()));
        }else review->setText(tr("意外核心响应。"));refresh();
    });
    QObject::connect(name,&QLineEdit::textChanged,&d,[&]{refresh();});QObject::connect(email,&QLineEdit::textChanged,&d,[&]{refresh();});QObject::connect(msg,&QPlainTextEdit::textChanged,&d,[&]{refresh();});QObject::connect(consent,&QCheckBox::toggled,&d,[&]{refresh();});QObject::connect(vault,&QLineEdit::textChanged,&d,[&]{refresh();});QObject::connect(fourCheck,&QCheckBox::toggled,&d,[&]{refresh();});QObject::connect(firstFourVault,&QLineEdit::textChanged,&d,[&]{refresh();});
    QObject::connect(planButton,&QPushButton::clicked,&d,[&]{if(!planButton->isEnabled())return;
        four=!amend&&!stash&&fourCheck->isChecked();draft.Clear();for(const auto &key:keys)draft.add_changed_path_keys(key);draft.set_expected_old_oid(expectedOld.toStdString());draft.set_author_name(name->text().toUtf8().toStdString());draft.set_author_email(email->text().toUtf8().toStdString());draft.set_message(msg->toPlainText().toUtf8().toStdString());draft.set_explicitly_all_staged_changes(true);draft.set_explicitly_private_backup(true);draft.set_explicitly_preserve_live(true);start(Plan);});
    QObject::connect(confirm,&QPushButton::clicked,&d,[&]{if(!confirm->isEnabled()||!plan)return;QMessageBox box(QMessageBox::Warning,stash?tr("最终确认保存首次贮藏"):amend?tr("最终确认改写当前 HEAD"):tr("最终确认普通仓库后续提交"),stash?tr("仅新增已复核的贮藏引用与日志，当前 HEAD、索引与所有工作文件不变。不会清理、切换或推送。"):amend?tr("此操作仅对你确认未共享的当前 HEAD 改写说明。原作者和作者日期、原树和原父提交不变，保留全部索引和工作文件以及独立旧历史备份。不推送。"):tr("仅从已复核的旧提交更新 main 到新候选；索引和工作文件原样保留，不改写历史，不推送。"),QMessageBox::Yes|QMessageBox::No,&d);box.setDefaultButton(QMessageBox::No);if(box.exec()!=QMessageBox::Yes)return;
        Request r;auto *q=stash?r.mutable_ordinary_stash_keep_confirm():amend?r.mutable_ordinary_amend_confirm():four?r.mutable_ordinary_born_four_confirm():r.mutable_ordinary_born_confirm();q->set_expected_old_oid(expectedOld.toStdString());q->set_tree_id(tree);q->set_vault_id(plan->vault_id());q->set_plan_id(plan->plan_id());q->set_receipt_digest(plan->receipt_digest());q->set_challenge(plan->challenge());q->set_explicitly_confirmed(true);submitted=true;changed=true;review->setText(tr("确认请求处理中；请等待可核验回执，不应中途关闭或假定已取消。"));send(std::move(r),Confirm,planGen);});
    QObject::connect(recover,&QPushButton::clicked,&d,[&]{if(recover->isEnabled()){if(!plan)four=!amend&&!stash&&fourCheck->isChecked();start(Recover);}});
    QObject::connect(close,&QPushButton::clicked,&d,&QDialog::reject);refresh();d.exec();QObject::disconnect(&core,nullptr,&d,nullptr);core.closeSession();return changed;
}
