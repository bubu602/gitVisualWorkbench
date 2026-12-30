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
    enum Next{None,Refresh,Verify};Next next=None;QString selected;
    connect(refresh,&QPushButton::clicked,&dialog,[&]{next=Refresh;dialog.accept();});
    connect(verify,&QPushButton::clicked,&dialog,[&]{next=Verify;selected=packList->currentData().toString();dialog.accept();});
    auto *close=button(tr("关闭"));outer->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);
    dialog.exec();
    if(!hasRepo_||active_||pages_->currentWidget()!=historyPage_||repo_.tree_id()!=space.tree_id())return;
    if(next==Refresh){gitdock::v1::Request q;q.mutable_maintenance_space()->set_tree_id(space.tree_id());queue({Kind::MaintenanceSpace,std::move(q)});}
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
