#include "MainWindow.h"
#include <QDialog>
#include <QComboBox>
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
    push->addWidget(plain(p.graph_known()&&p.behind()?tr("观测到本地上游存在本地没有的提交，目标若仍是该尖端，普通推送可能非快进被拒绝。"):tr("服务器尖端、保护规则、租约和认证状态未知；没有观察到实际服务器拒绝结果。")));
    push->addWidget(plain(tr("不会自动强推、使用租约、重放旧请求或把局部快照称为实际发布成功。独立推送 URL 与抓取 URL 可能不同。")));push->addStretch();
    auto *actions=new QHBoxLayout;v->addLayout(actions);auto *edit=new QPushButton(tr("编辑选中远端（草稿）"));actions->addWidget(edit);auto *again=new QPushButton(tr("重新核对本地快照"));actions->addWidget(again);auto *close=new QPushButton(tr("关闭"));actions->addWidget(close);
    bool retry=false,editing=false;connect(edit,&QPushButton::clicked,&dialog,[&]{editing=true;dialog.accept();});connect(again,&QPushButton::clicked,&dialog,[&]{retry=true;dialog.accept();});connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    tabs->setCurrentIndex(qBound(0,remoteReviewTab_,tabs->count()-1));
    dialog.resize(1050,620);dialog.exec();
    remoteReviewTab_=tabs->currentIndex();
    if(editing&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_)openRemoteEndpointDraft(p.remote_name(),p.tree_id());
    if(retry&&hasRepo_&&!active_&&gen==generation_&&repo_.tree_id()==p.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request r;auto *next=r.mutable_remote_review();next->set_tree_id(p.tree_id());next->set_remote_name(p.remote_name());next->set_previously_observed_oid(p.observed_upstream_oid());queue({Kind::RemoteReview,std::move(r)});
    }
}

void MainWindow::openRemoteEndpointDraft(const std::string &name,const std::string &tree){
    if(!hasRepo_||active_||repo_.tree_id()!=tree)return;
    const auto gen=generation_;
    QDialog dialog(this);dialog.setWindowTitle(tr("远端地址编辑草稿"));auto *v=new QVBoxLayout(&dialog);
    v->addWidget(plain(tr("远端：%1 · 当前仓库直接配置。当前地址不会显示；编辑方案只预览，不连接或保存。").arg(text(name))));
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
    if(candidate->isEnabled())q->set_candidate(candidate->text().toStdString());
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
        (replacing?transports.contains(text(p.candidate_transport())):p.candidate_transport().empty());
    if(!valid){offline(tr("远端地址草稿与当前请求不一致，请重新打开仓库。"));return;}
    QDialog dialog(this);dialog.setWindowTitle(tr("远端地址草稿复核"));auto *v=new QVBoxLayout(&dialog);
    v->addWidget(plain(tr("远端：%1 · 当前仓库直接配置。候选地址及当前地址均未显示。").arg(text(p.remote_name()))));
    v->addWidget(plain(tr("抓取地址记录：%1 → %2\n独立推送地址记录：%3 → %4\n直接抓取映射 %5 条，推送规则 %6 条。")
        .arg(p.direct_fetch_count()).arg(p.planned_fetch_count()).arg(p.direct_push_count()).arg(p.planned_push_count()).arg(p.direct_fetch_rules()).arg(p.direct_push_rules())));
    if(replacing)v->addWidget(plain(tr("候选类型：%1（仅语法分类，未验证目标身份、路径、认证或可达性）。").arg(text(p.candidate_transport()))));
    if(op==gitdock::v1::REMOTE_ENDPOINT_REMOVE_REMOTE_CONFIG)v->addWidget(plain(tr("拟议移除本地远端配置记录 %1 条；关联分支配置 %2 个，%3 不改变服务器或引用。").arg(p.direct_remote_keys()).arg(p.configured_branch_dependencies()).arg(p.dependencies_incomplete()?tr("依赖存在未确认项。"):tr("仅直接配置。"))));
    v->addWidget(plain(tr("未展开 include %1 条；URL 重写规则：%2。不能推断继承或重写后目标。多值替换需逐项复核；此结果不是保存、连通或写入授权。")
        .arg(p.include_count()).arg(p.rewrite_rules_present()?tr("存在"):tr("直接配置未发现"))));
    auto *close=new QPushButton(tr("关闭（不保存）"));v->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::accept);dialog.resize(690,360);dialog.exec();
}
