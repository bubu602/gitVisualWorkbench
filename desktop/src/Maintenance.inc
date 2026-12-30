// GD-125: one captured statistics result, presentation-only unit changes.
void MainWindow::showMaintenanceSpace(const gitdock::v1::MaintenanceSpace &space){
    QDialog dialog(this);dialog.setWindowTitle(tr("对象空间统计（只读）"));dialog.resize(920,520);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-125"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);
    auto *left=new QWidget;auto *l=column(left);body->addWidget(left,2);
    l->addWidget(label(tr("统计位置：%1/objects").arg(visiblePath(qs(repo_.common_dir())))));
    l->addWidget(label(tr("单位")));auto *units=new QComboBox;units->setObjectName("spaceUnits");
    units->addItems({tr("自动换算"),tr("字节"),tr("KiB"),tr("MiB")});l->addWidget(units);
    auto *packs=new QCheckBox(tr("显示包文件统计"));packs->setChecked(true);l->addWidget(packs);
    auto *loose=new QCheckBox(tr("只显示松散对象"));l->addWidget(loose);
    auto *refresh=button(tr("刷新空间统计"));l->addWidget(refresh);
    l->addWidget(label(tr("文件逻辑字节；不等于磁盘分配空间。共享及间接对象目录不支持。仅在 64 MiB / 10000 文件以内读取独立副本。")));
    l->addStretch();
    auto *right=new QWidget;auto *r=column(right);body->addWidget(right,3);
    r->addWidget(label(tr("空间使用"),"section"));
    auto *table=new QTableWidget(4,3);table->setObjectName("maintenanceSpaceRows");r->addWidget(table);
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);table->setHorizontalHeaderLabels({tr("类别"),tr("数量"),tr("占用")});
    table->horizontalHeader()->setStretchLastSection(true);
    auto *packList=new QComboBox;packList->setObjectName("maintenancePackList");
    for(const auto &id:space.pack_ids())packList->addItem("pack-"+qs(id)+".idx",qs(id));
    r->addWidget(label(tr("包索引")));r->addWidget(packList);
    auto *verify=button(tr("校验所选包"));verify->setEnabled(packList->count()>0);r->addWidget(verify);
    auto *index=button(tr("读取所选包索引"));index->setEnabled(packList->count()>0);r->addWidget(index);
    auto *prune=button(tr("清理已打包副本（仅预览）"));r->addWidget(prune);
    auto *graph=button(tr("验证提交图索引"));r->addWidget(graph);
    auto *midx=button(tr("验证多包索引"));r->addWidget(midx);
    auto *integrity=button(tr("仓库完整性（限定范围）"));r->addWidget(integrity);
    auto *repack=button(tr("重新打包（独立副本模拟）"));r->addWidget(repack);
    auto *packRefs=button(tr("打包引用（独立副本模拟）"));r->addWidget(packRefs);
    auto *raw=button(tr("原始输出（脱敏统计）"));r->addWidget(raw);
    auto *output=label("");output->setTextFormat(Qt::PlainText);output->hide();r->addWidget(output);
    connect(raw,&QPushButton::clicked,&dialog,[&]{
        output->setText(QString("count: %1\nin-pack: %2\npacks: %3\nprune-packable: %4").arg(space.loose_count()).arg(space.packed_count()).arg(space.pack_count()).arg(space.prune_packable()));output->setVisible(!output->isVisible());
    });
    auto format=[&](qulonglong n){int u=units->currentIndex();if(u==0)u=n>=1048576?3:n>=1024?2:1;
        if(u==1)return QString::number(n)+" B";return QString::number(double(n)/(u==2?1024:1048576),'f',2)+(u==2?" KiB":" MiB");};
    auto render=[&]{
        const QStringList classes={tr("已打包对象"),tr("松散对象"),tr("包文件（含索引）"),tr("无效文件")};
        const QStringList counts={QString::number(space.packed_count()),QString::number(space.loose_count()),QString::number(space.pack_count()),"0"};
        const QStringList sizes={format(space.pack_bytes()),format(space.loose_bytes()),tr("已统计"),format(0)};
        for(int i=0;i<4;++i){table->setItem(i,0,new QTableWidgetItem(classes[i]));table->setItem(i,1,new QTableWidgetItem(counts[i]));table->setItem(i,2,new QTableWidgetItem(sizes[i]));table->setRowHidden(i,(i==0||i==2)&&(!packs->isChecked()||loose->isChecked())||(i==3&&loose->isChecked()));}
    };
    connect(units,&QComboBox::currentIndexChanged,&dialog,[&](int){render();});
    connect(packs,&QCheckBox::toggled,&dialog,[&](bool){render();});connect(loose,&QCheckBox::toggled,&dialog,[&](bool){render();});render();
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
    auto *close=button(tr("关闭"));outer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    dialog.exec();
    if(!hasRepo_||active_||pages_->currentWidget()!=historyPage_||repo_.tree_id()!=space.tree_id())return;
    if(next==Refresh){gitdock::v1::Request q;q.mutable_maintenance_space()->set_tree_id(space.tree_id());queue({Kind::MaintenanceSpace,std::move(q)});}
    if(next==Repack){gitdock::v1::Request q;q.mutable_maintenance_repack_preview()->set_tree_id(space.tree_id());queue({Kind::MaintenanceRepackPreview,std::move(q)});}
    if(next==PackRefs){gitdock::v1::Request q;q.mutable_maintenance_pack_refs_preview()->set_tree_id(space.tree_id());queue({Kind::MaintenancePackRefsPreview,std::move(q)});}
    if(next==Integrity){gitdock::v1::Request q;auto *v=q.mutable_maintenance_integrity();v->set_tree_id(space.tree_id());v->set_reachability(true);queue({Kind::MaintenanceIntegrity,std::move(q)});}
    if(next==Graph){gitdock::v1::Request q;q.mutable_maintenance_graph()->set_tree_id(space.tree_id());queue({Kind::MaintenanceGraph,std::move(q)});}
    if(next==Midx){gitdock::v1::Request q;q.mutable_maintenance_midx()->set_tree_id(space.tree_id());queue({Kind::MaintenanceMidx,std::move(q)});}
    if(next==Prune){gitdock::v1::Request q;q.mutable_maintenance_prune_packed()->set_tree_id(space.tree_id());queue({Kind::MaintenancePrunePacked,std::move(q)});}
    if(next==Index&&!selected.isEmpty()){gitdock::v1::Request q;auto *p=q.mutable_maintenance_index();p->set_tree_id(space.tree_id());p->set_pack_id(utf8(selected));queue({Kind::MaintenanceIndex,std::move(q)});}
    if(next==Verify&&!selected.isEmpty()){gitdock::v1::Request q;auto *p=q.mutable_maintenance_pack();p->set_tree_id(space.tree_id());p->set_pack_id(utf8(selected));queue({Kind::MaintenancePack,std::move(q)});}
}
// GD-132: object rows are emitted only following a successful verify-pack.
void MainWindow::showMaintenancePack(const gitdock::v1::MaintenancePack &pack){
    QDialog dialog(this);dialog.setWindowTitle(tr("校验包文件（只读）"));dialog.resize(990,560);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-132"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,2);auto *l=column(left);
    l->addWidget(label(tr("包索引")));l->addWidget(label("pack-"+qs(pack.pack_id())+".idx"));
    l->addWidget(label(tr("校验输出")));auto *mode=new QComboBox;mode->addItems({tr("逐对象详情"),tr("仅统计")});l->addWidget(mode);
    l->addWidget(label(tr("独立副本校验；不修改包文件。限制 64 MiB 和 5000 项。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,3);auto *r=column(right);
    auto *status=label(pack.verified()?tr("校验通过：已核验 %1 个对象").arg(pack.rows_size()):pack.missing_pair()?tr("校验失败：所选包索引或关联包文件缺失"):tr("校验失败：所选包未通过完整校验"));
    status->setObjectName("maintenancePackStatus");r->addWidget(status);
    auto *summary=new QTableWidget(4,3);summary->setEditTriggers(QAbstractItemView::NoEditTriggers);
    summary->setHorizontalHeaderLabels({tr("对象类型"),tr("数量"),tr("状态")});r->addWidget(summary);
    const QStringList types={"commit","tree","blob","tag"};
    for(int i=0;i<types.size();++i){int count=0;for(const auto &o:pack.rows())if(qs(o.object_type())==types[i])++count;
        summary->setItem(i,0,new QTableWidgetItem(types[i]));summary->setItem(i,1,new QTableWidgetItem(pack.verified()?QString::number(count):QString("—")));
        summary->setItem(i,2,new QTableWidgetItem(pack.verified()?tr("通过"):tr("未完成")));}
    auto *raw=button(tr("原始输出（脱敏）"));r->addWidget(raw);auto *rawText=new QTextEdit;rawText->setReadOnly(true);rawText->hide();r->addWidget(rawText);
    connect(raw,&QPushButton::clicked,&dialog,[&]{QStringList lines;for(const auto &o:pack.rows())lines<<QString("%1 %2 %3 %4 %5").arg(qs(o.oid()),qs(o.object_type())).arg(o.bytes()).arg(o.packed_bytes()).arg(o.offset());
        rawText->setPlainText(pack.verified()?lines.join("\n"):tr("所选包未通过完整校验；没有发布偏移。"));rawText->setVisible(!rawText->isVisible());});

    auto *rows=new QTableWidget(pack.rows_size(),5);rows->setObjectName("maintenancePackRows");r->addWidget(rows);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setSortingEnabled(false);
    rows->setHorizontalHeaderLabels({tr("对象"),tr("类型"),tr("字节"),tr("压缩字节"),tr("偏移（字节）")});
    for(int i=0;i<pack.rows_size();++i){const auto &o=pack.rows(i);QStringList cols={qs(o.oid()),qs(o.object_type()),QString::number(o.bytes()),QString::number(o.packed_bytes()),QString::number(o.offset())};
        for(int j=0;j<cols.size();++j)rows->setItem(i,j,new QTableWidgetItem(cols[j]));}
    rows->setSortingEnabled(true);rows->setSelectionBehavior(QAbstractItemView::SelectRows);
    connect(mode,&QComboBox::currentIndexChanged,&dialog,[&](int i){rows->setVisible(i==0);});
    auto *copy=button(tr("复制所选对象标识"));copy->setEnabled(false);r->addWidget(copy);
    connect(rows,&QTableWidget::itemSelectionChanged,&dialog,[&]{copy->setEnabled(pack.verified()&&rows->currentRow()>=0);});
    connect(copy,&QPushButton::clicked,&dialog,[&]{if(auto *cell=rows->item(rows->currentRow(),0))QApplication::clipboard()->setText(cell->text());});
    auto *close=button(tr("关闭"));outer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
}

// GD-133: offsets and CRC fields only after paired-pack validation. The
// dedicated details dialog preserves the selected index row and scroll state.
void MainWindow::showMaintenanceIndex(const gitdock::v1::MaintenanceIndex &index){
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
    auto *status=label(index.verified()?tr("索引记录：%1 项，关联包已校验").arg(index.rows_size()):index.missing_pair()?tr("索引读取未完成：索引或关联包缺失"):tr("索引读取未完成：索引或关联包未通过校验"));
    status->setObjectName("maintenanceIndexStatus");r->addWidget(status);
    auto *rows=new QTableWidget(index.rows_size(),3);rows->setObjectName("maintenanceIndexRows");r->addWidget(rows);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setSelectionBehavior(QAbstractItemView::SelectRows);
    rows->setHorizontalHeaderLabels({tr("对象"),tr("字节偏移"),tr("校验字段")});rows->horizontalHeader()->setStretchLastSection(true);
    auto render=[&]{
        QVector<int> sequence;for(int i=0;i<index.rows_size();++i)sequence.append(i);
        if(order->currentIndex()==1)std::sort(sequence.begin(),sequence.end(),[&](int a,int b){return index.rows(a).offset()<index.rows(b).offset();});
        for(int i=0;i<sequence.size();++i){const auto &o=index.rows(sequence[i]);auto *oid=new QTableWidgetItem(qs(o.oid()));oid->setData(Qt::UserRole,sequence[i]);rows->setItem(i,0,oid);
            rows->setItem(i,1,new QTableWidgetItem(QString::number(o.offset())));
            rows->setItem(i,2,new QTableWidgetItem(o.crc32().empty()?tr("未提供"):qs(o.crc32())));}
    };
    render();connect(order,&QComboBox::currentIndexChanged,&dialog,[&](int){render();});
    connect(offsets,&QCheckBox::toggled,&dialog,[&](bool v){rows->setColumnHidden(1,!v);});
    connect(checksums,&QCheckBox::toggled,&dialog,[&](bool v){rows->setColumnHidden(2,!v);});
    auto *detail=button(tr("查看对象详情"));detail->setObjectName("maintenanceIndexDetail");r->addWidget(detail);detail->setEnabled(false);
    connect(rows,&QTableWidget::itemSelectionChanged,&dialog,[&]{detail->setEnabled(index.verified()&&rows->currentRow()>=0);});
    connect(detail,&QPushButton::clicked,&dialog,[&]{
        auto *item=rows->item(rows->currentRow(),0);if(!index.verified()||!item)return;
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
        QStringList lines;for(const auto &o:index.rows())lines<<QString("%1 %2 %3").arg(o.offset()).arg(qs(o.oid()),o.crc32().empty()?QString():QString("(%1)").arg(qs(o.crc32())));
        output->setPlainText(index.verified()?lines.join("\n"):tr("校验未通过；未发布索引位置。"));output->setVisible(!output->isVisible());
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
    auto *actions=new QHBoxLayout;outer->addLayout(actions);auto *cancel=button(tr("取消"));auto *refresh=button(tr("重新预览可清理项"));actions->addWidget(cancel);actions->addWidget(refresh);
    connect(cancel,&QPushButton::clicked,&dialog,&QDialog::reject);connect(refresh,&QPushButton::clicked,&dialog,&QDialog::accept);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&repo_.tree_id()==preview.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request q;q.mutable_maintenance_prune_packed()->set_tree_id(preview.tree_id());queue({Kind::MaintenancePrunePacked,std::move(q)});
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

// GD-124: bounded scope and typed problem rows. Never label overall repo healthy.
void MainWindow::showMaintenanceIntegrity(const gitdock::v1::MaintenanceIntegrity &data){
    QDialog dialog(this);dialog.setWindowTitle(tr("仓库完整性（限定范围、只读）"));dialog.resize(960,550);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-124"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,2);auto *l=column(left);
    l->addWidget(label(tr("检查范围")));l->addWidget(label(tr("当前直接对象库及已安全捕获的引用、暂存索引")));
    l->addWidget(label(tr("报告级别")));l->addWidget(label(tr("限定范围完整检查：不代表全部仓库健康")));
    auto *reach=new QCheckBox(tr("验证可达性"));reach->setChecked(data.reachability());l->addWidget(reach);
    auto *ignore=new QCheckBox(tr("忽略引用日志"));ignore->setChecked(data.ignore_reflogs());l->addWidget(ignore);
    l->addWidget(label(tr("不检查间接、共享、浅克隆或部分克隆对象库。源对象、引用、日志及索引不写入；异常或超限不输出完整健康结论。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,3);auto *r=column(right);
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
    auto *rows=new QTableWidget(data.rows_size(),3);rows->setObjectName("maintenanceIntegrityRows");r->addWidget(rows);
    rows->setHorizontalHeaderLabels({tr("问题"),tr("对象类型"),tr("对象标识")});rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setSelectionBehavior(QAbstractItemView::SelectRows);
    rows->horizontalHeader()->setStretchLastSection(true);
    auto type=[&](int kind){if(kind==gitdock::v1::MAINTENANCE_INTEGRITY_KIND_DANGLING)return tr("悬空");
        if(kind==gitdock::v1::MAINTENANCE_INTEGRITY_KIND_UNREACHABLE)return tr("不可达");
        if(kind==gitdock::v1::MAINTENANCE_INTEGRITY_KIND_MISSING)return tr("缺失");
        if(kind==gitdock::v1::MAINTENANCE_INTEGRITY_KIND_DAMAGED)return tr("损坏或错误");
        if(kind==gitdock::v1::MAINTENANCE_INTEGRITY_KIND_WARNING)return tr("警告");return tr("其他异常");};
    for(int i=0;i<data.rows_size();++i){const auto &o=data.rows(i);
        rows->setItem(i,0,new QTableWidgetItem(type(o.kind())));
        rows->setItem(i,1,new QTableWidgetItem(qs(o.object_type())));rows->setItem(i,2,new QTableWidgetItem(qs(o.oid())));}
    auto refilter=[&](bool commitsOnly){int k=filter->currentData().toInt();for(int i=0;i<data.rows_size();++i){const auto &o=data.rows(i);bool keep=k==0||o.kind()==k||(k==gitdock::v1::MAINTENANCE_INTEGRITY_KIND_WARNING&&o.kind()==gitdock::v1::MAINTENANCE_INTEGRITY_KIND_OTHER);
        rows->setRowHidden(i,!keep||(commitsOnly&&o.object_type()!="commit"));}};
    connect(filter,&QComboBox::currentIndexChanged,&dialog,[&](int){refilter(false);});
    auto *dangling=button(tr("查看悬空提交"));r->addWidget(dangling);connect(dangling,&QPushButton::clicked,&dialog,[&]{filter->setCurrentIndex(1);refilter(true);});
    auto *copy=button(tr("复制完整对象标识"));r->addWidget(copy);copy->setEnabled(false);
    connect(rows,&QTableWidget::itemSelectionChanged,&dialog,[&]{auto *cell=rows->item(rows->currentRow(),2);copy->setEnabled(cell&&!cell->text().isEmpty());});
    connect(copy,&QPushButton::clicked,&dialog,[&]{if(auto *cell=rows->item(rows->currentRow(),2))QApplication::clipboard()->setText(cell->text());});
    auto *raw=button(tr("已脱敏诊断输出"));r->addWidget(raw);auto *text=new QTextEdit;text->hide();text->setReadOnly(true);r->addWidget(text);
    connect(raw,&QPushButton::clicked,&dialog,[&]{QStringList lines;for(const auto &o:data.rows())lines<<type(o.kind())+" "+qs(o.object_type())+" "+qs(o.oid());text->setPlainText(lines.join("\n"));text->setVisible(!text->isVisible());});
    auto *actions=new QHBoxLayout;outer->addLayout(actions);auto *close=button(tr("关闭"));auto *refresh=button(tr("重新检查"));actions->addWidget(close);actions->addWidget(refresh);
    connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);connect(refresh,&QPushButton::clicked,&dialog,&QDialog::accept);
    if(dialog.exec()==QDialog::Accepted&&hasRepo_&&!active_&&repo_.tree_id()==data.tree_id()&&pages_->currentWidget()==historyPage_){
        gitdock::v1::Request q;auto *v=q.mutable_maintenance_integrity();v->set_tree_id(data.tree_id());v->set_reachability(reach->isChecked());v->set_ignore_reflogs(ignore->isChecked());queue({Kind::MaintenanceIntegrity,std::move(q)});
    }
}

// GD-131: actual sandbox-only repack simulation; no source execute action.
void MainWindow::showMaintenanceRepackPreview(const gitdock::v1::MaintenanceRepackPreview &preview){
    QDialog dialog(this);dialog.setWindowTitle(tr("重新打包（独立副本模拟）"));dialog.resize(920,520);
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-131"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,2);auto *l=column(left);
    l->addWidget(label(tr("对象范围")));l->addWidget(label(tr("已安全捕获的引用/日志根与暂存索引")));
    l->addWidget(label(tr("打包方式")));l->addWidget(label(tr("合并打包（独立副本模拟）")));
    auto *retain=new QCheckBox(tr("保留原有包文件（强制）"));retain->setChecked(true);retain->setEnabled(false);l->addWidget(retain);
    auto *remove=new QCheckBox(tr("删除冗余包（不可用）"));remove->setEnabled(false);l->addWidget(remove);
    l->addWidget(label(tr("命令预览：git repack -a")));l->addWidget(label(tr("模拟结果不代表源仓库已锁定或获得执行授权，不执行后续清理。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,3);auto *r=column(right);
    auto *status=label(preview.verified()?tr("独立副本模拟已校验，保留原包；未改动源仓库"):tr("模拟未通过，不能生成计划"));
    status->setObjectName("maintenanceRepackStatus");r->addWidget(status);
    r->addWidget(label(tr("空间检查（逻辑字节，模拟副本）"),"section"));
    auto *summary=new QTableWidget(3,2);summary->setEditTriggers(QAbstractItemView::NoEditTriggers);summary->setHorizontalHeaderLabels({tr("项目"),tr("当前值")});r->addWidget(summary);
    const QStringList keys={tr("原包与索引"),tr("模拟后包与索引"),tr("模拟前私有存储可用空间")};
    const QStringList values={QString::number(preview.before_bytes()),QString::number(preview.after_bytes()),QString::number(preview.available_bytes())};
    for(int i=0;i<3;++i){summary->setItem(i,0,new QTableWidgetItem(keys[i]));summary->setItem(i,1,new QTableWidgetItem(values[i]+" B"));}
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
    auto *outer=new QVBoxLayout(&dialog);outer->addWidget(label(tr("维护与诊断 / GD-128"),"section"));
    auto *body=new QHBoxLayout;outer->addLayout(body);auto *left=new QWidget;body->addWidget(left,2);auto *l=column(left);
    l->addWidget(label(tr("存储格式")));l->addWidget(label(tr("files（直接存储）")));
    l->addWidget(label(tr("范围")));l->addWidget(label(tr("捕获的可打包直接引用")));
    auto *retain=new QCheckBox(tr("打包后保留松散引用（强制）"));retain->setChecked(true);retain->setEnabled(false);l->addWidget(retain);
    auto *autoMode=new QCheckBox(tr("自动维护（不可用）"));autoMode->setEnabled(false);l->addWidget(autoMode);
    l->addWidget(label(tr("命令预览：git pack-refs --all --no-prune")));l->addWidget(label(tr("实际 Git 在安全替代名称的独立副本中模拟。原引用名称、对象指向和松散引用不写入或删除。")));l->addStretch();
    auto *right=new QWidget;body->addWidget(right,3);auto *r=column(right);
    auto *status=label(preview.verified()?tr("模拟映射与保留松散引用验证已通过：%1 项").arg(preview.direct_count()):tr("模拟未完成，不授权执行"));
    status->setObjectName("maintenancePackRefsStatus");r->addWidget(status);
    auto *rows=new QTableWidget(preview.rows_size(),4);rows->setObjectName("maintenancePackRefsRows");r->addWidget(rows);
    rows->setEditTriggers(QAbstractItemView::NoEditTriggers);rows->setHorizontalHeaderLabels({tr("引用"),tr("对象标识"),tr("现有存储"),tr("模拟处理")});
    rows->horizontalHeader()->setStretchLastSection(true);
    for(int i=0;i<preview.rows_size();++i){const auto &p=preview.rows(i);
        const QString storage=p.symbolic()?tr("符号引用"):p.loose()?(p.packed()?tr("松散 / 已打包"):tr("松散")):tr("已打包");
        const QStringList cols={qs(p.display_name()),qs(p.oid()),storage,p.candidate()?tr("模拟打包并保留"):tr("保留")};
        for(int j=0;j<cols.size();++j)rows->setItem(i,j,new QTableWidgetItem(cols[j]));}
    auto *close=button(tr("关闭模拟结果"));outer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);dialog.exec();
}
