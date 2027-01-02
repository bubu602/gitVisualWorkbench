#include <QPointer>
// GD-125: one captured statistics result, presentation-only unit changes.
void MainWindow::showMaintenanceSpace(const gitdock::v1::MaintenanceSpace &space){
    const auto pruneGeneration=generation_,pruneNavigation=maintenancePruneNavigation_;
    QDialog dialog(this);dialog.setWindowTitle(tr("对象空间统计（只读）"));dialog.resize(980,620);
    auto *outer=column(&dialog,14);outer->setSpacing(8);outer->addWidget(label(tr("维护与诊断 / GD-125"),"section"));
    // Keep the captured object-space summary as the dominant surface. The
    // former vertical stack of nine secondary actions consumed the complete
    // result viewport, even when all four actual statistics were available.
    auto *body=new QHBoxLayout;outer->addLayout(body,1);
    auto *left=new QWidget;auto *l=column(left,8);l->setSpacing(6);body->addWidget(left,2);
    l->addWidget(label(tr("查询条件"),"section"));
    auto *location=label(tr("统计位置：%1/objects").arg(visiblePath(qs(repo_.common_dir()))));location->setToolTip(location->text());l->addWidget(location);
    l->addWidget(label(tr("单位")));auto *units=new QComboBox;units->setObjectName("spaceUnits");units->setAccessibleName(tr("空间统计单位"));
    units->addItems({tr("自动换算"),tr("字节"),tr("KiB"),tr("MiB")});l->addWidget(units);
    auto *packs=new QCheckBox(tr("显示包文件统计"));packs->setObjectName("maintenanceSpaceShowPacks");packs->setChecked(true);l->addWidget(packs);
    auto *loose=new QCheckBox(tr("只显示松散对象"));loose->setObjectName("maintenanceSpaceLooseOnly");l->addWidget(loose);
    l->addWidget(label(tr("文件逻辑字节；不等于磁盘分配空间。共享及间接对象目录不支持。仅在 64 MiB / 10000 文件以内读取独立副本。"),"info"));l->addStretch();
    auto *right=new QWidget;auto *r=column(right,8);r->setSpacing(6);body->addWidget(right,3);
    r->addWidget(label(tr("空间使用"),"section"));
    auto *table=new QTableWidget(4,3);table->setObjectName("maintenanceSpaceRows");table->setAccessibleName(tr("对象空间统计结果"));r->addWidget(table,1);
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setSelectionBehavior(QAbstractItemView::SelectRows);table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->setHorizontalHeaderLabels({tr("类别"),tr("数量"),tr("占用")});reviewPathTable(table);
    table->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);table->horizontalHeader()->setSectionResizeMode(1,QHeaderView::ResizeToContents);table->horizontalHeader()->setSectionResizeMode(2,QHeaderView::Stretch);
    table->verticalHeader()->setSectionResizeMode(QHeaderView::Fixed);
    table->ensurePolished();table->horizontalHeader()->ensurePolished();
    table->setMinimumHeight(table->horizontalHeader()->sizeHint().height()+4*table->verticalHeader()->defaultSectionSize()+2*table->frameWidth()+table->horizontalScrollBar()->sizeHint().height()+4);
    auto *resultActions=new QHBoxLayout;resultActions->addStretch();r->addLayout(resultActions);
    auto *copyStats=button(tr("复制所选统计行（精确字节）"));copyStats->setObjectName("maintenanceSpaceCopyRow");copyStats->setEnabled(false);resultActions->addWidget(copyStats);
    // One bounded, accessible pack selector row; both real selected-pack
    // actions remain direct buttons. Exact ID remains available through the
    // item's tooltip and explicit copy, including SHA-256 names.
    auto *selectedPackRow=new QHBoxLayout;selectedPackRow->setSpacing(6);outer->addLayout(selectedPackRow);
    selectedPackRow->addWidget(label(tr("包索引")));auto *packList=new QComboBox;packList->setObjectName("maintenancePackList");packList->setAccessibleName(tr("选择完整包索引标识"));
    packList->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);packList->setMinimumContentsLength(15);packList->setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Preferred);
    for(const auto &id:space.pack_ids()){const auto name="pack-"+qs(id)+".idx";packList->addItem(name,qs(id));packList->setItemData(packList->count()-1,name,Qt::ToolTipRole);}
    selectedPackRow->addWidget(packList,1);
    auto *copyPack=button(tr("复制包标识"));copyPack->setObjectName("maintenanceSpaceCopyPack");selectedPackRow->addWidget(copyPack);
    auto *verify=button(tr("校验所选包"));verify->setEnabled(packList->count()>0);selectedPackRow->addWidget(verify);
    auto *index=button(tr("读取所选包索引"));index->setEnabled(packList->count()>0);selectedPackRow->addWidget(index);
    auto syncPack=[packList,copyPack]{const bool present=packList->currentIndex()>=0&&!packList->currentData().toString().isEmpty();copyPack->setEnabled(present);packList->setToolTip(present?packList->currentText():QObject::tr("没有已统计的包索引"));};
    syncPack();connect(packList,&QComboBox::currentIndexChanged,&dialog,[syncPack](int){syncPack();});
    connect(copyPack,&QPushButton::clicked,&dialog,[packList,copyPack]{if(copyPack->isEnabled())QApplication::clipboard()->setText(packList->currentData().toString());});
    outer->addWidget(label(tr("关联诊断（只读或独立副本模拟）"),"section"));auto *diagnostics=new QGridLayout;diagnostics->setHorizontalSpacing(6);diagnostics->setVerticalSpacing(5);outer->addLayout(diagnostics);
    auto *prune=button(tr("清理已打包副本（仅预览）"));auto *bindPrune=new QCheckBox(tr("绑定副本预演以复核当前输入"));bindPrune->setObjectName("maintenancePruneBindObservation");bindPrune->setChecked(false);auto *graph=button(tr("验证提交图索引"));auto *midx=button(tr("验证多包索引"));
    auto *integrity=button(tr("仓库完整性（限定范围）"));auto *repack=button(tr("重新打包（独立副本模拟）"));auto *packRefs=button(tr("打包引用（独立副本模拟）"));
    const QList<QPushButton*> related{prune,graph,midx,integrity,repack,packRefs};
    for(int i=0;i<related.size();++i){auto *b=related[i];b->setToolTip(b->text());b->setAccessibleName(b->text());diagnostics->addWidget(b,i/3,i%3);diagnostics->setColumnStretch(i%3,1);}
    diagnostics->addWidget(bindPrune,2,0,1,3);
    // Expanding existing redacted counters does not execute another command.
    // Keep the exact values available for keyboard selection even when units
    // display a rounded number. The primary table keeps its four-row minimum.
    auto *output=new QTextEdit;output->setObjectName("maintenanceSpaceRawStats");output->setReadOnly(true);output->setAccessibleName(tr("已脱敏原统计输出"));
    output->setMinimumHeight(output->fontMetrics().lineSpacing()*4+18);output->setMaximumHeight(output->minimumHeight()+10);output->hide();outer->addWidget(output);
    auto *footer=new QHBoxLayout;outer->addLayout(footer);footer->addStretch();
    auto *raw=button(tr("原始输出（脱敏统计）"));raw->setObjectName("maintenanceSpaceRawToggle");footer->addWidget(raw);
    auto *refresh=button(tr("刷新空间统计"),true);footer->addWidget(refresh);
    connect(raw,&QPushButton::clicked,&dialog,[output,&space]{
        output->setPlainText(QString("count: %1\nin-pack: %2\npacks: %3\nprune-packable: %4").arg(space.loose_count()).arg(space.packed_count()).arg(space.pack_count()).arg(space.prune_packable()));output->setVisible(!output->isVisible());
    });
    auto format=[units](qulonglong n){int u=units->currentIndex();if(u==0)u=n>=1048576?3:n>=1024?2:1;
        if(u==1)return QString::number(n)+" B";const auto value=double(n)/(u==2?1024:1048576);const auto rendered=QString::number(value,'f',2);return (n>0&&rendered=="0.00"?QString("<0.01"):rendered)+(u==2?" KiB":" MiB");};
    auto syncSelected=[table,copyStats]{const int row=table->currentRow();copyStats->setEnabled(row>=0&&!table->isRowHidden(row)&&table->item(row,2)&&!table->item(row,2)->data(Qt::UserRole).toString().isEmpty());};
    connect(table,&QTableWidget::currentCellChanged,&dialog,[syncSelected](int,int,int,int){syncSelected();});
    connect(copyStats,&QPushButton::clicked,&dialog,[table,copyStats]{const int row=table->currentRow();if(copyStats->isEnabled()&&row>=0&&table->item(row,2))QApplication::clipboard()->setText(table->item(row,2)->data(Qt::UserRole).toString());});
    auto render=[table,packs,loose,format,syncSelected,&space]{
        const QStringList classes={QObject::tr("已打包对象"),QObject::tr("松散对象"),QObject::tr("包文件（含索引）"),QObject::tr("无效文件")};
        const QStringList counts={QString::number(space.packed_count()),QString::number(space.loose_count()),QString::number(space.pack_count()),"0"};
        const QStringList sizes={format(space.pack_bytes()),format(space.loose_bytes()),QObject::tr("已统计"),format(0)};
        const QList<qulonglong> exact{space.pack_bytes(),space.loose_bytes(),space.pack_bytes(),0};
        for(int i=0;i<4;++i){auto *category=new QTableWidgetItem(classes[i]);category->setToolTip(classes[i]);table->setItem(i,0,category);
            auto *count=new QTableWidgetItem(counts[i]);count->setToolTip(counts[i]);table->setItem(i,1,count);
            auto *size=new QTableWidgetItem(sizes[i]);const auto bytes=QString::number(exact[i])+" B";
            const auto detail=i==2?QObject::tr("%1（已计入已打包对象空间，不能重复相加）").arg(bytes):bytes;
            size->setToolTip(detail);size->setData(Qt::UserRole,classes[i]+"\t"+counts[i]+"\t"+detail);table->setItem(i,2,size);
            table->setRowHidden(i,(i==0||i==2)&&(!packs->isChecked()||loose->isChecked())||(i==3&&loose->isChecked()));}
        if(table->currentRow()>=0&&table->isRowHidden(table->currentRow())){table->clearSelection();table->setCurrentCell(-1,-1);}syncSelected();
    };
    connect(units,&QComboBox::currentIndexChanged,&dialog,[render](int){render();});
    connect(packs,&QCheckBox::toggled,&dialog,[render](bool){render();});connect(loose,&QCheckBox::toggled,&dialog,[render](bool){render();});render();
    enum Next{None,Refresh,Verify,Index,Prune,Graph,Midx,Integrity,Repack,PackRefs};Next next=None;QString selected;
    connect(refresh,&QPushButton::clicked,&dialog,[&]{next=Refresh;dialog.accept();});
    connect(verify,&QPushButton::clicked,&dialog,[&]{next=Verify;selected=packList->currentData().toString();dialog.accept();});
    connect(repack,&QPushButton::clicked,&dialog,[&]{next=Repack;dialog.accept();});
    connect(packRefs,&QPushButton::clicked,&dialog,[&]{next=PackRefs;dialog.accept();});
    connect(integrity,&QPushButton::clicked,&dialog,[&]{next=Integrity;dialog.accept();});
    connect(graph,&QPushButton::clicked,&dialog,[&]{next=Graph;dialog.accept();});
    connect(midx,&QPushButton::clicked,&dialog,[&]{next=Midx;dialog.accept();});
    connect(prune,&QPushButton::clicked,&dialog,[&]{next=Prune;dialog.accept();});
    connect(index,&QPushButton::clicked,&dialog,[&]{next=Index;selected=packList->currentData().toString();dialog.accept();});
    auto *close=button(tr("关闭"));footer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    dialog.exec();
    if(!hasRepo_||active_||pages_->currentWidget()!=historyPage_||repo_.tree_id()!=space.tree_id())return;
    if(next==Refresh){gitdock::v1::Request q;q.mutable_maintenance_space()->set_tree_id(space.tree_id());queue({Kind::MaintenanceSpace,std::move(q)});}
    if(next==Repack){gitdock::v1::Request q;q.mutable_maintenance_repack_preview()->set_tree_id(space.tree_id());queue({Kind::MaintenanceRepackPreview,std::move(q)});}
    if(next==PackRefs){gitdock::v1::Request q;q.mutable_maintenance_pack_refs_preview()->set_tree_id(space.tree_id());queue({Kind::MaintenancePackRefsPreview,std::move(q)});}
    if(next==Integrity){gitdock::v1::Request q;auto *v=q.mutable_maintenance_integrity();v->set_tree_id(space.tree_id());v->set_reachability(true);queue({Kind::MaintenanceIntegrity,std::move(q)});}
    if(next==Graph){gitdock::v1::Request q;q.mutable_maintenance_graph()->set_tree_id(space.tree_id());queue({Kind::MaintenanceGraph,std::move(q)});}
    if(next==Midx){gitdock::v1::Request q;q.mutable_maintenance_midx()->set_tree_id(space.tree_id());queue({Kind::MaintenanceMidx,std::move(q)});}
    if(next==Prune){const bool bind=bindPrune->isChecked();if(bind&&(generation_!=pruneGeneration||maintenancePruneNavigation_!=pruneNavigation||pending_)){setStatus(tr("原选择已失效；关闭后重新读取并选择。"));return;}gitdock::v1::Request q;auto *v=q.mutable_maintenance_prune_packed();v->set_tree_id(space.tree_id());v->set_bind_observation(bind);queue({Kind::MaintenancePrunePacked,std::move(q)});}
    if(next==Index&&!selected.isEmpty()){gitdock::v1::Request q;auto *p=q.mutable_maintenance_index();p->set_tree_id(space.tree_id());p->set_pack_id(utf8(selected));queue({Kind::MaintenanceIndex,std::move(q)});}
    if(next==Verify&&!selected.isEmpty()){gitdock::v1::Request q;auto *p=q.mutable_maintenance_pack();p->set_tree_id(space.tree_id());p->set_pack_id(utf8(selected));queue({Kind::MaintenancePack,std::move(q)});}
}
// GD-132: object rows are emitted only following a successful verify-pack.
void MainWindow::showMaintenancePack(const gitdock::v1::MaintenancePack &pack){
    using namespace gitdock::v1;
    const bool verified=pack.verified()&&pack.state()==PACK_FILE_VERIFIED&&pack.index_present()&&pack.pack_present()&&pack.pack_checksum_checked()&&pack.pack_checksum_matches()&&pack.rows_size()>0&&pack.declared_objects()==static_cast<unsigned>(pack.rows_size());
    QDialog dialog(this);dialog.setWindowTitle(tr("校验包文件（只读）"));dialog.resize(990,680);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-132"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body,1);auto *left=new QWidget;left->setMaximumWidth(360);left->setMinimumWidth(280);body->addWidget(left,2);auto *l=column(left,10);l->setSpacing(8);
    l->addWidget(label(tr("所选文件")));
    for(const auto &suffix:{QStringLiteral(".pack"),QStringLiteral(".idx")}){
        auto *name=new QPlainTextEdit("pack-"+qs(pack.pack_id())+suffix);
        name->setObjectName(suffix==".pack"?"maintenancePackExactName":"maintenanceIndexExactName");
        name->setReadOnly(true);name->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);
        name->setToolTip(name->toPlainText());name->setAccessibleName(tr("完整所选文件名（可复制）"));
        name->setFixedHeight(name->fontMetrics().lineSpacing()*3+16);l->addWidget(name);
    }
    l->addWidget(label(tr("校验输出")));auto *mode=new QComboBox;mode->addItems({tr("逐对象详情"),tr("仅统计")});l->addWidget(mode);
    l->addWidget(label(tr("独立副本校验；不修改包文件。限制 64 MiB 和 5000 项。")));l->addStretch();
    auto *right=new QWidget;right->setMinimumWidth(460);body->addWidget(right,3);auto *r=column(right,10);r->setSpacing(8);
    QString result=tr("校验失败：所选包未通过完整校验");
    if(verified)result=tr("校验通过：已核验 %1 个对象").arg(pack.rows_size());
    else switch(pack.state()){
    case PACK_FILE_PAIR_MISSING:result=tr("校验失败：%1缺失").arg(!pack.pack_present()&&!pack.index_present()?tr("关联 .pack 文件及 .idx 索引"):!pack.pack_present()?tr("关联 .pack 文件"):tr(".idx 索引"));break;
    case PACK_FILE_HEADER_INVALID:result=tr("校验失败：关联 .pack 文件头、计数或可读长度不符合格式");break;
    case PACK_FILE_CHECKSUM_MISMATCH:result=tr("校验失败：关联 .pack 文件尾部校验值不匹配；无法确定具体损坏字节");break;
    case PACK_FILE_NAME_ID_MISMATCH:result=tr("校验失败：关联 .pack 文件尾部标识与所选文件名不匹配");break;
    case PACK_FILE_INDEX_REJECTED:result=tr("校验失败：所选 .idx 索引结构或校验值未通过");break;
    case PACK_FILE_NATIVE_PAIR_REJECTED:result=tr("校验失败：原生包与索引联合校验未通过，不能确认具体损坏文件");break;
    default:break;}
    auto *status=label(result);status->setObjectName("maintenancePackStatus");status->setTextFormat(Qt::PlainText);status->setWordWrap(true);r->addWidget(status);
    auto *evidence=label(tr(".pack：%1；.idx：%2；包尾部校验：%3").arg(pack.pack_present()?tr("%1 字节").arg(pack.observed_pack_bytes()):tr("缺失"),pack.index_present()?tr("%1 字节").arg(pack.observed_index_bytes()):tr("缺失"),!pack.pack_checksum_checked()?tr("未执行"):pack.pack_checksum_matches()?tr("匹配（非完整验证）"):tr("不匹配")));evidence->setObjectName("maintenancePackEvidence");evidence->setWordWrap(true);r->addWidget(evidence);
    mode->setEnabled(verified);
    auto *summary=new QTableWidget(4,3);summary->setObjectName("maintenancePackSummary");reviewPathTable(summary);summary->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);summary->setEditTriggers(QAbstractItemView::NoEditTriggers);
    summary->setHorizontalHeaderLabels({tr("对象类型"),tr("数量"),tr("状态")});r->addWidget(summary);summary->ensurePolished();summary->setMinimumHeight(summary->horizontalHeader()->sizeHint().height()+4*summary->verticalHeader()->defaultSectionSize()+2*summary->frameWidth()+8);
    const QStringList types={"commit","tree","blob","tag"};
    for(int i=0;i<types.size();++i){int count=0;for(const auto &o:pack.rows())if(qs(o.object_type())==types[i])++count;
        summary->setItem(i,0,new QTableWidgetItem(types[i]));summary->setItem(i,1,new QTableWidgetItem(verified?QString::number(count):QString("—")));
        summary->setItem(i,2,new QTableWidgetItem(verified?tr("通过"):tr("未完成")));}
    auto *raw=button(tr("原始输出（脱敏）"));r->addWidget(raw);auto *rawText=new QTextEdit;rawText->setReadOnly(true);rawText->hide();rawText->setMaximumHeight(100);r->addWidget(rawText);
    connect(raw,&QPushButton::clicked,&dialog,[&]{QStringList lines;if(verified)for(const auto &o:pack.rows())lines<<QString("%1 %2 %3 %4 %5").arg(qs(o.oid()),qs(o.object_type())).arg(o.bytes()).arg(o.packed_bytes()).arg(o.offset());
        rawText->setPlainText(verified?lines.join("\n"):tr("所选包未通过完整校验；没有发布偏移。"));rawText->setVisible(!rawText->isVisible());});

    auto *rows=new QTableWidget(verified?pack.rows_size():0,5);rows->setObjectName("maintenancePackRows");r->addWidget(rows,1);reviewPathTable(rows);rows->horizontalHeader()->setSectionResizeMode(0,QHeaderView::Stretch);for(int col=1;col<5;++col)rows->horizontalHeader()->setSectionResizeMode(col,QHeaderView::ResizeToContents);rows->setMinimumHeight(rows->horizontalHeader()->sizeHint().height()+2*rows->verticalHeader()->defaultSectionSize()+rows->horizontalScrollBar()->sizeHint().height()+8);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setSortingEnabled(false);
    rows->setHorizontalHeaderLabels({tr("对象"),tr("类型"),tr("字节"),tr("压缩字节"),tr("偏移（字节）")});
    for(int i=0;verified&&i<pack.rows_size();++i){const auto &o=pack.rows(i);QStringList cols={qs(o.oid()),qs(o.object_type()),QString::number(o.bytes()),QString::number(o.packed_bytes()),QString::number(o.offset())};
        for(int j=0;j<cols.size();++j){auto *cell=new QTableWidgetItem(cols[j]);cell->setToolTip(cols[j]);rows->setItem(i,j,cell);}}
    rows->setSortingEnabled(true);rows->setSelectionBehavior(QAbstractItemView::SelectRows);
    connect(mode,&QComboBox::currentIndexChanged,&dialog,[&](int i){rows->setVisible(i==0);});
    auto *copy=button(tr("复制所选对象标识"));copy->setObjectName("maintenancePackCopyObject");copy->setEnabled(false);r->addWidget(copy);
    connect(rows,&QTableWidget::itemSelectionChanged,&dialog,[&]{copy->setEnabled(verified&&rows->currentRow()>=0);});
    connect(copy,&QPushButton::clicked,&dialog,[&]{if(verified)if(auto *cell=rows->item(rows->currentRow(),0))QApplication::clipboard()->setText(cell->text());});
    auto *close=button(tr("关闭"));outer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
}

