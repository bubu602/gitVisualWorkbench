#include "MainWindow.h"
#ifdef GITDOCK_ACCEPTANCE_SMOKE
#include "AcceptanceSmoke.h"
#include <QSettings>
#include <QFileInfo>
#include <QDir>
#endif
#include <QApplication>
#include <QFont>
int main(int argc, char **argv) {
    QApplication app(argc, argv);
    app.setOrganizationName("GitDock");
    app.setApplicationName("GitDock");
    QFont font = app.font(); font.setPointSize(11); app.setFont(font);
    app.setStyleSheet(R"QSS(
        QWidget { color: #273348; background: #FFFFFF; }
        QWidget#toolbar, QWidget#statusBar { border: 1px solid #D9E1EE; }
        QWidget#sidebar, QWidget#sidebar QLabel, QWidget#sidebar QListWidget { background: #F4F8FF; }
        QLabel#brand { color: #131C30; font-size: 26px; font-weight: 700; }
        QLabel#title { color: #131C30; font-size: 22px; font-weight: 700; }
        QLabel#section { color: #131C30; font-size: 17px; font-weight: 700; }
        QLabel#info { color: #53637F; background: #F4F8FF; padding: 10px; border-radius: 6px; }
        QPushButton { border: 1px solid #B6C3D8; border-radius: 7px; padding: 8px 12px; min-height: 23px; background: #FFF; }
        QPushButton:hover { background: #E5EEFF; border-color: #164FEB; }
        QPushButton[primary="true"] { background: #164FEB; border-color: #164FEB; color: white; font-weight: 700; }
        QPushButton[primary="true"]:hover { background: #1642CB; }
        QPushButton:disabled { background: #F6F8FC; color: #697996; border-color: #D9E1EE; }
        QPushButton:focus, QLineEdit:focus, QComboBox:focus { border: 2px solid #164FEB; }
        QLineEdit, QComboBox { min-height: 29px; border: 1px solid #B6C3D8; border-radius: 6px; padding: 5px 9px; }
        QTableView, QListWidget { border: 1px solid #D9E1EE; selection-background-color: #E5EEFF; selection-color: #131C30; }
        QTableView::item { border-bottom: 1px solid #D9E1EE; padding: 4px; }
        QListWidget::item { min-height: 36px; padding: 5px 8px; }
        QListWidget::item:selected { background: #E5EEFF; color: #164FEB; }
        QHeaderView::section { background: #F4F8FF; color: #53637F; padding: 9px 6px; border: none; border-bottom: 1px solid #D9E1EE; }
        QSplitter::handle { background: #D9E1EE; width: 1px; }
        QFrame[frameShape="4"] { color: #D9E1EE; }
    )QSS");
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
