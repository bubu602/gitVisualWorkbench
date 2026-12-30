// GD-044/GD-045: explicitly partial, immutable source-bound plans.
// Reuse core Detail, RevisionResolve and RevisionRange; no shell command or writer.
#include <QCryptographicHash>

namespace {
bool historyPlanOid(const std::string &v,size_t len){
    return v.size()==len&&v.find_first_not_of("0123456789abcdef")==std::string::npos&&v.find_first_not_of('0')!=std::string::npos;
}
bool nativeHistoryAvailable(const QString &version){
#ifdef Q_OS_LINUX
    return version.startsWith(QStringLiteral("git version 2.56."));
#else
    Q_UNUSED(version);return false;
#endif
}
void historyPlanField(QCryptographicHash &h,const QByteArray &v){
    h.addData(QByteArray::number(v.size()));h.addData(QByteArrayLiteral(":"));h.addData(v);
}
}

void MainWindow::requestHistoryEditPreview(){
    if(!hasRepo_||active_||detailOid_.isEmpty()||!repo_.sequence().empty()||pages_->currentWidget()!=historyPage_)return;
    gitdock::v1::Request r;auto *q=r.mutable_detail();q->set_tree_id(repo_.tree_id());q->set_oid(utf8(detailOid_));
    // Never reuse an arbitrary two-commit comparison for split semantics.
    queue({Kind::HistoryEditPreview,std::move(r)});
}

