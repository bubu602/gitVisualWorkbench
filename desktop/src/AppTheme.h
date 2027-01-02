#pragma once
#include <QApplication>
#include <QFont>

inline void applyGitDockTheme(QApplication &app) {
    QFont font = app.font(); font.setPointSize(11); app.setFont(font);
    app.setStyleSheet(R"QSS(
        QWidget { color: #273348; background: #FFFFFF; }
        QWidget#toolbar, QWidget#statusBar { border: 1px solid #D9E1EE; }
        QWidget#sidebar, QWidget#sidebar QLabel, QWidget#sidebar QListWidget { background: #F4F8FF; }
        QLabel#brand { color: #131C30; font-size: 26px; font-weight: 700; }
        QLabel#title { color: #131C30; font-size: 22px; font-weight: 700; }
        QLabel#section { color: #131C30; font-size: 17px; font-weight: 700; }
        QLabel[sidebarHeading="true"] { color: #53637F; font-size: 14px; font-weight: 700; padding: 4px 2px 2px 2px; }
        QLabel#info, QLabel[semanticInfo="true"] { color: #53637F; background: #F4F8FF; padding: 10px; border-radius: 6px; }
        QLabel[commandPreview="true"] { color: #F7FAFF; background: #1D2A42; border: 1px solid #1D2A42; border-radius: 6px; padding: 10px 12px; }
        QScrollBar#commandPreviewHorizontal:horizontal { background: #EDF2FA; height: 12px; margin: 0; border-radius: 5px; }
        QScrollBar#commandPreviewHorizontal::handle:horizontal { background: #8CA2C2; min-width: 28px; border-radius: 5px; }
        QScrollBar#commandPreviewHorizontal::add-line:horizontal, QScrollBar#commandPreviewHorizontal::sub-line:horizontal { width: 0; }
        QScrollBar#commandPreviewHorizontal::add-page:horizontal, QScrollBar#commandPreviewHorizontal::sub-page:horizontal { background: transparent; }
        QPushButton { border: 1px solid #B6C3D8; border-radius: 7px; padding: 8px 12px; min-height: 23px; background: #FFF; }
        QWidget#toolbar QPushButton { padding: 6px 8px; min-height: 23px; }
        QPushButton:hover { background: #E5EEFF; border-color: #164FEB; }
        QWidget#sidebar QPushButton { padding: 4px 6px; min-height: 23px; text-align: left; border: 1px solid transparent; background: transparent; }
        QWidget#sidebar QPushButton:hover { background: #E5EEFF; border-color: #A8BFEF; }
        QWidget#sidebar QPushButton[shellNavActive="true"] { background: #DFE9FD; color: #164FEB; border-color: #C7D8FB; font-weight: 700; }
        QWidget#sidebar QPushButton:disabled { color: #697996; background: transparent; border-color: transparent; }
        QWidget#sidebar QPushButton[shellNavActive="true"]:disabled { background: #E7EFFB; color: #53698F; border-color: #C7D8FB; font-weight: 700; }
        QWidget#sidebar QPushButton:focus { border: 2px solid #164FEB; }
        QLabel[shellCompactInfo="true"] { background:#F4F8FF; color:#273348; border:1px solid #D9E1EE; border-radius:5px; padding:3px 6px; }
        QLabel#shellPageContext { color:#164FEB; font-weight:600; }
        QWidget#recentDetailsPane QPushButton { padding:4px 6px; min-height:23px; }
        QWidget#sidebarNavigation { background: #F4F8FF; }
        QComboBox#sidebarCategoryJump { background: #FFFFFF; margin: 4px 6px; }
        QComboBox#sidebarPilotModule { background: #E5EEFF; color: #164FEB; margin: 4px 6px 0px 6px; font-weight: 600; }
        QWidget#repositoryStructurePage QLabel#title { font-size: 26px; }
        QWidget#repositoryStructurePage QLabel[structureSection="true"] { color: #131C30; font-size: 17px; font-weight: 700; }
        QLabel[queryReadOnly="true"] { color: #087850; background: #E2F6EC; border-radius: 4px; padding: 4px 8px; }
        QLabel[queryCapability="true"] { color: #164FEB; background: #E5EEFF; border-radius: 4px; padding: 4px 8px; }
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
}
