// GD189 historical report identity is session-only, not a new native query,
// on-disk report archive, current-health claim, or write authorization.
namespace {
QByteArray integrityReceiptHash(const std::string &serialized){
    return QCryptographicHash::hash(QByteArray::fromStdString(serialized),QCryptographicHash::Sha256);
}
void appendIntegrityIdentityPart(QByteArray &out,const QByteArray &part){
    out+=QByteArray::number(part.size())+':'+part;
}
bool retainedIntegrityShape(const gitdock::v1::MaintenanceIntegrity &v,const std::string &format){
    using namespace gitdock::v1;
    if((format!="sha1"&&format!="sha256")||v.root_count()>4096||v.rows_size()>4000||v.ByteSizeLong()>2*1024*1024)return false;
    QSet<QString> seen;bool problem=false;
    for(const auto &row:v.rows()){
        const int k=row.kind();const bool object=k==MAINTENANCE_INTEGRITY_KIND_DANGLING||k==MAINTENANCE_INTEGRITY_KIND_UNREACHABLE||k==MAINTENANCE_INTEGRITY_KIND_MISSING;
        const bool typed=row.object_type()=="commit"||row.object_type()=="tree"||row.object_type()=="blob"||row.object_type()=="tag";
        const bool oid=queryPageOid(row.oid(),format);const auto key=QString::number(k)+"|"+qs(row.oid())+"|"+qs(row.object_type());
        if(k<MAINTENANCE_INTEGRITY_KIND_DANGLING||k>MAINTENANCE_INTEGRITY_KIND_OTHER||seen.contains(key)||(object?(!typed||!oid):(!row.object_type().empty()||(!row.oid().empty()&&!oid)))||
            (!v.reachability()&&(k==MAINTENANCE_INTEGRITY_KIND_DANGLING||k==MAINTENANCE_INTEGRITY_KIND_UNREACHABLE)))return false;
        problem|=k>=MAINTENANCE_INTEGRITY_KIND_MISSING;seen.insert(key);
    }
    return !(v.complete()&&problem)&&!(!v.complete()&&v.rows_size()==0);
}
bool sameIntegrityAudit(const TaskAudit::Record &a,const TaskAudit::Record &b){
    return a.id==b.id&&a.repository==b.repository&&a.tree==b.tree&&a.request==b.request&&a.generation==b.generation&&a.action==b.action&&a.state==b.state&&a.error==b.error&&a.started==b.started&&a.finished==b.finished;
}
std::optional<TaskAudit::Record> uniqueIntegrityAudit(TaskAudit &audit,const std::string &tree,quint64 request,quint64 generation,int action){
    if(!audit.fetchScopeMatches(tree)||audit.currentRepository().isEmpty()||audit.currentTree().isEmpty())return {};
    int matches=0;std::optional<TaskAudit::Record> found;
    for(const auto &r:audit.records())if(r.repository==audit.currentRepository()&&r.tree==audit.currentTree()&&r.request==request&&r.generation==generation){
        ++matches;if(r.action==action&&!r.id.isEmpty()&&r.state==TaskAudit::Completed&&r.error==0&&r.started>0&&r.finished>=r.started)found=r;
    }
    return matches==1?found:std::nullopt;
}
}
void MainWindow::clearComponentIntegrityReports(){componentIntegrityReports_.clear();++componentIntegritySession_;}
QByteArray MainWindow::componentIntegritySourceDigest() const{
    if(!hasRepo_||!core_.ready()||repo_.tree_id().empty()||repo_.repo_id().empty()||repo_.root().empty()||repo_.git_dir().empty()||repo_.common_dir().empty()||
       (repo_.object_format()!="sha1"&&repo_.object_format()!="sha256"))return {};
    QByteArray scope("gitdock-integrity-report-source-v1:");
    for(const auto &part:{repo_.repo_id(),repo_.tree_id(),repo_.root(),repo_.git_dir(),repo_.common_dir(),repo_.head_oid(),repo_.object_format()})appendIntegrityIdentityPart(scope,QByteArray::fromStdString(part));
    appendIntegrityIdentityPart(scope,QByteArray::number(componentIntegritySession_));
    return QCryptographicHash::hash(scope,QCryptographicHash::Sha256);
}
QByteArray MainWindow::componentIntegrityIdentity(const ComponentIntegrityReport &record) const{
    QByteArray bytes("gitdock-integrity-report-v1:");
    for(const auto &part:{QByteArray::number(record.request),QByteArray::number(record.generation),QByteArray::number(record.session),QByteArray::number(record.queryEpoch),QByteArray::number(record.observed),record.sourceDigest,record.queryDigest,record.resultDigest})
        appendIntegrityIdentityPart(bytes,part);
    return QCryptographicHash::hash(bytes,QCryptographicHash::Sha256);
}
void MainWindow::retainComponentIntegrityReport(const Job &job,const gitdock::v1::Response &wire,quint64 queryEpoch){
    if(!hasRepo_||active_||pending_||!core_.ready()||!job.request.has_maintenance_integrity()||!wire.has_maintenance_integrity()||
       (job.kind!=Kind::MaintenanceIntegrity&&job.kind!=Kind::IntegrityWorkbench)||!job.request.request_id()||!job.request.generation()||job.request.generation()!=generation_||
       wire.request_id()!=job.request.request_id()||wire.generation()!=job.request.generation())return;
    if(job.kind==Kind::IntegrityWorkbench?(pages_->currentWidget()!=integrityWorkbench_||!queryEpoch||queryEpoch!=integrityEpoch_||queryEpoch!=integritySubmittedEpoch_):(pages_->currentWidget()!=historyPage_||queryEpoch!=0))return;
    const auto &query=job.request.maintenance_integrity();const auto &data=wire.maintenance_integrity();
    const auto source=componentIntegritySourceDigest();
    if(source.size()!=32||query.tree_id()!=repo_.tree_id()||data.tree_id()!=query.tree_id()||data.reachability()!=query.reachability()||data.ignore_reflogs()!=query.ignore_reflogs()||!retainedIntegrityShape(data,repo_.object_format()))return;
    for(const auto &prior:componentIntegrityReports_)if(prior.request==wire.request_id())return; // no duplicate/replayed receipt
    ComponentIntegrityReport record;record.request=wire.request_id();record.generation=wire.generation();record.session=componentIntegritySession_;record.queryEpoch=queryEpoch;
    record.observed=QDateTime::currentMSecsSinceEpoch();record.sourceDigest=source;record.query=query;record.data=data;
    record.queryDigest=integrityReceiptHash(query.SerializeAsString());record.resultDigest=integrityReceiptHash(data.SerializeAsString());record.identity=componentIntegrityIdentity(record);
    record.audit=uniqueIntegrityAudit(core_.taskAudit(),query.tree_id(),record.request,record.generation,gitdock::v1::Request::kMaintenanceIntegrity);
    componentIntegrityReports_.append(std::move(record));if(componentIntegrityReports_.size()>8)componentIntegrityReports_.removeFirst();
}
const MainWindow::ComponentIntegrityReport *MainWindow::componentIntegrityReport(const QByteArray &identity) const{
    if(identity.size()!=32||!hasRepo_||!core_.ready()||active_||pending_)return nullptr;
    const auto source=componentIntegritySourceDigest();const ComponentIntegrityReport *found=nullptr;
    for(const auto &record:componentIntegrityReports_)if(record.identity==identity){if(found)return nullptr;found=&record;}
    if(!found||found->session!=componentIntegritySession_||found->sourceDigest!=source||source.size()!=32||!found->request||!found->generation||found->observed<=0||
       found->query.tree_id()!=repo_.tree_id()||found->data.tree_id()!=found->query.tree_id()||found->data.ignore_reflogs()!=found->query.ignore_reflogs()||found->data.reachability()!=found->query.reachability()||
       found->queryDigest!=integrityReceiptHash(found->query.SerializeAsString())||found->resultDigest!=integrityReceiptHash(found->data.SerializeAsString())||
       componentIntegrityIdentity(*found)!=identity||!retainedIntegrityShape(found->data,repo_.object_format()))return nullptr;
    int count=0;for(const auto &record:componentIntegrityReports_)if(record.request==found->request)++count;
    return count==1?found:nullptr;
}
std::optional<TaskAudit::Record> MainWindow::componentIntegrityAudit(const ComponentIntegrityReport &record){
    if(!record.audit)return {};
    const auto *retained=componentIntegrityReport(record.identity);if(!retained||!retained->audit||!sameIntegrityAudit(*retained->audit,*record.audit))return {};
    const auto current=uniqueIntegrityAudit(core_.taskAudit(),record.query.tree_id(),record.request,record.generation,gitdock::v1::Request::kMaintenanceIntegrity);
    return current&&sameIntegrityAudit(*current,*record.audit)?current:std::nullopt;
}
std::optional<TaskAudit::Record> MainWindow::exactIntegrityDiagnosticAudit(const Job &origin){
    if(!hasRepo_||!core_.ready()||active_||pending_||!origin.request.has_component_diagnostic()||origin.request.component_diagnostic().screen()!=189||
       origin.request.component_diagnostic().tree_id()!=repo_.tree_id()||origin.request.generation()!=generation_)return {};
    return uniqueIntegrityAudit(core_.taskAudit(),repo_.tree_id(),origin.request.request_id(),origin.request.generation(),gitdock::v1::Request::kComponentDiagnostic);
}
void MainWindow::showComponentIntegrityReports(const std::string &tree,QWidget *page,quint64 generation){
    const auto source=componentIntegritySourceDigest();const auto current=[&]{return hasRepo_&&!active_&&!pending_&&core_.ready()&&generation_==generation&&pages_->currentWidget()==page&&repo_.tree_id()==tree&&componentIntegritySourceDigest()==source;};
    if(!current()||source.size()!=32)return;
    QDialog reports(this);reports.setObjectName("componentIntegrityReportCatalog");reports.setWindowTitle(tr("已有完整性报告"));reports.resize(840,480);auto *l=column(&reports);
    l->addWidget(label(tr("只显示本次打开仓库后已核验的历史报告；不是当前健康结论，不重新校验。")));
    auto *list=new QListWidget;list->setObjectName("componentIntegrityReports");list->setSelectionMode(QAbstractItemView::SingleSelection);l->addWidget(list);
    for(const auto &record:componentIntegrityReports_){
        if(!componentIntegrityReport(record.identity))continue;
        auto *item=new QListWidgetItem(tr("%1 · #%2 · %3 · %4 · %5 / %6").arg(QDateTime::fromMSecsSinceEpoch(record.observed,Qt::UTC).toString(Qt::ISODateWithMs)).arg(record.request).arg(visiblePath(qs(repo_.root())),record.data.complete()?tr("限定范围完成"):tr("未完成／异常"),record.query.ignore_reflogs()?tr("忽略日志"):tr("含日志"),record.query.reachability()?tr("可达性"):tr("无可达性")),list);
        item->setData(Qt::UserRole,record.identity);item->setToolTip(QStringLiteral("<qt>%1</qt>").arg(item->text().toHtmlEscaped()));
    }
    auto *open=button(tr("查看所选报告"));open->setObjectName("componentIntegrityOpen");open->setEnabled(false);l->addWidget(open);
    auto selected=[&]()->QByteArray{
        const auto *item=list->currentItem();if(!current()||!item||!item->isSelected()||list->selectedItems().size()!=1)return {};
        const auto id=item->data(Qt::UserRole).toByteArray();return componentIntegrityReport(id)?id:QByteArray{};
    };
    connect(list,&QListWidget::currentRowChanged,&reports,[&](int){open->setEnabled(!selected().isEmpty());});
    connect(list,&QListWidget::itemSelectionChanged,&reports,[&]{open->setEnabled(!selected().isEmpty());});
    QByteArray chosen;connect(open,&QPushButton::clicked,&reports,[&]{chosen=selected();if(!chosen.isEmpty())reports.accept();});
    auto *close=button(tr("关闭"));l->addWidget(close);connect(close,&QPushButton::clicked,&reports,&QDialog::reject);close->setFocus();
    QTimer watch;watch.setInterval(250);connect(&watch,&QTimer::timeout,&reports,[&]{if(!current())reports.reject();else open->setEnabled(!selected().isEmpty());});watch.start();
    const auto accepted=reports.exec()==QDialog::Accepted;watch.stop();
    if(!accepted||!current()||chosen.isEmpty()||chosen!=selected())return;
    const auto *retained=componentIntegrityReport(chosen);if(!retained)return;
    const auto report=*retained; // own exact historical values across modal events
    showMaintenanceIntegrity(report.data,report.observed,report.identity);
}
