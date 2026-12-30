#pragma once
#include <QHash>
#include <QMainWindow>
#include <QString>
#include <optional>
#include "CoreClient.h"
#include "HistoryModel.h"
#include "FilePreviewModel.h"
#include "WorktreePreviewPane.h"
#include <QByteArray>

class QApplication;
class QLabel;
class QPushButton;
class QComboBox;
class QCheckBox;
class QProgressBar;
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
    friend class WorkspaceFlowTest;
#ifdef GITDOCK_ACCEPTANCE_SMOKE
    friend int runAcceptanceSmoke(QApplication &, MainWindow &);
    friend int runV3RepositoryEvidenceProbe(QApplication &, MainWindow &, const QString &, const QString &, const QString &);
#endif
    enum class Kind { MergeStrategy, ConnectionSecurity, MigrationBridge, MigrationQuilt, MigrationCvs, MigrationTool, MigrationWeb, IndexConflict, Mailmap, IndexObject, PrivateExport, TreeConstruct, CommitConstruct, TreeIndexDiff, ObjectPairDiff, StorageStream, StorageStreamImport, StorageStaticInfo, StorageCapability, StoragePack, StorageIndex, StorageUnpack, PatchExport, PatchInput, MaintenanceTask, EnrollmentPreflight, MaintenanceDiagnosticArchive, MaintenanceIssueDraft, RevisionFormat, IdentityVariable, TextPresentation, ArchiveOrigin, MaintenanceExpiry, RemoteEndpointDraft, ThreeWayFile, MergeMessage, StageCandidate, MaintenanceGcPlan, MaintenanceRedundant, RemoteReview, RefUpdateReview, SymbolicQuery, RevisionRange, RevisionResolve, MaintenanceRepackPreview, MaintenancePackRefsPreview, MaintenanceIntegrity, RefStorage, RefLookup, RepositoryStructure, MaintenanceGraph, MaintenanceMidx, ConfigDraft, BackupInspect, BackupRestorePrecheck, WriteOccupancy, MaintenancePrunePacked, CherryReview, ObjectInspect, IndexInspect, MaintenanceConfig, MaintenanceIndex, InitPreflight, MaintenanceSpace, MaintenancePack, FileHash, RefNameCheck, HistoricalChanges, LastModified, Replacements, CommitNote, TrackingDraft, CommitAncestors, PatchRange, PatchIdentity, PatchEquivalence, Hello, Open, Contributors, VersionDescription, ExactRefs, SignatureMetadata, AliasConfig, LocalConfig, RemoteConfig, History, HistorySearch, RefList, BranchComparison, RebasePlan, RebaseReview, BranchDraft, ResetRisk, TagDraft, SwitchRisk, CommitContentSearch, CommitFileContext, CommitTree, CommitBlame, CherryPickPreview, RevertPreview, MergePreview, WorktreeList, SubmoduleList, FileHistory, MergeConflict, BisectDraft, CommitAttributes, ObjectMetadata, LargeFiles, Detail, Index, Staged, CommitReview, AmendDraft, Preview, StagedPreview, UnstageDraft, UnstageRecheck,
                      RefreshInventory, Tracked, WorktreePreview, WorktreeStatus };
    struct Job { Kind kind; gitdock::v1::Request request; };
    void buildUi();
    void openConnectionSecurity();
    void showConnectionSecurity(const gitdock::v1::ConnectionSecurity &);
    QPushButton *connectionSecurity_=nullptr;
    void openConfigDraft();
    void showConfigDraft(const gitdock::v1::ConfigDraftPreview &preview);
    QPushButton *configDraft_=nullptr;
    void showMaintenanceConfig(const gitdock::v1::MaintenanceConfigOverview &config);
    void showBatchCheck();
    QPushButton *maintenanceConfig_=nullptr,*batchCheck_=nullptr;
    void showCommandCenter(bool helpMode=false);
    void loadRecents();
    void saveRecent(const QString &path);
    void chooseDirectory();
    void showInitForm();
    void showInitPreflight(const gitdock::v1::InitPreflight &);
    std::optional<gitdock::v1::Request> pendingInit_;
    void authorizeOpen(const QString &path,const QString &replaceRecent = {});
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
    void queryFixedGraph(bool tracking);
    void showFixedGraph(const gitdock::v1::Request &,const gitdock::v1::Response &);
    void requestDetail(const QString &base = {});
    void showDetail(const gitdock::v1::CommitDetail &detail);
    void clearDetail();
    void openFilePreview();
    void openStagedPreview();
    void leavePreview();
    void selectPreviewFile();
    void retryPreview();
    void loadPreviewPage();
    void clearPreview();
    void resetPreviewRows();
    bool drafting() const;
    bool currentDraft() const;
    void updateDraftControls();
    bool fillDraft(gitdock::v1::UnstageDraftQuery &query) const;
    void verifyDraft();
    void showDraftRecheck(const gitdock::v1::UnstageRechecked &result, const gitdock::v1::UnstageRecheckQuery &query);
    void showDraft(const gitdock::v1::UnstageDraft &draft);
    void showPreview(const gitdock::v1::FilePreview &page);
    void showStagedPreview(const gitdock::v1::StagedPreview &preview);
    void layoutPreview();
    void restorePreviewPosition(const std::optional<FilePreviewModel::Anchor> &top);

    void loadStaged();
    void clearStaged();
    void filterStagedFiles();
    void showStaged(const gitdock::v1::StagedList &list);
    void reviewCommit(bool amend=false);
    void showCommitReview(const gitdock::v1::CommitReview &review,bool amend=false);
    void openTrackedFiles();
    void refreshInventory();
    void openInventoryStaged(const QByteArray &key);
    void backFromPreview();
    void loadTrackedFiles(bool includeUntracked);
    void cancelWorktreeRead(quint64 selectionId=0);
    void showTrackedFiles(const gitdock::v1::TrackedList &list, quint64 inventoryId, bool includeUntracked);
    void showWorktreePreview(const gitdock::v1::WorktreePreview &page,
                             const gitdock::v1::WorktreePreviewQuery &query);
    void showStageCandidate(const gitdock::v1::StageCandidate &,const gitdock::v1::StageCandidateQuery &);
    void stageCandidateFailure(const gitdock::v1::StageCandidateQuery &,const gitdock::v1::Failure &);
    void showWorktreeStatus(const gitdock::v1::WorktreeStatus &status,
                            const gitdock::v1::WorktreeStatusQuery &query);
    void worktreeFailure(const Job &job, const gitdock::v1::Failure &failure);
    void search();
    void searchMessages();
    void showSearchResults(const gitdock::v1::HistorySearchResults &results);
    void browseRefs(gitdock::v1::RefListKind kind);
    void showRefs(const gitdock::v1::RefList &refs);
    void browseWorktrees();
    void showWorktrees(const gitdock::v1::WorktreeList &list);
    void showRepositoryOverview();
    QWidget *structureOrigin_=nullptr, *structurePage_=nullptr, *structureHost_=nullptr, *structurePanel_=nullptr;
    QLabel *structureStatus_=nullptr;
    QPushButton *structureRetry_=nullptr;
    void requestRepositoryStructure(bool include,const QByteArray &key = {},bool trusted = false);
    void showRepositoryStructure(const gitdock::v1::RepositoryStructure &,const gitdock::v1::RepositoryStructureQuery &);
    void inspectPatch();
    void presentPatch(const gitdock::v1::PatchIdentity &left, const gitdock::v1::PatchIdentity *right);
    QPushButton *patchButton_ = nullptr;
    QPushButton *cherryReviewButton_ = nullptr;
    QPushButton *patchRangeButton_ = nullptr;
    void inspectPatchRange();
    void presentPatchRange(const gitdock::v1::PatchRangeComparison &result);
    void browseSubmodules();
    void showSubmodules(const gitdock::v1::SubmoduleList &list);
    void showFileHistory(const gitdock::v1::FileHistoryResults &history);
    void openListedDetail(const QString &oid);
    void compareBranches();
    void startBisectDraft();
    QHash<QString,gitdock::v1::BisectDraftQuery> bisectSessions_;
    void showLargeFiles(const gitdock::v1::LargeFiles &files);
    void showCommitAttributes(const gitdock::v1::CommitAttributes &attributes);
    void showObjectMetadata(const gitdock::v1::ObjectMetadata &metadata);
    void showBisectDraft(const gitdock::v1::BisectDraft &draft);
    void showBranchComparison(const gitdock::v1::BranchComparison &comparison);
    void showRebasePlan(const gitdock::v1::RebasePlan &plan);
    void showContributors(const gitdock::v1::ContributorStats &stats);
    void showLocalConfig(const gitdock::v1::LocalConfigOverview &config);
    void showEnvironment();
    QString observedGitPath_, observedCapabilities_, migrationBridgeTarget_, migrationCvsTarget_;
    quint32 observedProtocol_=0;
    QPushButton *environment_=nullptr;
    void showMaintenanceSpace(const gitdock::v1::MaintenanceSpace &space);
    void prepareMigrationBridge();
    void prepareMigrationQuilt();
    void prepareMigrationCvs();
    void queryMigrationTool();
    void prepareMigrationWeb();
    void showMigrationBridge(const gitdock::v1::MigrationBridge &bridge);
    void showMigrationQuilt(const gitdock::v1::MigrationQuilt &quilt);
    void showMigrationCvs(const gitdock::v1::MigrationCvs &cvs);
    void showMigrationTool(const gitdock::v1::MigrationTool &tool);
    void showMigrationWeb(const gitdock::v1::MigrationWeb &web);
    void prepareStorageStream();
    void prepareStorageStreamImport();
    void showStorageStream(const gitdock::v1::StorageStreamResult &stream);
    void showStorageStreamImport(const gitdock::v1::StorageStreamImportResult &result,const gitdock::v1::StorageStreamInput &input);
    void queryStorageCapability();
    void showStorageCapability(const gitdock::v1::StorageCapability &cap);
    void showStorageStaticInfo(const gitdock::v1::StorageStaticInfo &info);
    void prepareStoragePack();
    void prepareStorageInput(bool unpack);
    void showStoragePack(const gitdock::v1::StoragePackResult &pack);
    void showStorageIndex(const gitdock::v1::StorageIndexResult &index,const gitdock::v1::StoragePackInput &input);
    void showStorageUnpack(const gitdock::v1::StorageUnpackResult &preview,const gitdock::v1::StoragePackInput &input);
    void showMaintenanceTask(const gitdock::v1::MaintenanceTaskSimulation &task);
    void queryMaintenanceTask(gitdock::v1::MaintenanceTaskKind kind);
    void showMaintenanceDiagnosticArchive(const gitdock::v1::MaintenanceDiagnosticArchive &archive);
    void showMaintenanceIssueDraft(const gitdock::v1::MaintenanceIssueDraft &draft);
    void showMaintenanceExpiry(const gitdock::v1::MaintenanceExpiryPreview &preview);
    void queryMaintenanceExpiry(uint32_t days);
    void showMaintenanceGcPlan(const gitdock::v1::MaintenanceGcPlan &plan);
    void showMaintenanceRedundant(const gitdock::v1::MaintenanceRedundant &data);
    void showMaintenanceRepackPreview(const gitdock::v1::MaintenanceRepackPreview &preview);
    void showMaintenancePackRefsPreview(const gitdock::v1::MaintenancePackRefsPreview &preview);
    void showMaintenanceIntegrity(const gitdock::v1::MaintenanceIntegrity &integrity);
    void showMaintenanceDerived(const gitdock::v1::MaintenanceIndexDiagnostic &data, bool graph);
    void showMaintenancePrunePacked(const gitdock::v1::MaintenancePrunePacked &preview);
    void showMaintenanceIndex(const gitdock::v1::MaintenanceIndex &index);
    void showMaintenancePack(const gitdock::v1::MaintenancePack &pack);
    void showAliasConfig(const gitdock::v1::AliasConfigOverview &config);
    void requestRemoteConfiguration();
    void openRemoteEndpointDraft(const std::string &name,const std::string &tree);
    void showRemoteEndpointDraft(const gitdock::v1::RemoteEndpointDraft &draft,const gitdock::v1::RemoteEndpointDraftQuery &query);
    void showRemoteReview(const gitdock::v1::RemoteReview &review,const gitdock::v1::RemoteReviewQuery &query);
    QPushButton *fetchReview_=nullptr,*pullReview_=nullptr,*pushReview_=nullptr;
    void showRemoteConfig(const gitdock::v1::RemoteConfigOverview &config);
    void showExactRefs(const gitdock::v1::ExactRefResults &refs);
    void showSignature(const gitdock::v1::SignatureMetadata &meta);
    void requestSignature(const std::string &oid);
    void showVersion(const gitdock::v1::VersionDescription &version);
    void showCommitReplayPreview(const gitdock::v1::CommitReplayPreview &preview,bool revert);
    void openMergeStrategy(const gitdock::v1::MergeStrategyQuery *initial=nullptr);
    void showMergeStrategy(const gitdock::v1::MergeStrategyQuery &,const gitdock::v1::MergeStrategyResult &);
    void showMergePreview(const gitdock::v1::MergePreview &preview);
    void openPatchMailTools();
    void queryPatchExport(bool summary);
    void queryPatchInput(int mode);
    void showPatchExport(const gitdock::v1::PatchExportQuery &,const gitdock::v1::PatchExportResult &);
    void showPatchInput(const gitdock::v1::PatchInputQuery &,const gitdock::v1::PatchInputResult &);
    void savePatchFiles(const google::protobuf::RepeatedPtrField<gitdock::v1::PatchMailFile> &);
    void previewMailDelivery(const google::protobuf::RepeatedPtrField<gitdock::v1::PatchMailFile> &);
    QPushButton *patchMailTools_=nullptr;
    void showExternalToolPolicy(bool merge,const QString &context);
    QString mergeMessageDraft_,mergeMessageTree_,mergeMessageLeft_,mergeMessageRight_;
    QPushButton *externalDiffPolicy_=nullptr;
    void showThreeWayFile(const gitdock::v1::MergeConflictQuery &,const gitdock::v1::ThreeWayFileResult &);
    void showMergeMessage(const gitdock::v1::MergeMessageQuery &,const gitdock::v1::MergeMessageDraft &);
    void showMergeConflict(const gitdock::v1::MergeConflictContext &context);
    void prepareBranchDraft();
    void prepareTagDraft();
    void prepareSwitchRisk();
    void showSwitchRisk(const gitdock::v1::SwitchRisk &risk);
    void showTagDraft(const gitdock::v1::TagDraft &draft);
    void showResetRisk(const gitdock::v1::ResetRisk &risk);
    void showEnrollmentPreflight(const gitdock::v1::EnrollmentPreflight &);
    void requestBackupInspection();
    void showBackupInspection(const gitdock::v1::BackupInspection &,const gitdock::v1::BackupInspectQuery &);
    void showBackupPrecheck(const gitdock::v1::BackupRestorePrecheck &);
    void showBranchDraft(const gitdock::v1::BranchDraft &draft);
    void searchCommitContents();
    void advancedContentSearch();
    std::optional<gitdock::v1::CommitContentSearch> rememberedSearch_;
    void requestCommitTree(const std::string &directory={}, uint32_t offset=0);
    void showCommitTree(const gitdock::v1::CommitTreePage &page);
    void queryCherryReview();
    void showCherryReview(const gitdock::v1::CherryReviewQuery &,const gitdock::v1::CherryReview &);
    void queryHistoricalChanges();
    void showHistoricalChanges(const gitdock::v1::HistoricalChangesQuery &,const gitdock::v1::HistoricalChanges &);
    void queryLastModified();
    void showLastModified(const gitdock::v1::LastModifiedQuery &,const gitdock::v1::LastModifiedResult &);
    void showCommitBlame(const gitdock::v1::CommitBlame &blame);
    void showCommitContentSearch(const gitdock::v1::CommitContentSearch &results);
    void showCommitFileContext(const gitdock::v1::CommitFileContext &context, const gitdock::v1::CommitFileContextQuery &query);
    void setStatus(const QString &text);
    void updateControls();

    CoreClient core_;
    HistoryModel model_;
    FilePreviewModel previewModel_;
    std::optional<Job> active_, pending_;
    quint64 id_ = 0, generation_ = 0, indexId_ = 0;
    bool cancelSent_ = false, handshaken_ = false, hasRepo_ = false, more_ = false, swap_ = false;
    uint32_t offset_ = 0;
    QString relocateFrom_, gitPath_, pendingOpen_, authorizedPath_, detailOid_, baseOid_, indexScope_, listedDetailOid_, commitMessageDraft_;
    gitdock::v1::Repository repo_;
    gitdock::v1::StagedList stagedList_;
    QByteArray previewPath_;
    std::string previewSnapshot_, previewStagedSnapshot_;
    bool previewStaged_=false;
    quint32 previewOffset_=0,previewTotal_=0;
    std::optional<FilePreviewModel::Anchor> previewAnchor_;
    std::optional<WorktreePreviewPane::ViewState> workspaceView_;

    QStackedWidget *pages_ = nullptr;
    QWidget *recentPage_ = nullptr, *historyPage_ = nullptr, *workspacePage_ = nullptr, *previewPage_ = nullptr;
    QWidget *worktreePage_ = nullptr, *recoveryPage_ = nullptr;
    WorktreePreviewPane *worktreePane_ = nullptr;
    QPushButton *worktreeOpen_ = nullptr, *worktreeBack_ = nullptr, *inventoryRefresh_ = nullptr;
    QPushButton *untrackedOpen_ = nullptr;
    QListWidget *branches_ = nullptr, *previewFiles_ = nullptr;
    QTableWidget *recents_ = nullptr;
    QLabel *status_ = nullptr, *repoName_ = nullptr, *branchName_ = nullptr, *gitVersion_ = nullptr;
    QProgressBar *detailStatBar_=nullptr;
    QLabel *workspaceSelectionPath_=nullptr, *workspaceSelectionMeta_=nullptr;
    QPushButton *workspaceInventoryEntry_=nullptr;
    QLabel *recentObserved_=nullptr, *recoveryObserved_=nullptr, *recentWorktree_=nullptr, *recentOperation_=nullptr, *recentCount_=nullptr;
    QLabel *recentPath_ = nullptr, *historyBanner_ = nullptr, *detailTitle_ = nullptr,
           *detailMeta_ = nullptr, *detailDirection_ = nullptr, *detailFileCount_ = nullptr,
           *stagedBanner_ = nullptr, *stagedCount_ = nullptr, *previewVersions_=nullptr,
           *previewTitle_=nullptr, *previewStatus_=nullptr, *previewObjects_=nullptr;
    QComboBox *scope_ = nullptr, *parents_ = nullptr, *previewMode_=nullptr;
    QCheckBox *recentFavorite_=nullptr;
    QCheckBox *previewHideWhitespace_=nullptr, *draftMode_=nullptr, *draftReview_=nullptr;
    QLabel *draftCount_=nullptr, *draftResult_=nullptr;
    QPushButton *draftHunk_=nullptr, *draftClear_=nullptr, *draftVerify_=nullptr;
    QLineEdit *search_ = nullptr, *stagedFilter_ = nullptr;
    QTableView *history_ = nullptr, *previewView_=nullptr;
    QTableWidget *files_ = nullptr, *stagedFiles_ = nullptr;
    QPushButton *openRecent_ = nullptr, *recentRemove_ = nullptr, *recentRelocate_=nullptr, *refresh_ = nullptr,
        *cancel_ = nullptr, *moreButton_ = nullptr, *swapButton_ = nullptr,
        *migrationBridge_ = nullptr, *migrationQuilt_ = nullptr, *migrationCvs_ = nullptr, *migrationTool_ = nullptr, *migrationWeb_ = nullptr, *storageStream_ = nullptr, *storageStreamImport_ = nullptr, *storageStatic_ = nullptr, *storageCapability_ = nullptr, *storagePack_ = nullptr, *storageIndex_ = nullptr, *storageUnpack_ = nullptr, *maintenanceTask_ = nullptr, *maintenanceDiagnostic_ = nullptr, *maintenanceIssue_ = nullptr, *maintenanceExpiry_ = nullptr, *maintenanceGc_ = nullptr, *maintenanceRedundant_ = nullptr, *maintenanceIntegrity_ = nullptr, *maintenanceSpace_ = nullptr, *trackingGraph_ = nullptr, *ancestorGraph_ = nullptr, *localConfig_ = nullptr, *aliasConfig_ = nullptr, *remoteConfig_ = nullptr, *reachableRefs_ = nullptr, *exactRefs_ = nullptr, *replacements_ = nullptr, *commitNote_ = nullptr, *signature_ = nullptr, *rangeContributors_ = nullptr, *contributors_ = nullptr, *versionOptions_ = nullptr, *version_ = nullptr, *copyOid_ = nullptr, *branchDraft_ = nullptr, *resetRisk_ = nullptr, *tagDraft_ = nullptr, *switchRisk_ = nullptr, *advancedSearch_ = nullptr, *contentSearch_ = nullptr, *largeFiles_ = nullptr, *historicalChanges_ = nullptr, *lastModified_ = nullptr, *commitTree_ = nullptr, *cherryPickPreview_ = nullptr, *revertPreview_ = nullptr, *historyNav_ = nullptr, *indexButton_ = nullptr, *messageSearch_ = nullptr,
        *workspaceNav_ = nullptr, *tagList_ = nullptr, *remoteRefs_ = nullptr, *reflog_ = nullptr, *stashList_ = nullptr, *worktreeList_ = nullptr, *submoduleList_ = nullptr, *repoOverview_ = nullptr, *topStash_ = nullptr, *topMerge_ = nullptr, *bisectDraft_ = nullptr, *branchCompare_ = nullptr, *stagedRefresh_ = nullptr, *commitReview_=nullptr, *amendDraft_=nullptr, *previewOpen_=nullptr,
        *stagedPreviewOpen_=nullptr, *previewBack_=nullptr,
        *previewNext_=nullptr, *previewRetry_=nullptr;
};
