#include "MainWindow.h"

#include <QCheckBox>
#include <QDir>
#include <QFile>
#include <QLabel>
#include <QLineEdit>
#include <QProcess>
#include <QPushButton>
#include <QSettings>
#include <QStackedWidget>
#include <QStandardPaths>
#include <QTableWidget>
#include <QTemporaryDir>
#include <QtTest/QtTest>

// Only the test harness writes in its own new temporary directory. The same
// MainWindow, private pipe and read-only core as the application handle every
// request, including the two lock collisions and subsequent stale snapshot.
class WorkspaceFlowTest final : public QObject {
    Q_OBJECT
    QTemporaryDir temp_;
    QString git_, root_;

    bool git(const QStringList &args) const {
        QProcess p;
        auto env = QProcessEnvironment::systemEnvironment();
        for (const auto &name : env.keys())
            if (name.startsWith("GIT_", Qt::CaseInsensitive)) env.remove(name);
        env.insert("GIT_CONFIG_GLOBAL", temp_.filePath("empty-global"));
        env.insert("GIT_CONFIG_NOSYSTEM", "1");
        env.insert("HOME", temp_.path());
        env.insert("XDG_CONFIG_HOME", temp_.path());
        p.setProcessEnvironment(env);
        p.setWorkingDirectory(root_);
        p.setStandardInputFile(QProcess::nullDevice());
        p.start(git_, QStringList{"-c", "core.autocrlf=false", "-c", "commit.gpgsign=false",
                                  "-c", "user.name=Fixture", "-c", "user.email=test@example.invalid",
                                  "-c", "maintenance.auto=false", "-c", "gc.auto=0"} + args);
        return p.waitForFinished(15000) && p.exitStatus() == QProcess::NormalExit && p.exitCode() == 0;
    }
    bool write(const QString &name, const QByteArray &bytes, bool create = false) const {
        QFile file(QDir(root_).filePath(name));
        return file.open(QIODevice::WriteOnly | (create ? QIODevice::NewOnly : QIODevice::Truncate)) &&
               file.write(bytes) == bytes.size() && file.flush();
    }
    QByteArray read(const QString &name) const {
        QFile file(QDir(root_).filePath(name));
        return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray{};
    }
private slots:
    void initTestCase() {
        QVERIFY(temp_.isValid());
        root_ = temp_.filePath("workspace fixture");
        QVERIFY(QDir().mkdir(root_));
        QCoreApplication::setOrganizationName("GitDockTest");
        QCoreApplication::setApplicationName("WorkspaceFlow");
        QSettings::setDefaultFormat(QSettings::IniFormat);
        QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, temp_.path());
        QSettings::setPath(QSettings::IniFormat, QSettings::SystemScope, temp_.path());
        git_ = QFileInfo(QStandardPaths::findExecutable("git")).canonicalFilePath();
        QVERIFY(!git_.isEmpty());
        QVERIFY(git({"init", "-q", "--template=", "-b", "main"}));
        QVERIFY(write("focus.txt", "head\nkeep\n"));
        QVERIFY(git({"add", "--", "focus.txt"}));
        QVERIFY(git({"commit", "-qm", "base"}));
        QVERIFY(write("focus.txt", "index\nkeep\n"));
        QVERIFY(git({"add", "--", "focus.txt"}));
        QVERIFY(write("focus.txt", "worktree\n"));
    }

    void explicitRecheckKeepsOrInvalidatesTheDraft() {
        const auto original = read(".git/index");
        QVERIFY(!original.isEmpty());
        const auto lock = QStringLiteral(".git/index.lock");
        MainWindow window;
        window.show();
        // Authorize only the fixture above. No recent repositories or trust
        // settings from the desktop session are used.
        window.gitPath_ = git_;
        window.pendingOpen_ = root_;
        window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_ && !window.active_, 30000);
        window.workspaceNav_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(window.stagedFiles_->rowCount(), 1);
        window.stagedFiles_->setCurrentCell(0, 0);
        QVERIFY(window.stagedPreviewOpen_->isEnabled());
        window.stagedPreviewOpen_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QVERIFY(window.draftMode_->isEnabled());
        window.draftMode_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(window.previewModel_.loaded(), 2);
        const auto first = window.previewSnapshot_;
        QVERIFY(window.previewModel_.toggleHunk(window.previewModel_.index(0, 1)));
        QVERIFY(window.draftVerify_->isEnabled());
        QVERIFY(write(lock, "external", true));
        window.draftVerify_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QVERIFY(window.previewModel_.draftSuspended());
        QVERIFY(!window.draftVerify_->isEnabled() && !window.draftClear_->isEnabled());
        QVERIFY(window.previewRetry_->isEnabled());
        QCOMPARE(window.previewRetry_->text(), QStringLiteral("重新检查索引"));
        QCOMPARE(window.previewModel_.selection().removed, 1);
        QCOMPARE(window.previewModel_.selection().restored, 1);
        window.draftReview_->click();
        QVERIFY(window.draftReview_->isChecked());
        window.previewRetry_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QVERIFY(window.previewModel_.draftSuspended());
        QCOMPARE(read(lock), QByteArray("external"));
        QVERIFY(QFile::remove(QDir(root_).filePath(lock)));
        const auto id = window.id_;
        window.previewRetry_->click();
        QVERIFY(window.active_ && window.active_->request.has_unstage_recheck());
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(window.id_, id + 1);
        QVERIFY(!window.previewModel_.draftSuspended());
        QVERIFY(window.previewSnapshot_ != first && window.previewSnapshot_.size() == 64);
        QVERIFY(window.draftReview_->isChecked() && window.draftVerify_->isEnabled());
        QVERIFY(window.draftResult_->text().isEmpty());
        window.draftVerify_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QVERIFY(window.draftResult_->text().contains(QStringLiteral("草稿已核对")));
        QCOMPARE(read(".git/index"), original);
        QCOMPARE(read("focus.txt"), QByteArray("worktree\n"));

        QVERIFY(write(lock, "second", true));
        window.draftVerify_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QVERIFY(window.previewModel_.draftSuspended());
        QVERIFY(window.draftResult_->text().isEmpty());
        QCOMPARE(read(lock), QByteArray("second"));
        QVERIFY(QFile::remove(QDir(root_).filePath(lock)));
        QVERIFY(write("other.txt", "unrelated\n"));
        QVERIFY(git({"add", "--", "other.txt"}));
        const auto changed = read(".git/index");
        QVERIFY(changed != original);
        window.previewRetry_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QVERIFY(window.hasRepo_ && window.stagedList_.snapshot_id().empty());
        QVERIFY(window.previewSnapshot_.empty() && !window.previewModel_.draftSuspended());
        QCOMPARE(window.previewModel_.loaded(), 0);
        QCOMPARE(window.previewModel_.selection().removed, 0);
        QVERIFY(!window.draftVerify_->isEnabled() && !window.previewRetry_->isEnabled());
        QCOMPARE(read(".git/index"), changed);
        QCOMPARE(read("focus.txt"), QByteArray("worktree\n"));
        QVERIFY(!QFile::exists(QDir(root_).filePath(lock)));

        window.previewBack_->click();
        window.stagedRefresh_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(window.stagedFiles_->rowCount(), 2);
        window.worktreeOpen_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        auto *table = window.worktreePane_->findChild<QTableView *>("worktreeTrackedFiles");
        auto *filter = window.worktreePane_->findChild<QLineEdit *>("trackedFileFilter");
        QVERIFY(table && filter && window.inventoryRefresh_->isEnabled());
        filter->setText(".txt");
        table->selectAll();
        QCOMPARE(table->selectionModel()->selectedRows().size(), 2);
        const auto snapshot = window.stagedList_.snapshot_id();
        QVERIFY(write(lock, "inventory", true));
        window.inventoryRefresh_->click();
        QVERIFY(window.active_ && !window.inventoryRefresh_->isEnabled());
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(table->model()->rowCount(), 0);
        QVERIFY(window.workspaceView_ && window.inventoryRefresh_->isEnabled());
        QCOMPARE(read(lock), QByteArray("inventory"));
        QVERIFY(QFile::remove(QDir(root_).filePath(lock)));
        // Keep one original key, remove the other from the index and add a
        // different file at the same display row. Only the original survives.
        QVERIFY(git({"update-index", "--force-remove", "--", "other.txt"}));
        QVERIFY(write("replacement.txt", "new\n"));
        QVERIFY(git({"add", "--", "replacement.txt"}));
        const auto refreshed = read(".git/index");
        const auto refreshId = window.id_;
        window.inventoryRefresh_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(window.id_, refreshId + 2);
        QCOMPARE(window.pages_->currentWidget(), window.worktreePage_);
        QVERIFY(!window.workspaceView_ && window.stagedList_.snapshot_id() != snapshot);
        QCOMPARE(filter->text(), QStringLiteral(".txt"));
        QCOMPARE(table->model()->rowCount(), 2);
        QCOMPARE(table->selectionModel()->selectedRows().size(), 1);
        QCOMPARE(table->selectionModel()->selectedRows().first().data(Qt::UserRole).toByteArray(), QByteArray("focus.txt"));
        QCOMPARE(read(".git/index"), refreshed);
        QCOMPARE(read("other.txt"), QByteArray("unrelated\n"));
        QCOMPARE(read("focus.txt"), QByteArray("worktree\n"));
        // Leaving during the first request must not launch the second request.
        const auto leaving = window.id_;
        window.inventoryRefresh_->click();
        window.worktreeBack_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(window.pages_->currentWidget(), window.workspacePage_);
        QCOMPARE(window.id_, leaving + 2); // refresh and cancellation only
        QCOMPARE(table->model()->rowCount(), 0);
        QVERIFY(!window.workspaceView_ && window.stagedList_.snapshot_id().empty());
        QCOMPARE(read(".git/index"), refreshed);
    }
};

QTEST_MAIN(WorkspaceFlowTest)
#include "WorkspaceFlowTest.moc"
