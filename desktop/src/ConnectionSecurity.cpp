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
#include <QItemSelectionModel>
#include <QPushButton>
#include <QSpinBox>
#include <QStackedWidget>
#include <QStandardPaths>
#include <QTableWidget>
#include <QTextEdit>
#include <QTimer>
#include <memory>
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
bool MainWindow::componentCacheSourceCurrent(const ComponentCacheReturn &ret) const{
    const auto &source=ret.source;
    return hasRepo_&&handshaken_&&core_.ready()&&!active_&&!pending_&&ret.sourcePage&&
        ret.request&&ret.seconds>0&&ret.seconds<=604800&&(ret.layer=="local_cache_timeout"||(ret.layer=="local_cache_default"&&ret.seconds==900))&&
        !source.tree_id().empty()&&repo_.repo_id()==source.repo_id()&&repo_.tree_id()==source.tree_id()&&
        repo_.root()==source.root()&&repo_.git_dir()==source.git_dir()&&repo_.common_dir()==source.common_dir()&&
        repo_.object_format()==source.object_format()&&repo_.head_oid()==source.head_oid()&&repo_.head_ref()==source.head_ref();
}
void MainWindow::openConnectionSecurityForm(bool credentialsOnly,const std::optional<ComponentCacheReturn> &cacheReturn){
    if(!hasRepo_||active_)return;
    if(cacheReturn&&(credentialsOnly||!componentCacheSourceCurrent(*cacheReturn)||generation_!=cacheReturn->generation||
        id_!=cacheReturn->request||pages_->currentWidget()!=cacheReturn->sourcePage.data())){setStatus(tr("原缓存诊断已失效；请重新观察。"));return;}
    leavePreview();pages_->setCurrentWidget(historyPage_);
    const auto bound=repo_.tree_id();const auto gen=generation_;const auto browserNavigation=browserDiagnosticNavigation_;
    QDialog d(this);d.setWindowTitle(tr("身份与连接 · 安全观察"));d.resize(720,425);
    auto *l=new QVBoxLayout(&d);l->addWidget(text(tr("仅直接本仓库配置。全局、系统和实际生效来源未验证；不读取凭据文件、不运行助手或脚本、不启动浏览器。")));
    auto *mode=new QComboBox;mode->setObjectName("connectionSecurityMode");
    if(cacheReturn){
        d.setObjectName("componentCacheSettingsForm");d.setWindowTitle(tr("GD-196 · 返回实际缓存设置"));
        mode->addItem(tr("GD-165 缓存策略预览"));mode->setEnabled(false);
        auto *scope=text(tr("配置层级：直接仓库配置（原 GD-196 观察）；其他层级和实际生效未知。"));scope->setObjectName("componentCacheScope");l->addWidget(scope);
        auto *timeout=text(tr("配置时长：%1 秒（原 GD-196 观察，须重新核对）。").arg(cacheReturn->seconds));timeout->setObjectName("componentCacheTimeout");l->addWidget(timeout);
        auto *status=text(tr("缓存会话状态：未知。未访问进程、凭据或缓存内容；未清除任何缓存。须明确重新观察直接配置，才能编辑只读草稿。"));status->setObjectName("componentCacheStatus");l->addWidget(status);
    }else{mode->addItem(tr("GD-164 / 166 凭据助手和明文风险"));if(!credentialsOnly)mode->addItems({tr("GD-165 缓存策略预览"),tr("GD-167 标准钩子"),tr("GD-168 浏览器诊断")});}
    l->addWidget(mode);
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
    if(!cacheReturn&&mode->currentIndex()==3&&(pending_||browserNavigation!=browserDiagnosticNavigation_))return;
    if(cacheReturn&&(!componentCacheSourceCurrent(*cacheReturn)||generation_!=cacheReturn->generation||id_!=cacheReturn->request)){setStatus(tr("原缓存诊断已失效；请重新观察。"));return;}
    gitdock::v1::Request req;auto *v=req.mutable_connection_security();v->set_tree_id(bound);v->set_kind(cacheReturn?2:mode->currentIndex()+1);
    if(cacheReturn){v->set_cache_draft_seconds(cacheReturn->seconds);v->set_verify_component_cache_scope(true);}
    else if(mode->currentIndex()==1)v->set_cache_draft_seconds(static_cast<uint32_t>(period->value())*(unit->currentIndex()==0?60u:1u));
    if(mode->currentIndex()==2){v->set_hook_name(hook->currentText().toStdString());v->set_explicitly_read_hook(read->isChecked());}
    if(credentialsOnly&&v->kind()!=1)return;
    Job job{Kind::ConnectionSecurity,std::move(req)};job.componentCredentialSettings=credentialsOnly;job.componentCacheReturn=cacheReturn;
    if(job.request.connection_security().kind()==4)job.browserDiagnosticNavigation=browserNavigation;
    queue(std::move(job));
}
bool MainWindow::browserDiagnosticPresentationCurrent(const Job &job) const{
    return job.kind==Kind::ConnectionSecurity&&job.request.has_connection_security()&&job.request.connection_security().kind()==4&&
        job.browserDiagnosticNavigation&&*job.browserDiagnosticNavigation==browserDiagnosticNavigation_&&
        hasRepo_&&handshaken_&&core_.ready()&&!pending_&&pages_->currentWidget()==historyPage_&&
        job.request.connection_security().tree_id()==repo_.tree_id()&&job.request.generation()==generation_;
}
bool MainWindow::browserDiagnosticCancelAckMayUpdateStatus(const gitdock::v1::Response &r) const{
    // Toolbar cancellation advances generation, but the live browser view
    // may still own the cancel control's status. Match the actual control
    // identity instead of requiring the original query generation.
    return active_&&active_->kind==Kind::ConnectionSecurity&&active_->request.has_connection_security()&&
        active_->request.connection_security().kind()==4&&active_->browserDiagnosticNavigation&&
        *active_->browserDiagnosticNavigation==browserDiagnosticNavigation_&&hasRepo_&&handshaken_&&core_.ready()&&!pending_&&
        pages_->currentWidget()==historyPage_&&active_->request.connection_security().tree_id()==repo_.tree_id()&&
        cancelSent_&&r.has_cancel()&&r.cancel().accepted()&&r.cancel().target_request_id()==active_->request.request_id()&&
        r.request_id()==id_&&r.generation()==generation_&&
        (status_->text()==tr("正在查询…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…"));
}
void MainWindow::showConnectionSecurity(const gitdock::v1::ConnectionSecurity &v,const std::optional<ComponentCacheReturn> &cacheReturn){
    if(v.kind()<1||v.kind()>4||v.write_allowed()||!v.effective_unknown())return;
    if(cacheReturn){
        // The old diagnostic is only an observation of one direct setting.
        // A separate fresh direct read must reproduce that bounded redacted
        // row and layer; never infer a live cache process or other layers.
        int direct=0;bool matches=false;
        for(const auto &h:v.helpers())if(!h.scoped()){++direct;matches=h.kind()=="cache"&&!h.plaintext_risk()&&h.timeout_known()&&h.timeout_seconds()==cacheReturn->seconds;}
        if(!componentCacheSourceCurrent(*cacheReturn)||generation_!=cacheReturn->generation+1||id_!=cacheReturn->request+1||
            pages_->currentWidget()!=historyPage_||v.kind()!=2||v.tree_id()!=cacheReturn->source.tree_id()||
            v.cache_draft_seconds()!=cacheReturn->seconds||!v.has_component_cache_scope()||
            v.component_cache_scope().config_state()!=cacheReturn->layer||!v.component_cache_scope().timeout_known()||
            v.component_cache_scope().timeout_seconds()!=cacheReturn->seconds||v.includes()!=0||direct!=1||!matches){
            setStatus(tr("缓存设置与原 GD-196 直接观察不再一致；未进入草稿，请重新诊断。"));return;
        }
    }
    const auto gen=generation_,request=id_,browserNavigation=browserDiagnosticNavigation_;
    const auto source=repo_;
    const auto currentScope=[&]{return hasRepo_&&!active_&&!pending_&&generation_==gen&&id_==request&&
        repo_.repo_id()==source.repo_id()&&repo_.tree_id()==source.tree_id()&&repo_.tree_id()==v.tree_id()&&
        repo_.root()==source.root()&&repo_.git_dir()==source.git_dir()&&repo_.common_dir()==source.common_dir()&&
        repo_.object_format()==source.object_format()&&repo_.head_oid()==source.head_oid()&&repo_.head_ref()==source.head_ref()&&
        pages_->currentWidget()==historyPage_;};
    const auto browserCurrent=[&]{return currentScope()&&handshaken_&&core_.ready()&&browserNavigation==browserDiagnosticNavigation_;};
    constexpr int browserAuditExit=2;
    QTimer *browserGuard=nullptr;
    QDialog d(this);d.resize(920,560);
    d.setWindowTitle(v.kind()==1?tr("凭据助手（本地直接配置）"):v.kind()==2?tr("凭据缓存策略预览"):v.kind()==3?tr("标准钩子审查（不执行）"):tr("浏览器诊断"));
    auto *l=new QVBoxLayout(&d);l->addWidget(text(tr("作用域：当前仓库直接配置；有效环境未知。include 记录 %1。未授予写入或启动授权。").arg(v.includes())));
    if(cacheReturn){
        d.setObjectName("componentCacheSettingsResult");
        auto *sourceNote=text(tr("已重新核对原 GD-196 直接配置：%1 秒；仅观察直接配置，缓存会话未知。请明确选择所观察的直接 cache 行。").arg(cacheReturn->seconds));sourceNote->setObjectName("componentCacheVerifiedSource");l->addWidget(sourceNote);
    }
    if(v.kind()==1||v.kind()==2){
        auto *table=new QTableWidget(v.helpers_size(),4,&d);table->setObjectName("securityHelpers");table->setHorizontalHeaderLabels({tr("顺序"),tr("类型"),tr("范围"),tr("风险 / 已观察超时")});table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);table->setEditTriggers(QAbstractItemView::NoEditTriggers);
        table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
        bool store=false;int i=0;for(auto &h:v.helpers()){store|=h.plaintext_risk();table->setItem(i,0,new QTableWidgetItem(QString::number(i+1)));table->setItem(i,1,new QTableWidgetItem(cs(h.kind())));table->setItem(i,2,new QTableWidgetItem(h.scoped()?tr("限定范围（已隐藏）"):tr("直接本仓库")));table->setItem(i,3,new QTableWidgetItem(h.plaintext_risk()?tr("明文存储风险"):h.timeout_known()?tr("%1 秒").arg(h.timeout_seconds()):tr("未确认")));++i;}
        l->addWidget(table);l->addWidget(text(v.capability_list_observed()?(v.cache_builtin()?tr("已检测到内建缓存助手；运行状态未验证。"):tr("未检测到内建缓存助手；可选择系统助手，不自动降级。")):tr("缓存助手能力未知。")));
        if(v.kind()==2)l->addWidget(text(tr("只读查询携带的拟定缓存期限：%1 秒（不是当前观察值）。未保存、未清除共享缓存。").arg(v.cache_draft_seconds())));
        auto *risk=new QPushButton(tr("GD-166 明文存储风险"));risk->setObjectName("credentialPlaintextRisk");l->addWidget(risk);
        auto *choice=text(QString());choice->setObjectName("credentialAlternateHelperState");choice->hide();l->addWidget(choice);
        // Only real, redacted, already-observed direct rows are presented, not
        // guesses about available helpers. Selecting a row never enables it.
        const auto selectedRow=[table]{const int row=table->currentRow();return row>=0&&table->selectionModel()->isRowSelected(row,QModelIndex())?row:-1;};
        if(v.kind()==1){
            // GD164-B: only a typed, current, exact direct row may offer a
            // non-plaintext alternative. The inventory is a bounded past
            // observation, not proof of execution, effective config or PATH.
            auto *unavailable=text(QString());unavailable->setObjectName("credentialUnavailableHelper");unavailable->hide();l->addWidget(unavailable);
            auto *compare=new QPushButton(tr("查看其它非明文助手（不切换）"));compare->setObjectName("credentialUnavailableChooseAlternative");compare->setAutoDefault(false);compare->setDefault(false);compare->hide();l->addWidget(compare);
            auto *comparison=text(QString());comparison->setObjectName("credentialUnavailableAlternativeState");comparison->hide();l->addWidget(comparison);
            auto *end=new QPushButton(tr("结束替代查看（保持设置）"));end->setObjectName("credentialUnavailableEndAlternative");end->setAutoDefault(false);end->setDefault(false);end->hide();l->addWidget(end);
            auto origin=std::make_shared<int>(-1);
            const auto eligible=[&](int row,gitdock::v1::CredentialHelperInventoryState state){
                if(row<0||row>=v.helpers_size())return false;const auto &h=v.helpers(row);
                return !h.scoped()&&!h.plaintext_risk()&&h.inventory_state()==state&&
                    (h.kind()=="cache"||h.kind()=="osxkeychain"||h.kind()=="libsecret"||h.kind()=="wincred");
            };
            const auto updateInventory=[&,origin,unavailable,compare,comparison,end,eligible,selectedRow]{
                if(!currentScope()){
                    if(*origin>=0||unavailable->isVisible())d.reject();
                    unavailable->hide();compare->hide();comparison->hide();end->hide();return;
                }
                const int row=selectedRow();const bool active=*origin>=0;
                const int missing=active?*origin:row;
                if(!eligible(missing,gitdock::v1::CREDENTIAL_HELPER_INVENTORY_STATE_NOT_LISTED)){
                    unavailable->hide();compare->hide();comparison->hide();end->hide();return;
                }
                unavailable->setText(tr("第 %1 行（%2）：本次 Git 内建及随附命令清单未发现所配置的助手。其它 PATH、实际生效和运行能力未知；不会改为明文存储。").arg(missing+1).arg(cs(v.helpers(missing).kind())));
                unavailable->show();compare->setVisible(!active);comparison->setVisible(active);end->setVisible(active);
                if(!active)return;
                if(row!=missing&&eligible(row,gitdock::v1::CREDENTIAL_HELPER_INVENTORY_STATE_LISTED)){
                    comparison->setText(tr("查看替代第 %1 行（%2）：本次清单已列出。未启动、未切换、未保存；实际可用性仍待独立核验。").arg(row+1).arg(cs(v.helpers(row).kind())));
                }else{
                    bool other=false;for(int i=0;i<v.helpers_size();++i)other|=i!=missing&&eligible(i,gitdock::v1::CREDENTIAL_HELPER_INVENTORY_STATE_LISTED);
                    comparison->setText(other?tr("请选择另一条已列出的直接非明文助手进行查看。不会自动选择，也不提供明文存储作为替代。"):
                        tr("本次没有已列出的其它直接非明文助手。保持原设置，可另行检查受信系统助手后重新观察；不降级为明文。"));
                }
            };
            connect(table,&QTableWidget::itemSelectionChanged,&d,updateInventory);
            connect(table,&QTableWidget::currentCellChanged,&d,[updateInventory](int,int,int,int){updateInventory();});
            connect(compare,&QPushButton::clicked,&d,[&,origin,eligible,selectedRow,updateInventory]{
                const int row=selectedRow();
                if(!currentScope()||*origin>=0||!eligible(row,gitdock::v1::CREDENTIAL_HELPER_INVENTORY_STATE_NOT_LISTED))return;
                *origin=row;updateInventory();table->setFocus();
            });
            connect(end,&QPushButton::clicked,&d,[&,origin,updateInventory]{
                if(!currentScope()){d.reject();return;}*origin=-1;updateInventory();
            });
            auto *inventoryGuard=new QTimer(&d);inventoryGuard->setInterval(100);
            connect(inventoryGuard,&QTimer::timeout,&d,updateInventory);inventoryGuard->start();updateInventory();
        }
        auto alternateOrigin=std::make_shared<int>(-1);
        auto alternateActive=std::make_shared<bool>(false);
        const auto alternateRow=[&](int row){if(row<0||row>=v.helpers_size())return false;const auto &h=v.helpers(row);
            return !h.scoped()&&!h.plaintext_risk()&&(h.kind()=="cache"||h.kind()=="manager"||h.kind()=="osxkeychain"||h.kind()=="libsecret"||h.kind()=="wincred");};
        const auto updateChoice=[&,choice,selectedRow,alternateOrigin,alternateActive,alternateRow]{
            if(!*alternateActive)return;
            if(!currentScope()){d.reject();return;}
            const int row=selectedRow();
            if(row!=*alternateOrigin&&alternateRow(row))choice->setText(tr("已选择查看第 %1 行其它直接助手：%2。未切换、未保存，运行能力未知。").arg(row+1).arg(cs(v.helpers(row).kind())));
            else choice->setText(tr("返回凭据设置：请选择另一条直接、非明文助手配置行用于查看。没有自动选择、切换或保存；没有合适行时保持当前配置。"));
        };
        connect(table,&QTableWidget::currentCellChanged,&d,[updateChoice](int,int,int,int){updateChoice();});
        connect(table,&QTableWidget::itemSelectionChanged,&d,updateChoice);
        auto *alternateGuard=new QTimer(&d);alternateGuard->setInterval(100);
        connect(alternateGuard,&QTimer::timeout,&d,[&,alternateActive]{if(*alternateActive&&!currentScope())d.reject();});alternateGuard->start();
        connect(risk,&QPushButton::clicked,&d,[&,store,choice,table,selectedRow,alternateOrigin,alternateActive,updateChoice]{
            if(!currentScope())return;
            const int row=selectedRow();
            QMessageBox box(QMessageBox::Warning,tr("明文存储风险"),store?tr("直接配置中发现明文存储助手。未读取凭据文件或验证实际生效状态；请选择其它助手。"):tr("直接配置未观察到明文助手；有效配置未知。保持原选择，不启用明文保存。"),QMessageBox::Close,&d);
            box.setObjectName("credentialPlaintextRiskNotice");box.setTextFormat(Qt::PlainText);
            auto *close=qobject_cast<QPushButton*>(box.button(QMessageBox::Close));box.setDefaultButton(close);box.setEscapeButton(close);
            QPushButton *other=nullptr;
            if(store){other=box.addButton(tr("选择其它助手"),QMessageBox::ActionRole);other->setObjectName("credentialChooseOtherHelper");}
            box.exec();
            if(!currentScope()){d.reject();return;}
            if(other&&box.clickedButton()==other&&selectedRow()==row){
                *alternateOrigin=row;*alternateActive=true;choice->show();updateChoice();table->setFocus();
            }
            // Closing the warning (including Escape) intentionally retains
            // the exact selected row and does not grant any authority.
        });
        auto *save=new QPushButton(tr("保存助手或缓存策略（待独立写入授权）"));save->setEnabled(false);l->addWidget(save);
        if(v.kind()==2){
            auto *edit=new QPushButton(tr("编辑所选缓存期限草稿（仅本地预览）"));edit->setObjectName("credentialCacheEditDraft");l->addWidget(edit);
            auto *panel=new QWidget(&d);panel->setObjectName("credentialCacheDraftPanel");auto *pl=new QVBoxLayout(panel);
            auto *observed=text(QString());observed->setObjectName("credentialCacheObservedValue");pl->addWidget(observed);
            auto *scope=new QComboBox;scope->setObjectName("credentialCacheDraftScope");scope->addItems({tr("明确选择作用域"),tr("当前仓库直接配置（仅草稿）")});pl->addWidget(scope);
            auto *period=new QSpinBox;period->setObjectName("credentialCacheDraftSeconds");period->setRange(1,604800);period->setSuffix(tr(" 秒"));period->setEnabled(false);pl->addWidget(period);
            auto *cancel=new QPushButton(tr("取消编辑"));cancel->setObjectName("credentialCacheCancelDraft");pl->addWidget(cancel);
            auto *status=text(QString());status->setObjectName("credentialCacheDraftStatus");status->hide();l->addWidget(status);l->addWidget(panel);panel->hide();
            auto draftRow=std::make_shared<int>(-1);
            const auto canEdit=[&](int row){if(!currentScope()||row<0||row>=v.helpers_size())return false;const auto &h=v.helpers(row);
                return !h.scoped()&&h.kind()=="cache"&&h.timeout_known()&&h.timeout_seconds()>0&&h.timeout_seconds()<=604800&&(!cacheReturn||h.timeout_seconds()==cacheReturn->seconds);};
            const auto updateEdit=[edit,panel,selectedRow,canEdit]{edit->setEnabled(panel->isHidden()&&canEdit(selectedRow()));};
            connect(table,&QTableWidget::currentCellChanged,&d,[updateEdit](int,int,int,int){updateEdit();});
            connect(table,&QTableWidget::itemSelectionChanged,&d,updateEdit);
            connect(edit,&QPushButton::clicked,&d,[&,panel,scope,period,observed,status,edit,table,risk,selectedRow,draftRow,canEdit]{
                const int row=selectedRow();if(!canEdit(row)||!panel->isHidden())return;
                *draftRow=row;observed->setText(tr("第 %1 行原观察值：%2 秒；直接本仓库配置。全局及实际生效未知。").arg(row+1).arg(v.helpers(row).timeout_seconds()));
                scope->setCurrentIndex(0);period->setValue(int(v.helpers(row).timeout_seconds()));period->setEnabled(false);status->hide();panel->show();
                table->setEnabled(false);risk->setEnabled(false);edit->setEnabled(false);scope->setFocus();
            });
            connect(scope,&QComboBox::currentIndexChanged,&d,[&,period,scope,panel,selectedRow,draftRow,canEdit](int index){
                if(panel->isHidden())return;
                if(!canEdit(*draftRow)||selectedRow()!=*draftRow){d.reject();return;}
                period->setEnabled(index==1&&scope->currentIndex()==1);
            });
            connect(cancel,&QPushButton::clicked,&d,[&,panel,scope,period,status,table,risk,selectedRow,draftRow,canEdit,updateEdit]{
                const int row=*draftRow;if(!canEdit(row)||selectedRow()!=row){d.reject();return;}
                scope->setCurrentIndex(0);period->setValue(int(v.helpers(row).timeout_seconds()));period->setEnabled(false);*draftRow=-1;panel->hide();
                table->setEnabled(true);risk->setEnabled(true);status->setText(tr("草稿已丢弃。第 %1 行观察值仍为 %2 秒；未保存本仓库或全局配置，未清除缓存。").arg(row+1).arg(v.helpers(row).timeout_seconds()));status->show();updateEdit();
            });
            // A pending source change closes this draft rather than rebinding
            // its selected row to another result, even without user actions.
            auto *guard=new QTimer(&d);guard->setInterval(100);
            connect(guard,&QTimer::timeout,&d,[&,panel,selectedRow,draftRow,canEdit]{if(!panel->isHidden()&&(!canEdit(*draftRow)||selectedRow()!=*draftRow))d.reject();});guard->start();
            updateEdit();
        }
    }else if(v.kind()==3){
        l->addWidget(text(tr("标准位置仅在没有直接自定义路径或 include 时观察；全局钩子路径仍未知。自定义路径记录：%1。").arg(v.custom_hooks_path_count())));
        auto *table=new QTableWidget(v.hooks_size(),4,&d);table->setObjectName("securityHookRows");table->setHorizontalHeaderLabels({tr("钩子"),tr("状态"),tr("字节"),tr("可执行位")});table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);table->setEditTriggers(QAbstractItemView::NoEditTriggers);int i=0;
        for(const auto &h:v.hooks()){table->setItem(i,0,new QTableWidgetItem(cs(h.name())));table->setItem(i,1,new QTableWidgetItem(cs(h.state())));table->setItem(i,2,new QTableWidgetItem(QString::number(h.bytes())));table->setItem(i,3,new QTableWidgetItem(h.executable_known()?(h.executable()?tr("有"):tr("无")):tr("未知")));++i;}l->addWidget(table);
        auto *state=text(tr("选中钩子读取：%1。敏感提示行出现时整段文本隐藏，不执行脚本。").arg(cs(v.selected_hook_state())));state->setObjectName("securityHookState");l->addWidget(state);
        if(v.script_lines_size()){auto *body=new QTextEdit;body->setReadOnly(true);body->setObjectName("securityHookText");QStringList lines;for(const auto &s:v.script_lines())lines<<cs(s);body->setPlainText(lines.join('\n'));l->addWidget(body);}
        auto *run=new QPushButton(tr("试运行（未开放）"));run->setEnabled(false);l->addWidget(run);
    }else{
        if(!browserCurrent())return;
        d.setObjectName("browserDiagnosticResult");
        const auto browser=v.browser_choice()=="custom"?tr("未知或自定义程序（原字符串隐藏）"):
            v.browser_choice().empty()?tr("未观察到直接选择"):cs(v.browser_choice());
        auto *source=text(tr("仓库直接浏览器字段：%1；自定义启动配置：%2；观察到的选择：%3。有效配置未知，未运行配置字符串。").arg(v.browser_config_count()).arg(v.custom_browser_count()).arg(browser));
        source->setObjectName("browserDiagnosticSource");l->addWidget(source);
        auto *table=new QTableWidget(4,2,&d);table->setHorizontalHeaderLabels({tr("本地路径候选"),tr("仅查找可执行文件")});table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);table->setEditTriggers(QAbstractItemView::NoEditTriggers);
        const QStringList names{"firefox","chrome","chromium","xdg-open"};for(int i=0;i<names.size();++i){table->setItem(i,0,new QTableWidgetItem(names[i]));table->setItem(i,1,new QTableWidgetItem(QStandardPaths::findExecutable(names[i]).isEmpty()?tr("当前 PATH 未找到"):tr("找到，启动能力未检测")));}l->addWidget(table);
        auto *back=new QPushButton(tr("返回浏览器帮助主题"));back->setObjectName("browserDiagnosticHelp");l->addWidget(back);connect(back,&QPushButton::clicked,&d,&QDialog::accept);
        auto *auditExit=new QPushButton(tr("关闭诊断并查看任务与操作日志"));auditExit->setObjectName("browserDiagnosticAuditExit");l->addWidget(auditExit);
        connect(auditExit,&QPushButton::clicked,&d,[&]{if(browserCurrent())d.done(browserAuditExit);else d.reject();});
        browserGuard=new QTimer(&d);browserGuard->setInterval(100);connect(browserGuard,&QTimer::timeout,&d,[&]{if(!browserCurrent())d.reject();});browserGuard->start();
    }
    auto *close=new QPushButton(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&d,&QDialog::reject);
    if(cacheReturn){if(auto *rows=d.findChild<QTableWidget*>("securityHelpers")){rows->clearSelection();rows->setCurrentItem(nullptr);}close->setDefault(true);close->setFocus();}
    const int outcome=d.exec();
    if(browserGuard)browserGuard->stop();
    if(v.kind()==4&&browserCurrent()){
        if(outcome==QDialog::Accepted)showCommandCenter(true,QStringLiteral("GD-168"));
        else if(outcome==browserAuditExit){if(auto *audit=findChild<QPushButton*>("taskAuditButton");audit&&audit->isEnabled())audit->click();}
    }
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
    auto *mirror=b->addButton(tr("检查镜像设置（直接只读）"),QDialogButtonBox::ActionRole);mirror->setObjectName("transportFtpMirrorReview");mirror->hide();