void MainWindow::showHistoryEditPreview(const gitdock::v1::CommitDetail &d){
    const size_t len=repo_.object_format()=="sha256"?64:40;
    const auto &revision=d.revision();if(!historyPlanOid(revision.oid(),len)||d.tree_id()!=repo_.tree_id()||qs(revision.oid())!=detailOid_)return;
    const bool oneParent=revision.parents_size()==1&&revision.parents(0)==d.base_oid()&&historyPlanOid(d.base_oid(),len);
    QSet<QByteArray> unique;
    if(d.files_size()>6000){offline(tr("拆分预览路径超出范围"));return;}
    for(const auto &f:d.files()){
        auto key=QByteArray::fromStdString(f.path_key());
        if(key.isEmpty()||key.size()>4096||key.contains('\0')||unique.contains(key)||
           (f.status()!="A"&&f.status()!="D"&&f.status()!="M"&&f.status()!="T")){
            offline(tr("拆分预览路径或状态不一致"));return;
        }unique.insert(key);
    }
    const bool supported=oneParent&&!repo_.shallow()&&repo_.sequence().empty()&&d.stats_available()&&d.files_size()>=2;
    const auto gen=generation_;const auto tree=repo_.tree_id();const auto selected=detailOid_;
    QDialog dialog(this);dialog.setWindowTitle(tr("编辑提交历史 · 拆分路径草稿"));dialog.resize(1180,700);auto *layout=column(&dialog,16);
    layout->addWidget(label(tr("编辑提交历史 · 拆分路径预览（只读）"),"title"));
    auto *split=new QSplitter(Qt::Horizontal);split->setObjectName("historySplitPreviewPane");layout->addWidget(split,1);
    auto *params=new QWidget;auto *p=column(params,16);p->addWidget(label(tr("范围与选项"),"section"));
    p->addWidget(label(tr("操作：拆分提交 · 路径分组")));auto *commit=label(qs(revision.subject())+"\n"+qs(revision.oid()),"info");commit->setObjectName("historySplitCommit");commit->setMinimumHeight(76);p->addWidget(commit);
    p->addWidget(label(tr("固定比较父级：%1").arg(d.base_oid().empty()?tr("无父级"):qs(d.base_oid()))));
    auto *dry=new QCheckBox(tr("仅在内存中预演路径分组"));dry->setChecked(true);dry->setEnabled(false);p->addWidget(dry);auto *refs=new QCheckBox(tr("同步更新其他分支（未开放）"));refs->setEnabled(false);p->addWidget(refs);
    const bool nativeCap=nativeHistoryAvailable(gitVersion_->text())&&supported&&revision.oid()==repo_.head_oid()&&!repo_.head_ref().empty();
    p->addWidget(label(nativeCap?tr("本机 Git：%1。可另行请求独立私有 dry-run；固定将拟议第 1 组交给 Git。临时对象与源仓库隔离，仅返回验证过的打印摘要。") .arg(gitVersion_->text()):tr("本机 Git：%1。当前版本、平台或选中提交不符合当前 HEAD 私有 dry-run 范围；可做实际路径分组。") .arg(gitVersion_->text()),"info"));
    auto *fallback=button(tr("交互式变基入口（分支比较）"));fallback->setObjectName("historySplitRebaseFallback");fallback->setEnabled(!repo_.shallow()&&!repo_.head_oid().empty()&&!repo_.branches().empty()&&repo_.sequence().empty());p->addWidget(fallback);p->addStretch();
    auto *ps=new QScrollArea;ps->setWidget(params);ps->setWidgetResizable(true);ps->setFrameShape(QFrame::NoFrame);ps->setFocusPolicy(Qt::NoFocus);sizeToolScroll(ps,260,410);split->addWidget(ps);
    auto *resultPane=new QWidget;auto *out=column(resultPane,14);out->addWidget(label(tr("拆分方案 · %1 个真实路径").arg(d.files_size()),"section"));
    auto *table=new QTableWidget(d.files_size(),3);table->setObjectName("historySplitPaths");table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);table->setHorizontalHeaderLabels({tr("路径 · 勾选进入第 2 组"),tr("变更"),tr("拟议分组")});table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);table->setColumnWidth(1,100);table->setColumnWidth(2,124);table->verticalHeader()->hide();
    for(int i=0;i<d.files_size();++i){const auto &f=d.files(i);auto *path=new QTableWidgetItem(qs(f.display_path()));path->setData(Qt::UserRole,QByteArray::fromStdString(f.path_key()));path->setToolTip(qs(f.display_path()));if(supported){path->setFlags(path->flags()|Qt::ItemIsUserCheckable);path->setCheckState(Qt::Unchecked);}table->setItem(i,0,path);
        const auto change=f.status()=="A"?tr("新增"):f.status()=="D"?tr("删除"):f.status()=="M"?tr("修改"):tr("类型变化");table->setItem(i,1,new QTableWidgetItem(change));table->setItem(i,2,new QTableWidgetItem(tr("尚未生成")));}
    out->addWidget(table,1);auto *summary=label({},"info");summary->setObjectName("historySplitResult");summary->setMinimumHeight(78);out->addWidget(summary);split->addWidget(resultPane);split->setSizes({420,740});split->setStretchFactor(1,1);
    auto *impact=label(tr("当前打开时 HEAD：%1。原提交与现有分支、索引、工作区都不会改变。尚未检查发布范围、实际写入策略或可能更新的其他引用。") .arg(qs(repo_.head_oid())),"info");impact->setObjectName("historySplitImpact");layout->addWidget(impact);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&dialog);auto *preview=buttons->addButton(tr("预览拆分结果（路径分组）"),QDialogButtonBox::ActionRole);preview->setObjectName("historySplitCalculate");auto *native=buttons->addButton(tr("运行独立私有 dry-run"),QDialogButtonBox::ActionRole);native->setObjectName("historySplitNativePreview");native->setEnabled(false);auto *apply=buttons->addButton(tr("应用拆分（未开放）"),QDialogButtonBox::ActionRole);apply->setObjectName("historySplitWriteBlocked");apply->setEnabled(false);layout->addWidget(buttons);
    auto count=[&]{int n=0;for(int i=0;i<table->rowCount();++i)if(table->item(i,0)->checkState()==Qt::Checked)++n;return n;};
    auto invalidate=[&]{const QSignalBlocker blocker(table);native->setEnabled(false);const int n=count();preview->setEnabled(supported&&n>0&&n<table->rowCount()&&generation_==gen&&detailOid_==selected&&repo_.tree_id()==tree);
        for(int i=0;i<table->rowCount();++i)table->item(i,2)->setText(tr("尚未生成"));
        summary->setText(!supported?(!oneParent?tr("根提交或合并提交不在当前拆分路径草稿支持范围；可使用变基草稿复核。"):!d.stats_available()?tr("只有路径摘要，完整差异不可用；不能生成分组草稿。"):tr("当前完整单父级提交没有至少两个可分组路径，或仓库能力受限。")):
            tr("输入变化；旧草稿已失效。第 2 组选择 %1/%2 个真实路径，须两组均非空后重新预览。") .arg(n).arg(table->rowCount()));};
    connect(table,&QTableWidget::itemChanged,&dialog,[&](QTableWidgetItem *item){if(item->column()==0)invalidate();});
    connect(preview,&QPushButton::clicked,&dialog,[&]{if(!preview->isEnabled()||!hasRepo_||active_||generation_!=gen||detailOid_!=selected||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
        const QSignalBlocker blocker(table);QCryptographicHash hash(QCryptographicHash::Sha256);historyPlanField(hash,QByteArrayLiteral("GitDock/history-path-draft/v1"));historyPlanField(hash,QByteArray::fromStdString(tree));historyPlanField(hash,QByteArray::fromStdString(revision.oid()));historyPlanField(hash,QByteArray::fromStdString(d.base_oid()));
        const int n=count();for(int i=0;i<table->rowCount();++i){const bool second=table->item(i,0)->checkState()==Qt::Checked;table->item(i,2)->setText(second?tr("拟议第 2 组"):tr("拟议第 1 组"));historyPlanField(hash,QByteArray::fromStdString(d.files(i).path_key()));historyPlanField(hash,QByteArray::fromStdString(d.files(i).status()));historyPlanField(hash,second?QByteArrayLiteral("2"):QByteArrayLiteral("1"));}
        summary->setText(tr("拟议第 1 组 %1 路径 · 第 2 组 %2 路径\n输入指纹：%3\n不是新提交或执行凭证；未生成对象。") .arg(table->rowCount()-n).arg(n).arg(QString::fromLatin1(hash.result().toHex())));native->setEnabled(nativeCap&&table->rowCount()-n<=32);
    });
    invalidate();bool useFallback=false,useNative=false;connect(fallback,&QPushButton::clicked,&dialog,[&]{useFallback=true;dialog.accept();});connect(native,&QPushButton::clicked,&dialog,[&]{if(native->isEnabled()){useNative=true;dialog.accept();}});connect(buttons,&QDialogButtonBox::rejected,&dialog,&QDialog::reject);
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
    if(useFallback)compareBranches();else if(useNative&&nativeCap&&detailOid_==selected){gitdock::v1::Request request;auto *q=request.mutable_native_history_split();q->set_tree_id(tree);q->set_commit_oid(revision.oid());for(int i=0;i<table->rowCount();++i)if(table->item(i,0)->checkState()!=Qt::Checked)q->add_selected_paths(d.files(i).path_key());queue({Kind::NativeHistorySplit,std::move(request)});}
}

