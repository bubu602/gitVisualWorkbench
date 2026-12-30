// GD034: the same typed native read-only rule observation as the quick
// inspector, in a live workbench. No repository writes, drivers or filters.
namespace {
QString attributesPageValue(const gitdock::v1::LiveAttributeValue &v){
    if(v.native_state()=="unspecified")return QObject::tr("未指定");
    if(v.masked())return QObject::tr("敏感值已隐藏");
    if(v.native_state()=="native_set_token")return QObject::tr("set（原生）");
    if(v.native_state()=="native_unset_token")return QObject::tr("unset（原生）");
    return qs(v.value());
}
QString attributesPageMeaning(const QString &k){
    return k=="diff"?QObject::tr("差异显示驱动/二进制判断"):k=="text"||k=="binary"?QObject::tr("文本/二进制与行结束处理提示"):
        k=="eol"||k=="crlf"||k=="working-tree-encoding"?QObject::tr("字节、编码或换行转换提示"):
        k=="filter"?QObject::tr("清理/检出过滤器声明"):k=="merge"?QObject::tr("合并驱动声明"):
        k=="ident"?QObject::tr("标识展开声明"):QObject::tr("自定义属性；不推断行为");
}
bool attributesPageHex(const std::string &s,size_t width){return s.size()==width&&s.find_first_not_of("0123456789abcdef")==std::string::npos;}
bool attributesPageRuleProof(const gitdock::v1::LiveAttributeRule &v,const std::string &format){
    if((v.layer()!="index"&&v.layer()!="worktree"&&v.layer()!="local")||v.path().empty()||v.redacted_lines_size()>32)return false;
    for(const auto &line:v.redacted_lines())if(line.size()>700)return false;
    if(!v.present())return v.raw_sha256().empty()&&v.staged_blob_oid().empty()&&v.redacted_lines_size()==0&&!v.lines_truncated();
    const auto width=format=="sha256"?64u:format=="sha1"?40u:0u;
    return width&&attributesPageHex(v.raw_sha256(),64)&&(v.layer()=="index"?attributesPageHex(v.staged_blob_oid(),width):v.staged_blob_oid().empty());
}
QString attributesRuleIdentity(const gitdock::v1::LiveAttributeRule &r){
    return qs(r.layer())+QStringLiteral("\n")+qs(r.path());
}
}
void MainWindow::buildAttributesPage(){
    auto f=makeReadOnlyQueryFrame(pages_,tr("文件属性"),QStringLiteral("git check-attr"));attributesPage_=f.page;f.page->setObjectName("attributesPage");
    f.outer->setContentsMargins(14,10,14,10);f.outer->setSpacing(6);f.conditions->setSpacing(6);f.results->setSpacing(6);
    f.conditions->addWidget(label(tr("查询条件"),"section"));f.conditions->addWidget(label(tr("仓库相对路径（保持原始内容）")));
    attributesPath_=new QLineEdit;attributesPath_->setObjectName("attributesPagePath");attributesPath_->setPlaceholderText(tr("assets/demo.xlsx"));f.conditions->addWidget(attributesPath_);
    attributesStaged_=new QCheckBox(tr("仅检查暂存版本"));attributesStaged_->setObjectName("attributesPageStaged");f.conditions->addWidget(attributesStaged_);
    attributesConsent_=new QCheckBox(tr("仅本仓库规则（排除外部规则）"));attributesConsent_->setObjectName("attributesPageConsent");f.conditions->addWidget(attributesConsent_);
    f.conditions->addWidget(label(tr("实际观察索引与工作树属性；不运行过滤器、属性驱动或外部程序。"),"info"));
    attributesStatus_=label(tr("请选择路径并确认本地规则范围。"),"info");attributesStatus_->setObjectName("attributesPageStatus");f.conditions->addWidget(attributesStatus_);
    f.conditions->addWidget(label(tr("所选属性 · 脱敏显示"),"section"));
    attributesSelected_=label(tr("未选择。"));attributesSelected_->setObjectName("attributesPageSelected");f.conditions->addWidget(attributesSelected_);f.conditions->addStretch();
    f.results->addWidget(label(tr("有效属性 · 原生观察"),"section"));attributesSummary_=label(tr("尚未查询"));attributesSummary_->setObjectName("attributesPageSummary");f.results->addWidget(attributesSummary_);
    attributesViews_=new QStackedWidget;f.results->addWidget(attributesViews_,1);
    attributesTableView_=new QWidget;auto *tableLayout=column(attributesTableView_,0);tableLayout->setSpacing(6);
    attributesSpecified_=new QCheckBox(tr("仅查看已指定属性"));attributesSpecified_->setObjectName("attributesPageSpecified");tableLayout->addWidget(attributesSpecified_);
    attributesRows_=new QTableWidget(0,4);attributesRows_->setObjectName("attributesPageRows");
    attributesRows_->setHorizontalHeaderLabels({tr("属性"),tr("索引显示值"),tr("工作树显示值"),tr("影响解释")});
    attributesRows_->setEditTriggers(QAbstractItemView::NoEditTriggers);attributesRows_->setSelectionBehavior(QAbstractItemView::SelectRows);attributesRows_->setSelectionMode(QAbstractItemView::SingleSelection);reviewPathTable(attributesRows_);
    auto *header=attributesRows_->horizontalHeader();for(int i=0;i<3;++i)header->setSectionResizeMode(i,QHeaderView::Interactive);header->setStretchLastSection(true);
    attributesRows_->setColumnWidth(0,100);attributesRows_->setColumnWidth(1,100);attributesRows_->setColumnWidth(2,110);tableLayout->addWidget(attributesRows_,1);
    attributesViews_->addWidget(attributesTableView_);
    attributesRulePanel_=new QWidget;auto *ruleLayout=column(attributesRulePanel_,0);ruleLayout->setSpacing(6);
    ruleLayout->addWidget(label(tr("实际规则来源 · 只读"),"section"));
    attributesSource_=new QComboBox;attributesSource_->setObjectName("attributesPageRuleSource");attributesSource_->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);attributesSource_->setMinimumContentsLength(12);ruleLayout->addWidget(attributesSource_);
    // The narrow real result pane is scrollable and too short to keep two
    // identifier rows and their actions visible under the rule selector.
    // Bind a full workbench-width proof area outside that scrolling pane:
    // same selected typed record, not a second query or duplicated receipt.
    attributesRuleProofPanel_=new QWidget(f.page);attributesRuleProofPanel_->setObjectName("attributesRuleProofPanel");
    auto *proofLayout=new QGridLayout(attributesRuleProofPanel_);proofLayout->setContentsMargins(0,0,0,0);proofLayout->setSpacing(5);proofLayout->setColumnStretch(1,1);
    attributesRuleProofPanel_->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);
    f.outer->insertWidget(f.outer->indexOf(f.split)+1,attributesRuleProofPanel_);
    auto exact=[&](const QString &title,const char *name,const char *copyName,QLineEdit *&field,QPushButton *&copy){
        const int row=proofLayout->count()/3;
        auto *caption=label(title);caption->setTextFormat(Qt::PlainText);proofLayout->addWidget(caption,row,0);
        field=new QLineEdit;field->setObjectName(name);field->setAccessibleName(title);field->setReadOnly(true);field->setMinimumWidth(0);field->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Fixed);
        auto font=QFontDatabase::systemFont(QFontDatabase::FixedFont);font.setPointSize(10);field->setFont(font);proofLayout->addWidget(field,row,1);
        copy=button(tr("复制"));copy->setObjectName(copyName);copy->setAccessibleName(tr("复制完整%1").arg(title));proofLayout->addWidget(copy,row,2);
    };
    exact(tr("规则 SHA-256"),"attributesPageRuleDigest","attributesPageCopyDigest",attributesDigest_,attributesDigestCopy_);
    exact(tr("索引 blob ID"),"attributesPageRuleBlob","attributesPageCopyBlob",attributesBlob_,attributesBlobCopy_);
    attributesRuleProofPanel_->hide();
    attributesRuleText_=new QPlainTextEdit;attributesRuleText_->setObjectName("attributesPageRuleText");attributesRuleText_->setReadOnly(true);ruleLayout->addWidget(attributesRuleText_,1);
    attributesViews_->addWidget(attributesRulePanel_);
    attributesRawText_=new QPlainTextEdit;attributesRawText_->setObjectName("attributesPageRawText");attributesRawText_->setReadOnly(true);attributesViews_->addWidget(attributesRawText_);
    attributesViews_->setCurrentWidget(attributesTableView_);
    auto *buttons=f.resultActions;attributesRaw_=button(tr("原始输出（脱敏）"));attributesRaw_->setObjectName("attributesPageRaw");buttons->addWidget(attributesRaw_);buttons->addStretch();
    attributesRules_=button(tr("查看属性规则"));attributesRules_->setObjectName("attributesPageRules");buttons->addWidget(attributesRules_);
    auto *command=commandPreviewLabel(QStringLiteral("git check-attr · local only"),"attributesPageCommand");command->setMinimumHeight(24);auto *commandPane=commandPreviewPane(command,"attributesPageCommandScroll");commandPane->setMaximumHeight(command->fontMetrics().lineSpacing()*2+20);f.actions->addWidget(commandPane,1);
    attributesClose_=button(tr("返回历史"));attributesClose_->setObjectName("attributesPageClose");f.actions->addWidget(attributesClose_);
    attributesRun_=button(tr("检查属性"),true);attributesRun_->setObjectName("attributesPageRun");f.actions->addWidget(attributesRun_);
    if(auto *split=f.page->findChild<QSplitter*>("readOnlyQuerySplit"))split->setSizes({320,520});
    pages_->addWidget(f.page);
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))new ObjectQueryNavReveal(scroll,attributesPageNav_,pages_,f.page);
    const auto inputChanged=[this]{
        if(attributesUpdating_||pages_->currentWidget()!=attributesPage_)return;
        // Any edited path or layer retires the old request before a nested
        // result delivery, including a pending replacement of this page.
        if(attributesPending_){
            if(pending_&&pending_->kind==Kind::LiveAttributesPage)pending_.reset();
            ++generation_;attributesPending_.reset();
            if(active_&&active_->kind==Kind::LiveAttributesPage&&!pending_)cancelActive();
        }
        {QSignalBlocker b(attributesConsent_);attributesConsent_->setChecked(false);}
        clearAttributesPageResult();attributesStatus_->setText(tr("选择已变化；请重新确认本地规则范围。"));if(!active_&&!pending_&&pages_->currentWidget()==attributesPage_)setStatus(attributesStatus_->text());updateAttributesPage();
    };
    connect(attributesPath_,&QLineEdit::textChanged,this,inputChanged);connect(attributesStaged_,&QCheckBox::toggled,this,inputChanged);
    connect(attributesConsent_,&QCheckBox::toggled,this,[this](bool checked){if(attributesUpdating_)return;if(!checked){if(attributesPending_){if(pending_&&pending_->kind==Kind::LiveAttributesPage)pending_.reset();++generation_;attributesPending_.reset();if(active_&&active_->kind==Kind::LiveAttributesPage&&!pending_)cancelActive();}clearAttributesPageResult();attributesStatus_->setText(tr("请确认本地规则范围。"));if(!active_&&!pending_&&pages_->currentWidget()==attributesPage_)setStatus(attributesStatus_->text());}updateAttributesPage();});
    connect(attributesRun_,&QPushButton::clicked,this,[this]{
        updateAttributesPage();if(!attributesRun_->isEnabled())return;
        gitdock::v1::LiveAttributesQuery q;q.set_tree_id(attributesTree_);q.set_path(utf8(attributesPath_->text()));q.set_staged_only(attributesStaged_->isChecked());q.set_explicitly_local_rules_only(true);
        clearAttributesPageResult();attributesPending_=q;attributesGeneration_=generation_+1;attributesStatus_->setText(tr("正在观察所选本地属性…"));
        gitdock::v1::Request request;*request.mutable_live_attributes()=q;queue({Kind::LiveAttributesPage,std::move(request)});
    });
    connect(attributesRows_,&QTableWidget::itemSelectionChanged,this,&MainWindow::updateAttributesPage);
    connect(attributesRows_,&QTableWidget::currentCellChanged,this,&MainWindow::updateAttributesPage);
    connect(attributesSpecified_,&QCheckBox::toggled,this,&MainWindow::updateAttributesPage);
    connect(attributesRules_,&QPushButton::clicked,this,[this]{
        if(!attributesPageCurrent()||!attributesRules_->isEnabled())return;
        attributesViews_->setCurrentWidget(attributesViews_->currentWidget()==attributesRulePanel_?attributesTableView_:attributesRulePanel_);updateAttributesPageRule();updateAttributesPage();
        if(attributesViews_->currentWidget()==attributesRulePanel_)QTimer::singleShot(0,this,[this]{
            if(!attributesPageCurrent()||attributesViews_->currentWidget()!=attributesRulePanel_)return;
            if(auto *split=attributesPage_->findChild<QSplitter*>("readOnlyQuerySplit"))
                if(auto *scroll=qobject_cast<QScrollArea*>(split->widget(1)))scroll->ensureWidgetVisible(attributesSource_,0,4);
        });
    });
    connect(attributesRaw_,&QPushButton::clicked,this,[this]{
        if(!attributesPageCurrent()||!attributesRaw_->isEnabled())return;
        attributesViews_->setCurrentWidget(attributesViews_->currentWidget()==attributesRawText_?attributesTableView_:attributesRawText_);updateAttributesPage();
    });
    connect(attributesSource_,qOverload<int>(&QComboBox::currentIndexChanged),this,&MainWindow::updateAttributesPageRule);
    connect(attributesDigestCopy_,&QPushButton::clicked,this,[this]{updateAttributesPageRule();if(attributesPageCurrent()&&attributesDigestCopy_->isEnabled())QApplication::clipboard()->setText(attributesDigest_->text());});
    connect(attributesBlobCopy_,&QPushButton::clicked,this,[this]{updateAttributesPageRule();if(attributesPageCurrent()&&attributesBlobCopy_->isEnabled())QApplication::clipboard()->setText(attributesBlob_->text());});
    connect(attributesClose_,&QPushButton::clicked,this,[this]{if(hasRepo_)pages_->setCurrentWidget(historyPage_);});
    connect(pages_,&QStackedWidget::currentChanged,this,[this]{if(pages_->currentWidget()!=attributesPage_)retireAttributesPage();updateAttributesPage();});
    updateAttributesPage();
}
void MainWindow::clearAttributesPageResult(){
    if(!attributesPage_)return;
    attributesResult_.reset();
    const QSignalBlocker a(attributesRows_),b(attributesSource_),c(attributesSpecified_);
    attributesRows_->setRowCount(0);attributesSource_->clear();attributesSpecified_->setChecked(false);
    attributesRawText_->clear();attributesRuleText_->clear();attributesDigest_->clear();attributesBlob_->clear();
    for(auto *field:{attributesDigest_,attributesBlob_}){field->setToolTip({});field->setAccessibleDescription({});}
    attributesDigestCopy_->setEnabled(false);attributesBlobCopy_->setEnabled(false);attributesRuleProofPanel_->hide();
    attributesSelected_->setText(tr("未选择。"));attributesSummary_->setText(tr("尚未查询"));attributesViews_->setCurrentWidget(attributesTableView_);
}
void MainWindow::retireAttributesPage(){
    if(!attributesPage_||attributesTree_.empty())return;
    attributesTree_.clear();attributesPending_.reset();attributesGeneration_=0;
    if(pending_&&pending_->kind==Kind::LiveAttributesPage){pending_.reset();++generation_;}
    if(active_&&active_->kind==Kind::LiveAttributesPage&&!pending_){++generation_;cancelActive();}
    clearAttributesPageResult();
    const QSignalBlocker a(attributesPath_),b(attributesStaged_),c(attributesConsent_);attributesPath_->clear();attributesStaged_->setChecked(false);attributesConsent_->setChecked(false);
}
void MainWindow::openAttributesPage(){
    if(!hasRepo_||repo_.bare()||active_||pending_||pages_->currentWidget()==attributesPage_)return;
    leavePreview();retireAttributesPage();attributesTree_=repo_.tree_id();
    attributesStatus_->setText(tr("请选择路径并确认本地规则范围。"));pages_->setCurrentWidget(attributesPage_);setStatus(attributesStatus_->text());
    if(auto *scroll=findChild<QScrollArea*>("sidebarScroll"))scroll->ensureWidgetVisible(attributesPageNav_,0,6);
    attributesPath_->setFocus();updateAttributesPage();
}
bool MainWindow::attributesPageCurrent() const{
    return attributesResult_&&hasRepo_&&!active_&&!pending_&&core_.ready()&&pages_->currentWidget()==attributesPage_&&
        attributesGeneration_==generation_&&attributesTree_==repo_.tree_id()&&attributesResult_->selection().tree_id()==attributesTree_&&
        attributesResult_->head_oid()==repo_.head_oid()&&attributesConsent_->isChecked()&&attributesResult_->selection().path()==utf8(attributesPath_->text())&&attributesResult_->selection().staged_only()==attributesStaged_->isChecked();
}
void MainWindow::updateAttributesPage(){
    if(!attributesPage_||attributesUpdating_)return;QScopedValueRollback<bool> guard(attributesUpdating_,true);
    attributesPageNav_->setEnabled(hasRepo_&&!repo_.bare()&&!active_&&!pending_);
    const bool visible=pages_->currentWidget()==attributesPage_;
    if(!visible)return;
    const bool scoped=hasRepo_&&!repo_.bare()&&core_.ready()&&!attributesTree_.empty()&&repo_.tree_id()==attributesTree_;
    if(!scoped){retireAttributesPage();attributesStatus_->setText(tr("仓库范围已失效；请返回后重新打开。"));}
    if(attributesPending_&&attributesGeneration_!=generation_){attributesPending_.reset();const QSignalBlocker block(attributesConsent_);attributesConsent_->setChecked(false);attributesStatus_->setText(tr("旧查询已失效，请重新确认。"));}
    if(attributesResult_&&!attributesPageCurrent()){clearAttributesPageResult();const QSignalBlocker block(attributesConsent_);attributesConsent_->setChecked(false);attributesStatus_->setText(tr("旧查询已失效，请重新查询。"));}
    const bool editable=scoped&&(!active_||active_->kind==Kind::LiveAttributesPage)&&(!pending_||pending_->kind==Kind::LiveAttributesPage);
    attributesPath_->setEnabled(editable);attributesStaged_->setEnabled(editable);attributesConsent_->setEnabled(editable);
    attributesRun_->setEnabled(editable&&!attributesPending_&&attributesConsent_->isChecked()&&!attributesPath_->text().trimmed().isEmpty());
    const bool ready=attributesPageCurrent();attributesSpecified_->setEnabled(ready);attributesRaw_->setEnabled(ready);
    attributesRules_->setEnabled(ready&&attributesResult_->rule_sources_size()>0);
    attributesRules_->setText(attributesViews_->currentWidget()==attributesRulePanel_?tr("返回属性列表"):tr("查看属性规则"));
    attributesRaw_->setText(attributesViews_->currentWidget()==attributesRawText_?tr("返回属性列表"):tr("原始输出（脱敏）"));
    if(ready){
        const QSignalBlocker block(attributesRows_);int visibleRows=0;
        for(int i=0;i<attributesRows_->rowCount();++i){const bool hide=attributesSpecified_->isChecked()&&!attributesRows_->item(i,0)->data(Qt::UserRole).toBool();attributesRows_->setRowHidden(i,hide);visibleRows+=!hide;}
        const auto picked=attributesRows_->selectionModel()->selectedRows(0);const int i=attributesRows_->currentRow();
        const bool selected=picked.size()==1&&picked.front().row()==i&&i>=0&&i<attributesRows_->rowCount()&&!attributesRows_->isRowHidden(i);
        if(!selected)attributesRows_->clearSelection();
        attributesSelected_->setText(selected?tr("%1\n索引：%2\n工作树：%3\n%4").arg(attributesRows_->item(i,0)->text(),attributesRows_->item(i,1)->text(),attributesRows_->item(i,2)->text(),attributesRows_->item(i,3)->text()):tr("未选择。"));
        const auto &v=*attributesResult_;attributesSummary_->setText(tr("显示 %1 / %2 项 · %3").arg(visibleRows).arg(attributesRows_->rowCount()).arg(v.worktree_checked()?tr("索引 / 工作树"):tr("仅索引；工作树未检查"))+
            (v.staged_specified()==0&&(!v.worktree_checked()||v.working_specified()==0)?tr("；没有适用属性，不能推断一定是文本。"):QString()));
    }
    updateAttributesPageRule();
}
void MainWindow::showAttributesPage(const gitdock::v1::LiveAttributesResult &v){
    if(!attributesPending_||attributesGeneration_!=generation_||v.selection().SerializeAsString()!=attributesPending_->SerializeAsString()||v.selection().tree_id()!=attributesTree_||
       v.selection().path()!=utf8(attributesPath_->text())||v.selection().staged_only()!=attributesStaged_->isChecked()||!attributesConsent_->isChecked())return;
    const auto validLayer=[](const auto &list,uint32_t specified){
        QSet<QString> names;uint32_t count=0;
        for(const auto &row:list){const auto name=qs(row.name());const auto &state=row.native_state();
            if(name.isEmpty()||names.contains(name)||row.masked()!=(state=="masked"))return false;
            names.insert(name);
            if(state=="unspecified"){if(row.value()!="unspecified")return false;}
            else {++count;if(state=="native_set_token"){if(row.value()!="set")return false;}
                else if(state=="native_unset_token"){if(row.value()!="unset")return false;}
                else if(state!="masked"&&state!="value")return false;}
        }
        return count==specified;
    };
    if(!validLayer(v.staged(),v.staged_specified())||!validLayer(v.working(),v.working_specified())){
        attributesPending_.reset();clearAttributesPageResult();attributesStatus_->setText(tr("属性观察标识或状态不一致；未显示旧值，请重新查询。"));if(!active_&&!pending_)setStatus(attributesStatus_->text());const QSignalBlocker block(attributesConsent_);attributesConsent_->setChecked(false);updateAttributesPage();return;
    }
    attributesPending_.reset();clearAttributesPageResult();attributesResult_=v;
    QMap<QString,QString> index,working;QSet<QString> names,specified;QStringList raw;
    auto consume=[&](const auto &list,QMap<QString,QString>&layer,const QString &name){
        for(const auto &row:list){const auto n=qs(row.name()),value=attributesPageValue(row);names.insert(n);layer[n]=value;if(row.native_state()!="unspecified")specified.insert(n);raw<<tr("%1 | %2 | %3 | %4").arg(name,qs(v.selection().path()),n,value);}
    };
    consume(v.staged(),index,tr("索引"));consume(v.working(),working,tr("工作树"));
    auto keys=names.values();keys.sort();{const QSignalBlocker a(attributesRows_),b(attributesSource_);
    attributesRows_->setRowCount(keys.size());for(int i=0;i<keys.size();++i){const auto k=keys[i];const QStringList cells{k,index.value(k,tr("未指定")),v.worktree_checked()?working.value(k,tr("未指定")):tr("未检查"),attributesPageMeaning(k)};
        for(int j=0;j<cells.size();++j){auto *item=new QTableWidgetItem(cells[j]);item->setToolTip(QStringLiteral("<qt>%1</qt>").arg(visiblePath(cells[j]).toHtmlEscaped()));item->setData(Qt::AccessibleTextRole,cells[j]);if(j==0)item->setData(Qt::UserRole,specified.contains(k));attributesRows_->setItem(i,j,item);}}
    for(int i=0;i<v.rule_sources_size();++i){const auto &r=v.rule_sources(i);const auto name=tr("%1 · %2 · %3").arg(qs(r.path()),qs(r.layer()),r.present()?tr("已观察"):tr("缺失"));
        attributesSource_->addItem(name,i);attributesSource_->setItemData(i,attributesRuleIdentity(r),Qt::UserRole+1);attributesSource_->setItemData(i,QStringLiteral("<qt>%1</qt>").arg(visiblePath(name).toHtmlEscaped()),Qt::ToolTipRole);}
    }
    attributesRawText_->setPlainText(raw.join("\n"));
    attributesStatus_->setText(tr("实际本地观察完成；源已复核不变，未运行驱动或过滤器。"));if(!active_&&!pending_)setStatus(attributesStatus_->text());updateAttributesPage();
}
void MainWindow::updateAttributesPageRule(){
    if(!attributesPage_)return;
    const auto setField=[](QLineEdit *field,const QString &value){field->setText(value);field->setCursorPosition(0);field->setAccessibleDescription(value);field->setToolTip(QStringLiteral("<qt>%1</qt>").arg(value.toHtmlEscaped()));};
    const int i=attributesSource_->currentIndex();
    const bool inspecting=attributesPageCurrent()&&attributesViews_->currentWidget()==attributesRulePanel_;attributesRuleProofPanel_->setVisible(inspecting);
    bool valid=inspecting&&i>=0&&i<attributesResult_->rule_sources_size()&&attributesSource_->currentData().isValid()&&attributesSource_->currentData().toInt()==i;
    if(valid){const auto &r=attributesResult_->rule_sources(i);const auto identity=attributesRuleIdentity(r);int matches=0;for(const auto &other:attributesResult_->rule_sources())if(attributesRuleIdentity(other)==identity)++matches;
        valid=matches==1&&attributesSource_->currentData(Qt::UserRole+1).toString()==identity&&attributesPageRuleProof(r,repo_.object_format());}
    if(!valid){setField(attributesDigest_,{});setField(attributesBlob_,{});attributesRuleText_->clear();attributesDigestCopy_->setEnabled(false);attributesBlobCopy_->setEnabled(false);return;}
    const auto &r=attributesResult_->rule_sources(i);setField(attributesDigest_,r.present()?qs(r.raw_sha256()):QString());setField(attributesBlob_,r.present()?qs(r.staged_blob_oid()):QString());
    attributesDigestCopy_->setEnabled(r.present()&&!attributesDigest_->text().isEmpty());attributesBlobCopy_->setEnabled(r.present()&&!attributesBlob_->text().isEmpty());
    QString text=tr("%1 · %2 · %3").arg(qs(r.path()),qs(r.layer()),r.present()?tr("已观察"):tr("缺失"));for(const auto &line:r.redacted_lines())text+="\n"+qs(line);if(r.lines_truncated())text+="\n"+tr("（仅显示有界行摘录）");
    if(attributesRuleText_->toPlainText()!=text)attributesRuleText_->setPlainText(text);
}
