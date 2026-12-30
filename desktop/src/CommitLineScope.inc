// Metadata-only exact selected line scope and shared range validator. A
// value outside the actual observed line count remains visibly invalid;
// never silently clamp it to a different selection and launch blame.
namespace {
struct CommitLineRangeControls {
    QSpinBox *start=nullptr,*end=nullptr;
    QPushButton *go=nullptr;
    uint32_t total=0;
    bool enabled=false;
    bool valid()const{
        return enabled&&start&&end&&start->hasAcceptableInput()&&end->hasAcceptableInput()&&
            start->value()>0&&end->value()>=start->value()&&uint32_t(end->value())<=total&&end->value()-start->value()<101;
    }
};
CommitLineRangeControls addCommitLineRange(QDialog *dialog,QVBoxLayout *l,uint32_t total,uint32_t first,uint32_t last,bool available){
    CommitLineRangeControls c;c.total=total;c.enabled=available;
    c.start=new QSpinBox(dialog);c.end=new QSpinBox(dialog);
    c.start->setRange(1,65536);c.end->setRange(1,65536);
    c.start->setKeyboardTracking(true);c.end->setKeyboardTracking(true);
    c.start->setObjectName("componentBlameStart");c.end->setObjectName("componentBlameEnd");
    c.start->setValue(int(std::clamp(first,1u,65536u)));c.end->setValue(int(std::clamp(last,1u,65536u)));
    c.start->setEnabled(available);c.end->setEnabled(available);
    l->addWidget(label(QObject::tr("起始行")));l->addWidget(c.start);l->addWidget(label(QObject::tr("结束行")));l->addWidget(c.end);
    auto *status=label({},"info");status->setObjectName("componentBlameRangeStatus");l->addWidget(status);
    c.go=button(QObject::tr("读取选定行"));c.go->setObjectName("componentBlameRun");l->addWidget(c.go);
    const auto update=[c,status]{
        const bool valid=c.valid();c.go->setEnabled(valid);
        if(!c.enabled){status->setText(QObject::tr("没有可查询的文本行范围；不会执行行归属查询。"));return;}
        status->setText(valid?QObject::tr("有效范围：1 至 %1 行；本次最多 101 行。").arg(c.total):
            QObject::tr("选择超出有效范围：1 至 %1 行，结束行不得早于起始行，每次最多 101 行。重新选择后才可查询。").arg(c.total));
    };
    QObject::connect(c.start,&QSpinBox::valueChanged,dialog,[update](int){update();});
    QObject::connect(c.end,&QSpinBox::valueChanged,dialog,[update](int){update();});
    QObject::connect(c.start,&QSpinBox::textChanged,dialog,[update](const QString &){update();});
    QObject::connect(c.end,&QSpinBox::textChanged,dialog,[update](const QString &){update();});
    update();return c;
}
}

