#include "MainWindow.h"
#include <QDialog>
#include <QDateTime>
#include <QTimeZone>
#include <QComboBox>
#include <QCheckBox>
#include <QApplication>
#include <QClipboard>
#include <QLineEdit>
#include <QHeaderView>
#include <QLabel>
#include <QPushButton>
#include <QStackedWidget>
#include <QTableWidget>
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QTabWidget>
#include <QCheckBox>
#include <QSet>

namespace {
QString text(const std::string &s){return QString::fromStdString(s);}
QLabel *plain(const QString &s){auto *l=new QLabel(s);l->setTextFormat(Qt::PlainText);l->setWordWrap(true);return l;}
}
void MainWindow::requestRemoteConfiguration(){
    if(!hasRepo_||active_)return;
    remoteReviewTab_=sender()==fetchReview_?1:sender()==pullReview_?2:sender()==pushReview_?3:0;
    leavePreview();pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request r;r.mutable_remote_config()->set_tree_id(repo_.tree_id());queue({Kind::RemoteConfig,std::move(r)});
}

void MainWindow::showRemoteReview(const gitdock::v1::RemoteReview &p,const gitdock::v1::RemoteReviewQuery &q){
    auto oid=[&](const std::string &v){return v.size()==(repo_.object_format()=="sha256"?64u:40u)&&v.find_first_not_of("0123456789abcdef")==std::string::npos&&v.find_first_not_of('0')!=std::string::npos;};
    const bool change=!q.previously_observed_oid().empty()&&q.previously_observed_oid()!=p.observed_upstream_oid();
    bool valid=p.snapshot_changed()==change&&p.tips_size()<=100&&p.local_branch_dependencies_size()<=100&&
       p.configured_dependency_count()>=quint32(p.local_branch_dependencies_size())&&p.configured_dependency_count()<=1024&&p.fetch_urls()<=1024&&p.push_urls()<=1024&&p.fetch_rules()<=1024&&p.push_rules()<=1024&&
       (!p.refs_known()?(p.tips_size()==0&&p.head_oid().empty()&&!p.graph_known()):p.head_oid()==repo_.head_oid());
    bool upstream=false;const std::string prefix="refs/remotes/"+q.remote_name()+"/";
    QSet<QString> entries;
    for(const auto &tip:p.tips()){
        valid&=tip.display_ref().rfind(prefix,0)==0&&oid(tip.oid());
        // Escaped names may collide after truncation; these are display rows
        // only. The graph's exact upstream must nevertheless be unique.
        if(tip.display_ref()==p.upstream_ref()&&!tip.symbolic()&&tip.oid()==p.observed_upstream_oid()){
            valid&=!upstream;upstream=true;
        }
    }
    for(const auto &branch:p.local_branch_dependencies()){
        valid&=branch.rfind("refs/heads/",0)==0&&!entries.contains(text(branch));entries.insert(text(branch));
    }
    if(!p.observed_upstream_oid().empty())valid&=upstream&&oid(p.observed_upstream_oid());
    if(p.graph_known())valid&=upstream&&p.conventional_fetch_mapping()&&oid(p.head_oid())&&oid(p.merge_base_oid())&&p.ahead()<=100000&&p.behind()<=100000&&
        ((p.ahead()==0)==(p.head_oid()==p.merge_base_oid()))&&((p.behind()==0)==(p.observed_upstream_oid()==p.merge_base_oid()));
    else valid&=p.ahead()==0&&p.behind()==0&&p.merge_base_oid().empty();
    if(!valid){offline(tr("远端复核结果与请求不一致，请重新打开仓库"));return;}
    const auto gen=generation_;
    QDialog dialog(this);dialog.setWindowTitle(tr("离线远端安全复核"));auto *v=new QVBoxLayout(&dialog);
    v->addWidget(plain(tr("远端：%1 · 仅直接本地配置与本地跟踪快照，不代表服务器现状。不会联网、写入引用、合并、变基、自动重放推送或清理标签。").arg(text(p.remote_name()))));
    if(p.snapshot_changed())v->addWidget(plain(tr("本地跟踪版本已变化或无法重新观测；旧复核结果失效。请审阅当前快照。")));
    auto *tabs=new QTabWidget;tabs->setObjectName("remoteReviewTabs");v->addWidget(tabs,1);
    auto addTab=[&](const QString &name){auto *page=new QWidget;auto *l=new QVBoxLayout(page);tabs->addTab(page,name);return l;};
    auto *config=addTab(tr("远端配置与依赖"));
    config->addWidget(plain(tr("抓取 URL %1 条；独立推送 URL %2 条；抓取映射 %3 条，推送规则 %4 条。地址和凭据未披露；没有独立推送地址不等于实际目标已验证。")
        .arg(p.fetch_urls()).arg(p.push_urls()).arg(p.fetch_rules()).arg(p.push_rules())));
    config->addWidget(plain(tr("直接配置中与此远端关联的分支记录 %1 个；可确认的本地分支 %2 个。%3 移除配置可能影响跟踪关系，不会删除服务器仓库。")
        .arg(p.configured_dependency_count()).arg(p.local_branch_dependencies_size()).arg(p.dependencies_incomplete()?tr("存在未确认项。"):tr("仅覆盖直接配置。"))));
    auto *branches=new QTableWidget(p.local_branch_dependencies_size(),1);branches->setObjectName("remoteReviewBranches");branches->setHorizontalHeaderLabels({tr("已确认本地分支")});branches->setEditTriggers(QAbstractItemView::NoEditTriggers);branches->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);int b=0;for(const auto &branch:p.local_branch_dependencies())branches->setItem(b++,0,new QTableWidgetItem(text(branch)));config->addWidget(branches);
    auto *fetch=addTab(tr("抓取范围"));
    fetch->addWidget(plain(p.conventional_fetch_mapping()?tr("识别到单一常规分支映射；下表为本地命名空间记录。"):tr("映射非单一常规分支映射或存在重叠命名空间，不能推断抓取范围。")));
    fetch->addWidget(plain(tr("URL 重写：%1；未展开 include %2 条。%3 失效引用、远端新增对象、认证和实际抓取结果未知；没有剪枝或标签清理授权。")
        .arg(p.rewrite_rules_present()?tr("存在"):tr("直接配置未发现")).arg(p.include_count()).arg(p.refs_known()?tr("已读取局部命名空间。"):tr("局部引用读取未获安全验证。"))));
    auto *tips=new QTableWidget(p.tips_size(),3);tips->setObjectName("remoteReviewTips");tips->setHorizontalHeaderLabels({tr("本地跟踪引用"),tr("对象 ID"),tr("类型")});tips->setEditTriggers(QAbstractItemView::NoEditTriggers);tips->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);
    int i=0;for(const auto &tip:p.tips()){tips->setItem(i,0,new QTableWidgetItem(text(tip.display_ref())));tips->setItem(i,1,new QTableWidgetItem(text(tip.oid())));tips->setItem(i,2,new QTableWidgetItem(tip.symbolic()?tr("符号引用"):tr("直接引用")));++i;}fetch->addWidget(tips);
    auto *pull=addTab(tr("拉取与整合"));
    auto *graph=plain(p.graph_known()?tr("本地领先 %1 · 本地落后 %2\nHEAD：%3\n本地上游：%4\n观测尖端：%5\n共同祖先：%6")
        .arg(p.ahead()).arg(p.behind()).arg(text(p.head_oid()),text(p.upstream_ref()),text(p.observed_upstream_oid()),text(p.merge_base_oid())):
        tr("当前分支的明确本地跟踪关系或完整祖先信息未知，不推断远端差异。"));graph->setObjectName("remoteReviewGraph");pull->addWidget(graph);
    pull->addWidget(plain(p.graph_known()?(p.ahead()&&p.behind()?tr("存在分叉：仅快进不可行；合并或变基须独立核对工作区、冲突和授权。"):p.behind()?tr("就此本地快照，存在快进关系；不代表工作区可安全整合。"):tr("就此本地快照，本地没有需要拉取的独有上游提交。")):tr("仅快进、合并、变基均没有已验证的执行方案。")));
    pull->addStretch();
    auto *push=addTab(tr("推送风险"));
    auto *sourceTarget=new QHBoxLayout;auto *source=new QVBoxLayout;source->addWidget(plain(tr("本地分支（打开时固定）")));
    auto *local=plain(repo_.head_ref().empty()?tr("分离 HEAD"):text(repo_.head_ref())+"\n"+text(p.head_oid()));local->setObjectName("pushReviewLocal");source->addWidget(local);sourceTarget->addLayout(source,1);sourceTarget->addWidget(plain(tr("→")));
    auto *target=new QVBoxLayout;target->addWidget(plain(tr("本地跟踪引用（不是服务端）")));auto *remote=plain(p.observed_upstream_oid().empty()?tr("未确认上游尖端"):text(p.upstream_ref())+"\n"+text(p.observed_upstream_oid()));remote->setObjectName("pushReviewObservedTarget");target->addWidget(remote);sourceTarget->addLayout(target,1);push->addLayout(sourceTarget);
    auto *snapshot=plain(p.graph_known()?tr("固定本地快照 · 领先 %1 / 落后 %2；%3").arg(p.ahead()).arg(p.behind()).arg(p.behind()?tr("观测尖端不允许普通快进推送"):tr("就该观测尖端，历史可快进或相同")):tr("本地跟踪与完整祖先范围未知，不推断推送数量或快进关系。"));snapshot->setObjectName("pushReviewSnapshot");snapshot->setStyleSheet("background:#eef3fa;padding:10px;border-radius:6px;");push->addWidget(snapshot);
    auto *pending=plain(p.graph_known()?tr("本地领先 %1 个提交；尚未核实实际目标引用、服务端尖端或逐提交发送清单。").arg(p.ahead()):tr("待发送提交未知，未生成清单。"));pending->setObjectName("pushReviewPending");push->addWidget(pending);
    auto *tags=new QCheckBox(tr("同时推送相关附注标签（未核对，未开放）"));tags->setEnabled(false);push->addWidget(tags);
    push->addWidget(plain(tr("参数预览未生成：本地跟踪映射不等于推送 refspec；未验证推送 URL 与实际目标身份。不会复制可执行的推送命令。")));
    auto *send=new QPushButton(tr("推送（尚未开放写入）"));send->setObjectName("pushReviewExecuteBlocked");send->setEnabled(false);push->addWidget(send);
    auto *localCreate=new QPushButton(tr("受控本地接收器 · 固定引用仅建立"));localCreate->setObjectName("ordinaryLocalPublishPrepare");localCreate->setEnabled(!repo_.bare()&&!repo_.head_ref().empty()&&p.fetch_urls()==1&&p.push_urls()==0&&p.include_count()==0&&!p.rewrite_rules_present());push->addWidget(localCreate);
    auto *localCheck=new QPushButton(tr("受控本地引用 · 丢失结果核验"));localCheck->setObjectName("ordinaryLocalPublishRecheck");push->addWidget(localCheck);
    bool createLocal=false,recheckLocal=false;connect(localCreate,&QPushButton::clicked,&dialog,[&]{createLocal=true;dialog.accept();});connect(localCheck,&QPushButton::clicked,&dialog,[&]{recheckLocal=true;dialog.accept();});
    auto *materialImport=new QPushButton(tr("受控本地接收器 · 仅导入缺失对象"));materialImport->setObjectName("ordinaryReceiverImportPrepare");materialImport->setEnabled(!repo_.bare()&&!repo_.head_ref().empty()&&p.fetch_urls()==1&&p.push_urls()==0&&p.include_count()==0&&!p.rewrite_rules_present());push->addWidget(materialImport);
    auto *materialCheck=new QPushButton(tr("受控本地对象 · 只读结果核验"));materialCheck->setObjectName("ordinaryReceiverImportRecheck");push->addWidget(materialCheck);
    bool importMaterial=false,recheckMaterial=false;connect(materialImport,&QPushButton::clicked,&dialog,[&]{importMaterial=true;dialog.accept();});connect(materialCheck,&QPushButton::clicked,&dialog,[&]{recheckMaterial=true;dialog.accept();});
    push->addWidget(plain(p.graph_known()&&p.behind()?tr("观测到本地上游存在本地没有的提交，目标若仍是该尖端，普通推送可能非快进被拒绝。"):tr("服务器尖端、保护规则、租约和认证状态未知；没有观察到实际服务器拒绝结果。")));
    push->addWidget(plain(tr("不会自动强推、使用租约、重放旧请求或把局部快照称为实际发布成功。独立推送 URL 与抓取 URL 可能不同。")));push->addStretch();
    auto *actions=new QHBoxLayout;v->addLayout(actions);auto *edit=new QPushButton(tr("编辑选中远端（草稿）"));actions->addWidget(edit);auto *again=new QPushButton(tr("重新核对本地快照"));actions->addWidget(again);auto *live=new QPushButton(tr("实时读取资格复核"));live->setObjectName("liveRemotePrepare");live->setEnabled(p.fetch_urls()==1&&p.include_count()==0&&!p.rewrite_rules_present());actions->addWidget(live);auto *auth=new QPushButton(tr("所选远端认证复核"));auth->setObjectName("selectedAuthPrepare");actions->addWidget(auth);auto *close=new QPushButton(tr("关闭"));actions->addWidget(close);
    auto *recoverActions=new QHBoxLayout;v->addLayout(recoverActions);
    auto *upstreamStatus=new QPushButton(tr("核对当前上游与同步状态"));upstreamStatus->setObjectName("ordinaryUpstreamPrepare");upstreamStatus->setEnabled(!repo_.bare()&&!repo_.head_ref().empty());recoverActions->addWidget(upstreamStatus);
    auto *association=new QPushButton(tr("核实远程与跟踪 · 补设上游"));association->setObjectName("ordinaryAssociationPrepare");association->setEnabled(!repo_.bare()&&!repo_.head_ref().empty());recoverActions->addWidget(association);
    bool associationRead=false;connect(association,&QPushButton::clicked,&dialog,[&]{associationRead=true;dialog.accept();});
    bool upstreamRead=false;connect(upstreamStatus,&QPushButton::clicked,&dialog,[&]{upstreamRead=true;dialog.accept();});
    auto *publicationRecover=new QPushButton(tr("跟踪发布只读核验"));publicationRecover->setObjectName("liveFetchPublicationRecover");
    publicationRecover->setEnabled(p.remote_name()=="owned"&&repo_.root().rfind("/tmp/gitdock-owned-remote-",0)==0);recoverActions->addWidget(publicationRecover);
    auto *importRecover=new QPushButton(tr("对象导入核验"));importRecover->setObjectName("controlledImportRecover");recoverActions->addWidget(importRecover);bool importReadback=false;connect(importRecover,&QPushButton::clicked,&dialog,[&]{importReadback=true;dialog.accept();});
    auto *ordinaryRecover=new QPushButton(tr("普通跟踪核验"));ordinaryRecover->setObjectName("ordinaryTrackingRecover");recoverActions->addWidget(ordinaryRecover);bool ordinaryReadback=false;
    connect(ordinaryRecover,&QPushButton::clicked,&dialog,[&]{ordinaryReadback=true;dialog.accept();});
    bool publicationReadback=false;connect(publicationRecover,&QPushButton::clicked,&dialog,[&]{publicationReadback=true;dialog.accept();});
    bool retry=false,editing=false,liveRead=false,authReview=false;connect(auth,&QPushButton::clicked,&dialog,[&]{authReview=true;dialog.accept();});connect(live,&QPushButton::clicked,&dialog,[&]{liveRead=true;dialog.accept();});connect(edit,&QPushButton::clicked,&dialog,[&]{editing=true;dialog.accept();});connect(again,&QPushButton::clicked,&dialog,[&]{retry=true;dialog.accept();});connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    tabs->setCurrentIndex(qBound(0,remoteReviewTab_,tabs->count()-1));
    dialog.resize(1050,620);dialog.exec();
    remoteReviewTab_=tabs->currentIndex();
    if(importMaterial&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){
        QDialog d(this);d.setWindowTitle(tr("受控本地对象 · 预核验"));auto *l=new QVBoxLayout(&d);l->addWidget(plain(tr("只向此前登记的生成本地接收器导入固定 HEAD 缺失的完整闭包；实际 main 必须不存在。仅建立新 pack/idx，不建立引用、不覆盖对象、不开启外部推送。")));
        auto *consent=new QCheckBox(tr("明确选中该接收器并批准源外私有 vault 保存实际对象材料与缺失备份"));consent->setObjectName("ordinaryReceiverImportVaultConsent");l->addWidget(consent);auto *go=new QPushButton(tr("独立预核验"));go->setEnabled(false);l->addWidget(go);connect(consent,&QCheckBox::toggled,go,&QPushButton::setEnabled);connect(go,&QPushButton::clicked,&d,&QDialog::accept);auto *cancel=new QPushButton(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&d,&QDialog::reject);
        if(d.exec()==QDialog::Accepted&&consent->isChecked()&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){gitdock::v1::Request r;auto *n=r.mutable_ordinary_receiver_import_prepare();n->set_tree_id(p.tree_id());n->set_remote_name(p.remote_name());n->set_explicitly_review(true);n->set_explicitly_approve_vault(true);queue({Kind::OrdinaryReceiverImportPrepare,std::move(r)});}
    }
    if(recheckMaterial&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_)openOrdinaryReceiverImportRecheck(p.remote_name());
    if(createLocal&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){
        QDialog consentDialog(this);consentDialog.setWindowTitle(tr("受控本地引用 · 仅建立预核验"));auto *l=new QVBoxLayout(&consentDialog);
        l->addWidget(plain(tr("仅登记的生成本地接收器、固定不存在的 main 引用、且候选完整对象已存在于接收器。禁止导入对象、覆盖、推送到外部或任何普通源写入。")));
        auto *consent=new QCheckBox(tr("明确选中此接收器并批准登记的源外私有 vault 记录精确缺失及持久收据"));consent->setObjectName("ordinaryLocalPublishVaultConsent");l->addWidget(consent);
        auto *go=new QPushButton(tr("预核验（未建立引用）"));go->setEnabled(false);l->addWidget(go);connect(consent,&QCheckBox::toggled,go,&QPushButton::setEnabled);connect(go,&QPushButton::clicked,&consentDialog,&QDialog::accept);auto *cancel=new QPushButton(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&consentDialog,&QDialog::reject);
        if(consentDialog.exec()==QDialog::Accepted&&consent->isChecked()&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){gitdock::v1::Request r;auto *next=r.mutable_ordinary_local_publish_prepare();next->set_tree_id(p.tree_id());next->set_remote_name(p.remote_name());next->set_explicitly_review(true);next->set_explicitly_approve_vault(true);queue({Kind::OrdinaryLocalPublishPrepare,std::move(r)});}
    }
    if(recheckLocal&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_)openOrdinaryLocalPublishRecheck(p.remote_name());
    if(authReview&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_)openSelectedAuth(p.remote_name(),p.tree_id(),remoteReviewTab_==3?gitdock::v1::SELECTED_AUTH_DIRECTION_PUSH:gitdock::v1::SELECTED_AUTH_DIRECTION_FETCH);
    if(editing&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_)openRemoteEndpointDraft(p.remote_name(),p.tree_id());
    if(importReadback&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_)openControlledImportRecheck(p.remote_name());
    if(ordinaryReadback&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_)openOrdinaryTrackingRecheck(p.remote_name());
    if(publicationReadback&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_)openLiveFetchPublicationRecheck();
    if(associationRead&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request r;auto *next=r.mutable_ordinary_association_prepare();next->set_tree_id(p.tree_id());next->set_remote_name(p.remote_name());queue({Kind::OrdinaryAssociationPrepare,std::move(r)});
    }
    if(upstreamRead&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request r;auto *next=r.mutable_ordinary_upstream_prepare();next->set_tree_id(p.tree_id());next->set_remote_name(p.remote_name());queue({Kind::OrdinaryUpstreamPrepare,std::move(r)});
    }
    if(liveRead&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request r;auto *next=r.mutable_live_remote_prepare();next->set_tree_id(p.tree_id());next->set_remote_name(p.remote_name());
        if(p.upstream_ref()=="refs/remotes/"+p.remote_name()+"/main")next->set_previously_observed_oid(p.observed_upstream_oid());
        queue({Kind::LiveRemotePrepare,std::move(r)});
    }
    if(retry&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request r;auto *next=r.mutable_remote_review();next->set_tree_id(p.tree_id());next->set_remote_name(p.remote_name());next->set_previously_observed_oid(p.observed_upstream_oid());queue({Kind::RemoteReview,std::move(r)});
    }
}

