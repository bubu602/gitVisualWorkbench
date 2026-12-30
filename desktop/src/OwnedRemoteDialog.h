#pragma once
class QWidget;
class QString;
// Separate explicitly enrolled generated source + bare receiver, never the
// MainWindow's ordinarily opened repository.
void showOwnedRemoteDialog(QWidget *parent,const QString &gitExecutableHint);
