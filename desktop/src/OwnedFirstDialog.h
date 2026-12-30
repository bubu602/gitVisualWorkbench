#pragma once
class QWidget;
class QString;
// Separate CoreClient and explicit consent for generated app-owned temporary
// workspace only. Never receives or opens the current repository path.
void showOwnedFirstDialog(QWidget *parent,const QString &gitExecutableHint);
// Explicitly scoped ordinary unborn capability, separate from owned workspace.
#include <string>
bool showOrdinaryFirstDialog(QWidget *,const QString &,const QString &,const std::string &,const QString &);

#include <vector>
bool showOrdinaryFirstMultiDialog(QWidget *,const QString &,const QString &,const std::vector<std::string> &,const QString &);

bool showOrdinaryBornDialog(QWidget *,const QString &,const QString &,const std::vector<std::string> &,const QString &,const QString &,bool amend=false,bool stash=false);