// GD-133: offsets and CRC fields only after paired-pack validation. The
// dedicated details dialog preserves the selected index row and scroll state.
void MainWindow::showMaintenanceIndex(const gitdock::v1::MaintenanceIndex &index){
    using namespace gitdock::v1;
    const bool verified=index.verified()&&index.state()==PACK_INDEX_VERIFIED&&index.index_present()&&index.pack_present()&&(!index.v2_checksum_checked()||index.v2_checksum_matches());
    QDialog dialog(this);dialog.setWindowTitle(tr("读取包索引（只读）"));dialog.resize(960,550);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-133"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,2);auto *l=column(left);
    l->addWidget(label(tr("索引文件")));l->addWidget(label("pack-"+qs(index.pack_id())+".idx"));
    l->addWidget(label(tr("查看顺序")));auto *order=new QComboBox;order->setObjectName("maintenanceIndexOrder");
    order->addItems({tr("索引顺序"),tr("字节偏移顺序")});l->addWidget(order);
    auto *offsets=new QCheckBox(tr("显示偏移量"));offsets->setChecked(true);l->addWidget(offsets);
    auto *checksums=new QCheckBox(tr("显示校验字段"));checksums->setChecked(true);l->addWidget(checksums);
    l->addWidget(label(tr("索引与关联包共同通过校验后才发布记录；不执行修复、不改变源仓库。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,3);auto *r=column(right);
    QString reason=tr("索引读取未完成：未核实结果");
    if(verified)reason=tr("索引记录：%1 项，关联包已校验").arg(index.rows_size());
    else switch(index.state()){
    case PACK_INDEX_PAIR_MISSING:reason=tr("索引读取未完成：%1缺失").arg(!index.index_present()&&!index.pack_present()?tr("索引及关联包"):!index.index_present()?tr("索引"):tr("关联包"));break;
    case PACK_INDEX_HEADER_SHORT:case PACK_INDEX_V2_LENGTH_MISMATCH:reason=tr("索引读取未完成：实际字节少于已声明结构所需下限（可能截断或结构字段损坏）。");break;
    case PACK_INDEX_V2_CHECKSUM_MISMATCH:reason=tr("索引读取未完成：索引尾部校验值不匹配，无法确认损坏位置。");break;
    case PACK_INDEX_NATIVE_PAIR_REJECTED:reason=tr("索引读取未完成：关联包与索引的原生校验未通过。");break;
    case PACK_INDEX_NATIVE_DECODE_REJECTED:reason=tr("索引读取未完成：原生索引解码未通过。");break;
    default:break;}
    auto *status=label(reason);status->setTextFormat(Qt::PlainText);status->setWordWrap(true);
    status->setObjectName("maintenanceIndexStatus");r->addWidget(status);
    const auto byteText=index.required_minimum_bytes()?tr("实际索引：%1 字节；结构下限：%2 字节").arg(index.observed_index_bytes()).arg(index.required_minimum_bytes()):tr("实际索引：%1 字节").arg(index.observed_index_bytes());
    auto *bounds=label(byteText+(!verified?tr("；不提供有效文件偏移。"):QString()));bounds->setObjectName("maintenanceIndexByteEvidence");bounds->setTextFormat(Qt::PlainText);bounds->setWordWrap(true);r->addWidget(bounds);
    order->setEnabled(verified);offsets->setEnabled(verified);checksums->setEnabled(verified);
    auto *rows=new QTableWidget(verified?index.rows_size():0,3);rows->setObjectName("maintenanceIndexRows");r->addWidget(rows);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setSelectionBehavior(QAbstractItemView::SelectRows);
    rows->setHorizontalHeaderLabels({tr("对象"),tr("字节偏移"),tr("校验字段")});rows->horizontalHeader()->setStretchLastSection(true);
    auto render=[&]{
        QVector<int> sequence;for(int i=0;verified&&i<index.rows_size();++i)sequence.append(i);
        if(order->currentIndex()==1)std::sort(sequence.begin(),sequence.end(),[&](int a,int b){return index.rows(a).offset()<index.rows(b).offset();});
        for(int i=0;i<sequence.size();++i){const auto &o=index.rows(sequence[i]);auto *oid=new QTableWidgetItem(qs(o.oid()));oid->setData(Qt::UserRole,sequence[i]);rows->setItem(i,0,oid);
            rows->setItem(i,1,new QTableWidgetItem(QString::number(o.offset())));
            rows->setItem(i,2,new QTableWidgetItem(o.crc32().empty()?tr("未提供"):qs(o.crc32())));}
    };
    render();connect(order,&QComboBox::currentIndexChanged,&dialog,[&](int){render();});
    connect(offsets,&QCheckBox::toggled,&dialog,[&](bool v){rows->setColumnHidden(1,!v);});
    connect(checksums,&QCheckBox::toggled,&dialog,[&](bool v){rows->setColumnHidden(2,!v);});
    auto *detail=button(tr("查看对象详情"));detail->setObjectName("maintenanceIndexDetail");r->addWidget(detail);detail->setEnabled(false);
    connect(rows,&QTableWidget::itemSelectionChanged,&dialog,[&]{detail->setEnabled(verified&&rows->currentRow()>=0);});
    connect(detail,&QPushButton::clicked,&dialog,[&]{
        auto *item=rows->item(rows->currentRow(),0);if(!verified||!item)return;
        int i=item->data(Qt::UserRole).toInt();if(i<0||i>=index.rows_size())return;const auto &o=index.rows(i);
        QDialog object(&dialog);object.setWindowTitle(tr("包内对象详情"));auto *d=column(&object);
        auto *oid=label(qs(o.oid()));oid->setObjectName("maintenanceIndexObjectId");oid->setTextInteractionFlags(Qt::TextSelectableByMouse);d->addWidget(oid);
        d->addWidget(label(tr("类型：%1；大小：%2 字节；偏移：%3").arg(qs(o.object_type())).arg(o.bytes()).arg(o.offset())));
        d->addWidget(label(tr("本次独立副本逐对象校验已通过；未重新读取源对象。")));
        auto *copy=button(tr("复制完整对象标识"));d->addWidget(copy);connect(copy,&QPushButton::clicked,&object,[&]{QApplication::clipboard()->setText(qs(o.oid()));});
        auto *close=button(tr("返回索引"));d->addWidget(close);connect(close,&QPushButton::clicked,&object,&QDialog::accept);object.exec();
    });
    auto *raw=button(tr("原始输出（脱敏）"));r->addWidget(raw);auto *output=new QTextEdit;output->setReadOnly(true);output->hide();r->addWidget(output);
    connect(raw,&QPushButton::clicked,&dialog,[&]{
        QStringList lines;if(verified)for(const auto &o:index.rows())lines<<QString("%1 %2 %3").arg(o.offset()).arg(qs(o.oid()),o.crc32().empty()?QString():QString("(%1)").arg(qs(o.crc32())));
        output->setPlainText(verified?lines.join("\n"):tr("校验未通过；未发布索引位置。"));output->setVisible(!output->isVisible());
    });
    auto *close=button(tr("关闭"));outer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
}

// GD-127: no execute action exists, and fresh preview replaces prior rows.
void MainWindow::showMaintenancePrunePacked(const gitdock::v1::MaintenancePrunePacked &preview){
    QDialog dialog(this);dialog.setWindowTitle(tr("清理已打包副本（仅预览）"));dialog.resize(940,550);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-127"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,2);auto *l=column(left);
    l->addWidget(label(tr("范围")));l->addWidget(label(tr("松散对象")));
    l->addWidget(label(tr("筛选规则")));l->addWidget(label(tr("已存在于完整校验包文件")));
    auto *onlyPreview=new QCheckBox(tr("仅预览（强制）"));onlyPreview->setChecked(true);onlyPreview->setEnabled(false);l->addWidget(onlyPreview);
    auto *onlyCandidates=new QCheckBox(tr("仅显示候选副本"));onlyCandidates->setChecked(false);l->addWidget(onlyCandidates);
    l->addWidget(label(tr("所有关联包须通过完整验证；未执行任何清理。仓库或对象状态变化后，应重新预览。")));
    l->addWidget(label(tr("命令预览：git prune-packed -n")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,3);auto *r=column(right);
    auto *status=label(preview.verified()?tr("重复副本：%1 个候选 / %2 项松散对象").arg(preview.candidate_count()).arg(preview.rows_size()):tr("未完成验证，不能生成候选清单"));
    status->setObjectName("maintenancePruneStatus");r->addWidget(status);
    auto *table=new QTableWidget(preview.verified()?preview.rows_size():0,3);table->setObjectName("maintenancePruneRows");r->addWidget(table);
    table->setHorizontalHeaderLabels({tr("对象"),tr("已有位置"),tr("处理")});table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->horizontalHeader()->setStretchLastSection(true);
    if(preview.verified())for(int i=0;i<preview.rows_size();++i){const auto &o=preview.rows(i);
        table->setItem(i,0,new QTableWidgetItem(qs(o.oid())));
        table->setItem(i,1,new QTableWidgetItem(o.verified_pack_id().empty()?tr("尚未打包"):"pack-"+qs(o.verified_pack_id())));
        table->setItem(i,2,new QTableWidgetItem(o.candidate()?tr("候选副本（未清理）"):tr("保留")));
    }
    connect(onlyCandidates,&QCheckBox::toggled,&dialog,[&](bool v){for(int i=0;i<table->rowCount();++i)table->setRowHidden(i,v&&!preview.rows(i).candidate());});
    const bool bound=QRegularExpression("^[0-9a-f]{64}$").match(qs(preview.observation_id())).hasMatch()&&preview.verified();
    const auto generation=generation_,navigation=maintenancePruneNavigation_;
    if(bound){auto *scope=label(tr("本次只读观察已绑定；重新核对仅接受相同已观察输入。变化时旧结果失效，不执行或自动重试。"));scope->setObjectName("maintenancePruneObservationBound");scope->setTextFormat(Qt::PlainText);scope->setWordWrap(true);l->addWidget(scope);}
    auto *actions=new QHBoxLayout;outer->addLayout(actions);auto *cancel=button(tr("取消"));auto *refresh=button(bound?tr("核对原只读观察"):tr("重新预览可清理项"));refresh->setObjectName("maintenancePruneObservationRecheck");actions->addWidget(cancel);actions->addWidget(refresh);
    connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);connect(refresh,&QPushButton::clicked,&dialog,&QDialog::accept);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&!pending_&&generation_==generation&&(!bound||maintenancePruneNavigation_==navigation)&&repo_.tree_id()==preview.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request q;auto *v=q.mutable_maintenance_prune_packed();v->set_tree_id(preview.tree_id());if(bound){v->set_bind_observation(true);v->set_expected_observation_id(preview.observation_id());}queue({Kind::MaintenancePrunePacked,std::move(q)});
    }
}

// The old reviewed snapshot is unusable. A distinct fresh read-only check
// must be chosen explicitly; no automatic retry, cleanup or execution token.
void MainWindow::showMaintenancePruneObservationStale(const gitdock::v1::MaintenancePrunePackedQuery &q){
    const auto generation=generation_,navigation=maintenancePruneNavigation_;
    QDialog dialog(this);dialog.setObjectName("maintenancePruneObservationStale");dialog.setWindowTitle(tr("GD-127 · 原副本预演不可继续"));dialog.resize(650,270);auto *l=column(&dialog);
    auto *status=label(tr("旧预演无法再次核验，已失效。未提供可用旧候选，不执行清理、不自动重试。"));status->setObjectName("maintenancePruneStaleStatus");status->setTextFormat(Qt::PlainText);status->setWordWrap(true);l->addWidget(status);
    auto *blocked=button(tr("继续旧预演（不可用）"));blocked->setObjectName("maintenancePruneStaleBlocked");blocked->setEnabled(false);l->addWidget(blocked);
    auto *fresh=button(tr("重新检查当前输入（仅预览）"));fresh->setObjectName("maintenancePruneStaleFresh");fresh->setAutoDefault(false);fresh->setDefault(false);l->addWidget(fresh);
    auto *close=button(tr("取消"));close->setObjectName("maintenancePruneStaleClose");close->setAutoDefault(true);close->setDefault(true);l->addWidget(close);connect(fresh,&QPushButton::clicked,&dialog,&QDialog::accept);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    close->setFocus();
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&!pending_&&generation_==generation&&maintenancePruneNavigation_==navigation&&repo_.tree_id()==q.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request request;auto *next=request.mutable_maintenance_prune_packed();next->set_tree_id(q.tree_id());next->set_bind_observation(true);queue({Kind::MaintenancePrunePacked,std::move(request)});
    }
}
// GD-129 / GD-130: real derived-index verification, never generation or repair.
void MainWindow::showMaintenanceDerived(const gitdock::v1::MaintenanceIndexDiagnostic &data,bool graph){
    QDialog dialog(this);dialog.setWindowTitle(graph?tr("提交图索引（只读）"):tr("多包索引（只读）"));dialog.resize(900,490);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(graph?tr("维护与诊断 / GD-129"):tr("维护与诊断 / GD-130"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,2);auto *l=column(left);
    l->addWidget(label(graph?tr("索引来源"):tr("对象目录")));l->addWidget(label(tr("当前对象库：%1/objects").arg(visiblePath(qs(repo_.common_dir())))));
    l->addWidget(label(tr("操作")));l->addWidget(label(graph?tr("校验已有提交图"):tr("验证多包索引")));
    auto *top=new QCheckBox(tr("仅校验顶层"));top->setObjectName("maintenanceGraphTop");top->setChecked(data.top_only());top->setVisible(graph);l->addWidget(top);
    l->addWidget(label(tr("仅验证现有索引。未建立时不自动生成；异常时不自动修复。只读独立副本，保留源对象。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,3);auto *r=column(right);
    auto *status=label(!data.exists()?tr("尚未建立索引，未执行验证"):data.verified()?(data.top_only()?tr("顶层校验通过，其他层未校验"):tr("校验通过")):tr("索引校验未通过，具体异常项未定位"));
    status->setObjectName("maintenanceDerivedStatus");r->addWidget(status);
    auto *rows=new QTableWidget(data.layers_size(),3);rows->setObjectName("maintenanceDerivedRows");r->addWidget(rows);
    rows->setHorizontalHeaderLabels({tr("内容"),tr("标识"),tr("结果")});rows->setEditTriggers(QAbstractItemView::NoEditTriggers);
    rows->horizontalHeader()->setStretchLastSection(true);
    for(int i=0;i<data.layers_size();++i){
        const auto &row=data.layers(i);rows->setItem(i,0,new QTableWidgetItem(graph?tr("提交图层 %1").arg(i+1):tr("索引所含包 %1").arg(i+1)));
        rows->setItem(i,1,new QTableWidgetItem(qs(row.display_id())));
        rows->setItem(i,2,new QTableWidgetItem(row.check()==gitdock::v1::MAINTENANCE_INDEX_CHECK_VERIFIED?tr("通过"):row.check()==gitdock::v1::MAINTENANCE_INDEX_CHECK_NOT_CHECKED?tr("未校验"):tr("整体验证未通过")));
    }
    if(!graph&&data.exists())r->addWidget(label(tr("涉及包数：%1").arg(data.pack_count())));
    auto *actions=new QHBoxLayout;outer->addLayout(actions);
    auto *close=button(tr("关闭"));auto *refresh=button(graph?tr("验证提交图"):tr("校验多包索引"));
    actions->addWidget(close);actions->addWidget(refresh);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    connect(refresh,&QPushButton::clicked,&dialog,&QDialog::accept);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&repo_.tree_id()==data.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request q;
        if(graph){auto *v=q.mutable_maintenance_graph();v->set_tree_id(data.tree_id());v->set_top_only(top->isChecked());queue({Kind::MaintenanceGraph,std::move(q)});}
        else{q.mutable_maintenance_midx()->set_tree_id(data.tree_id());queue({Kind::MaintenanceMidx,std::move(q)});}
    }
}

namespace {
// GD-124/128 only: keep actual identity values intact in the model, while
// allowing unbroken SHA-1/SHA-256 OIDs and long refs to wrap at any character.
// Fixed compact columns preserve semantics; a truly narrow viewport scrolls
// rather than collapsing both identities into indistinguishable ellipses.
class MaintenanceIdentitySizing final : public QObject {
    QTableWidget *table_;bool refs_,pending_=false,dirty_=true;
    int completeWidth(int c) const {
        QFontMetrics body(table_->font()),head(table_->horizontalHeader()->font());
        int width=head.horizontalAdvance(table_->horizontalHeaderItem(c)->text())+32;
        for(int i=0;i<table_->rowCount();++i)
            if(auto *cell=table_->item(i,c))width=std::max(width,body.horizontalAdvance(cell->text())+24);
        return std::max(76,width);
    }
    void update(){
        const int available=table_->viewport()->width();if(available<=0)return;
        QVector<int> widths;
        if(refs_){
            const int storage=completeWidth(2),action=completeWidth(3);
            const int room=std::max(320,available-storage-action);
            const int ref=std::max(150,room*45/100);
            widths={ref,std::max(170,room-ref),storage,action};
        }else{
            const int kind=completeWidth(0),type=completeWidth(1);
            widths={kind,type,std::max(200,available-kind-type)};
        }
        bool changed=false;
        for(int c=0;c<widths.size();++c)if(table_->columnWidth(c)!=widths[c]){
            table_->setColumnWidth(c,widths[c]);changed=true;
        }
        if(changed||dirty_){dirty_=false;table_->resizeRowsToContents();}
    }
    void schedule(bool dirty=false){
        dirty_=dirty_||dirty;if(pending_)return;pending_=true;
        QTimer::singleShot(0,this,[this]{pending_=false;update();});
    }
public:
    MaintenanceIdentitySizing(QTableWidget *table,bool refs):QObject(table),table_(table),refs_(refs){
        table_->installEventFilter(this);table_->viewport()->installEventFilter(this);
        connect(table_->model(),&QAbstractItemModel::dataChanged,this,[this]{schedule(true);});
        update();schedule(true);
    }
private:
    bool eventFilter(QObject *obj,QEvent *event) override{
        if(event->type()==QEvent::Resize||event->type()==QEvent::Show)schedule();
        else if(event->type()==QEvent::FontChange||event->type()==QEvent::StyleChange)schedule(true);
        return QObject::eventFilter(obj,event);
    }
};
void maintenanceIdentityTable(QTableWidget *table,bool refs){
    reviewPathTable(table);table->setSelectionBehavior(QAbstractItemView::SelectRows);
    table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);
    table->horizontalHeader()->setStretchLastSection(false);
    table->horizontalHeader()->setSectionResizeMode(QHeaderView::Fixed);
    table->setItemDelegate(new StructureWrapDelegate(table,6));
    for(int r=0;r<table->rowCount();++r)for(int c=0;c<table->columnCount();++c)
        if(auto *cell=table->item(r,c)){
            cell->setToolTip("<qt>"+cell->text().toHtmlEscaped()+"</qt>");
            cell->setData(Qt::AccessibleTextRole,cell->text());
        }
    new MaintenanceIdentitySizing(table,refs);
}
QPushButton *maintenanceIdentityCopy(QTableWidget *table,int column,const QString &title,const char *name,const std::function<bool()> &scope={}){
    auto *copy=button(title);copy->setObjectName(name);copy->setEnabled(false);
    const auto selected=[table,column,scope]() -> QTableWidgetItem* {
        if(scope&&!scope())return nullptr;
        const int row=table->currentRow();
        if(row<0||table->isRowHidden(row))return nullptr;
        auto *cell=table->item(row,column);
        return cell&&cell->isSelected()&&!cell->text().isEmpty()?cell:nullptr;
    };
    auto update=[copy,selected]{copy->setEnabled(selected()!=nullptr);};
    QObject::connect(table,&QTableWidget::itemSelectionChanged,copy,update);
    QObject::connect(table,&QTableWidget::currentCellChanged,copy,[update](int,int,int,int){update();});
    QObject::connect(copy,&QPushButton::clicked,copy,[selected]{
        if(auto *cell=selected())QApplication::clipboard()->setText(cell->text());
    });
    return copy;
}
}

// GD-124: bounded scope and typed problem rows. Never label overall repo healthy.
void MainWindow::showMaintenanceIntegrity(const gitdock::v1::MaintenanceIntegrity &data,qint64 historicalTime,const QByteArray &retainedIdentity){
    const auto generation=generation_;auto *sourcePage=pages_->currentWidget();
    const auto historicalScope=[&]{
        const auto *record=componentIntegrityReport(retainedIdentity);
        return historicalTime>0&&record&&record->observed==historicalTime&&record->data.SerializeAsString()==data.SerializeAsString()&&generation_==generation&&pages_->currentWidget()==sourcePage;
    };
    if(historicalTime>0&&!historicalScope())return;
    QDialog dialog(this);dialog.setWindowTitle(tr("仓库完整性（限定范围、只读）"));dialog.resize(960,550);
    auto *outer=column(&dialog,14);outer->setSpacing(8);outer->addWidget(label(tr("维护与诊断 / GD-124"),"section"));
    if(historicalTime>0){
        const auto *record=componentIntegrityReport(retainedIdentity);if(!record)return;
        auto *historical=label(tr("历史报告：%1（UTC）；仅原观察结果，不代表当前仓库。").arg(QDateTime::fromMSecsSinceEpoch(historicalTime,Qt::UTC).toString(Qt::ISODateWithMs)));historical->setObjectName("componentHistoricalIntegrity");historical->setTextFormat(Qt::PlainText);outer->addWidget(historical);
        auto *bound=label(tr("原仓库：%1 · 原请求 #%2 · %3").arg(visiblePath(qs(repo_.root()))).arg(record->request).arg(QString::fromLatin1(record->resultDigest.toHex())));bound->setObjectName("componentHistoricalIntegrityIdentity");bound->setTextFormat(Qt::PlainText);bound->setWordWrap(true);outer->addWidget(bound);
    }
    auto *body=new QHBoxLayout;outer->addLayout(body,1);auto *left=new QWidget;left->setMinimumWidth(220);left->setMaximumWidth(280);body->addWidget(left,2);auto *l=column(left,8);l->setSpacing(8);
    l->addWidget(label(tr("检查范围")));l->addWidget(label(tr("当前直接对象库及已安全捕获的引用、暂存索引")));
    l->addWidget(label(tr("报告级别")));l->addWidget(label(tr("限定范围完整检查：不代表全部仓库健康")));
    auto *reach=new QCheckBox(tr("验证可达性"));reach->setChecked(data.reachability());reach->setEnabled(historicalTime==0);l->addWidget(reach);
    auto *ignore=new QCheckBox(tr("忽略引用日志"));ignore->setChecked(data.ignore_reflogs());ignore->setEnabled(historicalTime==0);l->addWidget(ignore);
    l->addWidget(label(tr("不检查间接、共享、浅克隆或部分克隆对象库。源对象、引用、日志及索引不写入；异常或超限不输出完整健康结论。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,5);auto *r=column(right,8);r->setSpacing(8);
    auto *status=label(data.complete()?tr("本次限定范围检查已完成；非全仓库健康证明"):tr("检查未完成或发现异常；不可作为完整健康结论"));
    status->setObjectName("maintenanceIntegrityStatus");r->addWidget(status);
    r->addWidget(label(tr("捕获的唯一引用/日志根数：%1；诊断项：%2").arg(data.root_count()).arg(data.rows_size())));
    r->addWidget(label(tr("检查汇总 / 问题类型筛选"),"section"));
    auto *filter=new QComboBox;filter->setObjectName("maintenanceIntegrityFilter");r->addWidget(filter);
    filter->addItem(tr("全部问题"),0);filter->addItem(tr("悬空"),gitdock::v1::MAINTENANCE_INTEGRITY_KIND_DANGLING);
    filter->addItem(tr("不可达"),gitdock::v1::MAINTENANCE_INTEGRITY_KIND_UNREACHABLE);
    filter->addItem(tr("缺失"),gitdock::v1::MAINTENANCE_INTEGRITY_KIND_MISSING);
    filter->addItem(tr("损坏或错误"),gitdock::v1::MAINTENANCE_INTEGRITY_KIND_DAMAGED);
    filter->addItem(tr("警告/其他"),gitdock::v1::MAINTENANCE_INTEGRITY_KIND_WARNING);
    auto *rows=new QTableWidget(data.rows_size(),3);rows->setObjectName("maintenanceIntegrityRows");rows->setAccessibleName(tr("完整性诊断实际问题清单"));r->addWidget(rows,1);
    rows->setHorizontalHeaderLabels({tr("问题"),tr("对象类型"),tr("对象标识")});rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setSelectionBehavior(QAbstractItemView::SelectRows);
    auto type=[&](int kind){if(kind==gitdock::v1::MAINTENANCE_INTEGRITY_KIND_DANGLING)return tr("悬空");
        if(kind==gitdock::v1::MAINTENANCE_INTEGRITY_KIND_UNREACHABLE)return tr("不可达");
        if(kind==gitdock::v1::MAINTENANCE_INTEGRITY_KIND_MISSING)return tr("缺失");
        if(kind==gitdock::v1::MAINTENANCE_INTEGRITY_KIND_DAMAGED)return tr("损坏或错误");
        if(kind==gitdock::v1::MAINTENANCE_INTEGRITY_KIND_WARNING)return tr("警告");return tr("其他异常");};
    for(int i=0;i<data.rows_size();++i){const auto &o=data.rows(i);
        rows->setItem(i,0,new QTableWidgetItem(type(o.kind())));
        rows->setItem(i,1,new QTableWidgetItem(qs(o.object_type())));rows->setItem(i,2,new QTableWidgetItem(qs(o.oid())));}
    maintenanceIdentityTable(rows,false);
    auto refilter=[&](bool commitsOnly){if(historicalTime>0&&!historicalScope())return;rows->clearSelection();int k=filter->currentData().toInt();for(int i=0;i<data.rows_size();++i){const auto &o=data.rows(i);bool keep=k==0||o.kind()==k||(k==gitdock::v1::MAINTENANCE_INTEGRITY_KIND_WARNING&&o.kind()==gitdock::v1::MAINTENANCE_INTEGRITY_KIND_OTHER);
        rows->setRowHidden(i,!keep||(commitsOnly&&o.object_type()!="commit"));}rows->resizeRowsToContents();};
    connect(filter,&QComboBox::currentIndexChanged,&dialog,[&](int){refilter(false);});
    auto *tools=new QHBoxLayout;r->addLayout(tools);
    auto *dangling=button(tr("查看悬空提交"));tools->addWidget(dangling);connect(dangling,&QPushButton::clicked,&dialog,[&]{filter->setCurrentIndex(1);refilter(true);});
    auto *copy=maintenanceIdentityCopy(rows,2,tr("复制完整对象标识"),"maintenanceIntegrityCopyOid",[&]{
        if(historicalTime==0)return true;
        const int row=rows->currentRow();return historicalScope()&&row>=0&&row<data.rows_size()&&rows->item(row,2)&&rows->item(row,2)->text()==qs(data.rows(row).oid());
    });tools->addWidget(copy);
    auto *raw=button(tr("已脱敏诊断输出"));r->addWidget(raw);auto *text=new QTextEdit;text->hide();text->setReadOnly(true);r->addWidget(text,1);
    connect(raw,&QPushButton::clicked,&dialog,[&]{if(historicalTime>0&&!historicalScope())return;QStringList lines;for(const auto &o:data.rows())lines<<type(o.kind())+" "+qs(o.object_type())+" "+qs(o.oid());text->setPlainText(lines.join("\n"));text->setVisible(!text->isVisible());});
    auto *actions=new QHBoxLayout;outer->addLayout(actions);auto *close=button(tr("关闭"));auto *refresh=button(tr("重新检查"));actions->addWidget(close);actions->addWidget(refresh);refresh->setEnabled(historicalTime==0);refresh->setVisible(historicalTime==0);
    connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);connect(refresh,&QPushButton::clicked,&dialog,&QDialog::accept);
    QTimer historicalWatch;QPushButton *historicalLog=nullptr;
    auto selectedAudit=[&]()->std::optional<TaskAudit::Record>{
        if(!historicalScope())return {};
        const auto *record=componentIntegrityReport(retainedIdentity);return record?componentIntegrityAudit(*record):std::nullopt;
    };
    if(historicalTime>0){
        historicalLog=button(tr("原报告操作记录（只读）"));historicalLog->setObjectName("componentHistoricalIntegrityLog");actions->addWidget(historicalLog);historicalLog->setEnabled(selectedAudit().has_value());
        connect(historicalLog,&QPushButton::clicked,&dialog,[&]{const auto record=selectedAudit();if(!record)return;core_.taskAudit().showDialog(this,{}, {},&*record,[&]{const auto current=selectedAudit();return current&&current->id==record->id;});});
        historicalWatch.setInterval(250);connect(&historicalWatch,&QTimer::timeout,&dialog,[&]{if(!historicalScope()){dialog.reject();return;}historicalLog->setEnabled(selectedAudit().has_value());});historicalWatch.start();
    }
    if(dialog.exec()==QDialog::Accepted&&historicalTime==0&&hasRepo_&&!active_&&repo_.tree_id()==data.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request q;auto *v=q.mutable_maintenance_integrity();v->set_tree_id(data.tree_id());v->set_reachability(reach->isChecked());v->set_ignore_reflogs(ignore->isChecked());queue({Kind::MaintenanceIntegrity,std::move(q)});
    }
}

// GD-131: actual sandbox-only repack simulation; no source execute action.
void MainWindow::showMaintenanceRepackPreview(const gitdock::v1::MaintenanceRepackPreview &preview){
    using namespace gitdock::v1;
    const auto state=preview.verification_state();
    const auto width=repo_.object_format()=="sha256"?64u:40u;
    const bool positive=state==MAINTENANCE_REPACK_VERIFIED;
    const bool negative=state>=MAINTENANCE_REPACK_PAIR_INCOMPLETE&&state<=MAINTENANCE_REPACK_REQUIRED_SET_CHANGED;
    bool coherent=(positive||negative)&&preview.verified()==positive&&preview.required_objects()>0&&preview.required_objects()<=5000&&
        preview.missing_required_objects()<=preview.required_objects()&&
        ((state==MAINTENANCE_REPACK_REQUIRED_OBJECT_MISSING)==(preview.missing_required_objects()>0));
    QSet<QString> ids;quint64 total=0;unsigned objects=0;
    for(const auto &p:preview.packs()){
        if(p.pack_id().size()!=width||p.pack_id().find_first_not_of("0123456789abcdef")!=std::string::npos||p.pack_id().find_first_not_of('0')==std::string::npos||
            ids.contains(qs(p.pack_id()))||!p.objects()||p.objects()>5000||!p.bytes()||p.bytes()>128u*1024u*1024u||total+p.bytes()>128u*1024u*1024u){coherent=false;break;}
        ids.insert(qs(p.pack_id()));total+=p.bytes();objects+=p.objects();if(objects>5000){coherent=false;break;}
    }
    coherent=coherent&&(positive?(preview.packs_size()>0&&preview.packs_size()<=8&&total==preview.after_bytes()&&objects>=preview.required_objects()):
        (preview.packs_size()==0&&preview.after_bytes()==0));
    if(!coherent){offline(tr("独立重新打包验证回执不一致；未生成任何后续计划。"));return;}
    QDialog dialog(this);dialog.setWindowTitle(tr("重新打包（独立副本模拟）"));dialog.resize(920,520);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-131"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,2);auto *l=column(left);
    l->addWidget(label(tr("对象范围")));l->addWidget(label(tr("已安全捕获的引用/日志根与暂存索引")));
    l->addWidget(label(tr("打包方式")));l->addWidget(label(tr("合并打包（独立副本模拟）")));
    auto *retain=new QCheckBox(tr("保留原有包文件（强制）"));retain->setChecked(true);retain->setEnabled(false);l->addWidget(retain);
    auto *remove=new QCheckBox(tr("删除冗余包（不可用）"));remove->setEnabled(false);l->addWidget(remove);
    l->addWidget(label(tr("命令预览：git repack -a")));l->addWidget(label(tr("模拟结果不代表源仓库已锁定或获得执行授权，不执行后续清理。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,3);auto *r=column(right);
    QString reason;
    switch(state){
        case MAINTENANCE_REPACK_PAIR_INCOMPLETE:reason=tr("模拟输出缺少完整 pack/idx 配对");break;
        case MAINTENANCE_REPACK_RETAINED_PAIR_CHANGED:reason=tr("原有私有包配对不再保持原样");break;
        case MAINTENANCE_REPACK_OUTPUT_VERIFY_REFUSED:reason=tr("模拟输出的对象包未通过原生校验");break;
        case MAINTENANCE_REPACK_REQUIRED_OBJECT_MISSING:reason=tr("已校验输出仍缺少 %1 个必要对象").arg(preview.missing_required_objects());break;
        case MAINTENANCE_REPACK_OUTPUT_CHANGED:reason=tr("验证期间私有输出身份或内容变化");break;
        case MAINTENANCE_REPACK_REQUIRED_SET_CHANGED:reason=tr("私有必要对象集合在验证前后不一致");break;
        default:break;
    }
    auto *status=label(positive?tr("独立副本模拟已校验，保留原包；未改动源仓库"):tr("模拟未通过：%1。不能生成计划，不执行后续写入或清理；源仓库未修改。").arg(reason));
    status->setWordWrap(true);status->setObjectName("maintenanceRepackStatus");r->addWidget(status);
    auto *coverage=label(tr("已捕获的必要可达/索引对象：%1；%2").arg(preview.required_objects()).arg(positive?tr("全部由已核验包覆盖（不含全部不可达对象）"):tr("输出未通过完整性验证")));
    coverage->setObjectName("maintenanceRepackCoverage");coverage->setWordWrap(true);r->addWidget(coverage);
    r->addWidget(label(tr("空间检查（逻辑字节，模拟副本）"),"section"));
    auto *summary=new QTableWidget(3,2);summary->setEditTriggers(QAbstractItemView::NoEditTriggers);summary->setHorizontalHeaderLabels({tr("项目"),tr("当前值")});r->addWidget(summary);
    const QStringList keys={tr("原包与索引"),tr("模拟后包与索引"),tr("模拟前私有存储可用空间")};
    const QStringList values={QString::number(preview.before_bytes())+" B",positive?QString::number(preview.after_bytes())+" B":tr("未验证"),QString::number(preview.available_bytes())+" B"};
    for(int i=0;i<3;++i){summary->setItem(i,0,new QTableWidgetItem(keys[i]));summary->setItem(i,1,new QTableWidgetItem(values[i]));}
    auto *rows=new QTableWidget(preview.packs_size(),4);rows->setObjectName("maintenanceRepackRows");r->addWidget(rows);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setHorizontalHeaderLabels({tr("包"),tr("对象数量"),tr("字节"),tr("状态")});
    rows->horizontalHeader()->setStretchLastSection(true);
    for(int i=0;i<preview.packs_size();++i){const auto &p=preview.packs(i);QStringList cols={qs(p.pack_id()),QString::number(p.objects()),QString::number(p.bytes()),p.existing()?tr("保留且已校验"):tr("模拟新包已校验")};
        for(int j=0;j<cols.size();++j)rows->setItem(i,j,new QTableWidgetItem(cols[j]));}
    auto *close=button(tr("关闭模拟结果"));outer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
}
// GD-128: safe surrogate-name pack-refs simulation, always retain loose refs.
void MainWindow::showMaintenancePackRefsPreview(const gitdock::v1::MaintenancePackRefsPreview &preview){
    QDialog dialog(this);dialog.setWindowTitle(tr("打包引用（独立副本模拟）"));dialog.resize(950,520);
    auto *outer=column(&dialog,14);outer->setSpacing(8);outer->addWidget(label(tr("维护与诊断 / GD-128"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body,1);auto *left=new QWidget;left->setMinimumWidth(220);left->setMaximumWidth(280);body->addWidget(left,2);auto *l=column(left,8);l->setSpacing(8);
    l->addWidget(label(tr("存储格式")));l->addWidget(label(tr("files（直接存储）")));
    l->addWidget(label(tr("范围")));l->addWidget(label(tr("捕获的可打包直接引用")));
    auto *retain=new QCheckBox(tr("打包后保留松散引用（强制）"));retain->setChecked(true);retain->setEnabled(false);l->addWidget(retain);
    auto *autoMode=new QCheckBox(tr("自动维护（不可用）"));autoMode->setEnabled(false);l->addWidget(autoMode);
    l->addWidget(label(tr("命令预览：git pack-refs --all --no-prune")));l->addWidget(label(tr("实际 Git 在安全替代名称的独立副本中模拟。原引用名称、对象指向和松散引用不写入或删除。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,5);auto *r=column(right,8);r->setSpacing(8);
    const bool verified=preview.verified()&&preview.verification_state()==gitdock::v1::MAINTENANCE_PACK_REFS_VERIFIED&&preview.missing_direct_count()==0;
    const bool incomplete=!preview.verified()&&preview.verification_state()==gitdock::v1::MAINTENANCE_PACK_REFS_OUTPUT_INCOMPLETE&&
        preview.direct_count()==0&&preview.rows_size()==0&&preview.missing_direct_count()>0;
    auto *status=label(verified?tr("模拟映射与保留松散引用验证已通过：%1 项").arg(preview.direct_count()):
        incomplete?tr("模拟验证未通过：实际输出不完整（缺失 %1 项）").arg(preview.missing_direct_count()):tr("模拟未完成，不授权执行"));
    status->setObjectName("maintenancePackRefsStatus");r->addWidget(status);
    if(!verified){
        auto *authority=label(tr("未生成可发布输出、执行计划或后续清理授权。原引用不写入、不删除。"));
        authority->setObjectName("maintenancePackRefsAuthority");r->addWidget(authority);
    }
    auto *rows=new QTableWidget(verified?preview.rows_size():0,4);rows->setObjectName("maintenancePackRefsRows");rows->setAccessibleName(tr("模拟引用分布与真实对象标识"));r->addWidget(rows,1);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setHorizontalHeaderLabels({tr("引用"),tr("对象标识"),tr("现有存储"),tr("模拟处理")});
    for(int i=0;verified&&i<preview.rows_size();++i){const auto &p=preview.rows(i);
        const QString storage=p.symbolic()?tr("符号引用"):p.loose()?(p.packed()?tr("松散 / 已打包"):tr("松散")):tr("已打包");
        const QStringList cols={qs(p.display_name()),qs(p.oid()),storage,p.candidate()?tr("模拟打包并保留"):tr("保留")};
        for(int j=0;j<cols.size();++j)rows->setItem(i,j,new QTableWidgetItem(cols[j]));}
    maintenanceIdentityTable(rows,true);
    auto *tools=new QHBoxLayout;r->addLayout(tools);
    tools->addWidget(maintenanceIdentityCopy(rows,0,tr("复制完整引用"),"maintenancePackRefsCopyName",[verified]{return verified;}));
    tools->addWidget(maintenanceIdentityCopy(rows,1,tr("复制完整对象标识"),"maintenancePackRefsCopyOid",[verified]{return verified;}));
    auto *close=button(tr("关闭模拟结果"));outer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
}

// GD-123: evidence-only GC plan, not a confirmation to execute.
void MainWindow::showMaintenanceGcPlan(const gitdock::v1::MaintenanceGcPlan &plan){
    QDialog dialog(this);dialog.setWindowTitle(tr("仓库垃圾回收（仅预检）"));dialog.resize(970,550);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-123"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,2);auto *l=column(left);
    l->addWidget(label(tr("回收策略")));l->addWidget(label(tr("仓库直接配置观测（不是有效过期策略）")));
    auto policy=[&](const std::string &s){return s.empty()?tr("未采集"):qs(s);};
    l->addWidget(label(QString("gc.pruneExpire: %1").arg(policy(plan.prune_policy()))));
    l->addWidget(label(QString("gc.reflogExpire: %1").arg(policy(plan.reflog_policy()))));
    l->addWidget(label(QString("gc.reflogExpireUnreachable: %1").arg(policy(plan.unreachable_reflog_policy()))));
    if(plan.indirect_policy())l->addWidget(label(tr("发现未展开的包含或匹配规则；需另行核对真实策略。")));
    l->addWidget(label(tr("执行范围：当前直接对象库（仅观测）")));
    auto *retain=new QCheckBox(tr("保留现有过期策略（不改配置）"));retain->setChecked(true);retain->setEnabled(false);l->addWidget(retain);
    auto *deep=new QCheckBox(tr("深度压缩（不执行）"));deep->setEnabled(false);l->addWidget(deep);
    l->addWidget(label(tr("不运行 git gc，不移除任何对象。当前预检不建立外部写入锁、不创建备份，也不是执行授权。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,3);auto *r=column(right);
    auto *status=label((plan.busy()?tr("暂停预检：活动锁或维护记录"):plan.requires_protection()?tr("暂停回收：存在待保护对象"):plan.check_complete()?tr("限定范围预检完成（禁止执行）"):tr("预检未完成"))+"\n"+qs(plan.blocker()));
    status->setObjectName("maintenanceGcStatus");r->addWidget(status);
    auto *rows=new QTableWidget(4,3);rows->setObjectName("maintenanceGcRows");r->addWidget(rows);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setHorizontalHeaderLabels({tr("项目"),tr("当前观测"),tr("计划")});
    rows->horizontalHeader()->setStretchLastSection(true);
    QStringList names={tr("松散对象"),tr("现有包"),tr("已验证重复副本"),tr("不可达或悬空对象")};
    QStringList counts={plan.space_known()?QString::number(plan.loose_count()):tr("未采集"),plan.space_known()?QString::number(plan.pack_count()):tr("未采集"),plan.duplicates_known()?QString::number(plan.duplicate_count()):tr("未验证"),plan.integrity_complete()?QString::number(plan.unreachable_count()):tr("检查不完整")};
    QStringList plans={tr("只读预检"),tr("保留"),tr("只作候选复核"),tr("需保护或核对")};
    for(int i=0;i<4;++i){rows->setItem(i,0,new QTableWidgetItem(names[i]));rows->setItem(i,1,new QTableWidgetItem(counts[i]));rows->setItem(i,2,new QTableWidgetItem(plans[i]));}
    auto *check=button(tr("查看完整性诊断"));r->addWidget(check);
    auto *actions=new QHBoxLayout;outer->addLayout(actions);auto *cancel=button(tr("取消"));cancel->setAutoDefault(true);cancel->setDefault(true);actions->addWidget(cancel);
    auto *confirm=button(tr("确认已复核（不执行）"));confirm->setEnabled(plan.check_complete()&&!plan.busy()&&!plan.requires_protection());actions->addWidget(confirm);
    bool integrity=false,reviewed=false;connect(check,&QPushButton::clicked,&dialog,[&]{integrity=true;dialog.accept();});
    connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);connect(confirm,&QPushButton::clicked,&dialog,[&]{reviewed=true;dialog.accept();});
    cancel->setFocus();dialog.exec();
    if(!hasRepo_||active_||repo_.tree_id()!=plan.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(reviewed)setStatus(tr("已复核限定范围预检；未授权或执行回收，未创建备份。"));
    if(integrity){gitdock::v1::Request q;auto *v=q.mutable_maintenance_integrity();v->set_tree_id(plan.tree_id());v->set_reachability(true);queue({Kind::MaintenanceIntegrity,std::move(q)});}
}
// GD-134: legacy capability observation and honest missing-history state.
void MainWindow::showMaintenanceRedundant(const gitdock::v1::MaintenanceRedundant &data){
    const auto generation=generation_;const auto tree=repo_.tree_id();
    QDialog dialog(this);dialog.setWindowTitle(tr("冗余包分析（组件诊断）"));dialog.resize(850,460);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-134"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,3);auto *l=column(left);
    l->addWidget(label(tr("历史分析"),"section"));auto *history=label(data.history_collected()?tr("已采集历史分析"):tr("未采集历史分析记录；未执行旧版工具。"));
    history->setObjectName("maintenanceRedundantHistory");l->addWidget(history);
    l->addWidget(label(tr("保留已有记录，不推断包冗余，不直接删除包。建议进入只读回收预检。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,2);auto *r=column(right);
    r->addWidget(label(tr("调用信息"),"section"));auto *version=label(tr("Git 版本：%1").arg(qs(data.git_version())));version->setTextFormat(Qt::PlainText);r->addWidget(version);
    auto *capability=label(!data.capability_checked()?tr("未检测"):data.builtin_present()?tr("旧版组件已在本机 Git 内建命令清单中检测到；不执行。"):tr("未在本机 Git 内建命令清单中检测到；不执行。"));
    capability->setObjectName("maintenanceRedundantCapability");r->addWidget(capability);
    r->addWidget(label(tr("组件关系：pack-redundant → gc（建议入口，不执行）")));
    auto *actions=new QHBoxLayout;outer->addLayout(actions);auto *close=button(tr("关闭"));auto *plan=button(tr("查看回收计划"));plan->setObjectName("maintenanceRedundantPlan");
    auto *logs=button(tr("操作日志（只读记录）"));logs->setObjectName("maintenanceRedundantLogs");
    QPointer<QPushButton> ledger=findChild<QPushButton*>("taskAuditButton");logs->setEnabled(ledger&&hasRepo_&&tree==data.tree_id());actions->addWidget(close);actions->addWidget(logs);actions->addWidget(plan);
    int choice=0;connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);connect(plan,&QPushButton::clicked,&dialog,[&]{choice=1;dialog.accept();});connect(logs,&QPushButton::clicked,&dialog,[&]{choice=2;dialog.accept();});
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=generation||repo_.tree_id()!=tree||tree!=data.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(choice==2&&ledger){ledger->click();return;}
    if(choice==1){gitdock::v1::Request q;q.mutable_maintenance_gc_plan()->set_tree_id(data.tree_id());queue({Kind::MaintenanceGcPlan,std::move(q)});}
}

// GD-126: cutoff frozen by core, old rows invalidated locally on input change.
void MainWindow::queryMaintenanceExpiry(uint32_t days){
    if(!hasRepo_||active_||!(days==1||days==14||days==30))return;
    leavePreview();pages_->setCurrentWidget(historyPage_);
    gitdock::v1::Request q;auto *v=q.mutable_maintenance_expiry();v->set_tree_id(repo_.tree_id());v->set_expire_days(days);queue({Kind::MaintenanceExpiry,std::move(q)});
}
void MainWindow::showMaintenanceExpiry(const gitdock::v1::MaintenanceExpiryPreview &preview){
    QDialog dialog(this);dialog.setWindowTitle(tr("清理不可达对象（仅预演）"));dialog.resize(940,540);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-126"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,2);auto *l=column(left);
    l->addWidget(label(tr("过期条件")));auto *expiry=new QComboBox;expiry->setObjectName("maintenanceExpiryDays");
    expiry->addItem(tr("一天以前"),1);expiry->addItem(tr("两周以前"),14);expiry->addItem(tr("三十天以前"),30);expiry->setCurrentIndex(expiry->findData(int(preview.expire_days())));l->addWidget(expiry);
    l->addWidget(label(tr("检查范围：松散对象，保留引用、引用日志及暂存索引保护")));
    auto *only=new QCheckBox(tr("仅预览候选（强制）"));only->setChecked(true);only->setEnabled(false);l->addWidget(only);
    l->addWidget(label(tr("采用源文件观测时间，在独立副本内冻结截止时间预演；不执行清理，不代表后续写入安全。")));
    l->addWidget(label(tr("仅显示不可达候选；已打包副本由独立 GD-127 预演，未混用。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,3);auto *r=column(right);
    auto *status=label(tr("已冻结截止时间 %1；候选 %2 项；排除已打包副本 %3 项（未清理）")
      .arg(QDateTime::fromSecsSinceEpoch(qint64(preview.cutoff_epoch_seconds()),Qt::UTC).toLocalTime().toString(Qt::ISODate)).arg(preview.candidates_size()).arg(preview.excluded_packed_duplicates()));
    status->setObjectName("maintenanceExpiryStatus");r->addWidget(status);
    auto *rows=new QTableWidget(preview.candidates_size(),4);rows->setObjectName("maintenanceExpiryRows");r->addWidget(rows);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setSelectionBehavior(QAbstractItemView::SelectRows);
    rows->setHorizontalHeaderLabels({tr("对象"),tr("类型"),tr("观测修改时间"),tr("处理")});rows->horizontalHeader()->setStretchLastSection(true);
    for(int i=0;i<preview.candidates_size();++i){const auto &o=preview.candidates(i);
        const QStringList cols={qs(o.oid()),qs(o.object_type()),QDateTime::fromSecsSinceEpoch(qint64(o.modified_epoch_seconds()),Qt::UTC).toLocalTime().toString(Qt::ISODate),tr("候选；未清理")};
        for(int j=0;j<cols.size();++j)rows->setItem(i,j,new QTableWidgetItem(cols[j]));}
    bool current=true;auto *detail=button(tr("查看候选提交 / 恢复分支草稿"));detail->setObjectName("maintenanceExpiryDetail");detail->setEnabled(false);r->addWidget(detail);
    auto *copy=button(tr("复制完整对象标识"));copy->setEnabled(false);r->addWidget(copy);
    rows->setSelectionMode(QAbstractItemView::SingleSelection);
    auto selectedRow=[&](){const auto selected=rows->selectionModel()->selectedRows();return selected.size()==1?selected.first().row():-1;};
    auto selection=[&]{const int i=selectedRow();bool ok=current&&i>=0&&i<preview.candidates_size();copy->setEnabled(ok);detail->setEnabled(ok&&preview.candidates(i).object_type()=="commit");};
    connect(rows,&QTableWidget::itemSelectionChanged,&dialog,selection);
    connect(rows,&QTableWidget::currentCellChanged,&dialog,[&](int,int,int,int){selection();});
    connect(expiry,&QComboBox::currentIndexChanged,&dialog,[&](int){current=false;rows->setEnabled(false);selection();status->setText(tr("过期条件已更改，旧候选无效。请重新预演。"));});
    connect(copy,&QPushButton::clicked,&dialog,[&]{const int i=selectedRow();if(current&&i>=0)QApplication::clipboard()->setText(rows->item(i,0)->text());});
    enum Next{None,Refresh,Detail};Next next=None;QString oid;
    connect(detail,&QPushButton::clicked,&dialog,[&]{const int i=selectedRow();if(!current||i<0||i>=preview.candidates_size()||preview.candidates(i).object_type()!="commit")return;
        oid=qs(preview.candidates(i).oid());current=false;next=Detail;dialog.accept();});
    auto *actions=new QHBoxLayout;outer->addLayout(actions);auto *cancel=button(tr("取消"));auto *refresh=button(tr("重新预演候选"));actions->addWidget(cancel);actions->addWidget(refresh);
    connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);connect(refresh,&QPushButton::clicked,&dialog,[&]{next=Refresh;dialog.accept();});
    dialog.exec();if(!hasRepo_||active_||repo_.tree_id()!=preview.tree_id()||pages_->currentWidget()!=historyPage_)return;
    if(next==Refresh)queryMaintenanceExpiry(expiry->currentData().toUInt());
    if(next==Detail&&!oid.isEmpty()){setStatus(tr("已退出旧候选清单。查看提交后可进入恢复分支草稿；未创建保护引用。"));openListedDetail(oid);}
}

// GD-122: real private task simulation and typed stage readback only.
QByteArray MainWindow::midxTaskPhysical() const{
    if(!hasRepo_)return {};
    QByteArray result;
    for(const auto &value:{repo_.root(),repo_.git_dir(),repo_.common_dir()}){
#if defined(Q_OS_WIN)
        const auto path=mergeDirectionLocalPath(qs(value),true);
#else
        const auto path=mergeDirectionLocalPath(qs(value),false);
#endif
        if(!path)return {};
        const auto observed=PatchSelectedInput::readDirectory(*path);if(!observed||observed->canonical!=*path||observed->identity.isEmpty())return {};
        result+=QByteArray::number(observed->identity.size())+":"+observed->identity;
    }return result;
}
void MainWindow::queryMaintenanceTask(gitdock::v1::MaintenanceTaskKind kind){
    using namespace gitdock::v1;
    if(!hasRepo_||active_||kind==MAINTENANCE_TASK_KIND_UNSPECIFIED)return;
    leavePreview();pages_->setCurrentWidget(historyPage_);Request q;auto *v=q.mutable_maintenance_task();v->set_tree_id(repo_.tree_id());v->set_kind(kind);
    Job job{Kind::MaintenanceTask,std::move(q)};
    if(kind==MAINTENANCE_TASK_KIND_MIDX_VERIFY){
        if(pending_||!handshaken_||!core_.ready())return;
        MidxTaskScope scope;scope.navigation=midxTaskNavigation_;scope.repository=repo_.repo_id();scope.tree=repo_.tree_id();scope.head=repo_.head_oid();scope.root=repo_.root();scope.git=repo_.git_dir();scope.common=repo_.common_dir();scope.format=repo_.object_format();scope.physical=midxTaskPhysical();
        if(scope.physical.isEmpty()){setStatus(tr("无法核验当前多包索引仓库身份；未执行。"));return;}job.midxTaskScope=scope;
    }queue(std::move(job));
}
bool MainWindow::midxTaskViewOwns(const Job &job) const{
    const auto &s=job.midxTaskScope;return job.kind==Kind::MaintenanceTask&&s&&job.request.has_maintenance_task()&&job.request.maintenance_task().kind()==gitdock::v1::MAINTENANCE_TASK_KIND_MIDX_VERIFY&&
        hasRepo_&&!pending_&&handshaken_&&core_.ready()&&pages_->currentWidget()==historyPage_&&s->navigation==midxTaskNavigation_&&s->repository==repo_.repo_id()&&s->tree==repo_.tree_id()&&s->head==repo_.head_oid()&&s->root==repo_.root()&&s->git==repo_.git_dir()&&s->common==repo_.common_dir()&&s->format==repo_.object_format()&&job.request.maintenance_task().tree_id()==s->tree&&!s->physical.isEmpty()&&midxTaskPhysical()==s->physical;
}
bool MainWindow::midxTaskStatusOwns(const Job &job) const{
    return job.midxTaskScope&&job.midxTaskScope->statusEpoch==midxTaskStatusEpoch_&&(status_->text()==tr("正在只读核验所选多包索引…")||status_->text()==tr("取消已请求，等待核心确认…")||status_->text()==tr("核心已受理取消；等待查询进程退出…"));
}
bool MainWindow::midxTaskCancelAckMayUpdateStatus(const gitdock::v1::Response &r) const{
    return active_&&active_->midxTaskScope&&cancelSent_&&r.has_cancel()&&r.cancel().accepted()&&r.cancel().target_request_id()==active_->request.request_id()&&
        r.request_id()==id_&&r.generation()==generation_&&r.request_id()==active_->midxTaskScope->cancelId&&r.generation()==active_->midxTaskScope->cancelGeneration&&r.generation()==active_->request.generation()+1&&midxTaskViewOwns(*active_)&&midxTaskStatusOwns(*active_)&&status_->text()==tr("取消已请求，等待核心确认…");
}
void MainWindow::completeMidxTask(const Job &job,const gitdock::v1::Response &r,bool current){
    using namespace gitdock::v1;
    const bool bound=r.request_id()==job.request.request_id()&&r.generation()==job.request.generation();
    if(!current||!bound||!midxTaskViewOwns(job)||!midxTaskStatusOwns(job)){
        if(bound&&!pending_&&midxTaskStatusOwns(job))setStatus(tr("原多包索引验证已结束；未应用旧结果。"));return;
    }
    if(r.has_failure()){setStatus(tr("多包索引验证未取得完整结果；不进入后续写入或清理。"));return;}
    if(!r.has_maintenance_task()){offline(tr("多包索引验证回应不一致。"));return;}
    const auto &v=r.maintenance_task();const auto &q=job.request.maintenance_task();
    const bool base=v.tree_id()==q.tree_id()&&v.kind()==q.kind()&&!v.dependent_write_authorized()&&v.generated_layers()==0;
    const bool busy=v.busy()&&!v.captured()&&!v.task_completed()&&!v.readback_verified()&&!v.native_verify_attempted()&&!v.native_verify_exit_code_known()&&v.native_verify_exit_code()==0&&!v.private_verifier_inputs_unchanged()&&!v.source_unchanged()&&v.verification_state()==MAINTENANCE_VERIFIER_STATE_UNKNOWN;
    const bool missing=!v.busy()&&v.captured()&&!v.task_completed()&&!v.readback_verified()&&!v.native_verify_attempted()&&!v.native_verify_exit_code_known()&&v.native_verify_exit_code()==0&&!v.private_verifier_inputs_unchanged()&&v.source_unchanged()&&v.verification_state()==MAINTENANCE_VERIFIER_STATE_NOT_RUN;
    const bool attempted=!v.busy()&&v.captured()&&v.task_completed()&&v.native_verify_attempted()&&v.private_verifier_inputs_unchanged()&&v.source_unchanged();
    const bool passed=attempted&&v.native_verify_exit_code_known()&&v.native_verify_exit_code()==0&&v.readback_verified()&&v.verification_state()==MAINTENANCE_VERIFIER_STATE_PASSED;
    const bool rejected=attempted&&v.native_verify_exit_code_known()&&v.native_verify_exit_code()!=0&&!v.readback_verified()&&v.verification_state()==MAINTENANCE_VERIFIER_STATE_NATIVE_REJECTED;
    const bool unknown=attempted&&!v.native_verify_exit_code_known()&&v.native_verify_exit_code()==0&&!v.readback_verified()&&v.verification_state()==MAINTENANCE_VERIFIER_STATE_UNKNOWN;
    if(!base||!(busy||missing||passed||rejected||unknown)){offline(tr("多包索引验证证据不一致；没有后续授权。"));return;}
    setStatus(rejected?tr("多包索引实际原生验证未通过；没有后续写入或清理授权。"):qs(v.result()));
    showMaintenanceTask(v,&job);
}
void MainWindow::showMaintenanceTask(const gitdock::v1::MaintenanceTaskSimulation &task,const Job *origin){
    using namespace gitdock::v1;const auto modalGeneration=generation_,modalNavigation=midxTaskNavigation_;const auto modalPhysical=midxTaskPhysical();
    QDialog dialog(this);dialog.setWindowTitle(tr("仓库维护（独立副本模拟）"));dialog.resize(920,490);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-122"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,2);auto *l=column(left);
    l->addWidget(label(tr("执行模式：手动选择模拟任务")));auto *kind=new QComboBox;
    kind->addItem(tr("提交图更新（独立副本模拟）"),int(gitdock::v1::MAINTENANCE_TASK_KIND_GRAPH_SIMULATION));
    kind->addItem(tr("现有多包索引校验"),int(gitdock::v1::MAINTENANCE_TASK_KIND_MIDX_VERIFY));
    kind->setObjectName("maintenanceTaskKind");kind->setCurrentIndex(kind->findData(int(task.kind())));l->addWidget(kind);
    auto *schedule=new QCheckBox(tr("自动安排后续任务（不可用）"));schedule->setObjectName("maintenanceTaskSchedule");schedule->setEnabled(false);l->addWidget(schedule);
    l->addWidget(label(tr("仅独立副本中的实际 Git 模拟或只读校验。本次结果不登记源仓库任务，不建立调度或执行授权。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,3);auto *r=column(right);
    r->addWidget(label(tr("维护任务阶段（本次观测）"),"section"));
    auto *rows=new QTableWidget(3,3);rows->setObjectName("maintenanceTaskRows");r->addWidget(rows);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setHorizontalHeaderLabels({tr("步骤"),tr("范围"),tr("状态")});rows->horizontalHeader()->setStretchLastSection(true);
    const QStringList steps={tr("捕获"),tr("模拟任务"),tr("验证读回")};
    const QStringList scopes={tr("直接对象及引用"),task.kind()==gitdock::v1::MAINTENANCE_TASK_KIND_GRAPH_SIMULATION?tr("私有提交图"):tr("现有多包索引"),tr("独立副本")};
    const auto verifier=task.verification_state();
    const QString verifyState=task.kind()==MAINTENANCE_TASK_KIND_MIDX_VERIFY?(verifier==MAINTENANCE_VERIFIER_STATE_NATIVE_REJECTED?tr("未通过（实际原生退出 %1）").arg(task.native_verify_exit_code()):verifier==MAINTENANCE_VERIFIER_STATE_PASSED?tr("通过（实际原生退出 0）"):verifier==MAINTENANCE_VERIFIER_STATE_NOT_RUN?tr("未运行"):task.busy()?tr("未运行"):tr("未知")):task.readback_verified()?tr("通过"):tr("未通过/未运行");
    const QStringList states={task.busy()?tr("活动锁：暂停"):task.captured()?tr("完成"):tr("未完成"),task.task_completed()?tr("完成"):tr("未完成/未建立"),verifyState};
    for(int i=0;i<3;++i){rows->setItem(i,0,new QTableWidgetItem(steps[i]));rows->setItem(i,1,new QTableWidgetItem(scopes[i]));rows->setItem(i,2,new QTableWidgetItem(states[i]));}
    auto *status=label(qs(task.result()));status->setObjectName("maintenanceTaskStatus");r->addWidget(status);
    if(task.kind()==MAINTENANCE_TASK_KIND_MIDX_VERIFY){auto *authority=label(tr("依赖结果的后续写入与清理：未授权；不会自动执行。"));authority->setObjectName("maintenanceTaskNoDependentAuthority");r->addWidget(authority);}
    if(task.generated_layers())r->addWidget(label(tr("私有生成并检查的提交图层数：%1").arg(task.generated_layers())));
    r->addWidget(label(tr("未采集源维护历史；不自动执行后续任务。")));
    auto *actions=new QHBoxLayout;outer->addLayout(actions);auto *close=button(tr("关闭"));auto *run=button(tr("运行所选模拟任务"));run->setObjectName("maintenanceTaskRun");close->setObjectName("maintenanceTaskClose");actions->addWidget(close);actions->addWidget(run);
    connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);connect(run,&QPushButton::clicked,&dialog,&QDialog::accept);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&!pending_&&repo_.tree_id()==task.tree_id()&&pages_->currentWidget()==historyPage_){
        const auto selected=static_cast<MaintenanceTaskKind>(kind->currentData().toInt());
        if((origin||selected==MAINTENANCE_TASK_KIND_MIDX_VERIFY)&&(generation_!=modalGeneration||midxTaskNavigation_!=modalNavigation||modalPhysical.isEmpty()||midxTaskPhysical()!=modalPhysical||(origin&&!midxTaskViewOwns(*origin))))return;
        queryMaintenanceTask(selected);
    }
}