void MainWindow::showCommitLineScope(const gitdock::v1::CommitLineScopeQuery &q,const gitdock::v1::CommitLineScope &s,bool openFile){
    if(!hasRepo_||q.tree_id()!=repo_.tree_id()||qs(q.oid())!=detailOid_||pages_->currentWidget()!=historyPage_)return;
    const auto gen=generation_;const auto width=repo_.object_format()=="sha256"?64u:40u;
    auto oid=[width](const std::string &id){return id.size()==width&&id.find_first_not_of("0123456789abcdef")==std::string::npos&&id.find_first_not_of('0')!=std::string::npos;};
    const bool text=s.status()=="text",empty=s.status()=="empty",binary=s.status()=="binary",limited=s.status()=="limited";
    const bool missingObject=s.status()=="missing_object",missingPath=s.status()=="missing_path",unsupported=s.status()=="unsupported_entry";
    const bool regular=s.mode()==0100644||s.mode()==0100755;
    const bool sizeBounded=s.byte_size()<=128u*1024u;
    const bool validCommon=s.has_query()&&s.query().SerializeAsString()==q.SerializeAsString()&&oid(q.oid())&&
        !q.path_key().empty()&&q.path_key().size()<=4096&&q.path_key().find('\0')==std::string::npos&&
        (q.expected_blob_oid().empty()||s.blob_oid()==q.expected_blob_oid())&&s.history_not_shallow()!=repo_.shallow()&&
        (missingPath?(s.blob_oid().empty()&&s.mode()==0):oid(s.blob_oid()));
    const bool validShape=
        (text&&regular&&s.bytes_verified()&&s.byte_size()>0&&sizeBounded&&s.total_lines()>0&&s.total_lines()<=65536&&s.total_lines()<=s.byte_size())||
        (empty&&regular&&s.bytes_verified()&&s.byte_size()==0&&s.total_lines()==0)||
        (binary&&regular&&s.bytes_verified()&&s.byte_size()>0&&sizeBounded&&s.total_lines()==0)||
        (limited&&regular&&s.byte_size()>0&&s.total_lines()==0&&(s.bytes_verified()==sizeBounded))||
        ((missingObject&&regular||missingPath&&s.mode()==0||unsupported&&!regular&&s.mode()!=0)&&!s.bytes_verified()&&s.byte_size()==0&&s.total_lines()==0);
    if(!validCommon||!validShape||(openFile&&(!oid(q.expected_blob_oid())||!regular))){offline(tr("行范围元数据与选定提交、路径或对象不一致"));return;}
    if(openFile&&(text||empty)){
        // Only an actual verified ordinary text/empty blob can advance to
        // the preexisting historical content query. It re-reads the fixed
        // commit/path, never uses the working file or initiates a fetch.
        if(active_||generation_!=gen)return;
        gitdock::v1::Request r;auto *f=r.mutable_commit_file_context();f->set_tree_id(q.tree_id());f->set_oid(q.oid());f->set_path_key(q.path_key());f->set_center_line(1);f->set_radius(50);
        queue({Kind::CommitFileContext,std::move(r)});return;
    }
    QDialog dialog(this);dialog.resize(820,500);
    dialog.setWindowTitle(openFile?tr("固定提交文件 · 内容不可读取"):tr("逐行追溯 · 固定文件范围"));
    if(openFile)dialog.setObjectName("commitTreeUnavailableObject");
    auto *l=column(&dialog);
    auto *detail=label(tr("固定提交：%1\n文件：%2\n对象：%3\n模式：%4 · %5").arg(qs(q.oid()),qs(s.display_path()),qs(s.blob_oid()).isEmpty()?tr("不可用"):qs(s.blob_oid()),QString::number(s.mode(),8),s.bytes_verified()?tr("%1 字节（对象已校验）").arg(s.byte_size()):tr("未核验正文")));detail->setObjectName("commitLineScopeDetail");l->addWidget(detail);
    QString why=text?(s.history_not_shallow()?tr("实际文本共 %1 行。请选择有效行范围后才读取归属。").arg(s.total_lines()):tr("浅克隆历史不完整；保留固定文件信息，禁止行追溯。")):
        empty?tr("空文件（0 行）；没有可上溯的行。"):binary?tr("二进制或非 UTF-8 文件；正文不展示，禁止行追溯。"):
        limited?tr("超过文本或行数安全预算；不展示部分行范围。"):missingObject?tr("提交树记录的对象尚不可读取；不会下载或将其当作空文件。"):
        missingPath?tr("选定提交中没有此路径；不以当前工作区文件替代。"):tr("所选条目不是普通文件；不读取链接或子模块正文。");
    auto *state=label(why,"info");state->setObjectName("commitLineScopeState");l->addWidget(state);
    const auto controls=addCommitLineRange(&dialog,l,s.total_lines(),1,1,text&&s.history_not_shallow());
    // Parent/origin cannot be known until actual blame succeeds, including
    // when the selected blob is binary/missing or a root commit.
    auto *previous=button(tr("追溯上一个版本"));previous->setObjectName("commitBlamePrevious");previous->setEnabled(false);l->addWidget(previous);
    connect(controls.go,&QPushButton::clicked,&dialog,&QDialog::accept);
    int action=0;
    auto *back=button(tr("返回固定文件树"));back->setObjectName("commitLineScopeBack");l->addWidget(back);
    connect(back,&QPushButton::clicked,&dialog,[&]{action=1;dialog.accept();});
    if(missingObject){
        l->addWidget(label(tr("可以另行选择已配置远端并查看抓取前安全复核。不会自动联网，也不能保证该远端含有选定对象；没有把缺失对象替换成空文件或工作区内容。")));
        auto *fetch=button(tr("选择远端 · 抓取前安全复核（只读）"));fetch->setObjectName("commitMissingObjectFetchReview");l->addWidget(fetch);
        connect(fetch,&QPushButton::clicked,&dialog,[&]{action=2;dialog.accept();});
    }
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&dialog,&QDialog::reject);close->setFocus();
    if(dialog.exec()!=QDialog::Accepted||!hasRepo_||active_||generation_!=gen||repo_.tree_id()!=q.tree_id()||detailOid_!=qs(q.oid())||pages_->currentWidget()!=historyPage_)return;
    if(action==1){const auto split=q.path_key().rfind('/');requestCommitTree(split==std::string::npos?std::string{}:q.path_key().substr(0,split));return;}
    if(action==2&&missingObject){
        // Same exact repository, no endpoint/credential selection yet and
        // no live operation: enter the existing redacted fetch review route.
        remoteReviewTab_=1;gitdock::v1::Request r;r.mutable_remote_config()->set_tree_id(q.tree_id());queue({Kind::RemoteConfig,std::move(r)});return;
    }
    if(openFile||!controls.valid()||repo_.shallow())return;
    gitdock::v1::Request r;auto *b=r.mutable_commit_blame();b->set_tree_id(q.tree_id());b->set_oid(q.oid());b->set_path_key(q.path_key());b->set_start_line(controls.start->value());b->set_end_line(controls.end->value());queue({Kind::CommitBlame,std::move(r)});
}