void MainWindow::openRemoteEndpointDraft(const std::string &name,const std::string &tree){
    if(!hasRepo_||active_||repo_.tree_id()!=tree)return;
    const auto gen=generation_;
    QDialog dialog(this);dialog.setWindowTitle(tr("远端地址编辑草稿"));auto *v=new QVBoxLayout(&dialog);
    v->addWidget(plain(tr("远端：%1 · 当前仓库直接配置。当前地址不会显示；核对将使用私有内存中的实际 Git 直接配置解析，不连接或保存。").arg(text(name))));
    auto *operation=new QComboBox;operation->setObjectName("remoteEndpointOperation");
    operation->addItem(tr("拟议替换抓取地址（单值）"),gitdock::v1::REMOTE_ENDPOINT_REPLACE_FETCH);
    operation->addItem(tr("拟议替换独立推送地址（单值）"),gitdock::v1::REMOTE_ENDPOINT_REPLACE_PUSH);
    operation->addItem(tr("拟议移除独立推送地址覆盖"),gitdock::v1::REMOTE_ENDPOINT_REMOVE_PUSH_OVERRIDE);
    operation->addItem(tr("拟议移除所选远端直接配置"),gitdock::v1::REMOTE_ENDPOINT_REMOVE_REMOTE_CONFIG);
    v->addWidget(operation);auto *candidate=new QLineEdit;candidate->setObjectName("remoteEndpointValue");candidate->setMaxLength(2048);candidate->setEchoMode(QLineEdit::PasswordEchoOnEdit);candidate->setPlaceholderText(tr("拟议地址（请勿输入凭据）"));v->addWidget(candidate);
    auto *hint=plain(QString());v->addWidget(hint);
    auto *row=new QHBoxLayout;v->addLayout(row);auto *preview=new QPushButton(tr("核对地址变更草稿"));auto *cancel=new QPushButton(tr("取消"));preview->setAutoDefault(false);cancel->setAutoDefault(false);row->addWidget(preview);row->addWidget(cancel);
    auto update=[&]{
        const int op=operation->currentData().toInt();const bool input=op==gitdock::v1::REMOTE_ENDPOINT_REPLACE_FETCH||op==gitdock::v1::REMOTE_ENDPOINT_REPLACE_PUSH;
        candidate->setEnabled(input);preview->setEnabled(!input||!candidate->text().trimmed().isEmpty());
        hint->setText(input?tr("支持无内嵌凭据的 HTTP(S)/SSH/Git URL、路径型 file URL 或绝对本地路径。拒绝未知 helper、查询字符串、凭据和远程文件主机；不验证连通性。"):
            op==gitdock::v1::REMOTE_ENDPOINT_REMOVE_PUSH_OVERRIDE?tr("仅拟议移除独立 pushurl；不会推断有效推送目标。"):tr("仅拟议移除本地所选远端的配置，不移除服务器仓库、分支或本地跟踪引用。"));
    };
    connect(operation,qOverload<int>(&QComboBox::currentIndexChanged),&dialog,update);connect(candidate,&QLineEdit::textChanged,&dialog,update);
    connect(preview,&QPushButton::clicked,&dialog,&QDialog::accept);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);update();dialog.resize(700,340);
    if(dialog.exec()!=QDialog::Accepted||active_||!hasRepo_||repo_.tree_id()!=tree||generation_!=gen||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_remote_endpoint_draft();q->set_tree_id(tree);q->set_remote_name(name);q->set_operation(static_cast<gitdock::v1::RemoteEndpointOperation>(operation->currentData().toInt()));
    q->set_verify_private_candidate(true);if(candidate->isEnabled())q->set_candidate(candidate->text().toStdString());
    queue({Kind::RemoteEndpointDraft,std::move(r)});
}