void MainWindow::startReplayPreview(){
    if(!hasRepo_||active_||repo_.head_oid().empty()||repo_.shallow()||!repo_.sequence().empty())return;
    leavePreview();pages_->setCurrentWidget(historyPage_);const auto tree=repo_.tree_id();const auto gen=generation_;
    QDialog d(this);d.setWindowTitle(tr("重放提交 · 选择固定范围"));d.resize(1000,560);auto *layout=column(&d,18);layout->addWidget(label(tr("重放提交 · 精确范围（只读）"),"title"));
    auto *split=new QSplitter(Qt::Horizontal);split->setObjectName("replayInputSplit");layout->addWidget(split,1);auto *form=new QWidget;auto *p=column(form,12);p->addWidget(label(tr("重放范围"),"section"));
    auto *start=new QComboBox;start->setObjectName("replayRangeStart");auto *end=new QComboBox;end->setObjectName("replayRangeEnd");auto *onto=new QComboBox;onto->setObjectName("replayOnto");
    QSet<QString> seen;auto append=[&](const std::string &oid,const QString &name){const auto id=qs(oid);if(id.isEmpty()||seen.contains(id))return;seen.insert(id);for(auto *box:{start,end,onto})box->addItem(name+" · "+id.left(12),id);};
    append(repo_.head_oid(),tr("打开时 HEAD"));for(const auto &b:repo_.branches())append(b.oid(),qs(b.name()));for(int i=0;i<model_.rowCount();++i)if(auto *r=model_.revision(i))append(r->oid(),qs(r->subject()));
    p->addWidget(label(tr("排除端（start）")));p->addWidget(start);p->addWidget(label(tr("包含端（end）")));p->addWidget(end);p->addWidget(label(tr("新基点（onto，完整提交）")));p->addWidget(onto);
    if(start->count()>1)start->setCurrentIndex(1);if(onto->count()>1)onto->setCurrentIndex(1);
    auto *only=new QCheckBox(tr("仅输出只读范围与引用影响说明"));only->setChecked(true);only->setEnabled(false);p->addWidget(only);auto *linear=new QCheckBox(tr("线性化合并提交（不可用）"));linear->setEnabled(false);p->addWidget(linear);p->addStretch();split->addWidget(form);
    auto *review=new QWidget;auto *r=column(review,14);r->addWidget(label(tr("计划验证"),"section"));auto *args=label({},"info");args->setObjectName("replayInputArguments");args->setMinimumHeight(112);r->addWidget(args);r->addWidget(label(tr("先用现有类型化对象查询核对新基点，再遍历固定区间；仅支持最多 100 个完整连续非合并提交。未运行 git replay，未生成对象或引用更新文本。") ,"info"));r->addStretch();split->addWidget(review);split->setSizes({520,440});
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Cancel,&d);auto *go=buttons->addButton(tr("生成重放范围草稿"),QDialogButtonBox::AcceptRole);go->setObjectName("replayQueryButton");layout->addWidget(buttons);
    auto update=[&]{const auto a=start->currentData().toString(),b=end->currentData().toString(),c=onto->currentData().toString();go->setEnabled(!a.isEmpty()&&!b.isEmpty()&&!c.isEmpty()&&a!=b&&b!=c);args->setText(tr("范围排除：%1\n包含：%2\n新基点：%3\n非可执行参数。") .arg(a,b,c));};
    for(auto *box:{start,end,onto})connect(box,&QComboBox::currentIndexChanged,&d,update);update();connect(buttons,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!go->isEnabled()||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=tree||pages_->currentWidget()!=historyPage_)return;
    replaySelection_=ReplaySelection{tree,utf8(start->currentData().toString()),utf8(end->currentData().toString()),utf8(onto->currentData().toString()),generation_+1};
    gitdock::v1::Request req;auto *q=req.mutable_revision_resolve();q->set_tree_id(tree);q->set_expression(replaySelection_->onto);q->set_expected_type("commit");queue({Kind::ReplayBasePreview,std::move(req)});
}

