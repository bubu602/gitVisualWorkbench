#pragma once
#include <QMainWindow>
#include <QString>
#include <optional>
#include "CoreClient.h"
#include "HistoryModel.h"
#include "FilePreviewModel.h"
#include <QByteArray>

class QApplication;
class QLabel;
class QPushButton;
class QComboBox;
class QCheckBox;
class QLineEdit;
class QListWidget;
class QTableView;
class QTableWidget;
class QStackedWidget;
class QWidget;

class MainWindow final : public QMainWindow {
    Q_OBJECT
public:
    MainWindow();
private:
#ifdef GITDOCK_ACCEPTANCE_SMOKE
    friend int runAcceptanceSmoke(QApplication &, MainWindow &);
#endif
    enum class Kind { Hello, Open, History, Detail, Index, Staged, Preview, StagedPreview };
    struct Job { Kind kind; gitdock::v1::Request request; };
    void buildUi();
    void loadRecents();
    void saveRecent(const QString &path);
    void chooseDirectory();
    void authorizeOpen(const QString &path);
    void beginHello();
    void openTrusted(const QString &path);
    void queue(Job job);
    void dispatch(Job job);
    void cancelActive();
    void result(const gitdock::v1::Response &response);
    void offline(const QString &message);
    void showRepository(const gitdock::v1::Repository &repo);
    void resetHistory();
    void prepareIndex();
    void loadPage();
    void selectionChanged();
    void requestDetail(const QString &base = {});
    void showDetail(const gitdock::v1::CommitDetail &detail);
    void clearDetail();
    void openFilePreview();
    void openStagedPreview();
    void leavePreview();
    void selectPreviewFile();
    void loadPreviewPage();
    void clearPreview();
    void showPreview(const gitdock::v1::FilePreview &page);
    void showStagedPreview(const gitdock::v1::StagedPreview &preview);
    void layoutPreview();
    void restorePreviewPosition(const std::optional<FilePreviewModel::Anchor> &top);

    void loadStaged();
    void clearStaged();
    void filterStagedFiles();
    void showStaged(const gitdock::v1::StagedList &list);
    void search();
    void setStatus(const QString &text);
    void updateControls();

    CoreClient core_;
    HistoryModel model_;
    FilePreviewModel previewModel_;
    std::optional<Job> active_, pending_;
    quint64 id_ = 0, generation_ = 0, indexId_ = 0;
    bool cancelSent_ = false, handshaken_ = false, hasRepo_ = false, more_ = false, swap_ = false;
    uint32_t offset_ = 0;
    QString gitPath_, pendingOpen_, authorizedPath_, detailOid_, baseOid_, indexScope_;
    gitdock::v1::Repository repo_;
    gitdock::v1::StagedList stagedList_;
    QByteArray previewPath_;
    std::string previewSnapshot_, previewStagedSnapshot_;
    bool previewStaged_=false;
    quint32 previewOffset_=0,previewTotal_=0;
    std::optional<FilePreviewModel::Anchor> previewAnchor_;

    QStackedWidget *pages_ = nullptr;
    QWidget *recentPage_ = nullptr, *historyPage_ = nullptr, *workspacePage_ = nullptr, *previewPage_ = nullptr;
    QListWidget *recents_ = nullptr, *branches_ = nullptr, *previewFiles_ = nullptr;
    QLabel *status_ = nullptr, *repoName_ = nullptr, *branchName_ = nullptr, *gitVersion_ = nullptr;
    QLabel *recentPath_ = nullptr, *historyBanner_ = nullptr, *detailTitle_ = nullptr,
           *detailMeta_ = nullptr, *detailDirection_ = nullptr, *detailFileCount_ = nullptr,
           *stagedBanner_ = nullptr, *stagedCount_ = nullptr, *previewVersions_=nullptr,
           *previewTitle_=nullptr, *previewStatus_=nullptr, *previewObjects_=nullptr;
    QComboBox *scope_ = nullptr, *parents_ = nullptr, *previewMode_=nullptr;
    QCheckBox *previewHideWhitespace_=nullptr;
    QLineEdit *search_ = nullptr, *stagedFilter_ = nullptr;
    QTableView *history_ = nullptr, *previewView_=nullptr;
    QTableWidget *files_ = nullptr, *stagedFiles_ = nullptr;
    QPushButton *openRecent_ = nullptr, *recentRemove_ = nullptr, *refresh_ = nullptr,
        *cancel_ = nullptr, *moreButton_ = nullptr, *swapButton_ = nullptr,
        *copyOid_ = nullptr, *historyNav_ = nullptr, *indexButton_ = nullptr,
        *workspaceNav_ = nullptr, *stagedRefresh_ = nullptr, *previewOpen_=nullptr,
        *stagedPreviewOpen_=nullptr, *previewBack_=nullptr,
        *previewNext_=nullptr, *previewRetry_=nullptr;
};
