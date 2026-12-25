#pragma once
class QApplication;
class MainWindow;
// Compiled only in CI preview builds. Opens an explicitly provided disposable repository read-only.
int runAcceptanceSmoke(QApplication &app, MainWindow &window);