#ifdef Q_OS_LINUX
    mirror->setEnabled(true);
#else
    mirror->setEnabled(false);mirror->setToolTip(tr("当前平台尚未核验所需物理配置身份，不执行镜像观察。"));
#endif
    bool directMirror=false;const auto navigation=ftpMirrorNavigation_;
    connect(kind,qOverload<int>(&QComboBox::currentIndexChanged),&d,[mirror](int index){mirror->setVisible(index==4);});
    connect(mirror,&QPushButton::clicked,&d,[&]{if(kind->currentIndex()==4&&mirror->isEnabled()){directMirror=true;d.accept();}});
    connect(b,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
    const auto name=remote->text();
    if(!directRemoteName(name)){setStatus(tr("输入有效的直接远端名称。"));return;}
    if(directMirror){if(kind->currentIndex()==4&&ftpMirrorNavigation_==navigation)submitFtpMirrorReview(name.toStdString());return;}
    gitdock::v1::Request req;auto *q=req.mutable_transport_security();q->set_tree_id(tree);q->set_remote_name(name.toStdString());q->set_kind(kind->currentIndex()+1);queue({Kind::TransportSecurity,std::move(req)});
}
void MainWindow::showTransportSecurity(const gitdock::v1::TransportSecurity &v){
    if(v.kind()<1||v.kind()>8||v.write_allowed()||v.session_verified()||v.has_ftp_mirror()||!directRemoteName(cs(v.remote_name())))return;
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
        tr("查看所选远端的一般本地配置"),tr("查看所选 FTPS 远端配置"),
        tr("核对所选远端配置（只读）"),tr("核对所选远端配置（只读）")};
    int destination=-1;
    const auto reviewTab=v.kind()==1||v.kind()==4?1:0;
    auto *review=new QPushButton(actions.at(v.kind()-1));review->setObjectName("transportReview");
    const auto mirrorNavigation=ftpMirrorNavigation_;
    if(v.kind()==5){
        auto *row=new QHBoxLayout;row->addWidget(review);auto *mirror=new QPushButton(tr("检查镜像设置（直接只读）"));mirror->setObjectName("transportFtpMirrorReview");row->addWidget(mirror);l->addLayout(row);
#ifdef Q_OS_LINUX
        connect(mirror,&QPushButton::clicked,&d,[&]{destination=6;d.accept();});
#else
        mirror->setEnabled(false);mirror->setToolTip(tr("当前平台尚未核验所需物理配置身份。"));
#endif
    }else l->addWidget(review);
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
        if(destination==6&&v.kind()==5){if(mirrorNavigation==ftpMirrorNavigation_)submitFtpMirrorReview(v.remote_name());return;}
        remoteReviewTab_=destination;
        gitdock::v1::Request req;auto *q=req.mutable_remote_review();q->set_tree_id(v.tree_id());q->set_remote_name(v.remote_name());queue({Kind::RemoteReview,std::move(req)});
    }
}