void MainWindow::showRemoteEndpointDraft(const gitdock::v1::RemoteEndpointDraft &p,const gitdock::v1::RemoteEndpointDraftQuery &q){
    const auto op=p.operation();const bool replacing=op==gitdock::v1::REMOTE_ENDPOINT_REPLACE_FETCH||op==gitdock::v1::REMOTE_ENDPOINT_REPLACE_PUSH;
    const QStringList transports={"http","https","ssh","git","file","local"};
    const bool valid=q.operation()==op&&op>=gitdock::v1::REMOTE_ENDPOINT_REPLACE_FETCH&&op<=gitdock::v1::REMOTE_ENDPOINT_REMOVE_REMOTE_CONFIG&&p.direct_remote_keys()>0&&p.direct_remote_keys()<=1024&&
        quint64(p.direct_fetch_count())+p.direct_push_count()+p.direct_fetch_rules()+p.direct_push_rules()<=p.direct_remote_keys()&&
        p.configured_branch_dependencies()<=1024&&
        p.planned_fetch_count()==(op==gitdock::v1::REMOTE_ENDPOINT_REPLACE_FETCH?1u:op==gitdock::v1::REMOTE_ENDPOINT_REMOVE_REMOTE_CONFIG?0u:p.direct_fetch_count())&&
        p.planned_push_count()==(op==gitdock::v1::REMOTE_ENDPOINT_REPLACE_PUSH?1u:op==gitdock::v1::REMOTE_ENDPOINT_REMOVE_PUSH_OVERRIDE||op==gitdock::v1::REMOTE_ENDPOINT_REMOVE_REMOTE_CONFIG?0u:p.direct_push_count())&&
        (replacing?transports.contains(text(p.candidate_transport())):p.candidate_transport().empty())&&
        p.native_direct_candidate_verified()==q.verify_private_candidate()&&p.direct_fetch_dependency_refs_size()<=1024&&p.direct_push_dependency_refs_size()<=1024;
    if(!valid){offline(tr("远端地址草稿与当前请求不一致，请重新打开仓库。"));return;}
    QDialog dialog(this);dialog.setWindowTitle(tr("远端地址草稿复核"));auto *v=new QVBoxLayout(&dialog);
    v->addWidget(plain(tr("远端：%1 · 当前仓库直接配置。候选地址及当前地址均未显示。").arg(text(p.remote_name()))));
    v->addWidget(plain(tr("抓取地址记录：%1 → %2\n独立推送地址记录：%3 → %4\n直接抓取映射 %5 条，推送规则 %6 条。")
        .arg(p.direct_fetch_count()).arg(p.planned_fetch_count()).arg(p.direct_push_count()).arg(p.planned_push_count()).arg(p.direct_fetch_rules()).arg(p.direct_push_rules())));
    if(replacing)v->addWidget(plain(tr("候选类型：%1（仅语法分类，未验证目标身份、路径、认证或可达性）。").arg(text(p.candidate_transport()))));
    if(p.native_direct_candidate_verified()){auto *proof=plain(tr("实际 Git 私有内存候选直接记录已逐项回读；原配置物理标识及字节重新核对未变化。未保存。"));proof->setObjectName("remoteEndpointNativeProof");v->addWidget(proof);}
    if(op==gitdock::v1::REMOTE_ENDPOINT_REMOVE_REMOTE_CONFIG)v->addWidget(plain(tr("拟议移除本地远端配置记录 %1 条；关联分支配置 %2 个，%3 不改变服务器或引用。").arg(p.direct_remote_keys()).arg(p.configured_branch_dependencies()).arg(p.dependencies_incomplete()?tr("依赖存在未确认项。"):tr("仅直接配置。"))));
    if(op==gitdock::v1::REMOTE_ENDPOINT_REMOVE_REMOTE_CONFIG&&p.native_direct_candidate_verified()){
        auto *deps=new QTableWidget(p.direct_fetch_dependency_refs_size()+p.direct_push_dependency_refs_size(),2);deps->setObjectName("remoteEndpointDependencies");deps->setHorizontalHeaderLabels({tr("直接配置分支键"),tr("关联方向")});deps->setEditTriggers(QAbstractItemView::NoEditTriggers);deps->horizontalHeader()->setStretchLastSection(true);int row=0;
        for(const auto &ref:p.direct_fetch_dependency_refs()){deps->setItem(row,0,new QTableWidgetItem(text(ref)));deps->setItem(row++,1,new QTableWidgetItem(tr("branch.remote")));}
        for(const auto &ref:p.direct_push_dependency_refs()){deps->setItem(row,0,new QTableWidgetItem(text(ref)));deps->setItem(row++,1,new QTableWidgetItem(tr("branch.pushRemote")));}v->addWidget(deps);
        v->addWidget(plain(tr("直接 remote.pushDefault 关联：%1。%2 以上只是配置键，不确认当前分支存在或有效跟踪关系，不删除服务器仓库或本地引用。")
            .arg(p.direct_push_default_dependency()?tr("存在"):tr("未发现"),p.private_candidate_dependencies_incomplete()?tr("存在未确认依赖。"):tr("仅直接配置。"))));
    }
    v->addWidget(plain(tr("未展开 include %1 条；URL 重写规则：%2。不能推断继承或重写后目标。多值替换需逐项复核；此结果不是保存、连通或写入授权。")
        .arg(p.include_count()).arg(p.rewrite_rules_present()?tr("存在"):tr("直接配置未发现"))));
    auto *close=new QPushButton(tr("关闭（不保存）"));v->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::accept);dialog.resize(760,op==gitdock::v1::REMOTE_ENDPOINT_REMOVE_REMOTE_CONFIG?550:400);dialog.exec();
}


void MainWindow::showLiveRemotePlan(const gitdock::v1::LiveRemotePlan &p,const gitdock::v1::LiveRemotePrepare &q){
    const auto &id=p.workspace_id();if(p.challenge().size()!=32||id.size()!=16||id.find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")!=std::string::npos){
        offline(tr("实时读取复核结果不一致。"));return;
    }
    const auto gen=generation_;QDialog dialog(this);dialog.setWindowTitle(tr("实时读取 · 明确确认"));auto *layout=new QVBoxLayout(&dialog);
    layout->addWidget(plain(tr("所选远端：%1\n仅已登记的应用自有本地接收器：%2。此次实际读取接收器的 HEAD/main 公告；不下载对象、不抓取、不推送、不改变引用/配置、不联网。HTTPS、SSH 与外部认证尚未开放。").arg(text(p.remote_name()),text(id))));
    auto *consent=new QCheckBox(tr("明确同意读取上述选中接收器的实时引用"));consent->setObjectName("liveRemoteConsent");layout->addWidget(consent);
    auto *row=new QHBoxLayout;layout->addLayout(row);auto *read=new QPushButton(tr("读取实时引用"));read->setObjectName("liveRemoteRead");read->setEnabled(false);read->setAutoDefault(false);row->addWidget(read);auto *cancel=new QPushButton(tr("取消"));cancel->setDefault(true);row->addWidget(cancel);
    connect(consent,&QCheckBox::toggled,read,&QPushButton::setEnabled);connect(read,&QPushButton::clicked,&dialog,&QDialog::accept);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);
    dialog.resize(640,300);
    if(dialog.exec()!=QDialog::Accepted||!consent->isChecked()||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=p.tree_id()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *next=r.mutable_live_remote_read();next->set_tree_id(p.tree_id());next->set_remote_name(p.remote_name());next->set_workspace_id(p.workspace_id());next->set_challenge(p.challenge());next->set_explicitly_consented(true);next->set_previously_observed_oid(q.previously_observed_oid());
    queue({Kind::LiveRemoteRead,std::move(r)});
}

void MainWindow::showLiveRemoteObservation(const gitdock::v1::LiveRemoteObservation &p,const gitdock::v1::LiveRemoteRead &q){
    const auto &oid=p.observed_main_oid();const auto len=repo_.object_format()=="sha256"?64u:40u;
    bool valid=p.object_format()==repo_.object_format()&&p.source_config_unchanged()&&!p.network_used()&&p.observed_head_oid()==oid&&
     (p.receiver_empty()?oid.empty():oid.size()==len&&oid.find_first_not_of("0123456789abcdef")==std::string::npos&&oid.find_first_not_of('0')!=std::string::npos)&&
     p.snapshot_changed()==(!q.previously_observed_oid().empty()&&q.previously_observed_oid()!=oid);
    valid&=p.fetch_challenge().empty()?p.local_head_oid().empty():p.fetch_challenge().size()==32&&!p.receiver_empty()&&p.local_head_oid()==repo_.head_oid()&&p.local_head_oid().size()==len;
    if(!valid){offline(tr("实时远端引用结果不一致。"));return;}
    const auto gen=generation_;QDialog dialog(this);dialog.setWindowTitle(tr("已观察接收器实时引用"));auto *layout=new QVBoxLayout(&dialog);
    auto *status=plain(tr("接收器：%1 · %2\n%3\n%4\n直接源配置未改变；未抓取、未更新本地引用、未联网。外部服务器及认证状态未知。")
        .arg(text(p.remote_name()),text(p.workspace_id()),p.receiver_empty()?tr("接收器实际尚无 main 提交。"):tr("HEAD → refs/heads/main\n当前尖端：%1").arg(text(oid)),p.snapshot_changed()?tr("与之前核对的尖端不同；请重新复核。"):tr("本次实际观察不保证将来尖端。")));
    status->setObjectName("liveRemoteStatus");status->setTextInteractionFlags(Qt::TextSelectableByMouse);layout->addWidget(status);
    auto *row=new QHBoxLayout;layout->addLayout(row);auto *again=new QPushButton(tr("重新生成读取复核"));again->setObjectName("liveRemoteAgain");row->addWidget(again);auto *close=new QPushButton(tr("关闭"));close->setDefault(true);row->addWidget(close);bool retry=false;
    bool preview=false;
    auto *previewButton=new QPushButton(tr("私有抓取预核验"));previewButton->setObjectName("liveFetchPreview");previewButton->setEnabled(false);row->insertWidget(1,previewButton);
    auto *consent=new QCheckBox(tr("独立同意将实际远端对象传入一次性私有接收器，仅比较固定提交，不写当前仓库"));consent->setObjectName("liveFetchConsent");consent->setEnabled(p.fetch_challenge().size()==32);layout->insertWidget(layout->count()-1,consent);
    connect(consent,&QCheckBox::toggled,&dialog,[&](bool checked){previewButton->setEnabled(checked&&p.fetch_challenge().size()==32);});
    connect(previewButton,&QPushButton::clicked,&dialog,[&]{if(consent->isChecked()){preview=true;dialog.accept();}});
    connect(again,&QPushButton::clicked,&dialog,[&]{retry=true;dialog.accept();});connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.resize(780,400);dialog.exec();
    if(preview&&consent->isChecked()&&p.fetch_challenge().size()==32&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request r;auto *next=r.mutable_live_fetch_preview();next->set_tree_id(p.tree_id());next->set_remote_name(p.remote_name());next->set_workspace_id(p.workspace_id());next->set_challenge(p.fetch_challenge());next->set_explicitly_consented(true);next->set_reviewed_remote_oid(p.observed_main_oid());next->set_reviewed_local_oid(p.local_head_oid());queue({Kind::LiveFetchPreview,std::move(r)});
    }
    if(retry&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request r;auto *next=r.mutable_live_remote_prepare();next->set_tree_id(p.tree_id());next->set_remote_name(p.remote_name());next->set_previously_observed_oid(p.observed_main_oid());queue({Kind::LiveRemotePrepare,std::move(r)});
    }
}


