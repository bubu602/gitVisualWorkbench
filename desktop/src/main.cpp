#include "MainWindow.h"
#ifdef GITDOCK_ACCEPTANCE_SMOKE
#include "AcceptanceSmoke.h"
#include <QSettings>
#include <QFileInfo>
#include <QDir>
int runV3EvidenceProbe(QApplication &, MainWindow &, const QString &);
int runV3RepositoryEvidenceProbe(QApplication &, MainWindow &, const QString &, const QString &, const QString &);
int runV3PrivateStageEvidenceProbe(QApplication &, MainWindow &, const QString &, const QString &);
#endif
#include <QApplication>
#include "AppTheme.h"
int main(int argc, char **argv) {
    QApplication app(argc, argv);
    app.setOrganizationName("GitDock");
    app.setApplicationName("GitDock");
    applyGitDockTheme(app);
#ifdef GITDOCK_ACCEPTANCE_SMOKE
    if(app.arguments().contains(QStringLiteral("--v3-private-stage-evidence-probe"))){
        if(app.arguments().size()!=4)return 2;
        QFileInfo git(app.arguments().at(2)),output(app.arguments().at(3));
        const auto gitPath=git.canonicalFilePath(),p=output.canonicalFilePath();
        if(!git.isAbsolute()||!git.isFile()||gitPath.isEmpty()||!output.isAbsolute()||!output.isDir()||
           output.isSymLink()||p.isEmpty()||!QDir(p).entryList(QDir::AllEntries|QDir::Hidden|QDir::System|QDir::NoDotAndDotDot).isEmpty())return 2;
        app.setApplicationName("GitDock-V3-Private-Stage-Evidence-Probe");
        QSettings::setDefaultFormat(QSettings::IniFormat);
        QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,p);QSettings::setPath(QSettings::IniFormat,QSettings::SystemScope,p);
        MainWindow window;return runV3PrivateStageEvidenceProbe(app,window,gitPath,p);
    }
    if(app.arguments().contains(QStringLiteral("--v3-repository-evidence-probe"))){
        if(app.arguments().size()!=5)return 2;
        QFileInfo git(app.arguments().at(2)),fixture(app.arguments().at(3)),output(app.arguments().at(4));
        const auto gitPath=git.canonicalFilePath(),source=fixture.canonicalFilePath(),p=output.canonicalFilePath();
        if(!git.isAbsolute()||!git.isFile()||gitPath.isEmpty()||!fixture.isAbsolute()||!fixture.isDir()||fixture.isSymLink()||source.isEmpty()||
            !output.isAbsolute()||!output.isDir()||output.isSymLink()||p.isEmpty()||
            !QDir(p).entryList(QDir::AllEntries|QDir::Hidden|QDir::System|QDir::NoDotAndDotDot).isEmpty())return 2;
        const auto relative=QDir(source).relativeFilePath(p);
        if(!QDir::isAbsolutePath(relative)&&relative!=".."&&!relative.startsWith("../"))return 2;
        app.setApplicationName("GitDock-V3-Repository-Evidence-Probe");
        QSettings::setDefaultFormat(QSettings::IniFormat);QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,p);QSettings::setPath(QSettings::IniFormat,QSettings::SystemScope,p);
        MainWindow window;return runV3RepositoryEvidenceProbe(app,window,gitPath,source,p);
    }
    if (app.arguments().contains(QStringLiteral("--v3-evidence-probe"))) {
        if(app.arguments().size()!=3)return 2;
        QFileInfo output(app.arguments().at(2));auto p=output.canonicalFilePath();
        if(!output.isAbsolute()||!output.isDir()||output.isSymLink()||p.isEmpty()||
           !QDir(p).entryList(QDir::AllEntries|QDir::Hidden|QDir::System|QDir::NoDotAndDotDot).isEmpty())return 2;
        app.setApplicationName("GitDock-V3-Evidence-Probe");
        QSettings::setDefaultFormat(QSettings::IniFormat);
        QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,p);
        MainWindow window;
        return runV3EvidenceProbe(app,window,p);
    }
    if (app.arguments().contains(QStringLiteral("--acceptance-smoke"))) {
        if (app.arguments().size()!=5) return 2;
        const QFileInfo fixture(app.arguments().at(3)), report(app.arguments().at(4));
        const auto fixturePath=fixture.canonicalFilePath(), reportDir=report.dir().canonicalPath();
        if (!fixture.isDir() || fixturePath.isEmpty() || reportDir.isEmpty() ||
            !report.isAbsolute() || report.exists() || report.isSymLink()) return 2;
        const auto relative=QDir(fixturePath).relativeFilePath(reportDir);
        // Never create the acceptance report or settings inside the tested repository.
        if (!QDir::isAbsolutePath(relative) && relative!=".." && !relative.startsWith("../")) return 2;
        // Keep testing QSettings out of the user's normal history. Only CI preview builds support this option.
        app.setApplicationName("GitDock-Acceptance");
        QSettings::setDefaultFormat(QSettings::IniFormat);
        QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,reportDir);
        MainWindow window;
        return runAcceptanceSmoke(app,window);
    }
#endif
    MainWindow window; window.show();
    return app.exec();
}