void MainWindow::submitFtpMirrorReview(const std::string &remote,quint64 previous){
#ifdef Q_OS_LINUX
    if(!hasRepo_||repo_.bare()||active_||pending_||!core_.ready()||!handshaken_||pages_->currentWidget()!=historyPage_||!directRemoteName(cs(remote)))return;
    gitdock::v1::Request r;auto *q=r.mutable_transport_security();q->set_tree_id(repo_.tree_id());q->set_kind(5);q->set_remote_name(remote);
    q->set_explicitly_observe_ftp_mirror(true);q->set_previous_ftp_observation_request_id(previous);
    Job job{Kind::TransportSecurity,std::move(r)};
    job.ftpMirrorPresentation=FtpMirrorPresentation{historyPage_,ftpMirrorNavigation_,0,0,0,repo_.repo_id(),repo_.tree_id(),repo_.head_oid(),repo_.head_ref(),repo_.root(),repo_.git_dir(),repo_.common_dir(),repo_.object_format()};
    queue(std::move(job));
#else
    Q_UNUSED(remote);Q_UNUSED(previous);
#endif
}
bool MainWindow::ftpMirrorViewOwns(const Job &job,bool requireGeneration)const{
    const auto &scope=job.ftpMirrorPresentation;
    if(job.kind!=Kind::TransportSecurity||!job.request.has_transport_security()||!scope||!scope->page||!hasRepo_||repo_.bare()||pending_||!handshaken_||!core_.ready()||
       pages_->currentWidget()!=historyPage_||scope->page.data()!=historyPage_||scope->navigation!=ftpMirrorNavigation_||
       (requireGeneration&&(job.request.request_id()!=id_||job.request.generation()!=generation_))||scope->repository!=repo_.repo_id()||scope->tree!=repo_.tree_id()||
       scope->head!=repo_.head_oid()||scope->headRef!=repo_.head_ref()||scope->root!=repo_.root()||scope->git!=repo_.git_dir()||
       scope->common!=repo_.common_dir()||scope->format!=repo_.object_format())return false;
    const auto &q=job.request.transport_security();
    return q.explicitly_observe_ftp_mirror()&&q.kind()==5&&q.tree_id()==scope->tree&&directRemoteName(cs(q.remote_name()));
}
bool MainWindow::ftpMirrorStatusOwns(const Job &job)const{
    return job.ftpMirrorPresentation&&job.ftpMirrorPresentation->statusEpoch==ftpMirrorStatusEpoch_&&
        (status_->text()==tr("正在只读核对所选 FTP 镜像设置…")||status_->text()==tr("取消已请求，等待核心确认…")||
         status_->text()==tr("核心已受理取消；等待查询进程退出…"));
}
bool MainWindow::ftpMirrorCancelAckMayUpdateStatus(const gitdock::v1::Response &r)const{
    return active_&&active_->ftpMirrorPresentation&&cancelSent_&&!pending_&&r.has_cancel()&&r.cancel().accepted()&&
        r.cancel().target_request_id()==active_->request.request_id()&&r.request_id()==id_&&r.generation()==generation_&&
        r.request_id()==active_->ftpMirrorPresentation->cancelId&&r.generation()==active_->ftpMirrorPresentation->cancelGeneration&&
        r.request_id()==active_->request.request_id()+1&&r.generation()==active_->request.generation()+1&&
        ftpMirrorViewOwns(*active_,false)&&ftpMirrorStatusOwns(*active_)&&status_->text()==tr("取消已请求，等待核心确认…");
}
bool MainWindow::ftpMirrorPresentationCurrent(const Job &job)const{
    return !active_&&ftpMirrorViewOwns(job)&&job.ftpMirrorPresentation&&job.ftpMirrorPresentation->statusEpoch==ftpMirrorStatusEpoch_;
}
void MainWindow::completeFtpMirrorReview(const Job &job,const gitdock::v1::Response &response,bool current){
    using namespace gitdock::v1;
    const auto &q=job.request.transport_security();
    const auto &v=response.transport_security();
    const bool receipt=response.request_id()==job.request.request_id()&&response.generation()==job.request.generation()&&response.has_transport_security()&&
        v.has_ftp_mirror()&&v.ftp_mirror().observation_request_id()==response.request_id()&&v.tree_id()==q.tree_id()&&v.remote_name()==q.remote_name()&&v.kind()==5;
    auto retire=[&]{if(receipt&&!active_)retireScopedReadReceipt(response.request_id());};
    const bool exactFailure=response.request_id()==job.request.request_id()&&response.generation()==job.request.generation()&&response.has_failure()&&
        response.failure().code()>=INVALID_REQUEST&&response.failure().code()<=UNSUPPORTED&&!response.failure().message().empty();
    const auto &m=v.ftp_mirror();const auto &fetch=m.fetch();const auto &push=m.push();
    auto countOK=[](const FtpRefspecCounts &c,bool pushing){
        return c.total()<=128&&c.explicit_mapping()<=128&&c.wildcard_mapping()<=128&&c.source_only()<=128&&c.negative()<=128&&
            c.deletion()<=128&&c.matching()<=128&&c.other()<=128&&c.force_prefixed()<=c.total()&&
            c.total()==c.explicit_mapping()+c.wildcard_mapping()+c.source_only()+c.negative()+c.deletion()+c.matching()+c.other()&&
            (pushing?c.negative()==0:c.deletion()==0&&c.matching()==0);
    };
    bool valid=receipt&&m.has_fetch()&&m.has_push()&&countOK(fetch,false)&&countOK(push,true)&&m.effective_unknown()&&m.direct_mirror_count()<=1024&&
        !v.write_allowed()&&!v.session_verified()&&!v.catalog_observed()&&!v.component_listed()&&v.component()=="remote-ftp"&&v.endpoints_size()<=64&&
        (!(v.rewrites()||v.includes())||m.indirect_unknown());
    unsigned direct=0,ftp=0;
    for(const auto &e:v.endpoints()){
        const auto protocol=cs(e.protocol());valid&=e.redacted()&&cs(e.host())==QStringLiteral("[地址已隐藏]")&&
            QStringList{"unknown","custom-helper","ext","fd","http","https","ftp","ftps","git","ssh","local"}.contains(protocol);
        if(!e.push()){++direct;if(e.protocol()=="ftp")++ftp;}
    }
    valid&=!m.unique_direct_ftp()||(direct==1&&ftp==1);
    const bool ambiguous=m.indirect_unknown()||!m.unique_direct_ftp()||m.direct_mirror_count()>1;
    const auto state=m.direct_mirror();
    valid&=ambiguous?state==FTP_MIRROR_FLAG_UNKNOWN:m.direct_mirror_count()==0?state==FTP_MIRROR_FLAG_ABSENT:
        state==FTP_MIRROR_FLAG_ENABLED||state==FTP_MIRROR_FLAG_DISABLED||state==FTP_MIRROR_FLAG_UNKNOWN;
    if(!current||!ftpMirrorPresentationCurrent(job)||!ftpMirrorStatusOwns(job)){
        // An exact same-scope cancel control may retire its own spinner
        // after its old terminal drains; do not claim it interrupted Git.
        // Navigation, status ABA, another request and malformed payloads
        // never replace a distinct newer status.
        const auto &scope=job.ftpMirrorPresentation;
        const bool ownedCancel=scope&&ftpMirrorViewOwns(job,false)&&ftpMirrorStatusOwns(job)&&!active_&&!pending_&&scope->cancelId&&
            scope->cancelId==id_&&scope->cancelGeneration==generation_&&scope->cancelId==job.request.request_id()+1&&
            scope->cancelGeneration==job.request.generation()+1&&(valid||exactFailure);
        if(ownedCancel)setStatus(tr("原镜像核验已结束，旧结果未应用；请重新选择。"));
        retire();return;
    }
    if(exactFailure){setStatus(tr("镜像设置无法核验；原观察已失效，请重新选择。"));return;}
    if(!valid){retire();setStatus(tr("镜像设置回应与原选范围不一致；未使用旧观察。"));return;}
    Job presentation=job;setStatus(tr("所选 FTP 镜像直接配置已只读核对；生效值未知。"));
    presentation.ftpMirrorPresentation->statusEpoch=ftpMirrorStatusEpoch_;
    QDialog dialog(this);dialog.setObjectName("ftpMirrorReviewDialog");dialog.setWindowTitle(tr("所选 FTP 镜像设置 · 直接配置"));dialog.resize(860,510);
    auto *layout=new QVBoxLayout(&dialog);
    auto *scope=text(tr("远端：%1；直接 FTP 来源记录：%2。所有地址（含主机）、认证材料及原始引用规则均隐藏；不连接。")
        .arg(cs(v.remote_name()),m.unique_direct_ftp()?tr("唯一 FTP 记录"):tr("不唯一或来源未知")));scope->setObjectName("ftpMirrorScope");layout->addWidget(scope);
    const auto stateText=state==FTP_MIRROR_FLAG_ENABLED?tr("唯一直接 mirror=true"):state==FTP_MIRROR_FLAG_DISABLED?tr("唯一直接 mirror=false"):
        state==FTP_MIRROR_FLAG_ABSENT?tr("直接 mirror 未设置（不推断默认值）"):tr("镜像状态未知（重复、非规范、来源不唯一或间接配置）");
    auto *summary=text(tr("%1；直接 mirror 记录 %2；包含/重写/工作树配置影响：%3。实际生效值、权限及服务状态均未知。")
        .arg(stateText).arg(m.direct_mirror_count()).arg(m.indirect_unknown()?tr("未知"):tr("未见直接指示")));summary->setObjectName("ftpMirrorFlag");layout->addWidget(summary);
    auto *rows=new QTableWidget(9,3,&dialog);rows->setObjectName("ftpMirrorRefspecCounts");rows->setEditTriggers(QAbstractItemView::NoEditTriggers);
    rows->setHorizontalHeaderLabels({tr("直接引用规则词法分类（非有效规则）"),tr("fetch"),tr("push")});rows->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);layout->addWidget(rows,1);
    const QStringList names={tr("全部记录"),tr("明确映射"),tr("通配映射"),tr("单一来源"),tr("负向"),tr("删除形态"),tr("匹配形态"),tr("其他/未识别"),tr("含 + 前缀（非独立合计）")};
    const QList<quint32> f{fetch.total(),fetch.explicit_mapping(),fetch.wildcard_mapping(),fetch.source_only(),fetch.negative(),fetch.deletion(),fetch.matching(),fetch.other(),fetch.force_prefixed()};
    const QList<quint32> p{push.total(),push.explicit_mapping(),push.wildcard_mapping(),push.source_only(),push.negative(),push.deletion(),push.matching(),push.other(),push.force_prefixed()};
    for(int i=0;i<names.size();++i){rows->setItem(i,0,new QTableWidgetItem(names.at(i)));rows->setItem(i,1,new QTableWidgetItem(QString::number(f.at(i))));rows->setItem(i,2,new QTableWidgetItem(QString::number(p.at(i))));}
    auto *notice=text(tr("只计数直接记录，不推断抓取、推送、删除或强制更新权限；不调用 FTP 助手、传输认证信息或重试。"));
    layout->addWidget(notice);auto *buttons=new QHBoxLayout;layout->addLayout(buttons);
    auto *again=new QPushButton(tr("重新核对同一镜像"));again->setObjectName("ftpMirrorRecheck");buttons->addWidget(again);
    auto *close=new QPushButton(tr("关闭"));close->setObjectName("ftpMirrorClose");buttons->addWidget(close);
    bool recheck=false;connect(again,&QPushButton::clicked,&dialog,[&]{if(ftpMirrorPresentationCurrent(presentation)){recheck=true;dialog.accept();}else dialog.reject();});
    connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    QTimer guard;guard.setInterval(100);connect(&guard,&QTimer::timeout,&dialog,[&]{if(!ftpMirrorPresentationCurrent(presentation))dialog.reject();});guard.start();
    dialog.exec();guard.stop();
    if(recheck&&ftpMirrorPresentationCurrent(presentation)){submitFtpMirrorReview(q.remote_name(),m.observation_request_id());return;}
    retire();
}
