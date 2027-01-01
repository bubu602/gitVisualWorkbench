#pragma once
#include <QWidget>
#include <QPointer>
#include <QVector>
#include <QStringList>
#include <optional>
#include <string>
#include "CoreClient.h"

class MainWindow;
class QLabel;
class QLineEdit;
class QComboBox;
class QCheckBox;
class QPushButton;
class QTableWidget;
class QPlainTextEdit;
class QTimer;

// GD017 document-only persistent view. Native usage is a separate, bounded
// CoreClient session, never a request on the repository command queue.
class GitHelpWorkbench final : public QWidget {
public:
    explicit GitHelpWorkbench(MainWindow *owner);
    void enter();
    void sync();
private:
    friend class WorkspaceFlowTest;
    struct Scope {
        quint64 generation=0;
        bool hasRepo=false,handshaken=false;
        std::string repo,tree,head,headRef,snapshot;
        QString detail,path,exe,version;
        bool operator==(const Scope &other) const;
    };
    struct Document {
        QString id,topic,title,keywords;
        QStringList summaries;
        bool guide=false;
    };
    enum class Detail { None, Static, Pending, Native, Viewer };
    MainWindow *owner_;
    QVector<Document> documents_;
    QPointer<QWidget> origin_,originFocus_;
    Scope originScope_,bound_;
    bool entered_=false,helloAccepted_=false,pendingViewer_=false;
    quint64 epoch_=0;
    Detail detailMode_=Detail::None;
    QPointer<CoreClient> probe_;
    QTimer *deadline_=nullptr;
    std::optional<gitdock::v1::NativeHelpResult> receipt_,viewerReceipt_;
    QLineEdit *search_=nullptr;
    QComboBox *scopeChoice_=nullptr;
    QCheckBox *guides_=nullptr,*installed_=nullptr;
    QTableWidget *rows_=nullptr;
    QLabel *source_=nullptr,*count_=nullptr,*state_=nullptr,*preview_=nullptr;
    QPlainTextEdit *detail_=nullptr;
    QPushButton *open_=nullptr,*native_=nullptr,*viewer_=nullptr,*copy_=nullptr,*back_=nullptr,*cancel_=nullptr;
    Scope currentScope() const;
    bool live() const;
    bool nativeAvailable(const Document *doc) const;
    const Document *selection() const;
    QString summary(const Document &doc) const;
    QString officialLink(const Document &doc) const;
    void retireSession();
    void invalidate();
    void rebuild();
    void refresh();
    void showStatic();
    void readNative();
    void readViewer();
    void readSelected(bool observeViewer);
    bool presentViewerObservation(const gitdock::v1::NativeHelpResult &receipt,const Document &doc);
    void cancel();
    void copyCurrent();
};