void MainWindow::showReplayFailure(const QString &reason){
    replaySelection_.reset();QMessageBox::information(this,tr("重放范围草稿不可用"),reason+tr("。未生成对象或更新引用；请重新选择精确范围。"));
}
void MainWindow::showReplayBase(const gitdock::v1::RevisionResolveResult &r){
    if(!replaySelection_||replaySelection_->tree!=repo_.tree_id()||replaySelection_->generation!=generation_||r.selection().tree_id()!=replaySelection_->tree||r.selection().expression()!=replaySelection_->onto||r.selection().expected_type()!="commit")return;
    if(r.status()!="resolved"||r.object_type()!="commit"||r.oid()!=replaySelection_->onto){showReplayFailure(tr("新基点未解析为所选完整提交对象（%1）") .arg(qs(r.status())));return;}
    gitdock::v1::Request req;auto *q=req.mutable_revision_range();q->set_tree_id(replaySelection_->tree);q->set_start(replaySelection_->start);q->set_end(replaySelection_->end);q->set_limit(100);replaySelection_->generation=generation_+1;queue({Kind::ReplayRangePreview,std::move(req)});
}
void MainWindow::showReplayRange(const gitdock::v1::RevisionRangeResult &r){
    if(!replaySelection_||replaySelection_->tree!=repo_.tree_id()||replaySelection_->generation!=generation_||r.selection().tree_id()!=replaySelection_->tree||r.selection().start()!=replaySelection_->start||r.selection().end()!=replaySelection_->end)return;
    const auto state=*replaySelection_;replaySelection_.reset();const auto gen=generation_;
    const size_t len=repo_.object_format()=="sha256"?64:40;
    const bool statusKnown=r.status()=="ok"||r.status()=="empty"||r.status()=="invalid_start"||r.status()=="invalid_end"||r.status()=="unrelated"||r.status()=="bounded";
    if(!statusKnown||r.rows_size()>100||r.selection().offset()!=0||r.selection().limit()!=100||r.selection().merges_only()||r.next_offset()!=quint32(r.rows_size())||
        (r.status()=="ok"&&(r.rows_size()==0||r.start_oid()!=state.start||r.end_oid()!=state.end))){offline(tr("重放范围结果不一致"));return;}
    QSet<QString> seen;QString blocker,mergeBlocker;bool valid=r.status()=="ok"&&!r.more();std::string previous=state.start;
    for(int i=r.rows_size()-1;i>=0;--i){const auto &row=r.rows(i);if(!historyPlanOid(row.oid(),len)||seen.contains(qs(row.oid()))||row.parents_size()>32){offline(tr("重放范围对象不一致"));return;}seen.insert(qs(row.oid()));for(const auto &p:row.parents())if(!historyPlanOid(p,len)){offline(tr("重放范围父级无效"));return;}
        if(row.parents_size()>1&&mergeBlocker.isEmpty())mergeBlocker=qs(row.oid());
        if(row.parents_size()!=1||row.parents(0)!=previous){valid=false;if(blocker.isEmpty())blocker=qs(row.oid());}previous=row.oid();}
    if(previous!=state.end)valid=false;if(!mergeBlocker.isEmpty())blocker=mergeBlocker;
    QDialog d(this);d.setWindowTitle(tr("重放提交 · 固定范围草稿"));d.resize(1180,680);auto *v=column(&d,16);v->addWidget(label(tr("重放提交 · 实际范围与原对象（只读）"),"title"));
    auto *split=new QSplitter(Qt::Horizontal);split->setObjectName("replayResultSplit");v->addWidget(split,1);auto *params=new QWidget;auto *p=column(params,14);p->addWidget(label(tr("实际核对范围"),"section"));
    auto *base=label(tr("已验证新基点：\n%1\n排除：%2\n包含：%3") .arg(qs(state.onto),qs(state.start),qs(state.end)),"info");base->setObjectName("replayVerifiedBase");base->setMinimumHeight(136);p->addWidget(base);
    const QString status=valid?tr("完整线性区间：%1 个原始提交，顺序已核对。") .arg(r.rows_size()):!mergeBlocker.isEmpty()?tr("阻塞：范围包含合并提交 %1；不能自动线性化。") .arg(mergeBlocker):!blocker.isEmpty()?tr("阻塞：非连续提交 %1；不能自动线性化。") .arg(blocker):r.more()?tr("范围超出 100 个提交，必须缩小后重新查询。") :r.status()=="empty"?tr("提交范围为空。") :r.status()=="unrelated"?tr("两端没有共同历史。") :tr("输入范围无法验证：%1") .arg(qs(r.status()));
    auto *stateLabel=label(status,"info");stateLabel->setObjectName("replayRangeStatus");stateLabel->setMinimumHeight(100);p->addWidget(stateLabel);
    const bool nativeCap=valid&&nativeHistoryAvailable(gitVersion_->text())&&state.end==repo_.head_oid()&&state.start!=state.onto&&!repo_.head_ref().empty()&&r.rows_size()<=16;
    auto *note=label(nativeCap?tr("区间和新基点可读；可另行请求独立私有 Git replay 打印计划。临时对象不进入源库。未核对真实工作区执行。") :tr("结果只证明固定区间与新基点对象可读；当前版本、平台或范围不符合私有 replay 条件，未运行实验命令。") ,"info");p->addWidget(note);p->addStretch();auto *ps=new QScrollArea;ps->setWidget(params);ps->setWidgetResizable(true);ps->setFrameShape(QFrame::NoFrame);ps->setFocusPolicy(Qt::NoFocus);sizeToolScroll(ps,265,440);split->addWidget(ps);
    auto *results=new QWidget;auto *rl=column(results,14);rl->addWidget(label(tr("重放顺序（原始对象，旧 → 新）"),"section"));
    QHash<QString,QString> subjects;for(int i=0;i<model_.rowCount();++i)if(auto *rev=model_.revision(i))subjects.insert(qs(rev->oid()),qs(rev->subject()));
    auto *rows=new QTableWidget(r.rows_size(),4);rows->setObjectName("replayOriginalRows");rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setSelectionBehavior(QAbstractItemView::SelectRows);rows->verticalHeader()->hide();rows->setHorizontalHeaderLabels({tr("编号"),tr("原始提交完整标识"),tr("实际提交说明"),tr("拟议动作")});rows->setColumnWidth(0,55);rows->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);rows->setWordWrap(true);rows->setTextElideMode(Qt::ElideNone);rows->verticalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);rows->verticalHeader()->setMaximumSectionSize(120);rows->setColumnWidth(1,rows->fontMetrics().horizontalAdvance(QString(int(len),'a'))+28);rows->setColumnWidth(3,150);
    for(int i=0;i<r.rows_size();++i){const auto &row=r.rows(r.rows_size()-1-i);rows->setItem(i,0,new QTableWidgetItem(QString::number(i+1)));auto *oid=new QTableWidgetItem(qs(row.oid()));oid->setToolTip(qs(row.oid()));rows->setItem(i,1,oid);const auto subject=subjects.value(qs(row.oid()),tr("说明未读取"));auto *m=new QTableWidgetItem(subject);m->setToolTip(subject);rows->setItem(i,2,m);rows->setItem(i,3,new QTableWidgetItem(qs(row.oid())==blocker?tr("阻塞"):valid?tr("候选重放（未执行）"):tr("不可执行")));}rl->addWidget(rows,1);
    auto *impact=label(tr("现有引用旧值：打开时 HEAD %1。新值：未生成。目标引用：未指定写入。") .arg(qs(repo_.head_oid())),"info");impact->setObjectName("replayRefImpact");impact->setMinimumHeight(76);rl->addWidget(impact);split->addWidget(results);split->setSizes({390,770});split->setStretchFactor(1,1);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *again=buttons->addButton(tr("重新选择范围"),QDialogButtonBox::ActionRole);auto *copy=buttons->addButton(tr("复制只读范围摘要"),QDialogButtonBox::ActionRole);copy->setEnabled(valid);auto *native=buttons->addButton(tr("运行独立私有 replay 计划"),QDialogButtonBox::ActionRole);native->setObjectName("replayNativePreview");native->setEnabled(nativeCap);auto *apply=buttons->addButton(tr("应用引用更新（未开放）"),QDialogButtonBox::ActionRole);apply->setObjectName("replayApplyBlocked");apply->setEnabled(false);v->addWidget(buttons);
    connect(copy,&QPushButton::clicked,&d,[&]{if(!valid||generation_!=gen)return;QStringList original;for(int i=0;i<rows->rowCount();++i)original<<rows->item(i,1)->text();QApplication::clipboard()->setText(tr("只读范围摘要，不是命令。\n新基点 %1\n原始顺序：\n%2\n未生成新对象或引用更新。") .arg(qs(state.onto),original.join('\n')));});
    bool useNative=false;connect(native,&QPushButton::clicked,&d,[&]{if(native->isEnabled()){useNative=true;d.accept();}});connect(again,&QPushButton::clicked,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);
    if(d.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=state.tree||pages_->currentWidget()!=historyPage_)return;
    if(useNative&&nativeCap){gitdock::v1::Request request;auto*q=request.mutable_native_replay();q->set_tree_id(state.tree);q->set_start_oid(state.start);q->set_end_oid(state.end);q->set_onto_oid(state.onto);queue({Kind::NativeReplay,std::move(request)});}else startReplayPreview();
}

