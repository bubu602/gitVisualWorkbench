// GD029: actual bounded candidate review; no removal command or execution permit.
namespace {
bool cleanRowValid(const gitdock::v1::OrdinaryCleanRow &r){
    return !r.path_key().empty()&&r.path_key().size()<=512&&r.display_path().size()<=2048&&r.sha256().size()==32&&r.bytes()<=4*1024*1024&&
        (r.mode()==0600||r.mode()==0644||r.mode()==0700||r.mode()==0755);
}
template<class Rows> bool cleanRowsValid(const Rows &rows){
    QSet<QByteArray> seen;for(const auto &r:rows){const auto k=QByteArray::fromStdString(r.path_key());if(!cleanRowValid(r)||seen.contains(k))return false;seen.insert(k);}return true;
}
template<class Rows> QTableWidget *cleanTable(const Rows &rows,QWidget *parent,const QString &action){
    auto *t=new QTableWidget(rows.size(),5,parent);t->setEditTriggers(QAbstractItemView::NoEditTriggers);t->setSelectionBehavior(QAbstractItemView::SelectRows);
    t->setHorizontalHeaderLabels({QObject::tr("相对路径"),QObject::tr("类型"),QObject::tr("字节数"),QObject::tr("忽略状态"),QObject::tr("操作")});
    t->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);t->horizontalHeader()->setSectionResizeMode(4,QHeaderView::Stretch);
    for(int i=0;i<rows.size();++i){const auto &r=rows.Get(i);QStringList cells={QString::fromStdString(r.display_path()),QObject::tr("普通文件"),QString::number(qulonglong(r.bytes())),r.ignored()?QObject::tr("包含本地忽略项"):QObject::tr("未匹配本地忽略项"),action};
        for(int j=0;j<5;++j)t->setItem(i,j,new QTableWidgetItem(cells[j]));}
    return t;
}
}
void MainWindow::queryOrdinaryClean(){
    if(!hasRepo_||active_||repo_.bare())return;
    if(ordinaryCleanBackup_.tree_id()==repo_.tree_id()&&ordinaryCleanBackup_.independently_verified()){showOrdinaryCleanBackup(ordinaryCleanBackup_);return;}
    const auto tree=repo_.tree_id();const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("清理未跟踪文件 · 先列出文件"));d.resize(850,400);auto *l=column(&d);
    l->addWidget(label(tr("范围：当前工作树或明确的现有相对目录。只读取范围内的有上限普通未跟踪文件的原始字节与本地忽略策略，不删除任何文件。")));
    auto *scope=new QLineEdit;scope->setObjectName("ordinaryCleanScope");scope->setPlaceholderText(tr("留空 = 当前工作树；例如 docs/generated"));l->addWidget(scope);
    auto *dirs=new QCheckBox(tr("包含未跟踪目录内的文件（不把目录本身作为删除目标）"));dirs->setObjectName("ordinaryCleanDirs");dirs->setChecked(true);l->addWidget(dirs);
    auto *ignored=new QCheckBox(tr("包含被本地规则忽略的文件"));ignored->setObjectName("ordinaryCleanIgnored");l->addWidget(ignored);
    l->addWidget(label(tr("支持严格直接 Linux 仓库、普通路径、固定 Git 与有限本地忽略语法。嵌套仓库、链接和不安全文件排除或拒绝；系统/用户全局忽略策略未证明，不是通用 git clean 最终执行清单。")));
    auto *consent=new QCheckBox(tr("明确授权扫描所选范围并读取候选原始字节；候选内容不显示或上传"));consent->setObjectName("ordinaryCleanReadConsent");l->addWidget(consent);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *run=buttons->addButton(tr("复核清理清单"),QDialogButtonBox::AcceptRole);run->setObjectName("ordinaryCleanReviewRun");run->setEnabled(false);buttons->button(QDialogButtonBox::Cancel)->setDefault(true);l->addWidget(buttons);
    connect(consent,&QCheckBox::toggled,run,&QPushButton::setEnabled);connect(run,&QPushButton::clicked,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!consent->isChecked()||!hasRepo_||active_||repo_.tree_id()!=tree||generation_!=gen)return;
    ordinaryCleanReview_.Clear();ordinaryCleanBackup_.Clear();
    leavePreview();pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request req;auto *q=req.mutable_ordinary_clean_review();q->set_tree_id(tree);q->set_scope_key(utf8(scope->text()));q->set_include_dirs(dirs->isChecked());q->set_include_ignored(ignored->isChecked());q->set_explicitly_scan_and_read(true);
    queue({Kind::OrdinaryCleanReview,std::move(req)});
}
void MainWindow::showOrdinaryCleanReview(const gitdock::v1::OrdinaryCleanReview &v){
    if(!cleanRowsValid(v.rows())){offline(tr("清理候选行无效"));return;}
    const auto tree=v.query().tree_id();const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("清理预览 · 未执行"));d.resize(1030,660);auto *l=column(&d);
    auto *status=label(tr("范围：%1 · 候选 %2 项 · 嵌套仓库排除 %3 · 不安全类型排除 %4。\n清单只读；无删除入口。").arg(v.query().scope_key().empty()?tr("当前工作树"):qs(v.query().scope_key())).arg(v.rows_size()).arg(v.excluded_nested()).arg(v.excluded_unsafe()));
    status->setObjectName("ordinaryCleanReviewStatus");l->addWidget(status);auto *table=cleanTable(v.rows(),&d,tr("仅复核"));table->setObjectName("ordinaryCleanRows");l->addWidget(table,1);
    auto *vault=new QLineEdit;vault->setObjectName("ordinaryCleanVault");vault->setPlaceholderText(tr("任选项目外空的 0700 私有持久备份目录"));l->addWidget(vault);
    auto *browse=button(tr("选择备份目录…"));l->addWidget(browse);connect(browse,&QPushButton::clicked,&d,[&]{const auto p=QFileDialog::getExistingDirectory(&d,tr("选择项目外私有持久目录"));if(!p.isEmpty())vault->setText(QFileInfo(p).canonicalFilePath());});
    auto *consent=new QCheckBox(tr("另行授权创建持久备份（包含所列文件实际原始内容及原始索引；备份可能含敏感信息）"));consent->setObjectName("ordinaryCleanBackupConsent");l->addWidget(consent);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *run=b->addButton(tr("创建并独立核验备份"),QDialogButtonBox::AcceptRole);run->setObjectName("ordinaryCleanBackupRun");run->setEnabled(false);b->button(QDialogButtonBox::Cancel)->setDefault(true);l->addWidget(b);
    auto update=[&]{run->setEnabled(v.rows_size()>0&&consent->isChecked()&&!vault->text().isEmpty());};connect(consent,&QCheckBox::toggled,&d,[&](bool){update();});connect(vault,&QLineEdit::textChanged,&d,[&](const QString &){update();});connect(run,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!consent->isChecked()||!hasRepo_||active_||repo_.tree_id()!=tree||generation_!=gen)return;
    gitdock::v1::Request req;auto *q=req.mutable_ordinary_clean_backup();q->set_tree_id(tree);q->set_plan_id(v.plan_id());q->set_vault_directory(utf8(vault->text()));q->set_explicitly_create_backup(true);queue({Kind::OrdinaryCleanBackup,std::move(req)});
}
void MainWindow::cancelOrdinaryCleanReview(){
    if(!hasRepo_||active_||ordinaryCleanBackup_.tree_id()!=repo_.tree_id()||!ordinaryCleanBackup_.independently_verified())return;
    gitdock::v1::Request req;auto *q=req.mutable_ordinary_clean_cancel();q->set_tree_id(ordinaryCleanBackup_.tree_id());q->set_plan_id(ordinaryCleanBackup_.plan_id());q->set_receipt_digest(ordinaryCleanBackup_.receipt_digest());q->set_explicitly_cancel(true);queue({Kind::OrdinaryCleanCancel,std::move(req)});
}
void MainWindow::showOrdinaryCleanBackup(const gitdock::v1::OrdinaryCleanBackup &v){
    const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("清理备份已独立核验"));d.resize(840,420);auto *l=column(&d);
    auto *status=label(tr("目录：%1\n实际文件与原始索引备份：%2\n独立回读收据：%3\n没有删除操作；最终复核将重新计算完整范围。").arg(visiblePath(qs(v.vault_directory())),qs(v.backup_relative_path()),qs(v.receipt_relative_path())));status->setObjectName("ordinaryCleanBackupStatus");l->addWidget(status);
    auto *b=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *run=b->addButton(tr("重新计算并最终复核清单"),QDialogButtonBox::AcceptRole);run->setObjectName("ordinaryCleanRecheckRun");b->button(QDialogButtonBox::Cancel)->setDefault(true);l->addWidget(b);connect(run,&QPushButton::clicked,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    const auto decision=d.exec();if(!hasRepo_||active_||repo_.tree_id()!=v.tree_id()||generation_!=gen)return;
    if(decision!=QDialog::Accepted){cancelOrdinaryCleanReview();return;}
    gitdock::v1::Request req;auto *q=req.mutable_ordinary_clean_recheck();q->set_tree_id(v.tree_id());q->set_plan_id(v.plan_id());q->set_receipt_digest(v.receipt_digest());q->set_explicitly_recheck(true);queue({Kind::OrdinaryCleanRecheck,std::move(req)});
}
void MainWindow::showOrdinaryCleanRecheck(const gitdock::v1::OrdinaryCleanRecheck &v){
    if(!cleanRowsValid(v.rows())||!cleanRowsValid(v.added())||!cleanRowsValid(v.removed())||!cleanRowsValid(v.changed())||(v.unchanged()&&(v.added_size()||v.removed_size()||v.changed_size()||v.context_changed()))){offline(tr("最终复核响应不一致"));return;}
    const auto gen=generation_;QDialog d(this);d.setWindowTitle(tr("最终清理复核 · 无删除权限"));d.resize(1050,690);auto *l=column(&d);
    auto *status=label(v.unchanged()?tr("重新计算的完整范围与原清单一致。仅复核、备份和取消已开放，未开放实际删除。"):
        tr("原清单已失效：新增 %1 · 移除 %2 · 已变化 %3。%4\n不允许沿用旧确认；备份保留。").arg(v.added_size()).arg(v.removed_size()).arg(v.changed_size()).arg(v.context_changed()?tr("固定索引或元数据也发生变化。"):QString{}));
    status->setObjectName("ordinaryCleanRecheckStatus");l->addWidget(status);
    auto *tabs=new QTabWidget;auto *all=cleanTable(v.rows(),tabs,tr("仅复核"));all->setObjectName("ordinaryCleanFinalRows");tabs->addTab(all,tr("完整清单"));
    auto *added=cleanTable(v.added(),tabs,tr("新增"));added->setObjectName("ordinaryCleanAddedRows");tabs->addTab(added,tr("新增"));
    auto *removed=cleanTable(v.removed(),tabs,tr("移除"));removed->setObjectName("ordinaryCleanRemovedRows");tabs->addTab(removed,tr("移除"));
    auto *changed=cleanTable(v.changed(),tabs,tr("已变化"));changed->setObjectName("ordinaryCleanChangedRows");tabs->addTab(changed,tr("变化"));l->addWidget(tabs,1);
    auto *cancel=button(tr("取消清理，保留已核验备份"));cancel->setObjectName("ordinaryCleanFinalCancel");cancel->setDefault(true);l->addWidget(cancel);connect(cancel,&QPushButton::clicked,&d,&QDialog::reject);
    d.exec();if(!hasRepo_||active_||repo_.tree_id()!=v.tree_id()||generation_!=gen)return;cancelOrdinaryCleanReview();
}
void MainWindow::showOrdinaryCleanCanceled(const gitdock::v1::OrdinaryCleanCanceled &v){
    ordinaryCleanReview_.Clear();ordinaryCleanBackup_.Clear();
    QMessageBox d(QMessageBox::Information,tr("清理已取消"),tr("无删除步骤。独立备份保持有效，取消记录：%1").arg(qs(v.cancel_relative_path())),QMessageBox::Close,this);d.setObjectName("ordinaryCleanCanceled");d.setTextFormat(Qt::PlainText);d.exec();
}
