#include "MainWindow.h"
#ifdef GITDOCK_ACCEPTANCE_SMOKE
#include "AcceptanceSmoke.h"
#include <QSettings>
#include <QFileInfo>
#include <QDir>
#endif
#include <QApplication>
#include "AppTheme.h"
int main(int argc, char **argv) {
    QApplication app(argc, argv);
    app.setOrganizationName("GitDock");
    app.setApplicationName("GitDock");
    applyGitDockTheme(app);
#ifdef GITDOCK_ACCEPTANCE_SMOKE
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
