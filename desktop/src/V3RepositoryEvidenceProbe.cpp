#include "MainWindow.h"
#include <QApplication>
#include <QCheckBox>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QPixmap>
#include <QPushButton>
#include <QSaveFile>
#include <QSettings>
#include <QStackedWidget>
#include <QTableWidget>
#include <QTimer>

// Explicit acceptance-preview-only fixture entrypoint. Real UI rows and
// rendered pixels, not the reference artwork or a formal release assertion.
int runV3RepositoryEvidenceProbe(QApplication &app,MainWindow &window,const QString &git,const QString &fixture,const QString &directory){
    QDir out(directory);QJsonArray recent,structure;QTimer driver,watchdog;driver.setInterval(40);watchdog.setSingleShot(true);
    int step=0;bool ok=true,done=false;
    auto observe=[&](QJsonArray &list,QString expected,bool actual){
        list.append(QJsonObject{{"expected",expected},{"actual",actual},{"pass",actual}});ok&=actual;
    };
    auto capture=[&](const QString &name){
        const auto path=out.filePath(name);const auto pix=window.grab();
        return !pix.isNull()&&pix.width()>=480&&pix.height()>=480&&!QFileInfo::exists(path)&&pix.save(path,"PNG");
    };
    auto finish=[&](bool completed){
        if(done)return;done=true;driver.stop();watchdog.stop();
        QJsonObject result{{"schema","v3-repository-partial-probe-1"},{"display_backend",app.platformName()},
            {"probe_completed",completed&&ok},{"release_eligible",false},{"screenshot_method","actual Qt main-window grab"},
            {"results",QJsonObject{
                {"GD-010",QJsonObject{{"scope","actual recent list and fixture identity; last verified observations only; not complete A/B/C"},{"assertions",recent}}},
                {"GD-013",QJsonObject{{"scope","actual current worktree structure and fixed metadata; linked selection and older Git fallback not captured here; not complete A/B/C"},{"assertions",structure}}}
            }}};
        QSaveFile file(out.filePath("probe.json"));const auto bytes=QJsonDocument(result).toJson();
        if(!file.open(QIODevice::WriteOnly)||file.write(bytes)!=bytes.size()||!file.commit())ok=false;
        window.core_.closeSession();app.exit(completed&&ok?0:1);
    };
    QObject::connect(&watchdog,&QTimer::timeout,&app,[&]{finish(false);});
    QObject::connect(&driver,&QTimer::timeout,&app,[&]{
        if(done)return;
        if(step==0&&window.hasRepo_&&!window.active_){
            // Real validated fixture Open response has already written isolated
            // recent settings. Navigate through the ordinary visible control.
            bool navigated=false;for(auto *b:window.findChildren<QPushButton*>())if(b->text().contains(QStringLiteral("最近仓库"))){b->click();navigated=true;break;}
            observe(recent,"actual recent navigation control entered",navigated&&window.pages_->currentWidget()==window.recentPage_);step=1;return;
        }
        if(step==1){
            const auto root=QString::fromStdString(window.repo_.root());
            auto *table=window.recents_;bool found=false;
            if(table)for(int i=0;i<table->rowCount();++i)if(table->item(i,0)&&table->item(i,0)->data(Qt::UserRole).toString()==root){
                table->setCurrentCell(i,0);found=true;break;
            }
            observe(recent,"validated fixture has an actual three-column recent row",found&&table&&table->columnCount()==3);
            observe(recent,"selected path equals actual validated repository root",window.recentPath_->text()==root);
            observe(recent,"actual recent open preference stored only after validation",QSettings().value("recents").toStringList().contains(root));
            observe(recent,"rendered GD-010 main-window PNG",capture("GD-010.png"));
            if(!ok){finish(false);return;}window.repoOverview_->click();step=2;return;
        }
        if(step==2&&!window.active_){
            const auto root=QString::fromStdString(window.repo_.root());
            auto *table=window.structurePanel_?window.structurePanel_->findChild<QTableWidget*>("repositoryStructureRows"):nullptr;
            observe(structure,"dedicated structure page visible",window.pages_->currentWidget()==window.structurePage_&&table&&table->isVisible());
            const bool rows=table&&table->rowCount()==8&&table->columnCount()==3;
            observe(structure,"real eight-row three-column path/type/status table",rows);
            if(rows){
                observe(structure,"root and Git metadata match actual opened fixture",table->item(0,1)->text()==root&&table->item(1,1)->text()==QString::fromStdString(window.repo_.git_dir()));
                observe(structure,"actual index and object directory observations available",!table->item(3,1)->text().contains(QStringLiteral("未知"))&&!table->item(4,1)->text().contains(QStringLiteral("未知")));
                const auto ref=table->item(6,1)->text();
                observe(structure,"ref storage is an observed backend or explicit unknown",ref=="files"||ref=="reftable"||ref.contains(QStringLiteral("未知")));
            }
            observe(structure,"rendered GD-013 main-window PNG",capture("GD-013.png"));finish(true);
        }
    });
    window.resize(1600,900);window.show();window.activateWindow();
    QTimer::singleShot(0,&window,[&]{window.gitPath_=git;window.pendingOpen_=fixture;watchdog.start(75000);driver.start();window.core_.start();});
    return app.exec();
}