void MainWindow::showLiveFetchObservation(const gitdock::v1::LiveFetchObservation &p,const gitdock::v1::LiveFetchPreview &q){
    const auto len=repo_.object_format()=="sha256"?64u:40u;
    auto oid=[&](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    const bool valid=(p.import_challenge().empty()||p.import_challenge().size()==32&&p.local_oid()!=p.remote_oid()&&p.ordinary_publication_challenge().empty()&&p.publication_challenge().empty())&&(p.ordinary_publication_challenge().empty()||p.ordinary_publication_challenge().size()==32&&p.publication_challenge().empty()&&p.import_challenge().empty())&&(p.publication_challenge().empty()||p.publication_challenge().size()==32&&p.local_oid()==p.remote_oid()&&p.remote_name()=="owned")&&p.object_format()==repo_.object_format()&&p.local_oid()==q.reviewed_local_oid()&&p.remote_oid()==q.reviewed_remote_oid()&&p.local_oid()==repo_.head_oid()&&oid(p.local_oid())&&oid(p.remote_oid())&&oid(p.local_tree_oid())&&oid(p.remote_tree_oid())&&
      !p.local_author().empty()&&!p.remote_author().empty()&&p.local_author().size()<=256&&p.remote_author().size()<=256&&p.pack_bytes()>0&&p.pack_bytes()<=4*1024*1024&&
      p.private_receiver_verified()&&p.source_config_unchanged()&&p.source_head_unchanged()&&!p.network_used()&&p.added()+p.modified()+p.unchanged()<=2000&&p.removed()+p.modified()+p.unchanged()<=2000&&
      (p.local_tree_oid()!=p.remote_tree_oid()||(p.added()==0&&p.removed()==0&&p.modified()==0));
    if(!valid){offline(tr("独立抓取预核验结果不一致。"));return;}
    QDialog dialog(this);dialog.setWindowTitle(tr("实际私有抓取预核验"));auto *v=new QVBoxLayout(&dialog);
    auto *status=plain(tr("已将实际 Git pack（%1 字节）传入并核验一次性私有接收器。当前仓库未抓取、未写对象/引用/工作区。\n本地提交：%2\n远端提交：%3\n本地作者：%4；远端作者：%5；身份%6\n树比较：新增 %7，删除 %8，修改 %9，未变 %10。仅比较固定提交树，不推断祖先/合并关系。")
     .arg(p.pack_bytes()).arg(text(p.local_oid()),text(p.remote_oid()),text(p.local_author()),text(p.remote_author()),p.author_same()?tr("相同"):tr("不同")).arg(p.added()).arg(p.removed()).arg(p.modified()).arg(p.unchanged()));
    status->setObjectName("liveFetchStatus");status->setTextInteractionFlags(Qt::TextSelectableByMouse);v->addWidget(status);
    v->addWidget(plain(tr("未联网，私有接收器已释放。远端重新变化须重新读取；此结果不代表实际仓库已更新。")));
    auto *review=new QPushButton(tr("复核固定本地跟踪发布及持久备份"));review->setObjectName("liveFetchPublishPrepare");review->setEnabled(p.publication_challenge().size()==32);v->addWidget(review);
    auto *vaultConsent=new QCheckBox(tr("同意将旧跟踪引用的精确值或不存在备份和任务收据保存到源仓库之外的应用自有私有 vault：%1；不复制源文件内容。").arg(text(p.workspace_id())));
    vaultConsent->setObjectName("ordinaryVaultConsent");vaultConsent->setEnabled(p.ordinary_publication_challenge().size()==32);v->addWidget(vaultConsent);
    auto *ordinaryReview=new QPushButton(tr("复核普通仓库跟踪引用及批准的 vault"));ordinaryReview->setObjectName("ordinaryTrackingPrepare");ordinaryReview->setEnabled(false);v->addWidget(ordinaryReview);
    connect(vaultConsent,&QCheckBox::toggled,&dialog,[&](bool yes){ordinaryReview->setEnabled(yes&&p.ordinary_publication_challenge().size()==32);});bool ordinaryProceed=false;
    connect(ordinaryReview,&QPushButton::clicked,&dialog,[&]{ordinaryProceed=true;dialog.accept();});
    auto *importVault=new QCheckBox(tr("同意将受控远端的实际 pack/idx、旧 tracking 状态及计划收据保存至源仓库之外的私有 vault：%1；此步不写源对象。").arg(text(p.workspace_id())));
    importVault->setObjectName("controlledImportVaultConsent");importVault->setEnabled(p.import_challenge().size()==32);v->addWidget(importVault);
    auto *importReview=new QPushButton(tr("生成缺失对象导入的持久复核"));importReview->setObjectName("controlledImportPrepare");importReview->setEnabled(false);v->addWidget(importReview);bool importProceed=false;
    connect(importVault,&QCheckBox::toggled,&dialog,[&](bool yes){importReview->setEnabled(yes&&p.import_challenge().size()==32);});connect(importReview,&QPushButton::clicked,&dialog,[&]{importProceed=true;dialog.accept();});
    auto *close=new QPushButton(tr("关闭"));close->setDefault(true);v->addWidget(close);bool proceed=false;const auto gen=generation_;
    connect(review,&QPushButton::clicked,&dialog,[&]{proceed=true;dialog.accept();});connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.resize(820,570);dialog.exec();
    if(importProceed&&importVault->isChecked()&&p.import_challenge().size()==32&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request r;auto *next=r.mutable_controlled_import_prepare();next->set_tree_id(p.tree_id());next->set_workspace_id(p.workspace_id());next->set_remote_name(p.remote_name());next->set_challenge(p.import_challenge());next->set_explicitly_review(true);next->set_explicitly_approve_vault(true);queue({Kind::ControlledImportPrepare,std::move(r)});
    }
    if(ordinaryProceed&&vaultConsent->isChecked()&&p.ordinary_publication_challenge().size()==32&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request r;auto *next=r.mutable_ordinary_tracking_prepare();next->set_tree_id(p.tree_id());next->set_workspace_id(p.workspace_id());next->set_remote_name(p.remote_name());next->set_challenge(p.ordinary_publication_challenge());next->set_explicitly_review(true);next->set_explicitly_approve_vault(true);queue({Kind::OrdinaryTrackingPrepare,std::move(r)});
    }
    if(proceed&&p.publication_challenge().size()==32&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request r;auto *next=r.mutable_live_fetch_publish_prepare();next->set_tree_id(p.tree_id());next->set_workspace_id(p.workspace_id());next->set_challenge(p.publication_challenge());next->set_explicitly_review(true);queue({Kind::LiveFetchPublishPrepare,std::move(r)});
    }
}


void MainWindow::showLiveFetchPublication(const gitdock::v1::LiveFetchPublication &p,const gitdock::v1::Request &q){
    const auto len=repo_.object_format()=="sha256"?64u:40u;const auto &id=p.workspace_id();
    const bool common=id.size()==16&&id.find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")==std::string::npos&&
      p.plan_id().size()==32&&p.receipt_digest().size()==32&&p.candidate_oid().size()==len&&p.candidate_oid().find_first_not_of("0123456789abcdef")==std::string::npos&&p.tracking_ref()=="refs/remotes/owned/main"&&p.absence_backed_up()&&
      repo_.root()=="/tmp/gitdock-owned-remote-"+id+"/source";
    const bool preparing=q.has_live_fetch_publish_prepare();
    const auto expectedWorkspace=preparing?q.live_fetch_publish_prepare().workspace_id():q.has_live_fetch_publish_confirm()?q.live_fetch_publish_confirm().workspace_id():q.live_fetch_publish_recheck().workspace_id();
    const auto expectedPlan=preparing?p.plan_id():q.has_live_fetch_publish_confirm()?q.live_fetch_publish_confirm().plan_id():q.live_fetch_publish_recheck().plan_id();
    if(!common||id!=expectedWorkspace||p.plan_id()!=expectedPlan||
       (preparing?(!p.plan_ready()||p.challenge().size()!=32||p.task_id()!=0||p.completed()||p.unknown()||p.candidate_oid()!=repo_.head_oid()):
       (p.plan_ready()||!p.challenge().empty()||p.task_id()<=0||p.sequence()<=0||p.completed()==p.unknown()||p.completed()&&(!p.other_source_bytes_unchanged()||!p.receiver_unchanged()||p.observed_tracking_oid()!=p.candidate_oid())))){offline(tr("本地跟踪发布证据不一致。"));return;}
    const auto gen=generation_;QDialog dialog(this);dialog.setWindowTitle(preparing?tr("固定跟踪引用发布 · 独立确认"):tr("固定本地跟踪发布核验"));auto *layout=new QVBoxLayout(&dialog);
    const QString planId=QString::fromLatin1(QByteArray(p.plan_id().data(),qsizetype(p.plan_id().size())).toHex());
    auto *status=plain(preparing?tr("已持久保存旧引用不存在的备份。仅在预期旧值为不存在时，通过 CAS 建立 %1 → %2；不写对象、配置、HEAD 或工作区，也不联网。\n请保留计划标识：%3").arg(text(p.tracking_ref()),text(p.candidate_oid()),planId):
     tr("任务 %1 · 序号 %2\n%3\n跟踪尖端：%4\n计划标识：%5").arg(p.task_id()).arg(p.sequence()).arg(p.completed()?tr("已实际核验固定本地跟踪引用；其他源内容及接收库未改变。"):tr("结果未知或引用已变化；不会重放。"),p.observed_tracking_oid().empty()?tr("未核实"):text(p.observed_tracking_oid()),planId));
    status->setObjectName("liveFetchPublicationStatus");status->setTextInteractionFlags(Qt::TextSelectableByMouse);layout->addWidget(status);
    auto *copy=new QPushButton(tr("复制核验计划标识"));layout->addWidget(copy);connect(copy,&QPushButton::clicked,&dialog,[&]{QApplication::clipboard()->setText(planId);});
    auto *consent=new QCheckBox(tr("独立确认仅建立上述预期不存在的本地 tracking 引用"));consent->setObjectName("liveFetchPublishConsent");consent->setVisible(preparing);layout->addWidget(consent);
    auto *action=new QPushButton(preparing?tr("确认固定引用发布"):tr("只读重新核验"));action->setObjectName(preparing?"liveFetchPublishConfirm":"liveFetchPublishRecheck");action->setEnabled(!preparing);layout->addWidget(action);
    connect(consent,&QCheckBox::toggled,action,&QPushButton::setEnabled);bool proceed=false;connect(action,&QPushButton::clicked,&dialog,[&]{proceed=true;dialog.accept();});
    auto *close=new QPushButton(tr("关闭"));close->setDefault(true);layout->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.resize(760,390);dialog.exec();
    if(!proceed||!hasRepo_||active_||gen!=generation_||repo_.tree_id()!=p.tree_id()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;
    if(preparing&&consent->isChecked()){auto *n=r.mutable_live_fetch_publish_confirm();n->set_tree_id(p.tree_id());n->set_workspace_id(id);n->set_plan_id(p.plan_id());n->set_receipt_digest(p.receipt_digest());n->set_challenge(p.challenge());n->set_explicitly_confirmed(true);queue({Kind::LiveFetchPublishConfirm,std::move(r)});}
    else if(!preparing){auto *n=r.mutable_live_fetch_publish_recheck();n->set_tree_id(p.tree_id());n->set_workspace_id(id);n->set_plan_id(p.plan_id());queue({Kind::LiveFetchPublishRecheck,std::move(r)});}
}
void MainWindow::openLiveFetchPublicationRecheck(){
    const std::string root=repo_.root(),prefix="/tmp/gitdock-owned-remote-",suffix="/source";
    if(root.rfind(prefix,0)!=0||root.size()!=prefix.size()+16+suffix.size()||root.substr(root.size()-suffix.size())!=suffix)return;
    const auto id=root.substr(prefix.size(),16);if(id.find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")!=std::string::npos)return;
    const auto gen=generation_;QDialog dialog(this);dialog.setWindowTitle(tr("跟踪发布只读核验"));auto *layout=new QVBoxLayout(&dialog);auto *plan=new QLineEdit;plan->setMaxLength(64);plan->setPlaceholderText(tr("此前持久计划标识（64 位十六进制）"));layout->addWidget(plan);
    auto *go=new QPushButton(tr("只读核验"));go->setEnabled(false);layout->addWidget(go);auto *close=new QPushButton(tr("取消"));layout->addWidget(close);
    connect(plan,&QLineEdit::textChanged,&dialog,[&]{const auto s=plan->text().toStdString();go->setEnabled(s.size()==64&&s.find_first_not_of("0123456789abcdef")==std::string::npos);});connect(go,&QPushButton::clicked,&dialog,&QDialog::accept);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!go->isEnabled()||!hasRepo_||active_||generation_!=gen||repo_.root()!=root||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *n=r.mutable_live_fetch_publish_recheck();n->set_tree_id(repo_.tree_id());n->set_workspace_id(id);n->set_plan_id(QByteArray::fromHex(plan->text().toLatin1()).toStdString());queue({Kind::LiveFetchPublishRecheck,std::move(r)});
}


void MainWindow::showOrdinaryTrackingPublication(const gitdock::v1::OrdinaryTrackingPublication &p,const gitdock::v1::Request &q){
    const bool plan=q.has_ordinary_tracking_prepare();const auto &id=p.workspace_id();const auto len=repo_.object_format()=="sha256"?64u:40u;
    const auto expectedWorkspace=plan?q.ordinary_tracking_prepare().workspace_id():q.has_ordinary_tracking_confirm()?q.ordinary_tracking_confirm().workspace_id():q.ordinary_tracking_recheck().workspace_id();
    const auto expectedRemote=plan?q.ordinary_tracking_prepare().remote_name():q.has_ordinary_tracking_confirm()?q.ordinary_tracking_confirm().remote_name():q.ordinary_tracking_recheck().remote_name();
    const auto expectedPlan=plan?p.plan_id():q.has_ordinary_tracking_confirm()?q.ordinary_tracking_confirm().plan_id():q.ordinary_tracking_recheck().plan_id();
    const auto &old=p.expected_old_oid();
    const bool backupValid=p.exact_old_ref_backed_up()&&(p.absence_backed_up()?old.empty()&&!p.fast_forward_verified():old.size()==len&&old.find_first_not_of("0123456789abcdef")==std::string::npos&&old!=p.candidate_oid()&&p.fast_forward_verified());
    if(id!=expectedWorkspace||p.remote_name()!=expectedRemote||p.plan_id()!=expectedPlan||p.plan_id().size()!=32||p.receipt_digest().size()!=32||p.tracking_ref()!="refs/remotes/"+p.remote_name()+"/main"||p.candidate_oid().size()!=len||p.candidate_oid().find_first_not_of("0123456789abcdef")!=std::string::npos||p.source_head_oid().size()!=len||p.source_head_oid().find_first_not_of("0123456789abcdef")!=std::string::npos||!backupValid||
      (plan?(!p.plan_ready()||p.challenge().size()!=32||p.task_id()!=0||p.completed()||p.unknown()||p.source_head_oid()!=repo_.head_oid()): (p.plan_ready()||!p.challenge().empty()||p.task_id()<=0||p.sequence()<=0||p.completed()==p.unknown()||p.completed()&&(!p.source_config_head_verified()||!p.receiver_unchanged()||!p.only_tracking_written_by_core()||p.observed_tracking_oid()!=p.candidate_oid())))){offline(tr("普通仓库跟踪发布证据不一致。"));return;}
    const auto gen=generation_;QDialog dialog(this);dialog.setWindowTitle(plan?tr("普通仓库固定跟踪 · 独立确认"):tr("普通仓库固定跟踪核验"));auto *layout=new QVBoxLayout(&dialog);
    const auto planId=QString::fromLatin1(QByteArray(p.plan_id().data(),qsizetype(p.plan_id().size())).toHex());
    auto *status=plain(plan?tr("所选源：%1\n批准的源外私有 vault：%2\n已持久保存精确旧值备份：%3。%4\n固定 Git 兼容 lock 与预期旧值 CAS：%5 → %6；不写对象、HEAD、索引、配置或工作区，不联网，无强制覆盖或删除。\n核验计划：%7").arg(text(repo_.root()),text(id),old.empty()?tr("不存在"):text(old),old.empty()?tr("仅建立不存在的引用。"):tr("独立验证旧尖端是候选明确快进祖先。"),text(p.tracking_ref()),text(p.candidate_oid()),planId):
      tr("任务 %1 · 序号 %2\n%3\n跟踪尖端：%4\n核验计划：%5").arg(p.task_id()).arg(p.sequence()).arg(p.completed()?tr("已实际核验固定 tracking；源配置、HEAD 及接收库核验通过。"):tr("结果未知或已变化；不会重放。"),p.observed_tracking_oid().empty()?tr("未核实"):text(p.observed_tracking_oid()),planId));
    if(plan&&p.source_head_oid()!=p.candidate_oid())status->setText(status->text()+tr("\n源 HEAD 固定为 %1；候选对象已在源中，独立完整性验证通过，不导入对象。").arg(text(p.source_head_oid())));
    status->setObjectName("ordinaryTrackingStatus");status->setTextInteractionFlags(Qt::TextSelectableByMouse);layout->addWidget(status);
    auto *copy=new QPushButton(tr("复制核验标识及 vault ID"));layout->addWidget(copy);connect(copy,&QPushButton::clicked,&dialog,[&]{QApplication::clipboard()->setText(text(id)+"\n"+planId);});
    auto *consent=new QCheckBox(tr("明确确认仅按上述预期旧值建立或快进固定本地引用"));consent->setObjectName("ordinaryTrackingConsent");consent->setVisible(plan);layout->addWidget(consent);
    auto *go=new QPushButton(plan?tr("确认普通仓库固定跟踪"):tr("只读重新核验"));go->setObjectName(plan?"ordinaryTrackingConfirm":"ordinaryTrackingRecheck");go->setEnabled(!plan);layout->addWidget(go);
    connect(consent,&QCheckBox::toggled,go,&QPushButton::setEnabled);bool proceed=false;connect(go,&QPushButton::clicked,&dialog,[&]{proceed=true;dialog.accept();});
    auto *close=new QPushButton(tr("关闭"));close->setDefault(true);layout->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.resize(800,440);dialog.exec();
    if(!proceed||!hasRepo_||active_||gen!=generation_||repo_.tree_id()!=p.tree_id()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;if(plan&&consent->isChecked()){auto *n=r.mutable_ordinary_tracking_confirm();n->set_tree_id(p.tree_id());n->set_workspace_id(id);n->set_remote_name(p.remote_name());n->set_plan_id(p.plan_id());n->set_receipt_digest(p.receipt_digest());n->set_challenge(p.challenge());n->set_explicitly_confirmed(true);queue({Kind::OrdinaryTrackingConfirm,std::move(r)});}
    else if(!plan){auto *n=r.mutable_ordinary_tracking_recheck();n->set_tree_id(p.tree_id());n->set_workspace_id(id);n->set_remote_name(p.remote_name());n->set_plan_id(p.plan_id());queue({Kind::OrdinaryTrackingRecheck,std::move(r)});}
}
void MainWindow::openOrdinaryTrackingRecheck(const std::string &remote){
    const auto gen=generation_;QDialog dialog(this);dialog.setWindowTitle(tr("普通仓库跟踪只读核验"));auto *layout=new QVBoxLayout(&dialog);auto *vault=new QLineEdit;vault->setMaxLength(16);vault->setPlaceholderText(tr("此前批准的 vault ID"));layout->addWidget(vault);auto *plan=new QLineEdit;plan->setMaxLength(64);plan->setPlaceholderText(tr("此前持久计划标识"));layout->addWidget(plan);
    auto *go=new QPushButton(tr("只读核验"));go->setEnabled(false);layout->addWidget(go);auto *close=new QPushButton(tr("取消"));layout->addWidget(close);
    auto refresh=[&]{auto id=vault->text().toStdString(),p=plan->text().toStdString();go->setEnabled(id.size()==16&&id.find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")==std::string::npos&&p.size()==64&&p.find_first_not_of("0123456789abcdef")==std::string::npos);};
    connect(vault,&QLineEdit::textChanged,&dialog,refresh);connect(plan,&QLineEdit::textChanged,&dialog,refresh);connect(go,&QPushButton::clicked,&dialog,&QDialog::accept);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.resize(620,220);
    if(dialog.exec()!=QDialog::Accepted||!go->isEnabled()||!hasRepo_||active_||generation_!=gen||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *n=r.mutable_ordinary_tracking_recheck();n->set_tree_id(repo_.tree_id());n->set_workspace_id(vault->text().toStdString());n->set_remote_name(remote);n->set_plan_id(QByteArray::fromHex(plan->text().toLatin1()).toStdString());queue({Kind::OrdinaryTrackingRecheck,std::move(r)});
}


void MainWindow::showControlledImportPublication(const gitdock::v1::ControlledImportPublication &p,const gitdock::v1::Request &q){
    const bool plan=q.has_controlled_import_prepare();const auto len=repo_.object_format()=="sha256"?64u:40u;
    auto oid=[&](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    const auto workspace=plan?q.controlled_import_prepare().workspace_id():q.has_controlled_import_confirm()?q.controlled_import_confirm().workspace_id():q.controlled_import_recheck().workspace_id();
    const auto remote=plan?q.controlled_import_prepare().remote_name():q.has_controlled_import_confirm()?q.controlled_import_confirm().remote_name():q.controlled_import_recheck().remote_name();
    const auto expectedPlan=plan?p.plan_id():q.has_controlled_import_confirm()?q.controlled_import_confirm().plan_id():q.controlled_import_recheck().plan_id();
    const auto &name=p.pack_filename();const auto packId=name.size()==5+len+5&&name.rfind("pack-",0)==0&&name.substr(name.size()-5)==".pack"?name.substr(5,len):std::string();
    const bool valid=workspace==p.workspace_id()&&remote==p.remote_name()&&expectedPlan==p.plan_id()&&p.plan_id().size()==32&&p.receipt_digest().size()==32&&oid(p.source_head_oid())&&oid(p.candidate_oid())&&p.source_head_oid()!=p.candidate_oid()&&oid(packId)&&p.index_filename()=="pack-"+packId+".idx"&&p.tracking_ref()=="refs/remotes/"+remote+"/main"&&p.pack_bytes()>0&&p.pack_bytes()<=4*1024*1024&&p.index_bytes()>0&&p.index_bytes()<=4*1024*1024&&p.exact_backup_and_material()&&
      (p.expected_old_oid().empty()?!p.fast_forward_verified():oid(p.expected_old_oid())&&p.expected_old_oid()!=p.candidate_oid()&&p.fast_forward_verified())&&
      (plan?p.plan_ready()&&p.challenge().size()==32&&p.source_head_oid()==repo_.head_oid()&&p.task_id()==0&&!p.completed()&&!p.unknown():!p.plan_ready()&&p.challenge().empty()&&p.task_id()>0&&p.sequence()>0&&p.completed()!=p.unknown()&&(!p.completed()||(p.pack_present_verified()&&p.index_present_verified()&&p.source_object_closure_verified()&&p.source_config_head_verified()&&p.receiver_unchanged()&&p.observed_tracking_oid()==p.candidate_oid())));
    if(!valid){offline(tr("受控对象导入证据不一致。"));return;}
    const auto gen=generation_;QDialog dialog(this);dialog.setWindowTitle(plan?tr("受控缺失对象导入 · 独立确认"):tr("受控对象导入核验"));auto *layout=new QVBoxLayout(&dialog);
    const auto planId=QString::fromLatin1(QByteArray(p.plan_id().data(),qsizetype(p.plan_id().size())).toHex());
    auto *status=plain(plan?tr("源仓库：%1\n批准的源外 vault：%2\n已独立验证并持久保存真实 pack/idx 和旧跟踪备份。仅将以下两个不存在的不可变文件原子逐一发布；不覆盖相同或外来文件。\n%3（%4 字节）\n%5（%6 字节）\n本地 HEAD 保持：%7\n旧 tracking：%8；候选：%9\n源对象闭包核验后才建立或快进 tracking。部分结果保持未知，不会回滚、重试或清理。").arg(text(repo_.root()),text(workspace),text(p.pack_filename())).arg(p.pack_bytes()).arg(text(p.index_filename())).arg(p.index_bytes()).arg(text(p.source_head_oid()),p.expected_old_oid().empty()?tr("不存在"):text(p.expected_old_oid()),text(p.candidate_oid())):
      tr("任务 %1 · 序号 %2\n%3\n%4：%5\n%6：%7\n当前 tracking：%8\n本地 HEAD 与配置：%9").arg(p.task_id()).arg(p.sequence()).arg(p.completed()?tr("实际两对象文件、源对象闭包及 tracking 已核验。"):tr("结果未知或部分发布；不会回滚、重试或清理。"),text(p.pack_filename()),p.pack_present_verified()?tr("已核验存在"):tr("未核验存在"),text(p.index_filename()),p.index_present_verified()?tr("已核验存在"):tr("未核验存在"),p.observed_tracking_oid().empty()?tr("未核实/不存在"):text(p.observed_tracking_oid()),p.source_config_head_verified()?tr("已核验"):tr("未核验")));
    status->setObjectName("controlledImportStatus");status->setTextInteractionFlags(Qt::TextSelectableByMouse);layout->addWidget(status);
    layout->addWidget(plain(tr("核验计划标识：%1").arg(planId)));auto *copy=new QPushButton(tr("复制 vault 与核验计划 ID"));layout->addWidget(copy);connect(copy,&QPushButton::clicked,&dialog,[&]{QApplication::clipboard()->setText(text(workspace)+"\n"+planId);});
    auto *consent=new QCheckBox(tr("独立确认仅发布上述两个新对象文件及预期 tracking CAS；不可逆部分可能保留"));consent->setObjectName("controlledImportConsent");consent->setVisible(plan);layout->addWidget(consent);
    auto *go=new QPushButton(plan?tr("确认受控对象导入"):tr("只读重新核验"));go->setObjectName(plan?"controlledImportConfirm":"controlledImportRecheck");go->setEnabled(!plan);layout->addWidget(go);
    connect(consent,&QCheckBox::toggled,go,&QPushButton::setEnabled);bool proceed=false;connect(go,&QPushButton::clicked,&dialog,[&]{proceed=true;dialog.accept();});
    auto *close=new QPushButton(tr("关闭"));close->setDefault(true);layout->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.resize(850,550);dialog.exec();
    if(!proceed||!hasRepo_||active_||gen!=generation_||repo_.tree_id()!=p.tree_id()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;
    if(plan&&consent->isChecked()){auto *n=r.mutable_controlled_import_confirm();n->set_tree_id(p.tree_id());n->set_workspace_id(workspace);n->set_remote_name(remote);n->set_plan_id(p.plan_id());n->set_receipt_digest(p.receipt_digest());n->set_challenge(p.challenge());n->set_explicitly_confirmed(true);queue({Kind::ControlledImportConfirm,std::move(r)});}
    else if(!plan){auto *n=r.mutable_controlled_import_recheck();n->set_tree_id(p.tree_id());n->set_workspace_id(workspace);n->set_remote_name(remote);n->set_plan_id(p.plan_id());queue({Kind::ControlledImportRecheck,std::move(r)});}
}
void MainWindow::openControlledImportRecheck(const std::string &remote){
    const auto gen=generation_;QDialog dialog(this);dialog.setWindowTitle(tr("受控对象导入只读核验"));auto *layout=new QVBoxLayout(&dialog);auto *vault=new QLineEdit;vault->setMaxLength(16);vault->setPlaceholderText(tr("此前批准的 vault ID"));layout->addWidget(vault);auto *plan=new QLineEdit;plan->setMaxLength(64);plan->setPlaceholderText(tr("此前持久计划标识"));layout->addWidget(plan);
    auto *go=new QPushButton(tr("只读核验对象与 tracking"));go->setEnabled(false);layout->addWidget(go);auto *close=new QPushButton(tr("取消"));layout->addWidget(close);
    auto refresh=[&]{const auto id=vault->text().toStdString(),p=plan->text().toStdString();go->setEnabled(id.size()==16&&id.find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")==std::string::npos&&p.size()==64&&p.find_first_not_of("0123456789abcdef")==std::string::npos);};
    connect(vault,&QLineEdit::textChanged,&dialog,refresh);connect(plan,&QLineEdit::textChanged,&dialog,refresh);connect(go,&QPushButton::clicked,&dialog,&QDialog::accept);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.resize(640,230);
    if(dialog.exec()!=QDialog::Accepted||!go->isEnabled()||!hasRepo_||active_||generation_!=gen||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *n=r.mutable_controlled_import_recheck();n->set_tree_id(repo_.tree_id());n->set_workspace_id(vault->text().toStdString());n->set_remote_name(remote);n->set_plan_id(QByteArray::fromHex(plan->text().toLatin1()).toStdString());queue({Kind::ControlledImportRecheck,std::move(r)});
}

void MainWindow::showOrdinaryUpstreamPlan(const gitdock::v1::OrdinaryUpstreamPlan &p,const gitdock::v1::OrdinaryUpstreamPrepare &q,quint64 requestId){
    using namespace gitdock::v1;
    const auto len=repo_.object_format()=="sha256"?64u:40u;
    auto oid=[&](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    const bool ready=p.binding()==ORDINARY_UPSTREAM_BINDING_STATE_READY;
    bool valid=p.remote_name()==q.remote_name()&&p.local_branch()==repo_.head_ref()&&p.local_head_oid()==repo_.head_oid()&&oid(p.local_head_oid())&&
        p.binding()>=ORDINARY_UPSTREAM_BINDING_STATE_READY&&p.binding()<=ORDINARY_UPSTREAM_BINDING_STATE_TARGET_UNSUPPORTED&&
        (p.tracking_ref().empty()||p.tracking_ref()=="refs/remotes/"+p.remote_name()+"/main")&&(p.tracking_oid().empty()||oid(p.tracking_oid()))&&
        (ready?p.receipt_id().size()==32&&!p.tracking_ref().empty()&&oid(p.tracking_oid()):p.receipt_id().empty()&&p.edit_candidates().empty()&&!p.edits_available())&&
        p.edit_candidates_size()<=32&&(p.edits_available()?p.index_snapshot().size()==64&&p.index_snapshot().find_first_not_of("0123456789abcdef")==std::string::npos:p.edit_candidates().empty()&&p.index_snapshot().empty());
    QSet<QByteArray> keys;
    for(const auto &c:p.edit_candidates()){
        const QByteArray key(c.path_key().data(),qsizetype(c.path_key().size()));
        valid&=!key.isEmpty()&&key.size()<=4096&&!key.contains('\0')&&!keys.contains(key)&&!c.display_path().empty();keys.insert(key);
    }
    if(!valid){offline(tr("上游预核对响应与当前选择不一致。"));return;}
    QDialog dialog(this);dialog.resize(800,560);dialog.setWindowTitle(tr("当前分支上游 · 实际只读核对"));auto *layout=new QVBoxLayout(&dialog);
    layout->addWidget(plain(tr("本地：%1\nHEAD：%2\n所选远端：%3\n本地跟踪：%4\n尖端：%5")
        .arg(text(p.local_branch()),text(p.local_head_oid()),text(p.remote_name()),p.tracking_ref().empty()?tr("未确认"):text(p.tracking_ref()),p.tracking_oid().empty()?tr("未确认"):text(p.tracking_oid()))));
    QString state;
    switch(p.binding()){
        case ORDINARY_UPSTREAM_BINDING_STATE_READY:state=tr("直接关联及本地跟踪已复核；尚未实际核实远端，不显示已同步。");break;
        case ORDINARY_UPSTREAM_BINDING_STATE_ASSOCIATION_MISSING:state=tr("上游关联缺失或已移除，不显示已同步；请重新核对上游。");break;
        case ORDINARY_UPSTREAM_BINDING_STATE_ASSOCIATION_MISMATCH:state=tr("实际分支配置与选中的上游不一致，不显示已同步。");break;
        case ORDINARY_UPSTREAM_BINDING_STATE_TRACKING_UNAVAILABLE:state=tr("跟踪尖端缺失或无法安全验证，不显示已同步。");break;
        default:state=tr("所选外部或未登记目标没有受控实时读取能力；远端状态未知，不显示已同步。");break;
    }
    auto *status=plain(state);status->setObjectName("ordinaryUpstreamPlanStatus");layout->addWidget(status);
    auto *consent=new QCheckBox(tr("明确同意实际读取登记的本地接收器；不联网、不抓取、不写入"));consent->setObjectName("ordinaryUpstreamConsent");consent->setEnabled(ready);layout->addWidget(consent);
    auto *files=new QTableWidget(p.edit_candidates_size(),1);files->setObjectName("ordinaryUpstreamEditCandidates");files->setHorizontalHeaderLabels({tr("可选本地跟踪文件（仅原始字节核对，最多 4 项）")});
    files->setSelectionMode(QAbstractItemView::MultiSelection);files->setSelectionBehavior(QAbstractItemView::SelectRows);files->setEditTriggers(QAbstractItemView::NoEditTriggers);files->horizontalHeader()->setStretchLastSection(true);
    for(int i=0;i<p.edit_candidates_size();++i)files->setItem(i,0,new QTableWidgetItem(text(p.edit_candidates(i).display_path())));
    files->setVisible(ready&&p.edits_available()&&p.edit_candidates_size()>0);layout->addWidget(files,1);
    auto *editConsent=new QCheckBox(tr("另行同意读取上述已选文件的原始字节比较（不显示内容）"));editConsent->setObjectName("ordinaryUpstreamEditConsent");editConsent->setEnabled(false);editConsent->setVisible(ready&&p.edits_available()&&p.edit_candidates_size()>0);layout->addWidget(editConsent);
    layout->addWidget(plain(p.edits_available()?tr("仅列出有限的已跟踪候选；未选文件、未跟踪文件及完整工作区状态均未知。%1").arg(p.edit_candidates_truncated()?tr("部分候选未列出。"):QString()):tr("本地编辑核对当前不可用，不推断工作区干净。")));
    auto *run=new QPushButton(tr("实际核对上游状态"));run->setObjectName("ordinaryUpstreamRead");run->setEnabled(false);layout->addWidget(run);
    auto *back=new QPushButton(tr("返回所选远端复核"));auto *close=new QPushButton(tr("关闭"));layout->addWidget(back);layout->addWidget(close);
    bool reread=false;connect(back,&QPushButton::clicked,&dialog,[&]{reread=true;dialog.accept();});connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    auto refresh=[&]{const auto count=files->selectionModel()->selectedRows().size();editConsent->setEnabled(ready&&count>0&&count<=4);if(count==0||count>4)editConsent->setChecked(false);
        run->setEnabled(ready&&consent->isChecked()&&count<=4&&(count==0||editConsent->isChecked()));};
    connect(files,&QTableWidget::itemSelectionChanged,&dialog,refresh);connect(consent,&QCheckBox::toggled,&dialog,refresh);connect(editConsent,&QCheckBox::toggled,&dialog,refresh);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    const auto gen=generation_;if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=p.tree_id()||pages_->currentWidget()!=historyPage_){if(ready&&!active_&&gen==generation_)retireScopedReadReceipt(requestId);return;}
    if(reread){gitdock::v1::Request r;auto *next=r.mutable_remote_review();next->set_tree_id(p.tree_id());next->set_remote_name(p.remote_name());queue({Kind::RemoteReview,std::move(r)});return;}
    const auto selection=files->selectionModel()->selectedRows();if(!ready||!consent->isChecked()||selection.size()>4||(!selection.empty()&&!editConsent->isChecked())){if(ready)retireScopedReadReceipt(requestId);return;}
    gitdock::v1::Request r;auto *next=r.mutable_ordinary_upstream_read();next->set_tree_id(p.tree_id());next->set_remote_name(p.remote_name());next->set_receipt_id(p.receipt_id());next->set_explicitly_read_local_remote(true);
    for(const auto &row:selection)next->add_edit_path_keys(p.edit_candidates(row.row()).path_key());next->set_explicitly_read_selected_edits(!selection.empty());queue({Kind::OrdinaryUpstreamRead,std::move(r)});
}

void MainWindow::showOrdinaryUpstreamObservation(const gitdock::v1::OrdinaryUpstreamObservation &v,const gitdock::v1::OrdinaryUpstreamRead &q){
    using namespace gitdock::v1;
    const auto len=repo_.object_format()=="sha256"?64u:40u;
    auto oid=[&](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    const auto state=v.state();const bool graph=v.local_graph_verified(),remote=v.native_remote_verified(),sameRemote=remote&&v.actual_remote_oid()==v.tracking_oid();
    const bool synced=state==ORDINARY_UPSTREAM_RESULT_STATE_SYNCED,unsynced=state==ORDINARY_UPSTREAM_RESULT_STATE_UNSYNCED,changed=state==ORDINARY_UPSTREAM_RESULT_STATE_TARGET_CHANGED,absent=state==ORDINARY_UPSTREAM_RESULT_STATE_TARGET_ABSENT,unknown=state==ORDINARY_UPSTREAM_RESULT_STATE_UNKNOWN;
    bool valid=v.remote_name()==q.remote_name()&&v.receipt_id()==q.receipt_id()&&v.receipt_id().size()==32&&v.local_branch()==repo_.head_ref()&&v.local_head_oid()==repo_.head_oid()&&oid(v.local_head_oid())&&
        v.tracking_ref()=="refs/remotes/"+v.remote_name()+"/main"&&oid(v.tracking_oid())&&(v.actual_remote_oid().empty()||oid(v.actual_remote_oid()))&&
        v.queried_unix_ms()>0&&v.source_config_head_tracking_verified()&&v.native_upstream_binding_verified()&&!v.network_used()&&!v.source_write_performed()&&v.receipt_consumed()&&
        (graph?v.ahead()<=100000&&v.behind()<=100000:v.ahead()==0&&v.behind()==0)&&
        (synced?sameRemote&&graph&&v.local_head_oid()==v.tracking_oid()&&v.ahead()==0&&v.behind()==0:true)&&
        (unsynced?sameRemote&&graph&&(v.ahead()!=0||v.behind()!=0):true)&&
        (changed?remote&&!v.actual_remote_oid().empty()&&!sameRemote:true)&&(absent?remote&&v.actual_remote_oid().empty():true)&&
        (unknown?(!remote&&v.actual_remote_oid().empty())||(sameRemote&&!graph):true)&&
        (synced||unsynced||changed||absent||unknown)&&v.selected_edits_size()==q.edit_path_keys_size()&&v.selected_edits_size()<=4&&
        (v.staged_count_known()||v.staged_count()==0)&&(!graph||((v.local_head_oid()==v.tracking_oid())==(v.ahead()==0&&v.behind()==0)));
    for(int i=0;valid&&i<v.selected_edits_size();++i){const auto &e=v.selected_edits(i);valid=e.path_key()==q.edit_path_keys(i)&&!e.display_path().empty()&&e.raw_evidence()>=ORDINARY_RAW_EVIDENCE_EQUAL&&e.raw_evidence()<=ORDINARY_RAW_EVIDENCE_UNAVAILABLE;}
    if(!valid){offline(tr("实际上游状态与当前选择不一致，不显示已同步。"));return;}
    QDialog dialog(this);dialog.resize(850,550);dialog.setWindowTitle(tr("当前上游状态 · GD228 实际核验"));auto *layout=new QVBoxLayout(&dialog);
    const QString decision=synced?tr("提交关系已同步（实际本地接收器尖端一致）"):unsynced?tr("实际接收器与跟踪一致，但本地提交尚不同步"):changed?tr("实际远端已变化；旧跟踪不代表当前远端"):absent?tr("实际接收器固定引用已不存在"):tr("未取得完整可信证据；远端同步状态未知");
    auto *status=plain(decision);status->setObjectName("ordinaryUpstreamStatus");layout->addWidget(status);
    layout->addWidget(plain(tr("本地：%1 → %2\n本地跟踪：%3 → %4\n实际远端：%5\n%6 UTC：%7")
        .arg(text(v.local_branch()),text(v.local_head_oid()),text(v.tracking_ref()),text(v.tracking_oid()),v.actual_remote_oid().empty()?absent?tr("明确不存在"):tr("未核实"):text(v.actual_remote_oid()),remote?tr("实际核实时间"):tr("本次尝试时间"),QDateTime::fromMSecsSinceEpoch(v.queried_unix_ms(),QTimeZone::utc()).toString("yyyy-MM-dd HH:mm:ss"))));
    layout->addWidget(plain(graph?tr("相对已核验本地跟踪：领先 %1 / 落后 %2。%3").arg(v.ahead()).arg(v.behind()).arg(sameRemote?tr("实际远端与此跟踪一致。"):tr("不能视作当前实际远端的差异数。")):tr("本地祖先关系未完整核验。")));
    layout->addWidget(plain(v.staged_count_known()?tr("独立私有索引观察：已暂存差异 %1 项。").arg(v.staged_count()):tr("暂存差异未知。")));
    auto *rows=new QTableWidget(v.selected_edits_size(),2);rows->setObjectName("ordinaryUpstreamEditEvidence");rows->setHorizontalHeaderLabels({tr("所选本地文件"),tr("原始字节与索引比较")});rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);
    for(int i=0;i<v.selected_edits_size();++i){const auto &e=v.selected_edits(i);rows->setItem(i,0,new QTableWidgetItem(text(e.display_path())));rows->setItem(i,1,new QTableWidgetItem(e.raw_evidence()==ORDINARY_RAW_EVIDENCE_DIFFERENT?tr("原始字节有本地编辑"):e.raw_evidence()==ORDINARY_RAW_EVIDENCE_EQUAL?tr("原始字节一致"):tr("未能核实")));}
    layout->addWidget(rows,1);layout->addWidget(plain(tr("仅选中文件的原始比较，不代表完整 Git 状态或工作区干净。未修改源配置、分支、索引或工作区；未联网。")));
    auto *work=new QPushButton(tr("查看工作区"));auto *again=new QPushButton(tr("重新读取上游"));auto *remoteReview=new QPushButton(tr("查看所选远端引用"));auto *close=new QPushButton(tr("关闭"));layout->addWidget(work);layout->addWidget(again);layout->addWidget(remoteReview);layout->addWidget(close);
    int action=0;connect(work,&QPushButton::clicked,&dialog,[&]{action=1;dialog.accept();});connect(again,&QPushButton::clicked,&dialog,[&]{action=2;dialog.accept();});connect(remoteReview,&QPushButton::clicked,&dialog,[&]{action=3;dialog.accept();});connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    const auto gen=generation_;if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=v.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(action==1){workspaceNav_->click();return;}
    gitdock::v1::Request r;if(action==2){auto *next=r.mutable_ordinary_upstream_prepare();next->set_tree_id(v.tree_id());next->set_remote_name(v.remote_name());queue({Kind::OrdinaryUpstreamPrepare,std::move(r)});}
    if(action==3){auto *next=r.mutable_remote_review();next->set_tree_id(v.tree_id());next->set_remote_name(v.remote_name());queue({Kind::RemoteReview,std::move(r)});}
}


void MainWindow::showOrdinaryAssociationPlan(const gitdock::v1::OrdinaryAssociationPlan &p,const gitdock::v1::OrdinaryAssociationPrepare &q,quint64 requestId){
    const auto len=repo_.object_format()=="sha256"?64u:40u;auto oid=[&](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    const bool ready=p.association_absent()&&p.profile_verified()&&p.receipt_id().size()==32&&oid(p.tracking_oid());
    if(p.tree_id()!=q.tree_id()||p.remote_name()!=q.remote_name()||p.local_branch()!="refs/heads/main"||p.local_oid()!=repo_.head_oid()||!oid(p.local_oid())||p.tracking_ref()!="refs/remotes/"+p.remote_name()+"/main"||(!ready&&!p.receipt_id().empty())){offline(tr("补设上游预核验响应与当前选择不一致。"));return;}
    QDialog d(this);d.setWindowTitle(tr("核实远程与跟踪 · 上游补设预核验"));d.resize(760,430);auto *layout=new QVBoxLayout(&d);
    layout->addWidget(plain(tr("本地分支：%1\n完整 HEAD：%2\n所选远端：%3\n本地跟踪：%4\n尖端：%5").arg(text(p.local_branch()),text(p.local_oid()),text(p.remote_name()),text(p.tracking_ref()),p.tracking_oid().empty()?tr("未确认"):text(p.tracking_oid()))));
    layout->addWidget(plain(ready?tr("仅本仓库直接配置，两项上游配置均不存在。尚未实际核实远端；不保存。"):tr("已有上游配置或范围未通过核验，不覆盖既有配置。")));
    auto *consent=new QCheckBox(tr("明确同意实际读取已登记的本地接收器；不联网、不抓取、不写入"));consent->setObjectName("ordinaryAssociationConsent");consent->setEnabled(ready);layout->addWidget(consent);
    auto *readButton=new QPushButton(tr("核实三方完整标识"));readButton->setObjectName("ordinaryAssociationRead");readButton->setEnabled(false);layout->addWidget(readButton);
    auto *save=new QPushButton(tr("仅设置上游（当前安装尚未开放配置原子写入）"));save->setObjectName("ordinaryAssociationSaveBlocked");save->setEnabled(false);layout->addWidget(save);auto *cancel=new QPushButton(tr("暂不设置"));layout->addWidget(cancel);
    connect(consent,&QCheckBox::toggled,&d,[&](bool on){readButton->setEnabled(ready&&on);});connect(readButton,&QPushButton::clicked,&d,&QDialog::accept);connect(cancel,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()!=QDialog::Accepted||!ready||!consent->isChecked()||!hasRepo_||active_||gen!=generation_||repo_.tree_id()!=p.tree_id()||pages_->currentWidget()!=historyPage_){if(ready&&!active_&&gen==generation_)retireScopedReadReceipt(requestId);return;}
    gitdock::v1::Request r;auto *next=r.mutable_ordinary_association_read();next->set_tree_id(p.tree_id());next->set_remote_name(p.remote_name());next->set_receipt_id(p.receipt_id());next->set_explicitly_read_local_remote(true);queue({Kind::OrdinaryAssociationRead,std::move(r)});
}
void MainWindow::showOrdinaryAssociationObservation(const gitdock::v1::OrdinaryAssociationObservation &v,const gitdock::v1::OrdinaryAssociationRead &q){
    using namespace gitdock::v1;const auto len=repo_.object_format()=="sha256"?64u:40u;auto oid=[&](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    const auto state=v.state();const bool match=state==ORDINARY_ASSOCIATION_RESULT_STATE_MATCH,diverged=state==ORDINARY_ASSOCIATION_RESULT_STATE_DIVERGED,absent=state==ORDINARY_ASSOCIATION_RESULT_STATE_REMOTE_ABSENT,unknown=state==ORDINARY_ASSOCIATION_RESULT_STATE_REMOTE_UNKNOWN;
    const bool remote=v.native_remote_verified();const bool equal=v.local_oid()==v.tracking_oid()&&v.local_oid()==v.actual_remote_oid();
    if(v.tree_id()!=q.tree_id()||v.remote_name()!=q.remote_name()||v.receipt_id()!=q.receipt_id()||v.receipt_id().size()!=32||v.local_branch()!="refs/heads/main"||v.local_oid()!=repo_.head_oid()||!oid(v.local_oid())||!oid(v.tracking_oid())||v.tracking_ref()!="refs/remotes/"+v.remote_name()+"/main"||!v.receipt_consumed()||!v.exact_old_config_unchanged()||v.setting_available()||v.source_write_performed()||v.network_used()||v.native_candidate_verified()!=match||!(match||diverged||absent||unknown)|| (match&&(!remote||!equal))||(diverged&&(!remote||equal||!oid(v.actual_remote_oid())))||(absent&&(!remote||!v.actual_remote_oid().empty()))||(unknown&&(remote||!v.actual_remote_oid().empty()))){offline(tr("补设上游观察响应与实际选择不一致。"));return;}
    QDialog d(this);d.setWindowTitle(tr("核实远程与跟踪 · 实际只读结果"));d.resize(760,430);auto *layout=new QVBoxLayout(&d);
    layout->addWidget(plain(tr("本地提交：%1\n本地跟踪：%2\n实际远程：%3").arg(text(v.local_oid()),text(v.tracking_oid()),v.actual_remote_oid().empty()?tr("未确认"):text(v.actual_remote_oid()))));
    auto *status=plain(match?tr("三方一致。私有原生候选配置核实通过，但没有写入本机配置。"):diverged?tr("三方不一致，必须先重新核对差异，不设置上游。"):absent?tr("实际远程引用不存在，不设置上游。"):tr("实际远程状态未知，不设置上游。"));status->setObjectName("ordinaryAssociationStatus");layout->addWidget(status);
    auto *save=new QPushButton(tr("仅设置上游（未开放原子写入）"));save->setObjectName("ordinaryAssociationSaveBlocked");save->setEnabled(false);layout->addWidget(save);layout->addWidget(plain(tr("本机旧配置保持原样；没有生产配置备份、写入回读或推送结果。此次核验已使用，后续须重新核验。")));
    auto *back=new QPushButton(tr("返回重新核验"));auto *close=new QPushButton(tr("暂不设置"));layout->addWidget(back);layout->addWidget(close);connect(back,&QPushButton::clicked,&d,&QDialog::accept);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()==QDialog::Accepted&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==v.tree_id()&&pages_->currentWidget()==historyPage_){gitdock::v1::Request r;auto *next=r.mutable_ordinary_association_prepare();next->set_tree_id(v.tree_id());next->set_remote_name(v.remote_name());queue({Kind::OrdinaryAssociationPrepare,std::move(r)});}
}


void MainWindow::showOrdinaryLocalPublishPlan(const gitdock::v1::OrdinaryLocalPublishPlan &p,const gitdock::v1::OrdinaryLocalPublishPrepare &q,quint64 requestId){
    const auto len=repo_.object_format()=="sha256"?64u:40u;auto oid=[&](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    if(p.tree_id()!=q.tree_id()||p.remote_name()!=q.remote_name()||p.workspace_id().size()!=16||p.workspace_id().find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")!=std::string::npos||p.plan_id().size()!=32||p.receipt_digest().size()!=32||p.challenge().size()!=32||p.candidate_oid()!=repo_.head_oid()||!oid(p.candidate_oid())||p.target_ref()!="refs/heads/main"||!p.receiver_absence_verified()||!p.receiver_objects_already_verified()||!p.source_index_verified()||!p.durable_absence_backed_up()){offline(tr("受控本地发布计划与所选源不符。"));return;}
    QDialog d(this);d.setWindowTitle(tr("受控本地引用 · 单次建立确认"));d.resize(760,430);auto *l=new QVBoxLayout(&d);
    const auto hex=QString::fromLatin1(QByteArray::fromStdString(p.plan_id()).toHex());auto *details=plain(tr("登记 vault：%1\n计划：%2\n远端：%3\n固定不存在引用：%4\n本机 HEAD：%5").arg(text(p.workspace_id()),hex,text(p.remote_name()),text(p.target_ref()),text(p.candidate_oid())));details->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(details);
    l->addWidget(plain(tr("独立核实本机固定提交、实际索引、接收器完整候选对象已存在及精确缺失备份。仅为已登记本地接收器建立一次引用；不导入对象、不写源仓库、不联网，不执行普通推送。")));
    auto *copy=new QPushButton(tr("复制 vault 与计划标识（丢失回执时核验）"));l->addWidget(copy);connect(copy,&QPushButton::clicked,&d,[&]{QApplication::clipboard()->setText(text(p.workspace_id())+"\n"+hex);});
    auto *consent=new QCheckBox(tr("明确确认仅建立这个不存在的固定引用"));consent->setObjectName("ordinaryLocalPublishConsent");l->addWidget(consent);auto *go=new QPushButton(tr("确认单次建立"));go->setObjectName("ordinaryLocalPublishConfirm");go->setEnabled(false);l->addWidget(go);connect(consent,&QCheckBox::toggled,go,&QPushButton::setEnabled);connect(go,&QPushButton::clicked,&d,&QDialog::accept);auto *cancel=new QPushButton(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()!=QDialog::Accepted||!consent->isChecked()||!hasRepo_||active_||gen!=generation_||repo_.tree_id()!=p.tree_id()||pages_->currentWidget()!=historyPage_){if(!active_&&gen==generation_)retireScopedReadReceipt(requestId);return;}
    gitdock::v1::Request r;auto *n=r.mutable_ordinary_local_publish_confirm();n->set_tree_id(p.tree_id());n->set_remote_name(p.remote_name());n->set_workspace_id(p.workspace_id());n->set_plan_id(p.plan_id());n->set_receipt_digest(p.receipt_digest());n->set_challenge(p.challenge());n->set_explicitly_confirmed(true);queue({Kind::OrdinaryLocalPublishConfirm,std::move(r)});
}
void MainWindow::showOrdinaryLocalPublishObservation(const gitdock::v1::OrdinaryLocalPublishObservation &v,const gitdock::v1::Request &q){
    using namespace gitdock::v1;const auto len=repo_.object_format()=="sha256"?64u:40u;auto oid=[&](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    const auto remote=q.has_ordinary_local_publish_confirm()?q.ordinary_local_publish_confirm().remote_name():q.ordinary_local_publish_recheck().remote_name();const auto workspace=q.has_ordinary_local_publish_confirm()?q.ordinary_local_publish_confirm().workspace_id():q.ordinary_local_publish_recheck().workspace_id();const auto plan=q.has_ordinary_local_publish_confirm()?q.ordinary_local_publish_confirm().plan_id():q.ordinary_local_publish_recheck().plan_id();
    const auto state=v.state();const bool match=state==ORDINARY_LOCAL_PUBLISH_RESULT_MATCH,changed=state==ORDINARY_LOCAL_PUBLISH_RESULT_CHANGED,absent=state==ORDINARY_LOCAL_PUBLISH_RESULT_ABSENT,unknown=state==ORDINARY_LOCAL_PUBLISH_RESULT_UNKNOWN;
    if(v.remote_name()!=remote||v.workspace_id()!=workspace||v.plan_id()!=plan||v.plan_id().size()!=32||v.target_ref()!="refs/heads/main"||!oid(v.candidate_oid())||v.task_id()<=0||v.sequence()<=0||v.completed()==v.unknown()||v.source_write_performed()||v.network_used()||v.object_import_performed()||v.replay_performed()||!(match||changed||absent||unknown)||(match&&(!v.native_receiver_verified()||v.actual_remote_oid()!=v.candidate_oid()))||(changed&&(!v.native_receiver_verified()||!oid(v.actual_remote_oid())||v.actual_remote_oid()==v.candidate_oid()))||(absent&&(!v.native_receiver_verified()||!v.actual_remote_oid().empty()))||(unknown&&(v.native_receiver_verified()||!v.actual_remote_oid().empty()))||(v.completed()&&(!match||!v.source_verified()))){offline(tr("实际本地引用结果与持久计划不一致。"));return;}
    QDialog d(this);d.setWindowTitle(tr("受控本地引用 · 只读结果核验"));d.resize(760,430);auto *l=new QVBoxLayout(&d);const auto hex=QString::fromLatin1(QByteArray::fromStdString(v.plan_id()).toHex());
    auto *status=plain(tr("任务 %1 序号 %2\n完整候选：%3\n实际目标：%4\n%5\n持久计划：%6").arg(v.task_id()).arg(v.sequence()).arg(text(v.candidate_oid()),v.actual_remote_oid().empty()?tr("无或未核实"):text(v.actual_remote_oid()),v.completed()?tr("目标匹配，原源状态核验通过；不证明是哪一方建立同值引用。"):changed?tr("实际目标已变化，不会覆盖。"):absent?tr("实际目标不存在，禁止重放。"):tr("结果未知，需另行只读核验。"),hex));status->setObjectName("ordinaryLocalPublishStatus");status->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(status);
    auto *copy=new QPushButton(tr("复制 vault 与计划标识"));l->addWidget(copy);connect(copy,&QPushButton::clicked,&d,[&]{QApplication::clipboard()->setText(text(v.workspace_id())+"\n"+hex);});auto *recheck=new QPushButton(tr("重新只读核验"));l->addWidget(recheck);connect(recheck,&QPushButton::clicked,&d,&QDialog::accept);auto *close=new QPushButton(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()==QDialog::Accepted&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==v.tree_id()&&pages_->currentWidget()==historyPage_){gitdock::v1::Request r;auto *n=r.mutable_ordinary_local_publish_recheck();n->set_tree_id(v.tree_id());n->set_workspace_id(v.workspace_id());n->set_remote_name(v.remote_name());n->set_plan_id(v.plan_id());queue({Kind::OrdinaryLocalPublishRecheck,std::move(r)});}
}
void MainWindow::openOrdinaryLocalPublishRecheck(const std::string &remote){
    const auto gen=generation_;QDialog d(this);d.setWindowTitle(tr("受控本地引用 · 丢失结果核验"));auto *l=new QVBoxLayout(&d);
    auto *vault=new QLineEdit;vault->setMaxLength(16);vault->setPlaceholderText(tr("此前登记的 vault ID"));l->addWidget(vault);auto *plan=new QLineEdit;plan->setMaxLength(64);plan->setPlaceholderText(tr("此前持久计划完整标识"));l->addWidget(plan);
    auto *go=new QPushButton(tr("仅只读核验"));go->setEnabled(false);l->addWidget(go);auto refresh=[&]{const auto id=vault->text().toStdString(),p=plan->text().toStdString();go->setEnabled(id.size()==16&&id.find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")==std::string::npos&&p.size()==64&&p.find_first_not_of("0123456789abcdef")==std::string::npos);};connect(vault,&QLineEdit::textChanged,&d,refresh);connect(plan,&QLineEdit::textChanged,&d,refresh);connect(go,&QPushButton::clicked,&d,&QDialog::accept);auto *cancel=new QPushButton(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!go->isEnabled()||!hasRepo_||active_||gen!=generation_||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *n=r.mutable_ordinary_local_publish_recheck();n->set_tree_id(repo_.tree_id());n->set_remote_name(remote);n->set_workspace_id(vault->text().toStdString());n->set_plan_id(QByteArray::fromHex(plan->text().toLatin1()).toStdString());queue({Kind::OrdinaryLocalPublishRecheck,std::move(r)});
}


void MainWindow::showOrdinaryReceiverImportPlan(const gitdock::v1::OrdinaryReceiverImportPlan &p,const gitdock::v1::OrdinaryReceiverImportPrepare &q,quint64 requestId){
    const auto len=repo_.object_format()=="sha256"?64u:40u;auto oid=[&](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    const auto &name=p.pack_filename();const auto packId=name.size()==5+len+5&&name.rfind("pack-",0)==0&&name.substr(name.size()-5)==".pack"?name.substr(5,len):std::string();
    if(p.tree_id()!=q.tree_id()||p.remote_name()!=q.remote_name()||p.workspace_id().size()!=16||p.workspace_id().find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")!=std::string::npos||p.plan_id().size()!=32||p.receipt_digest().size()!=32||p.challenge().size()!=32||p.candidate_oid()!=repo_.head_oid()||!oid(p.candidate_oid())||!oid(packId)||p.index_filename()!="pack-"+packId+".idx"||p.pack_bytes()==0||p.index_bytes()==0||p.pack_bytes()>4*1024*1024||p.index_bytes()>4*1024*1024||!p.actual_candidate_missing()||!p.durable_material_and_absence_verified()||!p.receiver_main_absent()||!p.source_index_verified()){offline(tr("接收器对象材料计划与所选源不符。"));return;}
    QDialog d(this);d.setWindowTitle(tr("接收器对象导入 · 单次明确确认"));d.resize(760,440);auto *l=new QVBoxLayout(&d);const auto hex=QString::fromLatin1(QByteArray::fromStdString(p.plan_id()).toHex());auto *info=plain(tr("登记 vault：%1\n计划：%2\n候选：%3\n全量 pack：%4（%5 字节）\n独立 idx：%6（%7 字节）").arg(text(p.workspace_id()),hex,text(p.candidate_oid()),text(p.pack_filename())).arg(qulonglong(p.pack_bytes())).arg(text(p.index_filename())).arg(qulonglong(p.index_bytes())));info->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(info);
    l->addWidget(plain(tr("实际接收器对象缺失、main 不存在，材料及缺失备份已独立核实。仅新建两个不可变文件；任一部分产生后发生中断，保留未知证据、禁止重放及自动清理。此次不建立任何引用，后续必须重新选择并单独授权。")));
    auto *copy=new QPushButton(tr("复制 vault 与计划标识"));l->addWidget(copy);connect(copy,&QPushButton::clicked,&d,[&]{QApplication::clipboard()->setText(text(p.workspace_id())+"\n"+hex);});auto *consent=new QCheckBox(tr("明确确认只导入上述两个不存在的对象文件"));consent->setObjectName("ordinaryReceiverImportConsent");l->addWidget(consent);auto *go=new QPushButton(tr("确认对象导入"));go->setObjectName("ordinaryReceiverImportConfirm");go->setEnabled(false);l->addWidget(go);connect(consent,&QCheckBox::toggled,go,&QPushButton::setEnabled);connect(go,&QPushButton::clicked,&d,&QDialog::accept);auto *cancel=new QPushButton(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()!=QDialog::Accepted||!consent->isChecked()||!hasRepo_||active_||gen!=generation_||repo_.tree_id()!=p.tree_id()||pages_->currentWidget()!=historyPage_){if(!active_&&gen==generation_)retireScopedReadReceipt(requestId);return;}
    gitdock::v1::Request r;auto *n=r.mutable_ordinary_receiver_import_confirm();n->set_tree_id(p.tree_id());n->set_remote_name(p.remote_name());n->set_workspace_id(p.workspace_id());n->set_plan_id(p.plan_id());n->set_receipt_digest(p.receipt_digest());n->set_challenge(p.challenge());n->set_explicitly_confirmed(true);queue({Kind::OrdinaryReceiverImportConfirm,std::move(r)});
}
void MainWindow::showOrdinaryReceiverImportObservation(const gitdock::v1::OrdinaryReceiverImportObservation &v,const gitdock::v1::Request &q){
    const auto len=repo_.object_format()=="sha256"?64u:40u;auto oid=[&](const std::string &s){return s.size()==len&&s.find_first_not_of("0123456789abcdef")==std::string::npos&&s.find_first_not_of('0')!=std::string::npos;};
    const auto remote=q.has_ordinary_receiver_import_confirm()?q.ordinary_receiver_import_confirm().remote_name():q.ordinary_receiver_import_recheck().remote_name();const auto workspace=q.has_ordinary_receiver_import_confirm()?q.ordinary_receiver_import_confirm().workspace_id():q.ordinary_receiver_import_recheck().workspace_id();const auto plan=q.has_ordinary_receiver_import_confirm()?q.ordinary_receiver_import_confirm().plan_id():q.ordinary_receiver_import_recheck().plan_id();
    const auto &name=v.pack_filename();const auto packId=name.size()==5+len+5&&name.rfind("pack-",0)==0&&name.substr(name.size()-5)==".pack"?name.substr(5,len):std::string();
    if(v.remote_name()!=remote||v.workspace_id()!=workspace||v.plan_id()!=plan||v.plan_id().size()!=32||!oid(v.candidate_oid())||!oid(packId)||v.index_filename()!="pack-"+packId+".idx"||v.task_id()<=0||v.sequence()<=0||v.completed()==v.unknown()||v.source_write_performed()||v.network_used()||v.reference_written()||v.replay_performed()||(v.receiver_closure_verified()&&(!v.pack_present_verified()||!v.index_present_verified()||v.foreign_material_observed()||!v.receiver_remaining_catalog_verified()||!v.receiver_main_absent()))||(v.completed()&&(!v.receiver_closure_verified()||!v.source_verified()))){offline(tr("接收器对象导入结果与持久计划不一致。"));return;}
    QDialog d(this);d.setWindowTitle(tr("接收器对象导入 · 只读结果"));d.resize(760,420);auto *l=new QVBoxLayout(&d);const auto hex=QString::fromLatin1(QByteArray::fromStdString(v.plan_id()).toHex());auto *info=plain(tr("任务 %1 序号 %2\npack：%3 %4\nidx：%5 %6\n%7\n持久计划：%8").arg(v.task_id()).arg(v.sequence()).arg(text(v.pack_filename()),v.pack_present_verified()?tr("实际字节核实"):tr("未核实"),text(v.index_filename()),v.index_present_verified()?tr("实际字节核实"):tr("未核实"),v.completed()?tr("完整闭包已独立验证，main 仍不存在。"):tr("结果未知，保留当前材料；不会重放、清理或建立引用。"),hex));info->setObjectName("ordinaryReceiverImportStatus");info->setTextInteractionFlags(Qt::TextSelectableByMouse);l->addWidget(info);
    l->addWidget(plain(tr("仅对象导入。建立引用须返回所选远端、独立重新预核验并明确确认。")));
    auto *copy=new QPushButton(tr("复制 vault 与计划标识"));l->addWidget(copy);connect(copy,&QPushButton::clicked,&d,[&]{QApplication::clipboard()->setText(text(v.workspace_id())+"\n"+hex);});auto *recheck=new QPushButton(tr("重新只读核验"));l->addWidget(recheck);connect(recheck,&QPushButton::clicked,&d,&QDialog::accept);auto *close=new QPushButton(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    const auto gen=generation_;if(d.exec()==QDialog::Accepted&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==v.tree_id()&&pages_->currentWidget()==historyPage_){gitdock::v1::Request r;auto *n=r.mutable_ordinary_receiver_import_recheck();n->set_tree_id(v.tree_id());n->set_workspace_id(v.workspace_id());n->set_remote_name(v.remote_name());n->set_plan_id(v.plan_id());queue({Kind::OrdinaryReceiverImportRecheck,std::move(r)});}
}
void MainWindow::openOrdinaryReceiverImportRecheck(const std::string &remote){
    const auto gen=generation_;QDialog d(this);d.setWindowTitle(tr("接收器对象 · 丢失结果核验"));auto *l=new QVBoxLayout(&d);auto *vault=new QLineEdit;vault->setMaxLength(16);vault->setPlaceholderText(tr("此前登记的 vault ID"));l->addWidget(vault);auto *plan=new QLineEdit;plan->setMaxLength(64);plan->setPlaceholderText(tr("此前持久对象导入计划标识"));l->addWidget(plan);
    auto *go=new QPushButton(tr("仅只读核验"));go->setEnabled(false);l->addWidget(go);auto refresh=[&]{const auto id=vault->text().toStdString(),p=plan->text().toStdString();go->setEnabled(id.size()==16&&id.find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")==std::string::npos&&p.size()==64&&p.find_first_not_of("0123456789abcdef")==std::string::npos);};connect(vault,&QLineEdit::textChanged,&d,refresh);connect(plan,&QLineEdit::textChanged,&d,refresh);connect(go,&QPushButton::clicked,&d,&QDialog::accept);auto *cancel=new QPushButton(tr("取消"));l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!go->isEnabled()||!hasRepo_||active_||gen!=generation_||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *n=r.mutable_ordinary_receiver_import_recheck();n->set_tree_id(repo_.tree_id());n->set_remote_name(remote);n->set_workspace_id(vault->text().toStdString());n->set_plan_id(QByteArray::fromHex(plan->text().toLatin1()).toStdString());queue({Kind::OrdinaryReceiverImportRecheck,std::move(r)});
}
