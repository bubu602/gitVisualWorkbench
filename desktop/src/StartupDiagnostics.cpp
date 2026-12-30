#include "MainWindow.h"
#include <QCheckBox>
#include <QComboBox>
#include <QLineEdit>
#include <QDialog>
#include <QDir>
#include <QElapsedTimer>
#include <QFileInfo>
#include <QHeaderView>
#include <QLabel>
#include <QListWidget>
#include <QPushButton>
#include <QTableWidget>
#include <QStackedWidget>
#include <QTimer>
#include <QVBoxLayout>
#include <QHBoxLayout>
#include <memory>
#include <functional>

namespace {
QString text(const std::string &s){return QString::fromStdString(s);}
QLabel *plain(const QString &s){auto *l=new QLabel(s);l->setTextFormat(Qt::PlainText);l->setWordWrap(true);return l;}
}

void MainWindow::showMaintenanceConfig(const gitdock::v1::MaintenanceConfigOverview &c){
    if(c.empty_registration_count()+c.duplicate_registration_count()>c.registration_count())return;
    QDialog dialog(this);dialog.setWindowTitle(tr("大型仓库维护诊断"));auto *v=new QVBoxLayout(&dialog);
    v->addWidget(plain(tr("只读取直接本地配置记录。Scalar 安装状态、全局注册目录和实际后台进程均未知；未运行 Scalar 或 Git maintenance。")));
    auto *table=new QTableWidget(7,2);table->setHorizontalHeaderLabels({tr("本地配置元数据"),tr("数量")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);v->addWidget(table);
    QStringList labels={tr("maintenance.repo 记录"),tr("空记录"),tr("重复非空值（逐字节）"),tr("maintenance.auto"),tr("maintenance.strategy"),tr("其他 maintenance 设置"),tr("未展开 include")};
    QList<quint32> counts={c.registration_count(),c.empty_registration_count(),c.duplicate_registration_count(),c.auto_count(),c.strategy_count(),c.task_setting_count(),c.include_count()};
    for(int i=0;i<labels.size();++i){table->setItem(i,0,new QTableWidgetItem(labels[i]));table->setItem(i,1,new QTableWidgetItem(QString::number(counts[i])));}
    v->addWidget(plain(tr("注册草案：需要另行核验全局注册信息、目标目录及后台维护授权；当前不提供注册或删除，也不会将示例值写入配置。")));
    auto *close=new QPushButton(tr("关闭"));v->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::accept);dialog.resize(680,500);dialog.exec();
}