void MainWindow::showNativeHistorySplit(const gitdock::v1::NativeHistorySplit &r){
    const auto &q=r.selection();const size_t len=repo_.object_format()=="sha256"?64:40;
    QSet<QByteArray> chosen,first,second;for(const auto&p:q.selected_paths())chosen.insert(QByteArray::fromStdString(p));for(const auto&p:r.first_paths())first.insert(QByteArray::fromStdString(p));for(const auto&p:r.second_paths())second.insert(QByteArray::fromStdString(p));
    if(q.tree_id()!=repo_.tree_id()||q.commit_oid()!=repo_.head_oid()||r.observed_source_ref()!=repo_.head_ref()||!r.source_unchanged()||!r.private_refs_unchanged()||!r.ephemeral_objects()||!historyPlanOid(r.source_snapshot_sha256(),64)||
       !historyPlanOid(r.parent_oid(),len)||!historyPlanOid(r.first_oid(),len)||!historyPlanOid(r.second_oid(),len)||!historyPlanOid(r.first_tree_oid(),len)||!historyPlanOid(r.second_tree_oid(),len)||r.first_oid()==r.second_oid()||r.printed_ref()!="HEAD"||r.printed_old_oid()!=q.commit_oid()||r.printed_new_oid()!=r.second_oid()||chosen.isEmpty()||chosen!=first||second.isEmpty()||first.size()!=r.first_paths_size()||second.size()!=r.second_paths_size()||first.intersects(second)){
        offline(tr("私有拆分预演结果与精确输入不一致"));return;
    }
    QDialog d(this);d.setWindowTitle(tr("私有 Git 拆分 dry-run 已核验"));d.resize(1180,680);auto *l=column(&d,16);l->addWidget(label(tr("实际私有拆分结果 · 仅预演"),"title"));
    auto *notice=label(tr("完整有界源快照与私有引用前后相同。所列对象由独立临时 Git 库实际生成并验证；随后丢弃，不能在源仓库打开，也不是执行凭证。\n源快照 SHA-256：%1") .arg(qs(r.source_snapshot_sha256())),"info");notice->setObjectName("nativeSplitSourceSeal");notice->setMinimumHeight(76);l->addWidget(notice);
    auto *ids=label(tr("第 1 个临时提交：%1\n树：%2\n第 2 个临时提交：%3\n树：%4\n固定原父级：%5") .arg(qs(r.first_oid()),qs(r.first_tree_oid()),qs(r.second_oid()),qs(r.second_tree_oid()),qs(r.parent_oid())),"info");ids->setObjectName("nativeSplitGeneratedIds");ids->setMinimumHeight(120);l->addWidget(ids);
    auto *paths=new QTableWidget(first.size()+second.size(),2);paths->setObjectName("nativeSplitVerifiedPaths");paths->setEditTriggers(QAbstractItemView::NoEditTriggers);paths->setHorizontalHeaderLabels({tr("真实分拆路径"),tr("已验证组")});paths->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);paths->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);paths->setWordWrap(true);paths->setTextElideMode(Qt::ElideNone);paths->verticalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);paths->verticalHeader()->setMaximumSectionSize(120);paths->verticalHeader()->hide();int row=0;
    for(const auto &p:r.first_paths()){auto *pathItem=new QTableWidgetItem(visiblePath(qs(p)));pathItem->setToolTip(pathItem->text());paths->setItem(row,0,pathItem);paths->setItem(row++,1,new QTableWidgetItem(tr("第 1 个实际临时提交")));}for(const auto&p:r.second_paths()){auto *pathItem=new QTableWidgetItem(visiblePath(qs(p)));pathItem->setToolTip(pathItem->text());paths->setItem(row,0,pathItem);paths->setItem(row++,1,new QTableWidgetItem(tr("第 2 个实际临时提交")));}l->addWidget(paths,1);
    auto *printed=label(tr("Git dry-run 实际打印（非命令）：私有 %1\n旧值 %2\n新值 %3\n源 HEAD 对应 %4，未移动。") .arg(qs(r.printed_ref()),qs(r.printed_old_oid()),qs(r.printed_new_oid()),qs(r.observed_source_ref())),"info");printed->setObjectName("nativeSplitPrintedRef");printed->setMinimumHeight(96);l->addWidget(printed);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *apply=buttons->addButton(tr("应用拆分（未开放）"),QDialogButtonBox::ActionRole);apply->setObjectName("nativeSplitWriteBlocked");apply->setEnabled(false);l->addWidget(buttons);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);d.exec();
}
void MainWindow::showNativeReplay(const gitdock::v1::NativeReplay &r){
    const auto &q=r.selection();const size_t len=repo_.object_format()=="sha256"?64:40;
    if(q.tree_id()!=repo_.tree_id()||q.end_oid()!=repo_.head_oid()||r.observed_source_ref()!=repo_.head_ref()||!r.source_unchanged()||!r.private_refs_unchanged()||!r.ephemeral_objects()||!historyPlanOid(r.source_snapshot_sha256(),64)||r.printed_ref()!="refs/heads/gitdock-experimental-preview"||r.printed_old_oid()!=q.end_oid()||r.commits_size()<1||r.commits_size()>16){offline(tr("私有重放计划与精确输入不一致"));return;}
    QString previous=qs(q.onto_oid());QSet<QString> olds,news;
    for(const auto &c:r.commits()){const auto old=qs(c.original_oid()),generated=qs(c.generated_oid());if(!historyPlanOid(c.original_oid(),len)||!historyPlanOid(c.generated_oid(),len)||!historyPlanOid(c.generated_tree_oid(),len)||qs(c.generated_parent_oid())!=previous||olds.contains(old)||news.contains(generated)||old==generated){offline(tr("私有重放对象映射不一致"));return;}olds.insert(old);news.insert(generated);previous=generated;}
    if(r.commits(r.commits_size()-1).original_oid()!=q.end_oid()||previous!=qs(r.printed_new_oid())||olds.intersects(news)){offline(tr("私有重放打印新旧值不一致"));return;}
    QDialog d(this);d.setWindowTitle(tr("私有 Git replay 打印计划已核验"));d.resize(1250,700);auto *l=column(&d,16);l->addWidget(label(tr("实际私有重放 · 打印引用计划（不应用）"),"title"));
    auto *base=label(tr("固定新基点：%1\n原始范围 %2 → %3\n完整有界源快照和私有引用前后相同；生成对象与逐项三树结果独立核验。\n源快照 SHA-256：%4") .arg(qs(q.onto_oid()),qs(q.start_oid()),qs(q.end_oid()),qs(r.source_snapshot_sha256())),"info");base->setObjectName("nativeReplayVerifiedRange");base->setMinimumHeight(116);l->addWidget(base);
    auto *t=new QTableWidget(r.commits_size(),3);t->setObjectName("nativeReplayActualCommits");t->setEditTriggers(QAbstractItemView::NoEditTriggers);t->setHorizontalHeaderLabels({tr("原始提交"),tr("实际生成的临时提交"),tr("已核对临时树")});t->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);t->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);t->verticalHeader()->hide();for(int col=0;col<3;++col)t->setColumnWidth(col,std::max(335,t->fontMetrics().horizontalAdvance(QString(int(len),'a'))+36));
    for(int i=0;i<r.commits_size();++i){const auto &c=r.commits(i);const QStringList data{qs(c.original_oid()),qs(c.generated_oid()),qs(c.generated_tree_oid())};for(int col=0;col<data.size();++col){auto *item=new QTableWidgetItem(data[col]);item->setToolTip(data[col]);t->setItem(i,col,item);}}l->addWidget(t,1);
    auto *printed=label(tr("Git 实际打印（非命令）：私有 %1\n旧值 %2\n新值 %3\n源引用 %4 未移动。临时对象随后丢弃；不会自动应用输出。") .arg(qs(r.printed_ref()),qs(r.printed_old_oid()),qs(r.printed_new_oid()),qs(r.observed_source_ref())),"info");printed->setObjectName("nativeReplayPrintedRef");printed->setMinimumHeight(104);l->addWidget(printed);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Close,&d);auto *apply=buttons->addButton(tr("应用引用更新（未开放）"),QDialogButtonBox::ActionRole);apply->setObjectName("nativeReplayWriteBlocked");apply->setEnabled(false);l->addWidget(buttons);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);d.exec();
}
