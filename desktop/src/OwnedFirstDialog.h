#pragma once
class QWidget;
class QString;
// Separate CoreClient and explicit consent for generated app-owned temporary
// workspace only. Never receives or opens the current repository path.
void showOwnedFirstDialog(QWidget *parent,const QString &gitExecutableHint);
void showOwnedNavProgressDialog(QWidget *parent,const QString &gitExecutableHint,const QString &workspaceHint);
// Explicitly scoped ordinary unborn capability, separate from owned workspace.
#include <string>
namespace FirstCommitRemoteReview { struct Receipt; }
bool showOrdinaryFirstDialog(QWidget *,const QString &,const QString &,const std::string &,const QString &,FirstCommitRemoteReview::Receipt *remoteReview=nullptr);

#include <vector>
bool showOrdinaryFirstMultiDialog(QWidget *,const QString &,const QString &,const std::vector<std::string> &,const QString &,FirstCommitRemoteReview::Receipt *remoteReview=nullptr);

bool showOrdinaryBornDialog(QWidget *,const QString &,const QString &,const std::vector<std::string> &,const QString &,const QString &,bool amend=false,bool stash=false);
