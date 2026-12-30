#pragma once
class QWidget;
class QString;
class TaskAudit;
// Separate explicitly enrolled generated source + bare receiver, never the
// MainWindow's ordinarily opened repository.
void showOwnedRemoteDialog(QWidget *parent,const QString &gitExecutableHint);
void showOwnedRemoteDialog(QWidget *parent,const QString &gitExecutableHint,TaskAudit *audit,
                           const QString &workspace,const QString &plan,bool recoveryOnly);