void MainWindow::showBatchCheck(){
    QDialog dialog(this);dialog.setWindowTitle(tr("批量检查仓库"));auto *v=new QVBoxLayout(&dialog);
    v->addWidget(plain(tr("勾选您信任的最近仓库。每个仓库使用独立只读核心，读取分支和暂存摘要；不扫描实时工作树、未跟踪文件，不执行 for-each-repo、维护任务或读取全局注册配置。")));
    const QString executable=handshaken_?observedGitPath_:QString();
    auto *gitLabel=plain(executable.isEmpty()?tr("尚无通过握手的 Git。请先打开可信仓库。"):tr("使用已验证 Git：%1").arg(executable));v->addWidget(gitLabel);
    auto *table=new QTableWidget(0,5);table->setObjectName("batchRepositoryResults");table->setHorizontalHeaderLabels({tr("选定目录"),tr("分支"),tr("暂存摘要"),tr("结果"),tr("耗时 ms")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);v->addWidget(table,1);
    QStringList paths;for(int i=0;i<recents_->rowCount()&&paths.size()<20;++i){const auto path=recents_->item(i,0)->data(Qt::UserRole).toString();if(path.isEmpty()||paths.contains(path))continue;paths.append(path);const int row=table->rowCount();table->insertRow(row);auto *pick=new QTableWidgetItem(path);pick->setFlags(Qt::ItemIsEnabled|Qt::ItemIsSelectable|Qt::ItemIsUserCheckable);pick->setCheckState(Qt::Unchecked);table->setItem(row,0,pick);for(int col=1;col<5;++col)table->setItem(row,col,new QTableWidgetItem(tr("未检查")));}
    auto *keepGoing=new QCheckBox(tr("出错后继续"));v->addWidget(keepGoing);auto *actions=new QHBoxLayout;v->addLayout(actions);
    auto *run=new QPushButton(tr("确认信任并检查选定仓库"));run->setAutoDefault(false);auto *cancel=new QPushButton(tr("取消 / 关闭"));cancel->setAutoDefault(false);actions->addWidget(run);actions->addWidget(cancel);
    auto *status=plain(tr("请选择仓库。"));v->addWidget(status);
    std::unique_ptr<CoreClient> client;QTimer deadline;deadline.setSingleShot(true);QElapsedTimer elapsed;
    QVector<int> rows;int position=0,current=-1;bool running=false;quint64 epoch=0,requestId=0;
    gitdock::v1::Repository observed;
    auto updateRun=[&]{bool checked=false;for(int i=0;i<table->rowCount();++i)checked|=table->item(i,0)->checkState()==Qt::Checked;run->setEnabled(!running&&!executable.isEmpty()&&checked);};
    auto transfer=[&](gitdock::v1::Request &r){r.set_request_id(++requestId);r.set_generation(epoch);return client&&client->send(r);};
    std::function<void()> next;std::function<void(bool,const QString&)> finish;
    finish=[&](bool ok,const QString &result){
        if(!running||current<0)return;
        deadline.stop();table->item(current,3)->setText(result);table->item(current,4)->setText(QString::number(elapsed.elapsed()));
        current=-1;if(client)client->closeSession();
        if(!ok&&!keepGoing->isChecked())position=rows.size();
        QTimer::singleShot(0,&dialog,[&]{if(running)next();});
    };
    next=[&]{
        client.reset();
        if(position>=rows.size()){running=false;current=-1;table->setEnabled(true);keepGoing->setEnabled(true);status->setText(tr("检查结束。可重新选择失败项重试；未检查项保留原结果。"));updateRun();return;}
        current=rows[position++];const auto path=paths[current];table->item(current,1)->setText(tr("未知"));table->item(current,2)->setText(tr("未知"));table->item(current,3)->setText(tr("检查中"));table->item(current,4)->setText("—");elapsed.restart();observed.Clear();requestId=0;++epoch;
        if(!QFileInfo(path).isDir()||!QFileInfo(path).isAbsolute()){finish(false,tr("目录不可达"));return;}
        const auto canonical=QFileInfo(path).canonicalFilePath();
        if(canonical.isEmpty()||canonical!=QDir::cleanPath(QDir::fromNativeSeparators(path))){finish(false,tr("目录身份已变化或不可达"));return;}
        client=std::make_unique<CoreClient>();const auto token=epoch;
        connect(client.get(),&CoreClient::online,&dialog,[&,token]{if(!running||current<0||token!=epoch)return;gitdock::v1::Request r;r.mutable_hello()->set_major(1);r.mutable_hello()->set_git_executable(executable.toStdString());if(!transfer(r))finish(false,tr("核心握手失败"));});
        connect(client.get(),&CoreClient::offline,&dialog,[&,token](const QString &){if(running&&current>=0&&token==epoch)finish(false,tr("核心离线"));});
        connect(client.get(),&CoreClient::response,&dialog,[&,token,canonical](const gitdock::v1::Response &r){
            if(!running||current<0||epoch!=token)return;
            if(r.generation()!=epoch||r.request_id()!=requestId){finish(false,tr("响应不匹配"));return;}
            if(r.has_failure()){finish(false,tr("查询失败（代码 %1）").arg(r.failure().code()));return;}
            if(requestId==1&&r.has_hello()&&r.hello().major()==1&&r.hello().read_only()){
                gitdock::v1::Request q;q.mutable_open()->set_directory(canonical.toStdString());q.mutable_open()->set_trusted(true);if(!transfer(q))finish(false,tr("打开请求失败"));return;
            }
            if(requestId==2&&r.has_repository()){
                observed=r.repository();if(observed.tree_id().empty()||QFileInfo(text(observed.root())).canonicalFilePath()!=canonical){finish(false,tr("仓库根目录不匹配"));return;}
                table->item(current,1)->setText(observed.head_ref().empty()?tr("分离 HEAD"):text(observed.head_ref()));
                if(observed.bare()){table->item(current,2)->setText(tr("裸仓库无工作区"));finish(true,tr("仅仓库元数据"));return;}
                gitdock::v1::Request q;q.mutable_staged()->set_tree_id(observed.tree_id());if(!transfer(q))finish(false,tr("暂存请求失败"));return;
            }
            if(requestId==3&&r.has_staged()&&r.staged().tree_id()==observed.tree_id()&&r.staged().head_oid()==observed.head_oid()&&r.staged().snapshot_id().size()==64&&r.staged().files_size()<=1000){
                table->item(current,2)->setText(tr("%1 条暂存变更；实时工作树未知").arg(r.staged().files_size()));finish(true,tr("索引摘要成功"));return;
            }
            finish(false,tr("响应内容不匹配"));
        });
        deadline.start(30000);client->start();
    };
    connect(&deadline,&QTimer::timeout,&dialog,[&]{finish(false,tr("查询超时"));});
    connect(table,&QTableWidget::itemChanged,&dialog,[&]{updateRun();});
    connect(run,&QPushButton::clicked,&dialog,[&]{
        if(running||executable.isEmpty())return;rows.clear();for(int i=0;i<table->rowCount();++i)if(table->item(i,0)->checkState()==Qt::Checked)rows.append(i);
        if(rows.isEmpty())return;position=0;running=true;table->setEnabled(false);keepGoing->setEnabled(false);run->setEnabled(false);status->setText(tr("仅查询选定目录。"));next();
    });
    connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);
    updateRun();dialog.resize(1060,530);dialog.exec();running=false;++epoch;deadline.stop();if(client)client->closeSession();client.reset();
}

