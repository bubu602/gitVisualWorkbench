#pragma once

#include "TrackedFilesModel.h"

#include <QByteArray>
#include <QVector>
#include <QWidget>
#include <functional>

class QHideEvent;
class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QPushButton;
class QTableView;
class QTimer;

class WorktreePreviewPane final : public QWidget {
public:
    enum class Error { Unavailable, Busy, Stale, Failed };
    struct Selection {
        QByteArray treeId;
        QByteArray stagedSnapshotId;
        QByteArray pathKey;
    };
    using TrackedFile = TrackedFilesModel::File;
    struct ViewState {
        enum class Target { None, Filter, Group, Files, Staged };
        QString filter;
        TrackedFilesModel::Filter group = TrackedFilesModel::Filter::All;
        QByteArray focus, top;
        QVector<QByteArray> selected;
        QByteArray treeId;
        Target target = Target::None;
    };
    using Request = std::function<void(const Selection &, quint64, int)>;
    using Cancel = std::function<void(quint64)>;
    using BatchRequest = std::function<void(const QVector<QByteArray> &, quint64)>;
    using OpenStaged = std::function<void(const QByteArray &)>;
    using RawReadRequest = std::function<void(const Selection &)>;
    void setRawReadRequest(RawReadRequest);
    void setTwoLayerReadRequest(RawReadRequest);
    quint64 selectionEpoch() const {return selectionEpoch_;}
    bool applyTwoLayerObservation(const Selection &,quint64,WorktreePreviewModel::Disposition);
    using StageRequest = std::function<void(const Selection &,quint64,int,const QVector<WorktreePreviewModel::Edit>&)>;
    void setStageRequest(StageRequest);
    bool stageGenerationMatches(const Selection&,quint64) const;
    bool stageMatches(const Selection&,quint64,const QVector<WorktreePreviewModel::Edit>&) const;
    void finishStageReview(const QString &message);

    explicit WorktreePreviewPane(QWidget *parent = nullptr);
    // The caller binds both callbacks to an approved selection before starting.
    // The pane accepts display pages only and has no repository or IPC access.
    bool select(Selection selection, const QString &displayPath);
    bool start(Request request, Cancel cancel);
    // Passing neither callback displays index metadata without live reads.
    bool offerTrackedFiles(QByteArray treeId, QByteArray snapshotId, QVector<TrackedFile> files,
                           Request request, Cancel cancel, int excluded=0, const QByteArray &focus={},
                           bool untrackedChecked=false, int batchLimit=0, BatchRequest batch={},
                           OpenStaged openStaged={});
    bool hasInventory(const QByteArray &tree,const QByteArray &snapshot) const {
        return !tree.isEmpty()&&!snapshot.isEmpty()&&trackedTreeId_==tree&&trackedSnapshotId_==snapshot;
    }
    ViewState viewState() const;
    void restoreView(const ViewState &state);
    void resetInventory(const QString &message);
    void receive(WorktreePreviewModel::Page page);
    void receiveStatus(quint64 generation, const QVector<QByteArray> &keys,
                       const QVector<WorktreePreviewModel::Disposition> &results);
    void failStatus(quint64 generation, Error error);
    void fail(quint64 generation, int offset, Error error);
    void cancelSelection();

protected:
    bool eventFilter(QObject *object, QEvent *event) override;
    void hideEvent(QHideEvent *event) override;

private:
    void clearTrackedFiles();
    void filterTrackedFiles(const QVector<QByteArray> &keys, const QByteArray &focus, bool restoring = false);
    void chooseTrackedFile();
    void refreshControls();
    QVector<WorktreePreviewModel::Edit> stageEdits() const;
    void requestStage(bool wholeHunk);
    void refreshCounts();
    void startBatch();
    void beginObservation();
    void forgetObservations();
    void refreshObservedRows();
    TrackedFilesModel::Filter currentGroup() const;
    void requestPage();
    void retire(const QString &message);

    WorktreePreviewModel model_;
    TrackedFilesModel *trackedModel_;
    QTableView *trackedFiles_;
    QLineEdit *filter_;
    QCheckBox *untrackedOnly_;
    QComboBox *group_;
    QLabel *count_, *summary_, *details_;
    QPushButton *selectAll_, *clear_, *check_, *openStaged_;
    QTimer *expiry_;
    int excluded_ = 0;
    int untrackedCount_ = -1;
    QTableView *diff_;
    QPushButton *openTracked_, *rawRead_, *twoLayerRead_;
    QLabel *file_;
    QLabel *status_;
    QPushButton *next_;
    QPushButton *stageRows_,*stageHunk_;
    QPushButton *cancel_;
    std::optional<Selection> selection_;
    QByteArray trackedTreeId_;
    QByteArray trackedSnapshotId_;
    Request trackedRequest_;
    Cancel trackedCancel_;
    OpenStaged stagedAction_;
    BatchRequest batchRequest_;
    QVector<QByteArray> selectedKeys_, batchKeys_;
    int batchLimit_ = 0, restrictedCount_ = 0;
    bool selectedStaged_ = false,selectedTwoLayerEligible_=false;
    RawReadRequest rawReadRequest_,twoLayerReadRequest_;
    quint64 selectionEpoch_=0;
    StageRequest stageRequest_;
    bool stagePending_=false,stageConsumed_=false;
    Request request_;
    Cancel cancelRequest_;
    quint64 generation_ = 0;
    int nextOffset_ = 0;
    bool waiting_ = false;
    bool composing_ = false;
};
