#include "MainWindow.h"
#include <QApplication>
#include <QCheckBox>
#include <QClipboard>
#include <QDialog>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLineEdit>
#include <QPixmap>
#include <QPushButton>
#include <QSaveFile>
#include <QTableWidget>
#include <QTimer>

// Only an explicit CI-preview entrypoint. Exercise the same visible controls as
// an ordinary user; capture actual widget pixels and assertions without claiming
// full GD-017 design or viewer-absence proof.
int runV3EvidenceProbe(QApplication &app, MainWindow &window, const QString &directory) {
    QDir out(directory); auto *entry=window.findChild<QPushButton*>("commandCenter");
    if(!entry)return 2;
    QJsonArray assertions; bool ok=true; const auto observe=[&](QString name,bool value){
        assertions.append(QJsonObject{{"expected",name},{"actual",value},{"pass",value}});ok&=value;
    };
    auto capture=[&](QWidget *w,const QString &name){
        const auto p=out.filePath(name);
        const auto pix=w->grab();
        return !pix.isNull() && !QFileInfo::exists(p) && pix.save(p,"PNG");
    };
    QTimer driver,watchdog;driver.setInterval(40);watchdog.setSingleShot(true);
    int step=0;QString pageShot="GD-017.png",fallbackShot="GD-017-B.png";
    QObject::connect(&watchdog,&QTimer::timeout,&app,[&]{
        ok=false;if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();
    });
    QObject::connect(&driver,&QTimer::timeout,&app,[&]{
        auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
        auto *search=d->findChild<QLineEdit*>("commandSearch");
        auto *table=d->findChild<QTableWidget*>("commandResults");
        if(step==0&&search&&table){
            search->setText("restore");
            const auto rows=table->rowCount();observe("search returns actual matching topics",rows>0);
            auto *installed=d->findChild<QCheckBox*>("installedHelpOnly");
            if(installed){installed->setChecked(true);observe("unverified installed topics not fabricated",table->rowCount()==0);installed->setChecked(false);}
            else observe("installed filter exists",false);
            search->setText("GD-026");observe("restore topic resolved",table->rowCount()==1);
            observe("command center rendered PNG",capture(d,pageShot));
            for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("打开帮助")){
                step=1;QTimer::singleShot(0,b,&QPushButton::click);return;
            }
            ok=false;d->reject();
        }else if(step==1&&d->windowTitle()==QStringLiteral("内置简要帮助")){
            bool copied=false;
            for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("复制官方文档链接")){
                b->click();copied=QApplication::clipboard()->text()=="https://git-scm.com/docs/git-restore";QApplication::clipboard()->clear();break;
            }
            observe("actual embedded fallback and copyable official link",copied);
            observe("fallback rendered PNG",capture(d,fallbackShot));
            step=2;d->accept();
        }else if(step==2&&search&&table){
            observe("return retains original search",search->text()=="GD-026");step=3;d->reject();
        }
    });
    window.resize(1600,900);window.show();window.activateWindow();
    QTimer::singleShot(0,&window,[&]{
        watchdog.start(15000);driver.start();entry->click();
        driver.stop();watchdog.stop();observe("real command center completed",step==3);
        // Never mark this probe as a release case pass. Actual native install,
        // viewer absence, design review, and independent attestation are separate.
        QJsonObject result{{"schema","v3-partial-probe-1"},{"display_backend",app.platformName()},
          {"probe_completed",ok},{"scope","GD-017 embedded fallback only; installed-viewer absence not observed"},
          {"assertions",assertions},{"screenshot_method","actual Qt widget grab"},
          {"release_eligible",false}};
        QSaveFile file(out.filePath("probe.json"));auto bytes=QJsonDocument(result).toJson();
        if(!file.open(QIODevice::WriteOnly)||file.write(bytes)!=bytes.size()||!file.commit())ok=false;
        app.exit(ok?0:1);
    });
    return app.exec();
}
