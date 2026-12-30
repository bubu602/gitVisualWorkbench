#include "MainWindow.h"
#include <QApplication>
#include <QCryptographicHash>
#include <QDialog>
#include <QDirIterator>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QMessageBox>
#include <QProcess>
#include <QProcessEnvironment>
#include <QPushButton>
#include <QSaveFile>
#include <QTableView>
#include <QTableWidget>
#include <QTemporaryDir>
#include <QTimer>
#include <QItemSelectionModel>

namespace {
// No caller-selected repository is ever used by this automatic acceptance
// driver. It creates one disposable seven-line repository itself.
QByteArray snapshot(const QString &root){
    QStringList paths;QDirIterator it(root,QDir::AllEntries|QDir::Hidden|QDir::System|QDir::NoDotAndDotDot,QDirIterator::Subdirectories);
    while(it.hasNext())paths.append(it.next());paths.sort();
    QCryptographicHash hash(QCryptographicHash::Sha256);
    for(const auto &path:paths){const QFileInfo info(path);if(info.isSymLink())return {};
        const auto key=QDir(root).relativeFilePath(path).toUtf8();
        hash.addData(QByteArray::number(key.size())+":"+key+":"+QByteArray::number(int(info.permissions()))+":");
        if(info.isDir()){hash.addData(QByteArray("directory\n"));continue;}
        if(!info.isFile())return {};QFile file(path);if(!file.open(QIODevice::ReadOnly)||file.size()>4*1024*1024)return {};
        QCryptographicHash data(QCryptographicHash::Sha256);if(!data.addData(&file))return {};
        hash.addData(data.result());}
    return hash.result().toHex();
}
bool writeNew(const QString &p,const QByteArray &v){QFile f(p);return f.open(QIODevice::WriteOnly|QIODevice::NewOnly)&&f.write(v)==v.size()&&f.flush();}
bool git(const QString &exe,const QString &root,const QString &home,const QStringList &args,QByteArray *output=nullptr,const QByteArray &input={}){
    QProcess child;child.setProgram(exe);child.setWorkingDirectory(root);
    child.setArguments(QStringList{"--no-pager","-c","maintenance.auto=false","-c","gc.auto=0"}+args);
    QProcessEnvironment env;env.insert("HOME",home);env.insert("XDG_CONFIG_HOME",home);env.insert("PATH",QFileInfo(exe).absolutePath());env.insert("LC_ALL","C");
    env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL","/dev/null");env.insert("GIT_TERMINAL_PROMPT","0");env.insert("GIT_ALLOW_PROTOCOL","");
    child.setProcessEnvironment(env);child.start();if(!child.waitForStarted(5000))return false;
    if(!input.isEmpty()&&child.write(input)!=input.size()){child.kill();child.waitForFinished();return false;}child.closeWriteChannel();
    if(!child.waitForFinished(15000)){child.kill();child.waitForFinished();return false;}
    if(child.exitStatus()!=QProcess::NormalExit||child.exitCode()!=0)return false;
    if(output)*output=child.readAllStandardOutput().trimmed();return true;
}
}
int runV3PrivateStageEvidenceProbe(QApplication &app,MainWindow &window,const QString &exe,const QString &directory){
#if !defined(Q_OS_LINUX)
    Q_UNUSED(app);Q_UNUSED(window);Q_UNUSED(exe);Q_UNUSED(directory);return 2;
#else
    QDir out(directory);QTemporaryDir tmp(out.filePath("fixture-XXXXXX"));if(!tmp.isValid())return 2;
    const auto root=tmp.filePath("source"),home=tmp.filePath("empty-home");
    if(!QDir().mkdir(root)||!QDir().mkdir(home))return 2;
    const auto first=QByteArray("export:\n  worker:\n    threads: 4\n    queue-size: 500\n    api-key: fixture-only\n");
    const auto full=first+"    debug: true\n    trace: true\n";const auto path=QDir(root).filePath("application.yml");
    if(!git(exe,root,home,{"init","-q","--template=","-b","main","--object-format=sha1"})||
       !git(exe,root,home,{"config","core.autocrlf","false"})||
       !writeNew(path,{} )||!git(exe,root,home,{"add","--","application.yml"}))return 2;
    {QFile f(path);if(!f.open(QIODevice::WriteOnly|QIODevice::Truncate)||f.write(full)!=full.size()||!f.flush())return 2;}
    QByteArray expectedOid;if(!git(exe,root,home,{"hash-object","--stdin"},&expectedOid,first)||expectedOid.size()!=40)return 2;
    const auto before=snapshot(root);if(before.size()!=64)return 2;
    QJsonArray selection,candidate;QTimer driver,watchdog;driver.setInterval(40);watchdog.setSingleShot(true);
    bool ok=true,done=false;int step=0,prompts=0;
    auto observe=[&](QJsonArray &list,const QString &expected,bool actual){list.append(QJsonObject{{"expected",expected},{"actual",actual},{"pass",actual}});ok&=actual;};
    auto capture=[&](QWidget *widget,const QString &name){const auto p=out.filePath(name);const auto image=widget->grab();return !image.isNull()&&image.width()>=480&&image.height()>=480&&!QFileInfo::exists(p)&&image.save(p,"PNG");};
    auto finish=[&](bool completed){
        if(done)return;done=true;driver.stop();watchdog.stop();const auto after=snapshot(root);
        observe(candidate,"Actual synthesized source refs, index, objects and all working bytes remained unchanged",after==before);
        QJsonObject result{{"schema","v3-private-stage-partial-probe-1"},{"display_backend",app.platformName()},
            {"probe_completed",completed&&ok},{"release_eligible",false},{"screenshot_method","actual Qt modal window grab"},
            {"source_before_sha256",QString::fromLatin1(before)},{"source_after_sha256",QString::fromLatin1(after)},
            {"results",QJsonObject{
             {"GD-219",QJsonObject{{"scope","Actual seven-row unborn ordinary selected-file preview; masked credential-like row hidden and explicitly selected; private-only, no production index write"},{"assertions",selection}}},
             {"GD-219-A",QJsonObject{{"scope","Actual selected five-of-seven native Git object and copied-index readback; two unselected edits and exact source unchanged. Not a production staging pass."},{"assertions",candidate}}}
            }}};
        QSaveFile f(out.filePath("probe.json"));const auto bytes=QJsonDocument(result).toJson();
        if(!f.open(QIODevice::WriteOnly)||f.write(bytes)!=bytes.size()||!f.commit())ok=false;
        window.core_.closeSession();app.exit(completed&&ok?0:1);
    };
    auto click=[](QAbstractButton *button){if(button)QTimer::singleShot(0,button,&QAbstractButton::click);};
    QObject::connect(&watchdog,&QTimer::timeout,&app,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();finish(false);});
    QObject::connect(&driver,&QTimer::timeout,&app,[&]{
        if(done)return;
        if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget())){
            if(auto *prompt=qobject_cast<QMessageBox*>(d)){
                const QString name=prompt->objectName();const bool expected=(name=="rawWorktreeConsent"&&prompts<2)||(name=="ordinaryStageBuildConsent"&&prompts==2)||(name=="ordinaryStageMaskedConsent"&&prompts==3);
                observe(selection,"Exact selected-file/private-build/masked-row consent with safe Cancel default",expected&&prompt->defaultButton()==prompt->button(QMessageBox::Cancel));
                if(!ok){d->reject();finish(false);return;}++prompts;click(prompt->button(QMessageBox::Yes));return;
            }
            if(auto *open=d->findChild<QPushButton*>("ordinaryStageCandidateOpen")){
                observe(selection,"Actual raw comparison permits private-only row selection",prompts==1&&open->isEnabled());
                if(!ok){d->reject();finish(false);return;}click(open);return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("ordinaryStageSelectionRows")){
                const auto build=d->findChild<QPushButton*>("ordinaryStageBuild");
                const bool count=prompts==2&&rows->rowCount()==7&&rows->columnCount()==4&&build;
                observe(selection,"Actual seven change rows, masked fifth row",count&&rows->item(4,3)&&rows->item(4,3)->text().contains(QStringLiteral("敏感内容已隐藏"))&&!rows->item(4,3)->text().contains("fixture-only"));
                if(!ok){d->reject();finish(false);return;}rows->clearSelection();
                for(int i=0;i<5;i++)rows->selectionModel()->select(rows->model()->index(i,0),QItemSelectionModel::Select|QItemSelectionModel::Rows);
                observe(selection,"Exact first five selected; two unselected",rows->selectionModel()->selectedRows().size()==5&&build->isEnabled());
                observe(selection,"Actual private stage selection screenshot",capture(d,"GD-219.png"));
                if(!ok){d->reject();finish(false);return;}click(build);return;
            }
            if(auto *status=d->findChild<QLabel*>("ordinaryStageCandidateResult")){
                auto *rows=d->findChild<QTableWidget*>("ordinaryStageCandidateRows");
                const auto value=status->text();const QStringList expected{"export:","  worker:","    threads: 4","    queue-size: 500",QStringLiteral("[敏感内容已隐藏]")};
                observe(candidate,"Actual native candidate exactly equals independent Git hash of the five selected lines",value.contains(QString::fromLatin1(expectedOid))&&prompts==4&&value.contains(QStringLiteral("未选差异行：2"))&&value.contains(QStringLiteral("5 行")));
                bool readback=rows&&rows->rowCount()==5&&rows->columnCount()==3;
                if(readback)for(int i=0;i<5;i++)readback&=rows->item(i,2)&&rows->item(i,2)->text()==expected[i];
                observe(candidate,"Private readback shows exact four public lines and masked fifth line, never secret",readback&&!value.contains("fixture-only"));
                observe(candidate,"Actual private candidate result screenshot",capture(d,"GD-219-A.png"));
                d->accept();finish(true);return;
            }
            d->reject();finish(false);return;
        }
        if(step==0&&window.hasRepo_&&!window.active_){observe(selection,"Normally opened actual unborn repository",window.repo_.head_oid().empty());step=1;click(window.workspaceNav_);return;}
        if(step==1&&!window.active_){if(!window.worktreeOpen_->isEnabled())return;step=2;click(window.worktreeOpen_);return;}
        if(step==2&&!window.active_){
            auto *inventory=window.worktreePane_->findChild<QTableView*>("worktreeTrackedFiles");auto *entry=window.worktreePane_->findChild<QPushButton*>("worktreeRawOnly");
            if(!inventory||!inventory->model()||!inventory->model()->rowCount()||!entry)return;
            int row=-1;for(int i=0;i<inventory->model()->rowCount();i++)if(inventory->model()->index(i,0).data().toString()=="application.yml"){row=i;break;}
            if(row<0)return;inventory->setCurrentIndex(inventory->model()->index(row,0));inventory->selectRow(row);
            if(!entry->isEnabled())return;step=3;click(entry);return;
        }
    });
    window.resize(1600,900);window.show();window.activateWindow();
    QTimer::singleShot(0,&window,[&]{window.gitPath_=exe;window.pendingOpen_=root;watchdog.start(105000);driver.start();window.core_.start();});
    return app.exec();
#endif
}