void MainWindow::openConfigDraft(){
    if(!hasRepo_||active_)return;
    const auto tree=repo_.tree_id();const auto gen=generation_;
    QDialog dialog(this);dialog.setWindowTitle(tr("本地配置编辑草稿"));auto *v=new QVBoxLayout(&dialog);
    v->addWidget(plain(tr("作用域：当前仓库直接本地配置。不会修改全局配置或展开 include。此处仅预览拟议变更，不保存或执行。")));
    auto *key=new QComboBox;key->setObjectName("draftConfigTarget");
    key->addItem("pull.rebase",gitdock::v1::CONFIG_DRAFT_PULL_REBASE);key->addItem("user.name",gitdock::v1::CONFIG_DRAFT_USER_NAME);
    key->addItem("user.email",gitdock::v1::CONFIG_DRAFT_USER_EMAIL);key->addItem("commit.gpgsign",gitdock::v1::CONFIG_DRAFT_SIGNING);
    key->addItem(tr("alias.<name>"),gitdock::v1::CONFIG_DRAFT_ALIAS);
    auto *alias=new QLineEdit;alias->setObjectName("draftAliasName");alias->setMaxLength(64);alias->setPlaceholderText(tr("别名名（字母开头，只含字母、数字、连字符）"));
    auto *candidate=new QLineEdit;candidate->setObjectName("draftConfigValue");candidate->setMaxLength(1024);candidate->setPlaceholderText(tr("拟议设定值（不回显在结果中）"));
    auto *remove=new QCheckBox(tr("拟议移除该键的所有本地记录"));remove->setObjectName("draftConfigRemove");
    auto *hint=plain(QString());v->addWidget(key);v->addWidget(alias);v->addWidget(candidate);v->addWidget(remove);v->addWidget(hint);
    auto *actions=new QHBoxLayout;v->addLayout(actions);auto *review=new QPushButton(tr("核对只读草稿"));auto *cancel=new QPushButton(tr("取消"));review->setAutoDefault(false);cancel->setAutoDefault(false);actions->addWidget(review);actions->addWidget(cancel);
    auto refresh=[&]{const auto kind=key->currentData().toInt();const bool isAlias=kind==gitdock::v1::CONFIG_DRAFT_ALIAS;alias->setVisible(isAlias);candidate->setEnabled(!remove->isChecked());
        hint->setText(remove->isChecked()?tr("拟议删除本地覆盖；继承值及全局来源仍未知。"):isAlias?tr("只检查别名首词关联与可能外部程序风险；任何命令都不运行。"):kind==gitdock::v1::CONFIG_DRAFT_PULL_REBASE||kind==gitdock::v1::CONFIG_DRAFT_SIGNING?tr("支持布尔值 true / false。"):tr("身份不能空白或包含控制字符；邮箱需有效基本地址形态。"));
        review->setEnabled((!isAlias||!alias->text().isEmpty())&&(remove->isChecked()||!candidate->text().trimmed().isEmpty()));
    };
    connect(key,qOverload<int>(&QComboBox::currentIndexChanged),&dialog,refresh);connect(alias,&QLineEdit::textChanged,&dialog,refresh);connect(candidate,&QLineEdit::textChanged,&dialog,refresh);connect(remove,&QCheckBox::toggled,&dialog,refresh);
    connect(review,&QPushButton::clicked,&dialog,&QDialog::accept);connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);refresh();dialog.resize(700,380);
    if(dialog.exec()!=QDialog::Accepted||active_||!hasRepo_||repo_.tree_id()!=tree||generation_!=gen)return;
    gitdock::v1::Request r;auto *q=r.mutable_config_draft();q->set_tree_id(tree);q->set_target(static_cast<gitdock::v1::ConfigDraftTarget>(key->currentData().toInt()));q->set_remove(remove->isChecked());
    if(q->target()==gitdock::v1::CONFIG_DRAFT_ALIAS)q->set_alias_name(alias->text().toStdString());
    if(!q->remove())q->set_candidate(candidate->text().toStdString());
    leavePreview();pages_->setCurrentWidget(historyPage_);queue({Kind::ConfigDraft,std::move(r)});
}

