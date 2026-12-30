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
#include <QTableView>
#include <QItemSelectionModel>
#include <QTimer>

// Explicit acceptance-preview-only fixture entrypoint. Real UI rows and
// rendered pixels, not the reference artwork or a formal release assertion.
int runV3RepositoryEvidenceProbe(QApplication &app,MainWindow &window,const QString &git,const QString &fixture,const QString &directory){
    QDir out(directory);QJsonArray recent,structure,history,workspace;QTimer driver,watchdog;driver.setInterval(40);watchdog.setSingleShot(true);
    int step=0;bool ok=true,done=false;QString selectedCommit,workspaceScope;QByteArray selectedStaged;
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
                {"GD-001",QJsonObject{{"scope","actual opened history graph, local branch-tip badges and selected commit detail; two-commit swap and full A/B/C not captured here"},{"assertions",history}}},
                {"GD-002",QJsonObject{{"scope",workspaceScope},{"assertions",workspace}}},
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
            window.historyNav_->click();
            const auto *revision=window.model_.revision(0);
            observe(history,"actual Git history has a loaded revision",revision&&window.model_.rowCount()>0);
            if(!revision){finish(false);return;}
            selectedCommit=QString::fromStdString(revision->oid());window.history_->selectRow(0);step=1;return;
        }
        if(step==1&&!window.active_){
            observe(history,"history page and selected commit detail correspond",window.pages_->currentWidget()==window.historyPage_&&window.detailOid_==selectedCommit);
            observe(history,"actual graph row available",window.model_.graph(0)!=nullptr);
            observe(history,"history graph has usable vertical space",window.history_->viewport()->height()>=window.height()/3);
            observe(history,"selected real commit has observed local branch badge",!window.model_.index(0,1).data(HistoryModel::BranchLabelsRole).toStringList().isEmpty());
            observe(history,"actual changed-files table populated",window.files_->rowCount()>0);
            if(window.files_->rowCount()>0){window.files_->setCurrentCell(0,0);window.files_->selectRow(0);}
            observe(history,"actual selected file opens guarded comparison",window.previewOpen_->isEnabled());
            observe(history,"rendered GD-001 main-window PNG",capture("GD-001.png"));
            if(!ok){finish(false);return;}
            bool navigated=false;for(auto *b:window.findChildren<QPushButton*>())if(b->text().contains(QStringLiteral("最近仓库"))){b->click();navigated=true;break;}
            observe(recent,"actual recent navigation control entered",navigated&&window.pages_->currentWidget()==window.recentPage_);step=2;return;
        }
        if(step==2){
            const auto root=QString::fromStdString(window.repo_.root());
            auto *table=window.recents_;bool found=false;
            if(table)for(int i=0;i<table->rowCount();++i)if(table->item(i,0)&&table->item(i,0)->data(Qt::UserRole).toString()==root){
                table->setCurrentCell(i,0);found=true;break;
            }
            observe(recent,"validated fixture has an actual three-column recent row",found&&table&&table->columnCount()==3);
            observe(recent,"selected path equals actual validated repository root",window.recentPath_->text()==root);
            observe(recent,"actual recent open preference stored only after validation",QSettings().value("recents").toStringList().contains(root));
            observe(recent,"rendered GD-010 main-window PNG",capture("GD-010.png"));
            if(!ok){finish(false);return;}window.repoOverview_->click();step=3;return;
        }
        if(step==3&&!window.active_){
            const auto root=QString::fromStdString(window.repo_.root());
            auto *table=window.structurePanel_?window.structurePanel_->findChild<QTableWidget*>("repositoryStructureRows"):nullptr;
            // The IPC response completes before Qt's queued dynamic-panel show. Capture only after actual visible layout.
            // The watchdog still fails if the screen never becomes visible; do not accept a hidden table.
            if(table&&window.pages_->currentWidget()==window.structurePage_&&!table->isVisible())return;
            observe(structure,"dedicated structure page visible",window.pages_->currentWidget()==window.structurePage_&&table&&table->isVisible());
            const bool rows=table&&table->rowCount()==8&&table->columnCount()==3;
            observe(structure,"real eight-row three-column path/type/status table",rows);
            if(rows){
                observe(structure,"root and Git metadata match actual opened fixture",table->item(0,1)->text()==root&&table->item(1,1)->text()==QString::fromStdString(window.repo_.git_dir()));
                observe(structure,"actual index and object directory observations available",!table->item(3,1)->text().contains(QStringLiteral("未知"))&&!table->item(4,1)->text().contains(QStringLiteral("未知")));
                const auto ref=table->item(6,1)->text();
                observe(structure,"ref storage is an observed backend or explicit unknown",ref=="files"||ref=="reftable"||ref.contains(QStringLiteral("未知")));
            }
            observe(structure,"rendered GD-013 main-window PNG",capture("GD-013.png"));
            if(!ok){finish(false);return;}window.workspaceNav_->click();step=4;return;
        }
        if(step==4&&!window.active_){
            auto *table=window.stagedFiles_;
            observe(workspace,"actual opened workspace has staged snapshot and rows",window.pages_->currentWidget()==window.workspacePage_&&window.stagedList_.snapshot_id().size()==64&&table->rowCount()>0);
            if(!ok){finish(false);return;}
            table->setCurrentCell(0,0);table->selectRow(0);selectedStaged=table->item(0,0)->data(Qt::UserRole).toByteArray();
            observe(workspace,"selected summary corresponds to actual staged path",window.workspaceSelectionPath_->text()==table->item(0,0)->text());
            observe(workspace,"actual staged overview rendered",capture("GD-002-overview.png"));
            if(!ok||!window.stagedPreviewOpen_->isEnabled()){finish(false);return;}
            window.stagedPreviewOpen_->click();step=5;return;
        }
        if(step==5&&!window.active_){
            observe(workspace,"actual guarded staged diff opens for the selected raw path",window.pages_->currentWidget()==window.previewPage_&&window.previewPath_==selectedStaged&&window.previewModel_.loaded()>0);
            observe(workspace,"rendered supplemental actual staged diff PNG",capture("GD-002-staged-diff.png"));
            if(!ok){finish(false);return;}window.previewBack_->click();step=6;return;
        }
        if(step==6&&!window.active_){
            if(window.pages_->currentWidget()!=window.workspacePage_||!window.worktreeOpen_->isEnabled()){finish(false);return;}
            window.worktreeOpen_->click();step=7;return;
        }
        if(step==7&&!window.active_){
            auto *inventory=window.worktreePane_->findChild<QTableView*>("worktreeTrackedFiles");
            auto *button=window.worktreePane_->findChild<QPushButton*>("worktreeOpenTracked");
            observe(workspace,"actual inventory page and side-by-side layout visible",window.pages_->currentWidget()==window.worktreePage_&&inventory&&inventory->model()->rowCount()>0&&window.worktreePane_->findChild<QWidget*>("worktreeVisualSplit"));
            if(!ok){finish(false);return;}
            int candidate=0;
            for(int i=0;i<inventory->model()->rowCount();++i){
                const auto path=inventory->model()->index(i,0).data().toString();
                if(path=="tracked.txt"||path=="config/application.yml"){candidate=i;break;}
            }
            inventory->setCurrentIndex(inventory->model()->index(candidate,0));inventory->selectRow(candidate);
            if(button&&button->isVisible()&&button->isEnabled()){button->click();step=8;return;}
            workspaceScope="actual staged diff workflow and guarded file inventory; raw worktree preview capability not available; no write or full A/B/C";
            observe(workspace,"rendered GD-002 inventory main-window PNG",capture("GD-002.png"));finish(true);return;
        }
        if(step==8&&!window.active_){
            auto *diff=window.worktreePane_->findChild<QTableView*>("worktreeDiff");
            const bool actualDiff=diff&&diff->isVisible()&&diff->model()->rowCount()>0;
            workspaceScope=actualDiff?"actual staged diff workflow, file inventory and selected read-only raw diff; no production write or full A/B/C":
                "actual staged diff workflow and inventory; selected raw preview did not expose diff rows; no production write or full A/B/C";
            observe(workspace,"actual guarded inventory remains current after requested preview",window.hasRepo_&&window.pages_->currentWidget()==window.worktreePage_);
            observe(workspace,"rendered GD-002 actual main-window PNG",capture("GD-002.png"));finish(true);
        }
    });
    window.resize(1600,900);window.show();window.activateWindow();
    QTimer::singleShot(0,&window,[&]{window.gitPath_=git;window.pendingOpen_=fixture;watchdog.start(110000);driver.start();window.core_.start();});
    return app.exec();
}
