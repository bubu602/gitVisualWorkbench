#pragma once
class QWidget;
class QString;
// Separate private core session. Inputs are opaque generated IDs, never paths.
void showOwnedUpstreamDialog(QWidget *parent,const QString &gitExecutableHint,const QString &workspaceHint,const QString &remotePlanHint);