void MainWindow::showConfigDraft(const gitdock::v1::ConfigDraftPreview &p){
    if(p.current_empty_count()>p.current_count()||p.planned_count()!=quint32(!p.remove()))return;
    QDialog dialog(this);dialog.setWindowTitle(tr("本地配置草稿复核"));auto *v=new QVBoxLayout(&dialog);
    const QStringList labels={"?", "pull.rebase", "user.name", "user.email", "commit.gpgsign", "alias"};
    const auto kind=int(p.target());if(kind<=0||kind>=labels.size())return;
    v->addWidget(plain(tr("目标：%1 · 直接本地配置\n核对时记录 %2 条（空值 %3 条），拟议记录 %4 条。值未披露。未展开 include %5 条。")
        .arg(labels[kind]).arg(p.current_count()).arg(p.current_empty_count()).arg(p.planned_count()).arg(p.include_count())));
    if(p.current_count()>1)v->addWidget(plain(tr("存在多值记录。拟议替换为单值或全部移除；尚未获得逐项写入授权。")));
    if(p.target()==gitdock::v1::CONFIG_DRAFT_ALIAS&&!p.remove()){
        v->addWidget(plain(p.alias_shell_like()?tr("高风险：拟议首词链可能调用外部解释器。"):tr("未在已识别首词链发现 !；这不表示可安全执行。")));
        if(p.alias_cycle_possible())v->addWidget(plain(tr("检测到可能的别名循环；不得自动展开或试跑。")));
        if(p.alias_expansion_unknown())v->addWidget(plain(tr("存在未知、含引号、多值或未展开配置，不能确定完整别名展开。")));
    }
    v->addWidget(plain(tr("当前是只读草稿，不是保存结果、写入权限或当前生效值。即使统计相同也不代表配置值未改变；重新核对可读取新快照。")));
    auto *close=new QPushButton(tr("关闭（不保存）"));v->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::accept);dialog.resize(720,360);dialog.exec();
}
