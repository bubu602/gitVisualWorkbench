#pragma once
class QWidget;
class QString;
// Separate CoreClient and explicit consent for generated app-owned temporary
// workspace only. Never receives or opens the current repository path.
void showOwnedFirstDialog(QWidget *parent,const QString &gitExecutableHint);
